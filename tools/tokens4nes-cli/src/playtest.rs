//! Zero-Cost Pure-Rust Playtest, Rough-Edge Fuzzer & Evolutionary Speedrun Bench (Issue #25).
//!
//! 100% offline, zero cloud/API/model spend, zero Python:
//!   - `tokens4nes-cli playtest`: deterministic graph coverage + rough-edge controller fuzzer
//!     on Midnight Signal (all 4 2x2 routes, 1-frame tap phase sweep across 8 frame offsets,
//!     held START across boot, held B, Inspector+skip, cancel/restart, planted-bug self-test).
//!   - `tokens4nes-cli speedrun`: compares scripted baseline vs seeded random mutation vs
//!     archive-guided milestone search (MAP-Elites style) under equal emulated-frame budgets
//!     on Midnight Signal (MODEL OFF fastest legal Ending 1) and Comet Dispatch (score >= 30/30
//!     constrained completion), with strict legality checks & wrong-ending/low-score rejects.

mod recovery;
use crate::nes2::sha256_hex;
use crate::nes_emu::{run_nes_rom, RunConfig, NTSC_VBLANK_BUDGET};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Instant;

struct XorShift64(u64);

impl XorShift64 {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed })
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn range(&mut self, lo: u32, hi_incl: u32) -> u32 {
        if hi_incl <= lo {
            return lo;
        }
        lo + ((self.next() % ((hi_incl - lo + 1) as u64)) as u32)
    }
}

#[derive(Clone)]
struct PadSpan {
    gap: u32,
    mask: u8,
    hold: u32,
}

fn spans_to_events(spans: &[PadSpan]) -> (Vec<(u32, u8)>, u32) {
    let mut ev = Vec::with_capacity(spans.len() * 2);
    let mut f = 0u32;
    for s in spans {
        f = f.saturating_add(s.gap);
        ev.push((f, s.mask));
        f = f.saturating_add(s.hold.max(1));
        ev.push((f, 0x00));
    }
    (ev, f)
}

/// The same script is replayed in MesenCE and under seeded cold boots.
/// Keep the original tap times for parity, independent of fuzzer mutations.
struct KitRoute<'a> {
    cart: &'a str,
    route: &'a str,
    frames: u32,
    prompt: &'a str,
    taps: Vec<(u32, u8)>,
    screen: &'a str,
}

impl<'a> KitRoute<'a> {
    fn parse(row: &'a str) -> Result<Self, String> {
        let fields: Vec<_> = row.split('|').collect();
        let [cart, route, frames, prompt, controls, screen] = fields.as_slice() else {
            return Err(format!("invalid kit route {row}"));
        };
        let frames: u32 = frames
            .parse()
            .map_err(|_| format!("invalid frame bound: {row}"))?;
        if !matches!(*route, "live" | "cancel" | "authored")
            || cart.is_empty()
            || screen.trim().is_empty()
            || controls.trim().is_empty()
            || frames > 100_000
            || prompt.is_empty()
            || (*route == "live") == (*prompt == "-")
        {
            return Err(format!("incomplete kit route: {row}"));
        }
        let mut taps = Vec::new();
        let mut release = 0;
        for tap in controls.split_whitespace() {
            let (frame, mask) = tap.split_once(':').ok_or("missing input separator")?;
            let frame: u32 = frame.parse().map_err(|_| "invalid input frame")?;
            let mask = u8::from_str_radix(mask, 16).map_err(|_| "invalid input mask")?;
            if frame <= release
                || frame >= frames.saturating_sub(2)
                || mask == 0
                || mask & 3 == 3
                || mask & 12 == 12
            {
                return Err(format!("unplayable kit tap {tap} in {row}"));
            }
            release = frame + 2;
            taps.push((frame, mask));
        }
        if *route == "cancel" && release < 35 {
            return Err(format!("missing cancellation window in {row}"));
        }
        Ok(Self {
            cart,
            route,
            frames,
            prompt,
            taps,
            screen,
        })
    }

