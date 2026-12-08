//! Pure-Rust end-to-end ROM verification suites (replacing all test/emu/*.py scripts).

use crate::nes_emu::{
    run_nes_rom, write_png_rgb24, RunConfig, NTSC_CLOCK_HZ, NTSC_VBLANK_BUDGET,
};
use crate::ref_model::{crc16_update_token, IntTransformer, Tokenizer, RECEIPT_PROMPTS};
use std::path::Path;

pub fn verify_t1t2(
    repo_root: &Path,
    tok_path: &Path,
    tables_dir: &Path,
    max_tokens: usize,
) -> Result<(), String> {
    let tok = Tokenizer::load(tok_path)?;
    let mut iref = IntTransformer::load(tables_dir)?;
    let sxrom = repo_root.join("build/ricohlm_sxrom.nes");
    let mmc5 = repo_root.join("build/ricohlm_mmc5.nes");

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
    Ok(())
}

pub fn verify_replay_controls(repo_root: &Path, tables_dir: &Path) -> Result<(), String> {
    println!("=== Wave 6: Fail-Closed Controller Replay & 4 Negative Controls (pure Rust) ===");
    let mut iref = IntTransformer::load(tables_dir)?;
    let exp4 = iref.expected_tuples(&[1], 4);

    for (label, rom_rel) in [
        ("SXROM", "build/ricohlm_sxrom.nes"),
        ("MMC5", "build/ricohlm_mmc5.nes"),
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
    let sxrom = repo_root.join("build/ricohlm_sxrom.nes");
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

pub fn verify_midnight_signal(
    repo_root: &Path,
    tables_dir: &Path,
    save_captures: bool,
) -> Result<(), String> {
    println!("=== Waves 7-9: Midnight Signal EN/JA + SRAM + Cancel + Fallback (pure Rust) ===");
    let mut iref = IntTransformer::load(tables_dir)?;
    let exp_t0 = iref.expected_tuples(&[1, 338], 4);
    let exp_t1 = iref.expected_tuples(&[1, 346], 4);
    let sx_en = repo_root.join("build/midnight_signal_sxrom.nes");
    let m5_en = repo_root.join("build/midnight_signal_mmc5.nes");
    let sx_ja = repo_root.join("build/midnight_signal_ja_sxrom.nes");
    let cap_dir = repo_root.join("docs/captures");

    // 1. SXROM EN Path A -> Ending 1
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
                (215, 0x80), (217, 0x00),
                (230, 0x80), (232, 0x00),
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
    let sav1 = &r_a.prg_ram[0x0F80..0x0F90];
    if &sav1[0..4] != b"MS01" || sav1[6] != 0x01 {
        return Err(format!("Expected MS01 ending mask 0x01, got {:?}", &sav1[0..8]));
    }
    println!(
        "  [PASS] SXROM EN Path A -> Ending 1 (4/4 exact, SRAM=MS01 mask=0x01, worst_nmi={} cyc)",
        r_a.max_nmi_cyc
    );

    // 2. MMC5 EN Twist 1 (Trace the Bearing)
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

    // 3. Power-cycle SRAM reload + World Seed advance + B-cancel + Ending 2
    let r_b = run_nes_rom(
        &sx_en,
        RunConfig {
            max_frames: 720,
            sram_in: Some(r_a.prg_ram.clone()),
            pad_events: vec![
                (215, 0x01), (217, 0x00),
                (225, 0x80), (227, 0x00),
                (235, 0x04), (237, 0x00),
                (245, 0x80), (247, 0x00),
                (280, 0x40), (282, 0x00),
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
    let sav2 = &r_b.prg_ram[0x0F80..0x0F90];
    if &sav2[0..4] != b"MS01" || sav2[6] != 0x03 {
        return Err(format!("Expected MS01 ending mask 0x03, got {:?}", &sav2[0..8]));
    }
    println!(
        "  [PASS] SRAM reload + World Seed + B-cancel (0 stale toks) -> Ending 2 (mask=0x03, worst_nmi={} cyc)",
        r_b.max_nmi_cyc
    );

    // 4. Corrupt SRAM recovery + MODEL: OFF instant authored play
    let mut corrupt = vec![0u8; 32768];
    corrupt[0x0F80..0x0F84].copy_from_slice(b"MS01");
    corrupt[0x0F84] = 0xFF;
    corrupt[0x0F8F] = 0xDE; // bad checksum
    let r_off = run_nes_rom(
        &sx_en,
        RunConfig {
            max_frames: 330,
            sram_in: Some(corrupt),
            pad_events: vec![
                (215, 0x08), (217, 0x00),
                (230, 0x80), (232, 0x00),
                (245, 0x80), (247, 0x00),
                (270, 0x80), (272, 0x00),
                (290, 0x80), (292, 0x00),
            ],
            ..Default::default()
        },
    )?;
    if !r_off.tokens.is_empty() {
        return Err("Expected 0 tokens in MODEL: OFF mode".to_string());
    }
    let sav3 = &r_off.prg_ram[0x0F80..0x0F90];
    if &sav3[0..4] != b"MS01" || sav3[6] != 0x01 {
        return Err(format!("Corrupt SRAM recovery failed: {:?}", &sav3[0..8]));
    }
    println!(
        "  [PASS] Corrupt SRAM recovery + MODEL: OFF instant run (0 toks, worst_nmi={} cyc)",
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
    let exp_once = iref.expected_tuples(&[1, 403], 4);
    let wave_pads = vec![
        (232, 0x80), (234, 0x00),
        (240, 0x04), (242, 0x00),
        (282, 0x80), (284, 0x00),
        (290, 0x04), (292, 0x00),
        (332, 0x80), (334, 0x00),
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
    let mut off_pads = vec![(195, 0x20), (197, 0x00)];
    off_pads.extend_from_slice(&wave_pads);
    let r_cd_off = run_nes_rom(
        &cd_rom,
        RunConfig {
            max_frames: 400,
            pad_events: off_pads,
            ..Default::default()
        },
    )?;
    let cd_s_on = &r_cd_on.prg_ram[0x0F80..0x0F86];
    let cd_s_off = &r_cd_off.prg_ram[0x0F80..0x0F86];
    if &cd_s_on[0..4] != b"CD01" || cd_s_on[4] != 30 || cd_s_on != cd_s_off {
        return Err(format!("Comet Dispatch score mismatch ON={:?} OFF={:?}", cd_s_on, cd_s_off));
    }
    if !r_cd_off.tokens.is_empty() || r_cd_on.max_nmi_cyc > NTSC_VBLANK_BUDGET {
        return Err("Comet Dispatch MODEL OFF or NMI check failed".to_string());
    }
    println!(
        "  [PASS] Comet Dispatch: identical 30/30 60Hz score ON/OFF (CD01) + 4/4 radio sign-off (worst_nmi={} cyc)",
        r_cd_on.max_nmi_cyc.max(r_cd_off.max_nmi_cyc)
    );
    println!("ALL KIT REFERENCE GAMES PASSED (pure Rust).");
    Ok(())
}

/// Helper for Wave 13-15 research ROMs when built & present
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
        let exp_starter = iref.expected_tuples(&[1, 403], 4);
        let mut caps = Vec::new();
        if save_captures {
            caps.push((6100, cap_dir.join("signal_chat_sxrom.png")));
        }
        let r_on = run_nes_rom(
            &chat_rom,
            RunConfig {
                max_frames: 6500,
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
        println!(
            "  [PASS] Signal Chat: 4/4 live turn exact + unsupported bounded reply + B-cancel/reset (worst_nmi={} cyc)",
            r_on.max_nmi_cyc.max(r_unsup.max_nmi_cyc)
        );
    }

    // Wave 14: Prompt Painter (#6)
    let paint_rom = repo_root.join("build/prompt_painter_sxrom.nes");
    if paint_rom.exists() {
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
        println!("=== Wave 15: On-Cart 6502 Phoneme Synth (Issue #7, pure Rust) ===");
        let exp_v0 = iref.expected_tuples(&[1, 338], 4);
        let exp_v1 = iref.expected_tuples(&[1, 346], 4);
        let mut caps = Vec::new();
        if save_captures {
            caps.push((6200, cap_dir.join("signal_voice_sxrom.png")));
        }
        // Line 0: BOS + " She" -> live generated text spoken via 6502 phoneme synth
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
    Ok(())
}
