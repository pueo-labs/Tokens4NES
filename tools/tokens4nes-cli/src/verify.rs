//! Pure-Rust end-to-end ROM verification suites.

use crate::nes_emu::{
    run_nes_rom, write_png_rgb24, RunConfig, NTSC_CLOCK_HZ, NTSC_VBLANK_BUDGET,
};
use crate::convert::crc16_ccitt;
use crate::ref_model::{crc16_update_token, IntTransformer, Tokenizer, RECEIPT_PROMPTS};
use std::path::Path;

/// Midnight Signal live prompts (`ms_prompt_twist0` and `ms_prompt_twist1` in
/// src/game/midnight_signal.inc): BOS + " She was" and BOS + " He".
pub const MIDNIGHT_PROMPT_T0: [usize; 3] = [1, 338, 286];
pub const MIDNIGHT_PROMPT_T1: [usize; 2] = [1, 346];

/// The showcase lines must be what the float model says too: greedy float tokens equal the
/// integer oracle's for every live Midnight prompt.
fn check_midnight_float_agreement(repo_root: &Path, iref: &mut IntTransformer) -> Result<(), String> {
    let mut float = crate::ref_model::FloatTransformer::load(&repo_root.join("models/stories260K.bin"))?;
    for prompt in [&MIDNIGHT_PROMPT_T0[..], &MIDNIGHT_PROMPT_T1[..]] {
        let int: Vec<usize> = iref.expected_tuples(prompt, 4).iter().map(|t| t.1 as usize).collect();
        float.reset_cache();
        let mut seq = prompt.to_vec();
        for pos in 0..prompt.len() + 3 {
            let logits = float.forward(seq[pos], pos);
            if pos + 1 >= seq.len() {
                seq.push(logits.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i).unwrap());
            }
        }
        if seq[prompt.len()..] != int[..] {
            return Err(format!("Midnight prompt {prompt:?}: float {:?} differs from integer {int:?}", &seq[prompt.len()..]));
        }
    }
    Ok(())
}

pub fn verify_t1t2(
    repo_root: &Path,
    tok_path: &Path,
    tables_dir: &Path,
    max_tokens: usize,
    check_docs: bool,
) -> Result<(), String> {
    let tok = Tokenizer::load(tok_path)?;
    let mut iref = IntTransformer::load(tables_dir)?;
    let sxrom = repo_root.join("build/tokens4nes_sxrom.nes");
    let mmc5 = repo_root.join("build/tokens4nes_mmc5.nes");

    println!(
        "Running T1 (per-layer) & T2 (per-token + CRC-16) parity on compiled NES 2.0 ROMs (pure Rust):"
    );
    let mut sx_secs = Vec::new();
    let mut m5_secs = Vec::new();

    for (pidx, &(pname, ptext)) in RECEIPT_PROMPTS.iter().enumerate() {
        iref.reset_cache();
        let prompt_ids = tok.encode(ptext, true, false);
        let mut seq = prompt_ids.clone();
        let mut expected_layers: Vec<(u8, u8, Vec<i16>)> = Vec::new();
        let mut expected_tokens: Vec<(usize, u16, u16)> = Vec::new();
        let mut crc = 0xFFFFu16;
        let mut pos = 0usize;
        while expected_tokens.len() < max_tokens {
            let mut dl = Vec::new();
            let logits = iref.forward(seq[pos], pos, Some(&mut dl));
            for (li, vec) in dl.into_iter().enumerate() {
                expected_layers.push((pos as u8, (li + 1) as u8, vec));
            }
            if pos + 1 >= seq.len() {
                let (nxt, _) = iref.sample_next(&logits, 1, 16, 0x1234, &[], false);
                seq.push(nxt);
                crc = crc16_update_token(crc, nxt as u16);
                expected_tokens.push((pos, nxt as u16, crc));
            }
            pos += 1;
        }

        for (label, rom_path, secs_acc) in [
            ("SXROM", &sxrom, &mut sx_secs),
            ("MMC5", &mmc5, &mut m5_secs),
        ] {
            let res = run_nes_rom(
                rom_path,
                RunConfig {
                    target_preset: Some(pidx as u8),
                    max_gen_tokens: max_tokens,
                    expect: expected_tokens.clone(),
                    record_t1: true,
                    ..Default::default()
                },
            )?;
            if res.tokens.len() != expected_tokens.len() {
                return Err(format!(
                    "{} preset {}: expected {} tokens, got {}",
                    label,
                    pname,
                    expected_tokens.len(),
                    res.tokens.len()
                ));
            }
            if res.t1_layers.len() != expected_layers.len() {
                return Err(format!(
                    "{} preset {}: T1 layer count {} != {}",
                    label,
                    pname,
                    res.t1_layers.len(),
                    expected_layers.len()
                ));
            }
            for (i, (got, exp)) in res.t1_layers.iter().zip(expected_layers.iter()).enumerate() {
                if got != exp {
                    return Err(format!(
                        "{} preset {}: T1 layer mismatch at record {} (pos={} layer={})",
                        label, pname, i, exp.0, exp.1
                    ));
                }
            }
            let avg_cyc = res.tokens.iter().map(|t| t.cycles as f64).sum::<f64>()
                / (res.tokens.len() as f64);
            let avg_sec = avg_cyc / NTSC_CLOCK_HZ;
            secs_acc.push(avg_sec);
            let last_crc = res.tokens.last().unwrap().crc;
            println!(
                "  [PASS] {:<5} {:<9} | T1 {}/{} layers exact | T2 {}/{} toks exact | CRC=0x{:04X} | {:.2} s/tok | max_nmi={} cyc",
                label,
                pname,
                res.t1_layers.len(),
                expected_layers.len(),
                res.tokens.len(),
                expected_tokens.len(),
                last_crc,
                avg_sec,
                res.max_nmi_cyc
            );
            if res.max_nmi_cyc > NTSC_VBLANK_BUDGET {
                return Err(format!(
                    "{} NMI VBlank overrun: {} > {}",
                    label, res.max_nmi_cyc, NTSC_VBLANK_BUDGET
                ));
            }
        }
    }

    let mean_sx = sx_secs.iter().sum::<f64>() / (sx_secs.len() as f64);
    let mean_m5 = m5_secs.iter().sum::<f64>() / (m5_secs.len() as f64);
    println!(
        "ALL T1 + T2 ROM PARITY CHECKS PASSED (pure Rust)! SXROM={:.2} s/tok, MMC5={:.2} s/tok ({:.2}x speedup)",
        mean_sx,
        mean_m5,
        mean_sx / mean_m5
    );
    if check_docs {
        crate::eval_rigor::check_t2_tables(repo_root, mean_sx, mean_m5)?;
    }
    verify_dry_settings(&tok, &mut iref, &[("SXROM", &sxrom), ("MMC5", &mmc5)])?;
    Ok(())
}

fn verify_dry_settings(tok: &Tokenizer, oracle: &mut IntTransformer, roms: &[(&str, &std::path::PathBuf)]) -> Result<(), String> {
    // Host DRY runs for every receipt prompt through the 84-position context.
    let mut runs = Vec::new();
    for &(_, text) in RECEIPT_PROMPTS.iter() {
        let mut history = tok.encode(text, true, false);
        let mut expected = Vec::new();
        let mut first_change = None;
        let mut crc = 0xffff;
        oracle.reset_cache();
        for pos in 0..84 {
            let mut logits = oracle.forward(history[pos], pos, None);
            if pos + 1 < history.len() { continue; }
            let (baseline, _) = oracle.sample_next(&logits, 1, 16, 0x1234, &[], false);
            IntTransformer::apply_dry(&mut logits, &history, 420, 2);
            let (id, _) = oracle.sample_next(&logits, 1, 16, 0x1234, &[], false);
            crc = crc16_update_token(crc, id as u16);
            expected.push((pos, id as u16, crc));
            if id != baseline && first_change.is_none() { first_change = Some(expected.len()); }
            history.push(id);
            if history.len() >= 84 { break; }
        }
        runs.push((expected, first_change));
    }
    // Each prompt replays 24 tokens on the ROMs. The prompt whose DRY penalty first changes a
    // greedy selection replays through that token, so the controls always prove one change.
    let probe = (0..runs.len()).filter(|&i| runs[i].1.is_some()).min_by_key(|&i| runs[i].1);
    let Some(probe) = probe else { return Err("DRY controls never changed a greedy selection".into()) };
    for (preset, &(name, _)) in RECEIPT_PROMPTS.iter().enumerate() {
        let (full, first_change) = &runs[preset];
        let window = if preset == probe { first_change.unwrap_or(24).max(24) } else { 24 };
        let expected = full[..window.min(full.len())].to_vec();
        let crc = expected.last().map_or(0xffff, |e| e.2);
        let changed = first_change.is_some_and(|c| c <= expected.len());
        for &(mapper, rom) in roms {
            let result = run_nes_rom(rom, RunConfig {
                target_preset: Some(preset as u8),
                pad_events: vec![(205, 4), (207, 0), (210, 4), (212, 0)],
                max_gen_tokens: expected.len(),
                expect: expected.clone(),
                ..Default::default()
            })?;
            if result.cpu_ram[0x4a] != 2 || result.tokens.len() != expected.len()
                || result.max_nmi_cyc > NTSC_VBLANK_BUDGET {
                return Err(format!("{mapper} {name} failed DRY controller selection, completion or NMI budget"));
            }
            let n = expected.len();
            let note = if changed { format!(", DRY changed token {}", first_change.unwrap_or(0)) } else { String::new() };
            println!("[T2] {mapper} {name} DRY {n}/{n} exact, CRC {crc:04X}, peak NMI {}{note}", result.max_nmi_cyc);
        }
    }
    for &(mapper, rom) in roms {
        for (saved, restored) in [(0,0), (1,1), (2,2), (255,0)] {
            let mut ram = vec![0u8; 32768];
            let header = &mut ram[0x0f80..0x0f90];
            header[..4].copy_from_slice(b"RLM1");
            header[5] = 1;
            header[6] = 16;
            header[7] = saved;
            let crc = crc16_ccitt(&header[..14], 0xffff);
            header[14..].copy_from_slice(&crc.to_le_bytes());
            let result = crate::game_checks::saved_boot(rom, &ram, vec![], 220)?;
            if result.cpu_ram[0x4a] != restored {
                return Err(format!("{mapper} saved penalty {saved} failed to restore as {restored}"));
            }
        }
    }
    Ok(())
}