    fn expected(
        &self,
        reference: &mut crate::ref_model::IntTransformer,
    ) -> Result<Vec<(usize, u16, u16)>, String> {
        if self.route != "live" {
            return Ok(vec![]);
        }
        if self.cart.starts_with("idea_forge") {
            return crate::idea_forge::cart::live_tokens(self.prompt);
        }
        let mut ids = vec![1];
        for id in self.prompt.split(',') {
            let id: usize = id.parse().map_err(|_| "invalid prompt")?;
            if id >= 512 || ids.len() >= 64 {
                return Err(format!("prompt out of range for {}", self.cart));
            }
            ids.push(id);
        }
        Ok(reference.expected_tuples(&ids, 4))
    }

    fn seeded(
        &self,
        rom: &Path,
        reference: &mut crate::ref_model::IntTransformer,
    ) -> Result<(), String> {
        let expected = self.expected(reference)?;
        let events: Vec<_> = self
            .taps
            .iter()
            .flat_map(|&(f, m)| [(f, m), (f + 2, 0)])
            .collect();
        let mut clean = None;
        let frames = self.frames;
        let image = fs::read(rom).map_err(|e| format!("{}: {e}", rom.display()))?;
        for seed in [None, Some(0), Some(42), Some(0xdeadbeef)] {
            let sram_in = seed.filter(|_| image.get(6).is_some_and(|flags| flags & 2 != 0)).map(|s| {
                let mut bytes = vec![0; crate::save::SAV_BYTES];
                crate::nes_emu::power_fill(&mut (s ^ 0xa55a), &mut bytes);
                bytes
            });
            let label = format!("{} {} seed {seed:?}", self.cart, self.route);
            let result = crate::nes_emu::run_nes_image(
                &image,
                RunConfig {
                    power_seed: seed,
                    sram_in,
                    pad_events: events.clone(),
                    max_frames: frames,
                    capture_frame_at: Some(frames),
                    ..Default::default()
                },
            )
            .map_err(|e| format!("{label}: {e}"))?;
            let got: Vec<_> = result.tokens.iter().map(|t| (t.pos, t.id, t.crc)).collect();
            if got != expected {
                return Err(format!("{label}: tuples {got:?} differ from {expected:?}"));
            }
            let lifecycle = match self.route {
                "cancel" => result.saw_busy && result.saw_cancel,
                "live" => !got.is_empty(),
                _ => !result.saw_busy,
            };
            if !lifecycle
                || result.max_nmi_cyc > NTSC_VBLANK_BUDGET
                || !String::from_utf8_lossy(&result.nametable[..960]).contains(self.screen)
            {
                return Err(format!(
                    "{label}: expected {}, lifecycle {lifecycle}, NMI {}",
                    self.screen, result.max_nmi_cyc
                ));
            }
            let pixels = result
                .captured_fb
                .ok_or_else(|| format!("{label}: missing frame {frames}"))?;
            if let Some(ref original) = clean {
                if original != &pixels {
                    return Err(format!(
                        "{label}: pixels differ from clean boot at frame {frames}"
                    ));
                }
            } else {
                clean = Some(pixels);
            }
        }
        Ok(())
    }
}
fn routes() -> impl Iterator<Item = &'static str> {
    include_str!("../../../test/emu/kit-routes.txt")
        .lines()
        .filter(|row| !row.is_empty() && !row.starts_with('#'))
}

fn reset_live_jobs(root: &Path, json: bool) -> Result<(), String> {
    let mut failures = Vec::new();
    for row in routes() {
        let case = KitRoute::parse(row)?;
        if case.route == "live" {
            let rom = root.join("build").join(crate::kit_rom_name(case.cart));
            if let Err(e) = crate::nes_emu::gallery::live_reset(&rom, &case.taps) {
                failures.push(format!("{}: {e}", case.cart));
            } else if !json {
                println!("  [PASS] {}: reset during live generation", case.cart);
            }
        }
    }
    if !failures.is_empty() {
        return Err(failures.join("\n"));
    }
    Ok(())
}

