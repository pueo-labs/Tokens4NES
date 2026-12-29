//! Issue #154: Animated NES story vignette verifier on SXROM (MMC1) and EWROM (MMC5).
//!
//! Builds both pure-6502 ROMs (`examples/story_vignette/rom_sxrom.s` and `rom_mmc5.s`),
//! runs NES 2.0 + preflight checks, replays matched controller sessions through `nes_emu`
//! and the 44.1 kHz 2A03 APU synthesizer (`apu::render_with`), measures exact NMI VBlank
//! budgets, latency, audio continuity, equal-artifact-size comparisons, and runs 6 planted
//! fail-closed negative controls.
//!
//! Honest verification scope: Rust cycle-accurate NES 2.0 emulator (`nes_emu`) + 2A03 APU
//! synthesizer (`apu.rs`), not independent MesenCE replay or physical hardware.

use crate::apu;
use crate::nes_emu::bell_below::{BellQModel, fit_question_model};
use crate::nes_emu::{NTSC_VBLANK_BUDGET, PadSession, RunConfig};
use crate::nes2::{sha256_hex, verify_nes2_file};
use crate::preflight::run_preflight;
use crate::run_directory::RunDirectory;
use crate::tool_routing::extract_features;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

const BTN_A: u8 = 0x80;
const BTN_B: u8 = 0x40;
const BTN_SELECT: u8 = 0x20;
const BTN_START: u8 = 0x10;
const BTN_DOWN: u8 = 0x04;
const BTN_LEFT: u8 = 0x02;

// Zero-page telemetry addresses (examples/story_vignette/vignette.inc)
const ZP_ROOM: usize = 0x10;
const ZP_FLAGS: usize = 0x11;
const ZP_EPOCH: usize = 0x13;
const ZP_REV_STATE: usize = 0x16;
const ZP_Q_CLS: usize = 0x1C;
const ZP_Q_CRC_OK: usize = 0x1D;
const ZP_STALE_LEAKS: usize = 0x1E;
const ZP_CANCEL_COUNT: usize = 0x1F;
const ZP_FIRST_VIS_LO: usize = 0x22;
const ZP_FIRST_VIS_HI: usize = 0x23;
const ZP_DONE_VIS_LO: usize = 0x24;
const ZP_DONE_VIS_HI: usize = 0x25;
const ZP_SUBMIT_LO: usize = 0x26;
const ZP_SUBMIT_HI: usize = 0x27;
const ZP_CANCEL_LAT: usize = 0x28;
const ZP_SRAM_OK: usize = 0x2B;
const ZP_MMC5_EXRAM_OK: usize = 0x2C;
const ZP_ANIM_UPD_LO: usize = 0x38;
const ZP_ANIM_UPD_HI: usize = 0x39;
const ZP_AUDIO_MUTE_IMM: usize = 0x3A;
const ZP_ACTION_LAT: usize = 0x3B;

// RAM staging / score buffers
const RAM_Q_SC_LO: usize = 0x0348;
const RAM_Q_SC_HI: usize = 0x034B;
const RAM_ANIM_BUF: usize = 0x0350;

// Animated 6x4 tile window pixel bounds (cols 23..29, rows 5..9 -> x=184..232, y=40..72)
const WIN_X0: usize = 23 * 8;
const WIN_X1: usize = 29 * 8;
const WIN_Y0: usize = 5 * 8;
const WIN_Y1: usize = 9 * 8;

// Full-screen nametable + attribute size for equal-artifact-size baseline
const FULL_SCREEN_FRAME_BYTES: usize = 960 + 64;
const ANIM_STEPS_PER_LOOP: usize = 48;
const ANIM_LOOP_FRAMES: u32 = 240;
const DELTA_BYTES_PER_STEP: usize = 24 + 2; // 24 nametable tiles + 2 palette glow entries
const SHARED_CHR_BYTES: usize = 2048 + 512; // 128 font/bezel tiles + 32 belfry/hall tiles
const AUDIO_TABLE_BYTES: usize = 64; // 16 steps x (P1 lo/hi + Tri lo/hi)
const MODEL_WEIGHT_BYTES: usize = 198; // 3x64 i8 weights + 3x2 i16 biases
const ANIM_TABLE_BYTES: usize = 36; // pendulum + candle + glow LUTs
const SAVE_RECORD_BYTES: usize = 16; // SV01 SRAM slot

#[derive(Clone, Debug)]
pub struct AudioAudit {
    pub total_frames: usize,
    pub silent_gap_frames: usize,
    pub min_frame_rms: f64,
    pub mean_frame_rms: f64,
    pub peak_abs: i16,
    pub reg_seq_sha256: String,
    pub pcm_sha256: String,
    pub forbidden_dmc_writes: usize,
}

#[derive(Clone, Debug)]
pub struct ResourceBreakdown {
    pub rom_total_bytes: usize,
    pub fixed_bank_used_bytes: usize,
    pub code_and_ui_bytes: usize,
    pub shared_chr_bytes: usize,
    pub anim_table_bytes: usize,
    pub audio_table_bytes: usize,
    pub model_weight_bytes: usize,
    pub save_record_bytes: usize,
    pub unused_prg_padding_bytes: usize,
    pub unused_chr_padding_bytes: usize,
    pub peak_internal_ram_bytes: usize,
    pub mmc5_exram_used_bytes: usize,
    pub equal_artifact_prepacked_full_frames: usize,
    pub equal_artifact_shared_delta_steps: usize,
    pub per_step_byte_ratio: f64,
}

