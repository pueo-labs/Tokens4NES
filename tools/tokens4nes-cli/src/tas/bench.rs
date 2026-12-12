//! `route bench`: completion from a cold start on this repository's own
//! cartridges, `route smoke`: the seconds-long CI check, and `route mesen-gate`.
//!
//! The bench asks one question: does search beat the game? Every method starts
//! from power-on with no scripted route and gets the same observation (one probe
//! per cartridge, seed 1), the same action set and cell variables, and the same
//! emulated-frame budget per seed. The goal is the cartridge's own completion
//! from `completion.rs`, rules included. Frames to completion are reported as a
//! measured property of the movie found, not as a record: no optimizer runs.

use super::completion::{Completion, COMPLETIONS};
use super::goal::Goal;
use super::movie::{events_to_inputs, Movie};
use super::search::{self, Method, Problem};
use super::{identity, observe};
use crate::stats::{wilson, Z95};
use std::fs;
use std::path::Path;
use std::time::Instant;

/// The route smoke's mechanics goal: Midnight Signal's Ending 1 screen with the
/// live model switched off. A menu skip, used only to exercise search, movie and
/// optimizer machinery quickly; it is not a completion.
pub const SMOKE_GOAL: &str = "text:CORRECTION FILED&text:1984 VOICE STAMP&notokens&nmi<=2273";
const OBSERVE_FRAMES: u32 = 900;
const WINDOW: usize = 16;

struct Game {
    c: &'static Completion,
    /// File name under build/.
    file: &'static str,
    rom: Vec<u8>,
    goal: Goal,
}

/// The completions with a challenge: the headline set.
fn games(root: &Path) -> Result<Vec<Game>, String> {
    COMPLETIONS
        .iter()
        .filter(|c| c.challenge)
        .map(|c| {
            let file = c.roms[0];
            let rom = fs::read(root.join("build").join(file)).map_err(|e| format!("build/{file}: {e} (run `tokens4nes-cli build-all` first)"))?;
            Ok(Game { c, file, rom, goal: Goal::parse(c.goal)? })
        })
        .collect()
}

fn problem(g: &Game) -> Result<(Problem<'_>, u64), String> {
    let obs = observe::observe(&g.rom, None, &observe::Config { frames: OBSERVE_FRAMES, seed: 1, ..Default::default() })?;
    let live = if obs.live_buttons == 0 { 0xFF } else { obs.live_buttons };
    Ok((
        Problem {
            rom: &g.rom,
            battery: None,
            goal: g.goal.clone(),
            horizon: g.c.horizon,
            actions: (0..8).map(|b| 0x80u8 >> b).filter(|m| live & m != 0).collect(),
            cell_vars: obs.cell_vars(observe::CELL_VARS),
            stop_at_first: true,
        },
        obs.emulated_frames,
    ))
}

/// Search once and, on success, record the completion movie and verify it.
fn complete(g: &Game, p: &Problem, method: Method, budget: u64, seed: u64) -> Result<(search::Outcome, Option<Movie>), String> {
    let o = search::search(p, method, budget, seed)?;
    let Some(f) = o.goal_frames else { return Ok((o, None)) };
    let mut movie = Movie::record(&g.rom, g.file, None, o.inputs.clone(), Some(&g.goal), 60)?;
    movie.category = Some(g.c.category.to_string());
    if movie.verify(&g.rom, None)? != Some(f) {
        return Err(format!("{}: {} seed {seed} completion does not verify at {f} frames", g.c.category, method.name()));
    }
    Ok((o, Some(movie)))
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    if v.is_empty() {
        return f64::NAN;
    }
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}

pub fn cmd_bench(args: &[String]) -> Result<(), String> {
    let (mut seeds, mut budget, mut out) = (8u64, 300_000u64, String::from("build/route-bench.md"));
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut v = || it.next().ok_or_else(|| format!("{a} needs a value"));
        match a.as_str() {
            "--seeds" => seeds = v()?.parse().map_err(|_| "bad --seeds")?,
            "--budget" => budget = v()?.parse().map_err(|_| "bad --budget")?,
            "--out" => out = v()?.clone(),
            other => return Err(format!("unknown route bench flag {other}")),
        }
    }
    let report = bench(Path::new("."), seeds, budget)?;
    super::write(&out, report.as_bytes())?;
    print!("{report}");
    println!("Wrote {out}");
    Ok(())
}

type Job = (search::Outcome, Option<Movie>);