fn fuzz_kit_routes(root: &Path, json: bool) -> Result<(usize, usize), String> {
    use std::collections::BTreeMap;
    let mut reference = crate::ref_model::IntTransformer::load(&root.join("tables"))?;
    let mut seen = std::collections::BTreeSet::new();
    let mut totals = BTreeMap::new();
    let mut failed = Vec::new();
    reset_live_jobs(root, json)?;
    for row in routes() {
        let case = KitRoute::parse(row)?;
        if !seen.insert((case.cart, case.route)) {
            return Err(format!("duplicate kit route {row}"));
        }
        let rom = root.join("build").join(crate::kit_rom_name(case.cart));
        case.seeded(&rom, &mut reference)?;
        if !json {
            println!("  [PASS] {} {}: clean and three seeded controller replays", case.cart, case.route);
        }
        let KitRoute { ref cart, ref route, frames, taps, screen, .. } = case;
        if *route == "live" {
            continue;
        }
        let mut rng = XorShift64::new(row.bytes().fold(5381u64, |h, b| h.wrapping_mul(33) ^ u64::from(b)));
        for phase in (0..3).chain((*route == "cancel").then_some(3)).chain(4..8) {
            let mut events = vec![(1, 0x40), (196, 0)];
            for &(frame, mask) in &taps {
                // Keep action windows legal while varying each tap independently.
                let jitter = if phase >= 4 { rng.range(0, 2) } else { phase };
                let hold = if phase >= 4 { rng.range(1, 3) } else { 1 + phase };
                let start = frame + jitter;
                events.extend([(start, mask), (start + hold, 0)]);
            }
            if phase == 3 {
                let cancel_frame = taps.last().ok_or("missing cancel tap")?.0;
                events.extend([(cancel_frame - 32, 0x20), (cancel_frame - 30, 0)]);
            }
            events.sort_by_key(|tap| tap.0);
            let result = run_nes_rom(
                &rom,
                RunConfig {
                    pad_events: events,
                    max_frames: frames + phase,
                    ..Default::default()
                },
            )?;
            let visible = String::from_utf8_lossy(&result.nametable[..960]);
            let screen = match (*cart, phase) {
                ("notice_board", 3) => "POSTS: ARCHIVE BOARD",
                ("intermission_club" | "intermission_club_mmc5", 3) => "ROOM: AFTER HOURS",
                ("museum", 3) => "CURATOR: OFF (AUTHORED NOTE)",
                ("signal_chat" | "signal_chat_mmc5", 3) => "MARA: SCRIPTED MODE SEL:LIVE",
                _ => screen,
            };
            let lifecycle = if *route == "cancel" {
                result.saw_busy && result.saw_cancel
            } else {
                !result.saw_busy
            };
            if !lifecycle
                || !visible.contains(screen)
                || !result.tokens.is_empty()
                || result.max_nmi_cyc > NTSC_VBLANK_BUDGET
            {
                failed.push(format!("{cart} {route}, pad phase {phase}: expected {screen}, observed {} tokens, NMI {} cycles; {visible}", result.tokens.len(), result.max_nmi_cyc));
            }
            let entry = totals.entry(*cart).or_insert((0, 0));
            entry.0 += 1;
            entry.1 = entry.1.max(result.max_nmi_cyc);
        }
    }
    if !failed.is_empty() {
        return Err(failed.join("\n"));
    }
    for cart in totals.keys() {
        let required: &[&str] = match *cart {
            "tin_roof" | "second_shift" => &["authored"],
            "pulse_deck" | "pi_harness" => &["live", "cancel"],
            _ => &["live", "cancel", "authored"],
        };
        for route in required {
            if !seen.contains(&(*cart, *route)) {
                return Err(format!("missing {cart} {route} controller replay"));
            }
        }
    }
    let mut expected = std::collections::BTreeSet::new();
    for target in crate::ALL_TARGETS {
        let (source,_,rom) = crate::target_spec(target)?;
        if source.starts_with("examples/") {expected.insert(rom.to_string());}
    }
    let observed = totals.keys().map(|cart|crate::kit_rom_name(cart)).collect();
    if expected != observed {
        return Err(format!("cartridge graph coverage mismatch: expected {expected:?}, observed {observed:?}"));
    }
    if !json {
        for (name, (cases, nmi)) in &totals {
            println!("  [PASS] {name}: {cases} controller variations, worst NMI {nmi} cycles");
        }
    }
    Ok((totals.values().map(|(cases, _)| *cases).sum(), seen.len()))
}

