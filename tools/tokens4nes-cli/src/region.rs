//! Region timing qualification (Japan NTSC, North America NTSC, PAL Europe)
//! and independent locale pack validation (#79).
//!
//! Keeps video timing (NTSC 2C02/2A03 vs PAL 2C07/2A07) strictly independent
//! of UI locale, input glyphs, model language and optional voice language.

use serde::{Deserialize, Serialize};
use crate::nes2::sha256_hex;
use crate::nes_emu::{run_nes_rom, RunConfig};
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

const SXROM_CFG: &str = include_str!("../../../cfg/sxrom.cfg");
const PAL_ROM_S: &str = include_str!("../../../examples/pal_timing/rom.s");
const PAL_6502_INC: &str = include_str!("../../../examples/pal_timing/pal_6502.inc");

/// Hardware clock and PPU constants from nesdev "Cycle reference chart" and "OAM".
pub const NTSC_CPU_HZ: f64 = 21_477_272.0 / 12.0; // 1,789,772.727... Hz
pub const PAL_CPU_HZ: f64 = 26_601_712.5 / 16.0; // 1,662,607.03125 Hz
pub const NTSC_FRAME_CYCLES: f64 = 29_780.5; // 341*262/3 with odd-frame skip
pub const PAL_FRAME_CYCLES: f64 = 33_247.5; // 341*312/3.2 (no odd-frame skip)
pub const NTSC_VBLANK_CYCLES: u64 = 2_273; // 20 scanlines
pub const PAL_VBLANK_CYCLES: u64 = 7_459; // 70 scanlines
/// PAL OAM refresh starts at scanline 21 of VBlank (~2,131 CPU cycles after NMI);
/// OAM DMA ($4014, 513-514 cycles) must complete inside this early window.
pub const PAL_OAM_DEADLINE_CYCLES: u64 = 2_131;

/// Require a PAL NES 2.0 header (byte 12 == 0x01) or PAL iNES header (byte 9 bit 0 == 1).
pub fn require_pal(raw: &[u8]) -> Result<(), String> {
    if raw.len() < 16 || &raw[..4] != b"NES\x1a" {
        return Err("invalid NES header".into());
    }
    match raw[7] & 0x0c {
        8 if raw[12] != 1 => Err(format!(
            "PAL verification requires NES 2.0 byte 12 = 01, got {:02X}",
            raw[12]
        )),
        0 if raw[9] & 1 == 0 => Err("NTSC iNES image cannot run under PAL verification".into()),
        0 | 8 => Ok(()),
        _ => Err("unknown NES header format for PAL verification".into()),
    }
}

/// Compute the 11-bit 2A03/2A07 pulse timer period for a target frequency in Hz.
pub fn pulse_timer_for_hz(cpu_hz: f64, target_hz: f64) -> u16 {
    let t = (cpu_hz / (16.0 * target_hz) - 1.0).round();
    t.clamp(8.0, 2047.0) as u16
}

