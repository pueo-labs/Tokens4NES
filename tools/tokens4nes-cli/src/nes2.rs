//! Strict NES 2.0 container verifier, linker-map residency inspector,
//! and verified-profile raw PRG/CHR payload extractor (Issue #15).

use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nes2Report {
    pub schema_version: &'static str,
    pub path: String,
    pub mapper: u16,
    pub submapper: u8,
    pub mapper_name: String,
    pub region: &'static str,
    pub has_trainer: bool,
    pub has_battery: bool,
    pub prg_rom_bytes: usize,
    pub chr_rom_bytes: usize,
    pub prg_ram_bytes: usize,
    pub prg_nvram_bytes: usize,
    pub chr_ram_bytes: usize,
    pub chr_nvram_bytes: usize,
    pub prg_offset: usize,
    pub chr_offset: usize,
    pub rom_sha256: String,
    pub prg_sha256: String,
    pub chr_sha256: Option<String>,
    pub sxrom_mirror_ok: Option<bool>,
    pub supported_profile: bool,
    pub notes: Vec<String>,
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

fn decode_shift_size(nibble: u8) -> Result<usize, String> {
    if nibble == 0 {
        return Ok(0);
    }
    if nibble > 15 {
        return Err(format!("invalid NES 2.0 RAM shift nibble {}", nibble));
    }
    // NES 2.0 shift formula: 64 << nibble; cap at 15 (2 MiB) via checked_shl
    64usize
        .checked_shl(u32::from(nibble))
        .ok_or_else(|| format!("RAM shift overflow for nibble {}", nibble))
}

pub fn verify_nes2_bytes(label: &str, data: &[u8]) -> Result<Nes2Report, String> {
    if data.len() < 16 {
        return Err(format!(
            "{}: file truncated ({} bytes; need at least 16-byte NES 2.0 header)",
            label,
            data.len()
        ));
    }
    let hdr = &data[0..16];
    if &hdr[0..4] != b"NES\x1a" {
        return Err(format!(
            "{}: invalid magic bytes {:02X?}; expected NES<EOF>",
            label,
            &hdr[0..4]
        ));
    }
    if (hdr[7] & 0x0C) != 0x08 {
        return Err(format!(
            "{}: not an NES 2.0 header (byte 7 = 0x{:02X}; bits 3..2 must be 0b10)",
            label, hdr[7]
        ));
    }

    let prg_msb = hdr[9] & 0x0F;
    let chr_msb = (hdr[9] >> 4) & 0x0F;
    // Fail closed on NES 2.0 exponent-multiplier ROM encoding (MSB == 0x0F)
    if prg_msb == 0x0F || chr_msb == 0x0F {
        return Err(format!(
            "{}: unsupported NES 2.0 exponent-multiplier ROM size encoding (byte 9 = 0x{:02X})",
            label, hdr[9]
        ));
    }

    let prg_banks_16k: usize = usize::from(hdr[4]) | (usize::from(prg_msb) << 8);
    let chr_banks_8k: usize = usize::from(hdr[5]) | (usize::from(chr_msb) << 8);
    if prg_banks_16k == 0 {
        return Err(format!("{}: PRG-ROM bank count is zero", label));
    }

    let prg_rom_bytes = prg_banks_16k
        .checked_mul(16384)
        .ok_or_else(|| "PRG-ROM byte size overflow".to_string())?;
    let chr_rom_bytes = chr_banks_8k
        .checked_mul(8192)
        .ok_or_else(|| "CHR-ROM byte size overflow".to_string())?;

    let has_battery = (hdr[6] & 0x02) != 0;
    let has_trainer = (hdr[6] & 0x04) != 0;
    let trainer_bytes: usize = if has_trainer { 512 } else { 0 };

    let mapper: u16 = u16::from((hdr[6] >> 4) & 0x0F)
        | u16::from(hdr[7] & 0xF0)
        | (u16::from(hdr[8] & 0x0F) << 8);
    let submapper: u8 = (hdr[8] >> 4) & 0x0F;

    let prg_ram_bytes = decode_shift_size(hdr[10] & 0x0F)?;
    let prg_nvram_bytes = decode_shift_size((hdr[10] >> 4) & 0x0F)?;
    let chr_ram_bytes = decode_shift_size(hdr[11] & 0x0F)?;
    let chr_nvram_bytes = decode_shift_size((hdr[11] >> 4) & 0x0F)?;

    let region = timing_name(hdr[12]);

    let prg_offset = 16usize
        .checked_add(trainer_bytes)
        .ok_or_else(|| "PRG offset overflow".to_string())?;
    let chr_offset = prg_offset
        .checked_add(prg_rom_bytes)
        .ok_or_else(|| "CHR offset overflow".to_string())?;
    let expected_len = chr_offset
        .checked_add(chr_rom_bytes)
        .ok_or_else(|| "Total ROM length overflow".to_string())?;

    if data.len() != expected_len {
        return Err(format!(
            "{}: file size mismatch: actual {} bytes != header-computed {} bytes (prg={}, chr={}, trainer={})",
            label,
            data.len(),
            expected_len,
            prg_rom_bytes,
            chr_rom_bytes,
            trainer_bytes
        ));
    }

    let prg_slice = &data[prg_offset..chr_offset];
    let chr_slice = &data[chr_offset..expected_len];
    let rom_sha256 = sha256_hex(data);
    let prg_sha256 = sha256_hex(prg_slice);
    let chr_sha256 = if chr_rom_bytes > 0 {
        Some(sha256_hex(chr_slice))
    } else {
        None
    };

    let mut notes = Vec::new();
    let mut sxrom_mirror_ok = None;
    let (mapper_name, supported_profile) = match mapper {
        1 => {
            let mut ok = !has_trainer
                && prg_rom_bytes == 524_288
                && has_battery
                && prg_nvram_bytes == 32_768
                && chr_rom_bytes == 0
                && chr_ram_bytes == 8_192;
            if prg_rom_bytes == 524_288 {
                let b15 = &prg_slice[15 * 16384..16 * 16384];
                let b31 = &prg_slice[31 * 16384..32 * 16384];
                let mirror = b15 == b31;
                sxrom_mirror_ok = Some(mirror);
                if !mirror {
                    return Err(format!(
                        "{}: SXROM fixed-bank mirror mismatch (Bank 15 != Bank 31); unsafe on real MMC1 hardware",
                        label
                    ));
                }
            } else {
                ok = false;
                notes.push("SXROM Tokens4NES profile requires 512 KiB PRG-ROM".to_string());
            }
            if !ok {
                notes.push(
                    "Non-stock Mapper 1 layout (expected 512 KiB PRG, 32 KiB battery PRG-RAM, 8 KiB CHR-RAM, no trainer)".to_string(),
                );
            } else {
                notes.push("Verified SXROM profile: Bank 15 == Bank 31 mirrored fixed bank, NMI-safe MMC1".to_string());
            }
            ("MMC1 (SXROM)".to_string(), ok)
        }
        5 => {
            let ok = !has_trainer
                && prg_rom_bytes == 524_288
                && has_battery
                && prg_nvram_bytes == 32_768
                && chr_rom_bytes == 8_192
                && chr_ram_bytes == 0;
            if ok {
                notes.push("Verified EWROM profile: 512 KiB PRG, 32 KiB battery PRG-RAM, 8 KiB CHR-ROM; physical MMC5 board must be qualified separately".to_string());
            } else {
                notes.push(
                    "Non-stock Mapper 5 layout (expected 512 KiB PRG, 32 KiB battery PRG-RAM, 8 KiB CHR-ROM, no trainer)".to_string(),
                );
            }
            ("MMC5 (EWROM)".to_string(), ok)
        }
        other => {
            notes.push(format!("Unsupported mapper {} (only period SXROM=1 and EWROM=5 are supported)", other));
            (format!("Unknown ({})", other), false)
        }
    };

    let timing_ok = match require_ntsc(hdr) {
        Ok(()) => true,
        Err(reason) => {
            notes.push(reason);
            false
        }
    };
    Ok(Nes2Report {
        schema_version: "1.0",
        path: label.to_string(),
        mapper,
        submapper,
        mapper_name,
        region,
        has_trainer,
        has_battery,
        prg_rom_bytes,
        chr_rom_bytes,
        prg_ram_bytes,
        prg_nvram_bytes,
        chr_ram_bytes,
        chr_nvram_bytes,
        prg_offset,
        chr_offset,
        rom_sha256,
        prg_sha256,
        chr_sha256,
        sxrom_mirror_ok,
        supported_profile: supported_profile && timing_ok,
        notes,
    })
}

fn timing_name(byte: u8) -> &'static str {
    ["NTSC", "PAL", "Multi-region", "Dendy"][usize::from(byte & 3)]
}