fn check_title_clocks(root: &Path, json: bool) -> Result<Vec<serde_json::Value>, String> {
    let mut rows = Vec::new();
    for (suffix, locale, mapper) in [("sxrom", "en", 1), ("mmc5", "en", 5), ("ja_sxrom", "ja", 1)] {
        let path = root.join(format!("build/midnight_signal_{suffix}.nes"));
        let raw = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let report = crate::nes2::verify_nes2_bytes(suffix, &raw)?;
        if !report.supported_profile || report.mapper != mapper {
            return Err(format!("unexpected board or timing for {suffix}"));
        }
        // Discard the partial power-on frame. Measure between PPU events,
        // independent of the CPU instruction crossing either boundary.
        let result = crate::nes_emu::run_nes_image(&raw, RunConfig { max_frames: 601, record_apu: true, ..Default::default() })?;
        let starts = &result.frame_starts;
        if starts.len() != 601 || starts.windows(2).any(|w| !matches!(w[1] - w[0], 29780 | 29781)) {
            return Err(format!("{suffix}: expected 600 complete NTSC frames"));
        }
        let cycles = starts[600] - starts[0];
        // At most 300 odd-frame skips, one dot each, three dots per CPU cycle.
        if !(17_868_300..=17_868_400).contains(&cycles) {
            return Err(format!("{suffix}: unexpected NTSC clock span {cycles}"));
        }
        let seconds = cycles as f64 / crate::nes_emu::NTSC_CLOCK_HZ;
        if !json {
            println!("  [PASS] {locale} {suffix} NTSC title: 600 frames, {cycles} cycles, {seconds:.6} s");
        }
        rows.push(serde_json::json!({
            "rom_sha256":report.rom_sha256, "locale":locale, "mapper":mapper, "region":report.region,
            "frames":600, "cycles":cycles, "emulated_seconds":seconds
        }));
    }
    Ok(rows)
}