fn bench(root: &Path, seeds: u64, budget: u64) -> Result<String, String> {
    let t0 = Instant::now();
    let games = games(root)?;
    let methods = [Method::Random, Method::Beam, Method::GoExplore];
    let commit = super::movie::tool_commit();
    let mut report = format!(
        "# Completion from a cold start (tool-assisted)\n\nEach method searches from power-on, with no scripted route, for the cartridge's own completion \
         (`completion.rs`, rules included), with {budget} emulated frames per seed, seeds 1..={seeds}. \
         All methods share one observation per cartridge ({OBSERVE_FRAMES}-frame probe, seed 1). \
         Frames to completion describe the movies found; no optimizer runs and they are not records. \
         tokens4nes-cli {} core {} commit {commit}.\n",
        env!("CARGO_PKG_VERSION"),
        crate::nes_emu::machine::EMU_CORE
    );
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    for g in &games {
        let (p, observe_frames) = problem(g)?;
        let jobs: Vec<(Method, u64)> = methods.iter().flat_map(|&m| (1..=seeds).map(move |s| (m, s))).collect();
        let mut results: Vec<Option<Result<Job, String>>> = (0..jobs.len()).map(|_| None).collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let slots = std::sync::Mutex::new(&mut results);
        std::thread::scope(|scope| {
            for _ in 0..threads.min(jobs.len()) {
                scope.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(&(m, s)) = jobs.get(i) else { break };
                    let r = complete(g, &p, m, budget, s);
                    slots.lock().expect("no thread panics while holding the lock")[i] = Some(r);
                });
            }
        });
        let results: Vec<Job> = results.into_iter().map(|r| r.expect("every job ran")).collect::<Result<_, _>>()?;
        report += &format!(
            "\n## {}\n\nCategory `{}`: {} Goal `{}`, horizon {} frames. ROM SHA-256 {}. Observation: {} emulated frames; actions {}; {} cell variables.\n\n",
            g.c.title,
            g.c.category,
            g.c.rule,
            g.goal.spec(),
            g.c.horizon,
            crate::nes2::sha256_hex(&g.rom),
            observe_frames,
            p.actions.iter().map(|&m| super::movie::mask_text(m).trim_matches('.').replace('.', "")).collect::<Vec<_>>().join(" "),
            p.cell_vars.len()
        );
        report += "| Method | Completed | 95% Wilson interval | Budget at completion, median | Frames to completion, median (range) | Cells, median |\n| --- | --- | --- | --- | --- | --- |\n";
        let mut movies = String::new();
        for (mi, &m) in methods.iter().enumerate() {
            let rows = &results[mi * seeds as usize..(mi + 1) * seeds as usize];
            let hits: Vec<&Job> = rows.iter().filter(|r| r.1.is_some()).collect();
            let (lo, hi) = wilson(hits.len(), seeds as usize, Z95);
            let mut frames: Vec<f64> = hits.iter().filter_map(|r| r.0.goal_frames).map(f64::from).collect();
            let (fmin, fmax) = frames.iter().fold((f64::INFINITY, 0.0f64), |(a, b), &v| (a.min(v), b.max(v)));
            let mut first: Vec<f64> = hits.iter().filter_map(|r| r.0.first_hit_after).map(|f| f as f64).collect();
            let mut cells: Vec<f64> = rows.iter().map(|r| r.0.cells as f64).collect();
            let fmt = |v: f64| if v.is_finite() { format!("{v:.0}") } else { "-".into() };
            report += &format!(
                "| {} | {}/{seeds} | {lo:.2} to {hi:.2} | {} | {} | {} |\n",
                m.name(),
                hits.len(),
                fmt(median(&mut first)),
                if frames.is_empty() { "-".into() } else { format!("{} ({fmin:.0} to {fmax:.0})", fmt(median(&mut frames))) },
                fmt(median(&mut cells)),
            );
            // Keep the lowest-seed completion per method as a movie anyone can verify.
            if let Some((s, movie)) = rows.iter().enumerate().find_map(|(s, r)| r.1.as_ref().map(|mv| (s + 1, mv))) {
                let path = format!("build/route-bench/{}-{}.t4m", g.c.category, m.name());
                super::write(&path, movie.to_text().as_bytes())?;
                movies += &format!("\n{}: seed {s} movie `{path}` completes after {} frames, verified bit for bit; {}.\n", m.name(), movie.goal_frames.unwrap_or(0), identity(&movie.rom_sha256, &movie.sha256()));
            }
        }
        report += &movies;
    }
    report += &format!("\nHost wall time {:.1} s on {threads} threads. Results are tool-assisted.\n", t0.elapsed().as_secs_f64());
    Ok(report)
}

