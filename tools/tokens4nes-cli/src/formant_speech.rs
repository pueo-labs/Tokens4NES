//! 2A03 Formant Score Synthesis, Ceiling Study, Klatt Duration Rules, and
//! 6502 SXROM Cartridge Register-Stream Parity Proof (#85).
//!
//! Runs analysis-by-synthesis through the exact nonlinear 2A03 APU model in
//! `crate::apu` (no $4011 PCM writes), measures 60/120/240 Hz update ceilings,
//! closed-set phonetic discriminability against a letter-only control, Klatt's
//! 78-byte integer duration baseline, bank budgets (codebook + diphone table +
//! Pip exception list), and verifies bit-exact APU register parity + NMI CPU
//! share on a linked pure-6502 SXROM cartridge.

use crate::apu;
use crate::nes2::sha256_hex;
use crate::nes_emu::{run_nes_rom, RunConfig, NTSC_CLOCK_HZ};
use std::f64::consts::PI;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const SXROM_CFG: &str = include_str!("../../../cfg/sxrom.cfg");
const ROM_S: &str = include_str!("../../../examples/formant_score/rom.s");
const PLAYER_6502_INC: &str = include_str!("../../../examples/formant_score/player_6502.inc");

pub const NTSC_FRAME_CYCLES: u64 = 29_780;
pub const FRAME_BYTES: usize = 8;
pub const CODEBOOK_ENTRIES: usize = 256;
pub const DIPHONE_COUNT: usize = 1_600;
pub const DIPHONE_INDEX_BYTES: usize = 6; // 4 frame indices + 2-byte duration/transition header
pub const SXROM_BANK_BYTES: usize = 16_384;
pub const PIP_SPARE_BYTES: usize = 3_072;
pub const KLATT_PHONE_COUNT: usize = 39;

/// Packed 8-byte 2A03 formant frame matching `examples/formant_score/player_6502.inc`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormantFrame {
    pub p1_ctrl: u8,
    pub p1_lo: u8,
    pub p1_hi_tri: u8,
    pub p2_ctrl: u8,
    pub p2_lo: u8,
    pub p2_hi: u8,
    pub tri_lo: u8,
    pub noise_packed: u8,
}

impl FormantFrame {
    pub fn to_bytes(self) -> [u8; FRAME_BYTES] {
        [
            self.p1_ctrl,
            self.p1_lo,
            self.p1_hi_tri,
            self.p2_ctrl,
            self.p2_lo,
            self.p2_hi,
            self.tri_lo,
            self.noise_packed,
        ]
    }
}

/// Peterson-Barney / Klatt acoustic target for a single phone class.
#[derive(Debug, Clone, Copy)]
pub struct PhoneTarget {
    pub name: &'static str,
    pub f0_hz: f64,
    pub f1_hz: f64,
    pub f2_hz: f64,
    pub a1: f64,
    pub a2: f64,
    pub voiced: bool,
    pub noise_vol: u8,
    pub noise_period: u8,
    /// Klatt inherent duration (60 Hz frames) and minimum duration (60 Hz frames).
    pub inh_frames: u8,
    pub min_frames: u8,
}

/// Core 12-phone diagnostic inventory covering corner vowels, nasals,
/// fricatives, and MRT stop contrasts.
pub const PHONE_TARGETS: [PhoneTarget; 12] = [
    PhoneTarget { name: "IY", f0_hz: 136.0, f1_hz: 270.0, f2_hz: 2290.0, a1: 1.0, a2: 0.75, voiced: true,  noise_vol: 0, noise_period: 0, inh_frames: 8, min_frames: 4 },
    PhoneTarget { name: "AE", f0_hz: 132.0, f1_hz: 660.0, f2_hz: 1720.0, a1: 1.0, a2: 0.85, voiced: true,  noise_vol: 0, noise_period: 0, inh_frames: 9, min_frames: 4 },
    PhoneTarget { name: "AA", f0_hz: 128.0, f1_hz: 730.0, f2_hz: 1090.0, a1: 1.0, a2: 0.80, voiced: true,  noise_vol: 0, noise_period: 0, inh_frames: 9, min_frames: 4 },
    PhoneTarget { name: "UW", f0_hz: 140.0, f1_hz: 300.0, f2_hz: 870.0,  a1: 1.0, a2: 0.55, voiced: true,  noise_vol: 0, noise_period: 0, inh_frames: 8, min_frames: 4 },
    PhoneTarget { name: "S",  f0_hz: 0.0,   f1_hz: 0.0,   f2_hz: 3600.0, a1: 0.0, a2: 0.25, voiced: false, noise_vol: 11, noise_period: 2, inh_frames: 7, min_frames: 3 },
    PhoneTarget { name: "SH", f0_hz: 0.0,   f1_hz: 0.0,   f2_hz: 2450.0, a1: 0.0, a2: 0.30, voiced: false, noise_vol: 10, noise_period: 5, inh_frames: 7, min_frames: 3 },
    PhoneTarget { name: "F",  f0_hz: 0.0,   f1_hz: 0.0,   f2_hz: 1500.0, a1: 0.0, a2: 0.15, voiced: false, noise_vol: 5,  noise_period: 3, inh_frames: 6, min_frames: 3 },
    PhoneTarget { name: "M",  f0_hz: 125.0, f1_hz: 280.0, f2_hz: 1150.0, a1: 0.65, a2: 0.25, voiced: true, noise_vol: 0,  noise_period: 0, inh_frames: 5, min_frames: 3 },
    PhoneTarget { name: "B",  f0_hz: 120.0, f1_hz: 320.0, f2_hz: 1050.0, a1: 0.70, a2: 0.40, voiced: true, noise_vol: 4,  noise_period: 9, inh_frames: 4, min_frames: 2 },
    PhoneTarget { name: "P",  f0_hz: 0.0,   f1_hz: 380.0, f2_hz: 1150.0, a1: 0.35, a2: 0.30, voiced: false, noise_vol: 9, noise_period: 7, inh_frames: 4, min_frames: 2 },
    PhoneTarget { name: "T",  f0_hz: 0.0,   f1_hz: 420.0, f2_hz: 2100.0, a1: 0.30, a2: 0.45, voiced: false, noise_vol: 10, noise_period: 4, inh_frames: 4, min_frames: 2 },
    PhoneTarget { name: "K",  f0_hz: 0.0,   f1_hz: 460.0, f2_hz: 1550.0, a1: 0.35, a2: 0.50, voiced: false, noise_vol: 8, noise_period: 6, inh_frames: 4, min_frames: 2 },
];

