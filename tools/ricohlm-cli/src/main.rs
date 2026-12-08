//! ricohlm-cli: Human-first, offline, Python-free Rust developer CLI (Issue #15).
//!
//! Verbs:
//!   doctor    Read-only environment & toolchain check (ca65, ld65, sim65, local files)
//!   inspect   Strict NES 2.0 header, mapper, mirror, SHA-256, and linker-map report
//!   pack      Extract raw PRG/CHR chip payloads for verified supported profiles only
//!   convert   Offline pure-Rust stories260K.bin + tok512.bin converter (byte-exact)
//!   build     One-command Python-free build (convert -> ca65 -> ld65 -> inspect)

mod convert;
mod nes2;

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

fn print_help() {
    println!(
        "ricohlm-cli 0.2.0 - offline Rust developer utility for ricohlm (6502 NES transformer)

USAGE:
  ricohlm-cli <VERB> [OPTIONS]

VERBS:
  doctor   [--model <path>] [--tokenizer <path>] [--json]
           Check required host tools (ca65, ld65, sim65) without modifying anything.

  inspect  <rom.nes> [--map <file.map>] [--json]
           Validate NES 2.0 header, mapper profile, SXROM Bank 15/31 mirror,
           and print exact whole-ROM / PRG / CHR SHA-256 hashes.

  pack     <rom.nes> --out-dir <dir> [--force] [--dry-run] [--json]
           Extract raw PRG/CHR chip payloads for verified supported profiles only.
           Never writes to hardware; refuses overwrite unless --force is passed.

  convert  --model <stories260K.bin> --tokenizer <tok512.bin> --out-dir <dir>
           [--allow-custom-hashes] [--dry-run] [--json]
           Convert local checkpoint & tokenizer into exact 16 KiB PRG-ROM banks
           and LUTs (byte-for-byte identical to the Python oracle, zero Python needed).

  build    --target <TARGET> --model <path> --tokenizer <path> [--out-dir <dir>]
           [--tables-dir <dir>] [--repo-root <dir>] [--dry-run] [--force] [--json]
           Offline Python-free build: convert -> ca65 -> ld65 -> inspect.
           Targets: stock-sxrom | stock-mmc5 | midnight-sxrom | midnight-mmc5 |
                    midnight-ja | notice-board

EXAMPLES:
  ricohlm-cli doctor
  ricohlm-cli build --target midnight-sxrom --model models/stories260K.bin --tokenizer models/tok512.bin
  ricohlm-cli inspect build/midnight_signal_sxrom.nes --map build/midnight_signal_sxrom.map --json"
    );
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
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

fn tool_version(bin: &str) -> Option<String> {
    let out = Command::new(bin).arg("--version").output().ok()?;
    let combined = if !out.stdout.is_empty() {
        String::from_utf8_lossy(&out.stdout).to_string()
    } else {
        String::from_utf8_lossy(&out.stderr).to_string()
    };
    combined.lines().next().map(|l| l.trim().to_string())
}

fn cmd_doctor(args: &[String]) -> Result<(), String> {
    let mut json = false;
    let mut model: Option<PathBuf> = None;
    let mut tok: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => json = true,
            "--model" if i + 1 < args.len() => {
                model = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--tokenizer" if i + 1 < args.len() => {
                tok = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            other => return Err(format!("unknown flag for doctor: {}", other)),
        }
        i += 1;
    }

    let ca65 = tool_version("ca65");
    let ld65 = tool_version("ld65");
    let sim65 = tool_version("sim65");
    let tools_ok = ca65.is_some() && ld65.is_some() && sim65.is_some();

    let model_ok = model.as_ref().map(|p| p.exists());
    let tok_ok = tok.as_ref().map(|p| p.exists());
    let all_ok = tools_ok && model_ok.unwrap_or(true) && tok_ok.unwrap_or(true);

    if json {
        println!(
            "{{\"schema_version\":\"1.0\",\"command\":\"doctor\",\"status\":\"{}\",\"ca65\":{},\"ld65\":{},\"sim65\":{}}}",
            if all_ok { "pass" } else { "fail" },
            ca65.as_ref().map(|s| format!("\"{}\"", json_escape(s))).unwrap_or_else(|| "null".to_string()),
            ld65.as_ref().map(|s| format!("\"{}\"", json_escape(s))).unwrap_or_else(|| "null".to_string()),
            sim65.as_ref().map(|s| format!("\"{}\"", json_escape(s))).unwrap_or_else(|| "null".to_string()),
        );
    } else {
        println!("ricohlm doctor (read-only):");
        println!("  ca65  : {}", ca65.as_deref().unwrap_or("MISSING (install pinned cc65 toolchain)"));
        println!("  ld65  : {}", ld65.as_deref().unwrap_or("MISSING (install pinned cc65 toolchain)"));
        println!("  sim65 : {}", sim65.as_deref().unwrap_or("MISSING (install pinned cc65 toolchain)"));
        if let Some(p) = &model {
            println!("  model : {} ({})", p.display(), if p.exists() { "found" } else { "MISSING" });
        }
        if let Some(p) = &tok {
            println!("  tok   : {} ({})", p.display(), if p.exists() { "found" } else { "MISSING" });
        }
        println!("Status: {}", if all_ok { "PASS" } else { "FAIL" });
    }

    if !all_ok {
        return Err("one or more required tools or inputs are missing".to_string());
    }
    Ok(())
}