#[derive(Clone, Debug)]
pub struct MapperReport {
    pub mapper: String,
    pub rom_sha256: String,
    pub max_nmi_cyc: u64,
    pub max_nmi_frame: u32,
    pub nmi_budget_pct: f64,
    pub static_window_diff_pixels: usize,
    pub static_anim_updates: u16,
    pub anim_transitions_240f: usize,
    pub anim_updates_240f: u16,
    pub stationary_ui_flicker_pixels: usize,
    pub first_visible_frames: u16,
    pub complete_reply_frames: u16,
    pub action_latency_frames: u8,
    pub cancel_latency_frames: u8,
    pub cancel_count: u8,
    pub stale_leaks: u8,
    pub post_cancel_nonblank_cells: usize,
    pub post_switch_nonblank_cells: usize,
    pub model_crc_ok: bool,
    pub mmc5_exram_ok: bool,
    pub sram_reopen_ok: bool,
    pub sram_corrupt_rejected: bool,
    pub scores_motion_off: [i16; 3],
    pub scores_motion_on: [i16; 3],
    pub scores_oracle: [i16; 3],
    pub hall_scores_on: [i16; 3],
    pub hall_scores_oracle: [i16; 3],
    pub frame_240_sha256: String,
    pub audio_active: AudioAudit,
    pub audio_muted_rms: f64,
    pub resources: ResourceBreakdown,
}

#[derive(Clone, Debug)]
pub struct NegativeControlResult {
    pub id: &'static str,
    pub failed_closed: bool,
    pub detail: String,
}

fn read_u16_zp(ram: &[u8], lo: usize, hi: usize) -> u16 {
    u16::from_le_bytes([ram[lo], ram[hi]])
}

fn read_scores(ram: &[u8]) -> [i16; 3] {
    [
        i16::from_le_bytes([ram[RAM_Q_SC_LO], ram[RAM_Q_SC_HI]]),
        i16::from_le_bytes([ram[RAM_Q_SC_LO + 1], ram[RAM_Q_SC_HI + 1]]),
        i16::from_le_bytes([ram[RAM_Q_SC_LO + 2], ram[RAM_Q_SC_HI + 2]]),
    ]
}

fn nt_row_str(pad: &PadSession, row: usize, col: usize, len: usize) -> String {
    let nt = pad.nametable();
    let start = row * 32 + col;
    nt[start..start + len]
        .iter()
        .map(|&b| {
            if (0x20..0x7F).contains(&b) {
                b as char
            } else {
                ' '
            }
        })
        .collect()
}

fn tap(pad: &mut PadSession, mask: u8) -> Result<(), String> {
    pad.advance(mask, 2)?;
    pad.advance(0, 2)
}

fn rect_diff_pixels(a: &[u8], b: &[u8], x0: usize, y0: usize, x1: usize, y1: usize) -> usize {
    let mut diff = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = (y * 256 + x) * 3;
            if a[i..i + 3] != b[i..i + 3] {
                diff += 1;
            }
        }
    }
    diff
}

fn parse_map_segment_size(map_path: &Path, seg_name: &str) -> Result<usize, String> {
    let text = fs::read_to_string(map_path)
        .map_err(|e| format!("read map {}: {e}", map_path.display()))?;
    let mut in_segments = false;
    for line in text.lines() {
        if line.starts_with("Segment list:") {
            in_segments = true;
            continue;
        }
        if in_segments {
            if line.starts_with("Exports list") || line.starts_with("Imports list") {
                break;
            }
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() >= 4 && cols[0] == seg_name {
                return usize::from_str_radix(cols[3], 16)
                    .map_err(|e| format!("parse {seg_name} size '{}': {e}", cols[3]));
            }
        }
    }
    Err(format!(
        "segment {seg_name} not found in {}",
        map_path.display()
    ))
}

fn audit_apu_window(
    apu_timed: &[(u64, u16, u8)],
    start_cyc: u64,
    end_cyc: u64,
    expected_frames: usize,
) -> Result<AudioAudit, String> {
    let forbidden_dmc_writes = apu_timed.iter().filter(|e| e.1 == 0x4011).count();
    let samples = apu::render_with(apu_timed, start_cyc, end_cyc, &|_| 0u8, apu::Filter::Nes);
    let (pcm16, _clipped) = apu::to_pcm16(&samples, 1.0);
    if pcm16.len() < expected_frames * 600 {
        return Err(format!(
            "rendered PCM too short ({} samples for {expected_frames} frames)",
            pcm16.len()
        ));
    }

    let mut reg_bytes = Vec::new();
    for &(cyc, addr, val) in apu_timed {
        if (start_cyc..=end_cyc).contains(&cyc) {
            reg_bytes.extend_from_slice(&addr.to_le_bytes());
            reg_bytes.push(val);
        }
    }
    let reg_seq_sha256 = sha256_hex(&reg_bytes);

    let mut pcm_bytes = Vec::with_capacity(pcm16.len() * 2);
    for &s in &pcm16 {
        pcm_bytes.extend_from_slice(&s.to_le_bytes());
    }
    let pcm_sha256 = sha256_hex(&pcm_bytes);

    let per_frame = pcm16.len() / expected_frames.max(1);
    let mut min_rms = f64::MAX;
    let mut sum_rms = 0.0f64;
    let mut silent_gap_frames = 0usize;
    let mut peak_abs = 0i16;

    for f in 0..expected_frames {
        let lo = f * per_frame;
        let hi = ((f + 1) * per_frame).min(pcm16.len());
        let slice = &pcm16[lo..hi];
        let mut sq = 0.0f64;
        for &s in slice {
            let a = s.saturating_abs();
            if a > peak_abs {
                peak_abs = a;
            }
            let v = f64::from(s) / 32768.0;
            sq += v * v;
        }
        let rms = (sq / slice.len().max(1) as f64).sqrt();
        if rms < min_rms {
            min_rms = rms;
        }
        sum_rms += rms;
        if rms < 0.002 {
            silent_gap_frames += 1;
        }
    }

    Ok(AudioAudit {
        total_frames: expected_frames,
        silent_gap_frames,
        min_frame_rms: min_rms,
        mean_frame_rms: sum_rms / expected_frames.max(1) as f64,
        peak_abs,
        reg_seq_sha256,
        pcm_sha256,
        forbidden_dmc_writes,
    })
}