pub fn verify_card_controls(root: &Path) -> Result<(), String> {
    for name in ["tokens4nes_sxrom.nes", "tokens4nes_mmc5.nes"] {
        let rom = root.join("build").join(name);
        let mut taps = vec![(220, 2), (470, 16), (550, 32)];
        for (scene, phrase) in [
            ("sky", "A wing brushed the moon."),
            ("sea", "A rock pool caught him."),
        ] {
            if scene == "sea" {
                taps.extend([(610, 1), (670, 4), (730, 0xa0), (800, 32)]);
            }
            let end = taps.last().unwrap().0 + 40;
            let run = run_nes_rom(
                &rom,
                RunConfig {
                    sram_in: Some(vec![0xa5; 32768]),
                    max_frames: end,
                    pad_events: taps
                        .iter()
                        .flat_map(|&(f, b)| [(f, b), (f + 3, 0)])
                        .collect(),
                    ..Default::default()
                },
            )?;
            if run.cpu_ram[0x9c] != 0
                || run.cpu_ram[0x9e] != 1
                || !run.tokens.is_empty()
                || &run.nametable[0x282..0x29e] != format!("{phrase:<28}").as_bytes()
                || !String::from_utf8_lossy(&run.nametable[..960])
                    .contains("KEPT THIS BOOT / WRITTEN")
            {
                return Err(format!(
                    "{name} {scene} authored postcard failed: {:?}",
                    String::from_utf8_lossy(&run.nametable[0x282..0x29e])
                ));
            }
        }
        let sample = run_nes_rom(
            &rom,
            RunConfig {
                max_frames: 2000,
                watch_ram: Some((0x44, 0x44)),
                ..Default::default()
            },
        )?;
        let token = sample.tokens.first().ok_or("missing idle control token")?;
        let start = sample
            .ram_writes
            .iter()
            .find(|&&(_, _, v)| v == 24)
            .ok_or("missing sampler phase")?
            .0;
        if token.frame <= start {
            return Err(format!("{name} sample did not span a controller poll"));
        }
        let mut suppressed = false;
        for pressed in start.saturating_sub(1)..=token.frame {
            let interrupted = run_nes_rom(
                &rom,
                RunConfig {
                    max_frames: token.frame + 350,
                    watch_ram: Some((0x4f, 0xa2)),
                    pad_events: vec![(pressed, 2), (pressed + 2, 0)],
                    ..Default::default()
                },
            )?;
            // The player can press before or after a token commits within the
            // same numbered frame. Check CPU write order at the pad poll.
            let observed = interrupted
                .ram_writes
                .iter()
                .position(|&(f, a, v)| f >= pressed && a == 0xa2 && v == 1)
                .ok_or("card cancel never reached the job")?;
            let stale = interrupted.ram_writes[observed..]
                .iter()
                .any(|&(_, a, v)| a == 0x4f && v == 128);
            if stale
                || !String::from_utf8_lossy(&interrupted.nametable[..960])
                    .contains("TINY POSTCARDS")
            {
                return Err(format!(
                    "{name} sampler-frame cancel leaked output or lost the menu: {pressed}"
                ));
            }
            suppressed |= interrupted.tokens.is_empty();
        }
        if !suppressed {
            return Err(format!("{name} failed to interrupt the pending token"));
        }
    }
    println!(
        "Written postcards, cold retained memory and cancellation at the sampler passed on SXROM and MMC5."
    );
    Ok(())
}

pub fn verify_replay_controls(repo_root: &Path, tables_dir: &Path) -> Result<(), String> {
    verify_card_controls(repo_root)?;

    println!("=== Wave 6: Fail-Closed Controller Replay & 4 Negative Controls (pure Rust) ===");
    let mut iref = IntTransformer::load(tables_dir)?;
    let exp4 = iref.expected_tuples(&[1], 4);

    for (label, rom_rel) in [
        ("SXROM", "build/tokens4nes_sxrom.nes"),
        ("MMC5", "build/tokens4nes_mmc5.nes"),
    ] {
        let rom = repo_root.join(rom_rel);
        // Zero RAM injection! Real controller SELECT (0x20 -> NT2 Inspector) + B (0x40 -> Amber 0x17)
        let res = run_nes_rom(
            &rom,
            RunConfig {
                target_preset: None,
                max_gen_tokens: 4,
                max_frames: 6000,
                pad_events: vec![
                    (220, 0x20),
                    (222, 0x00),
                    (240, 0x40),
                    (242, 0x00),
                ],
                expect: exp4.clone(),
                ..Default::default()
            },
        )?;
        if res.selftest != 1 {
            return Err(format!("{} selftest failed: {}", label, res.selftest));
        }
        if res.nt_index != 2 {
            return Err(format!("{} SELECT failed to switch to NT2 (got NT{})", label, res.nt_index));
        }
        if res.pal1 != 0x17 {
            return Err(format!("{} B button failed to switch to Amber (got 0x{:02X})", label, res.pal1));
        }
        if res.max_nmi_cyc > NTSC_VBLANK_BUDGET {
            return Err(format!("{} NMI overrun: {}", label, res.max_nmi_cyc));
        }
        println!(
            "  [PASS] {} zero-injection 4/4 exact + SELECT->NT2 + B->Amber (worst_nmi={} cyc)",
            label, res.max_nmi_cyc
        );
    }

    // 4 mandatory fail-closed negative controls on SXROM
    let sxrom = repo_root.join("build/tokens4nes_sxrom.nes");
    // 1. Wrong CRC
    let mut bad_crc = exp4.clone();
    bad_crc[1].2 ^= 0xFFFF;
    if run_nes_rom(
        &sxrom,
        RunConfig {
            max_gen_tokens: 4,
            max_frames: 6000,
            expect: bad_crc,
            ..Default::default()
        },
    )
    .is_ok()
    {
        return Err("Negative control 1 (wrong CRC) unexpectedly passed!".to_string());
    }
    println!("  [PASS] Negative control 1 (wrong CRC) failed closed");

    // 2. Swapped rows
    let mut swapped = exp4.clone();
    swapped.swap(0, 1);
    if run_nes_rom(
        &sxrom,
        RunConfig {
            max_gen_tokens: 4,
            max_frames: 6000,
            expect: swapped,
            ..Default::default()
        },
    )
    .is_ok()
    {
        return Err("Negative control 2 (swapped rows) unexpectedly passed!".to_string());
    }
    println!("  [PASS] Negative control 2 (swapped rows) failed closed");

    // 3. Frame timeout
    if run_nes_rom(
        &sxrom,
        RunConfig {
            max_gen_tokens: 4,
            max_frames: 500,
            expect: exp4.clone(),
            ..Default::default()
        },
    )
    .is_ok()
    {
        return Err("Negative control 3 (frame timeout) unexpectedly passed!".to_string());
    }
    println!("  [PASS] Negative control 3 (frame timeout) failed closed");

    // 4. Premature stop (max_gen_tokens=2 while expecting 4)
    if run_nes_rom(
        &sxrom,
        RunConfig {
            max_gen_tokens: 2,
            max_frames: 6000,
            expect: exp4,
            ..Default::default()
        },
    )
    .is_ok()
    {
        return Err("Negative control 4 (premature stop) unexpectedly passed!".to_string());
    }
    println!("  [PASS] Negative control 4 (premature stop) failed closed");
    println!("WAVE 6 REPLAY & NEGATIVE CONTROLS PASSED (pure Rust).");
    Ok(())
}

struct Ms02Save {
    slot: u8,
    save_gen: u16,
    pal_mode: u8,
    world_seed: u8,
    endings_mask: u8,
    model_en: u8,
}

fn validate_ms02_slot(prg_ram: &[u8], off: usize, slot: u8) -> Option<Ms02Save> {
    if off + 17 > prg_ram.len() {
        return None;
    }
    let s = &prg_ram[off..off + 17];
    if &s[0..4] != b"MS02" || s[16] != 0xA5 {
        return None;
    }
    let crc = crc16_ccitt(&s[0..14], 0xFFFF);
    let stored = (s[14] as u16) | ((s[15] as u16) << 8);
    if crc != stored {
        return None;
    }
    Some(Ms02Save {
        slot,
        save_gen: (s[4] as u16) | ((s[5] as u16) << 8),
        pal_mode: s[6] & 1,
        world_seed: s[7] & 3,
        endings_mask: s[8] & 3,
        model_en: s[9] & 1,
    })
}

fn parse_latest_ms02(prg_ram: &[u8]) -> Option<Ms02Save> {
    let a = validate_ms02_slot(prg_ram, 0x0F80, 0);
    let b = validate_ms02_slot(prg_ram, 0x0FC0, 1);
    match (a, b) {
        (Some(sa), Some(sb)) => {
            if sb.save_gen.wrapping_sub(sa.save_gen) < 0x8000 {
                Some(sb)
            } else {
                Some(sa)
            }
        }
        (Some(sa), None) => Some(sa),
        (None, Some(sb)) => Some(sb),
        (None, None) => None,
    }
}

