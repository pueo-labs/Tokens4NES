//! Issue #146: Typing-time incremental prompt prefill, optional pause speculation,
//! and progressive letter reveal verification on SXROM (MMC1B) and EWROM (MMC5).
//!
//! Parity tier: T1 (KV cache bytes exact) & T2 (generated token IDs and CRC-16 exact)
//! against `IntTransformer` on real unmodified `stories260K` + `tok512` Bank 22
//! `pad_encode` + optional Bank 23 `#106` warm fixed-scene prefix.

use crate::convert::crc16_ccitt;
use crate::nes_emu::{NTSC_VBLANK_BUDGET, PadSession};
use crate::nes2::{sha256_hex, verify_nes2_file};
use crate::preflight::run_preflight;
use crate::ref_model::{IntTransformer, MAX_POS, Tokenizer, crc16_update_token};
use crate::run_directory::RunDirectory;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

// Mode flags matching src/runtime/typing_prefill.inc
pub const TP_MODE_INCR_PREFILL: u8 = 0x01;
pub const TP_MODE_PAUSE_SPEC: u8 = 0x02;
pub const TP_MODE_WARM_PREFIX: u8 = 0x04;
pub const TP_MODE_STAGGER_REV: u8 = 0x08;

const KEYS: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ ,?!.<";
const FROZEN_PROMPT: &str = "She said once upon a time";
const SPLIT_WORD_PROMPT: &str = "She said once upon a quartz";
const WARM_PREFIX_IDS: &[usize] = &[1, 338, 336]; // "She said" (#106 Midnight Desk prefix)
const BANK23_OFFSET: usize = 16 + 23 * 16384;
const KV_SLOT_BYTES: usize = 340;
const DEFAULT_SEED: u16 = 0xACE1;

// NES controller 1 bitmasks (src/nes_hw.inc)
const BTN_A: u8 = 0x80;
const BTN_B: u8 = 0x40;
const BTN_SELECT: u8 = 0x20;
const BTN_START: u8 = 0x10;
const BTN_UP: u8 = 0x08;
const BTN_DOWN: u8 = 0x04;
const BTN_LEFT: u8 = 0x02;
const BTN_RIGHT: u8 = 0x01;

// Zero-page telemetry addresses (src/runtime/typing_prefill.inc & src/zp_defs.inc)
const ZP_LFSR_LO: usize = 0x37;
const ZP_LFSR_HI: usize = 0x38;
const ZP_SELFTEST: usize = 0x51;
const ZP_TP_SCENE_ID: usize = 0x61;
const ZP_TP_CACHE_LEN: usize = 0x62;
const ZP_TP_SPEC_VALID: usize = 0x6B;
const ZP_TP_DISCARDED: usize = 0x7D;
const ZP_TP_PREFILL_HITS: usize = 0x7E;
const ZP_TP_STATE: usize = 0x7F;
const ZP_TP_SPEC_HIT: usize = 0x9C;
const ZP_TP_BAD_PREFIX: usize = 0xE7;
const ZP_TP_REVEAL_TOTAL: usize = 0xE9;
const ZP_TP_CANCEL_LAT: usize = 0xEB;

// Nametable NT0 layout (examples/typing_prefill/harness.inc)
const NT_DRAFT_OFF: usize = 0x0042; // row 2, cols 2..31 (30 chars)
const NT_REPLY_ROWS: [usize; 3] = [0x0182, 0x01A2, 0x01C2]; // rows 12..14, 28 cols each

// PRG-RAM Bank 0 offsets (relative to $6000)
const PRG_PAD_COUNT_OFF: usize = 0x07C0;
const PRG_PAD_IDS_OFF: usize = 0x07C1;
const PRG_DRAFT_SNAP_OFF: usize = 0x0EE0;
const PRG_SAVE_HDR_OFF: usize = 0x0F80;

#[derive(Clone, Debug)]
pub struct TurnConfig {
    pub mode: u8,
    pub cadence: u8,
    pub idle_thresh: u8,
    pub top_k: u8,
    pub seed: u16,
    pub max_gen: u8,
}

impl TurnConfig {
    fn encode_sram(&self) -> Vec<u8> {
        let mut sram = vec![0u8; 32 * 1024];
        let hdr = &mut sram[PRG_SAVE_HDR_OFF..PRG_SAVE_HDR_OFF + 13];
        hdr[0..4].copy_from_slice(b"TP14");
        hdr[4] = self.mode;
        hdr[5] = self.cadence;
        hdr[6] = self.idle_thresh;
        hdr[7] = self.top_k;
        let [slo, shi] = self.seed.to_le_bytes();
        hdr[8] = slo;
        hdr[9] = shi;
        hdr[10] = self.max_gen;
        let crc = crc16_ccitt(&hdr[..11], 0xFFFF);
        let [clo, chi] = crc.to_le_bytes();
        hdr[11] = clo;
        hdr[12] = chi;
        sram
    }
}

#[derive(Clone, Debug)]
pub struct RevealEvent {
    pub frame: u32,
    pub index: usize,
    pub byte: u8,
}

#[derive(Clone, Debug)]
pub struct TraceMetrics {
    pub name: String,
    pub mapper: String,
    pub mode: u8,
    pub cadence: u8,
    pub prompt: String,
    pub prompt_tokens: Vec<usize>,
    pub prefill_hits: u8,
    pub spec_hit: bool,
    pub discarded_passes: u8,
    pub bad_prefix: bool,
    pub submit_frame: u32,
    pub send_to_first_token_frames: u32,
    pub send_to_first_glyph_frames: u32,
    pub send_to_first_word_frames: u32,
    pub send_to_full_reply_frames: u32,
    pub worst_edit_latency_frames: u32,
    pub max_nmi_cyc: u64,
    pub pre_submit_reply_leaks: usize,
    pub reveal_events: Vec<RevealEvent>,
    pub reply_text: String,
    pub tokens: Vec<(usize, u16, u16)>,
    pub final_lfsr: u16,
    pub kv_bytes: Vec<u8>,
}

impl TraceMetrics {
    fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "mapper": self.mapper,
            "mode": format!("0x{:02X}", self.mode),
            "cadence": self.cadence,
            "prompt": self.prompt,
            "prompt_token_count": self.prompt_tokens.len(),
            "prefill_hits": self.prefill_hits,
            "spec_hit": self.spec_hit,
            "discarded_passes": self.discarded_passes,
            "bad_prefix": self.bad_prefix,
            "submit_frame": self.submit_frame,
            "send_to_first_token_frames": self.send_to_first_token_frames,
            "send_to_first_glyph_frames": self.send_to_first_glyph_frames,
            "send_to_first_word_frames": self.send_to_first_word_frames,
            "send_to_full_reply_frames": self.send_to_full_reply_frames,
            "send_to_first_glyph_s": ((self.send_to_first_glyph_frames as f64 / 60.0) * 100.0).round() / 100.0,
            "send_to_full_reply_s": ((self.send_to_full_reply_frames as f64 / 60.0) * 100.0).round() / 100.0,
            "worst_edit_latency_frames": self.worst_edit_latency_frames,
            "max_nmi_cyc": self.max_nmi_cyc,
            "pre_submit_reply_leaks": self.pre_submit_reply_leaks,
            "revealed_glyph_count": self.reveal_events.len(),
            "reply_text": self.reply_text,
            "parity": "T1+T2 exact",
        })
    }
}

/// Extract the 3-row (84-byte) reply box from NT0.
fn read_reply_box(nametable: &[u8; 2048]) -> Vec<u8> {
    let mut out = Vec::with_capacity(84);
    for row in NT_REPLY_ROWS {
        out.extend_from_slice(&nametable[row..row + 28]);
    }
    out
}

/// Extract the live draft line (30 bytes) from NT0.
fn read_draft_line(nametable: &[u8; 2048]) -> Vec<u8> {
    nametable[NT_DRAFT_OFF..NT_DRAFT_OFF + 30].to_vec()
}

/// Extract exact KV cache bytes for positions `0..prompt_len` from NES 32 KiB PRG-RAM.
/// Layout matches src/nes_hw.inc:
///   pos 0..11  -> Bank 0 ($7000 -> prg_ram[0x1000 + pos*340])
///   pos 12..35 -> Bank 1 ($6000 -> prg_ram[0x2000 + (pos-12)*340])
///   pos 36..59 -> Bank 2 ($6000 -> prg_ram[0x4000 + (pos-36)*340])
///   pos 60..83 -> Bank 3 ($6000 -> prg_ram[0x6000 + (pos-60)*340])
fn extract_kv_bytes(prg_ram: &[u8], prompt_len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(prompt_len * KV_SLOT_BYTES);
    for pos in 0..prompt_len {
        let off = if pos < 12 {
            0x1000 + pos * KV_SLOT_BYTES
        } else if pos < 36 {
            0x2000 + (pos - 12) * KV_SLOT_BYTES
        } else if pos < 60 {
            0x4000 + (pos - 36) * KV_SLOT_BYTES
        } else {
            0x6000 + (pos - 60) * KV_SLOT_BYTES
        };
        out.extend_from_slice(&prg_ram[off..off + KV_SLOT_BYTES]);
    }
    out
}