pub fn run_playtest_suite(repo_root: &Path, json: bool) -> Result<(), String> {
    let recovery = serde_json::Value::Array(recovery::verify(repo_root, json)?);
    let ms_rom = repo_root.join("build/midnight_signal_sxrom.nes");
    if !ms_rom.exists() {
        return Err("Build midnight_signal_sxrom.nes first (`tokens4nes-cli build-all`)".to_string());
    }
    let rom_sha = sha256_hex(&fs::read(&ms_rom).map_err(|e| e.to_string())?);
    let t0 = Instant::now();

    if !json {
        println!("=== Wave 23 (#25): Zero-Cost Rust Playtest & Rough-Edge Harness ===");
        println!("  Target ROM SHA-256: {}", rom_sha);
    }

    // 1. Full 2x2 Narrative Graph Coverage (MODEL OFF)
    let routes: [(&str, u8, u8, &str, &str); 4] = [
        ("T0_E0", 0, 0, "CORRECTION FILED", "1984 VOICE STAMP"),
        ("T0_E1", 0, 1, "RAW ENTRY KEPT", "1984 VOICE STAMP"),
        ("T1_E0", 1, 0, "CORRECTION FILED", "OLD MAINT CADENCE"),
        ("T1_E1", 1, 1, "RAW ENTRY KEPT", "OLD MAINT CADENCE"),
    ];
    let mut worst_nmi = 0u64;
    for &(label, twist, end_idx, exp_hdr, exp_ev) in &routes {
        let mut ev = vec![
            (210, 0x08), (212, 0x00), // MODEL OFF
            (225, 0x80), (227, 0x00), // Tune In -> Act 1
        ];
        if twist == 1 {
            ev.push((240, 0x04));
            ev.push((242, 0x00));
        }
        ev.push((255, 0x80));
        ev.push((257, 0x00)); // Confirm Act 1 -> Listen
        ev.push((280, 0x80));
        ev.push((282, 0x00)); // Continue -> Act 2
        if end_idx == 1 {
            ev.push((295, 0x04));
            ev.push((297, 0x00));
        }
        ev.push((310, 0x80));
        ev.push((312, 0x00)); // Confirm Act 2 -> Ending

        let r = run_nes_rom(
            &ms_rom,
            RunConfig {
                max_frames: 340,
                pad_events: ev,
                ..Default::default()
            },
        )?;
        worst_nmi = worst_nmi.max(r.max_nmi_cyc);
        let nt = String::from_utf8_lossy(&r.nametable[0..960]);
        if !nt.contains(exp_hdr) || !nt.contains(exp_ev) {
            return Err(format!(
                "Playtest route {} missing expected text '{}' / '{}'",
                label, exp_hdr, exp_ev
            ));
        }
        if r.max_nmi_cyc > NTSC_VBLANK_BUDGET {
            return Err(format!("Playtest route {} NMI overrun: {}", label, r.max_nmi_cyc));
        }
    }
    if !json {
        println!("  [PASS] 2x2 Narrative Graph Coverage: 4/4 routes distinct & verified (worst_nmi={} cyc)", worst_nmi);
    }

    // 2. Rough-Edge Phase Sweep: 1-frame taps at 8 offsets (+0..+7) + held START + Inspector toggle during wait
    let mut taps_ok = 0usize;
    for phase in 0..8u32 {
        let base = 212 + phase;
        let ev = vec![
            (1, 0x10), (175, 0x00),            // held START across boot must not double-start
            (base, 0x08), (base + 1, 0x00),    // 1-frame tap UP (MODEL OFF)
            (base + 14, 0x80), (base + 15, 0x00), // 1-frame tap A -> Act 1
            (base + 28, 0x04), (base + 29, 0x00), // 1-frame tap DOWN (zero-blank cursor)
            (base + 42, 0x80), (base + 43, 0x00), // 1-frame tap A -> Listen
            (base + 58, 0x20), (base + 59, 0x00), // 1-frame tap SELECT -> Inspector
            (base + 70, 0x20), (base + 71, 0x00), // 1-frame tap SELECT -> Back to Game
            (base + 84, 0x80), (base + 85, 0x00), // 1-frame tap A -> Act 2
            (base + 98, 0x80), (base + 99, 0x00), // 1-frame tap A -> Ending 1
        ];
        let r = run_nes_rom(
            &ms_rom,
            RunConfig {
                max_frames: base + 120,
                pad_events: ev,
                ..Default::default()
            },
        )?;
        worst_nmi = worst_nmi.max(r.max_nmi_cyc);
        let nt = String::from_utf8_lossy(&r.nametable[0..960]);
        if !nt.contains("CORRECTION FILED") || !nt.contains("OLD MAINT CADENCE") {
            return Err(format!("1-frame tap phase sweep failed at offset +{}", phase));
        }
        taps_ok += 1;
    }
    if !json {
        println!("  [PASS] Rough-Edge 1-Frame Tap Sweep (8/8 phases + held-START + Inspector roundtrip): 0 dropped edges");
    }

    // 3. Planted Failure Detection Control: missing Act-2 confirm MUST be flagged by verifier!
    let r_planted = run_nes_rom(
        &ms_rom,
        RunConfig {
            max_frames: 340,
            pad_events: vec![
                (210, 0x08), (212, 0x00),
                (225, 0x80), (227, 0x00),
                (255, 0x80), (257, 0x00),
                (280, 0x80), (282, 0x00),
                // Deliberately omit final A confirm!
            ],
            ..Default::default()
        },
    )?;
    let nt_p = String::from_utf8_lossy(&r_planted.nametable[0..960]);
    if nt_p.contains("CORRECTION FILED") || nt_p.contains("RAW ENTRY KEPT") {
        return Err("Planted missed-confirm control unexpectedly reached an ending!".to_string());
    }
    let clocks = serde_json::Value::Array(check_title_clocks(repo_root, json)?);
    let (kit_cases, kit_routes) = fuzz_kit_routes(repo_root, json)?;
    if !json {
        println!("  [PASS] Planted-Failure Control (omitted Act-2 confirm): accurately rejected as incomplete");
        println!(
            "PLAYTEST HARNESS PASSED (0 model spend, {:.2}s host wall time).",
            t0.elapsed().as_secs_f64()
        );
    } else {
        println!(
            "{{\"schema_version\":\"1.0\",\"command\":\"playtest\",\"status\":\"pass\",\"rom_sha256\":\"{}\",\"routes_verified\":4,\"recovery\":{recovery},\"input_lock_rejected\":true,\"title_clocks\":{clocks},\"kit_pad_variations\":{kit_cases},\"kit_routes_checked_with_three_seeds\":{kit_routes},\"tap_phases_verified\":{},\"dropped_edges\":0,\"planted_failure_caught\":true,\"worst_nmi_cyc\":{},\"host_sec\":{:.3}}}",
            rom_sha,
            taps_ok,
            worst_nmi,
            t0.elapsed().as_secs_f64()
        );
    }
    Ok(())
}