pub fn verify_midnight_signal(
    repo_root: &Path,
    tables_dir: &Path,
    save_captures: bool,
) -> Result<(), String> {
    println!("=== Waves 7-9 & 21-22: Midnight Signal EN/JA + MS02 Save + Pad Race + 2x2 Matrix ===");
    let mut iref = IntTransformer::load(tables_dir)?;
    check_midnight_float_agreement(repo_root, &mut iref)?;
    let exp_t0 = iref.expected_tuples(&MIDNIGHT_PROMPT_T0, 4);
    let exp_t1 = iref.expected_tuples(&MIDNIGHT_PROMPT_T1, 4);
    let sx_en = repo_root.join("build/midnight_signal_sxrom.nes");
    let m5_en = repo_root.join("build/midnight_signal_mmc5.nes");
    let sx_ja = repo_root.join("build/midnight_signal_ja_sxrom.nes");
    let cap_dir = repo_root.join("docs/captures");

    for (rom, japanese) in [(&sx_en,false),(&m5_en,false),(&sx_ja,true)] {
        crate::game_checks::check_transmission(rom, japanese)?;
    }

    // 1. SXROM EN Path A -> Ending 1 (also checks held START across boot doesn't double-start!)
    let mut caps_a = Vec::new();
    if save_captures {
        caps_a.push((210, cap_dir.join("midnight_signal_title_en.png")));
        caps_a.push((225, cap_dir.join("midnight_signal_act1_en.png")));
        caps_a.push((6000, cap_dir.join("midnight_signal_live_burst_en.png")));
        caps_a.push((6040, cap_dir.join("midnight_signal_inspector_en.png")));
        caps_a.push((6110, cap_dir.join("midnight_signal_ending1_en.png")));
    }
    let r_a = run_nes_rom(
        &sx_en,
        RunConfig {
            max_frames: 6150,
            pad_events: vec![
                (0, 0x10), (180, 0x00),       // Held START across boot must NOT skip title!
                (215, 0x80), (216, 0x00),     // 1-frame tap A -> Act 1 (proves SPSC pad queue!)
                (230, 0x80), (231, 0x00),     // 1-frame tap A -> Answer Timestamp
                (6020, 0x20), (6022, 0x00),
                (6050, 0x20), (6052, 0x00),
                (6070, 0x80), (6072, 0x00),
                (6090, 0x80), (6092, 0x00),
            ],
            expect: exp_t0,
            capture_pngs: caps_a,
            ..Default::default()
        },
    )?;
    if r_a.max_nmi_cyc > NTSC_VBLANK_BUDGET {
        return Err(format!("Midnight SXROM NMI overrun: {}", r_a.max_nmi_cyc));
    }
    let sav1 = parse_latest_ms02(&r_a.prg_ram)
        .ok_or_else(|| "Expected valid MS02 save after Path A".to_string())?;
    if sav1.endings_mask != 0x01 {
        return Err(format!("Expected MS02 ending mask 0x01, got 0x{:02X}", sav1.endings_mask));
    }
    println!(
        "  [PASS] SXROM EN Path A -> Ending 1 (4/4 exact, 1-frame tap + held-START safe, MS02 slot={} gen={} mask=0x01, worst_nmi={} cyc)",
        sav1.slot, sav1.save_gen, r_a.max_nmi_cyc
    );

    // 2. MMC5 EN Twist 1 (Trace Maintenance Cadence)
    let r_m5 = run_nes_rom(
        &m5_en,
        RunConfig {
            max_frames: 5200,
            pad_events: vec![
                (215, 0x80), (217, 0x00),
                (225, 0x04), (227, 0x00),
                (235, 0x80), (237, 0x00),
            ],
            expect: exp_t1,
            ..Default::default()
        },
    )?;
    if r_m5.max_nmi_cyc > NTSC_VBLANK_BUDGET {
        return Err(format!("Midnight MMC5 NMI overrun: {}", r_m5.max_nmi_cyc));
    }
    println!(
        "  [PASS] MMC5 EN Twist 1 (4/4 exact, worst_nmi={} cyc)",
        r_m5.max_nmi_cyc
    );

    // 3. Power-cycle MS02 SRAM reload + World Seed advance + B-cancel + Ending 2
    let r_b = run_nes_rom(
        &sx_en,
        RunConfig {
            max_frames: 720,
            sram_in: Some(r_a.prg_ram.clone()),
            pad_events: vec![
                (215, 0x01), (217, 0x00),     // Right: seed 0->1 (saved immediately!)
                (225, 0x80), (227, 0x00),
                (235, 0x04), (237, 0x00),
                (245, 0x80), (247, 0x00),
                (280, 0x40), (282, 0x00),     // B-cancel during prefill/gen
                (620, 0x80), (622, 0x00),
                (640, 0x04), (642, 0x00),
                (660, 0x80), (662, 0x00),
            ],
            ..Default::default()
        },
    )?;
    if !r_b.tokens.is_empty() {
        return Err(format!("Expected 0 tokens after B-cancel, got {}", r_b.tokens.len()));
    }
    let sav2 = parse_latest_ms02(&r_b.prg_ram)
        .ok_or_else(|| "Expected valid MS02 save after Ending 2".to_string())?;
    if sav2.endings_mask != 0x03 || sav2.world_seed != 1 {
        return Err(format!(
            "Expected MS02 mask=0x03 seed=1, got mask=0x{:02X} seed={}",
            sav2.endings_mask, sav2.world_seed
        ));
    }
    println!(
        "  [PASS] MS02 reload + World Seed + B-cancel (0 stale toks) -> Ending 2 (slot={} gen={} mask=0x03, worst_nmi={} cyc)",
        sav2.slot, sav2.save_gen, r_b.max_nmi_cyc
    );

    // 3b. Interruption-safe byte-boundary power-loss sweep (#21):
    // Take valid MS02 SRAM (mask=0x03, seed=1), corrupt inactive slot at EVERY write boundary 0..17,
    // cold-boot compiled ROM and prove prior valid save is ALWAYS preserved!
    let inactive_off = if sav2.slot == 0 { 0x0FC0usize } else { 0x0F80usize };
    let partial_new: [u8; 17] = [
        b'M', b'S', b'0', b'2', 0xFF, 0x00, 1, 3, 0, 0, 1, 0, 0, 1, 0xAA, 0xBB, 0x00,
    ];
    for cut_len in 0..=16usize {
        let mut cut_sram = r_b.prg_ram.clone();
        cut_sram[inactive_off + 16] = 0x00; // commit byte cleared first before write
        cut_sram[inactive_off..inactive_off + cut_len].copy_from_slice(&partial_new[..cut_len]);
        let rc = run_nes_rom(
            &sx_en,
            RunConfig {
                max_frames: 215,
                sram_in: Some(cut_sram),
                ..Default::default()
            },
        )?;
        let got = parse_latest_ms02(&rc.prg_ram)
            .ok_or_else(|| format!("Power-cut at byte {} lost MS02 save!", cut_len))?;
        if got.endings_mask != 0x03 || got.world_seed != 1 {
            return Err(format!(
                "Power-cut at byte {} corrupted state: mask=0x{:02X} seed={}",
                cut_len, got.endings_mask, got.world_seed
            ));
        }
    }

    // 3c. Legacy MS01 -> MS02 one-time migration without destroying $6F80 before commit!
    let mut legacy = vec![0u8; 32768];
    legacy[0x0F80..0x0F84].copy_from_slice(b"MS01");
    legacy[0x0F84] = 1; // Amber palette
    legacy[0x0F85] = 2; // World seed 2
    legacy[0x0F86] = 0x02; // Ending 2 logged
    legacy[0x0F87] = 0; // MODEL OFF
    legacy[0x0F88] = 0;
    legacy[0x0F89] = 0x34;
    legacy[0x0F8A] = 0x12;
    legacy[0x0F8D] = 1;
    let lcrc = crc16_ccitt(&legacy[0x0F80..0x0F8E], 0xFFFF);
    legacy[0x0F8E] = (lcrc & 0xFF) as u8;
    legacy[0x0F8F] = (lcrc >> 8) as u8;
    let r_mig = run_nes_rom(
        &sx_en,
        RunConfig {
            max_frames: 215,
            sram_in: Some(legacy),
            ..Default::default()
        },
    )?;
    let mig_b = validate_ms02_slot(&r_mig.prg_ram, 0x0FC0, 1)
        .ok_or_else(|| "Legacy MS01 did not migrate cleanly into Slot B ($6FC0)!".to_string())?;
    if mig_b.pal_mode != 1 || mig_b.world_seed != 2 || mig_b.endings_mask != 0x02 || mig_b.model_en != 0 {
        return Err(format!("Legacy MS01 migrated fields wrong: pal={} seed={} mask={}", mig_b.pal_mode, mig_b.world_seed, mig_b.endings_mask));
    }
    if &r_mig.prg_ram[0x0F80..0x0F84] != b"MS01" {
        return Err("Legacy MS01 at $6F80 was overwritten during first migration!".to_string());
    }
    println!("  [PASS] MS02 transactional save: 17/17 byte-boundary power-loss cuts + MS01->Slot B migration intact");

    // 4. Corrupt SRAM recovery + MODEL: OFF instant 2x2 matrix verification (#20)
    let mut corrupt = vec![0u8; 32768];
    corrupt[0x0F80..0x0F84].copy_from_slice(b"MS02");
    corrupt[0x0F84] = 0xFF;
    corrupt[0x0F8F] = 0xDE; // bad checksum
    corrupt[0x0F90] = 0xA5;
    let r_off = run_nes_rom(
        &sx_en,
        RunConfig {
            max_frames: 330,
            sram_in: Some(corrupt),
            pad_events: vec![
                (215, 0x08), (217, 0x00),     // U: MODEL OFF (saved immediately)
                (230, 0x80), (232, 0x00),     // A: Tune In -> Act 1
                (245, 0x80), (247, 0x00),     // A: Answer Timestamp -> Listen
                (270, 0x80), (272, 0x00),     // A: Continue -> Act 2
                (290, 0x80), (292, 0x00),     // A: File Correction -> Ending 1
            ],
            ..Default::default()
        },
    )?;
    if !r_off.tokens.is_empty() {
        return Err("Expected 0 tokens in MODEL: OFF mode".to_string());
    }
    let sav3 = parse_latest_ms02(&r_off.prg_ram)
        .ok_or_else(|| "Corrupt SRAM did not recover to valid MS02".to_string())?;
    if sav3.endings_mask != 0x01 || sav3.model_en != 0 {
        return Err(format!("Corrupt SRAM recovery wrong: mask=0x{:02X} model={}", sav3.endings_mask, sav3.model_en));
    }
    let nt_str = String::from_utf8_lossy(&r_off.nametable[0..960]);
    if !nt_str.contains("CORRECTION FILED") || !nt_str.contains("1984 VOICE STAMP") {
        return Err("Ending 1 (Twist 0) missing expected 2x2 narrative text".to_string());
    }
    println!(
        "  [PASS] Corrupt SRAM recovery + MODEL: OFF instant 2x2 narrative check (0 toks, worst_nmi={} cyc)",
        r_off.max_nmi_cyc
    );

    // 5. Japanese Kana-First Edition (SXROM JA)
    let mut caps_ja = Vec::new();
    if save_captures {
        caps_ja.push((210, cap_dir.join("midnight_signal_title_ja.png")));
        caps_ja.push((240, cap_dir.join("midnight_signal_act1_ja.png")));
    }
    let r_ja = run_nes_rom(
        &sx_ja,
        RunConfig {
            max_frames: 260,
            pad_events: vec![(220, 0x80), (222, 0x00)],
            capture_pngs: caps_ja,
            ..Default::default()
        },
    )?;
    if r_ja.selftest != 1 || r_ja.max_nmi_cyc > NTSC_VBLANK_BUDGET {
        return Err(format!("Midnight JA failed: st={} nmi={}", r_ja.selftest, r_ja.max_nmi_cyc));
    }
    println!(
        "  [PASS] SXROM JA Kana-First Edition boot + Act 1 (worst_nmi={} cyc)",
        r_ja.max_nmi_cyc
    );
    println!("MIDNIGHT SIGNAL EN/JA SUITE PASSED (pure Rust).");
    Ok(())
}