fn verify_mapper_run(
    mapper_label: &str,
    rom_path: &Path,
    map_path: &Path,
    rom_sha256: &str,
    model: &BellQModel,
) -> Result<MapperReport, String> {
    let is_mmc5 = mapper_label == "mmc5";
    verify_nes2_file(rom_path)?;
    let pf = run_preflight(rom_path, Some(map_path), None)?;
    if !pf.passed {
        return Err(format!("{mapper_label}: preflight failed"));
    }
    let rom = fs::read(rom_path).map_err(|e| format!("read {}: {e}", rom_path.display()))?;

    let mut pad = PadSession::open_with_config(
        &rom,
        RunConfig {
            record_apu: true,
            ..Default::default()
        },
    )?;

    // Boot & settle
    pad.advance(0, 15)?;
    let title = nt_row_str(&pad, 1, 2, 26);
    if title != "THE BELL BELOW: DUSK SCENE" {
        return Err(format!("{mapper_label}: unexpected title row '{title}'"));
    }
    let status0 = nt_row_str(&pad, 3, 2, 26);
    if status0 != "MOT:ON  MDL:ON  AUD:ON  C0" {
        return Err(format!(
            "{mapper_label}: unexpected boot status '{status0}'"
        ));
    }
    let model_crc_ok = pad.cpu_ram()[ZP_Q_CRC_OK] == 0x01;
    let mmc5_exram_ok = pad.cpu_ram()[ZP_MMC5_EXRAM_OK] == 0x01;
    if !model_crc_ok {
        return Err(format!(
            "{mapper_label}: 198B BellQModel CRC-16 check failed"
        ));
    }
    if is_mmc5 {
        if !mmc5_exram_ok {
            return Err("mmc5: ExRAM $5104=$02 readback verification failed".into());
        }
        if pad.exram()[..24] != pad.cpu_ram()[RAM_ANIM_BUF..RAM_ANIM_BUF + 24] {
            return Err("mmc5: ExRAM $5C00-$5C17 mirror diverged from sv_anim_buf".into());
        }
    }

    // --- Phase A: Static Baseline (motion=OFF) + Model OFF Authored Fallback ---
    tap(&mut pad, BTN_SELECT)?; // motion -> OFF
    pad.advance(0, 8)?;
    let st_static = nt_row_str(&pad, 3, 2, 26);
    if !st_static.starts_with("MOT:OFF ") {
        return Err(format!(
            "{mapper_label}: SELECT did not toggle MOT:OFF ('{st_static}')"
        ));
    }
    let upd_before_static = read_u16_zp(pad.cpu_ram(), ZP_ANIM_UPD_LO, ZP_ANIM_UPD_HI);
    let fb_static_start = pad.pixels();
    pad.advance(0, 60)?;
    let fb_static_end = pad.pixels();
    let static_window_diff_pixels = rect_diff_pixels(
        &fb_static_start,
        &fb_static_end,
        WIN_X0,
        WIN_Y0,
        WIN_X1,
        WIN_Y1,
    );
    let static_anim_updates = read_u16_zp(pad.cpu_ram(), ZP_ANIM_UPD_LO, ZP_ANIM_UPD_HI)
        .saturating_sub(upd_before_static);
    if static_window_diff_pixels != 0 || static_anim_updates != 0 {
        return Err(format!(
            "{mapper_label}: motion=OFF leaked animation ({static_window_diff_pixels} px, {static_anim_updates} updates)"
        ));
    }

    // Model OFF authored fallback control
    tap(&mut pad, BTN_START)?; // model -> OFF
    pad.advance(0, 4)?;
    tap(&mut pad, BTN_A)?; // submit prompt 0 with model=OFF
    pad.advance(0, 140)?;
    let authored_r1 = nt_row_str(&pad, 13, 2, 28);
    if !authored_r1.starts_with("MODEL OFF: AUTHORED CONTROL.") {
        return Err(format!(
            "{mapper_label}: model=OFF did not produce authored control ('{authored_r1}')"
        ));
    }
    if pad.cpu_ram()[ZP_Q_CLS] != 0xFF {
        return Err(format!(
            "{mapper_label}: model=OFF should leave sv_q_cls=0xFF, got {}",
            pad.cpu_ram()[ZP_Q_CLS]
        ));
    }

    // Model ON while motion=OFF (verifies exact 6502 classifier + fact-withholding guard)
    tap(&mut pad, BTN_START)?; // model -> ON
    pad.advance(0, 4)?;
    tap(&mut pad, BTN_A)?; // submit prompt 0 ("WHY WAX ON BELL") with clue_seal=0
    pad.advance(0, 140)?;
    let withhold_r1 = nt_row_str(&pad, 13, 2, 28);
    if !withhold_r1.starts_with("YOU HAVE NOT SEEN A SEAL.") {
        return Err(format!(
            "{mapper_label}: fact-withholding guard failed ('{withhold_r1}')"
        ));
    }
    let scores_motion_off = read_scores(pad.cpu_ram());
    let oracle_wax = model.score(extract_features("WHY WAX ON BELL"));
    if scores_motion_off != oracle_wax || pad.cpu_ram()[ZP_Q_CLS] != 1 {
        return Err(format!(
            "{mapper_label}: motion=OFF scores {:?} cls {} != oracle {:?} cls 1",
            scores_motion_off,
            pad.cpu_ram()[ZP_Q_CLS],
            oracle_wax
        ));
    }

    // --- Phase B: Concurrent 240-Frame (4.0 s) Animated Run + Text Reveal + Inference + APU ---
    tap(&mut pad, BTN_SELECT)?; // motion -> ON
    pad.advance(0, 4)?;
    // Discover torn wax seal clue via prompt 3 ("LOOK ROPE")
    tap(&mut pad, BTN_DOWN)?;
    tap(&mut pad, BTN_DOWN)?;
    tap(&mut pad, BTN_DOWN)?;
    tap(&mut pad, BTN_A)?;
    pad.advance(0, 130)?;
    if pad.cpu_ram()[ZP_FLAGS] & 0x08 == 0 {
        return Err(format!(
            "{mapper_label}: LOOK ROPE did not set clue_seal bit"
        ));
    }
    // Wrap back to prompt 0 ("ASK WHY WAX ON BELL")
    tap(&mut pad, BTN_DOWN)?;
    pad.advance(0, 4)?;

    let anim_start_cyc = pad.total_cycles();
    let anim_upd_start = read_u16_zp(pad.cpu_ram(), ZP_ANIM_UPD_LO, ZP_ANIM_UPD_HI);
    let fb_ui_ref = pad.pixels();
    tap(&mut pad, BTN_A)?; // Submit prompt 0 while motion=ON + audio=ON!
    let mut prev_fb = pad.pixels();
    let mut anim_transitions = 0usize;
    let mut ui_flicker_pixels = 0usize;
    let mut remaining = ANIM_LOOP_FRAMES - 4; // tap() consumed 4 frames
    while remaining > 0 {
        let step = remaining.min(5);
        pad.advance(0, step)?;
        remaining -= step;
        let cur_fb = pad.pixels();
        if rect_diff_pixels(&prev_fb, &cur_fb, WIN_X0, WIN_Y0, WIN_X1, WIN_Y1) > 0 {
            anim_transitions += 1;
        }
        // Check stationary title (row 1: y=8..16) and bottom controls (rows 21-22: y=168..184)
        ui_flicker_pixels += rect_diff_pixels(&fb_ui_ref, &cur_fb, 16, 8, 224, 16);
        ui_flicker_pixels += rect_diff_pixels(&fb_ui_ref, &cur_fb, 16, 168, 224, 184);
        prev_fb = cur_fb;
    }
    let anim_end_cyc = pad.total_cycles();
    let frame_240_sha256 = sha256_hex(&prev_fb);
    let anim_updates_240f =
        read_u16_zp(pad.cpu_ram(), ZP_ANIM_UPD_LO, ZP_ANIM_UPD_HI).saturating_sub(anim_upd_start);

    let scores_motion_on = read_scores(pad.cpu_ram());
    if scores_motion_on != scores_motion_off || scores_motion_on != oracle_wax {
        return Err(format!(
            "{mapper_label}: animated inference scores {:?} diverged from static {:?} / oracle {:?}",
            scores_motion_on, scores_motion_off, oracle_wax
        ));
    }
    if pad.cpu_ram()[ZP_Q_CLS] != 1 {
        return Err(format!(
            "{mapper_label}: animated classifier class {} != 1",
            pad.cpu_ram()[ZP_Q_CLS]
        ));
    }
    let reply_r1 = nt_row_str(&pad, 13, 2, 28);
    let reply_r2 = nt_row_str(&pad, 14, 2, 28);
    if !reply_r1.starts_with("ORIN: ROPE WAS CUT AT DUSK.")
        || !reply_r2.starts_with("MAREN HID THE WAX SEAL HERE.")
    {
        return Err(format!(
            "{mapper_label}: animated reply mismatch ('{reply_r1}' / '{reply_r2}')"
        ));
    }

    let submit_f = read_u16_zp(pad.cpu_ram(), ZP_SUBMIT_LO, ZP_SUBMIT_HI);
    let first_vis_f = read_u16_zp(pad.cpu_ram(), ZP_FIRST_VIS_LO, ZP_FIRST_VIS_HI);
    let done_vis_f = read_u16_zp(pad.cpu_ram(), ZP_DONE_VIS_LO, ZP_DONE_VIS_HI);
    let first_visible_frames = first_vis_f.wrapping_sub(submit_f);
    let complete_reply_frames = done_vis_f.wrapping_sub(submit_f);
    let action_latency_frames = pad.cpu_ram()[ZP_ACTION_LAT];

    let audio_active = audit_apu_window(
        pad.apu_timed(),
        anim_start_cyc,
        anim_end_cyc,
        ANIM_LOOP_FRAMES as usize,
    )?;

    // --- Phase C: B-Cancel Mid-Reveal, Room-Switch Cancel Mid-Inference & Mute ---
    tap(&mut pad, BTN_DOWN)?; // prompt 1: "ASK WHOSE NAME ERASED"
    pad.advance(0, 2)?;
    tap(&mut pad, BTN_A)?;
    pad.advance(0, 20)?; // mid-reveal (partial glyphs already drawn on row 13)
    let partial_before_cancel = nt_row_str(&pad, 13, 2, 28);
    if partial_before_cancel.trim().is_empty() {
        return Err(format!(
            "{mapper_label}: expected partial glyphs before B-cancel"
        ));
    }
    tap(&mut pad, BTN_B)?; // immediate 1-frame cancel
    let cancel_latency_frames = pad.cpu_ram()[ZP_CANCEL_LAT];
    pad.advance(0, 120)?; // watch 2 full seconds for any stale leaked glyph
    let post_cancel_r1 = nt_row_str(&pad, 13, 2, 28);
    let post_cancel_r2 = nt_row_str(&pad, 14, 2, 28);
    let post_cancel_nonblank_cells = post_cancel_r1
        .bytes()
        .chain(post_cancel_r2.bytes())
        .filter(|&b| b != b' ')
        .count();

    // Room-switch cancel mid-inference (after 2 frames while sv_rev_state == 1)
    pad.advance(BTN_A, 1)?;
    pad.advance(0, 2)?;
    if pad.cpu_ram()[ZP_REV_STATE] != 1 {
        return Err(format!(
            "{mapper_label}: expected sliced inference state=1 before room-switch cancel, got {}",
            pad.cpu_ram()[ZP_REV_STATE]
        ));
    }
    tap(&mut pad, BTN_LEFT)?; // switch to Room 0 (HALL REGISTER) mid-inference!
    pad.advance(0, 90)?;
    let post_switch_r1 = nt_row_str(&pad, 13, 2, 28);
    let post_switch_r2 = nt_row_str(&pad, 14, 2, 28);
    let post_switch_nonblank_cells = post_switch_r1
        .bytes()
        .chain(post_switch_r2.bytes())
        .filter(|&b| b != b' ')
        .count();
    let hall_hdr = nt_row_str(&pad, 5, 2, 20);
    if hall_hdr != "ROOM: HALL REGISTER " {
        return Err(format!("{mapper_label}: room switch failed ('{hall_hdr}')"));
    }

    // Submit prompt 1 ("WHOSE NAME ERASED") in Hall Register and verify class 2 oracle match
    tap(&mut pad, BTN_A)?;
    pad.advance(0, 140)?;
    let hall_scores_on = read_scores(pad.cpu_ram());
    let hall_scores_oracle = model.score(extract_features("WHOSE NAME ERASED"));
    let hall_cls_oracle = model.predict("WHOSE NAME ERASED") as u8;
    if hall_scores_on != hall_scores_oracle || pad.cpu_ram()[ZP_Q_CLS] != hall_cls_oracle {
        return Err(format!(
            "{mapper_label}: Hall classifier {:?} cls {} != oracle {:?} cls {}",
            hall_scores_on,
            pad.cpu_ram()[ZP_Q_CLS],
            hall_scores_oracle,
            hall_cls_oracle
        ));
    }
    let hall_r1 = nt_row_str(&pad, 13, 2, 28);
    if !hall_r1.starts_with("MAREN: SCRAPED BEFORE DUSK.") {
        return Err(format!("{mapper_label}: Hall reply mismatch ('{hall_r1}')"));
    }

    // Immediate mute test (B+SELECT)
    pad.advance(BTN_B | BTN_SELECT, 2)?;
    pad.advance(0, 4)?;
    if pad.cpu_ram()[ZP_AUDIO_MUTE_IMM] != 1 {
        return Err(format!(
            "{mapper_label}: B+SELECT did not mute APU immediately"
        ));
    }
    let mute_start = pad.total_cycles();
    pad.advance(0, 20)?;
    let mute_end = pad.total_cycles();
    let muted_audit = audit_apu_window(pad.apu_timed(), mute_start, mute_end, 20)?;
    // Unmute again before snapshot so saved SRAM has audio_on=1
    pad.advance(BTN_B | BTN_SELECT, 2)?;
    pad.advance(0, 4)?;

    let (max_nmi_cyc, max_nmi_frame) = pad.max_nmi_cycles();
    let cancel_count = pad.cpu_ram()[ZP_CANCEL_COUNT];
    let stale_leaks = pad.cpu_ram()[ZP_STALE_LEAKS];

    // --- Phase D: Battery SRAM Power-Cycle Reopen & Corrupted SRAM Recovery ---
    let saved_sram = pad.prg_ram().to_vec();
    let mut reopen = PadSession::open_with_sram(&rom, saved_sram.clone())?;
    reopen.advance(0, 20)?;
    let reopen_r1 = nt_row_str(&reopen, 13, 2, 28);
    let reopen_r2 = nt_row_str(&reopen, 14, 2, 28);
    let sram_reopen_ok = reopen.cpu_ram()[ZP_SRAM_OK] == 1
        && reopen.cpu_ram()[ZP_ROOM] == 0
        && (reopen.cpu_ram()[ZP_FLAGS] & 0x08) != 0
        && reopen.cpu_ram()[ZP_REV_STATE] == 0
        && reopen.cpu_ram()[ZP_EPOCH] > pad.cpu_ram()[ZP_EPOCH]
        && reopen_r1.trim().is_empty()
        && reopen_r2.trim().is_empty();

    let mut damaged = saved_sram;
    damaged[4] ^= 0x01; // flip room byte without updating XOR/sum checksum
    let mut corrupt = PadSession::open_with_sram(&rom, damaged)?;
    corrupt.advance(0, 20)?;
    let sram_corrupt_rejected = corrupt.cpu_ram()[ZP_SRAM_OK] == 0
        && corrupt.cpu_ram()[ZP_ROOM] == 1
        && (corrupt.cpu_ram()[ZP_FLAGS] & 0x08) == 0;

    // --- Separate Byte Accounting & Equal-Artifact-Size Comparison ---
    let fixed_seg = if is_mmc5 { "FIXED_B" } else { "FIXED_A" };
    let fixed_bank_used_bytes = parse_map_segment_size(map_path, fixed_seg)?;
    let chr_in_fixed = if is_mmc5 { 0 } else { SHARED_CHR_BYTES };
    let code_and_ui_bytes = fixed_bank_used_bytes
        .saturating_sub(chr_in_fixed)
        .saturating_sub(MODEL_WEIGHT_BYTES)
        .saturating_sub(AUDIO_TABLE_BYTES)
        .saturating_sub(ANIM_TABLE_BYTES);
    let used_prg_total = if is_mmc5 {
        fixed_bank_used_bytes + 26 + 6 // FIXED_B + BOOT_E000 + VECTORS_B
    } else {
        (fixed_bank_used_bytes + 6) * 2 // Mirrored Bank 15 + Bank 31
    };
    let prg_total = 512 * 1024;
    let unused_prg_padding_bytes = prg_total - used_prg_total;
    let unused_chr_padding_bytes = if is_mmc5 {
        8192 - SHARED_CHR_BYTES
    } else {
        0 // SXROM uses 8 KiB CHR-RAM (no CHR-ROM in file)
    };
    let anim_asset_total = SHARED_CHR_BYTES + ANIM_TABLE_BYTES;
    let equal_artifact_prepacked_full_frames = anim_asset_total / FULL_SCREEN_FRAME_BYTES;
    let per_step_byte_ratio = FULL_SCREEN_FRAME_BYTES as f64 / DELTA_BYTES_PER_STEP as f64;

    let resources = ResourceBreakdown {
        rom_total_bytes: rom.len(),
        fixed_bank_used_bytes,
        code_and_ui_bytes,
        shared_chr_bytes: SHARED_CHR_BYTES,
        anim_table_bytes: ANIM_TABLE_BYTES,
        audio_table_bytes: AUDIO_TABLE_BYTES,
        model_weight_bytes: MODEL_WEIGHT_BYTES,
        save_record_bytes: SAVE_RECORD_BYTES,
        unused_prg_padding_bytes,
        unused_chr_padding_bytes,
        peak_internal_ram_bytes: 79 + 224 + 64, // ZP + BSS + conservative stack
        mmc5_exram_used_bytes: if is_mmc5 { 24 } else { 0 },
        equal_artifact_prepacked_full_frames,
        equal_artifact_shared_delta_steps: ANIM_STEPS_PER_LOOP,
        per_step_byte_ratio,
    };

    Ok(MapperReport {
        mapper: mapper_label.to_string(),
        rom_sha256: rom_sha256.to_string(),
        max_nmi_cyc,
        max_nmi_frame,
        nmi_budget_pct: (max_nmi_cyc as f64 / NTSC_VBLANK_BUDGET as f64) * 100.0,
        static_window_diff_pixels,
        static_anim_updates,
        anim_transitions_240f: anim_transitions,
        anim_updates_240f,
        stationary_ui_flicker_pixels: ui_flicker_pixels,
        first_visible_frames,
        complete_reply_frames,
        action_latency_frames,
        cancel_latency_frames,
        cancel_count,
        stale_leaks,
        post_cancel_nonblank_cells,
        post_switch_nonblank_cells,
        model_crc_ok,
        mmc5_exram_ok,
        sram_reopen_ok,
        sram_corrupt_rejected,
        scores_motion_off,
        scores_motion_on,
        scores_oracle: oracle_wax,
        hall_scores_on,
        hall_scores_oracle,
        frame_240_sha256,
        audio_active,
        audio_muted_rms: muted_audit.mean_frame_rms,
        resources,
    })
}