fn cmd_inspect(args: &[String]) -> Result<(), String> {
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        print_help();
        return Ok(());
    }
    let rom = PathBuf::from(&args[0]);
    let mut map_path: Option<PathBuf> = None;
    let mut json = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => json = true,
            "--map" if i + 1 < args.len() => {
                map_path = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            other => return Err(format!("unknown flag for inspect: {}", other)),
        }
        i += 1;
    }

    let rep = nes2::verify_nes2_file(&rom)?;
    let segs = match &map_path {
        Some(mp) => Some(nes2::parse_ld65_map(mp)?),
        None => None,
    };

    if json {
        let chr_sha = rep
            .chr_sha256
            .as_ref()
            .map(|s| format!("\"{}\"", s))
            .unwrap_or_else(|| "null".to_string());
        let mir = rep
            .sxrom_mirror_ok
            .map(|b| b.to_string())
            .unwrap_or_else(|| "null".to_string());
        println!(
            "{{\"schema_version\":\"{}\",\"command\":\"inspect\",\"status\":\"{}\",\"mapper\":{},\"mapper_name\":\"{}\",\"region\":\"{}\",\"prg_rom_bytes\":{},\"chr_rom_bytes\":{},\"prg_nvram_bytes\":{},\"chr_ram_bytes\":{},\"has_trainer\":{},\"sxrom_mirror_ok\":{},\"supported_profile\":{},\"rom_sha256\":\"{}\",\"prg_sha256\":\"{}\",\"chr_sha256\":{}}}",
            rep.schema_version,
            if rep.supported_profile { "pass" } else { "fail" },
            rep.mapper,
            json_escape(&rep.mapper_name),
            rep.region,
            rep.prg_rom_bytes,
            rep.chr_rom_bytes,
            rep.prg_nvram_bytes,
            rep.chr_ram_bytes,
            rep.has_trainer,
            mir,
            rep.supported_profile,
            rep.rom_sha256,
            rep.prg_sha256,
            chr_sha
        );
    } else {
        println!("NES 2.0 Inspect: {}", rep.path);
        println!("  Mapper      : {} ({}, submapper {})", rep.mapper, rep.mapper_name, rep.submapper);
        println!("  Region      : {}", rep.region);
        println!(
            "  PRG / CHR   : {} KiB PRG-ROM, {} KiB CHR-ROM, {} KiB CHR-RAM",
            rep.prg_rom_bytes / 1024,
            rep.chr_rom_bytes / 1024,
            rep.chr_ram_bytes / 1024
        );
        println!(
            "  PRG-RAM     : {} KiB NVRAM (battery={}), {} KiB volatile RAM",
            rep.prg_nvram_bytes / 1024,
            rep.has_battery,
            rep.prg_ram_bytes / 1024
        );
        println!("  ROM SHA-256 : {}", rep.rom_sha256);
        println!("  PRG SHA-256 : {}", rep.prg_sha256);
        if let Some(c) = &rep.chr_sha256 {
            println!("  CHR SHA-256 : {}", c);
        }
        for n in &rep.notes {
            println!("  Note        : {}", n);
        }
        if let Some(segs) = segs {
            println!("  Linker residency:");
            for s in segs {
                if s.name.starts_with("FIXED") || s.name.starts_with("BOOT") || s.name == "CHRROM" {
                    println!("    {:<10} ${}..${} ({} bytes)", s.name, s.start, s.end, s.size_bytes);
                }
            }
        }
    }

    if !rep.supported_profile {
        return Err("ROM does not match a verified supported ricohlm hardware profile".to_string());
    }
    Ok(())
}