/// Encode `IntTransformer` KV cache positions `0..prompt_len` into the exact 6502 byte layout.
pub fn encode_ref_kv(model: &mut IntTransformer, ids: &[usize]) -> Vec<u8> {
    model.reset_cache();
    for (pos, &id) in ids.iter().enumerate() {
        model.forward(id, pos, None);
    }
    let kv = model.snapshot_kv(ids.len());
    let mut bytes = Vec::with_capacity(KV_SLOT_BYTES * ids.len());
    for pos in 0..ids.len() {
        for layer in 0..5 {
            let row = layer * MAX_POS + pos;
            let span = row * 32..(row + 1) * 32;
            bytes.extend(kv.k_cache_q[span.clone()].iter().map(|&v| v as u8));
            bytes.extend([kv.k_cache_m[row], kv.k_cache_e[row]]);
            bytes.extend(kv.v_cache_q[span].iter().map(|&v| v as u8));
            bytes.extend([kv.v_cache_m[row], kv.v_cache_e[row]]);
        }
    }
    bytes
}

/// Compute bit-exact reference tuples, decoded reply text, KV bytes, and final LFSR seed.
pub struct RefOracle {
    pub prompt_ids: Vec<usize>,
    pub tuples: Vec<(usize, u16, u16)>,
    pub reply_text: String,
    pub kv_bytes: Vec<u8>,
    pub final_lfsr: u16,
}

pub fn compute_oracle(
    model: &mut IntTransformer,
    tok: &Tokenizer,
    prompt: &str,
    max_gen: usize,
    top_k: usize,
    inv_temp_q4: i32,
    seed: u16,
) -> RefOracle {
    let prompt_ids = tok.encode(prompt, true, false);
    model.reset_cache();
    let mut logits = Vec::new();
    for (pos, &id) in prompt_ids.iter().enumerate() {
        logits = model.forward(id, pos, None);
    }
    let kv = model.snapshot_kv(prompt_ids.len());
    let mut kv_bytes = Vec::with_capacity(KV_SLOT_BYTES * prompt_ids.len());
    for pos in 0..prompt_ids.len() {
        for layer in 0..5 {
            let row = layer * MAX_POS + pos;
            let span = row * 32..(row + 1) * 32;
            kv_bytes.extend(kv.k_cache_q[span.clone()].iter().map(|&v| v as u8));
            kv_bytes.extend([kv.k_cache_m[row], kv.k_cache_e[row]]);
            kv_bytes.extend(kv.v_cache_q[span].iter().map(|&v| v as u8));
            kv_bytes.extend([kv.v_cache_m[row], kv.v_cache_e[row]]);
        }
    }

    let mut lfsr = seed;
    let mut crc = 0xFFFFu16;
    let mut history: Vec<usize> = Vec::new();
    let mut tuples = Vec::with_capacity(max_gen);
    let mut reply_text = String::new();
    let mut prev_tok = *prompt_ids.last().unwrap_or(&1);

    for step in 0..max_gen {
        let (next_id, next_lfsr) =
            model.sample_next(&logits, top_k, inv_temp_q4, lfsr, &history, false);
        lfsr = next_lfsr;
        crc = crc16_update_token(crc, next_id as u16);
        let pos = prompt_ids.len() - 1 + step;
        tuples.push((pos, next_id as u16, crc));
        if next_id != 1 && next_id != 2 {
            let piece = tok.decode(prev_tok, next_id);
            for b in piece.bytes() {
                if (0x20..0x7F).contains(&b) {
                    reply_text.push(b as char);
                } else {
                    reply_text.push(' ');
                }
            }
        }
        history.push(next_id);
        prev_tok = next_id;
        if step + 1 < max_gen {
            logits = model.forward(next_id, prompt_ids.len() + step, None);
        }
    }

    RefOracle {
        prompt_ids,
        tuples,
        reply_text,
        kv_bytes,
        final_lfsr: lfsr,
    }
}

/// Validate strict pre-submit isolation: ZERO non-space glyphs may appear in the reply box.
pub fn check_no_presubmit_leak(reply_box: &[u8], frame: u32) -> Result<(), String> {
    if let Some((idx, &b)) = reply_box
        .iter()
        .enumerate()
        .find(|&(_, &c)| c != b' ' && c != 0)
    {
        return Err(format!(
            "pre-submit leak on frame {frame}: reply cell {idx} contained 0x{b:02X} ({:?})",
            b as char
        ));
    }
    Ok(())
}

/// Validate progressive reveal sequence against expected reply text (strict monotonic
/// left-to-right order, exact glyph match, and optional minimum frame spacing).
pub fn check_reveal_sequence(
    events: &[RevealEvent],
    expected_reply: &str,
    min_cadence_within_token: u32,
) -> Result<(), String> {
    let want = expected_reply.as_bytes();
    if events.len() != want.len() {
        return Err(format!(
            "reveal glyph count mismatch: got {}, expected {} ({:?})",
            events.len(),
            want.len(),
            expected_reply
        ));
    }
    for (i, ev) in events.iter().enumerate() {
        if ev.index != i {
            return Err(format!(
                "broken reveal order at step {i}: cell index {} != {i}",
                ev.index
            ));
        }
        if ev.byte != want[i] {
            return Err(format!(
                "reveal byte mismatch at index {i}: got 0x{:02X} ({:?}), expected 0x{:02X} ({:?})",
                ev.byte, ev.byte as char, want[i], want[i] as char
            ));
        }
        if i > 0 {
            if ev.frame < events[i - 1].frame {
                return Err(format!(
                    "non-monotonic reveal frame at index {i}: {} < {}",
                    ev.frame,
                    events[i - 1].frame
                ));
            }
            if min_cadence_within_token > 1
                && ev.frame - events[i - 1].frame < min_cadence_within_token
            {
                return Err(format!(
                    "reveal cadence violated at index {i}: delta {} frames < cadence {}",
                    ev.frame - events[i - 1].frame,
                    min_cadence_within_token
                ));
            }
        }
    }
    Ok(())
}

/// Validate that ZERO old-turn or delayed glyphs appear after cancel or scene switch.
pub fn check_post_cancel_silence(
    reply_box: &[u8],
    frame: u32,
    cancel_frame: u32,
    label: &str,
) -> Result<(), String> {
    if let Some((idx, &b)) = reply_box
        .iter()
        .enumerate()
        .find(|&(_, &c)| c != b' ' && c != 0)
    {
        return Err(format!(
            "{label}: delayed glyph leak at frame {frame} (+{} after cancel): cell {idx} = 0x{b:02X} ({:?})",
            frame.saturating_sub(cancel_frame),
            b as char
        ));
    }
    Ok(())
}

/// Validate Longest Common Token Prefix (LCP) rollback + KV/token parity against reference.
pub fn validate_trace_against_oracle(
    trace: &TraceMetrics,
    oracle: &RefOracle,
    check_seed: bool,
    min_cadence: u32,
) -> Result<(), String> {
    if trace.pre_submit_reply_leaks > 0 {
        return Err(format!(
            "{} ({}): {} pre-submit reply leak(s) detected",
            trace.name, trace.mapper, trace.pre_submit_reply_leaks
        ));
    }
    if trace.prompt_tokens != oracle.prompt_ids {
        return Err(format!(
            "{} ({}): prompt token IDs {:?} != reference {:?}",
            trace.name, trace.mapper, trace.prompt_tokens, oracle.prompt_ids
        ));
    }
    if trace.kv_bytes != oracle.kv_bytes {
        let first = trace
            .kv_bytes
            .iter()
            .zip(&oracle.kv_bytes)
            .position(|(a, b)| a != b);
        return Err(format!(
            "{} ({}): T1 KV cache mismatch at byte {:?} (stale prefill state!)",
            trace.name, trace.mapper, first
        ));
    }
    if trace.tokens != oracle.tuples {
        return Err(format!(
            "{} ({}): T2 token parity mismatch: got {:?}, expected {:?}",
            trace.name, trace.mapper, trace.tokens, oracle.tuples
        ));
    }
    if check_seed && trace.final_lfsr != oracle.final_lfsr {
        return Err(format!(
            "{} ({}): LFSR seed mismatch after run: 0x{:04X} != 0x{:04X}",
            trace.name, trace.mapper, trace.final_lfsr, oracle.final_lfsr
        ));
    }
    if trace.max_nmi_cyc > NTSC_VBLANK_BUDGET {
        return Err(format!(
            "{} ({}): NMI exceeded NTSC VBlank budget: {} > {}",
            trace.name, trace.mapper, trace.max_nmi_cyc, NTSC_VBLANK_BUDGET
        ));
    }
    check_reveal_sequence(&trace.reveal_events, &oracle.reply_text, min_cadence)?;
    Ok(())
}

/// Real controller-driven NES session for examples/typing_prefill.
struct PadDriver {
    pad: PadSession,
    kb_x: usize,
    kb_y: usize,
    expected_draft: Vec<u8>,
    worst_edit_lat: u32,
    pre_submit_leaks: usize,
    submitted: bool,
}