/// CI smoke: real cartridges, fixed seeds, a few seconds.
pub fn smoke(root: &Path) -> Result<(), String> {
    let t0 = Instant::now();
    let rom = fs::read(root.join("build/midnight_signal_sxrom.nes")).map_err(|e| format!("build/midnight_signal_sxrom.nes: {e} (run build-all first)"))?;
    let goal = Goal::parse(SMOKE_GOAL)?;
    use crate::nes_emu::machine::Machine;

    // 1. Snapshot, detour, restore and replay equals a straight run on a real MMC1 cartridge.
    let probe = observe::probe_inputs(400, 85);
    let mut straight = Machine::open(&rom, None)?;
    for &m in &probe {
        straight.step(m)?;
    }
    let mut m = Machine::open(&rom, None)?;
    for &x in &probe[..200] {
        m.step(x)?;
    }
    let snap = m.save();
    for &x in &observe::probe_inputs(150, 7) {
        m.step(x)?;
    }
    m.load(&crate::nes_emu::snapshot::Snapshot::decode(&snap.encode())?)?;
    for &x in &probe[200..] {
        m.step(x)?;
    }
    if m.state_sha256() != straight.state_sha256() || m.pixels() != straight.pixels() {
        return Err("snapshot restore and replay diverged from the straight run".into());
    }
    println!("  [PASS] snapshot: restore after a 150-frame detour replays bit-identical to frame 400 ({})", &straight.state_sha256()[..16]);

    // 2. Movie of the scripted speedrun baseline verifies; a one-frame edit is caught.
    // The `speedrun` scripted baseline: each press held three frames.
    let base: Vec<(u32, u8)> = [(220, 0x08), (243, 0x80), (266, 0x80), (294, 0x80), (317, 0x80)].iter().flat_map(|&(f, m)| [(f, m), (f + 3, 0)]).collect();
    let movie = Movie::record(&rom, "midnight_signal_sxrom.nes", None, events_to_inputs(&base, 340), Some(&goal), 60)?;
    let base_f = movie.verify(&rom, None)?.ok_or("the scripted baseline no longer reaches the smoke goal")?;
    let mut bad = Movie::parse(&movie.to_text())?;
    bad.inputs[243..246].fill(0);
    if bad.verify(&rom, None).is_ok() {
        return Err("negative control: an edited movie verified".into());
    }
    println!("  [PASS] movie: baseline reaches the smoke goal (Ending 1 menu skip, not a completion) at frame {base_f}, verifies bit for bit; edited copy rejected");

    // 3. Observe finds lag frames at boot and input-driven state.
    let obs = observe::observe(&rom, None, &observe::Config { frames: 400, samples: 8, horizon: 8, ..Default::default() })?;
    let lag: u32 = obs.lag_ranges().iter().map(|r| r.1 - r.0 + 1).sum();
    if lag == 0 || obs.cell_vars(observe::CELL_VARS).is_empty() || obs.live_buttons == 0 {
        return Err(format!("observe found {lag} lag frames, {} cell variables", obs.cell_vars(observe::CELL_VARS).len()));
    }
    println!("  [PASS] observe: {lag} lag frames, {} candidates, live buttons {}", obs.candidates.len(), super::movie::mask_text(obs.live_buttons));

    // 4. Go-Explore and the optimizer beat the scripted baseline on a small budget.
    let p = Problem {
        rom: &rom,
        battery: None,
        goal: goal.clone(),
        horizon: 450,
        actions: (0..8).map(|b| 0x80u8 >> b).filter(|x| obs.live_buttons & x != 0).collect(),
        cell_vars: obs.cell_vars(observe::CELL_VARS),
        stop_at_first: false,
    };
    let found = search::search(&p, Method::GoExplore, 12_000, 1)?;
    let f = found.goal_frames.ok_or("go-explore found no route to the smoke goal in 12000 frames")?;
    let opt = search::optimize(&p, &found.inputs, WINDOW, 10_000)?;
    let movie = Movie::record(&rom, "midnight_signal_sxrom.nes", None, opt.inputs, Some(&goal), 60)?;
    if movie.verify(&rom, None)? != Some(opt.goal_frames) || opt.goal_frames > f || opt.goal_frames >= base_f {
        return Err(format!("route smoke: searched {f}, optimized {}, baseline {base_f}", opt.goal_frames));
    }
    println!(
        "  [PASS] route: go-explore {f} frames, optimized {} (baseline {base_f}), movie verified; {}",
        opt.goal_frames,
        identity(&movie.rom_sha256, &movie.sha256())
    );

    // 5. Completion rules fail closed on a real cartridge: the kit route accuses after
    // inspecting one exhibit, so as a museum-complete movie it must be rejected at
    // the frame of the accusation, never accepted.
    let museum = fs::read(root.join("build/museum_sxrom.nes")).map_err(|e| format!("build/museum_sxrom.nes: {e} (run build-all first)"))?;
    let c = super::completion::find("museum-complete").ok_or("museum-complete is not defined")?;
    let kit: Vec<(u32, u8)> = [(225, 0x04), (240, 0x80), (255, 0x01)].iter().flat_map(|&(f, m)| [(f, m), (f + 2, 0)]).collect();
    let mut skip = Movie::record(&museum, "museum_sxrom.nes", None, events_to_inputs(&kit, 400), Some(&Goal::parse(c.goal)?), 60)?;
    skip.category = Some(c.category.into());
    match skip.verify(&museum, None) {
        Err(e) if e.contains("rule broken at frame") => println!("  [PASS] rules: a case solved after one inspection is refused as museum-complete ({e})"),
        other => return Err(format!("negative control: an accusation without the evidence was not refused: {other:?}")),
    }
    println!("ROUTE SMOKE PASSED in {:.2} s (tool-assisted).", t0.elapsed().as_secs_f64());
    Ok(())
}