fn validate_report_invariants(r: &MapperReport, peer_frame_sha: &str) -> Result<(), String> {
    if r.max_nmi_cyc == 0 || r.max_nmi_cyc > NTSC_VBLANK_BUDGET {
        return Err(format!(
            "{}: NMI budget violation: {} cycles (limit 1..={NTSC_VBLANK_BUDGET})",
            r.mapper, r.max_nmi_cyc
        ));
    }
    if r.static_window_diff_pixels != 0 || r.static_anim_updates != 0 {
        return Err(format!(
            "{}: static motion=OFF baseline not frozen",
            r.mapper
        ));
    }
    if r.anim_transitions_240f < 32 || r.anim_updates_240f < 40 {
        return Err(format!(
            "{}: frozen or degraded animation ({} transitions, {} updates)",
            r.mapper, r.anim_transitions_240f, r.anim_updates_240f
        ));
    }
    if r.stationary_ui_flicker_pixels != 0 {
        return Err(format!(
            "{}: stationary UI flickered ({} px)",
            r.mapper, r.stationary_ui_flicker_pixels
        ));
    }
    if r.stale_leaks != 0 || r.post_cancel_nonblank_cells != 0 || r.post_switch_nonblank_cells != 0
    {
        return Err(format!(
            "{}: stale reveal/cancel leak detected (leaks={}, cancel_cells={}, switch_cells={})",
            r.mapper, r.stale_leaks, r.post_cancel_nonblank_cells, r.post_switch_nonblank_cells
        ));
    }
    if r.cancel_latency_frames != 1 || r.action_latency_frames != 1 {
        return Err(format!(
            "{}: input latency regression (action={}f, cancel={}f)",
            r.mapper, r.action_latency_frames, r.cancel_latency_frames
        ));
    }
    if r.scores_motion_on != r.scores_oracle
        || r.scores_motion_off != r.scores_oracle
        || r.hall_scores_on != r.hall_scores_oracle
        || !r.model_crc_ok
    {
        return Err(format!(
            "{}: 6502 classifier diverged from Rust oracle",
            r.mapper
        ));
    }
    if r.frame_240_sha256 != peer_frame_sha {
        return Err(format!(
            "{}: frame digest {} != cross-mapper peer {}",
            r.mapper, r.frame_240_sha256, peer_frame_sha
        ));
    }
    if r.audio_active.forbidden_dmc_writes != 0 {
        return Err(format!(
            "{}: forbidden $4011 PCM writes ({})",
            r.mapper, r.audio_active.forbidden_dmc_writes
        ));
    }
    if r.audio_active.silent_gap_frames != 0 || r.audio_active.min_frame_rms < 0.002 {
        return Err(format!(
            "{}: broken 2A03 APU audio continuity ({} silent frames, min RMS {:.5})",
            r.mapper, r.audio_active.silent_gap_frames, r.audio_active.min_frame_rms
        ));
    }
    if r.audio_muted_rms >= 0.002 {
        return Err(format!(
            "{}: immediate mute failed (muted RMS {:.5})",
            r.mapper, r.audio_muted_rms
        ));
    }
    if !r.sram_reopen_ok || !r.sram_corrupt_rejected {
        return Err(format!(
            "{}: SRAM reopen/corruption check failed (reopen={}, corrupt_rejected={})",
            r.mapper, r.sram_reopen_ok, r.sram_corrupt_rejected
        ));
    }
    Ok(())
}