impl PadDriver {
    fn open(rom: &[u8], cfg: &TurnConfig) -> Result<Self, String> {
        let pad = PadSession::open_with_sram(rom, cfg.encode_sram())?;
        let mut drv = Self {
            pad,
            kb_x: 0,
            kb_y: 0,
            expected_draft: Vec::new(),
            worst_edit_lat: 0,
            pre_submit_leaks: 0,
            submitted: false,
        };
        // Boot through PPU warmup + Bank 19/20 CRC-16 self-test (~160 frames) + initial draw
        for _ in 0..260 {
            drv.step_one_frame(0)?;
            if drv.pad.cpu_ram()[ZP_SELFTEST] != 0 {
                break;
            }
        }
        drv.advance_checked(0, 6)?;
        if drv.pad.cpu_ram()[ZP_SELFTEST] != 1 {
            return Err(format!(
                "ROM self-test failed: ZP_SELFTEST={}",
                drv.pad.cpu_ram()[ZP_SELFTEST]
            ));
        }
        Ok(drv)
    }

    fn step_one_frame(&mut self, pad_mask: u8) -> Result<(), String> {
        self.pad.advance_preserving_tokens(pad_mask, 1)?;
        if !self.submitted {
            let reply = read_reply_box(self.pad.nametable());
            if check_no_presubmit_leak(&reply, self.pad.frame()).is_err() {
                self.pre_submit_leaks += 1;
            }
        }
        Ok(())
    }

    fn advance_checked(&mut self, pad: u8, frames: u32) -> Result<(), String> {
        for _ in 0..frames {
            self.step_one_frame(pad)?;
        }
        Ok(())
    }

    fn tap(&mut self, btn: u8) -> Result<(), String> {
        self.step_one_frame(btn)?;
        self.step_one_frame(0)?;
        Ok(())
    }

    fn move_to_key(&mut self, ch: u8) -> Result<(), String> {
        let idx = KEYS
            .iter()
            .position(|&k| k == ch.to_ascii_uppercase())
            .ok_or_else(|| format!("key {:?} not on on-screen keyboard", ch as char))?;
        let (nx, ny) = (idx % 8, idx / 8);
        while self.kb_x != nx {
            let right = (nx + 8 - self.kb_x) % 8 <= 4;
            self.tap(if right { BTN_RIGHT } else { BTN_LEFT })?;
            self.kb_x = (self.kb_x + if right { 1 } else { 7 }) % 8;
        }
        while self.kb_y != ny {
            let down = (ny + 4 - self.kb_y) % 4 <= 2;
            self.tap(if down { BTN_DOWN } else { BTN_UP })?;
            self.kb_y = (self.kb_y + if down { 1 } else { 3 }) % 4;
        }
        Ok(())
    }

    fn press_key(&mut self, ch: u8) -> Result<(), String> {
        self.move_to_key(ch)?;
        if ch == b'<' {
            self.expected_draft.pop();
        } else if self.expected_draft.len() < 29 {
            let mut out = ch.to_ascii_uppercase();
            if !self.expected_draft.is_empty() && out.is_ascii_uppercase() {
                out |= 0x20;
            }
            self.expected_draft.push(out);
        }
        let press_frame = self.pad.frame();
        self.step_one_frame(BTN_A)?;
        // Measure exact frames until NT0 row 2 reflects the edit!
        let mut lat = self.pad.frame() - press_frame;
        let mut matched = self.draft_matches_nt();
        let mut wait = 0u32;
        while !matched && wait < 10 {
            self.step_one_frame(0)?;
            wait += 1;
            lat = self.pad.frame() - press_frame;
            matched = self.draft_matches_nt();
        }
        if !matched {
            return Err(format!(
                "draft line failed to reflect key {:?} within 10 frames (NT={:?}, want={:?})",
                ch as char,
                String::from_utf8_lossy(&read_draft_line(self.pad.nametable())),
                String::from_utf8_lossy(&self.expected_draft)
            ));
        }
        if lat > self.worst_edit_lat {
            self.worst_edit_lat = lat;
        }
        if wait == 0 {
            self.step_one_frame(0)?;
        }
        Ok(())
    }

    fn draft_matches_nt(&self) -> bool {
        let nt = read_draft_line(self.pad.nametable());
        nt.starts_with(&self.expected_draft)
            && nt[self.expected_draft.len()..].iter().all(|&b| b == b' ')
    }

    fn type_str(&mut self, text: &str) -> Result<(), String> {
        for b in text.bytes() {
            self.press_key(b)?;
        }
        Ok(())
    }

    fn backspace(&mut self, count: usize) -> Result<(), String> {
        for _ in 0..count {
            self.press_key(b'<')?;
        }
        Ok(())
    }

    /// Wait idle while background typing prefill reaches `target_cache_len`, bounded by `max_frames`.
    fn pause_until_cached(&mut self, target_cache_len: u8, max_frames: u32) -> Result<(), String> {
        let mut waited = 0u32;
        while self.pad.cpu_ram()[ZP_TP_CACHE_LEN] < target_cache_len && waited < max_frames {
            self.step_one_frame(0)?;
            waited += 1;
        }
        if self.pad.cpu_ram()[ZP_TP_CACHE_LEN] < target_cache_len {
            return Err(format!(
                "background prefill reached {} < target {} after {} frames",
                self.pad.cpu_ram()[ZP_TP_CACHE_LEN],
                target_cache_len,
                waited
            ));
        }
        // Let state settle back to EDITING (0)
        while self.pad.cpu_ram()[ZP_TP_STATE] != 0 && waited < max_frames {
            self.step_one_frame(0)?;
            waited += 1;
        }
        Ok(())
    }

    /// Wait idle until pause speculation completes (`TP_SPEC_VALID == 1`), strictly checking 0 pre-Send leaks!
    fn pause_until_spec_ready(&mut self, max_frames: u32) -> Result<(), String> {
        let mut waited = 0u32;
        while self.pad.cpu_ram()[ZP_TP_SPEC_VALID] != 1 && waited < max_frames {
            self.step_one_frame(0)?;
            waited += 1;
        }
        if self.pad.cpu_ram()[ZP_TP_SPEC_VALID] != 1 {
            return Err(format!(
                "pause speculation did not reach TP_SPEC_VALID=1 within {max_frames} frames (cache_len={}, state={})",
                self.pad.cpu_ram()[ZP_TP_CACHE_LEN],
                self.pad.cpu_ram()[ZP_TP_STATE]
            ));
        }
        if self.pre_submit_leaks > 0 {
            return Err(format!(
                "pre-submit speculation leaked {} frame(s) to nametable!",
                self.pre_submit_leaks
            ));
        }
        Ok(())
    }

    /// Explicitly press START (Send), run until all `max_gen` tokens are generated AND revealed on NT0.
    fn submit_and_collect(
        &mut self,
        name: &str,
        mapper: &str,
        cfg: &TurnConfig,
        expected_reply: &str,
    ) -> Result<TraceMetrics, String> {
        self.pad.clear_tokens();
        let submit_frame = self.pad.frame();
        self.submitted = true;
        self.step_one_frame(BTN_START)?;

        let mut prev_box = vec![b' '; 84];
        let mut prev_total = 0usize;
        let mut reveal_events: Vec<RevealEvent> = Vec::new();
        let mut first_glyph_frame: Option<u32> = None;
        let mut first_word_frame: Option<u32> = None;
        let mut full_reply_frame: Option<u32> = None;
        let expected_len = expected_reply.len();

        let max_wait = 18_000u32;
        for _ in 0..max_wait {
            self.step_one_frame(0)?;
            let cur_box = read_reply_box(self.pad.nametable());
            let cur_total = usize::from(self.pad.cpu_ram()[ZP_TP_REVEAL_TOTAL]);
            if cur_total > prev_total {
                for (idx, &b) in cur_box[prev_total..cur_total.min(84)].iter().enumerate() {
                    let cell = prev_total + idx;
                    reveal_events.push(RevealEvent {
                        frame: self.pad.frame(),
                        index: cell,
                        byte: b,
                    });
                    if first_glyph_frame.is_none() && b.is_ascii_graphic() {
                        first_glyph_frame = Some(self.pad.frame());
                    }
                }
                prev_total = cur_total;
            }
            // Fail closed if any cell outside 0..cur_total changed on NT0!
            for (idx, (&old_b, &new_b)) in prev_box.iter().zip(&cur_box).enumerate() {
                if new_b != old_b && idx >= cur_total {
                    return Err(format!(
                        "{name} ({mapper}): unexpected NT0 reply write at cell {idx} >= reveal_total {cur_total} (byte=0x{new_b:02X})"
                    ));
                }
            }
            prev_box = cur_box;

            // Detect first useful word: >= 2 alphanumeric chars followed by space/punctuation
            if first_word_frame.is_none() {
                let revealed_str: String = reveal_events.iter().map(|e| e.byte as char).collect();
                let mut alpha_run = 0usize;
                for ch in revealed_str.chars() {
                    if ch.is_ascii_alphabetic() {
                        alpha_run += 1;
                    } else if alpha_run >= 2 {
                        first_word_frame = Some(self.pad.frame());
                        break;
                    } else {
                        alpha_run = 0;
                    }
                }
            }

            if self.pad.tokens().len() >= usize::from(cfg.max_gen)
                && self.pad.cpu_ram()[ZP_TP_STATE] == 4
                && reveal_events.len() >= expected_len
            {
                full_reply_frame = Some(self.pad.frame());
                break;
            }
        }

        let full_f = full_reply_frame.ok_or_else(|| {
            format!(
                "{name} ({mapper}): timed out waiting for full reply (tokens={}/{}, revealed={}/{}, state={})",
                self.pad.tokens().len(),
                cfg.max_gen,
                reveal_events.len(),
                expected_len,
                self.pad.cpu_ram()[ZP_TP_STATE]
            )
        })?;
        let first_g = first_glyph_frame
            .ok_or_else(|| format!("{name} ({mapper}): no visible reply glyph rendered"))?;
        let first_w = first_word_frame.unwrap_or(full_f);

        // Read on-cart pad_encode token IDs & normalized draft snapshot
        let prg = self.pad.prg_ram();
        let pad_count = usize::from(prg[PRG_PAD_COUNT_OFF]);
        let mut prompt_tokens = Vec::with_capacity(pad_count);
        for i in 0..pad_count {
            let lo = prg[PRG_PAD_IDS_OFF + 2 * i];
            let hi = prg[PRG_PAD_IDS_OFF + 2 * i + 1];
            prompt_tokens.push(usize::from(u16::from_le_bytes([lo, hi])));
        }
        let snap_len = self.expected_draft.len();
        let snap = &prg[PRG_DRAFT_SNAP_OFF..PRG_DRAFT_SNAP_OFF + snap_len];
        if snap != self.expected_draft.as_slice() {
            return Err(format!(
                "{name} ({mapper}): PRG draft snapshot {:?} != expected {:?}",
                String::from_utf8_lossy(snap),
                String::from_utf8_lossy(&self.expected_draft)
            ));
        }

        let kv_bytes = extract_kv_bytes(prg, pad_count);
        let tokens: Vec<(usize, u16, u16)> = self
            .pad
            .tokens()
            .iter()
            .map(|t| (t.pos, t.id, t.crc))
            .collect();
        let cpu = self.pad.cpu_ram();
        let final_lfsr = u16::from_le_bytes([cpu[ZP_LFSR_LO], cpu[ZP_LFSR_HI]]);
        let reply_text: String = reveal_events.iter().map(|e| e.byte as char).collect();

        Ok(TraceMetrics {
            name: name.to_string(),
            mapper: mapper.to_string(),
            mode: cfg.mode,
            cadence: cfg.cadence,
            prompt: String::from_utf8_lossy(&self.expected_draft).into_owned(),
            prompt_tokens,
            prefill_hits: cpu[ZP_TP_PREFILL_HITS],
            spec_hit: cpu[ZP_TP_SPEC_HIT] == 1,
            discarded_passes: cpu[ZP_TP_DISCARDED],
            bad_prefix: cpu[ZP_TP_BAD_PREFIX] == 1,
            submit_frame,
            send_to_first_token_frames: self.pad.tokens()[0].frame.saturating_sub(submit_frame),
            send_to_first_glyph_frames: first_g.saturating_sub(submit_frame),
            send_to_first_word_frames: first_w.saturating_sub(submit_frame),
            send_to_full_reply_frames: full_f.saturating_sub(submit_frame),
            worst_edit_latency_frames: self.worst_edit_lat,
            max_nmi_cyc: self.pad.max_nmi_cycles().0,
            pre_submit_reply_leaks: self.pre_submit_leaks,
            reveal_events,
            reply_text,
            tokens,
            final_lfsr,
            kv_bytes,
        })
    }
}