/// Go-Explore budget (emulated frames, seed 1) per headline completion, in
/// `COMPLETIONS` order. Each is the bench's seed-1 cost with headroom.
const GATE_BUDGETS: [(&str, u64); 3] = [("comet-dispatch-complete", 300_000), ("museum-complete", 300_000), ("tin-roof-complete", 300_000)];

/// `route mesen-gate`: Go-Explore (seed 1) completes each headline cartridge
/// from a cold start, and MesenCE reaches that completion on exactly the frame
/// this emulator recorded, with every rule kept on every frame in both.
/// Movies go to build/mesen-route.
pub fn mesen_gate(root: &Path, mesen: &Path) -> Result<(), String> {
    let t0 = Instant::now();
    let out = root.join("build/mesen-route");
    fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut failed = Vec::new();
    let games = games(root)?;
    for g in &games {
        let budget = GATE_BUDGETS.iter().find(|b| b.0 == g.c.category).map(|b| b.1).ok_or_else(|| format!("{}: no gate budget", g.c.category))?;
        let (p, _) = problem(g)?;
        let (_, movie) = complete(g, &p, Method::GoExplore, budget, 1)?;
        let m = movie.ok_or_else(|| format!("{}: go-explore seed 1 did not complete in {budget} frames", g.c.category))?;
        let path = out.join(format!("{}.t4m", g.c.category));
        fs::write(&path, m.to_text()).map_err(|e| format!("{}: {e}", path.display()))?;
        let r = super::mesen_check::run(mesen, &root.join("build").join(g.file), None, &m);
        let verdict = r.as_ref().map_err(String::clone).and_then(|r| super::mesen_check::same_goal_frame(m.goal_frames, r.mesen_goal_frames));
        let show = |f: Option<u32>| f.map_or("not reached".to_string(), |f| format!("{f}f"));
        println!(
            "  [{}] {}: this emulator {}, MesenCE {} ({}, movie SHA-256 {})",
            if verdict.is_ok() { "PASS" } else { "FAIL" },
            g.c.category,
            show(m.goal_frames),
            r.as_ref().map_or_else(|e| e.clone(), |r| show(r.mesen_goal_frames)),
            path.display(),
            &m.sha256()[..16]
        );
        if let Err(e) = verdict {
            failed.push(format!("{}: {e}", g.c.category));
        }
    }
    if !failed.is_empty() {
        return Err(format!("MesenCE completion gate: {} of {} completions failed:\n  {}", failed.len(), games.len(), failed.join("\n  ")));
    }
    println!(
        "MESEN COMPLETION GATE PASSED: {n}/{n} cold-start completion movies complete on the same frame in MesenCE {} with every rule kept ({:.1} s, tool-assisted).",
        crate::ci::MESENCE_VERSION,
        t0.elapsed().as_secs_f64(),
        n = games.len()
    );
    Ok(())
}
