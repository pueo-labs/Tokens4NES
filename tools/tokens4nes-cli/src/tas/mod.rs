//! Tool-assisted speedrun toolset (issue #83): observe a ROM, search for fast
//! routes with savestates, record verifiable movies and replay them.
//!
//! Bring your own ROM: nothing here includes or downloads a ROM. Tests use a
//! cartridge assembled in the test code and CI uses this repository's own
//! builds. Every result is tool-assisted by construction and is labelled so in
//! the movie file and every report.

pub mod bench;
pub mod completion;
pub mod goal;
pub mod mesen_check;
pub mod movie;
pub mod observe;
pub mod planner;
pub mod search;

use crate::nes_emu::machine::{Machine, EMU_CORE};
use goal::Goal;
use movie::Movie;
use search::{Method, Problem};
use std::fs;
use std::path::{Path, PathBuf};

pub const USAGE: &str = "\
  observe <rom> [--frames N] [--seed S] [--samples K] [--prefix-events \"F:M ...\"] [--battery FILE]
          [--watch LO-HI] [--diff A:B] [--out report.md]
            Probe a ROM: lag frames, RAM watch and diff, discovered variables (tool-assisted)
  route <rom> --goal SPEC | --category NAME [--method go-explore|beam|random] [--budget FRAMES] [--seed S] [--horizon N]
          [--window W] [--observe-frames N] [--observe-seed S] [--battery FILE] [--out movie.t4m] [--planner http://127.0.0.1:PORT]
            Savestate search to a goal or a completion category, frame-window optimization
            (--window 0 stops at the first route and keeps it as found), verified movie
  route bench [--seeds N] [--budget FRAMES] [--out report.md]
            Completion rate per method from a cold start at equal emulated frames
  route smoke
            Seconds-long deterministic check of snapshot, movie, observe and search on built ROMs
  route mesen-gate --mesen PATH
            Go-Explore completes each headline cartridge from a cold start, and MesenCE must reach
            that completion on the same frame with every rule kept
  movie record <rom> --events \"F:M ...\" --frames N [--goal SPEC | --category NAME] [--battery FILE] [--interval N] --out FILE
  movie replay <movie> <rom> [--battery FILE] [--screenshot out.png]
  movie verify <movie> <rom> [--battery FILE]
            Bit-exact movie replay from power-on against every recorded hash
  movie mesen-check <movie> <rom> --mesen PATH [--battery FILE]
            Replay a movie in MesenCE through the generic driver and judge its goal in Rust
";

struct Args {
    positional: Vec<String>,
    flags: Vec<(String, String)>,
}

impl Args {
    fn parse(args: &[String], switches: &[&str]) -> Result<Args, String> {
        let (mut positional, mut flags) = (Vec::new(), Vec::new());
        let mut it = args.iter();
        while let Some(a) = it.next() {
            if let Some(name) = a.strip_prefix("--") {
                if switches.contains(&name) {
                    flags.push((name.to_string(), String::new()));
                } else {
                    let v = it.next().ok_or_else(|| format!("--{name} needs a value"))?;
                    flags.push((name.to_string(), v.clone()));
                }
            } else {
                positional.push(a.clone());
            }
        }
        Ok(Args { positional, flags })
    }
    fn get(&self, name: &str) -> Option<&str> {
        self.flags.iter().rev().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
    fn num<T: std::str::FromStr>(&self, name: &str, default: T) -> Result<T, String> {
        self.get(name).map_or(Ok(default), |v| v.parse().map_err(|_| format!("--{name}: bad number '{v}'")))
    }
    fn only(&self, known: &[&str]) -> Result<(), String> {
        match self.flags.iter().find(|(k, _)| !known.contains(&k.as_str())) {
            Some((k, _)) => Err(format!("unknown flag --{k}\n{USAGE}")),
            None => Ok(()),
        }
    }
    fn pos(&self, i: usize, what: &str) -> Result<&str, String> {
        self.positional.get(i).map(String::as_str).ok_or_else(|| format!("missing {what}\n{USAGE}"))
    }
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn battery(a: &Args) -> Result<Option<Vec<u8>>, String> {
    a.get("battery").map(read).transpose()
}

fn write(path: &str, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = Path::new(path).parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    fs::write(path, bytes).map_err(|e| format!("{path}: {e}"))
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The identity line printed beside every reported time.
pub fn identity(rom_sha: &str, movie_sha: &str) -> String {
    format!(
        "ROM SHA-256 {rom_sha}, movie SHA-256 {movie_sha}, tokens4nes-cli {} core {EMU_CORE} commit {}",
        env!("CARGO_PKG_VERSION"),
        movie::tool_commit()
    )
}

pub fn cmd_movie(args: &[String]) -> Result<(), String> {
    let (verb, rest) = args.split_first().ok_or_else(|| format!("movie needs record, replay or verify\n{USAGE}"))?;
    let a = Args::parse(rest, &["trace"])?;
    match verb.as_str() {
        "record" => {
            a.only(&["events", "frames", "goal", "category", "battery", "interval", "out"])?;
            let rom_path = a.pos(0, "ROM path")?;
            let rom = read(rom_path)?;
            let frames: u32 = a.num("frames", 0)?;
            if frames == 0 {
                return Err("movie record needs --frames N".into());
            }
            let events = movie::parse_events(a.get("events").unwrap_or(""))?;
            let (goal, category) = if a.get("goal").is_none() && a.get("category").is_none() {
                (None, None)
            } else {
                let (g, c, _) = goal_or_category(&a, &file_name(rom_path))?;
                (Some(g), c)
            };
            let bat = battery(&a)?;
            let mut m = Movie::record(&rom, &file_name(rom_path), bat.as_deref(), movie::events_to_inputs(&events, frames), goal.as_ref(), a.num("interval", 60)?)?;
            m.category = category.map(str::to_string);
            if category.is_some() {
                // Report the broken rule or missing completion now rather than at the next verify.
                m.verify(&rom, bat.as_deref())?;
            }
            let out = a.get("out").ok_or("movie record needs --out FILE")?;
            write(out, m.to_text().as_bytes())?;
            println!("Recorded {out}: {frames} frames, {} lag frames, goal {} (tool-assisted)", m.lag_frames, goal_text(m.goal_frames));
            println!("  {}", identity(&m.rom_sha256, &m.sha256()));
            Ok(())
        }
        "replay" | "verify" => {
            a.only(&["battery", "screenshot"])?;
            let text = fs::read_to_string(a.pos(0, "movie path")?).map_err(|e| format!("movie: {e}"))?;
            let m = Movie::parse(&text)?;
            let rom = read(a.pos(1, "ROM path")?)?;
            let bat = battery(&a)?;
            if verb == "verify" {
                let goal_frames = m.verify(&rom, bat.as_deref())?;
                println!(
                    "Movie verified bit for bit: {} frames, {} checks and final RAM, PRG-RAM, frame and state hashes match; goal {} (tool-assisted)",
                    m.inputs.len(),
                    m.checks.len(),
                    goal_text(goal_frames)
                );
                if let Some(c) = &m.category {
                    println!("  category {c}: completed with every rule kept");
                }
            } else {
                let mut machine = Machine::open(&rom, bat.as_deref())?;
                let goal = m.goal.as_deref().map(Goal::parse).transpose()?;
                let mut reached = None;
                for &mask in &m.inputs {
                    machine.step(mask)?;
                    if reached.is_none() && goal.as_ref().is_some_and(|g| g.holds(&machine)) {
                        reached = Some(machine.frame());
                    }
                }
                if let Some(png) = a.get("screenshot") {
                    crate::nes_emu::write_png_rgb24(Path::new(png), &machine.pixels())?;
                }
                let text = machine.screen_text();
                println!("Replayed {} frames; goal {} (tool-assisted)", m.inputs.len(), goal_text(reached));
                println!("  screen: {}", text.split_whitespace().collect::<Vec<_>>().join(" "));
                if sha_of(&rom) != m.rom_sha256 {
                    println!("  warning: ROM SHA-256 differs from the movie's; use movie verify for a verdict");
                }
            }
            println!("  {}", identity(&m.rom_sha256, &m.sha256()));
            Ok(())
        }
        "mesen-check" => {
            a.only(&["battery", "mesen", "trace"])?;
            let text = fs::read_to_string(a.pos(0, "movie path")?).map_err(|e| format!("movie: {e}"))?;
            let m = Movie::parse(&text)?;
            let rom_path = a.pos(1, "ROM path")?;
            let rom = read(rom_path)?;
            let bat = battery(&a)?;
            let mesen = a.get("mesen").ok_or("movie mesen-check needs --mesen PATH")?;
            if a.get("trace").is_some() {
                let theirs = mesen_check::trace(Path::new(mesen), Path::new(rom_path), bat.as_deref(), &m)?;
                let mine = mesen_check::our_trace(&rom, bat.as_deref(), &m)?;
                let c = mesen_check::compare_traces(&mine, &theirs, 24);
                println!("MesenCE {} RAM trace over {} frames (tool-assisted movie):", crate::ci::MESENCE_VERSION, m.inputs.len());
                println!("  {} frames differ only in bytes written by the instruction in flight at the frame end", c.in_flight_frames);
                println!("  {}", identity(&m.rom_sha256, &m.sha256()));
                return match c.divergence {
                    None => {
                        println!("  no RAM divergence beyond the instruction in flight");
                        Ok(())
                    }
                    Some((f, diff)) => {
                        println!("  first RAM divergence after frame {f} (address: this emulator / MesenCE):");
                        for (addr, x, y) in diff {
                            println!("    ${addr:04X}: {x:02X} / {y:02X}");
                        }
                        Err("RAM traces diverge".into())
                    }
                };
            }
            // This emulator first: a movie that does not verify here is not worth a second opinion.
            let ours = m.verify(&rom, bat.as_deref())?;
            let r = mesen_check::run(Path::new(mesen), Path::new(rom_path), bat.as_deref(), &m)?;
            println!("MesenCE {} cross-check (tool-assisted movie):", crate::ci::MESENCE_VERSION);
            println!("  this emulator: goal {}", goal_text(ours));
            println!("  MesenCE:       goal {}", goal_text(r.mesen_goal_frames));
            if !r.skipped.is_empty() {
                println!("  checked in this emulator only: {}", r.skipped.join(", "));
            }
            println!("  {}", identity(&m.rom_sha256, &m.sha256()));
            mesen_check::same_goal_frame(ours, r.mesen_goal_frames)
        }
        other => Err(format!("unknown movie verb '{other}'\n{USAGE}")),
    }
}

fn sha_of(bytes: &[u8]) -> String {
    crate::nes2::sha256_hex(bytes)
}

fn goal_text(f: Option<u32>) -> String {
    f.map_or("not reached".into(), |f| format!("reached after {f} frames ({:.3} s at 60.0988 Hz)", f64::from(f) / 60.0988))
}

fn parse_range(s: &str) -> Result<(u16, u16), String> {
    let (lo, hi) = s.split_once('-').unwrap_or((s, s));
    Ok((goal::parse_number(lo)? as u16, goal::parse_number(hi)? as u16))
}

pub fn cmd_observe(args: &[String]) -> Result<(), String> {
    let a = Args::parse(args, &[])?;
    a.only(&["frames", "seed", "samples", "horizon", "prefix-events", "battery", "watch", "diff", "out"])?;
    let rom = read(a.pos(0, "ROM path")?)?;
    let bat = battery(&a)?;
    let mut cfg = observe::Config {
        frames: a.num("frames", 1800)?,
        seed: a.num("seed", 1)?,
        samples: a.num("samples", 24)?,
        horizon: a.num("horizon", 12)?,
        prefix: Vec::new(),
    };
    if let Some(ev) = a.get("prefix-events") {
        let events = movie::parse_events(ev)?;
        let end = events.iter().map(|e| e.0 + 1).max().unwrap_or(0);
        cfg.prefix = movie::events_to_inputs(&events, end);
    }
    let obs = observe::observe(&rom, bat.as_deref(), &cfg)?;
    let mut report = obs.report();
    if let Some(w) = a.get("watch") {
        let (lo, hi) = parse_range(w)?;
        report += &format!("\n## RAM watch ${lo:04X}-${hi:04X}\n\n");
        let changes = obs.watch(lo, hi);
        for (f, addr, old, new) in changes.iter().take(400) {
            report += &format!("- frame {f}: ${addr:04X} {old:02X} -> {new:02X} (pad {})\n", movie::mask_text(obs.inputs[*f as usize]));
        }
        if changes.len() > 400 {
            report += &format!("- ... {} more changes\n", changes.len() - 400);
        }
    }
    if let Some(d) = a.get("diff") {
        let (x, y) = d.split_once(':').ok_or("--diff needs A:B frames")?;
        let (x, y) = (goal::parse_number(x)?, goal::parse_number(y)?);
        report += &format!("\n## RAM diff after frame {x} and after frame {y}\n\n");
        for (addr, old, new) in obs.diff(x, y)? {
            report += &format!("- ${addr:04X}: {old:02X} -> {new:02X}\n");
        }
    }
    match a.get("out") {
        Some(out) => {
            write(out, report.as_bytes())?;
            println!("Wrote {out}: {} candidate variables, {} lag frames", obs.candidates.len(), obs.lag_ranges().iter().map(|r| r.1 - r.0 + 1).sum::<u32>());
        }
        None => print!("{report}"),
    }
    Ok(())
}

pub struct RouteResult {
    pub goal_frames: u32,
    pub movie: Movie,
    pub search_frames: u64,
    pub cells: usize,
    pub optimize_passes: u32,
    pub actions: Vec<u8>,
    pub optimize_frames: u64,
    pub observe_frames: u64,
    pub searched_goal_frames: u32,
}

/// Observe, search, optimize, record and verify. Returns None if no route was found.
#[allow(clippy::too_many_arguments)]
pub fn route(
    rom: &[u8],
    rom_name: &str,
    bat: Option<&[u8]>,
    goal: &Goal,
    category: Option<&str>,
    method: Method,
    budget: u64,
    seed: u64,
    horizon: u32,
    window: usize,
    observe_frames: u32,
    observe_seed: u64,
) -> Result<Option<RouteResult>, String> {
    // The probe has its own seed so a sweep over search seeds compares searches, not observations.
    let obs = observe::observe(rom, bat, &observe::Config { frames: observe_frames, seed: observe_seed, ..Default::default() })?;
    let live = if obs.live_buttons == 0 { 0xFF } else { obs.live_buttons };
    let p = Problem {
        rom,
        battery: bat,
        goal: goal.clone(),
        horizon,
        actions: (0..8).map(|b| 0x80u8 >> b).filter(|m| live & m != 0).collect(),
        cell_vars: obs.cell_vars(observe::CELL_VARS),
        stop_at_first: window == 0,
    };
    let found = search::search(&p, method, budget, seed)?;
    let Some(searched) = found.goal_frames else { return Ok(None) };
    // window 0: keep the found route as is.
    let opt = if window == 0 {
        search::Optimized { goal_frames: searched, inputs: found.inputs.clone(), passes: 0, frames_used: 0 }
    } else {
        search::optimize(&p, &found.inputs, window, budget.clamp(20_000, 400_000))?
    };
    let mut movie = Movie::record(rom, rom_name, bat, opt.inputs.clone(), Some(goal), 60)?;
    movie.category = category.map(str::to_string);
    let verified = movie.verify(rom, bat)?;
    if verified != Some(opt.goal_frames) {
        return Err(format!("route reaches the goal at {verified:?}, expected {}", opt.goal_frames));
    }
    Ok(Some(RouteResult {
        goal_frames: opt.goal_frames,
        movie,
        search_frames: found.frames_used,
        cells: found.cells,
        optimize_passes: opt.passes,
        actions: p.actions.clone(),
        optimize_frames: opt.frames_used,
        observe_frames: obs.emulated_frames,
        searched_goal_frames: searched,
    }))
}

/// `--goal SPEC` or `--category NAME` (exactly one), with the category's search horizon.
fn goal_or_category(a: &Args, rom_name: &str) -> Result<(Goal, Option<&'static str>, u32), String> {
    match (a.get("goal"), a.get("category")) {
        (Some(g), None) => Ok((Goal::parse(g)?, None, 1200)),
        (None, Some(name)) => {
            let c = completion::find(name).ok_or_else(|| {
                format!("unknown category '{name}'; known: {}", completion::COMPLETIONS.iter().map(|c| c.category).collect::<Vec<_>>().join(", "))
            })?;
            if !c.roms.contains(&rom_name) {
                return Err(format!("category {name} is defined for {}, not {rom_name}", c.roms.join(" or ")));
            }
            Ok((Goal::parse(c.goal)?, Some(c.category), c.horizon))
        }
        _ => Err("give exactly one of --goal SPEC or --category NAME".into()),
    }
}

pub fn cmd_route(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("bench") => return bench::cmd_bench(&args[1..]),
        Some("smoke") => return bench::smoke(Path::new(".")),
        Some("mesen-gate") => {
            let a = Args::parse(&args[1..], &[])?;
            a.only(&["mesen"])?;
            let mesen = a.get("mesen").ok_or("route mesen-gate needs --mesen PATH")?;
            return bench::mesen_gate(Path::new("."), Path::new(mesen));
        }
        _ => {}
    }
    let a = Args::parse(args, &[])?;
    a.only(&["goal", "category", "method", "budget", "seed", "horizon", "window", "observe-frames", "observe-seed", "battery", "out", "planner"])?;
    planner::open(a.get("planner"))?;
    let rom_path = a.pos(0, "ROM path")?;
    let rom = read(rom_path)?;
    let bat = battery(&a)?;
    let (goal, category, horizon) = goal_or_category(&a, &file_name(rom_path))?;
    let method = Method::parse(a.get("method").unwrap_or("go-explore"))?;
    let (budget, seed) = (a.num("budget", 60_000u64)?, a.num("seed", 1u64)?);
    let r = route(&rom, &file_name(rom_path), bat.as_deref(), &goal, category, method, budget, seed, a.num("horizon", horizon)?, a.num("window", 16)?, a.num("observe-frames", 900)?, a.num("observe-seed", 1)?)?;
    let Some(r) = r else {
        return Err(format!("{} found no route to {} within {budget} frames (seed {seed})", method.name(), goal.spec()));
    };
    let out = a.get("out").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(format!("build/route-{}.t4m", file_name(rom_path))));
    write(&out.display().to_string(), r.movie.to_text().as_bytes())?;
    println!("Tool-assisted route to {}", goal.spec());
    println!(
        "  {} (seed {seed}): {} frames found, {} after frame-window optimization ({:.3} s)",
        method.name(),
        r.searched_goal_frames,
        r.goal_frames,
        f64::from(r.goal_frames) / 60.0988
    );
    println!(
        "  actions {}; {} search cells; {} optimizer passes",
        r.actions.iter().map(|&m| movie::mask_text(m).replace('.', "")).collect::<Vec<_>>().join(" "),
        r.cells,
        r.optimize_passes
    );
    println!("  emulated frames: observe {}, search {}, optimize {}", r.observe_frames, r.search_frames, r.optimize_frames);
    println!("  movie {} verified bit for bit", out.display());
    println!("  {}", identity(&r.movie.rom_sha256, &r.movie.sha256()));
    Ok(())
}