fn eval_midnight_ending1(rom: &Path, spans: &[PadSpan]) -> Result<Option<u32>, String> {
    let (ev, last_f) = spans_to_events(spans);
    let max_f = (last_f + 25).min(450);
    let r = run_nes_rom(
        rom,
        RunConfig {
            max_frames: max_f,
            pad_events: ev,
            ..Default::default()
        },
    )?;
    if r.max_nmi_cyc > NTSC_VBLANK_BUDGET || !r.tokens.is_empty() {
        return Ok(None);
    }
    let nt = String::from_utf8_lossy(&r.nametable[0..960]);
    if nt.contains("CORRECTION FILED") && nt.contains("1984 VOICE STAMP") {
        // Legal verified completion frame = last input frame + 2 rendered frames
        Ok(Some(last_f + 2))
    } else {
        Ok(None)
    }
}

fn eval_comet_score30(rom: &Path, spans: &[PadSpan]) -> Result<Option<(u32, u8)>, String> {
    let (ev, last_f) = spans_to_events(spans);
    let max_f = (last_f + 40).clamp(460, 700);
    let r = run_nes_rom(
        rom,
        RunConfig {
            max_frames: max_f,
            pad_events: ev,
            ..Default::default()
        },
    )?;
    if r.max_nmi_cyc > NTSC_VBLANK_BUDGET || !r.tokens.is_empty() {
        return Ok(None);
    }
    // Check official CD01 SRAM receipt & score >= 30
    let sav = &r.prg_ram[0x0F80..0x0F90];
    if &sav[0..4] == b"CD01" && sav[4] >= 30 {
        Ok(Some((last_f + 2, sav[4])))
    } else {
        Ok(None)
    }
}