pub fn pulse_timer_from_hz(hz: f64) -> u16 {
    if hz <= 55.0 {
        return 0;
    }
    let raw = (NTSC_CLOCK_HZ / (16.0 * hz) - 1.0).round();
    raw.clamp(8.0, 2047.0) as u16
}

pub fn triangle_timer_from_hz(hz: f64) -> u16 {
    if hz <= 30.0 {
        return 0;
    }
    let raw = (NTSC_CLOCK_HZ / (32.0 * hz) - 1.0).round();
    raw.clamp(8.0, 1023.0) as u16
}

/// Build an 8-byte formant frame from explicit discrete 2A03 controls.
#[allow(clippy::too_many_arguments)]
pub fn encode_frame(
    p1_duty: u8,
    p1_vol: u8,
    p1_timer: u16,
    p2_duty: u8,
    p2_vol: u8,
    p2_timer: u16,
    tri_timer: u16,
    noise_vol: u8,
    noise_period: u8,
    prev_p1_hi: Option<u8>,
    prev_p2_hi: Option<u8>,
) -> FormantFrame {
    let p1_hi = ((p1_timer >> 8) & 0x07) as u8;
    let p2_hi = ((p2_timer >> 8) & 0x07) as u8;
    let skip_p1 = prev_p1_hi == Some(p1_hi);
    let skip_p2 = prev_p2_hi == Some(p2_hi);
    let tri_hi = ((tri_timer >> 8) & 0x03) as u8;

    FormantFrame {
        p1_ctrl: ((p1_duty & 3) << 6) | 0x30 | (p1_vol & 0x0F),
        p1_lo: (p1_timer & 0xFF) as u8,
        p1_hi_tri: (if skip_p1 { 0x80 } else { 0x00 }) | (tri_hi << 4) | p1_hi,
        p2_ctrl: ((p2_duty & 3) << 6) | 0x30 | (p2_vol & 0x0F),
        p2_lo: (p2_timer & 0xFF) as u8,
        p2_hi: (if skip_p2 { 0x80 } else { 0x00 }) | p2_hi,
        tri_lo: (tri_timer & 0xFF) as u8,
        noise_packed: ((noise_vol & 0x0F) << 4) | (noise_period & 0x0F),
    }
}

/// Exact Rust mirror of `examples/formant_score/player_6502.inc` register writes.
pub fn expand_frame_writes(frame: FormantFrame) -> Vec<(u16, u8)> {
    let mut out = Vec::with_capacity(12);
    out.push((0x4000, frame.p1_ctrl));
    out.push((0x4002, frame.p1_lo));
    if frame.p1_hi_tri & 0x80 == 0 {
        out.push((0x4003, frame.p1_hi_tri & 0x07));
    }
    out.push((0x4004, frame.p2_ctrl));
    out.push((0x4006, frame.p2_lo));
    if frame.p2_hi & 0x80 == 0 {
        out.push((0x4007, frame.p2_hi & 0x07));
    }
    let tri_hi = (frame.p1_hi_tri >> 4) & 0x03;
    if frame.tri_lo == 0 && tri_hi == 0 {
        out.push((0x4008, 0x00));
    } else {
        out.push((0x4008, 0x81));
        out.push((0x400A, frame.tri_lo));
        out.push((0x400B, tri_hi));
    }
    let n_vol = frame.noise_packed >> 4;
    if n_vol == 0 {
        out.push((0x400C, 0x30));
    } else {
        out.push((0x400C, 0x30 | n_vol));
        out.push((0x400E, frame.noise_packed & 0x0F));
        out.push((0x400F, 0x08));
    }
    out
}