pub fn verify_kit_games(
    repo_root: &Path,
    tables_dir: &Path,
    save_captures: bool,
) -> Result<(), String> {
    println!("=== Waves 10-11: Notice Board, Museum & Comet Dispatch (pure Rust) ===");
    let mut iref = IntTransformer::load(tables_dir)?;
    let cap_dir = repo_root.join("docs/captures");

    // 1. Village Notice Board (#12)
    let nb_rom = repo_root.join("build/notice_board_sxrom.nes");
    for (button, prompt, winner) in [
        (1, &[1usize, 263, 415, 294, 378][..], 378),
        (2, &[1usize, 263, 415, 414, 410, 293][..], 374),
    ] {
        iref.reset_cache();
        let mut full = Vec::new();
        for (pos, &id) in prompt.iter().enumerate() { full = iref.forward(id, pos, None); }
        let result = run_nes_rom(&nb_rom, RunConfig {
            max_frames: 5500,
            pad_events: vec![(220,button),(222,0)],
            ..Default::default()
        })?;
        for (id, bytes) in result.prg_ram[0x800..0xc00].as_chunks::<2>().0.iter().enumerate() {
            let want = if [378,374,450].contains(&id) { full[id] } else { i16::MIN };
            if i16::from_le_bytes(*bytes) != want {
                return Err(format!("Notice Board masked classifier differs at row {id}"));
            }
        }
        let expected_crc = crc16_update_token(0xffff, winner);
        if result.tokens.len()!=1 || (result.tokens[0].id,result.tokens[0].crc) != (winner,expected_crc)
            || result.max_nmi_cyc > NTSC_VBLANK_BUDGET {
            return Err("Notice Board masked classifier emitted an unexpected action".into());
        }
        println!("[T2] Notice Board guide ID {winner} CRC {expected_crc:04X}: all 512 masked logits match full head");
    }
    let exp_one = iref.expected_tuples(&[1, 385], 4);
    let mut nb_caps = Vec::new();
    if save_captures {
        nb_caps.push((6100, cap_dir.join("notice_board_sxrom.png")));
    }
    let r_nb = run_nes_rom(
        &nb_rom,
        RunConfig {
            max_frames: 6500,
            pad_events: vec![(220, 0x80), (222, 0x00)],
            expect: exp_one.clone(),
            capture_pngs: nb_caps,
            ..Default::default()
        },
    )?;
    if r_nb.max_nmi_cyc > NTSC_VBLANK_BUDGET {
        return Err(format!("Notice Board NMI overrun: {}", r_nb.max_nmi_cyc));
    }
    let r_nb_c = run_nes_rom(
        &nb_rom,
        RunConfig {
            max_frames: 900,
            pad_events: vec![
                (220, 0x04), (222, 0x00),
                (235, 0x80), (237, 0x00),
                (450, 0x40), (452, 0x00),
            ],
            ..Default::default()
        },
    )?;
    if !r_nb_c.tokens.is_empty() {
        return Err("Notice Board B-cancel emitted stale token".to_string());
    }
    let r_nb_off = run_nes_rom(
        &nb_rom,
        RunConfig {
            max_frames: 320,
            pad_events: vec![
                (220, 0x20), (222, 0x00),
                (235, 0x04), (237, 0x00),
                (245, 0x04), (247, 0x00),
                (255, 0x10), (257, 0x00),
                (265, 0x80), (267, 0x00),
            ],
            ..Default::default()
        },
    )?;
    if !r_nb_off.tokens.is_empty() {
        return Err("Notice Board MODEL OFF emitted token".to_string());
    }
    println!(
        "  [PASS] Notice Board: 4/4 live exact + B-cancel + MODEL OFF (worst_nmi={} cyc)",
        r_nb.max_nmi_cyc.max(r_nb_off.max_nmi_cyc)
    );

    // 2. Museum of Missing Things (#13)
    let mm_rom = repo_root.join("build/museum_sxrom.nes");
    crate::nes_emu::museum::check(&mm_rom)?;
    let mut mm_caps = Vec::new();
    if save_captures {
        mm_caps.push((6200, cap_dir.join("museum_sxrom.png")));
    }
    let r_mm_on = run_nes_rom(
        &mm_rom,
        RunConfig {
            max_frames: 6500,
            pad_events: vec![
                (220, 0x04), (222, 0x00),
                (235, 0x80), (237, 0x00),
                (250, 0x01), (252, 0x00),
                (265, 0x10), (267, 0x00),
            ],
            expect: exp_one,
            capture_pngs: mm_caps,
            ..Default::default()
        },
    )?;
    let r_mm_off = run_nes_rom(
        &mm_rom,
        RunConfig {
            max_frames: 340,
            pad_events: vec![
                (215, 0x20), (217, 0x00),
                (225, 0x04), (227, 0x00),
                (240, 0x80), (242, 0x00),
                (255, 0x01), (257, 0x00),
                (270, 0x10), (272, 0x00),
            ],
            ..Default::default()
        },
    )?;
    let mm_s_on = &r_mm_on.prg_ram[0x0F80..0x0F86];
    let mm_s_off = &r_mm_off.prg_ram[0x0F80..0x0F86];
    if &mm_s_on[0..4] != b"MM01" || mm_s_on[4] != 0x01 || mm_s_on != mm_s_off {
        return Err(format!("Museum SRAM mismatch ON={:?} OFF={:?}", mm_s_on, mm_s_off));
    }
    if !r_mm_off.tokens.is_empty() || r_mm_on.max_nmi_cyc > NTSC_VBLANK_BUDGET {
        return Err("Museum MODEL OFF or NMI check failed".to_string());
    }
    println!(
        "  [PASS] Museum of Missing Things: identical Case 0 solve ON/OFF (MM01) + 4/4 caption (worst_nmi={} cyc)",
        r_mm_on.max_nmi_cyc
    );

    // 3. Comet Dispatch (#14)
    let cd_rom = repo_root.join("build/comet_dispatch_sxrom.nes");
    crate::game_checks::check_comet_rescue(&cd_rom, &mut iref)?;
    let exp_once = iref.expected_tuples(&[1, 403], 4);
    let wave_pads = vec![
        (132, 0x80), (134, 0x00),
        (140, 0x04), (142, 0x00),
        (182, 0x80), (184, 0x00),
        (190, 0x04), (192, 0x00),
        (232, 0x80), (234, 0x00),
    ];
    let mut cd_caps = Vec::new();
    if save_captures {
        cd_caps.push((6300, cap_dir.join("comet_dispatch_sxrom.png")));
    }
    let r_cd_on = run_nes_rom(
        &cd_rom,
        RunConfig {
            max_frames: 6600,
            pad_events: wave_pads.clone(),
            expect: exp_once,
            capture_pngs: cd_caps,
            ..Default::default()
        },
    )?;
    let mut off_pads = vec![(95, 0x20), (97, 0x00)];
    off_pads.extend_from_slice(&wave_pads);
    let r_cd_off = run_nes_rom(
        &cd_rom,
        RunConfig {
            max_frames: 300,
            pad_events: off_pads,
            ..Default::default()
        },
    )?;
    let cd_s_on = &r_cd_on.prg_ram[0x0F80..0x0F86];
    let cd_s_off = &r_cd_off.prg_ram[0x0F80..0x0F86];
    if &cd_s_on[0..4] != b"CD01" || cd_s_on[4] != 30 || cd_s_on[5] != (30 ^ 0xa5) || cd_s_on != cd_s_off {
        return Err(format!("Comet Dispatch score mismatch ON={:?} OFF={:?}", cd_s_on, cd_s_off));
    }
    if !r_cd_off.tokens.is_empty() || r_cd_on.max_nmi_cyc > NTSC_VBLANK_BUDGET {
        return Err("Comet Dispatch MODEL OFF or NMI check failed".to_string());
    }
    let restarted = crate::game_checks::saved_boot(&cd_rom, &r_cd_on.prg_ram, vec![], 110)?;
    if restarted.cpu_ram[0xb5] != 0 || &restarted.prg_ram[0xf80..0xf86] != cd_s_on {
        return Err("Comet lost the previous receipt or credited it to a new shift".into());
    }
    println!(
        "  [PASS] Comet Dispatch: identical 30/30 60Hz score ON/OFF (CD01) + 4/4 radio sign-off (worst_nmi={} cyc)",
        r_cd_on.max_nmi_cyc.max(r_cd_off.max_nmi_cyc)
    );
    println!("ALL KIT REFERENCE GAMES PASSED (pure Rust).");
    Ok(())
}

fn verify_desk_rewind(root: &Path, reference: &mut IntTransformer) -> Result<(), String> {
    let prompt = [1, 338, 336, 403];
    let expected = reference.expected_tuples(&prompt, 4);
    for rom in ["signal_chat_sxrom.nes", "signal_chat_mmc5.nes"] {
        let path = root.join("build").join(rom);
        crate::game_checks::check_desk_places(&path, reference)?;
        let play = run_nes_rom(&path, RunConfig {
            max_frames: 17_000,
            pad_events: vec![(220, 0x80), (222, 0), (10_000, 0x80), (10_002, 0)],
            ..Default::default()
        })?;
        if play.tokens.len() != 8 || play.max_nmi_cyc > NTSC_VBLANK_BUDGET {
            return Err(format!("{rom}: incomplete two-turn desk session"));
        }
        for turn in play.tokens.as_chunks::<4>().0 {
            for (token, &(pos, id, crc)) in turn.iter().zip(&expected) {
                if (token.pos, token.id, token.crc) != (pos, id, crc) {
                    return Err(format!("{rom}: resident prefix changed a receipt at position {pos}"));
                }
            }
        }
        let first = play.tokens[0].frame - 220;
        let second = play.tokens[4].frame - 10_000;
        if second >= first || play.cpu_ram[0x65] != 1 {
            return Err(format!("{rom}: missing prefix reuse"));
        }
        for (cancel, ready) in [(400, 0), (first + 300, 1)] {
            let resume = cancel + 700;
            let interrupted = run_nes_rom(&path, RunConfig {
                max_frames: resume - 50,
                pad_events: vec![(220, 128), (222, 0), (cancel, 64), (cancel+2, 0)],
                ..Default::default()
            })?;
            if interrupted.cpu_ram[0x65] != ready || interrupted.cpu_ram[0xb2] != 0 {
                return Err(format!("{rom}: cancellation published the wrong prefix state"));
            }
            let recovered = run_nes_rom(&path, RunConfig {
                max_frames: resume + 8500,
                pad_events: vec![(220,128),(222,0),(cancel,64),(cancel+2,0),
                                 (resume-20,4),(resume-18,0),(resume,128),(resume+2,0)],
                ..Default::default()
            })?;
            let fresh = reference.expected_tuples(&[1,338,336,385],4);
            let suffix: Vec<_> = recovered.tokens.iter().filter(|t| t.frame >= resume)
                .map(|t| (t.pos,t.id,t.crc)).collect();
            if suffix != fresh { return Err(format!("{rom}: alternate intent after cancellation lost parity")); }
        }
        println!("[T2] {rom}: fresh {first} frames, resident {second} frames, 8/8 IDs and CRCs exact");
    }
    Ok(())
}

fn verify_postcard_gallery(rom: &Path) -> Result<(), String> {
    let play = |taps: &[(u32, u8)], frames, save| {
        run_nes_rom(rom, RunConfig {
            max_frames: frames,
            pad_events: taps.iter().flat_map(|&(f, p)| [(f, p), (f + 2, 0)]).collect(),
            sram_in: save, ..Default::default()
        })
    };
    let visible = |r: &crate::nes_emu::RunResult| -> Vec<u8> {
        (0..10).flat_map(|y| r.nametable[260 + y*32..284 + y*32].iter().copied()).collect()
    };
    let authored = play(&[(215, 32), (280, 128)], 500, None)?;
    let live = play(&[(280, 128)], 6500, None)?;
    let marks = play(&[(280, 128), (6510, 64)], 6540, None)?;
    let before = play(&[(280, 128), (6510, 64), (6550, 64)], 6580, None)?;
    if crate::nes2::sha256_hex(&live.bg_patterns[0x800..0x940]) != "2e816cd842c8d427d7fa47a326d22af2288f0837cbcf88d2d4ee5daff3da9cb5" {
        return Err("Painter did not upload its twenty original CHR tiles".into());
    }
    let canonical = visible(&live);
    let original = visible(&authored);
    let annotated: Vec<_> = original.iter().zip(&canonical)
        .map(|(a,b)| if a == b { *b } else { b'+' }).collect();
    if canonical == original || visible(&marks) != annotated || visible(&before) != original
        || canonical != marks.cpu_ram[512..752] || canonical != before.cpu_ram[512..752]
        || marks.max_nmi_cyc.max(before.max_nmi_cyc) > NTSC_VBLANK_BUDGET {
        return Err("Painter preview corrupted the canvas or marked the wrong tiles".into());
    }
    // Edit the draft after rendering. The saved seed must describe the finished canvas.
    let saved = play(&[(280, 128), (6510, 4), (6530, 160)], 6570, None)?;
    let reload = play(&[(220, 96)], 340, Some(saved.prg_ram.clone()))?;
    if visible(&reload) != canonical || !reload.tokens.is_empty() {
        return Err("Painter failed to restore the completed postcard recipe".into());
    }
    for offset in [0, 1, 5] {
        let mut bad = saved.prg_ram.clone();
        bad[0xf80 + offset] ^= 1;
        let rejected = play(&[(220, 96)], 340, Some(bad))?;
        if visible(&rejected) != original {
            return Err(format!("Painter accepted a damaged or obsolete postcard at {offset}"));
        }
    }
    for (field, invalid) in [(1,3), (2,3), (3,8)] {
        let mut invalid_save = saved.prg_ram.clone();
        let record = &mut invalid_save[0xf80..0xf86];
        record[field] = invalid;
        record[5] = record[1..5].iter().fold(0xa7, |a,b| a ^ b);
        if visible(&play(&[(220,96)],340,Some(invalid_save))?) != original {
            return Err(format!("Painter accepted checksum-valid invalid card field {field}"));
        }
    }
    let cancelled = play(&[(280,128),(400,96)],900,None)?;
    if cancelled.cpu_ram[0x2f0..0x2f2] != [0,0] || visible(&cancelled) != original {
        return Err("Painter reused its cancellation chord as a gallery command".into());
    }
    let mut slots = Vec::new();
    let mut taps = vec![(220,32)];
    for slot in 0..3 {
        let f = 260 + slot*120;
        if slot != 0 { taps.extend([(f-30,65),(f-20,4)]); }
        taps.push((f,128));
        slots.push(visible(&play(&taps,f+40,None)?));
        taps.push((f+50,160));
    }
    let stored = play(&taps,600,None)?;
    for (i,card) in slots.iter().enumerate() {
        let mut recall: Vec<_> = (0..i as u32).map(|j|(220+j*10,65)).collect();
        recall.push((260,96));
        if visible(&play(&recall,350,Some(stored.prg_ram.clone()))?) != *card {
            return Err(format!("Painter recalled the wrong gallery slot {i}"));
        }
    }
    println!("  [PASS] Before, changed cells, immutable canvas, save after draft edit and cold gallery load");
    Ok(())
}