fn cmd_pack(args: &[String]) -> Result<(), String> {
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        print_help();
        return Ok(());
    }
    let rom = PathBuf::from(&args[0]);
    let mut out_dir: Option<PathBuf> = None;
    let mut force = false;
    let mut dry_run = false;
    let mut json = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--out-dir" | "--out" if i + 1 < args.len() => {
                out_dir = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--force" => force = true,
            "--dry-run" => dry_run = true,
            "--json" => json = true,
            other => return Err(format!("unknown flag for pack: {}", other)),
        }
        i += 1;
    }
    let out_dir = out_dir.ok_or_else(|| "pack requires --out-dir <dir>".to_string())?;
    let (rep, outputs) = nes2::extract_raw_payloads(&rom, &out_dir, force, dry_run)?;
    if json {
        println!(
            "{{\"schema_version\":\"1.0\",\"command\":\"pack\",\"status\":\"pass\",\"dry_run\":{},\"prg_sha256\":\"{}\",\"outputs\":[{}]}}",
            dry_run,
            rep.prg_sha256,
            outputs
                .iter()
                .map(|o| format!("\"{}\"", json_escape(o)))
                .collect::<Vec<_>>()
                .join(",")
        );
    } else {
        println!(
            "{} raw payloads for {} ({}):",
            if dry_run { "Planned" } else { "Extracted" },
            rep.path,
            rep.mapper_name
        );
        for o in &outputs {
            println!("  -> {}", o);
        }
        println!("  PRG SHA-256: {}", rep.prg_sha256);
    }
    Ok(())
}

fn cmd_convert(args: &[String]) -> Result<(), String> {
    let mut model: Option<PathBuf> = None;
    let mut tok: Option<PathBuf> = None;
    let mut out_dir = PathBuf::from("tables");
    let mut allow_custom = false;
    let mut dry_run = false;
    let mut json = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--model" if i + 1 < args.len() => {
                model = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--tokenizer" if i + 1 < args.len() => {
                tok = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--out-dir" | "--out" if i + 1 < args.len() => {
                out_dir = PathBuf::from(&args[i + 1]);
                i += 1;
            }
            "--allow-custom-hashes" => allow_custom = true,
            "--dry-run" => dry_run = true,
            "--json" => json = true,
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            other => return Err(format!("unknown flag for convert: {}", other)),
        }
        i += 1;
    }
    let model = model.ok_or_else(|| "convert requires --model <stories260K.bin>".to_string())?;
    let tok = tok.ok_or_else(|| "convert requires --tokenizer <tok512.bin>".to_string())?;
    let s = convert::convert_stock_checkpoint(&model, &tok, &out_dir, allow_custom, dry_run)?;
    if json {
        println!(
            "{{\"schema_version\":\"1.0\",\"command\":\"convert\",\"status\":\"pass\",\"dry_run\":{},\"banks\":{},\"model_sha256\":\"{}\",\"tokenizer_sha256\":\"{}\",\"master_crc16\":\"0x{:04X}\",\"bank19_crc16\":\"0x{:04X}\",\"bank20_crc16\":\"0x{:04X}\",\"frob_rel_error_mean\":{:.6},\"frob_rel_error_max\":{:.6}}}",
            dry_run, s.bank_count, s.model_sha256, s.tok_sha256, s.master_crc16, s.bank19_crc16, s.bank20_crc16, s.frob_mean, s.frob_max
        );
    } else {
        println!(
            "Converted {} banks (master CRC-16=0x{:04X}, bank19=0x{:04X}, bank20=0x{:04X}, frob mean={:.3}%){}",
            s.bank_count,
            s.master_crc16,
            s.bank19_crc16,
            s.bank20_crc16,
            s.frob_mean * 100.0,
            if dry_run { " [dry-run]" } else { "" }
        );
        println!("  model SHA-256     : {}", s.model_sha256);
        println!("  tokenizer SHA-256 : {}", s.tok_sha256);
    }
    Ok(())
}

