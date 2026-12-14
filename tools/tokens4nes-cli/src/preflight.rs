//! Offline Read-Only Rust ROM Preflight (`tokens4nes-cli rom-check`, Issue #29).
//!
//! Catches concrete homebrew cartridge mistakes that a green build and valid NES 2.0
//! header can miss (such as a misplaced MMC5 Mode 3 cold-boot RESET vector outside
//! $E000-$FFFF, an SXROM RESET/NMI vector pointing into switchable $8000-$BFFF or RAM,
//! or a linker map with overlapping save/KV/working RAM), with exact bank/address/segment
//! evidence and an actionable next step.
//!
//! Scope & safety boundaries:
//!   - Strictly read-only, offline, zero network, zero device writes, zero unknown ROM execution.
//!   - Bounds file size (<= 4 MiB) before reading untrusted inputs.
//!   - Distinguishes invalid vs unsupported vs not_checked (never gives a clean bill when
//!     map or manifest evidence is absent).
//!   - Binary-only inspection never claims assembly-wide verification or performs blind
//!     opcode grepping over weight/table data.

use crate::nes2::{parse_ld65_map, sha256_hex, verify_nes2_bytes, SegmentResidency};
use std::fs;
use std::path::Path;

const MAX_ROM_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleStatus {
    Pass,
    Fail,
    NotChecked,
}

impl RuleStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            RuleStatus::Pass => "pass",
            RuleStatus::Fail => "fail",
            RuleStatus::NotChecked => "not_checked",
        }
    }
}

#[derive(Clone, Debug)]
pub struct PreflightFinding {
    pub rule_id: &'static str,
    pub status: RuleStatus,
    pub scope: String,
    pub message: String,
    pub next_step: String,
}

#[derive(Clone, Debug)]
pub struct PreflightReport {
    pub rom_path: String,
    pub rom_sha256: String,
    pub mapper: u16,
    pub mapper_name: String,
    pub passed: bool,
    pub findings: Vec<PreflightFinding>,
}

fn read_u16_le(buf: &[u8], off: usize) -> u16 {
    (buf[off] as u16) | ((buf[off + 1] as u16) << 8)
}

fn json_esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(c),
        }
    }
    out
}