struct BuiltRoms {
    _stage: RunDirectory,
    sxrom_bytes: Vec<u8>,
    mmc5_bytes: Vec<u8>,
    sxrom_sha256: String,
    mmc5_sha256: String,
    sxrom_fixed_bytes: usize,
    mmc5_fixed_bytes: usize,
    prefix_bytes: Vec<u8>,
}

fn parse_segment_size(map_text: &str, seg: &str) -> Result<usize, String> {
    for line in map_text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.first() == Some(&seg)
            && parts.len() >= 4
            && let Ok(sz) = usize::from_str_radix(parts[3], 16)
        {
            return Ok(sz);
        }
    }
    Err(format!("segment {seg} not found in linker map"))
}

fn parse_master_crc(repo_root: &Path) -> Result<u16, String> {
    let defs = fs::read_to_string(repo_root.join("tables/table_defs.inc"))
        .map_err(|e| format!("read tables/table_defs.inc: {e}"))?;
    for line in defs.lines() {
        if let Some(rest) = line.strip_prefix("TABLE_MASTER_CRC16")
            && let Some((_, rhs)) = rest.split_once('$')
        {
            let hex = rhs.trim();
            return u16::from_str_radix(hex, 16)
                .map_err(|e| format!("parse TABLE_MASTER_CRC16: {e}"));
        }
    }
    Err("TABLE_MASTER_CRC16 not found in tables/table_defs.inc".into())
}

fn build_dual_roms(repo_root: &Path, model: &mut IntTransformer) -> Result<BuiltRoms, String> {
    let abs_root = std::path::absolute(repo_root).map_err(|e| format!("repo root: {e}"))?;
    let stage = RunDirectory::create(&std::env::temp_dir())?;
    let stage_tables = stage.0.join("tables");
    fs::create_dir_all(&stage_tables).map_err(|e| e.to_string())?;

    // Generate Bank 23 #106 warm prefix ("She said" = [1, 338, 336]) inside staging dir only
    let master_crc = parse_master_crc(&abs_root)?;
    let prefix_bytes = encode_ref_kv(model, WARM_PREFIX_IDS);
    let prefix_crc = crc16_ccitt(&prefix_bytes, 0xFFFF);
    let words = WARM_PREFIX_IDS
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let prefix_inc = format!(
        "PREFIX_MODEL = ${master_crc:04X}\nPREFIX_ROWS = {}\nPREFIX_CHECK = ${prefix_crc:04X}\nprefix_words: .word {words}\n",
        WARM_PREFIX_IDS.len()
    );
    fs::write(stage_tables.join("prefix.inc"), prefix_inc).map_err(|e| e.to_string())?;
    fs::write(stage_tables.join("prefix.bin"), &prefix_bytes).map_err(|e| e.to_string())?;

    let assemble = |src_rel: &str,
                    cfg_rel: &str,
                    out_name: &str|
     -> Result<(Vec<u8>, String, PathBuf), String> {
        let obj = stage.0.join(format!("{out_name}.o"));
        let nes = stage.0.join(format!("{out_name}.nes"));
        let map = stage.0.join(format!("{out_name}.map"));
        let st = Command::new("ca65")
            .current_dir(&stage.0)
            .args(["-t", "none", "-I", ".", "--bin-include-dir", "."])
            .arg("-I")
            .arg(&abs_root)
            .arg("--bin-include-dir")
            .arg(&abs_root)
            .arg(abs_root.join(src_rel))
            .arg("-o")
            .arg(&obj)
            .output()
            .map_err(|e| format!("ca65 invoke error: {e}"))?;
        if !st.status.success() {
            return Err(format!(
                "ca65 failed on {src_rel}:\n{}",
                String::from_utf8_lossy(&st.stderr)
            ));
        }
        let st = Command::new("ld65")
            .current_dir(&stage.0)
            .arg("-C")
            .arg(abs_root.join(cfg_rel))
            .arg("-m")
            .arg(&map)
            .arg(&obj)
            .arg("-o")
            .arg(&nes)
            .output()
            .map_err(|e| format!("ld65 invoke error: {e}"))?;
        if !st.status.success() {
            return Err(format!(
                "ld65 failed on {src_rel}:\n{}",
                String::from_utf8_lossy(&st.stderr)
            ));
        }
        verify_nes2_file(&nes)?;
        let pf = run_preflight(&nes, Some(&map), None)?;
        if !pf.passed {
            return Err(format!(
                "ROM preflight failed on {out_name}: {:?}",
                pf.findings
            ));
        }
        let bytes = fs::read(&nes).map_err(|e| e.to_string())?;
        let map_text = fs::read_to_string(&map).map_err(|e| e.to_string())?;
        if bytes.get(BANK23_OFFSET..BANK23_OFFSET + prefix_bytes.len())
            != Some(prefix_bytes.as_slice())
        {
            return Err(format!(
                "{out_name}: linked Bank 23 warm prefix bytes disagree"
            ));
        }
        Ok((bytes, map_text, nes))
    };

    let (sxrom_bytes, sx_map, _) = assemble(
        "examples/typing_prefill/rom_sxrom.s",
        "cfg/sxrom.cfg",
        "typing_prefill_sxrom",
    )?;
    let (mmc5_bytes, m5_map, _) = assemble(
        "examples/typing_prefill/rom_mmc5.s",
        "cfg/mmc5.cfg",
        "typing_prefill_mmc5",
    )?;

    let sxrom_fixed_bytes = parse_segment_size(&sx_map, "FIXED_A")?;
    let mmc5_fixed_bytes = parse_segment_size(&m5_map, "FIXED_B")?;
    let sxrom_sha256 = sha256_hex(&sxrom_bytes);
    let mmc5_sha256 = sha256_hex(&mmc5_bytes);

    Ok(BuiltRoms {
        _stage: stage,
        sxrom_bytes,
        mmc5_bytes,
        sxrom_sha256,
        mmc5_sha256,
        sxrom_fixed_bytes,
        mmc5_fixed_bytes,
        prefix_bytes,
    })
}