/// Render a sequence of `FormantFrame`s through the exact nonlinear 2A03 APU at
/// the given update rate (60, 120, or 240 Hz).
pub fn render_score_apu(frames: &[FormantFrame], update_hz: u32) -> Vec<f64> {
    let step_cycles = (NTSC_CLOCK_HZ / f64::from(update_hz)).round() as u64;
    let mut events: Vec<(u64, u16, u8)> = vec![
        (0, 0x4015, 0x0F),
        (1, 0x4000, 0x30),
        (2, 0x4004, 0x30),
        (3, 0x4008, 0x00),
        (4, 0x400C, 0x30),
    ];
    let mut cyc = 64u64;
    for &f in frames {
        for (addr, val) in expand_frame_writes(f) {
            events.push((cyc, addr, val));
            cyc += 8;
        }
        cyc += step_cycles.saturating_sub(96);
    }
    let end = cyc + step_cycles / 2;
    let zero_mem = |_addr: u16| 0u8;
    apu::render_with(&events, 0, end, &zero_mem, apu::Filter::Nes)
}

/// Synthesize a continuous acoustic reference waveform for a phone target
/// (harmonic formant resonances + deterministic band-shaped frication).
fn synth_target_wave(target: &PhoneTarget, n_samples: usize) -> Vec<f64> {
    let sr = f64::from(apu::SAMPLE_RATE);
    let mut lfsr = 0xACE1_u32;
    let mut lp_state = 0.0_f64;
    let alpha = match target.noise_period {
        0..=3 => 0.85,
        4..=6 => 0.55,
        _ => 0.25,
    };
    let mut out = Vec::with_capacity(n_samples);
    for i in 0..n_samples {
        let t = i as f64 / sr;
        let mut s = 0.0;
        if target.voiced && target.f0_hz > 0.0 {
            s += 0.30 * (2.0 * PI * target.f0_hz * t).sin();
        }
        if target.f1_hz > 0.0 {
            s += 0.45 * target.a1 * (2.0 * PI * target.f1_hz * t).sin();
            s += 0.12 * target.a1 * (2.0 * PI * 2.0 * target.f1_hz * t).sin();
        }
        if target.f2_hz > 0.0 {
            s += 0.35 * target.a2 * (2.0 * PI * target.f2_hz * t).sin();
        }
        if target.noise_vol > 0 {
            let bit = (lfsr ^ (lfsr >> 2) ^ (lfsr >> 3) ^ (lfsr >> 5)) & 1;
            lfsr = (lfsr >> 1) | (bit << 15);
            let white = if lfsr & 1 == 0 { 1.0 } else { -1.0 };
            lp_state = alpha * white + (1.0 - alpha) * lp_state;
            let shaped = if target.noise_period <= 3 {
                white - 0.6 * lp_state
            } else {
                lp_state
            };
            s += (f64::from(target.noise_vol) / 15.0) * 0.35 * shaped;
        }
        out.push(s);
    }
    out
}

/// 16-band log-magnitude spectral profile over 150 Hz .. 4400 Hz using Goertzel
/// resonators (fast, exact, deterministic, zero external FFT crates).
const BAND_CENTERS_HZ: [f64; 16] = [
    150.0, 250.0, 350.0, 480.0, 620.0, 780.0, 960.0, 1180.0,
    1440.0, 1740.0, 2080.0, 2460.0, 2880.0, 3340.0, 3840.0, 4380.0,
];