pub fn run_preflight(
    rom_path: &Path,
    map_path: Option<&Path>,
    manifest_path: Option<&Path>,
) -> Result<PreflightReport, String> {
    let meta = fs::metadata(rom_path)
        .map_err(|e| format!("cannot stat ROM {}: {}", rom_path.display(), e))?;
    if meta.len() > MAX_ROM_BYTES {
        return Err(format!(
            "PF01_SIZE_BOUND: ROM {} is {} bytes (exceeds {} byte offline safety bound)",
            rom_path.display(),
            meta.len(),
            MAX_ROM_BYTES
        ));
    }

    let raw = fs::read(rom_path)
        .map_err(|e| format!("failed to read ROM {}: {}", rom_path.display(), e))?;
    if raw.len() as u64 > MAX_ROM_BYTES {
        return Err(format!("PF01_SIZE_BOUND: ROM {} grew while it was read", rom_path.display()));
    }
    let rom_sha256 = sha256_hex(&raw);

    let mut findings = Vec::new();
    let inspect = match verify_nes2_bytes(&rom_path.display().to_string(), &raw) {
        Ok(rep) => {
            if let Err(message) = crate::nes2::require_ntsc(&raw) {
                findings.push(PreflightFinding {
                    rule_id: "PF01_HEADER_PROFILE",
                    status: RuleStatus::Fail,
                    scope: format!("NES 2.0 timing ({})", rep.region),
                    message,
                    next_step: "Use a core qualified for the image timing".into(),
                });
            } else if rep.supported_profile {
                findings.push(PreflightFinding {
                    rule_id: "PF01_HEADER_PROFILE",
                    status: RuleStatus::Pass,
                    scope: format!("NES 2.0 header ({})", rep.mapper_name),
                    message: format!(
                        "Valid NES 2.0 container: {} KiB PRG, {} KiB CHR-ROM, {} KiB CHR-RAM, {} KiB PRG-NVRAM",
                        rep.prg_rom_bytes / 1024,
                        rep.chr_rom_bytes / 1024,
                        rep.chr_ram_bytes / 1024,
                        rep.prg_nvram_bytes / 1024
                    ),
                    next_step: "none".to_string(),
                });
            } else {
                findings.push(PreflightFinding {
                    rule_id: "PF01_HEADER_PROFILE",
                    status: RuleStatus::NotChecked,
                    scope: format!("Mapper {} ({})", rep.mapper, rep.mapper_name),
                    message: "Valid NES 2.0 header, but mapper/board profile is outside verified SXROM/EWROM targets".to_string(),
                    next_step: "Verify board-specific reset vectors and RAM wiring manually before flashing".to_string(),
                });
            }
            Some(rep)
        }
        Err(e) => {
            findings.push(PreflightFinding {
                rule_id: "PF01_HEADER_PROFILE",
                status: RuleStatus::Fail,
                scope: "NES 2.0 header".to_string(),
                message: e.clone(),
                next_step: "Fix NES 2.0 header fields in src/rom_*.s and rebuild via `tokens4nes-cli build`".to_string(),
            });
            return Ok(PreflightReport {
                rom_path: rom_path.display().to_string(),
                rom_sha256,
                mapper: 0,
                mapper_name: "invalid".to_string(),
                passed: false,
                findings,
            });
        }
    };

    let rep = inspect.as_ref().unwrap();
    let prg = &raw[rep.prg_offset..rep.chr_offset];

    // PF02: Mapped cold-boot vector residency (catches Mode 3 MMC5 boot bugs and bad SXROM fixed vectors!)
    if rep.mapper == 1 && rep.prg_rom_bytes == 512 * 1024 {
        let b15 = &prg[15 * 16384..16 * 16384];
        let b31 = &prg[31 * 16384..32 * 16384];
        let nmi15 = read_u16_le(b15, 0x3FFA);
        let rst15 = read_u16_le(b15, 0x3FFC);
        let irq15 = read_u16_le(b15, 0x3FFE);
        let rst31 = read_u16_le(b31, 0x3FFC);
        if b15 != b31 {
            findings.push(PreflightFinding {
                rule_id: "PF02_BOOT_VECTORS",
                status: RuleStatus::Fail,
                scope: "SXROM PRG Bank 15 vs Bank 31 ($C000-$FFFF)".to_string(),
                message: format!(
                    "SXROM fixed banks 15 and 31 are not mirrored (RST15=${:04X}, RST31=${:04X})",
                    rst15, rst31
                ),
                next_step: "Ensure FIXED_A (Bank 15) and FIXED_B (Bank 31) assemble identical fixed-bank code/vectors".to_string(),
            });
        } else if rst15 < 0xC000 || nmi15 < 0xC000 || irq15 < 0xC000 {
            findings.push(PreflightFinding {
                rule_id: "PF02_BOOT_VECTORS",
                status: RuleStatus::Fail,
                scope: "SXROM Bank 15/31 vectors ($FFFA-$FFFF)".to_string(),
                message: format!(
                    "SXROM boot/interrupt vector points outside fixed bank $C000-$FFFF: NMI=${:04X} RESET=${:04X} IRQ=${:04X}",
                    nmi15, rst15, irq15
                ),
                next_step: "Place reset_handler, nmi_handler, and irq_handler inside fixed bank $C000-$FFFF (cfg/sxrom.cfg)".to_string(),
            });
        } else {
            findings.push(PreflightFinding {
                rule_id: "PF02_BOOT_VECTORS",
                status: RuleStatus::Pass,
                scope: "SXROM Bank 15 & 31 ($FFFA-$FFFF)".to_string(),
                message: format!(
                    "Mirrored SXROM fixed banks verified: NMI=${:04X} RESET=${:04X} IRQ=${:04X} (all in $C000-$FFFF)",
                    nmi15, rst15, irq15
                ),
                next_step: "none".to_string(),
            });
        }
    } else if rep.mapper == 5 && rep.prg_rom_bytes == 512 * 1024 {
        let last = &prg[31 * 16384..32 * 16384];
        let nmi = read_u16_le(last, 0x3FFA);
        let rst = read_u16_le(last, 0x3FFC);
        let irq = read_u16_le(last, 0x3FFE);
        if rst < 0xE000 {
            findings.push(PreflightFinding {
                rule_id: "PF02_BOOT_VECTORS",
                status: RuleStatus::Fail,
                scope: "MMC5 Mode 3 power-on bank ($E000-$FFFF)".to_string(),
                message: format!(
                    "MMC5 RESET=${:04X} is below $E000! Real MMC5 silicon powers on in 8 KiB PRG Mode 3 ($E000-$FFFF ROM only; $C000-$DFFF maps PRG-RAM)",
                    rst
                ),
                next_step: "Route VECTORS RESET to a BOOT_E000 stub in $E000-$FFFF that writes $5100=$01 before jumping to reset_handler (see cfg/mmc5.cfg)".to_string(),
            });
        } else if nmi < 0xC000 || irq < 0xC000 {
            findings.push(PreflightFinding {
                rule_id: "PF02_BOOT_VECTORS",
                status: RuleStatus::Fail,
                scope: "MMC5 fixed bank vectors ($FFFA-$FFFF)".to_string(),
                message: format!(
                    "MMC5 NMI=${:04X} or IRQ=${:04X} points outside fixed bank $C000-$FFFF",
                    nmi, irq
                ),
                next_step: "Place nmi_handler and irq_handler inside fixed bank $C000-$FFFF".to_string(),
            });
        } else {
            findings.push(PreflightFinding {
                rule_id: "PF02_BOOT_VECTORS",
                status: RuleStatus::Pass,
                scope: "MMC5 Mode 3 boot window ($E000-$FFFF)".to_string(),
                message: format!(
                    "MMC5 Mode 3 power-on vector verified: RESET=${:04X} in $E000-$FFFF, NMI=${:04X}, IRQ=${:04X}",
                    rst, nmi, irq
                ),
                next_step: "none".to_string(),
            });
        }
    } else {
        findings.push(PreflightFinding {
            rule_id: "PF02_BOOT_VECTORS",
            status: RuleStatus::NotChecked,
            scope: format!("Mapper {}", rep.mapper),
            message: "Boot vector residency rules are defined only for 512 KiB SXROM (Mapper 1) and EWROM/MMC5 (Mapper 5)".to_string(),
            next_step: "Inspect mapper power-on bank layout manually".to_string(),
        });
    }

    // PF03: Linker map segment residency & overlap check (explicitly not_checked when map missing!)
    if let Some(mp) = map_path {
        let segs: Vec<SegmentResidency> = parse_ld65_map(mp)?;
        let mut vec_ok = false;
        let mut overlap_err: Option<String> = None;
        let mut fixed_summary = Vec::new();
        for s in &segs {
            let st = u32::from_str_radix(&s.start, 16).unwrap_or(0);
            let en = u32::from_str_radix(&s.end, 16).unwrap_or(0);
            if s.name.contains("VEC") && st == 0xFFFA && en == 0xFFFF {
                vec_ok = true;
            }
            if s.name.starts_with("FIXED") || s.name.starts_with("BOOT") {
                fixed_summary.push(format!("{}=${}..${} ({}B)", s.name, s.start, s.end, s.size_bytes));
                if en >= 0xFFFA && !s.name.contains("VEC") && !s.name.starts_with("BOOT") {
                    overlap_err = Some(format!(
                        "Segment {} (${}..${}) encroaches on hardware vector table $FFFA-$FFFF",
                        s.name, s.start, s.end
                    ));
                }
            }
            // Check if any declared SRAM/SAVE segment overlaps KV bank 0 ($7000-$7FFF)
            if (s.name.contains("SAVE") || s.name.contains("SRAM")) && en >= 0x7000 && st < 0x8000 {
                overlap_err = Some(format!(
                    "Save segment {} (${}..${}) overlaps PRG-RAM Bank 0 KV region ($7000-$7FFF)",
                    s.name, s.start, s.end
                ));
            }
        }
        if let Some(err) = overlap_err {
            findings.push(PreflightFinding {
                rule_id: "PF03_MAP_RESIDENCY",
                status: RuleStatus::Fail,
                scope: format!("ld65 map {}", mp.display()),
                message: err,
                next_step: "Adjust linker segment bounds in cfg/*.cfg so save RAM stays in $6F80-$6FFF and fixed code ends before $FFFA".to_string(),
            });
        } else if !vec_ok {
            findings.push(PreflightFinding {
                rule_id: "PF03_MAP_RESIDENCY",
                status: RuleStatus::Fail,
                scope: format!("ld65 map {}", mp.display()),
                message: "No VECTORS segment mapped at exact hardware address $FFFA..$FFFF in ld65 map".to_string(),
                next_step: "Verify VEC/VECTORS segment placement at $FFFA..$FFFF in linker config".to_string(),
            });
        } else {
            findings.push(PreflightFinding {
                rule_id: "PF03_MAP_RESIDENCY",
                status: RuleStatus::Pass,
                scope: format!("ld65 map {}", mp.display()),
                message: format!("Map segments clean (VECTORS=$FFFA..$FFFF): {}", fixed_summary.join(", ")),
                next_step: "none".to_string(),
            });
        }
    } else {
        findings.push(PreflightFinding {
            rule_id: "PF03_MAP_RESIDENCY",
            status: RuleStatus::NotChecked,
            scope: "ld65 linker map".to_string(),
            message: "No --map file supplied; segment residency, ZP/stack/save overlap not checked".to_string(),
            next_step: "Re-run with `--map <build/target.map>` for full segment residency verification".to_string(),
        });
    }

    // PF04: Manifest table digest check (explicitly not_checked when manifest missing!)
    if let Some(man_p) = manifest_path {
        let raw_m = fs::read_to_string(man_p)
            .map_err(|e| format!("failed to read manifest {}: {}", man_p.display(), e))?;
        let mut checked_banks = 0usize;
        let mut mismatch: Option<String> = None;
        for line in raw_m.lines() {
            let t = line.trim();
            if let Some((k, expected_hex)) = t.split_once('=') {
                let k = k.trim();
                let expected_hex = expected_hex.trim();
                if let Some(num_s) = k.strip_prefix("bank_")
                    && let Ok(b_idx) = num_s.parse::<usize>()
                {
                    if !(expected_hex.len() == 64 && expected_hex.bytes().all(|b| b.is_ascii_hexdigit())) {
                        mismatch = Some(format!("PRG bank {b_idx} manifest digest is not 64 hex digits"));
                        break;
                    }
                    if b_idx < prg.len() / 16384 {
                        let bank_slice = &prg[b_idx * 16384..(b_idx + 1) * 16384];
                        let got = sha256_hex(bank_slice);
                        checked_banks += 1;
                        if got != expected_hex {
                            mismatch = Some(format!(
                                "PRG bank {:02} SHA-256 mismatch: ROM={} != manifest={}",
                                b_idx, &got[..16], &expected_hex[..16.min(expected_hex.len())]
                            ));
                            break;
                        }
                    }
                }
            }
        }
        if let Some(err) = mismatch {
            findings.push(PreflightFinding {
                rule_id: "PF04_MANIFEST_DIGEST",
                status: RuleStatus::Fail,
                scope: format!("manifest {}", man_p.display()),
                message: err,
                next_step: "Rebuild ROM with matching converted tables (`tokens4nes-cli build`)".to_string(),
            });
        } else if checked_banks > 0 {
            findings.push(PreflightFinding {
                rule_id: "PF04_MANIFEST_DIGEST",
                status: RuleStatus::Pass,
                scope: format!("manifest {} ({} banks)", man_p.display(), checked_banks),
                message: format!("All {} embedded PRG table banks match expected manifest SHA-256 digests", checked_banks),
                next_step: "none".to_string(),
            });
        } else {
            findings.push(PreflightFinding {
                rule_id: "PF04_MANIFEST_DIGEST",
                status: RuleStatus::NotChecked,
                scope: format!("manifest {}", man_p.display()),
                message: "Manifest had no bank_XX=<sha256> entries to compare".to_string(),
                next_step: "Supply tables/manifest.txt generated by `tokens4nes-cli convert`".to_string(),
            });
        }
    } else {
        findings.push(PreflightFinding {
            rule_id: "PF04_MANIFEST_DIGEST",
            status: RuleStatus::NotChecked,
            scope: "table manifest".to_string(),
            message: "No --manifest file supplied; embedded model/table bank digests not checked".to_string(),
            next_step: "Re-run with `--manifest tables/manifest.txt` to verify table bank provenance".to_string(),
        });
    }

    // PF05: Explicit scope honesty note (binary-only never claims assembly-wide safety)
    findings.push(PreflightFinding {
        rule_id: "PF05_SCOPE_BOUNDARY",
        status: RuleStatus::NotChecked,
        scope: "binary-only static boundary".to_string(),
        message: "Binary preflight does not perform blind opcode grepping over weights/tiles and does not execute untrusted ROMs; runtime NMI/save/parity proofs require separate audit and replay runs".to_string(),
        next_step: "Run `tokens4nes-cli audit` and emulator replay (`verify`/`mesen-verify`) for behavioral proof".to_string(),
    });

    let passed = !findings.iter().any(|f| f.status == RuleStatus::Fail);
    Ok(PreflightReport {
        rom_path: rom_path.display().to_string(),
        rom_sha256,
        mapper: rep.mapper,
        mapper_name: rep.mapper_name.clone(),
        passed,
        findings,
    })
}