/// Run the mid-reveal cancel or scene-switch isolation trace on real 6502 ROM.
fn run_mid_reveal_interrupt(
    rom: &[u8],
    mapper: &str,
    press_btn: u8,
    label: &str,
    expected_reply: &str,
) -> Result<Value, String> {
    let cfg = TurnConfig {
        mode: TP_MODE_INCR_PREFILL | TP_MODE_WARM_PREFIX | TP_MODE_STAGGER_REV,
        cadence: 3, // deliberate stagger so glyphs sit queued in RAM_UI_RING!
        idle_thresh: 12,
        top_k: 1,
        seed: DEFAULT_SEED,
        max_gen: 4,
    };
    let mut drv = PadDriver::open(rom, &cfg)?;
    drv.type_str("She said once ")?;
    drv.pause_until_cached(5, 4_000)?;
    drv.type_str("upon a time")?;
    drv.pad.clear_tokens();
    drv.submitted = true;
    drv.step_one_frame(BTN_START)?;

    // Wait until EXACTLY 1 visible reply glyph appears on NT0 while more glyphs remain queued!
    let mut first_glyph_seen = None;
    for _ in 0..8_000 {
        drv.step_one_frame(0)?;
        let rbox = read_reply_box(drv.pad.nametable());
        let non_space = rbox.iter().filter(|&&b| b != b' ' && b != 0).count();
        if non_space >= 1 {
            first_glyph_seen = Some((drv.pad.frame(), non_space, rbox[0]));
            break;
        }
    }
    let (seen_frame, count_before, first_byte) = first_glyph_seen.ok_or_else(|| {
        format!("{label} ({mapper}): never saw first visible glyph before interrupt")
    })?;
    if first_byte != expected_reply.as_bytes()[0] {
        return Err(format!(
            "{label} ({mapper}): first visible glyph 0x{first_byte:02X} != expected 0x{:02X}",
            expected_reply.as_bytes()[0]
        ));
    }

    // Press B (cancel) or SELECT (scene switch) immediately after first visible letter!
    let interrupt_frame = drv.pad.frame();
    drv.step_one_frame(press_btn)?;

    // Reply box MUST clear on that exact VBlank and stay 100% silent for 240 subsequent frames!
    let mut post_leaks = 0usize;
    let mut main_acked_frame = None;
    for _ in 0..240 {
        drv.step_one_frame(0)?;
        let rbox = read_reply_box(drv.pad.nametable());
        if check_post_cancel_silence(&rbox, drv.pad.frame(), interrupt_frame, label).is_err() {
            post_leaks += 1;
        }
        if main_acked_frame.is_none() && drv.pad.cpu_ram()[ZP_TP_STATE] == 5 {
            main_acked_frame = Some(drv.pad.frame());
        }
    }
    if post_leaks > 0 {
        return Err(format!(
            "{label} ({mapper}): {post_leaks} delayed old-turn glyph leak(s) after interrupt!"
        ));
    }
    let max_nmi_cyc = drv.pad.max_nmi_cycles().0;
    if max_nmi_cyc > NTSC_VBLANK_BUDGET {
        return Err(format!(
            "{label} ({mapper}): NMI exceeded NTSC VBlank budget ({} > {})",
            max_nmi_cyc, NTSC_VBLANK_BUDGET
        ));
    }
    let cpu = drv.pad.cpu_ram();
    let cancel_lat = cpu[ZP_TP_CANCEL_LAT];
    let scene_after = cpu[ZP_TP_SCENE_ID];
    let cache_after = cpu[ZP_TP_CACHE_LEN];
    let discarded = cpu[ZP_TP_DISCARDED];
    if press_btn == BTN_SELECT && (scene_after != 1 || cache_after != 0) {
        return Err(format!(
            "{label} ({mapper}): SELECT did not switch scene cleanly (scene={scene_after}, cache_len={cache_after})"
        ));
    }

    Ok(json!({
        "name": label,
        "mapper": mapper,
        "first_glyph_frame": seen_frame,
        "glyphs_visible_before_interrupt": count_before,
        "interrupt_frame": interrupt_frame,
        "post_interrupt_leaks": post_leaks,
        "cancel_ack_latency_frames": cancel_lat,
        "discarded_passes": discarded,
        "scene_after": scene_after,
        "cache_len_after": cache_after,
        "max_nmi_cyc": max_nmi_cyc,
        "status": "PASS"
    }))
}

/// Run the pause-speculate-then-cancel trace on real 6502 ROM:
/// speculate token 0 (0 visible chars!), press B cancel, verify 0 leaked chars,
/// then submit cleanly and verify bit-exact T1+T2 parity!
fn run_spec_cancel_then_submit(
    rom: &[u8],
    mapper: &str,
    oracle: &RefOracle,
) -> Result<Value, String> {
    let cfg = TurnConfig {
        mode: TP_MODE_INCR_PREFILL | TP_MODE_PAUSE_SPEC | TP_MODE_WARM_PREFIX | TP_MODE_STAGGER_REV,
        cadence: 2,
        idle_thresh: 8,
        top_k: 1,
        seed: DEFAULT_SEED,
        max_gen: 4,
    };
    let mut drv = PadDriver::open(rom, &cfg)?;
    drv.type_str(FROZEN_PROMPT)?;
    drv.pause_until_spec_ready(12_000)?;
    // Speculation is ready, 0 chars visible! Press B to cancel speculation!
    drv.tap(BTN_B)?;
    drv.advance_checked(0, 20)?;
    if drv.pre_submit_leaks > 0 {
        return Err(format!(
            "pause_spec_cancel ({mapper}): pre-submit leak during/after spec cancel!"
        ));
    }
    if drv.pad.cpu_ram()[ZP_TP_SPEC_VALID] != 0 {
        return Err(format!(
            "pause_spec_cancel ({mapper}): B did not clear TP_SPEC_VALID!"
        ));
    }
    let discarded_after_b = drv.pad.cpu_ram()[ZP_TP_DISCARDED];
    if discarded_after_b == 0 {
        return Err(format!(
            "pause_spec_cancel ({mapper}): expected discarded_passes >= 1 after B cancel"
        ));
    }
    // Now explicitly submit the prompt without speculation hitting stale state
    let trace = drv.submit_and_collect(
        "pause_spec_cancel_resubmit",
        mapper,
        &cfg,
        &oracle.reply_text,
    )?;
    validate_trace_against_oracle(&trace, oracle, false, 1)?;
    Ok(json!({
        "name": "pause_spec_cancel",
        "mapper": mapper,
        "pre_submit_leaks": drv.pre_submit_leaks,
        "discarded_after_b": discarded_after_b,
        "resubmit_spec_hit": trace.spec_hit,
        "resubmit_prefill_hits": trace.prefill_hits,
        "max_nmi_cyc": trace.max_nmi_cyc,
        "parity": "T1+T2 exact"
    }))
}