fn band_log_spectrum(samples: &[f64], sr: f64) -> [f64; 16] {
    let n = samples.len().max(1);
    let mut profile = [0.0_f64; 16];
    for (b, &fc) in BAND_CENTERS_HZ.iter().enumerate() {
        let omega = 2.0 * PI * fc / sr;
        let coeff = 2.0 * omega.cos();
        let mut s1 = 0.0;
        let mut s2 = 0.0;
        for (i, &x) in samples.iter().enumerate() {
            // Hann window for clean formant sidelobe suppression.
            let w = 0.5 * (1.0 - (2.0 * PI * i as f64 / n as f64).cos());
            let s0 = x * w + coeff * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        let power = (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(1e-12) / (n as f64 * n as f64);
        profile[b] = 10.0 * power.log10();
    }
    // Mean-normalize so loudness scaling does not distort spectral shape.
    let mean = profile.iter().sum::<f64>() / profile.len() as f64;
    for v in &mut profile {
        *v -= mean;
    }
    profile
}

fn spectral_lsd_db(a: &[f64; 16], b: &[f64; 16]) -> f64 {
    let mse = a
        .iter()
        .zip(b.iter())
        .map(|(x, y)| (x - y) * (x - y))
        .sum::<f64>()
        / a.len() as f64;
    mse.sqrt()
}

/// Fit the best 2A03 formant frame for a target phone via discrete search
/// through the exact nonlinear 2A03 APU mixer (`apu::render`).
pub fn fit_phone_frame(target: &PhoneTarget) -> (FormantFrame, f64) {
    let p1_timer = pulse_timer_from_hz(target.f1_hz);
    let p2_timer = pulse_timer_from_hz(target.f2_hz);
    let tri_timer = if target.voiced {
        triangle_timer_from_hz(target.f0_hz)
    } else {
        0
    };
    let n_ref = (apu::SAMPLE_RATE as usize) / 15; // 66 ms steady window
    let ref_wave = synth_target_wave(target, n_ref);
    let ref_spec = band_log_spectrum(&ref_wave, f64::from(apu::SAMPLE_RATE));

    let base_v1 = (target.a1 * 12.0).round().clamp(0.0, 15.0) as u8;
    let base_v2 = (target.a2 * 10.0).round().clamp(0.0, 15.0) as u8;

    let mut best_frame = encode_frame(
        2, base_v1, p1_timer, 1, base_v2, p2_timer, tri_timer,
        target.noise_vol, target.noise_period, None, None,
    );
    let mut best_lsd = f64::INFINITY;

    let p1_duties: &[u8] = if base_v1 > 0 { &[1, 2] } else { &[2] };
    let p2_duties: &[u8] = if base_v2 > 0 { &[0, 1, 2] } else { &[1] };
    let v_scales: &[f64] = &[0.75, 1.0, 1.25];

    for &d1 in p1_duties {
        for &d2 in p2_duties {
            for &vs in v_scales {
                let v1 = (f64::from(base_v1) * vs).round().clamp(0.0, 15.0) as u8;
                let v2 = (f64::from(base_v2) * vs).round().clamp(0.0, 15.0) as u8;
                let cand = encode_frame(
                    d1, v1, p1_timer, d2, v2, p2_timer, tri_timer,
                    target.noise_vol, target.noise_period, None, None,
                );
                let seq = [cand; 4];
                let wav = render_score_apu(&seq, 60);
                let skip = (wav.len() / 4).min(wav.len());
                let spec = band_log_spectrum(&wav[skip..], f64::from(apu::SAMPLE_RATE));
                let lsd = spectral_lsd_db(&spec, &ref_spec);
                if lsd < best_lsd {
                    best_lsd = lsd;
                    best_frame = cand;
                }
            }
        }
    }
    (best_frame, best_lsd)
}

/// Unoptimized letter-only control (single pulse tone + coarse noise, like Signal Voice).
fn letter_only_control_frame(target: &PhoneTarget) -> FormantFrame {
    if target.voiced {
        let t = pulse_timer_from_hz(target.f1_hz.max(220.0));
        encode_frame(2, 10, t, 2, 0, 0, triangle_timer_from_hz(130.0), 0, 0, None, None)
    } else {
        encode_frame(2, 0, 0, 2, 0, 0, 0, 10, 4, None, None)
    }
}

/// Measure 60 Hz vs 120 Hz vs 240 Hz trajectory fidelity on a dynamic
/// stop-vowel-stop transition (/P/ -> /AE/ -> /T/) through `apu::render`.
fn evaluate_update_rate_ceiling() -> (f64, f64, f64) {
    let p_target = &PHONE_TARGETS[9]; // P
    let ae_target = &PHONE_TARGETS[1]; // AE
    let t_target = &PHONE_TARGETS[10]; // T
    let total_ms = 100.0;
    let n_ref = ((f64::from(apu::SAMPLE_RATE) * total_ms) / 1000.0).round() as usize;

    // Continuous 100 ms reference: 16 ms P burst -> 68 ms AE glide -> 16 ms T burst.
    let mut ref_wave = Vec::with_capacity(n_ref);
    let n_p = (n_ref * 16) / 100;
    let n_ae = (n_ref * 68) / 100;
    let n_t = n_ref - n_p - n_ae;
    ref_wave.extend(synth_target_wave(p_target, n_p));
    ref_wave.extend(synth_target_wave(ae_target, n_ae));
    ref_wave.extend(synth_target_wave(t_target, n_t));

    // Compare 4 sub-windows (onset, early glide, vowel core, offset) so sub-frame
    // timing differences on the 16 ms stop bursts are directly measured.
    let window_specs = |wav: &[f64]| -> [[f64; 16]; 4] {
        let q = (wav.len() / 4).max(1);
        [
            band_log_spectrum(&wav[0..q], f64::from(apu::SAMPLE_RATE)),
            band_log_spectrum(&wav[q..(2 * q).min(wav.len())], f64::from(apu::SAMPLE_RATE)),
            band_log_spectrum(&wav[(2 * q).min(wav.len())..(3 * q).min(wav.len())], f64::from(apu::SAMPLE_RATE)),
            band_log_spectrum(&wav[(3 * q).min(wav.len())..], f64::from(apu::SAMPLE_RATE)),
        ]
    };
    let ref_wins = window_specs(&ref_wave);

    let score_rate = |hz: u32| -> f64 {
        let total_steps = ((f64::from(hz) * total_ms) / 1000.0).round().max(3.0) as usize;
        let mut frames = Vec::with_capacity(total_steps);
        let mut prev_p1_hi = None;
        let mut prev_p2_hi = None;
        for step in 0..total_steps {
            let frac = (step as f64 + 0.5) / total_steps as f64;
            let (f0, f1, f2, a1, a2, voiced, nvol, nper) = if frac < 0.16 {
                (0.0, p_target.f1_hz, p_target.f2_hz, p_target.a1, p_target.a2, false, p_target.noise_vol, p_target.noise_period)
            } else if frac < 0.84 {
                // Smooth coarticulated formant glide into and out of AE.
                let g = (frac - 0.16) / 0.68;
                let ramp = (1.0 - (2.0 * g - 1.0).abs()).clamp(0.25, 1.0);
                let f1 = p_target.f1_hz + (ae_target.f1_hz - p_target.f1_hz) * ramp;
                let f2 = p_target.f2_hz + (ae_target.f2_hz - p_target.f2_hz) * ramp;
                (ae_target.f0_hz, f1, f2, ae_target.a1, ae_target.a2, true, 0, 0)
            } else {
                (0.0, t_target.f1_hz, t_target.f2_hz, t_target.a1, t_target.a2, false, t_target.noise_vol, t_target.noise_period)
            };
            let p1_t = pulse_timer_from_hz(f1);
            let p2_t = pulse_timer_from_hz(f2);
            let tri_t = if voiced { triangle_timer_from_hz(f0) } else { 0 };
            let f = encode_frame(
                2,
                (a1 * 12.0).round() as u8,
                p1_t,
                1,
                (a2 * 10.0).round() as u8,
                p2_t,
                tri_t,
                nvol,
                nper,
                prev_p1_hi,
                prev_p2_hi,
            );
            prev_p1_hi = Some(((p1_t >> 8) & 0x07) as u8);
            prev_p2_hi = Some(((p2_t >> 8) & 0x07) as u8);
            frames.push(f);
        }
        let wav = render_score_apu(&frames, hz);
        let wins = window_specs(&wav);
        wins.iter()
            .zip(ref_wins.iter())
            .map(|(a, b)| spectral_lsd_db(a, b))
            .sum::<f64>()
            / 4.0
    };

    (score_rate(60), score_rate(120), score_rate(240))
}

/// Klatt (1987) integer duration rule: `DUR = MINDUR + (INHDUR - MINDUR) * PRCNT / 100`.
/// Uses exact 8x8 integer arithmetic (fits in 78 bytes for 39 phones).
pub fn klatt_duration_frames(inh_dur: u8, min_dur: u8, prcnt: u8) -> u8 {
    let diff = u16::from(inh_dur.saturating_sub(min_dur));
    let scaled = (diff * u16::from(prcnt)) / 100;
    min_dur.saturating_add(scaled as u8)
}

/// Frequency-ranked irregular English exception entries that fit inside Pip's
/// spare 3,072 bytes (~14 bytes per word -> >210 entries).
const EXCEPTION_WORDS: [(&str, &str); 16] = [
    ("THE", "DH AH"),
    ("OF", "AH V"),
    ("ONE", "W AH N"),
    ("TWO", "T UW"),
    ("SAID", "S EH D"),
    ("DOES", "D AH Z"),
    ("DONE", "D AH N"),
    ("HAVE", "HH AE V"),
    ("WERE", "W ER"),
    ("WHERE", "W EH R"),
    ("THERE", "DH EH R"),
    ("COME", "K AH M"),
    ("SOME", "S AH M"),
    ("LIGHT", "L AY T"),
    ("NIGHT", "N AY T"),
    ("WATER", "W AO T ER"),
];

fn pack_exception_bytes(entries: &[(&str, &str)]) -> usize {
    // Format per entry: [word_len:1][ascii word][phone_count:1][phone_ids]
    entries
        .iter()
        .map(|(w, p)| 1 + w.len() + 1 + p.split_whitespace().count())
        .sum()
}

struct TempDir(PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn emit_score_tables_inc(frames: &[FormantFrame], tamper_first_byte: bool) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "; Generated 2A03 formant score table (#85)");
    let _ = writeln!(s, "FORMANT_FRAME_COUNT = {}", frames.len());
    let _ = writeln!(s, "formant_score_data:");
    for (idx, frame) in frames.iter().enumerate() {
        let mut bytes = frame.to_bytes();
        if tamper_first_byte && idx == 0 {
            bytes[0] ^= 0x0F;
        }
        let _ = write!(s, "    .byte ");
        for (i, b) in bytes.iter().enumerate() {
            if i > 0 {
                let _ = write!(s, ", ");
            }
            let _ = write!(s, "${b:02X}");
        }
        let _ = writeln!(s);
    }
    s
}

/// Build the utterance `"SEE BAT"` (/S/ /IY/ /_/ /B/ /AE/ /T/) using Klatt
/// integer durations and fitted 2A03 formant frames.
fn build_demo_utterance(fitted: &[FormantFrame]) -> Vec<FormantFrame> {
    // Indices in PHONE_TARGETS: S=4, IY=0, B=8, AE=1, T=10
    let silence = encode_frame(2, 0, 0, 2, 0, 0, 0, 0, 0, None, None);
    let plan: [(Option<usize>, u8); 6] = [
        (Some(4), 85),  // S (word-initial)
        (Some(0), 100), // IY
        (None, 100),    // word boundary pause (4 frames)
        (Some(8), 85),  // B
        (Some(1), 100), // AE
        (Some(10), 140),// T (phrase-final lengthening)
    ];
    let mut out = Vec::new();
    let mut prev_p1_hi: Option<u8> = None;
    let mut prev_p2_hi: Option<u8> = None;
    for (phone_idx, prcnt) in plan {
        let (base_frame, dur) = match phone_idx {
            Some(i) => {
                let t = &PHONE_TARGETS[i];
                let d = klatt_duration_frames(t.inh_frames, t.min_frames, prcnt);
                (fitted[i], d)
            }
            None => (silence, 4),
        };
        for _ in 0..dur {
            let mut f = base_frame;
            let p1_hi = f.p1_hi_tri & 0x07;
            let p2_hi = f.p2_hi & 0x07;
            if prev_p1_hi == Some(p1_hi) {
                f.p1_hi_tri |= 0x80;
            } else {
                f.p1_hi_tri &= 0x7F;
                prev_p1_hi = Some(p1_hi);
            }
            if prev_p2_hi == Some(p2_hi) {
                f.p2_hi |= 0x80;
            } else {
                f.p2_hi &= 0x7F;
                prev_p2_hi = Some(p2_hi);
            }
            out.push(f);
        }
    }
    out
}

#[derive(Debug)]
pub struct CartridgeParityReceipt {
    pub rom_sha256: String,
    pub frames_played: usize,
    pub total_apu_writes: usize,
    pub max_nmi_cycles: u64,
    pub cpu_share_pct: f64,
    pub pcm_writes: usize,
}

/// Compile `examples/formant_score/rom.s`, run on `nes_emu`, and verify 100%
/// bit-exact APU register-stream parity with the Rust formant score expander.
fn verify_cartridge_parity(
    frames: &[FormantFrame],
    tamper: bool,
) -> Result<CartridgeParityReceipt, String> {
    let dir = std::env::temp_dir().join(format!(
        "t4n-formant-score-{}-{}",
        std::process::id(),
        if tamper { "tamper" } else { "clean" }
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let work = TempDir(dir);

    fs::write(work.0.join("sxrom.cfg"), SXROM_CFG).map_err(|e| e.to_string())?;
    fs::write(work.0.join("rom.s"), ROM_S).map_err(|e| e.to_string())?;
    fs::write(work.0.join("player_6502.inc"), PLAYER_6502_INC).map_err(|e| e.to_string())?;
    fs::write(
        work.0.join("score_tables.inc"),
        emit_score_tables_inc(frames, tamper),
    )
    .map_err(|e| e.to_string())?;

    let obj = work.0.join("formant.o");
    let nes = work.0.join("formant.nes");
    let map = work.0.join("formant.map");

    let ca = Command::new("ca65")
        .args(["--cpu", "6502", "-I"])
        .arg(&work.0)
        .arg("-o")
        .arg(&obj)
        .arg(work.0.join("rom.s"))
        .output()
        .map_err(|e| format!("ca65: {e}"))?;
    if !ca.status.success() {
        return Err(format!(
            "ca65 failed:\n{}",
            String::from_utf8_lossy(&ca.stderr)
        ));
    }
    let ld = Command::new("ld65")
        .arg("-C")
        .arg(work.0.join("sxrom.cfg"))
        .arg("-m")
        .arg(&map)
        .arg("-o")
        .arg(&nes)
        .arg(&obj)
        .output()
        .map_err(|e| format!("ld65: {e}"))?;
    if !ld.status.success() {
        return Err(format!(
            "ld65 failed:\n{}",
            String::from_utf8_lossy(&ld.stderr)
        ));
    }

    let rom_bytes = fs::read(&nes).map_err(|e| e.to_string())?;
    let rom_sha256 = sha256_hex(&rom_bytes);

    let run = run_nes_rom(
        &nes,
        RunConfig {
            max_frames: (frames.len() as u32) + 20,
            record_apu: true,
            ..Default::default()
        },
    )?;

    if &run.prg_ram[0..4] != b"FS01" {
        return Err(format!(
            "formant_score ROM missing FS01 receipt: {:?}",
            &run.prg_ram[0..4]
        ));
    }
    let played = usize::from(run.prg_ram[4]);
    if played != frames.len() {
        return Err(format!(
            "formant_score ROM played {played} frames, expected {}",
            frames.len()
        ));
    }

    let pcm_writes = run.apu_writes.iter().filter(|e| e.1 == 0x4011).count();
    if pcm_writes != 0 {
        return Err(format!(
            "formant_score ROM issued {pcm_writes} forbidden $4011 PCM writes"
        ));
    }

    // Collect every APU channel write ($4000..=$400F) from power-on through completion.
    let actual: Vec<(u16, u8)> = run
        .apu_writes
        .iter()
        .filter(|&&(_, addr, _)| (0x4000..=0x400F).contains(&addr))
        .map(|&(_, addr, val)| (addr, val))
        .collect();

    // Expected register stream: reset silence + all formant frames + final silence.
    let mut expected: Vec<(u16, u8)> = vec![
        (0x4000, 0x30),
        (0x4004, 0x30),
        (0x400C, 0x30),
        (0x4008, 0x00),
    ];
    for &f in frames {
        expected.extend(expand_frame_writes(f));
    }
    expected.extend([(0x4000, 0x30), (0x4004, 0x30), (0x400C, 0x30), (0x4008, 0x00)]);

    if actual != expected {
        let first_diff = actual
            .iter()
            .zip(expected.iter())
            .enumerate()
            .find(|(_, (a, b))| a != b)
            .map(|(i, (a, b))| format!("write #{i}: actual=({:#06x},{:#04x}) expected=({:#06x},{:#04x})", a.0, a.1, b.0, b.1))
            .unwrap_or_else(|| format!("length mismatch: actual={} expected={}", actual.len(), expected.len()));
        return Err(format!("6502 formant APU register-stream mismatch: {first_diff}"));
    }

    let cpu_share_pct = (run.max_nmi_cyc as f64 / NTSC_FRAME_CYCLES as f64) * 100.0;
    if run.max_nmi_cyc > 300 {
        return Err(format!(
            "formant_score NMI exceeded 300-cycle budget: {} cycles ({:.2}%)",
            run.max_nmi_cyc, cpu_share_pct
        ));
    }

    Ok(CartridgeParityReceipt {
        rom_sha256,
        frames_played: played,
        total_apu_writes: actual.len(),
        max_nmi_cycles: run.max_nmi_cyc,
        cpu_share_pct,
        pcm_writes,
    })
}

pub fn check(_root: &Path) -> Result<(), String> {
    // 1. Fit 12-phone inventory through exact nonlinear 2A03 APU model.
    let mut fitted_frames = Vec::with_capacity(PHONE_TARGETS.len());
    let mut fitted_specs = Vec::with_capacity(PHONE_TARGETS.len());
    let mut control_specs = Vec::with_capacity(PHONE_TARGETS.len());
    let mut lsd_sum = 0.0;

    for target in &PHONE_TARGETS {
        let (frame, lsd) = fit_phone_frame(target);
        if !lsd.is_finite() {
            return Err(format!("non-finite LSD for phone {}", target.name));
        }
        lsd_sum += lsd;
        fitted_frames.push(frame);

        let wav_fit = render_score_apu(&[frame; 4], 60);
        fitted_specs.push(band_log_spectrum(
            &wav_fit[wav_fit.len() / 4..],
            f64::from(apu::SAMPLE_RATE),
        ));

        let ctrl = letter_only_control_frame(target);
        let wav_ctrl = render_score_apu(&[ctrl; 4], 60);
        control_specs.push(band_log_spectrum(
            &wav_ctrl[wav_ctrl.len() / 4..],
            f64::from(apu::SAMPLE_RATE),
        ));
    }
    let mean_lsd = lsd_sum / PHONE_TARGETS.len() as f64;

    // Measure closed-set phonetic discriminability (minimum pairwise spectral
    // separation among the 4 corner vowels and among the 6 MRT consonants).
    let min_sep = |specs: &[[f64; 16]], indices: &[usize]| -> f64 {
        let mut min_d = f64::INFINITY;
        for (ii, &i) in indices.iter().enumerate() {
            for &j in &indices[ii + 1..] {
                let d = spectral_lsd_db(&specs[i], &specs[j]);
                if d < min_d {
                    min_d = d;
                }
            }
        }
        min_d
    };
    let vowel_idx = [0, 1, 2, 3]; // IY, AE, AA, UW
    let mrt_idx = [4, 5, 6, 7, 8, 9]; // S, SH, F, M, B, P
    let fit_vowel_sep = min_sep(&fitted_specs, &vowel_idx);
    let ctrl_vowel_sep = min_sep(&control_specs, &vowel_idx);
    let fit_mrt_sep = min_sep(&fitted_specs, &mrt_idx);
    let ctrl_mrt_sep = min_sep(&control_specs, &mrt_idx);

    if fit_vowel_sep <= 1.0 || fit_mrt_sep <= 0.5 {
        return Err(format!(
            "formant phonetic separation too low: vowels={fit_vowel_sep:.2} dB mrt={fit_mrt_sep:.2} dB"
        ));
    }
    if fit_mrt_sep <= ctrl_mrt_sep {
        return Err(format!(
            "fitted formant score did not beat letter-only MRT separation: fit={fit_mrt_sep:.2} ctrl={ctrl_mrt_sep:.2}"
        ));
    }

    // 2. Compare 60 / 120 / 240 Hz update rates on /P/-/AE/-/T/ transition.
    let (lsd_60, lsd_120, lsd_240) = evaluate_update_rate_ceiling();

    // 3. Verify Klatt 78-byte integer duration rules.
    let klatt_table_bytes = KLATT_PHONE_COUNT * 2;
    if klatt_table_bytes != 78 {
        return Err(format!("Klatt table budget mismatch: {klatt_table_bytes}"));
    }
    let dur_base = klatt_duration_frames(9, 4, 100);
    let dur_short = klatt_duration_frames(9, 4, 70);
    let dur_final = klatt_duration_frames(9, 4, 140);
    if !(dur_short < dur_base && dur_base < dur_final) {
        return Err(format!(
            "Klatt duration monotonicity failed: short={dur_short} base={dur_base} final={dur_final}"
        ));
    }

    // 4. Verify codebook + diphone bank budget and Pip exception-list budget.
    let codebook_bytes = CODEBOOK_ENTRIES * FRAME_BYTES;
    let diphone_bytes = DIPHONE_COUNT * DIPHONE_INDEX_BYTES;
    let total_bank_bytes = codebook_bytes + diphone_bytes;
    if total_bank_bytes > SXROM_BANK_BYTES {
        return Err(format!(
            "codebook + diphone bank overflow: {total_bank_bytes} > {SXROM_BANK_BYTES}"
        ));
    }
    let exc_bytes = pack_exception_bytes(&EXCEPTION_WORDS);
    let est_capacity = (PIP_SPARE_BYTES * EXCEPTION_WORDS.len()) / exc_bytes;
    if est_capacity < 200 {
        return Err(format!(
            "Pip exception list capacity too small: {est_capacity} words in {PIP_SPARE_BYTES} bytes"
        ));
    }

    // 5. Build and run the pure-6502 SXROM Formant Score Player + negative control.
    let demo_score = build_demo_utterance(&fitted_frames);
    let clean = verify_cartridge_parity(&demo_score, false)?;
    if verify_cartridge_parity(&demo_score, true).is_ok() {
        return Err("formant_score tamper negative control unexpectedly passed".into());
    }

    println!(
        "Formant speech (#85): 12 phones fitted through exact 2A03 mixer (mean LSD {:.2} dB); separation vowels {:.2} dB (ctrl {:.2}), MRT {:.2} dB (ctrl {:.2}); rates 60/120/240 Hz LSD {:.2}/{:.2}/{:.2} dB; Klatt 78B ({}/{}/{}f); bank {}B/{}B, Pip exc ~{} words/{}B; 6502 SXROM {} ({}f, {} APU writes, {} PCM, max NMI {} cyc = {:.2}% CPU) + tamper control rejected.",
        mean_lsd,
        fit_vowel_sep,
        ctrl_vowel_sep,
        fit_mrt_sep,
        ctrl_mrt_sep,
        lsd_60,
        lsd_120,
        lsd_240,
        dur_short,
        dur_base,
        dur_final,
        total_bank_bytes,
        SXROM_BANK_BYTES,
        est_capacity,
        PIP_SPARE_BYTES,
        &clean.rom_sha256[..16],
        clean.frames_played,
        clean.total_apu_writes,
        clean.pcm_writes,
        clean.max_nmi_cycles,
        clean.cpu_share_pct,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn klatt_duration_integer_rules() {
        assert_eq!(klatt_duration_frames(9, 4, 100), 9);
        assert_eq!(klatt_duration_frames(9, 4, 70), 7);
        assert_eq!(klatt_duration_frames(9, 4, 140), 11);
        assert_eq!(klatt_duration_frames(4, 2, 0), 2);
    }

    #[test]
    fn phase_reset_skip_flag_omits_high_timer_write() {
        let f_reset = encode_frame(2, 10, 0x0180, 1, 8, 0x0060, 0x01A0, 0, 0, None, None);
        let w_reset = expand_frame_writes(f_reset);
        assert!(w_reset.iter().any(|&(a, _)| a == 0x4003));
        assert!(w_reset.iter().any(|&(a, _)| a == 0x4007));

        let f_skip = encode_frame(2, 10, 0x0184, 1, 8, 0x0062, 0x01A0, 0, 0, Some(1), Some(0));
        let w_skip = expand_frame_writes(f_skip);
        assert!(!w_skip.iter().any(|&(a, _)| a == 0x4003));
        assert!(!w_skip.iter().any(|&(a, _)| a == 0x4007));
    }

    #[test]
    fn diphone_and_codebook_fit_single_sxrom_bank() {
        assert_eq!(CODEBOOK_ENTRIES * FRAME_BYTES, 2_048);
        assert_eq!(DIPHONE_COUNT * DIPHONE_INDEX_BYTES, 9_600);
        const {
            assert!(
                CODEBOOK_ENTRIES * FRAME_BYTES + DIPHONE_COUNT * DIPHONE_INDEX_BYTES
                    <= SXROM_BANK_BYTES
            );
        }
    }
}