pub fn print_preflight_report(rep: &PreflightReport, json: bool) {
    if json {
        let items: Vec<String> = rep
            .findings
            .iter()
            .map(|f| {
                format!(
                    "{{\"rule_id\":\"{}\",\"status\":\"{}\",\"scope\":\"{}\",\"message\":\"{}\",\"next_step\":\"{}\"}}",
                    f.rule_id,
                    f.status.as_str(),
                    json_esc(&f.scope),
                    json_esc(&f.message),
                    json_esc(&f.next_step)
                )
            })
            .collect();
        println!(
            "{{\"schema_version\":\"1.0\",\"command\":\"rom-check\",\"status\":\"{}\",\"rom_path\":\"{}\",\"rom_sha256\":\"{}\",\"mapper\":{},\"mapper_name\":\"{}\",\"findings\":[{}]}}",
            if rep.passed { "pass" } else { "fail" },
            json_esc(&rep.rom_path),
            rep.rom_sha256,
            rep.mapper,
            json_esc(&rep.mapper_name),
            items.join(",")
        );
    } else {
        println!(
            "ROM Preflight ({}): {} [Mapper {} {}]",
            if rep.passed { "PASS" } else { "FAIL" },
            rep.rom_path,
            rep.mapper,
            rep.mapper_name
        );
        println!("  ROM SHA-256 : {}", rep.rom_sha256);
        for f in &rep.findings {
            let tag = match f.status {
                RuleStatus::Pass => "PASS",
                RuleStatus::Fail => "FAIL",
                RuleStatus::NotChecked => "NOT_CHECKED",
            };
            println!("  [{:<11}] {} ({}): {}", tag, f.rule_id, f.scope, f.message);
            if f.status == RuleStatus::Fail {
                println!("                Fix: {}", f.next_step);
            }
        }
    }
}