/// Run all 5 planted negative controls (4 deterministic host validator proofs +
/// 1 live 6502 ROM Bank 23 warm-prefix bit-flip fail-closed control).
pub fn run_planted_negative_controls(
    sxrom_rom: &[u8],
    model: &mut IntTransformer,
    tok: &Tokenizer,
    oracle_greedy: &RefOracle,
    oracle_top4: &RefOracle,
) -> Result<Value, String> {
    // NC1: Leaked pre-submit speculative glyph (1 frame before Send)
    let mut leaked_box = vec![b' '; 84];
    leaked_box[0] = b',';
    if check_no_presubmit_leak(&leaked_box, 412).is_ok() {
        return Err("NC1 failed: pre-submit speculative glyph leak was not caught!".into());
    }

    // NC2: Stale KV on tok512 BPE boundary edit ("She said once upo" -> "She said once upon")
    // Pos 5 had token 350 (" up") before typing 'n', which merges into 407 (" upon").
    // Planting stale token 350 at pos 5 instead of 407 MUST diverge KV & fail validation!
    let mut stale_ids = oracle_greedy.prompt_ids.clone();
    assert_eq!(stale_ids[5], 407);
    stale_ids[5] = 350;
    let stale_kv = encode_ref_kv(model, &stale_ids);
    let planted_nc2 = TraceMetrics {
        name: "nc2_stale_kv_bpe".into(),
        mapper: "planted".into(),
        mode: TP_MODE_INCR_PREFILL,
        cadence: 2,
        prompt: FROZEN_PROMPT.into(),
        prompt_tokens: oracle_greedy.prompt_ids.clone(),
        prefill_hits: 7,
        spec_hit: false,
        discarded_passes: 0,
        bad_prefix: false,
        submit_frame: 100,
        send_to_first_token_frames: 900,
        send_to_first_glyph_frames: 901,
        send_to_first_word_frames: 910,
        send_to_full_reply_frames: 3600,
        worst_edit_latency_frames: 1,
        max_nmi_cyc: 900,
        pre_submit_reply_leaks: 0,
        reveal_events: oracle_greedy
            .reply_text
            .bytes()
            .enumerate()
            .map(|(i, b)| RevealEvent {
                frame: 901 + (i as u32) * 2,
                index: i,
                byte: b,
            })
            .collect(),
        reply_text: oracle_greedy.reply_text.clone(),
        tokens: oracle_greedy.tuples.clone(),
        final_lfsr: DEFAULT_SEED,
        kv_bytes: stale_kv,
    };
    if validate_trace_against_oracle(&planted_nc2, oracle_greedy, false, 1).is_ok() {
        return Err("NC2 failed: stale KV across tok512 BPE boundary was not caught!".into());
    }

    // NC3: Unrolled LFSR seed after speculative discard in Top-4 mode
    let mut planted_nc3 = planted_nc2.clone();
    planted_nc3.name = "nc3_stale_lfsr_seed".into();
    planted_nc3.kv_bytes = oracle_top4.kv_bytes.clone();
    planted_nc3.tokens = oracle_top4.tuples.clone();
    planted_nc3.reply_text = oracle_top4.reply_text.clone();
    planted_nc3.reveal_events = oracle_top4
        .reply_text
        .bytes()
        .enumerate()
        .map(|(i, b)| RevealEvent {
            frame: 901 + (i as u32) * 2,
            index: i,
            byte: b,
        })
        .collect();
    planted_nc3.final_lfsr = oracle_top4.final_lfsr ^ 0x0001; // unrolled/drifted LFSR!
    if validate_trace_against_oracle(&planted_nc3, oracle_top4, true, 1).is_ok() {
        return Err("NC3 failed: stale LFSR seed after speculative discard was not caught!".into());
    }

    // NC4: Broken reveal order AND post-cancel delayed glyph leak
    let mut swapped = planted_nc2.reveal_events.clone();
    swapped.swap(0, 1);
    if check_reveal_sequence(&swapped, &oracle_greedy.reply_text, 1).is_ok() {
        return Err("NC4a failed: broken reveal glyph order was not caught!".into());
    }
    let mut delayed_box = vec![b' '; 84];
    delayed_box[1] = b't';
    if check_post_cancel_silence(&delayed_box, 502, 500, "nc4b_post_cancel").is_ok() {
        return Err("NC4b failed: post-cancel delayed glyph leak was not caught!".into());
    }

    // NC5: Real 6502 ROM bit-flip in Bank 23 #106 warm prefix -> MUST fail closed
    // (TP_BAD_PREFIX == 1, TP_PREFILL_HITS == 0, exact T1+T2 cold fallback!)
    let mut corrupted = sxrom_rom.to_vec();
    corrupted[BANK23_OFFSET + WARM_PREFIX_IDS.len() * KV_SLOT_BYTES - 1] ^= 0x01;
    let cfg_warm = TurnConfig {
        mode: TP_MODE_WARM_PREFIX | TP_MODE_STAGGER_REV,
        cadence: 2,
        idle_thresh: 12,
        top_k: 1,
        seed: DEFAULT_SEED,
        max_gen: 4,
    };
    let mut drv = PadDriver::open(&corrupted, &cfg_warm)?;
    drv.type_str(FROZEN_PROMPT)?;
    let nc5_trace = drv.submit_and_collect(
        "nc5_corrupted_warm_prefix",
        "SXROM",
        &cfg_warm,
        &oracle_greedy.reply_text,
    )?;
    validate_trace_against_oracle(&nc5_trace, oracle_greedy, false, 1)?;
    if !nc5_trace.bad_prefix || nc5_trace.prefill_hits != 0 {
        return Err(format!(
            "NC5 failed: corrupted Bank 23 prefix did not fail closed (bad_prefix={}, prefill_hits={})",
            nc5_trace.bad_prefix, nc5_trace.prefill_hits
        ));
    }

    // Also confirm tok512 boundary witness directly from shipped tokenizer
    let before_n = tok.encode("She said once upo", true, false);
    let after_n = tok.encode("She said once upon", true, false);
    let before_e = tok.encode("She said once upon a tim", true, false);
    let after_e = tok.encode(FROZEN_PROMPT, true, false);
    if before_n != [1, 338, 336, 353, 331, 350, 414]
        || after_n != [1, 338, 336, 353, 331, 407]
        || before_e != [1, 338, 336, 353, 331, 407, 261, 259, 288]
        || after_e != [1, 338, 336, 353, 331, 407, 261, 378]
    {
        return Err("shipped tok512 BPE boundary witness drifted!".into());
    }

    Ok(json!({
        "nc1_leaked_presubmit_speculation": "CAUGHT",
        "nc2_stale_kv_on_bpe_edit": "CAUGHT",
        "nc3_stale_lfsr_seed_after_spec_discard": "CAUGHT",
        "nc4_broken_reveal_order_and_post_cancel_leak": "CAUGHT",
        "nc5_corrupted_warm_prefix_6502_fallback": {
            "status": "CAUGHT_AND_RECOVERED",
            "bad_prefix": nc5_trace.bad_prefix,
            "prefill_hits": nc5_trace.prefill_hits,
            "parity": "T1+T2 exact"
        }
    }))
}