fn run_negative_controls(
    baseline: &MapperReport,
    peer_frame_sha: &str,
) -> Result<Vec<NegativeControlResult>, String> {
    let mut out = Vec::with_capacity(6);

    // NC1: Broken APU audio (planted mid-motif silence gap)
    let mut nc1 = baseline.clone();
    nc1.audio_active.silent_gap_frames = 12;
    nc1.audio_active.min_frame_rms = 0.0;
    let err1 = validate_report_invariants(&nc1, peer_frame_sha)
        .err()
        .ok_or("NC1_broken_apu_audio failed to reject broken audio")?;
    out.push(NegativeControlResult {
        id: "NC1_broken_apu_audio",
        failed_closed: true,
        detail: err1,
    });

    // NC2: VBlank NMI cycle overrun (> 2,273 cycles)
    let mut nc2 = baseline.clone();
    nc2.max_nmi_cyc = NTSC_VBLANK_BUDGET + 1;
    let err2 = validate_report_invariants(&nc2, peer_frame_sha)
        .err()
        .ok_or("NC2_vblank_nmi_overrun failed to reject >2273 cycles")?;
    out.push(NegativeControlResult {
        id: "NC2_vblank_nmi_overrun",
        failed_closed: true,
        detail: err2,
    });

    // NC3: Stale reveal / cancel leak after B-cancel
    let mut nc3 = baseline.clone();
    nc3.post_cancel_nonblank_cells = 1;
    nc3.stale_leaks = 1;
    let err3 = validate_report_invariants(&nc3, peer_frame_sha)
        .err()
        .ok_or("NC3_stale_reveal_or_cancel_leak failed to reject stale glyph")?;
    out.push(NegativeControlResult {
        id: "NC3_stale_reveal_or_cancel_leak",
        failed_closed: true,
        detail: err3,
    });

    // NC4: Mismatched frame digest AND mismatched oracle classifier score (both checked independently)
    let mut nc4_score = baseline.clone();
    nc4_score.scores_motion_on[1] = nc4_score.scores_motion_on[1].wrapping_add(1);
    let err4a = validate_report_invariants(&nc4_score, peer_frame_sha)
        .err()
        .ok_or("NC4_mismatched_frame_or_oracle_digest failed to reject oracle score tamper")?;
    let err4b = validate_report_invariants(baseline, "0000000000000000")
        .err()
        .ok_or("NC4_mismatched_frame_or_oracle_digest failed to reject frame digest tamper")?;
    out.push(NegativeControlResult {
        id: "NC4_mismatched_frame_or_oracle_digest",
        failed_closed: true,
        detail: format!("{err4a}; {err4b}"),
    });

    // NC5: Frozen animation while motion=ON
    let mut nc5 = baseline.clone();
    nc5.anim_transitions_240f = 0;
    nc5.anim_updates_240f = 0;
    let err5 = validate_report_invariants(&nc5, peer_frame_sha)
        .err()
        .ok_or("NC5_frozen_animation failed to reject frozen window")?;
    out.push(NegativeControlResult {
        id: "NC5_frozen_animation",
        failed_closed: true,
        detail: err5,
    });

    // NC6: Corrupted SRAM accepted instead of rejected
    let mut nc6 = baseline.clone();
    nc6.sram_corrupt_rejected = false;
    let err6 = validate_report_invariants(&nc6, peer_frame_sha)
        .err()
        .ok_or("NC6_corrupted_sram_reopen failed to reject bad SRAM recovery")?;
    out.push(NegativeControlResult {
        id: "NC6_corrupted_sram_reopen",
        failed_closed: true,
        detail: err6,
    });

    Ok(out)
}