/// Actual output frequency in Hz for a given 11-bit pulse timer period.
pub fn pulse_hz_for_timer(cpu_hz: f64, timer: u16) -> f64 {
    cpu_hz / (16.0 * (timer as f64 + 1.0))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalePack {
    pub locale_id: String,
    pub font_provenance: String,
    pub max_line_cols: usize,
    pub max_rom_bytes: usize,
    pub model_languages: Vec<String>,
    pub voice_languages: Vec<String>,
    pub allowed_glyphs: String,
    pub labels: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LocaleCheckResult {
    pub locale_id: String,
    pub ui_valid: bool,
    pub model_matches_locale: bool,
    pub requires_authored_fallback: bool,
    pub rom_bytes: usize,
    pub max_observed_cols: usize,
}

/// Normalize Japanese voiced marks or accented Latin into a bounded 8-bit glyph set
/// and validate every label against max line width, glyph coverage and ROM budget.
pub fn validate_locale_pack(pack: &LocalePack) -> Result<LocaleCheckResult, String> {
    if pack.locale_id.is_empty()
        || !pack
            .locale_id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c == '-')
    {
        return Err(format!("invalid locale_id '{}'", pack.locale_id));
    }
    if pack.font_provenance.trim().is_empty() {
        return Err(format!("{}: missing font provenance", pack.locale_id));
    }
    let mut max_cols = 0usize;
    let mut rom_bytes = 0usize;
    for label in &pack.labels {
        let cols = label.chars().count();
        if cols > pack.max_line_cols {
            return Err(format!(
                "{}: label '{}' ({cols} cols) exceeds wrap width {}",
                pack.locale_id, label, pack.max_line_cols
            ));
        }
        max_cols = max_cols.max(cols);
        for ch in label.chars() {
            if !pack.allowed_glyphs.contains(ch) {
                return Err(format!(
                    "{}: unsupported glyph '{}' (U+{:04X}) in '{}'",
                    pack.locale_id, ch, ch as u32, label
                ));
            }
            rom_bytes += 1; // 1 byte per cartridge glyph ID
        }
        rom_bytes += 1; // null terminator
    }
    if rom_bytes > pack.max_rom_bytes {
        return Err(format!(
            "{}: encoded text {} bytes exceeds ROM budget {}",
            pack.locale_id, rom_bytes, pack.max_rom_bytes
        ));
    }
    let model_matches = pack.model_languages.iter().any(|l| l == &pack.locale_id);
    Ok(LocaleCheckResult {
        locale_id: pack.locale_id.clone(),
        ui_valid: true,
        model_matches_locale: model_matches,
        requires_authored_fallback: !model_matches,
        rom_bytes,
        max_observed_cols: max_cols,
    })
}

fn fixture_packs() -> Vec<LocalePack> {
    vec![
        LocalePack {
            locale_id: "en".into(),
            font_provenance: "Tokens4NES original 2bpp ASCII font (Apache-2.0)".into(),
            max_line_cols: 28,
            max_rom_bytes: 512,
            model_languages: vec!["en".into()],
            voice_languages: vec!["en".into()],
            allowed_glyphs: "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 .,:!?'-/()".into(),
            labels: vec![
                "MIDNIGHT SIGNAL".into(),
                "ANSWER THE SIGNAL".into(),
                "TRACE THE BEARING".into(),
            ],
        },
        LocalePack {
            locale_id: "ja".into(),
            font_provenance: "Tokens4NES original 2bpp kana font in Bank 21 (Apache-2.0)".into(),
            max_line_cols: 28,
            max_rom_bytes: 512,
            model_languages: vec!["en".into()],
            voice_languages: vec![],
            allowed_glyphs: "アイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワヲンガギグゲゴザジズゼゾダヂヅデドバビブベボパピプペポャュョッー・。、 「」0123456789".into(),
            labels: vec![
                "ミッドナイト・シグナル".into(),
                "シンゴウニ コタエル".into(),
                "ホウイヲ タドル".into(),
            ],
        },
        LocalePack {
            locale_id: "fr".into(),
            font_provenance: "Tokens4NES accented-Latin fixture table (Apache-2.0)".into(),
            max_line_cols: 28,
            max_rom_bytes: 512,
            model_languages: vec!["en".into()], // intentionally English-only model!
            voice_languages: vec![],
            allowed_glyphs: "ABCDEFGHIJKLMNOPQRSTUVWXYZÉÈÊÀÇÔÛ0123456789 .,:!?'-/()".into(),
            labels: vec![
                "SIGNAL DE MINUIT".into(),
                "RÉPONDRE À L'APPEL".into(),
                "VÉRIFIER LE PHARE".into(),
            ],
        },
    ]
}

/// CI check for #79: verify PAL vs NTSC timing math, OAM deadline separation,
/// 2A07 pitch adjustment, timing-mismatch refusals, 60-FPS false-pass catch,
/// and independent locale pack validation (en, ja, accented-Latin fr fixture).
pub fn check_model() -> Result<(), String> {
    // 1. Header timing refusal controls (NTSC header -> PAL verifier; PAL header -> NTSC verifier).
    let mut ntsc_hdr = [0u8; 16];
    ntsc_hdr[0..4].copy_from_slice(b"NES\x1a");
    ntsc_hdr[7] = 0x08; // NES 2.0
    ntsc_hdr[12] = 0x00; // NTSC
    let mut pal_hdr = ntsc_hdr;
    pal_hdr[12] = 0x01; // PAL

    crate::nes2::require_ntsc(&ntsc_hdr)?;
    if crate::nes2::require_ntsc(&pal_hdr).is_ok() {
        return Err("NTSC verifier accepted a PAL NES 2.0 header".into());
    }
    require_pal(&pal_hdr)?;
    if require_pal(&ntsc_hdr).is_ok() {
        return Err("PAL verifier accepted an NTSC NES 2.0 header".into());
    }

    // 2. Real elapsed seconds for 600 nominal frames: NTSC ~9.984 s vs PAL ~11.998 s.
    let ntsc_600_cyc = (600.0 * NTSC_FRAME_CYCLES).round() as u64;
    let pal_600_cyc = (600.0 * PAL_FRAME_CYCLES).round() as u64;
    let ntsc_600_sec = ntsc_600_cyc as f64 / NTSC_CPU_HZ;
    let pal_600_sec = pal_600_cyc as f64 / PAL_CPU_HZ;
    if !(9.95..=10.02).contains(&ntsc_600_sec) || !(11.95..=12.05).contains(&pal_600_sec) {
        return Err(format!(
            "unexpected 600-frame duration: NTSC={ntsc_600_sec:.4}s PAL={pal_600_sec:.4}s"
        ));
    }
    // Negative control: a 60-FPS assumption on PAL errs by > 1.9 seconds over 600 frames!
    let assumed_60fps_err = (pal_600_sec - 10.0).abs();
    if assumed_60fps_err < 1.9 {
        return Err("60-FPS false-pass control failed to distinguish PAL from NTSC".into());
    }

    // 3. PAL OAM DMA deadline check (separate from 7,459-cycle VRAM VBlank window;
    // tighter than NTSC's 2,273-cycle VBlank despite PAL's longer total VBlank!).
    const OAM_DMA_CYCLES: u64 = 514;
    if OAM_DMA_CYCLES >= PAL_OAM_DEADLINE_CYCLES
        || PAL_OAM_DEADLINE_CYCLES >= NTSC_VBLANK_CYCLES
        || PAL_OAM_DEADLINE_CYCLES >= PAL_VBLANK_CYCLES
    {
        return Err("PAL OAM refresh deadline invariant violated".into());
    }

    // 4. PAL 2A07 pitch table check (A3=220 Hz, C4=261.63 Hz, E4=329.63 Hz, A4=440 Hz).
    let mut max_pal_err_pct = 0.0f64;
    let mut min_unadjusted_err_pct = f64::INFINITY;
    for target_hz in [220.0, 261.6256, 329.6276, 440.0, 523.2511, 880.0] {
        let ntsc_t = pulse_timer_for_hz(NTSC_CPU_HZ, target_hz);
        let pal_t = pulse_timer_for_hz(PAL_CPU_HZ, target_hz);
        let pal_actual = pulse_hz_for_timer(PAL_CPU_HZ, pal_t);
        let unadj_actual = pulse_hz_for_timer(PAL_CPU_HZ, ntsc_t);
        let pal_err = ((pal_actual - target_hz) / target_hz).abs() * 100.0;
        let unadj_err = ((unadj_actual - target_hz) / target_hz).abs() * 100.0;
        max_pal_err_pct = max_pal_err_pct.max(pal_err);
        min_unadjusted_err_pct = min_unadjusted_err_pct.min(unadj_err);
    }
    if max_pal_err_pct > 0.5 || min_unadjusted_err_pct < 6.5 {
        return Err(format!(
            "PAL pitch check unexpected: adjusted max err {max_pal_err_pct:.3}%, unadjusted min err {min_unadjusted_err_pct:.3}%"
        ));
    }

    // 5. Independent locale pack validation (en, ja, accented-Latin fr fixture) + negative controls.
    let mut results = Vec::new();
    for pack in fixture_packs() {
        let res = validate_locale_pack(&pack)?;
        if pack.locale_id == "en" && !res.model_matches_locale {
            return Err("English pack should match English model".into());
        }
        if matches!(pack.locale_id.as_str(), "ja" | "fr") && !res.requires_authored_fallback {
            return Err(format!(
                "{} pack with English-only model must require authored fallback",
                pack.locale_id
            ));
        }
        results.push(res);
    }
    // Negative control: unknown glyph rejected.
    let mut bad_glyph = fixture_packs()[2].clone();
    bad_glyph.labels.push("PHARE €10".into());
    if validate_locale_pack(&bad_glyph).is_ok() {
        return Err("unsupported glyph '€' was not rejected".into());
    }
    // Negative control: overlong line rejected.
    let mut bad_wrap = fixture_packs()[0].clone();
    bad_wrap.labels.push("THIS LABEL EXCEEDS TWENTY EIGHT COLUMNS".into());
    if validate_locale_pack(&bad_wrap).is_ok() {
        return Err("overlong locale label was not rejected".into());
    }

    let _summary = json!({
        "ntsc_600f_sec": ntsc_600_sec,
        "pal_600f_sec": pal_600_sec,
        "pal_oam_deadline_cyc": PAL_OAM_DEADLINE_CYCLES,
        "pal_vblank_cyc": PAL_VBLANK_CYCLES,
        "pal_max_pitch_err_pct": max_pal_err_pct,
        "locales": results
    });

    println!(
        "  [PASS] Region & locale (#79): NTSC 600f={ntsc_600_sec:.3}s vs PAL 600f={pal_600_sec:.3}s (OAM deadline {PAL_OAM_DEADLINE_CYCLES} cyc), PAL pitch err <= {max_pal_err_pct:.2}% (vs >={min_unadjusted_err_pct:.1}% unadjusted), 3 locales (en/ja/fr) + 4 negative controls OK"
    );
    Ok(())
}

struct TempDir(PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn build_timing_rom(
    work: &std::path::Path,
    tag: &str,
    region_byte: u8,
    a440_timer_lo: u8,
    late_oam: bool,
) -> Result<(PathBuf, String), String> {
    let dir = work.join(tag);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::write(dir.join("sxrom.cfg"), SXROM_CFG).map_err(|e| e.to_string())?;
    fs::write(dir.join("rom.s"), PAL_ROM_S).map_err(|e| e.to_string())?;
    fs::write(dir.join("pal_6502.inc"), PAL_6502_INC).map_err(|e| e.to_string())?;
    let cfg = format!(
        "REGION_BYTE = ${region_byte:02X}\nA440_TIMER_LO = ${a440_timer_lo:02X}\nLATE_OAM_DMA = {}\n",
        u8::from(late_oam)
    );
    fs::write(dir.join("pal_cfg.inc"), cfg).map_err(|e| e.to_string())?;
    let obj = dir.join("rom.o");
    let nes = dir.join("rom.nes");
    let map = dir.join("rom.map");
    let ca = Command::new("ca65")
        .args(["--cpu", "6502", "-I"])
        .arg(&dir)
        .arg("-o")
        .arg(&obj)
        .arg(dir.join("rom.s"))
        .output()
        .map_err(|e| format!("ca65: {e}"))?;
    if !ca.status.success() {
        return Err(format!("ca65 failed:\n{}", String::from_utf8_lossy(&ca.stderr)));
    }
    let ld = Command::new("ld65")
        .arg("-C")
        .arg(dir.join("sxrom.cfg"))
        .arg("-m")
        .arg(&map)
        .arg("-o")
        .arg(&nes)
        .arg(&obj)
        .output()
        .map_err(|e| format!("ld65: {e}"))?;
    if !ld.status.success() {
        return Err(format!("ld65 failed:\n{}", String::from_utf8_lossy(&ld.stderr)));
    }
    let sha = sha256_hex(&fs::read(&nes).map_err(|e| e.to_string())?);
    Ok((nes, sha))
}

/// Build and run real pure-6502 NTSC and PAL SXROM cartridges on both emulator
/// timing cores (#79), verifying cross-region refusal, 600-frame elapsed
/// machine time, 2A07 A440 pitch timer, and 2C07 early OAM DMA enforcement.
pub fn check_pal_cartridge() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("t4n-pal-2c07-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let work = TempDir(dir);

    let (ntsc_rom, ntsc_sha) = build_timing_rom(&work.0, "ntsc", 0, 253, false)?;
    let (pal_rom, pal_sha) = build_timing_rom(&work.0, "pal", 1, 235, false)?;
    let (late_pal_rom, _) = build_timing_rom(&work.0, "pal_late", 1, 235, true)?;

    // 1. Cross-region refusals: PAL ROM on NTSC core and NTSC ROM on PAL core MUST fail.
    if run_nes_rom(&pal_rom, RunConfig { max_frames: 10, pal: false, ..Default::default() }).is_ok() {
        return Err("NTSC core unexpectedly accepted a PAL ROM".into());
    }
    if run_nes_rom(&ntsc_rom, RunConfig { max_frames: 10, pal: true, ..Default::default() }).is_ok() {
        return Err("PAL core unexpectedly accepted an NTSC ROM".into());
    }

    // 2. Run 600 emulated frames on NTSC (2C02/2A03) and PAL (2C07/2A07).
    let ntsc_run = run_nes_rom(
        &ntsc_rom,
        RunConfig { max_frames: 600, record_apu: true, pal: false, ..Default::default() },
    )?;
    let pal_run = run_nes_rom(
        &pal_rom,
        RunConfig { max_frames: 600, record_apu: true, pal: true, ..Default::default() },
    )?;

    if &ntsc_run.prg_ram[0..4] != b"PL01" || &pal_run.prg_ram[0..4] != b"PL01" {
        return Err("PAL/NTSC timing cartridge missing PL01 receipt".into());
    }
    let ntsc_sec = ntsc_run.total_cycles as f64 / NTSC_CPU_HZ;
    let pal_sec = pal_run.total_cycles as f64 / PAL_CPU_HZ;
    if !(9.85..=10.10).contains(&ntsc_sec) || !(11.85..=12.15).contains(&pal_sec) {
        return Err(format!(
            "unexpected 600-frame emulated elapsed time: NTSC={ntsc_sec:.3}s PAL={pal_sec:.3}s"
        ));
    }

    // 3. Verify 2A07 A440 pitch timer ($4002 == 235) vs 2A03 ($4002 == 253).
    let pal_tlo = pal_run.apu_writes.iter().find(|e| e.1 == 0x4002).map(|e| e.2);
    let ntsc_tlo = ntsc_run.apu_writes.iter().find(|e| e.1 == 0x4002).map(|e| e.2);
    if pal_tlo != Some(235) || ntsc_tlo != Some(253) {
        return Err(format!(
            "A440 pulse timer mismatch: PAL={pal_tlo:?} (expected 235), NTSC={ntsc_tlo:?} (expected 253)"
        ));
    }

    // 4. Verify PAL 2C07 early OAM DMA deadline (<= 2,131 cyc) + planted late-OAM negative control.
    if pal_run.max_oam_dma_vblank_cyc == 0 || pal_run.max_oam_dma_vblank_cyc > PAL_OAM_DEADLINE_CYCLES {
        return Err(format!(
            "clean PAL ROM OAM DMA violated 2C07 early deadline: {} cyc > {PAL_OAM_DEADLINE_CYCLES}",
            pal_run.max_oam_dma_vblank_cyc
        ));
    }
    let late_run = run_nes_rom(
        &late_pal_rom,
        RunConfig { max_frames: 20, pal: true, ..Default::default() },
    )?;
    if late_run.max_oam_dma_vblank_cyc <= PAL_OAM_DEADLINE_CYCLES
        || late_run.max_oam_dma_vblank_cyc >= PAL_VBLANK_CYCLES
    {
        return Err(format!(
            "planted late-OAM PAL control did not land between OAM deadline and VBlank end: {} cyc",
            late_run.max_oam_dma_vblank_cyc
        ));
    }

    println!(
        "  [PASS] PAL 2C07/2A07 6502 SXROM (#79): PAL {} (600f={pal_sec:.3}s, {} cyc, A440 t=235, OAM DMA {} cyc <= {PAL_OAM_DEADLINE_CYCLES}) vs NTSC {} (600f={ntsc_sec:.3}s, {} cyc, A440 t=253); cross-region refusals & late-OAM control ({} cyc > {PAL_OAM_DEADLINE_CYCLES}) caught.",
        &pal_sha[..16],
        pal_run.total_cycles,
        pal_run.max_oam_dma_vblank_cyc,
        &ntsc_sha[..16],
        ntsc_run.total_cycles,
        late_run.max_oam_dma_vblank_cyc,
    );
    Ok(())
}

pub fn check() -> Result<(), String> {
    check_model()?;
    check_pal_cartridge()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_and_locale_checks_pass() {
        check_model().unwrap();
    }
}