/// Inspection can describe other regions. Execution and verification have
/// only one clock. Never infer the timing from a language or a filename.
pub(crate) fn require_ntsc(raw: &[u8]) -> Result<(), String> {
    if raw.len() < 16 || &raw[..4] != b"NES\x1a" {
        return Err("invalid NES header".into());
    }
    match raw[7] & 0x0c {
        8 if raw[12] != 0 => Err(format!(
            "NTSC verification requires NES 2.0 byte 12 = 00, got {:02X} ({})",
            raw[12], timing_name(raw[12])
        )),
        0 if raw[9] & 1 != 0 => Err("PAL iNES image cannot run under NTSC verification".into()),
        0 | 8 => Ok(()),
        _ => Err("unknown NES header format for NTSC verification".into()),
    }
}

pub(crate) fn verify_sxrom_bytes(label: &str, bytes: &[u8]) -> Result<(), String> {
    let report = verify_nes2_bytes(label, bytes)?;
    if report.mapper != 1 || !report.supported_profile {
        return Err(format!("{label} requires the verified SXROM board profile"));
    }
    Ok(())
}

pub fn verify_nes2_file(path: &Path) -> Result<Nes2Report, String> {
    let data = fs::read(path).map_err(|e| format!("failed to read {}: {}", path.display(), e))?;
    verify_nes2_bytes(&path.display().to_string(), &data)
}