/// Equal four-byte host controls for retrieving the current value of a station fact.
/// An entry with value zero is an explicit deletion.
fn compare_station_recall() -> Result<(), String> {
    let mut recent = [(0u8, 0u8); 2];
    let mut keyed = [0u8; 4];
    let mut score = [0; 2];
    // Six reads after a correction, unrelated arrivals, eviction and forgetting.
    for (key, value, query, truth) in [
        (1u8, 6u8, 1u8, 6u8), (1, 9, 1, 9), (2, 4, 1, 9),
        (3, 7, 1, 9), (1, 0, 1, 0), (2, 5, 3, 7),
    ] {
        recent.rotate_left(1);
        recent[1] = (key, value);
        keyed[key as usize] = value;
        let latest = recent.iter().rev().find(|(id, _)| *id == query).map_or(0, |p| p.1);
        score[0] += usize::from(latest == truth);
        score[1] += usize::from(keyed[query as usize] == truth);
    }
    if score != [4, 6] { return Err(format!("four-byte station recall control changed: {score:?}")); }
    println!("Host station recall at four bytes: recent receipts 4/6, keyed facts 6/6");
    Ok(())
}

pub fn verify_studio_guide(pi_rom: &Path) -> Result<(), String> {
    compare_station_recall()?;
    let mut peak = 0;
    let mut guide_events = vec![(209, 0x80), (211, 0)];
    for (frame, button, fact, text) in [
        (230, 0x11, 0, "GUIDE: NO BELL TIME FILED."),
        (280, 0x18, 1, "FILED: BELL AT SIX."),
        (330, 0x11, 1, "HARBOR LOG: BELL AT SIX."),
        (380, 0x18, 2, "CORRECTED: BELL AT NINE."),
        (430, 0x11, 2, "HARBOR LOG: BELL AT NINE."),
        (480, 0x18, 0, "HARBOR LOG CLEARED."),
        (530, 0x11, 0, "GUIDE: NO BELL TIME FILED."),
    ] {
        guide_events.extend([(frame - 3, button & 0x0f), (frame, button), (frame + 2, 0)]);
        let result = run_nes_rom(
            pi_rom,
            RunConfig {
                pad_events: guide_events.clone(),
                max_frames: frame + 35,
                ..Default::default()
            },
        )?;
        peak = peak.max(result.max_nmi_cyc);
        let reply = &result.nametable[0x122..0x13c];
        let matches = |expected: &str| reply == format!("{expected:<26}").as_bytes();
        if frame == 430 && matches("HARBOR LOG: BELL AT SIX.") {
            return Err("Studio accepted the superseded harbor entry".into());
        }
        if result.cpu_ram[0x22f] != fact
            || !result.tokens.is_empty()
            || result.cpu_ram[0x241] != 5
            || result.cpu_ram[0x252] != 0
            || &result.cpu_ram[0x231..0x236] != b"Oncea"
            || !matches(text)
            || result.max_nmi_cyc > NTSC_VBLANK_BUDGET
        {
            return Err(format!(
                "Studio session guide failed at frame {frame}, expected {text}"
            ));
        }
    }
    guide_events.extend([
        (590, 0x18),
        (592, 0),
        (650, 0x10),
        (652, 0),
        (1100, 0x40),
        (1102, 0),
    ]);
    let canceled = run_nes_rom(
        pi_rom,
        RunConfig {
            pad_events: guide_events,
            max_frames: 1600,
            ..Default::default()
        },
    )?;
    if !canceled.saw_cancel
        || canceled.cpu_ram[0x22f] != 1
        || canceled.cpu_ram[0x241] != 5
        || &canceled.cpu_ram[0x231..0x236] != b"Oncea"
        || !canceled.tokens.is_empty()
    {
        return Err("Studio cancel lost its draft, logged fact or request boundary".into());
    }
    let reset = run_nes_rom(pi_rom, RunConfig {
        max_frames: 290, sram_in: Some(canceled.prg_ram),
        pad_events: vec![(230, 0x11), (232, 0)], ..Default::default()
    })?;
    if reset.cpu_ram[0x22f] != 0 || !String::from_utf8_lossy(&reset.nametable[0x122..0x13c]).starts_with("GUIDE: NO BELL TIME FILED.") {
        return Err("Studio resurrected a session fact after cold boot".into());
    }
    peak = peak.max(canceled.max_nmi_cyc).max(reset.max_nmi_cyc);
    if peak > NTSC_VBLANK_BUDGET { return Err(format!("Studio guide exceeded vblank: {peak}")); }
    println!("Studio guide corrected, cleared and cold-reloaded; peak NMI {peak} cycles.");
    Ok(())
}