fn target_spec(target: &str) -> Result<(&'static str, &'static str, &'static str), String> {
    match target {
        "stock-sxrom" => Ok(("src/rom_sxrom.s", "cfg/sxrom.cfg", "ricohlm_sxrom.nes")),
        "stock-mmc5" => Ok(("src/rom_mmc5.s", "cfg/mmc5.cfg", "ricohlm_mmc5.nes")),
        "midnight-sxrom" => Ok(("src/rom_midnight_sxrom.s", "cfg/sxrom.cfg", "midnight_signal_sxrom.nes")),
        "midnight-mmc5" => Ok(("src/rom_midnight_mmc5.s", "cfg/mmc5.cfg", "midnight_signal_mmc5.nes")),
        "midnight-ja" => Ok(("src/rom_midnight_ja_sxrom.s", "cfg/sxrom.cfg", "midnight_signal_ja_sxrom.nes")),
        "notice-board" => Ok(("examples/notice_board/rom_notice_sxrom.s", "cfg/sxrom.cfg", "notice_board_sxrom.nes")),
        "museum" => Ok(("examples/museum/rom_museum_sxrom.s", "cfg/sxrom.cfg", "museum_sxrom.nes")),
        "comet-dispatch" => Ok(("examples/comet_dispatch/rom_comet_sxrom.s", "cfg/sxrom.cfg", "comet_dispatch_sxrom.nes")),
        other => Err(format!(
            "unknown build target '{}'; expected stock-sxrom | stock-mmc5 | midnight-sxrom | midnight-mmc5 | midnight-ja | notice-board | museum | comet-dispatch",
            other
        )),
    }
}