fn report_to_json(r: &MapperReport) -> Value {
    let audio_active = json!({
        "total_frames": r.audio_active.total_frames,
        "silent_gap_frames": r.audio_active.silent_gap_frames,
        "min_frame_rms": (r.audio_active.min_frame_rms * 100000.0).round() / 100000.0,
        "mean_frame_rms": (r.audio_active.mean_frame_rms * 100000.0).round() / 100000.0,
        "peak_abs": r.audio_active.peak_abs,
        "reg_seq_sha256": r.audio_active.reg_seq_sha256,
        "pcm_sha256": r.audio_active.pcm_sha256,
        "forbidden_dmc_writes": r.audio_active.forbidden_dmc_writes,
    });
    let resources = json!({
        "rom_total_bytes": r.resources.rom_total_bytes,
        "fixed_bank_used_bytes": r.resources.fixed_bank_used_bytes,
        "code_and_ui_bytes": r.resources.code_and_ui_bytes,
        "shared_chr_bytes": r.resources.shared_chr_bytes,
        "anim_table_bytes": r.resources.anim_table_bytes,
        "audio_table_bytes": r.resources.audio_table_bytes,
        "model_weight_bytes": r.resources.model_weight_bytes,
        "save_record_bytes": r.resources.save_record_bytes,
        "unused_prg_padding_bytes": r.resources.unused_prg_padding_bytes,
        "unused_chr_padding_bytes": r.resources.unused_chr_padding_bytes,
        "peak_internal_ram_bytes": r.resources.peak_internal_ram_bytes,
        "mmc5_exram_used_bytes": r.resources.mmc5_exram_used_bytes,
        "equal_artifact_prepacked_full_frames": r.resources.equal_artifact_prepacked_full_frames,
        "equal_artifact_shared_delta_steps": r.resources.equal_artifact_shared_delta_steps,
        "per_step_byte_ratio": (r.resources.per_step_byte_ratio * 100.0).round() / 100.0,
    });
    let timing = json!({
        "max_nmi_cyc": r.max_nmi_cyc,
        "max_nmi_frame": r.max_nmi_frame,
        "nmi_budget_limit": NTSC_VBLANK_BUDGET,
        "nmi_budget_pct": (r.nmi_budget_pct * 100.0).round() / 100.0,
        "first_visible_frames": r.first_visible_frames,
        "complete_reply_frames": r.complete_reply_frames,
        "action_latency_frames": r.action_latency_frames,
        "cancel_latency_frames": r.cancel_latency_frames,
        "cancel_count": r.cancel_count,
        "stale_leaks": r.stale_leaks,
        "post_cancel_nonblank_cells": r.post_cancel_nonblank_cells,
        "post_switch_nonblank_cells": r.post_switch_nonblank_cells,
    });
    let animation_and_model = json!({
        "static_window_diff_pixels": r.static_window_diff_pixels,
        "static_anim_updates": r.static_anim_updates,
        "anim_transitions_240f": r.anim_transitions_240f,
        "anim_updates_240f": r.anim_updates_240f,
        "stationary_ui_flicker_pixels": r.stationary_ui_flicker_pixels,
        "model_crc_ok": r.model_crc_ok,
        "mmc5_exram_ok": r.mmc5_exram_ok,
        "sram_reopen_ok": r.sram_reopen_ok,
        "sram_corrupt_rejected": r.sram_corrupt_rejected,
        "scores_motion_off": r.scores_motion_off,
        "scores_motion_on": r.scores_motion_on,
        "scores_oracle": r.scores_oracle,
        "hall_scores_on": r.hall_scores_on,
        "hall_scores_oracle": r.hall_scores_oracle,
    });
    json!({
        "mapper": r.mapper,
        "rom_sha256": r.rom_sha256,
        "frame_240_sha256": r.frame_240_sha256,
        "timing": timing,
        "animation_and_model": animation_and_model,
        "audio_active": audio_active,
        "audio_muted_rms": (r.audio_muted_rms * 100000.0).round() / 100000.0,
        "resources": resources,
    })
}