/// Verify each built research cartridge through its controller.
pub fn verify_research_roms(
    repo_root: &Path,
    tables_dir: &Path,
    save_captures: bool,
) -> Result<(), String> {
    let mut iref = IntTransformer::load(tables_dir)?;
    let cap_dir = repo_root.join("docs/captures");

    // Wave 13: Signal Chat (#10)
    let chat_rom = repo_root.join("build/signal_chat_sxrom.nes");
    if chat_rom.exists() {
        println!("=== Wave 13: Signal Chat (Issue #10, pure Rust) ===");
        verify_desk_rewind(repo_root, &mut iref)?;
        let exp_starter = iref.expected_tuples(&[1,338,336,403], 4);
        let mut caps = Vec::new();
        if save_captures {
            caps.push((6100, cap_dir.join("signal_chat_sxrom.png")));
        }
        let r_on = run_nes_rom(
            &chat_rom,
            RunConfig {
                max_frames: 8500,
                pad_events: vec![(220, 0x80), (222, 0x00)],
                expect: exp_starter,
                capture_pngs: caps,
                ..Default::default()
            },
        )?;
        if r_on.max_nmi_cyc > NTSC_VBLANK_BUDGET {
            return Err(format!("Signal Chat NMI overrun: {}", r_on.max_nmi_cyc));
        }
        // Unsupported request (option 3) -> 0 live tokens, bounded authored reply
        let r_unsup = run_nes_rom(
            &chat_rom,
            RunConfig {
                max_frames: 340,
                pad_events: vec![
                    (215, 0x04), (217, 0x00),
                    (225, 0x04), (227, 0x00),
                    (235, 0x04), (237, 0x00),
                    (245, 0x80), (247, 0x00),
                ],
                ..Default::default()
            },
        )?;
        if !r_unsup.tokens.is_empty() || r_unsup.max_nmi_cyc > NTSC_VBLANK_BUDGET {
            return Err("Signal Chat unsupported request failed".to_string());
        }
        // B-cancel + START reset
        let r_cancel = run_nes_rom(
            &chat_rom,
            RunConfig {
                max_frames: 700,
                pad_events: vec![
                    (220, 0x80), (222, 0x00),
                    (400, 0x40), (402, 0x00),
                    (650, 0x10), (652, 0x00),
                ],
                ..Default::default()
            },
        )?;
        if !r_cancel.tokens.is_empty() {
            return Err("Signal Chat B-cancel emitted stale token".to_string());
        }
        // #26: Verify Motif switch (RIGHT -> BOAT) genuinely changes prompt conditioning on same intent & seed!
        let exp_boat = iref.expected_tuples(&[1,338,336,385], 4);
        let r_motif = run_nes_rom(
            &chat_rom,
            RunConfig {
                max_frames: 8500,
                pad_events: vec![
                    (215, 0x01), (217, 0x00), // RIGHT -> Motif=BOAT
                    (230, 0x80), (232, 0x00), // A -> Same intent 0, now conditioned on BOAT ([1,385])!
                ],
                expect: exp_boat,
                ..Default::default()
            },
        )?;
        let nt_m = String::from_utf8_lossy(&r_motif.nametable[0..960]);
        if !nt_m.contains("BOAT") || !nt_m.contains("REQ:08") {
            return Err("Signal Chat #26 Motif/REQ honest display missing".to_string());
        }
        // #26: Verify START opens safe Desk Menu (doesn't wipe turn!), Remember writes MD01 SRAM, cold reload preserves BOAT+Amber, Forget wipes MD01!
        let r_menu_save = run_nes_rom(
            &chat_rom,
            RunConfig {
                max_frames: 420,
                pad_events: vec![
                    (215, 0x01), (217, 0x00), // RIGHT -> BOAT
                    (230, 0x10), (232, 0x00), // START -> Desk Menu
                    (250, 0x04), (252, 0x00), // DOWN -> Item 1 (PREFS: VOLATILE -> SAVED [MD01])
                    (270, 0x80), (272, 0x00), // A -> Save MD01!
                    (290, 0x04), (292, 0x00), // DOWN -> Item 2 (PALETTE)
                    (310, 0x80), (312, 0x00), // A -> Warm Amber!
                    (330, 0x40), (332, 0x00), // B -> Close Menu safely!
                ],
                ..Default::default()
            },
        )?;
        if &r_menu_save.prg_ram[0x0F80..0x0F84] != b"MD01" || r_menu_save.pal1 != 0x17 {
            return Err("Signal Chat #26 Desk Menu MD01 Remember/Amber save failed".to_string());
        }
        // Cold reload from MD01 SRAM -> BOAT + Amber restored, then explicit FORGET wipes MD01!
        let r_forget = run_nes_rom(
            &chat_rom,
            RunConfig {
                max_frames: 360,
                sram_in: Some(r_menu_save.prg_ram.clone()),
                pad_events: vec![
                    (220, 0x10), (222, 0x00), // START -> Desk Menu
                    (240, 0x04), (242, 0x00), // DOWN -> Item 1 (PREFS: SAVED -> FORGET)
                    (260, 0x80), (262, 0x00), // A -> Forget!
                ],
                ..Default::default()
            },
        )?;
        let nt_fg = String::from_utf8_lossy(&r_forget.nametable[0..960]);
        if !nt_fg.contains("BOAT") || r_forget.pal1 != 0x17 || &r_forget.prg_ram[0x0F80..0x0F84] == b"MD01" {
            return Err("Signal Chat #26 MD01 reload or explicit FORGET wipe failed".to_string());
        }
        println!(
            "  [PASS] Signal Chat (#10/#26): 4/4 live + Motif conditioning + Desk Menu + MD01 Remember/Forget + honest REQ:08/84 (worst_nmi={} cyc)",
            r_on.max_nmi_cyc.max(r_unsup.max_nmi_cyc).max(r_motif.max_nmi_cyc).max(r_menu_save.max_nmi_cyc)
        );
    }

    // Wave 14: Prompt Painter (#6)
    let paint_rom = repo_root.join("build/prompt_painter_sxrom.nes");
    if paint_rom.exists() {
        verify_postcard_gallery(&paint_rom)?;
        crate::game_checks::check_harbor_edit(&paint_rom)?;
        println!("=== Wave 14: Prompt Painter (Issue #6, pure Rust) ===");
        let exp_lh = iref.expected_tuples(&[1, 385], 4);
        let exp_hb = iref.expected_tuples(&[1, 403], 4);
        // Scene A: Lighthouse + Storm (MODEL ON)
        let r_a1 = run_nes_rom(
            &paint_rom,
            RunConfig {
                max_frames: 6500,
                pad_events: vec![(220, 0x80), (222, 0x00)],
                expect: exp_lh.clone(),
                capture_frame_at: Some(6300),
                ..Default::default()
            },
        )?;
        // Repeat same prompt + seed -> bit-identical framebuffer!
        let r_a2 = run_nes_rom(
            &paint_rom,
            RunConfig {
                max_frames: 6500,
                pad_events: vec![(220, 0x80), (222, 0x00)],
                expect: exp_lh,
                capture_frame_at: Some(6300),
                ..Default::default()
            },
        )?;
        if r_a1.captured_fb != r_a2.captured_fb {
            return Err("Prompt Painter repeat-seed framebuffer was not bit-identical!".to_string());
        }
        // Scene B: Harbor + Clear (DOWN -> Harbor, RIGHT -> Clear, A -> paint)
        let r_b = run_nes_rom(
            &paint_rom,
            RunConfig {
                max_frames: 6500,
                pad_events: vec![
                    (215, 0x04), (217, 0x00),
                    (225, 0x01), (227, 0x00),
                    (235, 0x80), (237, 0x00),
                ],
                expect: exp_hb,
                capture_frame_at: Some(6300),
                ..Default::default()
            },
        )?;
        // Verify semantic tilemap difference (not just palette!)
        let tile_diffs = r_a1.nametable[0..960]
            .iter()
            .zip(r_b.nametable[0..960].iter())
            .filter(|(a, b)| a != b)
            .count();
        if tile_diffs < 40 {
            return Err(format!(
                "Prompt Painter contrasting prompts differed by only {} tiles (< 40)",
                tile_diffs
            ));
        }
        // Grammar procedural control (SELECT -> GRAMMAR, A -> instant paint)
        let r_gram = run_nes_rom(
            &paint_rom,
            RunConfig {
                max_frames: 320,
                pad_events: vec![
                    (215, 0x20), (217, 0x00),
                    (230, 0x80), (232, 0x00),
                ],
                ..Default::default()
            },
        )?;
        if !r_gram.tokens.is_empty()
            || r_a1.max_nmi_cyc > NTSC_VBLANK_BUDGET
            || r_b.max_nmi_cyc > NTSC_VBLANK_BUDGET
        {
            return Err("Prompt Painter grammar control or NMI budget failed".to_string());
        }
        if save_captures {
            if let Some(ref fb) = r_a1.captured_fb {
                write_png_rgb24(&cap_dir.join("prompt_painter_lighthouse.png"), fb)?;
            }
            if let Some(ref fb) = r_b.captured_fb {
                write_png_rgb24(&cap_dir.join("prompt_painter_harbor.png"), fb)?;
            }
        }
        println!(
            "  [PASS] Prompt Painter: repeat-seed bit-identical + contrasting prompts differ by {} tiles + GRAMMAR control (worst_nmi={} cyc)",
            tile_diffs,
            r_a1.max_nmi_cyc.max(r_b.max_nmi_cyc)
        );
    }

    // Wave 15: On-Cart 6502 Speech / Phoneme Synth (#7)
    let voice_rom = repo_root.join("build/signal_voice_sxrom.nes");
    if voice_rom.exists() {
        crate::voice_checks::verify(repo_root, false)?;
        println!("=== Wave 15: On-Cart 6502 Phoneme Synth (Issue #7, pure Rust) ===");
        let exp_v0 = iref.expected_tuples(&[1, 338, 286], 4);
        let exp_v1 = iref.expected_tuples(&[1, 346], 4);
        let mut caps = Vec::new();
        if save_captures {
            caps.push((6200, cap_dir.join("signal_voice_sxrom.png")));
        }
        // Line 0: BOS + " She was" -> live generated text spoken via 6502 phoneme synth
        let r_v0 = run_nes_rom(
            &voice_rom,
            RunConfig {
                max_frames: 6500,
                pad_events: vec![(220, 0x80), (222, 0x00)],
                expect: exp_v0,
                record_apu: true,
                capture_pngs: caps,
                ..Default::default()
            },
        )?;
        // Reject control: Line 1 (BOS + " He") must produce a DISTINCT APU phoneme trace!
        let r_v1 = run_nes_rom(
            &voice_rom,
            RunConfig {
                max_frames: 6500,
                pad_events: vec![
                    (215, 0x04), (217, 0x00),
                    (225, 0x80), (227, 0x00),
                ],
                expect: exp_v1,
                record_apu: true,
                ..Default::default()
            },
        )?;
        // Extract phoneme pitch/noise register writes ($4002/$4003/$400A/$400E)
        let sig0: Vec<(u16, u8)> = r_v0
            .apu_writes
            .iter()
            .filter(|(_, a, _)| matches!(a, 0x4002 | 0x4003 | 0x400A | 0x400E))
            .map(|&(_, a, v)| (a, v))
            .collect();
        let sig1: Vec<(u16, u8)> = r_v1
            .apu_writes
            .iter()
            .filter(|(_, a, _)| matches!(a, 0x4002 | 0x4003 | 0x400A | 0x400E))
            .map(|&(_, a, v)| (a, v))
            .collect();
        if sig0.len() < 12 || sig1.len() < 12 {
            return Err(format!(
                "Signal Voice phoneme synth wrote too few APU events: {} / {}",
                sig0.len(),
                sig1.len()
            ));
        }
        if sig0 == sig1 {
            return Err("Signal Voice reject control FAILED: two distinct lines produced identical APU trace!".to_string());
        }
        if r_v0.max_nmi_cyc > NTSC_VBLANK_BUDGET || r_v1.max_nmi_cyc > NTSC_VBLANK_BUDGET {
            return Err("Signal Voice NMI VBlank overrun".to_string());
        }
        println!(
            "  [PASS] Signal Voice: live generated text synthesized ({} vs {} APU phoneme writes, distinct reject-control traces, worst_nmi={} cyc)",
            sig0.len(),
            sig1.len(),
            r_v0.max_nmi_cyc.max(r_v1.max_nmi_cyc)
        );
    }

    // Wave 24a: Intermission Club (#27)
    let club_rom = repo_root.join("build/intermission_club_sxrom.nes");
    if club_rom.exists() {
        crate::game_checks::check_club(repo_root, &mut iref)?;
        println!("=== Wave 24a: Intermission Club Comedy/Storytelling Prototype (Issue #27) ===");
        let exp_club = iref.expected_tuples(&[1, 385], 4);
        let mut caps_ic = Vec::new();
        if save_captures {
            caps_ic.push((6100, cap_dir.join("intermission_club_sxrom.png")));
        }
        let r_fam = run_nes_rom(
            &club_rom,
            RunConfig {
                max_frames: 6400,
                pad_events: vec![(220, 0x80), (222, 0x00)],
                expect: exp_club,
                capture_pngs: caps_ic,
                ..Default::default()
            },
        )?;
        let nt_fam = String::from_utf8_lossy(&r_fam.nametable[0..960]);
        if !nt_fam.contains("ALL-AGES") || !nt_fam.contains("CALLBACK: WHAT A DAY.") {
            return Err("Intermission Club All-Ages room/callback missing".to_string());
        }
        // Switch to AFTER HOURS (SELECT), toggle AUTH (START), perform, then switch back to ALL-AGES -> prove isolation!
        let r_ah = run_nes_rom(
            &club_rom,
            RunConfig {
                max_frames: 340,
                pad_events: vec![
                    (215, 0x20), (217, 0x00), // SELECT -> AFTER HOURS (Amber!)
                    (230, 0x10), (232, 0x00), // START -> AUTH CTRL
                    (245, 0x80), (247, 0x00), // A -> Perform After Hours set
                ],
                ..Default::default()
            },
        )?;
        let nt_ah = String::from_utf8_lossy(&r_ah.nametable[0..960]);
        if !nt_ah.contains("AFTER HOURS") || !nt_ah.contains("HECKLER LAUGHS") || r_ah.pal1 != 0x17 {
            return Err("Intermission Club After Hours room/palette/copy check failed".to_string());
        }
        // Return to ALL-AGES must clear After Hours text completely!
        let r_back = run_nes_rom(
            &club_rom,
            RunConfig {
                max_frames: 360,
                pad_events: vec![
                    (215, 0x20), (217, 0x00),
                    (230, 0x10), (232, 0x00),
                    (245, 0x80), (247, 0x00),
                    (270, 0x20), (272, 0x00), // SELECT back to ALL-AGES -> wipes stage!
                ],
                ..Default::default()
            },
        )?;
        let nt_back = String::from_utf8_lossy(&r_back.nametable[0..960]);
        if nt_back.contains("HECKLER") || !nt_back.contains("ALL-AGES") {
            return Err("Intermission Club room switch leaked After Hours text into All-Ages!".to_string());
        }
        // #27: Backstage warm-up (idle B) + deliberate refused Prop 3 ("CLASSIFIED MEMO") -> 0 live tokens + in-character refusal!
        let r_ref = run_nes_rom(
            &club_rom,
            RunConfig {
                max_frames: 380,
                pad_events: vec![
                    (215, 0x40), (217, 0x00), // B idle -> Backstage mic-check warm-up!
                    (245, 0x01), (247, 0x00), // R -> Prop 1
                    (260, 0x01), (262, 0x00), // R -> Prop 2
                    (275, 0x01), (277, 0x00), // R -> Prop 3 (CLASSIFIED MEMO!)
                    (295, 0x80), (297, 0x00), // A -> Refused in character!
                ],
                ..Default::default()
            },
        )?;
        let nt_ref = String::from_utf8_lossy(&r_ref.nametable[0..960]);
        if !nt_ref.contains("CLASSIFIED MEMO") || !nt_ref.contains("REFUSED") || !r_ref.tokens.is_empty() {
            return Err("Intermission Club #27 refused prompt or selector refresh failed".to_string());
        }
        if r_fam.max_nmi_cyc > NTSC_VBLANK_BUDGET || r_ah.max_nmi_cyc > NTSC_VBLANK_BUDGET || r_ref.max_nmi_cyc > NTSC_VBLANK_BUDGET {
            return Err("Intermission Club NMI overrun".to_string());
        }
        println!(
            "  [PASS] Intermission Club (#27): 3-beat live + Backstage mic warm-up + CLASSIFIED refusal + room isolation (worst_nmi={} cyc)",
            r_fam.max_nmi_cyc.max(r_ah.max_nmi_cyc).max(r_ref.max_nmi_cyc)
        );
    }

    // Wave 24b: Low Water RPG Village (#28)
    let lw_rom = repo_root.join("build/low_water_sxrom.nes");
    if lw_rom.exists() {
        crate::game_checks::check_village(repo_root, &mut iref)?;
        println!("=== Wave 24b: Low Water RPG Village Prototype (Issue #28) ===");
        // Route 1: Walk to Tide Gate (R, R) -> A (Divert for Ferry) -> walk to Dock (R, R) -> verify Ferryman reacts + LW01 SRAM!
        let r_ferry = run_nes_rom(
            &lw_rom,
            RunConfig {
                max_frames: 360,
                pad_events: vec![
                    (215, 0x01), (217, 0x00), // R -> Gardens
                    (230, 0x01), (232, 0x00), // R -> Tide Gate
                    (245, 0x80), (247, 0x00), // A -> DIVERT FOR FERRY
                    (265, 0x01), (267, 0x00), // R -> Inn
                    (280, 0x01), (282, 0x00), // R -> Dock (Ferryman!)
                ],
                ..Default::default()
            },
        )?;
        let nt_f = String::from_utf8_lossy(&r_ferry.nametable[0..960]);
        if !nt_f.contains("YOU SAVED MY RUN") || &r_ferry.prg_ram[0x0F80..0x0F84] != b"LW01" || r_ferry.prg_ram[0x0F84] != 1 {
            return Err("Low Water Ferry route reaction or LW01 SRAM failed".to_string());
        }
        // Reload SRAM -> walk to Inn (L) -> trigger history-conditioned live rumor ([1,338] for Ferry!)
        let exp_lw_f = iref.expected_tuples(&[1, 338], 4);
        let mut caps_lw = Vec::new();
        if save_captures {
            caps_lw.push((6150, cap_dir.join("low_water_sxrom.png")));
        }
        let r_inn = run_nes_rom(
            &lw_rom,
            RunConfig {
                max_frames: 6400,
                sram_in: Some(r_ferry.prg_ram.clone()),
                pad_events: vec![
                    (215, 0x02), (217, 0x00), // L -> Inn Board (reloaded with Ferry decision!)
                    (235, 0x80), (237, 0x00), // A -> History-conditioned 4-tok live rumor
                ],
                expect: exp_lw_f,
                capture_pngs: caps_lw,
                ..Default::default()
            },
        )?;
        // Route 2: Fresh boot -> Tide Gate -> B (Save Seed Beds) -> walk to Gardens -> Keeper reacts differently!
        let r_beds = run_nes_rom(
            &lw_rom,
            RunConfig {
                max_frames: 360,
                pad_events: vec![
                    (215, 0x01), (217, 0x00), // Gardens
                    (230, 0x01), (232, 0x00), // Tide Gate
                    (245, 0x40), (247, 0x00), // B -> SAVE SEED BEDS
                    (265, 0x02), (267, 0x00), // L -> Gardens (Seed Keeper!)
                ],
                ..Default::default()
            },
        )?;
        let nt_b = String::from_utf8_lossy(&r_beds.nametable[0..960]);
        if !nt_b.contains("YOU SAVED THE SEEDS") || r_beds.prg_ram[0x0F84] != 2 {
            return Err("Low Water Seed Beds route reaction or LW01 SRAM failed".to_string());
        }
        // Route 3 (#28): Witness memory! Talk to Ferryman at Dock FIRST (A), then throw Gate for Ferry -> Ferryman says "YOU KEPT YOUR WORD"!
        let r_wit = run_nes_rom(
            &lw_rom,
            RunConfig {
                max_frames: 400,
                pad_events: vec![
                    (215, 0x80), (217, 0x00), // A at Dock -> witness Ferryman!
                    (230, 0x01), (232, 0x00), // R -> Gardens
                    (245, 0x01), (247, 0x00), // R -> Tide Gate
                    (260, 0x80), (262, 0x00), // A -> DIVERT FOR FERRY
                    (280, 0x01), (282, 0x00), // R -> Inn
                    (295, 0x01), (297, 0x00), // R -> Dock (Ferryman remembers!)
                ],
                ..Default::default()
            },
        )?;
        let nt_w = String::from_utf8_lossy(&r_wit.nametable[0..960]);
        if !nt_w.contains("YOU KEPT YOUR WORD") {
            return Err("Low Water #28 witness-aware Ferryman memory reaction failed".to_string());
        }
        if r_inn.max_nmi_cyc > NTSC_VBLANK_BUDGET || r_beds.max_nmi_cyc > NTSC_VBLANK_BUDGET || r_wit.max_nmi_cyc > NTSC_VBLANK_BUDGET {
            return Err("Low Water NMI overrun".to_string());
        }
        println!(
            "  [PASS] Low Water (#28): Ferry vs Seed Beds + witness memory + dynamic water + LW01 SRAM + 4/4 rumor (worst_nmi={} cyc)",
            r_inn.max_nmi_cyc.max(r_beds.max_nmi_cyc).max(r_wit.max_nmi_cyc)
        );
    }

    // Wave 24c: Nowhere AM Procedural Radio (#31)
    let na_rom = repo_root.join("build/nowhere_am_sxrom.nes");
    if na_rom.exists() {
        crate::game_checks::check_radio(repo_root)?;
        println!("=== Wave 24c: Nowhere AM Procedural & Spoken Radio Prototype (Issue #31) ===");
        // 3 consecutive healthy SRAM cold boots MUST produce 3 strictly distinct non-repeating Edition Cards!
        let r_b1 = run_nes_rom(&na_rom, RunConfig { max_frames: 240, ..Default::default() })?;
        let r_b2 = run_nes_rom(
            &na_rom,
            RunConfig { max_frames: 240, sram_in: Some(r_b1.prg_ram.clone()), ..Default::default() },
        )?;
        let r_b3 = run_nes_rom(
            &na_rom,
            RunConfig { max_frames: 240, sram_in: Some(r_b2.prg_ram.clone()), ..Default::default() },
        )?;
        let nt1 = String::from_utf8_lossy(&r_b1.nametable[0..960]).into_owned();
        let nt2 = String::from_utf8_lossy(&r_b2.nametable[0..960]).into_owned();
        let nt3 = String::from_utf8_lossy(&r_b3.nametable[0..960]).into_owned();
        if !nt1.contains("EDITION #01") || !nt2.contains("EDITION #18") || !nt3.contains("EDITION #35") {
            return Err("Nowhere AM consecutive healthy boots did not step editions cleanly (#01 -> #18 -> #35)".to_string());
        }
        // Fixed-seed repro override (SELECT -> Edition #00) + Live 4-token segment + 2A03 synth!
        let exp_na0 = iref.expected_tuples(&[1, 403], 4);
        let mut caps_na = Vec::new();
        if save_captures {
            caps_na.push((6150, cap_dir.join("nowhere_am_sxrom.png")));
        }
        let r_live = run_nes_rom(
            &na_rom,
            RunConfig {
                max_frames: 6400,
                sram_in: Some(r_b3.prg_ram.clone()),
                pad_events: vec![
                    (215, 0x20), (217, 0x00), // SELECT -> Fixed-seed Edition #00!
                    (235, 0x80), (237, 0x00), // A -> On-air live segment + $4011 7-bit DAC formant speech
                ],
                expect: exp_na0,
                record_apu: true,
                capture_pngs: caps_na,
                ..Default::default()
            },
        )?;
        let nt_l = String::from_utf8_lossy(&r_live.nametable[0..960]);
        let dac_vals: Vec<u8> = r_live
            .apu_writes
            .iter()
            .filter(|(_, a, _)| *a == 0x4011)
            .map(|&(_, _, v)| v)
            .collect();
        let dac_cnt = dac_vals.len();
        let ramp_ok = dac_cnt >= 200
            && dac_vals.first() == Some(&0x00)
            && dac_vals.last() == Some(&0x00)
            && dac_vals.iter().copied().max().unwrap_or(0) >= 0x40;
        if !nt_l.contains("EDITION #00")
            || !nt_l.contains("CALLER:")
            || !nt_l.contains("SIGN-OFF:")
            || !ramp_ok
            || r_live.max_nmi_cyc > NTSC_VBLANK_BUDGET
        {
            return Err(format!("Nowhere AM fixed-seed live/3-beat/$4011 DAC check failed (dac_cnt={}, ramp_ok={}, nmi={})", dac_cnt, ramp_ok, r_live.max_nmi_cyc));
        }
        // #31: Captions-Only Mute toggle (UP) -> 0 $4011 DAC writes while still emitting full captions!
        let r_mute = run_nes_rom(
            &na_rom,
            RunConfig {
                max_frames: 6400,
                sram_in: Some(r_b3.prg_ram.clone()),
                pad_events: vec![
                    (215, 0x20), (217, 0x00), // SELECT -> Edition #00
                    (230, 0x08), (232, 0x00), // UP -> MUTED (CAPTIONS ONLY)
                    (245, 0x80), (247, 0x00), // A -> On-air live captions, 0 DAC writes!
                ],
                expect: iref.expected_tuples(&[1, 403], 4),
                record_apu: true,
                ..Default::default()
            },
        )?;
        let mute_dac = r_mute.apu_writes.iter().filter(|(_, a, _)| *a == 0x4011).count();
        if mute_dac != 0 || !String::from_utf8_lossy(&r_mute.nametable[0..960]).contains("MUTED") {
            return Err(format!("Nowhere AM #31 mute captions-only check failed (mute_dac={})", mute_dac));
        }
        println!(
            "  [PASS] Nowhere AM (#31): 3/3 cold editions (#01->#18->#35) + 3-beat show + {} click-free $4011 DAC writes + Mute=0 DAC (worst_nmi={} cyc)",
            dac_cnt, r_live.max_nmi_cyc.max(r_mute.max_nmi_cyc)
        );
    }

    // Wave 24d: TURTLE Cozy Slow-LLM Multi-Day Journey Cart
    let tr_rom = repo_root.join("build/turtle_sxrom.nes");
    if tr_rom.exists() {
        crate::game_checks::check_pond(repo_root, &mut iref)?;
        crate::game_checks::check_performance_cues(repo_root)?;
        println!("=== Wave 24d: TURTLE Slow-LLM Multi-Day Journey Cartridge ===");
        let r_day1 = run_nes_rom(
            &tr_rom,
            RunConfig {
                max_frames: 340,
                pad_events: vec![
                    (215, 0x01), (217, 0x00), // R step 1 (x=4)
                    (230, 0x01), (232, 0x00), // R step 2 (x=5)
                    (245, 0x08), (247, 0x00), // UP nibble clover
                    (260, 0x04), (262, 0x00), // DOWN cozy tuck
                ],
                ..Default::default()
            },
        )?;
        let nt1 = String::from_utf8_lossy(&r_day1.nametable[0..960]);
        if !nt1.contains("DAY:01")
            || &r_day1.prg_ram[0x0F80..0x0F84] != b"TR01"
            || r_day1.prg_ram[0x0F86] != 2
            || r_day1.prg_ram[0x0F87] != 1
        {
            return Err("TURTLE Day 1 waddle/clover or TR01 SRAM check failed".to_string());
        }
        // Boot 2: reload TR01 SRAM -> Day advances DAY:01 -> DAY:02, STEP:02, CLOVER:01 (idx 7 -> [1, 405]), press A for 4/4 live pond thought!
        let exp_tr = iref.expected_tuples(&[1, 405], 4);
        let mut caps_tr = Vec::new();
        if save_captures {
            caps_tr.push((6150, cap_dir.join("turtle_sxrom.png")));
        }
        crate::game_checks::saved_boot(&tr_rom, &r_day1.prg_ram, vec![], 240)?;
        let r_day2 = run_nes_rom(
            &tr_rom,
            RunConfig {
                max_frames: 6400,
                sram_in: Some(r_day1.prg_ram.clone()),
                pad_events: vec![
                    (220, 0x80), (222, 0x00), // A -> slow 6502 pond thought!
                ],
                expect: exp_tr,
                capture_pngs: caps_tr,
                ..Default::default()
            },
        )?;
        let nt2 = String::from_utf8_lossy(&r_day2.nametable[0..960]);
        if !nt2.contains("DAY:02")
            || !nt2.contains("STEP:02")
            || !nt2.contains("ZONE: WEST MOSS")
            || !nt2.contains("MEM: DAY 02  ST 02  CL 01")
        {
            return Err("TURTLE Day 2 SRAM persistence, fact line, or Pond Zone check failed".to_string());
        }
        crate::game_checks::check_turtle_grounded(repo_root, &mut iref)?;
        // B-cancel during live thought must abort cleanly with 0 stale tokens
        let r_can = run_nes_rom(
            &tr_rom,
            RunConfig {
                max_frames: 600,
                sram_in: Some(r_day1.prg_ram.clone()),
                pad_events: vec![
                    (215, 0x80), (217, 0x00), // A -> start live ponder
                    (260, 0x40), (262, 0x00), // B -> nap cancel!
                ],
                ..Default::default()
            },
        )?;
        let nt_c = String::from_utf8_lossy(&r_can.nametable[0..960]);
        if !nt_c.contains("THOUGHT CANCELLED") || r_day2.max_nmi_cyc > NTSC_VBLANK_BUDGET || r_can.max_nmi_cyc > NTSC_VBLANK_BUDGET {
            return Err(format!(
                "TURTLE B-cancel or NMI check failed (nap={}, d2_nmi={}, can_nmi={}, row='{}')",
                nt_c.contains("THOUGHT CANCELLED"),
                r_day2.max_nmi_cyc,
                r_can.max_nmi_cyc,
                String::from_utf8_lossy(&r_can.nametable[608..640])
            ));
        }
        println!(
            "  [PASS] TURTLE: 2bpp pond + multi-day TR01 SRAM (DAY:01->DAY:02) + 4/4 live pond thought + B-cancel safe (worst_nmi={} cyc)",
            r_day1.max_nmi_cyc.max(r_day2.max_nmi_cyc)
        );
    }

    // Wave 29: PULSE DECK - Endless LLM-Driven 4-Channel 2A03 Electronica Groovebox
    let pd_rom = repo_root.join("build/pulse_deck_sxrom.nes");
    if pd_rom.exists() {
        crate::music_checks::verify(repo_root, false)?;
        println!("=== Wave 29: PULSE DECK Endless LLM-Driven 2A03 Electronica Groovebox ===");
        // 1. Leave-it-playing cold boot (ZERO pad presses!): must play all 4 2A03 channels continuously
        //    during live stories260K inference AND evolve the groove 4 times (EVOLVE:04)!
        let exp_pd = iref.expected_tuples(&[1, 403], 4);
        let mut caps_pd = Vec::new();
        if save_captures {
            caps_pd.push((4403, cap_dir.join("pulse_deck_sxrom.png")));
        }
        let r_house = run_nes_rom(
            &pd_rom,
            RunConfig {
                // Exactly the first phrase; the next phrase emits from frame 5358.
                max_frames: 5000,
                expect: exp_pd,
                record_apu: true,
                capture_pngs: caps_pd,
                ..Default::default()
            },
        )?;
        let p1_cnt = r_house.apu_writes.iter().filter(|(_, a, _)| *a == 0x4003).count();
        let p2_cnt = r_house.apu_writes.iter().filter(|(_, a, _)| *a == 0x4007).count();
        let tri_cnt = r_house.apu_writes.iter().filter(|(_, a, _)| *a == 0x400B).count();
        let noi_cnt = r_house.apu_writes.iter().filter(|(_, a, _)| *a == 0x400F).count();
        let nt_h = String::from_utf8_lossy(&r_house.nametable[0..960]);
        if p1_cnt < 100 || p2_cnt < 50 || tri_cnt < 100 || noi_cnt < 100 || !nt_h.contains("VIBE: HOUSE") || !nt_h.contains("EVOLVE:04") {
            return Err(format!(
                "Pulse Deck autonomous HOUSE 4-channel/LLM check failed (p1={} p2={} tri={} noi={}, evolve_ok={})",
                p1_cnt, p2_cnt, tri_cnt, noi_cnt, nt_h.contains("EVOLVE:04")
            ));
        }
        // 2. Genre switch (RIGHT -> TRANCE 150 BPM + A drop + B pause AI while beat keeps pumping!)
        let r_trance = run_nes_rom(
            &pd_rom,
            RunConfig {
                max_frames: 450,
                pad_events: vec![
                    (215, 0x40), (217, 0x00), // B -> pause AI cleanly while beat keeps playing
                    (260, 0x01), (262, 0x00), // RIGHT -> switch vibe to TRANCE (150 BPM!)
                    (280, 0x80), (282, 0x00), // A -> synth drop/fill!
                ],
                record_apu: true,
                ..Default::default()
            },
        )?;
        let nt_t = String::from_utf8_lossy(&r_trance.nametable[0..960]);
        let house_sig: Vec<(u16, u8)> = r_house.apu_writes.iter().take(40).map(|&(_, a, v)| (a, v)).collect();
        let trance_sig: Vec<(u16, u8)> = r_trance.apu_writes.iter().rev().take(40).map(|&(_, a, v)| (a, v)).collect();
        if !nt_t.contains("VIBE: TRANCE") || !nt_t.contains("150 BPM") || house_sig == trance_sig {
            return Err("Pulse Deck TRANCE vibe switch or distinct 2A03 trace failed".to_string());
        }
        if r_house.max_nmi_cyc > NTSC_VBLANK_BUDGET || r_trance.max_nmi_cyc > NTSC_VBLANK_BUDGET {
            return Err(format!(
                "Pulse Deck NMI VBlank overrun: house={} trance={}",
                r_house.max_nmi_cyc, r_trance.max_nmi_cyc
            ));
        }
        println!(
            "  [PASS] PULSE DECK: autonomous 4/4 LLM evolution (EVOLVE:04) + continuous 4-ch 2A03 EDM (P1={} P2={} TRI={} NOI={}) + TRANCE/Drop/B-pause (worst_nmi={} cyc)",
            p1_cnt, p2_cnt, tri_cnt, noi_cnt, r_house.max_nmi_cyc.max(r_trance.max_nmi_cyc)
        );
    }

    // Wave 30: 6502 Agent Studio, On-Cart Keyboard + tok512 Encoder, $4011 Voice & Live Bench
    let pi_rom = repo_root.join("build/pi_harness_sxrom.nes");
    if pi_rom.exists() {
        println!("=== Wave 30: 6502 Agent Studio, Keyboard, $4011 Voice & Benchmark ===");
        verify_studio_guide(&pi_rom)?;
        let exp_pi = iref.expected_tuples(&[1, 403], 4);
        let mut caps_pi = Vec::new();
        if save_captures {
            caps_pi.push((6150, cap_dir.join("pi_harness_chat.png")));
        }
        let r_chat = run_nes_rom(
            &pi_rom,
            RunConfig {
                max_frames: 6400,
                pad_events: vec![
                    (215, 0x80), (217, 0x00), // A -> type 'a' on on-screen keyboard ("Oncea")
                    (230, 0x40), (232, 0x00), // B -> backspace cleanly back to "Once"
                    (245, 0x10), (247, 0x00), // START -> SEND via real on-cart tok512 encoder!
                ],
                expect: exp_pi.clone(),
                record_apu: true,
                capture_pngs: caps_pi,
                ..Default::default()
            },
        )?;
        let nt_c = String::from_utf8_lossy(&r_chat.nametable[0..960]);
        let dac_vals: Vec<u8> = r_chat.apu_writes.iter().filter(|(_, a, _)| *a == 0x4011).map(|&(_, _, v)| v).collect();
        let dac_ok = dac_vals.len() >= 200
            && dac_vals.first() == Some(&0x00)
            && dac_vals.last() == Some(&0x00)
            && dac_vals.iter().copied().max().unwrap_or(0) >= 0x40;
        if !nt_c.contains("[AI]") || !nt_c.contains("[TOOL:") || !dac_ok {
            return Err(format!(
                "PI-6502 CHAT/Tool/$4011 voice check failed (ai={}, tool={}, dac_cnt={})",
                nt_c.contains("[AI]"),
                nt_c.contains("[TOOL:"),
                dac_vals.len()
            ));
        }
        // 2. [AGENT]: SELECT -> AGENT tab -> A switch System Prompt preset -> verify PI01 SRAM persistence on reload!
        let r_ag = run_nes_rom(
            &pi_rom,
            RunConfig {
                max_frames: 320,
                pad_events: vec![
                    (215, 0x20), (217, 0x00), // SELECT -> [AGENT] tab
                    (235, 0x80), (237, 0x00), // A -> STORYTELLER -> SCOUT (One) + save PI01 SRAM!
                ],
                ..Default::default()
            },
        )?;
        if &r_ag.prg_ram[0x0F80..0x0F84] != b"PI01" || r_ag.prg_ram[0x0F84] != 1 {
            return Err("PI-6502 AGENT preset PI01 SRAM persistence failed".to_string());
        }
        let r_ag_reload = crate::game_checks::saved_boot(
            &pi_rom, &r_ag.prg_ram, vec![(215, 0x20), (217, 0x00)], 260)?;
        if !String::from_utf8_lossy(&r_ag_reload.nametable[0..960]).contains("SCOUT") {
            return Err("PI-6502 PI01 SRAM cold reload did not restore SCOUT System Prompt".to_string());
        }
        // 3. [BENCH]: SELECT x 2 -> BENCH tab -> A run live timed 4-token benchmark!
        let mut caps_bm = Vec::new();
        if save_captures {
            caps_bm.push((9700, cap_dir.join("pi_harness_bench.png")));
        }
        let r_bm = run_nes_rom(
            &pi_rom,
            RunConfig {
                max_frames: 10000,
                pad_events: vec![
                    (215, 0x20), (217, 0x00), // SELECT -> AGENT
                    (230, 0x20), (232, 0x00), // SELECT -> BENCH
                    (250, 0x40), (252, 0x00), // B explicitly labels this run as emulated.
                    (3800, 0x80), (3802, 0x00), // A starts after the idle PRG scan.
                ],
                expect: exp_pi,
                capture_pngs: caps_bm,
                ..Default::default()
            },
        )?;
        let nt_b = String::from_utf8_lossy(&r_bm.nametable[0..960]);
        let bytes = std::fs::read(&pi_rom).map_err(|e| e.to_string())?;
        let fingerprint = crc16_ccitt(&bytes[16..], 0xffff);
        let label_matches = |env: &str| nt_b.contains(&format!("B:{env} PRG CRC16:{fingerprint:04X}"));
        let frame_value = |label: &str| nt_b.split_once(label).and_then(|(_, tail)| tail.get(..5))
            .and_then(|value| value.strip_suffix('F')).and_then(|hex| u32::from_str_radix(hex, 16).ok());
        let first = frame_value("TTFT:").ok_or("missing first token frame count")?;
        let total = frame_value("4-TOK:").ok_or("missing full frame count")?;
        if !label_matches("EMULATOR") || label_matches("CONSOLE ") || !nt_b.contains("RES SAT:00")
            || r_bm.tokens.len() != 4 || !nt_b.contains(&format!("CRC:0x{:04X}", r_bm.tokens[3].crc)) || first == 0 || total <= first
            || (total - first).abs_diff(r_bm.tokens[3].frame - r_bm.tokens[0].frame) > 1
        {
            return Err(format!("Studio bench identity or frame timing failed: expected PRG {fingerprint:04X}, panel {nt_b}"));
        }
        println!("  [PASS] Studio emulator bench PRG CRC16 {fingerprint:04X}, T2 4/4: first {first} frames, total {total} frames");

        // 4. [BENCH JOKE]: SELECT x 2 -> DOWN -> JOKE mode -> A run live Top-4 joke + $4011 voice!
        let r_joke = run_nes_rom(
            &pi_rom,
            RunConfig {
                max_frames: 11200,
                pad_events: vec![
                    (215, 0x20), (217, 0x00), // SELECT -> AGENT
                    (230, 0x20), (232, 0x00), // SELECT -> BENCH
                    (245, 0x04), (247, 0x00), // DOWN -> MODE: JOKE (The funny) [T4]
                    (260, 0x80), (262, 0x00), // A -> RUN LIVE JOKE BENCHMARK!
                ],
                record_apu: true,
                ..Default::default()
            },
        )?;
        let nt_j = String::from_utf8_lossy(&r_joke.nametable[0..960]);
        let joke_dac = r_joke.apu_writes.iter().filter(|(_, a, _)| *a == 0x4011).count();
        if r_joke.tokens.len() != 4 || !nt_j.contains("JOKE") || joke_dac < 200
            || !nt_j.contains(&format!("CRC:0x{:04X}", r_joke.tokens[3].crc)) {
            return Err(format!(
                "PI-6502 BENCH JOKE mode check failed (toks={}, joke_hdr={}, dac={})",
                r_joke.tokens.len(),
                nt_j.contains("JOKE"),
                joke_dac
            ));
        }
        let worst_pi = r_chat
            .max_nmi_cyc
            .max(r_ag.max_nmi_cyc)
            .max(r_bm.max_nmi_cyc)
            .max(r_joke.max_nmi_cyc);
        if worst_pi > NTSC_VBLANK_BUDGET {
            return Err(format!("PI-6502 NMI VBlank overrun: {} cyc", worst_pi));
        }
        println!(
            "  [PASS] PI-6502: on-cart keyboard + tok512 encode + 4/4 live + token-ID tool dispatch + {} $4011 DAC writes + PI01 SRAM + live STD/JOKE BENCH (worst_nmi={} cyc)",
            dac_vals.len(), worst_pi
        );
    }
    Ok(())
}