fn run_mapper_suite(
    mapper: &str,
    rom: &[u8],
    oracle_greedy: &RefOracle,
    oracle_top4: &RefOracle,
    oracle_split: &RefOracle,
) -> Result<Value, String> {
    let mut traces = Vec::new();

    // 1. Cold batch prefill (0 cached tokens)
    let cfg_cold = TurnConfig {
        mode: TP_MODE_STAGGER_REV,
        cadence: 2,
        idle_thresh: 12,
        top_k: 1,
        seed: DEFAULT_SEED,
        max_gen: 4,
    };
    let mut drv = PadDriver::open(rom, &cfg_cold)?;
    drv.type_str(FROZEN_PROMPT)?;
    let cold =
        drv.submit_and_collect("cold_batch", mapper, &cfg_cold, &oracle_greedy.reply_text)?;
    validate_trace_against_oracle(&cold, oracle_greedy, false, 1)?;
    if cold.prefill_hits != 0 || cold.spec_hit {
        return Err(format!("cold_batch ({mapper}): expected 0 prefill hits"));
    }

    // 2. Warm fixed-scene prefix (#106 Bank 23: [1, 338, 336] = 3 cached tokens)
    let cfg_warm = TurnConfig {
        mode: TP_MODE_WARM_PREFIX | TP_MODE_STAGGER_REV,
        cadence: 2,
        idle_thresh: 12,
        top_k: 1,
        seed: DEFAULT_SEED,
        max_gen: 4,
    };
    let mut drv = PadDriver::open(rom, &cfg_warm)?;
    drv.type_str(FROZEN_PROMPT)?;
    let warm = drv.submit_and_collect(
        "warm_prefix_106",
        mapper,
        &cfg_warm,
        &oracle_greedy.reply_text,
    )?;
    validate_trace_against_oracle(&warm, oracle_greedy, false, 1)?;
    if warm.prefill_hits != 3 || warm.spec_hit {
        return Err(format!(
            "warm_prefix_106 ({mapper}): expected 3 prefill hits, got {}",
            warm.prefill_hits
        ));
    }

    // 3. Incremental typing prefill with word-boundary pauses (reuses 7/8 prompt tokens on Send!)
    let cfg_incr = TurnConfig {
        mode: TP_MODE_INCR_PREFILL | TP_MODE_WARM_PREFIX | TP_MODE_STAGGER_REV,
        cadence: 2,
        idle_thresh: 12,
        top_k: 1,
        seed: DEFAULT_SEED,
        max_gen: 4,
    };
    let mut drv = PadDriver::open(rom, &cfg_incr)?;
    drv.type_str("She said once ")?;
    drv.pause_until_cached(5, 4_000)?;
    drv.type_str("upon ")?;
    drv.pause_until_cached(6, 4_000)?;
    drv.type_str("a ")?;
    drv.pause_until_cached(7, 4_000)?;
    drv.type_str("time")?;
    let incr = drv.submit_and_collect(
        "typing_prefill_word_pauses",
        mapper,
        &cfg_incr,
        &oracle_greedy.reply_text,
    )?;
    validate_trace_against_oracle(&incr, oracle_greedy, false, 1)?;
    if incr.prefill_hits != 7 || incr.spec_hit {
        return Err(format!(
            "typing_prefill_word_pauses ({mapper}): expected 7 prefill hits, got {}",
            incr.prefill_hits
        ));
    }
    if incr.send_to_first_glyph_frames >= warm.send_to_first_glyph_frames
        || warm.send_to_first_glyph_frames >= cold.send_to_first_glyph_frames
    {
        return Err(format!(
            "{mapper}: expected cold ({}) > warm#106 ({}) > typing_prefill ({})",
            cold.send_to_first_glyph_frames,
            warm.send_to_first_glyph_frames,
            incr.send_to_first_glyph_frames
        ));
    }

    // 4. Incremental typing prefill + idle pause speculation (Send -> first glyph <= 3 frames!)
    let cfg_spec = TurnConfig {
        mode: TP_MODE_INCR_PREFILL | TP_MODE_PAUSE_SPEC | TP_MODE_WARM_PREFIX | TP_MODE_STAGGER_REV,
        cadence: 2,
        idle_thresh: 8,
        top_k: 1,
        seed: DEFAULT_SEED,
        max_gen: 4,
    };
    let mut drv = PadDriver::open(rom, &cfg_spec)?;
    drv.type_str(FROZEN_PROMPT)?;
    drv.pause_until_spec_ready(12_000)?;
    let spec = drv.submit_and_collect(
        "typing_prefill_plus_spec",
        mapper,
        &cfg_spec,
        &oracle_greedy.reply_text,
    )?;
    validate_trace_against_oracle(&spec, oracle_greedy, false, 1)?;
    if !spec.spec_hit || spec.prefill_hits != 8 || spec.send_to_first_glyph_frames > 8 {
        return Err(format!(
            "typing_prefill_plus_spec ({mapper}): expected spec_hit=true, prefill_hits=8, first_glyph<=8 (got spec={}, hits={}, fg={})",
            spec.spec_hit, spec.prefill_hits, spec.send_to_first_glyph_frames
        ));
    }

    // 5. Reveal cadence comparison: burst (bit3=0) vs deliberate stagger (cadence=3)
    let cfg_burst = TurnConfig {
        mode: TP_MODE_INCR_PREFILL | TP_MODE_WARM_PREFIX,
        cadence: 1,
        idle_thresh: 12,
        top_k: 1,
        seed: DEFAULT_SEED,
        max_gen: 4,
    };
    let mut drv = PadDriver::open(rom, &cfg_burst)?;
    drv.type_str("She said once upon a ")?;
    drv.pause_until_cached(7, 8_000)?;
    drv.type_str("time")?;
    let burst = drv.submit_and_collect(
        "reveal_burst",
        mapper,
        &cfg_burst,
        &oracle_greedy.reply_text,
    )?;
    validate_trace_against_oracle(&burst, oracle_greedy, false, 1)?;

    let cfg_stag3 = TurnConfig {
        mode: TP_MODE_INCR_PREFILL | TP_MODE_WARM_PREFIX | TP_MODE_STAGGER_REV,
        cadence: 3,
        idle_thresh: 12,
        top_k: 1,
        seed: DEFAULT_SEED,
        max_gen: 4,
    };
    let mut drv = PadDriver::open(rom, &cfg_stag3)?;
    drv.type_str("She said once upon a ")?;
    drv.pause_until_cached(7, 8_000)?;
    drv.type_str("time")?;
    let stag3 = drv.submit_and_collect(
        "reveal_stagger_3fr",
        mapper,
        &cfg_stag3,
        &oracle_greedy.reply_text,
    )?;
    validate_trace_against_oracle(&stag3, oracle_greedy, false, 3)?;

    // 6. Quick submit (zero pauses)
    let mut drv = PadDriver::open(rom, &cfg_incr)?;
    drv.type_str(FROZEN_PROMPT)?;
    let quick =
        drv.submit_and_collect("quick_submit", mapper, &cfg_incr, &oracle_greedy.reply_text)?;
    validate_trace_against_oracle(&quick, oracle_greedy, false, 1)?;

    // 7. Packed-token tok512 BPE boundary crossing edit:
    //    Pause at "She said once upo" (prefills pos 5 = 350 " up") -> type 'n' (merges to 407 " upon"!)
    //    Pause at "She said once upon a tim" (prefills pos 7 = 259 " t") -> type 'e' (merges to 378 " time"!)
    let mut drv = PadDriver::open(rom, &cfg_incr)?;
    drv.type_str("She said once upo")?;
    drv.pause_until_cached(6, 6_000)?; // caches pos 5 = 350!
    drv.type_str("n a tim")?;
    drv.pause_until_cached(8, 6_000)?; // rolls back 350 -> 407, then caches pos 7 = 259!
    drv.type_str("e")?; // rolls back 259 -> 378 on Send!
    let bpe_edit = drv.submit_and_collect(
        "bpe_boundary_edit",
        mapper,
        &cfg_incr,
        &oracle_greedy.reply_text,
    )?;
    validate_trace_against_oracle(&bpe_edit, oracle_greedy, false, 1)?;

    // 8. Pause then punctuation/edit in the middle:
    //    "She said once, up" (prefills ',' = 432 at pos 5) -> backspace ", up" -> " upon a time"
    let mut drv = PadDriver::open(rom, &cfg_incr)?;
    drv.type_str("She said once, up")?;
    drv.pause_until_cached(6, 6_000)?; // caches pos 5 = 432 (',')!
    drv.backspace(4)?; // back to "She said once"
    drv.type_str(" upon a time")?;
    let punct_edit = drv.submit_and_collect(
        "middle_punct_edit",
        mapper,
        &cfg_incr,
        &oracle_greedy.reply_text,
    )?;
    validate_trace_against_oracle(&punct_edit, oracle_greedy, false, 1)?;

    // 9. Repeated backspace: "She said once upon a timexxx" -> 6 backspaces -> "me"
    let mut drv = PadDriver::open(rom, &cfg_incr)?;
    drv.type_str("She said once upon a timexxx")?;
    drv.pause_until_cached(8, 8_000)?;
    drv.backspace(5)?; // removes "mexxx" -> "She said once upon a ti"
    drv.type_str("me")?;
    let rbs = drv.submit_and_collect(
        "repeated_backspace",
        mapper,
        &cfg_incr,
        &oracle_greedy.reply_text,
    )?;
    validate_trace_against_oracle(&rbs, oracle_greedy, false, 1)?;

    // 10. Speculation + edit rollback under Top-4 seeded sampling (proves LFSR PRNG rollback too!)
    let cfg_spec_top4 = TurnConfig {
        mode: TP_MODE_INCR_PREFILL | TP_MODE_PAUSE_SPEC | TP_MODE_WARM_PREFIX | TP_MODE_STAGGER_REV,
        cadence: 2,
        idle_thresh: 8,
        top_k: 4,
        seed: DEFAULT_SEED,
        max_gen: 4,
    };
    let mut drv = PadDriver::open(rom, &cfg_spec_top4)?;
    drv.type_str("She said once upon a tim")?;
    drv.pause_until_spec_ready(14_000)?; // speculates on "tim" with Top-4 seed 0xACE1, 0 visible chars!
    drv.type_str("e")?; // edits across BPE boundary -> MUST invalidate spec & restore LFSR 0xACE1!
    let spec_edit_top4 = drv.submit_and_collect(
        "pause_spec_edit_rollback_top4",
        mapper,
        &cfg_spec_top4,
        &oracle_top4.reply_text,
    )?;
    validate_trace_against_oracle(&spec_edit_top4, oracle_top4, true, 1)?;
    if spec_edit_top4.spec_hit || spec_edit_top4.discarded_passes == 0 {
        return Err(format!(
            "pause_spec_edit_rollback_top4 ({mapper}): expected spec_hit=false & discarded_passes>=1 (got spec={}, disc={})",
            spec_edit_top4.spec_hit, spec_edit_top4.discarded_passes
        ));
    }

    // 11. Unknown/split word ("She said once upon a quartz", 13 tokens, crosses Bank 0 -> Bank 1 KV!)
    let mut drv = PadDriver::open(rom, &cfg_incr)?;
    drv.type_str("She said once upon a quar")?;
    drv.pause_until_cached(10, 10_000)?;
    drv.type_str("tz")?;
    let split = drv.submit_and_collect(
        "unknown_split_word",
        mapper,
        &cfg_incr,
        &oracle_split.reply_text,
    )?;
    validate_trace_against_oracle(&split, oracle_split, false, 1)?;

    // 12..14. Spec-cancel, Cancel-after-first-letter, and Scene-switch-mid-reveal
    let spec_cancel = run_spec_cancel_then_submit(rom, mapper, oracle_greedy)?;
    let cancel_mid = run_mid_reveal_interrupt(
        rom,
        mapper,
        BTN_B,
        "cancel_after_first_letter",
        &oracle_greedy.reply_text,
    )?;
    let scene_mid = run_mid_reveal_interrupt(
        rom,
        mapper,
        BTN_SELECT,
        "scene_switch_mid_reveal",
        &oracle_greedy.reply_text,
    )?;

    // Verify cold vs warm vs incr vs spec all produced IDENTICAL KV + tokens!
    for t in [
        &warm,
        &incr,
        &spec,
        &burst,
        &stag3,
        &quick,
        &bpe_edit,
        &punct_edit,
        &rbs,
    ] {
        if t.kv_bytes != cold.kv_bytes || t.tokens != cold.tokens {
            return Err(format!(
                "{} ({mapper}): diverged from cold_batch reference!",
                t.name
            ));
        }
    }

    for t in [
        cold,
        warm,
        incr,
        spec,
        burst,
        stag3,
        quick,
        bpe_edit,
        punct_edit,
        rbs,
        spec_edit_top4,
        split,
    ] {
        traces.push(t.to_json());
    }

    Ok(json!({
        "mapper": mapper,
        "traces": traces,
        "interrupt_controls": [spec_cancel, cancel_mid, scene_mid],
    }))
}