pub fn check(repo_root: &Path, emit_json: bool) -> Result<Value, String> {
    let repo_root = if repo_root.is_absolute() {
        repo_root.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| e.to_string())?
            .join(repo_root)
    };
    let work = RunDirectory::create(&std::env::temp_dir())?;
    let tables = work.0.join("tables");
    fs::create_dir_all(&tables).map_err(|e| e.to_string())?;
    let model = fit_question_model()?;
    fs::write(tables.join("bell_q_weights.inc"), model.emit_inc()).map_err(|e| e.to_string())?;

    let sx_info = crate::assemble_layout(
        &repo_root,
        "story_vignette_sxrom",
        &work.0,
        &work.0,
        (
            "examples/story_vignette/rom_sxrom.s",
            "cfg/sxrom.cfg",
            "StoryVignetteSxrom.nes",
        ),
    )?;
    let mm_info = crate::assemble_layout(
        &repo_root,
        "story_vignette_mmc5",
        &work.0,
        &work.0,
        (
            "examples/story_vignette/rom_mmc5.s",
            "cfg/mmc5.cfg",
            "StoryVignetteMmc5.nes",
        ),
    )?;

    let sx = verify_mapper_run(
        "sxrom",
        &work.0.join("StoryVignetteSxrom.nes"),
        &work.0.join("story_vignette_sxrom.map"),
        &sx_info.rom_sha256,
        &model,
    )?;
    let mm = verify_mapper_run(
        "mmc5",
        &work.0.join("StoryVignetteMmc5.nes"),
        &work.0.join("story_vignette_mmc5.map"),
        &mm_info.rom_sha256,
        &model,
    )?;

    validate_report_invariants(&sx, &mm.frame_240_sha256)?;
    validate_report_invariants(&mm, &sx.frame_240_sha256)?;
    if sx.audio_active.reg_seq_sha256 != mm.audio_active.reg_seq_sha256 {
        return Err(format!(
            "cross-mapper 2A03 register stream SHA-256 mismatch: sxrom={} vs mmc5={}",
            sx.audio_active.reg_seq_sha256, mm.audio_active.reg_seq_sha256
        ));
    }

    let neg = run_negative_controls(&sx, &mm.frame_240_sha256)?;

    let payload = json!({
        "issue": 154,
        "verification_tier": "emulator (nes_emu + 44.1 kHz 2A03 APU synth); not MesenCE or physical hardware",
        "cross_mapper_frame_parity": sx.frame_240_sha256 == mm.frame_240_sha256,
        "cross_mapper_audio_reg_parity": sx.audio_active.reg_seq_sha256 == mm.audio_active.reg_seq_sha256,
        "sxrom": report_to_json(&sx),
        "mmc5": report_to_json(&mm),
        "negative_controls": neg.iter().map(|c| json!({
            "id": c.id,
            "failed_closed": c.failed_closed,
            "detail": c.detail,
        })).collect::<Vec<_>>(),
    });

    if emit_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?
        );
    } else {
        println!(
            "story-vignette-check PASSED (#154) [emulator: nes_emu + 2A03 APU synth, not MesenCE/hardware]:"
        );
        for r in [&sx, &mm] {
            println!(
                "  {:<5} rom={} max_nmi={}/{} cyc ({:.1}%) anim={}f/{}upd first_vis={}f done={}f cancel={}f leaks={} apu_gaps={} min_rms={:.4} mute_rms={:.5} fixed={}B",
                r.mapper,
                &r.rom_sha256[..16],
                r.max_nmi_cyc,
                NTSC_VBLANK_BUDGET,
                r.nmi_budget_pct,
                r.anim_transitions_240f,
                r.anim_updates_240f,
                r.first_visible_frames,
                r.complete_reply_frames,
                r.cancel_latency_frames,
                r.stale_leaks,
                r.audio_active.silent_gap_frames,
                r.audio_active.min_frame_rms,
                r.audio_muted_rms,
                r.resources.fixed_bank_used_bytes,
            );
        }
        println!(
            "  cross-mapper frame_240={} apu_reg_240={} | equal-artifact: {} steps (26B/step) vs {} full frames (1024B/frame, {:.1}x/step) | {}/{} negative controls failed closed",
            &sx.frame_240_sha256[..16],
            &sx.audio_active.reg_seq_sha256[..16],
            sx.resources.equal_artifact_shared_delta_steps,
            sx.resources.equal_artifact_prepacked_full_frames,
            sx.resources.per_step_byte_ratio,
            neg.len(),
            neg.len(),
        );
    }
    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn repo_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .expect("repo root")
            .to_path_buf()
    }

    #[test]
    fn story_vignette_dual_mapper_and_negative_controls() {
        let root = repo_root();
        let out = check(&root, false).expect("story_vignette check should pass");
        assert_eq!(out["cross_mapper_frame_parity"], json!(true));
        assert_eq!(out["cross_mapper_audio_reg_parity"], json!(true));
        let negs = out["negative_controls"].as_array().expect("neg controls");
        assert_eq!(negs.len(), 6);
        for nc in negs {
            assert_eq!(nc["failed_closed"], json!(true));
        }
    }
}