fn cmd_build(args: &[String]) -> Result<(), String> {
    let mut target = "midnight-sxrom".to_string();
    let mut model: Option<PathBuf> = None;
    let mut tok: Option<PathBuf> = None;
    let mut out_dir = PathBuf::from("build");
    let mut repo_root = env::current_dir().map_err(|e| format!("cwd error: {}", e))?;
    let mut dry_run = false;
    let mut force = false;
    let mut json = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--target" if i + 1 < args.len() => {
                target = args[i + 1].clone();
                i += 1;
            }
            "--model" if i + 1 < args.len() => {
                model = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--tokenizer" if i + 1 < args.len() => {
                tok = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--out-dir" | "--out" if i + 1 < args.len() => {
                out_dir = PathBuf::from(&args[i + 1]);
                i += 1;
            }
            "--repo-root" if i + 1 < args.len() => {
                repo_root = PathBuf::from(&args[i + 1]);
                i += 1;
            }
            "--dry-run" => dry_run = true,
            "--force" => force = true,
            "--json" => json = true,
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            other => return Err(format!("unknown flag for build: {}", other)),
        }
        i += 1;
    }

    let model = model.ok_or_else(|| "build requires explicit local --model <stories260K.bin>".to_string())?;
    let tok = tok.ok_or_else(|| "build requires explicit local --tokenizer <tok512.bin>".to_string())?;
    let (src_rel, cfg_rel, rom_name) = target_spec(&target)?;
    let abs_out_dir = if out_dir.is_absolute() {
        out_dir.clone()
    } else {
        env::current_dir()
            .map_err(|e| format!("cwd error: {}", e))?
            .join(&out_dir)
    };
    let out_rom = abs_out_dir.join(rom_name);
    let out_obj = abs_out_dir.join(format!("{}.o", target));
    let out_map = abs_out_dir.join(format!("{}.map", target));
    let tables_dir = repo_root.join("tables");

    if !force && !dry_run && out_rom.exists() {
        return Err(format!(
            "refusing to overwrite existing {} (pass --force to overwrite)",
            out_rom.display()
        ));
    }

    let conv = convert::convert_stock_checkpoint(&model, &tok, &tables_dir, false, dry_run)?;
    if dry_run {
        if json {
            println!(
                "{{\"schema_version\":\"1.0\",\"command\":\"build\",\"status\":\"pass\",\"dry_run\":true,\"target\":\"{}\",\"out_rom\":\"{}\",\"master_crc16\":\"0x{:04X}\"}}",
                target,
                json_escape(&out_rom.display().to_string()),
                conv.master_crc16
            );
        } else {
            println!("Build plan (dry-run): target={} -> {}", target, out_rom.display());
            println!("  1. Rust convert -> {} (master CRC-16=0x{:04X})", tables_dir.display(), conv.master_crc16);
            println!("  2. ca65 {} -> {}", src_rel, out_obj.display());
            println!("  3. ld65 {} -> {}", cfg_rel, out_rom.display());
            println!("  4. Rust NES 2.0 inspect & mirror verification");
        }
        return Ok(());
    }

    fs::create_dir_all(&out_dir)
        .map_err(|e| format!("failed to create {}: {}", out_dir.display(), e))?;

    let st_ca = Command::new("ca65")
        .current_dir(&repo_root)
        .arg("-t")
        .arg("none")
        .arg("-I")
        .arg(&repo_root)
        .arg(repo_root.join(src_rel))
        .arg("-o")
        .arg(&out_obj)
        .status()
        .map_err(|e| format!("failed to invoke ca65: {} (run `ricohlm-cli doctor`)", e))?;
    if !st_ca.success() {
        return Err("ca65 assembly failed".to_string());
    }

    let st_ld = Command::new("ld65")
        .current_dir(&repo_root)
        .arg("-C")
        .arg(repo_root.join(cfg_rel))
        .arg(&out_obj)
        .arg("-o")
        .arg(&out_rom)
        .arg("-m")
        .arg(&out_map)
        .status()
        .map_err(|e| format!("failed to invoke ld65: {}", e))?;
    if !st_ld.success() {
        return Err("ld65 linking failed".to_string());
    }

    let rep = nes2::verify_nes2_file(&out_rom)?;
    if json {
        println!(
            "{{\"schema_version\":\"1.0\",\"command\":\"build\",\"status\":\"pass\",\"target\":\"{}\",\"out_rom\":\"{}\",\"rom_sha256\":\"{}\",\"prg_sha256\":\"{}\",\"master_crc16\":\"0x{:04X}\"}}",
            target,
            json_escape(&out_rom.display().to_string()),
            rep.rom_sha256,
            rep.prg_sha256,
            conv.master_crc16
        );
    } else {
        println!("Built & verified {} ({}):", out_rom.display(), rep.mapper_name);
        println!("  ROM SHA-256 : {}", rep.rom_sha256);
        println!("  PRG SHA-256 : {}", rep.prg_sha256);
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        print_help();
        return ExitCode::SUCCESS;
    }

    let res = match args[0].as_str() {
        "doctor" => cmd_doctor(&args[1..]),
        "inspect" => cmd_inspect(&args[1..]),
        "pack" => cmd_pack(&args[1..]),
        "convert" => cmd_convert(&args[1..]),
        "build" => cmd_build(&args[1..]),
        other => Err(format!(
            "unknown command '{}'. Run `ricohlm-cli --help` to see available verbs.",
            other
        )),
    };

    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {}", msg);
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_valid_sxrom() -> Vec<u8> {
        let mut buf = vec![0u8; 16 + 524_288];
        buf[0..4].copy_from_slice(b"NES\x1a");
        buf[4] = 32;     // 512 KiB PRG
        buf[5] = 0;      // 0 CHR-ROM
        buf[6] = 0x12;   // Mapper 1 + battery
        buf[7] = 0x08;   // NES 2.0
        buf[10] = 0x90;  // 32 KiB NVRAM
        buf[11] = 0x07;  // 8 KiB CHR-RAM
        // Bank 15 == Bank 31 identical pattern
        for i in 0..16384 {
            buf[16 + 15 * 16384 + i] = (i & 0xFF) as u8;
            buf[16 + 31 * 16384 + i] = (i & 0xFF) as u8;
        }
        buf
    }

    fn make_valid_mmc5() -> Vec<u8> {
        let mut buf = vec![0u8; 16 + 524_288 + 8_192];
        buf[0..4].copy_from_slice(b"NES\x1a");
        buf[4] = 32;
        buf[5] = 1;      // 8 KiB CHR-ROM
        buf[6] = 0x52;   // Mapper 5 + battery
        buf[7] = 0x08;   // NES 2.0
        buf[10] = 0x90;  // 32 KiB NVRAM
        buf
    }

    #[test]
    fn valid_sxrom_and_mmc5_pass() {
        let sx = nes2::verify_nes2_bytes("sx.nes", &make_valid_sxrom()).unwrap();
        assert!(sx.supported_profile);
        assert_eq!(sx.sxrom_mirror_ok, Some(true));
        let m5 = nes2::verify_nes2_bytes("m5.nes", &make_valid_mmc5()).unwrap();
        assert!(m5.supported_profile);
        assert!(m5.chr_sha256.is_some());
    }

    #[test]
    fn rejects_truncated_rom() {
        let mut sx = make_valid_sxrom();
        sx.pop();
        assert!(nes2::verify_nes2_bytes("trunc.nes", &sx).is_err());
    }

    #[test]
    fn rejects_mismatched_sxrom_fixed_bank_mirror() {
        let mut sx = make_valid_sxrom();
        sx[16 + 31 * 16384] ^= 0xFF;
        let err = nes2::verify_nes2_bytes("bad_mirror.nes", &sx).unwrap_err();
        assert!(err.contains("mirror mismatch"));
    }

    #[test]
    fn rejects_exponent_encoding_fail_closed() {
        let mut sx = make_valid_sxrom();
        sx[9] = 0x0F;
        let err = nes2::verify_nes2_bytes("exp.nes", &sx).unwrap_err();
        assert!(err.contains("exponent-multiplier"));
    }

    #[test]
    fn rejects_ines1_header() {
        let mut sx = make_valid_sxrom();
        sx[7] = 0x00;
        let err = nes2::verify_nes2_bytes("ines1.nes", &sx).unwrap_err();
        assert!(err.contains("not an NES 2.0 header"));
    }

    #[test]
    fn crc16_matches_standard_vector() {
        assert_eq!(convert::crc16_ccitt(b"123456789", 0xFFFF), 0x29B1);
    }

    #[test]
    fn rejects_bad_checkpoint_sha256() {
        let tmp = env::temp_dir().join("ricohlm_test_bad_sha");
        let _ = fs::create_dir_all(&tmp);
        let m = tmp.join("bad_model.bin");
        let t = tmp.join("bad_tok.bin");
        fs::write(&m, vec![0u8; 64]).unwrap();
        fs::write(&t, vec![0u8; 64]).unwrap();
        let err = convert::convert_stock_checkpoint(&m, &t, &tmp.join("out"), false, true).unwrap_err();
        assert!(err.contains("SHA-256 mismatch"));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn rejects_wrong_checkpoint_shape() {
        let tmp = env::temp_dir().join("ricohlm_test_bad_shape");
        let _ = fs::create_dir_all(&tmp);
        let m = tmp.join("bad_shape.bin");
        let t = tmp.join("tok.bin");
        let mut hdr = Vec::new();
        for v in [128i32, 172, 5, 8, 4, 512, 512] {
            hdr.extend_from_slice(&v.to_le_bytes());
        }
        fs::write(&m, &hdr).unwrap();
        fs::write(&t, vec![0u8; 64]).unwrap();
        let err = convert::convert_stock_checkpoint(&m, &t, &tmp.join("out"), true, true).unwrap_err();
        assert!(err.contains("unsupported model geometry"));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn rejects_nan_weights() {
        let tmp = env::temp_dir().join("ricohlm_test_nan");
        let _ = fs::create_dir_all(&tmp);
        let m = tmp.join("nan_model.bin");
        let t = tmp.join("tok.bin");
        let mut data = Vec::with_capacity(28 + 260_480 * 4);
        for v in [64i32, 172, 5, 8, 4, 512, 512] {
            data.extend_from_slice(&v.to_le_bytes());
        }
        for i in 0..260_480 {
            let f: f32 = if i == 100 { f32::NAN } else { 0.01 };
            data.extend_from_slice(&f.to_le_bytes());
        }
        fs::write(&m, &data).unwrap();
        let mut tok = Vec::new();
        tok.extend_from_slice(&7i32.to_le_bytes());
        for _ in 0..512 {
            tok.extend_from_slice(&0.0f32.to_le_bytes());
            tok.extend_from_slice(&1i32.to_le_bytes());
            tok.push(b'a');
        }
        fs::write(&t, &tok).unwrap();
        let err = convert::convert_stock_checkpoint(&m, &t, &tmp.join("out"), true, true).unwrap_err();
        assert!(err.contains("non-finite"));
        let _ = fs::remove_dir_all(&tmp);
    }
}