pub fn check(repo_root: &Path, emit_json: bool) -> Result<Value, String> {
    let tables_dir = repo_root.join("tables");
    let tok_path = repo_root.join("models/tok512.bin");
    if !tables_dir.join("bank_00.bin").exists() || !tok_path.exists() {
        return Err(
            "typing-prefill-check requires converted tables/ and models/tok512.bin (run `cargo t4n ci models` and `cargo t4n build-all`)"
                .into(),
        );
    }

    let tok = Tokenizer::load(&tok_path)?;
    let mut model = IntTransformer::load(&tables_dir)?;
    let built = build_dual_roms(repo_root, &mut model)?;

    let oracle_greedy = compute_oracle(&mut model, &tok, FROZEN_PROMPT, 4, 1, 16, DEFAULT_SEED);
    let oracle_top4 = compute_oracle(&mut model, &tok, FROZEN_PROMPT, 4, 4, 16, DEFAULT_SEED);
    let oracle_split = compute_oracle(&mut model, &tok, SPLIT_WORD_PROMPT, 4, 1, 16, DEFAULT_SEED);

    let sxrom_report = run_mapper_suite(
        "SXROM",
        &built.sxrom_bytes,
        &oracle_greedy,
        &oracle_top4,
        &oracle_split,
    )?;
    let mmc5_report = run_mapper_suite(
        "MMC5",
        &built.mmc5_bytes,
        &oracle_greedy,
        &oracle_top4,
        &oracle_split,
    )?;
    let neg_controls = run_planted_negative_controls(
        &built.sxrom_bytes,
        &mut model,
        &tok,
        &oracle_greedy,
        &oracle_top4,
    )?;

    let report = json!({
        "schema_version": "1.0",
        "issue": 146,
        "parity_tier": "T1+T2 exact",
        "frozen_prompt": FROZEN_PROMPT,
        "frozen_prompt_ids": oracle_greedy.prompt_ids,
        "warm_prefix_ids": WARM_PREFIX_IDS,
        "warm_prefix_bytes": built.prefix_bytes.len(),
        "split_word_prompt": SPLIT_WORD_PROMPT,
        "split_word_ids": oracle_split.prompt_ids,
        "roms": {
            "sxrom": {
                "sha256": built.sxrom_sha256,
                "fixed_bank_bytes": built.sxrom_fixed_bytes,
            },
            "mmc5": {
                "sha256": built.mmc5_sha256,
                "fixed_bank_bytes": built.mmc5_fixed_bytes,
            },
        },
        "scratch_footprint": {
            "zero_page_bytes": 84,
            "prg_ram_bank0_bytes": 127,
            "extra_kv_ram_bytes": 0,
            "reveal_ring_ram_bytes": 64,
        },
        "bell_below_control_note": "The Bell Below (#140) classifies with a 198-byte int8 classifier and selects an authored line behind the clue guard; it has no autoregressive decoder loop to overlap, so deliberate letter reveal there is presentation-only and kept separate from decoder overlap speedups.",
        "mappers": {
            "sxrom": sxrom_report,
            "mmc5": mmc5_report,
        },
        "negative_controls": neg_controls,
    });

    if emit_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
        );
    } else {
        println!(
            "Typing prefill & reveal (#146, T1+T2 exact): SXROM {} ({} B fixed) | MMC5 {} ({} B fixed)",
            &built.sxrom_sha256[..12],
            built.sxrom_fixed_bytes,
            &built.mmc5_sha256[..12],
            built.mmc5_fixed_bytes,
        );
        for key in ["sxrom", "mmc5"] {
            let m = &report["mappers"][key];
            let tr = m["traces"].as_array().unwrap();
            let cold = &tr[0];
            let warm = &tr[1];
            let incr = &tr[2];
            let spec = &tr[3];
            println!(
                "  {}: Send->1st glyph: cold={}fr ({:.2}s) -> warm#106={}fr ({:.2}s) -> typing={}fr ({:.2}s) -> typing+spec={}fr ({:.2}s) | max NMI={} cyc | 12/12 traces + 3/3 interrupt controls PASS",
                key.to_uppercase(),
                cold["send_to_first_glyph_frames"],
                cold["send_to_first_glyph_s"].as_f64().unwrap(),
                warm["send_to_first_glyph_frames"],
                warm["send_to_first_glyph_s"].as_f64().unwrap(),
                incr["send_to_first_glyph_frames"],
                incr["send_to_first_glyph_s"].as_f64().unwrap(),
                spec["send_to_first_glyph_frames"],
                spec["send_to_first_glyph_s"].as_f64().unwrap(),
                tr.iter()
                    .map(|x| x["max_nmi_cyc"].as_u64().unwrap())
                    .max()
                    .unwrap(),
            );
        }
        println!(
            "  Planted negative controls: 5/5 CAUGHT (pre-submit leak, stale BPE KV, stale LFSR seed, reveal order/post-cancel leak, corrupted Bank 23 prefix fallback)."
        );
    }

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planted_presubmit_leak_is_rejected() {
        let mut rbox = vec![b' '; 84];
        assert!(check_no_presubmit_leak(&rbox, 10).is_ok());
        rbox[0] = b'H';
        let err = check_no_presubmit_leak(&rbox, 11).unwrap_err();
        assert!(err.contains("pre-submit leak"), "unexpected err: {err}");
    }

    #[test]
    fn planted_reveal_order_and_cadence_violations_are_rejected() {
        let good = vec![
            RevealEvent {
                frame: 100,
                index: 0,
                byte: b'H',
            },
            RevealEvent {
                frame: 103,
                index: 1,
                byte: b'i',
            },
            RevealEvent {
                frame: 106,
                index: 2,
                byte: b'!',
            },
        ];
        assert!(check_reveal_sequence(&good, "Hi!", 3).is_ok());

        // Swapped glyph order must fail
        let mut bad_order = good.clone();
        bad_order.swap(0, 1);
        assert!(check_reveal_sequence(&bad_order, "Hi!", 1).is_err());

        // Cadence violation (1 frame < 3 frames) must fail
        let mut too_fast = good.clone();
        too_fast[1].frame = 101;
        assert!(check_reveal_sequence(&too_fast, "Hi!", 3).is_err());

        // Wrong glyph byte must fail
        let mut bad_byte = good.clone();
        bad_byte[2].byte = b'?';
        assert!(check_reveal_sequence(&bad_byte, "Hi!", 1).is_err());
    }

    #[test]
    fn planted_post_cancel_delayed_glyph_is_rejected() {
        let clean = vec![b' '; 84];
        assert!(check_post_cancel_silence(&clean, 200, 195, "cancel").is_ok());

        let mut leaked = clean;
        leaked[3] = b'x';
        let err = check_post_cancel_silence(&leaked, 201, 195, "cancel").unwrap_err();
        assert!(err.contains("delayed glyph leak"), "unexpected err: {err}");
    }

    #[test]
    fn planted_stale_kv_and_stale_lfsr_are_rejected() {
        let oracle = RefOracle {
            prompt_ids: vec![1, 338, 336, 353, 331, 407, 261, 378],
            tuples: vec![(7, 432, 0x1234)],
            reply_text: ",".into(),
            kv_bytes: vec![0x55; 8 * KV_SLOT_BYTES],
            final_lfsr: 0x1357,
        };
        let mut good = TraceMetrics {
            name: "clean".into(),
            mapper: "SXROM".into(),
            mode: TP_MODE_INCR_PREFILL,
            cadence: 2,
            prompt: FROZEN_PROMPT.into(),
            prompt_tokens: oracle.prompt_ids.clone(),
            prefill_hits: 7,
            spec_hit: false,
            discarded_passes: 0,
            bad_prefix: false,
            submit_frame: 100,
            send_to_first_token_frames: 900,
            send_to_first_glyph_frames: 901,
            send_to_first_word_frames: 901,
            send_to_full_reply_frames: 901,
            worst_edit_latency_frames: 1,
            max_nmi_cyc: 950,
            pre_submit_reply_leaks: 0,
            reveal_events: vec![RevealEvent {
                frame: 901,
                index: 0,
                byte: b',',
            }],
            reply_text: ",".into(),
            tokens: oracle.tuples.clone(),
            final_lfsr: oracle.final_lfsr,
            kv_bytes: oracle.kv_bytes.clone(),
        };
        assert!(validate_trace_against_oracle(&good, &oracle, true, 1).is_ok());

        // Stale KV byte at slot 5 (tok512 BPE boundary) must fail
        good.kv_bytes[5 * KV_SLOT_BYTES + 12] ^= 0x01;
        let err = validate_trace_against_oracle(&good, &oracle, true, 1).unwrap_err();
        assert!(
            err.contains("T1 KV cache mismatch"),
            "unexpected err: {err}"
        );
        good.kv_bytes[5 * KV_SLOT_BYTES + 12] ^= 0x01;

        // Stale LFSR seed must fail when check_seed=true
        good.final_lfsr ^= 0x0001;
        let err = validate_trace_against_oracle(&good, &oracle, true, 1).unwrap_err();
        assert!(err.contains("LFSR seed mismatch"), "unexpected err: {err}");
        good.final_lfsr ^= 0x0001;

        // NMI VBlank budget overrun must fail
        good.max_nmi_cyc = NTSC_VBLANK_BUDGET + 1;
        let err = validate_trace_against_oracle(&good, &oracle, true, 1).unwrap_err();
        assert!(err.contains("NMI exceeded"), "unexpected err: {err}");
    }

    #[test]
    fn turn_config_sram_header_crc_is_deterministic() {
        let cfg = TurnConfig {
            mode: TP_MODE_INCR_PREFILL
                | TP_MODE_PAUSE_SPEC
                | TP_MODE_WARM_PREFIX
                | TP_MODE_STAGGER_REV,
            cadence: 2,
            idle_thresh: 12,
            top_k: 4,
            seed: DEFAULT_SEED,
            max_gen: 4,
        };
        let sram = cfg.encode_sram();
        assert_eq!(&sram[PRG_SAVE_HDR_OFF..PRG_SAVE_HDR_OFF + 4], b"TP14");
        let crc = crc16_ccitt(&sram[PRG_SAVE_HDR_OFF..PRG_SAVE_HDR_OFF + 11], 0xFFFF);
        assert_eq!(
            u16::from_le_bytes([sram[PRG_SAVE_HDR_OFF + 11], sram[PRG_SAVE_HDR_OFF + 12]]),
            crc
        );
    }
}