#[derive(Debug, Clone)]
pub struct SegmentResidency {
    pub name: String,
    pub start: String,
    pub end: String,
    pub size_bytes: usize,
}

const MAX_LINKER_MAP_BYTES: u64 = 1024 * 1024;

pub fn parse_ld65_map(path: &Path) -> Result<Vec<SegmentResidency>, String> {
    let metadata = fs::metadata(path).map_err(|e| format!("linker map {}: {e}", path.display()))?;
    if !metadata.is_file() || metadata.len() > MAX_LINKER_MAP_BYTES {
        return Err(format!(
            "expected a regular linker map of at most {MAX_LINKER_MAP_BYTES} bytes: {}",
            path.display()
        ));
    }
    let file = fs::File::open(path).map_err(|e| format!("linker map {}: {e}", path.display()))?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err(format!("expected a regular linker map: {}", path.display()));
    }
    let mut text = String::new();
    file.take(MAX_LINKER_MAP_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|e| format!("failed to read linker map {}: {e}", path.display()))?;
    if text.len() as u64 > MAX_LINKER_MAP_BYTES {
        return Err(format!(
            "linker map exceeds {MAX_LINKER_MAP_BYTES} bytes: {}",
            path.display()
        ));
    }
    let mut in_seg = false;
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("Segment list:") {
            in_seg = true;
            continue;
        }
        if in_seg {
            if trimmed.is_empty() && !out.is_empty() {
                break;
            }
            if trimmed.starts_with("Name") || trimmed.starts_with("---") {
                continue;
            }
            let parts: Vec<&str> = trimmed.split_whitespace().take(4).collect();
            if parts.len() >= 4
                && let Ok(sz) = usize::from_str_radix(parts[3], 16)
            {
                out.push(SegmentResidency {
                    name: parts[0].to_string(),
                    start: parts[1].to_string(),
                    end: parts[2].to_string(),
                    size_bytes: sz,
                });
            }
        }
    }
    Ok(out)
}

pub fn extract_raw_payloads(
    rom_path: &Path,
    out_dir: &Path,
    force: bool,
    dry_run: bool,
) -> Result<(Nes2Report, Vec<String>), String> {
    let data = fs::read(rom_path)
        .map_err(|e| format!("failed to read {}: {}", rom_path.display(), e))?;
    let report = verify_nes2_bytes(&rom_path.display().to_string(), &data)?;
    if !report.supported_profile {
        return Err(format!(
            "refusing to extract raw payloads: {} does not match a verified supported SXROM or EWROM profile",
            rom_path.display()
        ));
    }

    let stem = rom_path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "invalid ROM filename".to_string())?;
    let prg_out = out_dir.join(format!("{}.prg.bin", stem));
    let chr_out = out_dir.join(format!("{}.chr.bin", stem));

    let mut outputs = vec![prg_out.display().to_string()];
    if report.chr_rom_bytes > 0 {
        outputs.push(chr_out.display().to_string());
    }

    if !force {
        if prg_out.exists() {
            return Err(format!(
                "refusing to overwrite existing {} (pass --force to overwrite)",
                prg_out.display()
            ));
        }
        if report.chr_rom_bytes > 0 && chr_out.exists() {
            return Err(format!(
                "refusing to overwrite existing {} (pass --force to overwrite)",
                chr_out.display()
            ));
        }
    }

    if !dry_run {
        fs::create_dir_all(out_dir)
            .map_err(|e| format!("failed to create {}: {}", out_dir.display(), e))?;
        let prg_slice = &data[report.prg_offset..report.chr_offset];
        fs::write(&prg_out, prg_slice)
            .map_err(|e| format!("failed to write {}: {}", prg_out.display(), e))?;
        if report.chr_rom_bytes > 0 {
            let chr_slice = &data[report.chr_offset..report.chr_offset + report.chr_rom_bytes];
            fs::write(&chr_out, chr_slice)
                .map_err(|e| format!("failed to write {}: {}", chr_out.display(), e))?;
        }
    }

    Ok((report, outputs))
}

#[cfg(test)]
mod map_bounds_tests {
    use super::*;
    use crate::run_directory::RunDirectory;

    #[test]
    fn map_accepts_its_size_boundary_and_rejects_overflow_and_directories() {
        let scratch = RunDirectory::create(&std::env::temp_dir()).unwrap();
        let map = scratch.0.join("game.map");
        let file = fs::File::create(&map).unwrap();
        file.set_len(MAX_LINKER_MAP_BYTES).unwrap();
        assert!(parse_ld65_map(&map).unwrap().is_empty());
        file.set_len(MAX_LINKER_MAP_BYTES + 1).unwrap();
        assert!(parse_ld65_map(&map).unwrap_err().contains("at most"));
        assert!(parse_ld65_map(&scratch.0).unwrap_err().contains("regular"));
    }
}