pub fn run_speedrun_bench(repo_root: &Path, seed: u64, budget: usize, json: bool) -> Result<(), String> {
    let ms_rom = repo_root.join("build/midnight_signal_sxrom.nes");
    let cd_rom = repo_root.join("build/comet_dispatch_sxrom.nes");
    if !ms_rom.exists() || !cd_rom.exists() {
        return Err("Build midnight_signal_sxrom.nes and comet_dispatch_sxrom.nes first (`tokens4nes-cli build-all`)".to_string());
    }
    let ms_sha = sha256_hex(&fs::read(&ms_rom).map_err(|e| e.to_string())?);
    let cd_sha = sha256_hex(&fs::read(&cd_rom).map_err(|e| e.to_string())?);
    let t0 = Instant::now();
    let eval_budget = budget.clamp(12, 80);

    if !json {
        println!("=== Wave 23 (#25): Zero-Cost Evolutionary Speedrun Bench (seed={}, budget={}) ===", seed, eval_budget);
    }

    // Category 1: Midnight Signal (MODEL OFF) - Fastest Legal Ending 1 ("CORRECTION FILED")
    let baseline_ms = vec![
        PadSpan { gap: 220, mask: 0x08, hold: 3 }, // MODEL OFF
        PadSpan { gap: 20,  mask: 0x80, hold: 3 }, // Tune In -> Act 1
        PadSpan { gap: 20,  mask: 0x80, hold: 3 }, // Answer -> Listen
        PadSpan { gap: 25,  mask: 0x80, hold: 3 }, // Continue -> Act 2
        PadSpan { gap: 20,  mask: 0x80, hold: 3 }, // File Correction -> Ending 1
    ];
    let ms_base_f = eval_midnight_ending1(&ms_rom, &baseline_ms)?
        .ok_or_else(|| "Midnight Signal speedrun baseline failed legality check!".to_string())?;

    // Strategy A: Seeded Random Mutation
    let mut rng_r = XorShift64::new(seed);
    let mut rand_best_f = ms_base_f;
    for _ in 0..eval_budget {
        let mut cand = baseline_ms.clone();
        for s in &mut cand {
            if (rng_r.next() & 1) == 0 {
                let d = rng_r.range(0, 12);
                s.gap = s.gap.saturating_sub(d).max(2);
                s.hold = rng_r.range(1, 2);
            }
        }
        if let Some(f) = eval_midnight_ending1(&ms_rom, &cand)?
            && f < rand_best_f
        {
            rand_best_f = f;
        }
    }

    // Strategy B: Archive-Guided Milestone Search (hill-climb + archive of fastest per prefix-gap bucket)
    let mut rng_a = XorShift64::new(seed ^ 0xA5A5_5A5A);
    let mut archive: HashMap<u32, (u32, Vec<PadSpan>)> = HashMap::new();
    archive.insert(baseline_ms[0].gap / 5, (ms_base_f, baseline_ms.clone()));
    let mut arch_best_f = ms_base_f;
    let mut arch_best_spans = baseline_ms.clone();

    for _ in 0..eval_budget {
        // Sorted: HashMap order is random per process, which made the bench irreproducible.
        let mut keys: Vec<u32> = archive.keys().copied().collect();
        keys.sort_unstable();
        let pick = keys[(rng_a.next() as usize) % keys.len()];
        let mut cand = archive[&pick].1.clone();
        let idx = (rng_a.next() as usize) % cand.len();
        let dec = rng_a.range(1, 14);
        let floor = if idx == 0 { 180 } else { 2 };
        cand[idx].gap = cand[idx].gap.saturating_sub(dec).max(floor);
        cand[idx].hold = 1;
        if let Some(f) = eval_midnight_ending1(&ms_rom, &cand)? {
            let bucket = cand[0].gap / 5;
            let keep = archive.get(&bucket).map(|(bf, _)| f < *bf).unwrap_or(true);
            if keep {
                archive.insert(bucket, (f, cand.clone()));
            }
            if f < arch_best_f {
                arch_best_f = f;
                arch_best_spans = cand;
            }
        }
    }

    // Mandatory cold-boot replay verification of champion!
    let verified_ms_f = eval_midnight_ending1(&ms_rom, &arch_best_spans)?
        .ok_or_else(|| "Champion Midnight Signal speedrun failed cold-boot replay!".to_string())?;
    if verified_ms_f != arch_best_f {
        return Err("Midnight Signal speedrun replay non-deterministic!".to_string());
    }

    // Reject control: wrong-ending path must be rejected (returns None)!
    let bad_ms = vec![
        PadSpan { gap: 220, mask: 0x08, hold: 2 },
        PadSpan { gap: 15,  mask: 0x80, hold: 2 },
        PadSpan { gap: 15,  mask: 0x80, hold: 2 },
        PadSpan { gap: 20,  mask: 0x80, hold: 2 },
        PadSpan { gap: 15,  mask: 0x04, hold: 2 }, // DOWN -> Ending 2!
        PadSpan { gap: 15,  mask: 0x80, hold: 2 },
    ];
    if eval_midnight_ending1(&ms_rom, &bad_ms)?.is_some() {
        return Err("Speedrun reject control failed: Ending 2 accepted as Ending 1!".to_string());
    }

    // Category 2: Comet Dispatch (MODEL OFF) - Score-Constrained Valid Completion (score >= 30)
    let baseline_cd = vec![
        PadSpan { gap: 95,  mask: 0x20, hold: 2 }, // SELECT: MODEL OFF
        PadSpan { gap: 35,  mask: 0x80, hold: 2 }, // Wave 1 match (~f132)
        PadSpan { gap: 6,   mask: 0x04, hold: 2 }, // Lane 1 (~f140)
        PadSpan { gap: 40,  mask: 0x80, hold: 2 }, // Wave 2 match (~f182)
        PadSpan { gap: 6,   mask: 0x04, hold: 2 }, // Lane 2 (~f190)
        PadSpan { gap: 40,  mask: 0x80, hold: 2 }, // Wave 3 match (~f232)
    ];
    let (cd_base_f, cd_score) = eval_comet_score30(&cd_rom, &baseline_cd)?
        .ok_or_else(|| "Comet Dispatch baseline failed score>=30 legality check!".to_string())?;

    let mut cd_best_f = cd_base_f;
    let mut cd_best_spans = baseline_cd.clone();
    for _ in 0..(eval_budget / 2).max(8) {
        let mut cand = cd_best_spans.clone();
        let idx = (rng_a.next() as usize) % cand.len();
        let floor = if idx == 0 { 185 } else { 4 };
        cand[idx].gap = cand[idx].gap.saturating_sub(rng_a.range(1, 8)).max(floor);
        cand[idx].hold = 1;
        if let Some((f, sc)) = eval_comet_score30(&cd_rom, &cand)?
            && sc >= 30 && f < cd_best_f
        {
            cd_best_f = f;
            cd_best_spans = cand;
        }
    }
    // Reject control: stalled Comet run (score 0) MUST be rejected!
    let bad_cd = vec![
        PadSpan { gap: 220, mask: 0x20, hold: 2 },
        PadSpan { gap: 18,  mask: 0x80, hold: 2 },
    ];
    if eval_comet_score30(&cd_rom, &bad_cd)?.is_some() {
        return Err("Comet speedrun reject control failed: incomplete low-score run accepted!".to_string());
    }

    if !json {
        println!(
            "  [PASS] Midnight Signal (MODEL OFF Ending 1) | baseline={}f ({:.2}s) | random={}f | archive={}f ({:.2}s, saved {}f) | archive_cells={}",
            ms_base_f,
            (ms_base_f as f64) / 60.0988,
            rand_best_f,
            arch_best_f,
            (arch_best_f as f64) / 60.0988,
            ms_base_f.saturating_sub(arch_best_f),
            archive.len()
        );
        println!(
            "  [PASS] Comet Dispatch (score >= 30/30 CD01) | baseline={}f (score={}) | best={}f (saved {}f) | low-score reject=OK",
            cd_base_f,
            cd_score,
            cd_best_f,
            cd_base_f.saturating_sub(cd_best_f)
        );
        println!(
            "SPEEDRUN BENCH PASSED (cold-boot verified, 2/2 reject controls OK, {:.2}s host wall time).",
            t0.elapsed().as_secs_f64()
        );
    } else {
        println!(
            "{{\"schema_version\":\"1.0\",\"command\":\"speedrun\",\"status\":\"pass\",\"seed\":{},\"budget\":{},\"midnight_signal\":{{\"rom_sha256\":\"{}\",\"baseline_frames\":{},\"random_frames\":{},\"archive_frames\":{},\"frames_saved\":{},\"archive_cells\":{}}},\"comet_dispatch\":{{\"rom_sha256\":\"{}\",\"baseline_frames\":{},\"best_frames\":{},\"score\":{},\"frames_saved\":{}}},\"reject_controls_ok\":true,\"host_sec\":{:.3}}}",
            seed,
            eval_budget,
            ms_sha,
            ms_base_f,
            rand_best_f,
            arch_best_f,
            ms_base_f.saturating_sub(arch_best_f),
            archive.len(),
            cd_sha,
            cd_base_f,
            cd_best_f,
            cd_score,
            cd_base_f.saturating_sub(cd_best_f),
            t0.elapsed().as_secs_f64()
        );
    }
    Ok(())
}

#[cfg(test)]
mod kit_route_tests {
    use super::KitRoute;

    #[test]
    fn reject_scripts_that_could_pass_without_a_real_press() {
        for row in [
            "game|authored|100|-|1:00|READY",
            "game|authored|100|-|10:80 11:40|READY",
            "game|authored|100|-|99:80|READY",
            "game|cancel|100|-|1:40|READY",
            "game|live|100|-|1:80|READY",
            "game|live|100|385|1:80|",
        ] {
            assert!(KitRoute::parse(row).is_err(), "{row}");
        }
    }
}
