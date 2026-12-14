//! Authored utility starter (#133): scaffold an out-of-tree ca65 controller
//! utility with zero model downloads and verify it against a separately
//! editable, versioned local expectations file.

use crate::nes2::{sha256_hex, verify_nes2_file};
use crate::nes_emu::{run_nes_rom, RunConfig, NTSC_VBLANK_BUDGET};
use crate::run_directory::RunDirectory;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

const SCHEMA_V1: &str = "tokens4nes.utility-replay.v1";
const MAX_EXPECTATIONS_BYTES: u64 = 64 * 1024;
const MAX_ROUTES: usize = 16;
const MAX_FRAMES: u32 = 3000;
const MAX_EVENTS: usize = 64;

const TPL_ROM: &str = include_str!("../../../examples/utility_starter/rom.s");
const TPL_APP: &str = include_str!("../../../examples/utility_starter/app.inc");
const TPL_EXPECTATIONS: &str = include_str!("../../../test/utility_starter/expectations.json");
const TPL_SXROM_CFG: &str = include_str!("../../../cfg/sxrom.cfg");
const TPL_FONT_INC: &str = include_str!("../../../src/font_chr.inc");

const TPL_README: &str = "\
# Field Tally (Authored Utility Starter)

A standalone, model-off NES utility built in pure ca65 6502 assembly.
No transformer weights, server or provider credentials are required.

## Controls
- A: +1 to tally (00..99)
- Up: +5 to tally (00..99)
- Down: -1 from tally (00..99)
- B: press once to arm Clear, press B again to confirm (00)
- Start: save tally to battery PRG-RAM (FT01 with CRC-16 + shadow slot)

## Build and verify
Edit `app.inc` and `expectations.json` independently, then run:

```sh
tokens4nes-cli utility-starter verify . --out build/report
```
";

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Expectations {
    pub schema: String,
    pub title: String,
    pub rom: String,
    pub cfg: String,
    pub preview_route: String,
    pub max_nmi_cycles: u64,
    pub routes: Vec<RouteSpec>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RouteSpec {
    pub name: String,
    pub max_frames: u32,
    #[serde(default = "default_sram_mode")]
    pub sram_mode: String,
    #[serde(default)]
    pub pad_events: Vec<PadStep>,
    #[serde(default)]
    pub expect_contains: Vec<String>,
    #[serde(default)]
    pub expect_not_contains: Vec<String>,
    #[serde(default)]
    pub expect_sram_hex: Option<SramExpect>,
    #[serde(default)]
    pub cold_reload: Option<ColdReloadSpec>,
}

fn default_sram_mode() -> String {
    "blank".to_string()
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PadStep {
    pub frame: u32,
    pub mask: u8,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SramExpect {
    pub offset: usize,
    pub bytes: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ColdReloadSpec {
    pub max_frames: u32,
    #[serde(default)]
    pub expect_contains: Vec<String>,
    #[serde(default)]
    pub expect_not_contains: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RouteOutcome {
    pub name: String,
    pub passed: bool,
    pub worst_nmi_cycles: u64,
    pub cold_reload_passed: Option<bool>,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct VerifyReport {
    pub schema: String,
    pub title: String,
    pub rom_sha256: String,
    pub rom_bytes: usize,
    pub mapper: u16,
    pub worst_nmi_cycles: u64,
    pub passed: bool,
    pub routes: Vec<RouteOutcome>,
}

fn check_local_filename(name: &str, field: &str) -> Result<PathBuf, String> {
    if name.is_empty() || name.len() > 64 {
        return Err(format!("{field}: filename length out of bounds"));
    }
    let p = Path::new(name);
    let mut comps = p.components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(s)), None) => {
            let s = s.to_string_lossy();
            if s.contains('/') || s.contains('\\') || s.starts_with('.') {
                return Err(format!("{field}: invalid local filename '{name}'"));
            }
            Ok(PathBuf::from(s.as_ref()))
        }
        _ => Err(format!(
            "{field}: path traversal or non-local path rejected ('{name}')"
        )),
    }
}

fn resolve_inside(root: &Path, local: &Path, field: &str) -> Result<PathBuf, String> {
    let root_canon = fs::canonicalize(root)
        .map_err(|e| format!("cannot resolve project root {}: {e}", root.display()))?;
    let joined = root_canon.join(local);
    let canon = fs::canonicalize(&joined)
        .map_err(|e| format!("{field}: missing file {}: {e}", joined.display()))?;
    if !canon.starts_with(&root_canon) {
        return Err(format!(
            "{field}: symlink or path escapes project directory ({})",
            local.display()
        ));
    }
    Ok(canon)
}

fn parse_hex_bytes(hex: &str, field: &str) -> Result<Vec<u8>, String> {
    if hex.is_empty() || !hex.len().is_multiple_of(2) || hex.len() > 128 {
        return Err(format!("{field}: hex string length out of bounds"));
    }
    let mut out = Vec::with_capacity(hex.len() / 2);
    let bytes = hex.as_bytes();
    for pair in bytes.as_chunks::<2>().0 {
        let s = std::str::from_utf8(pair).map_err(|_| format!("{field}: non-UTF8 hex"))?;
        let v = u8::from_str_radix(s, 16)
            .map_err(|_| format!("{field}: invalid hex byte '{s}'"))?;
        out.push(v);
    }
    Ok(out)
}

pub fn load_expectations(project_dir: &Path) -> Result<Expectations, String> {
    let path = resolve_inside(project_dir, Path::new("expectations.json"), "expectations")?;
    let meta = fs::metadata(&path).map_err(|e| format!("expectations metadata: {e}"))?;
    if meta.len() > MAX_EXPECTATIONS_BYTES {
        return Err(format!(
            "expectations.json exceeds {MAX_EXPECTATIONS_BYTES} bytes"
        ));
    }
    let text = fs::read_to_string(&path).map_err(|e| format!("read expectations.json: {e}"))?;
    let exp: Expectations =
        serde_json::from_str(&text).map_err(|e| format!("parse expectations.json: {e}"))?;
    validate_expectations(&exp)?;
    Ok(exp)
}

pub fn validate_expectations(exp: &Expectations) -> Result<(), String> {
    if exp.schema != SCHEMA_V1 {
        return Err(format!(
            "unsupported expectations schema '{}', expected '{SCHEMA_V1}'",
            exp.schema
        ));
    }
    check_local_filename(&exp.rom, "rom")?;
    check_local_filename(&exp.cfg, "cfg")?;
    if exp.max_nmi_cycles == 0 || exp.max_nmi_cycles > NTSC_VBLANK_BUDGET {
        return Err(format!(
            "max_nmi_cycles {} must be in 1..={NTSC_VBLANK_BUDGET}",
            exp.max_nmi_cycles
        ));
    }
    if exp.routes.is_empty() || exp.routes.len() > MAX_ROUTES {
        return Err(format!(
            "routes count {} must be in 1..={MAX_ROUTES}",
            exp.routes.len()
        ));
    }
    let mut saw_preview = false;
    for r in &exp.routes {
        if r.name.is_empty() || r.name.len() > 48 {
            return Err(format!("route name '{}' out of bounds", r.name));
        }
        if r.name == exp.preview_route {
            saw_preview = true;
        }
        if r.max_frames == 0 || r.max_frames > MAX_FRAMES {
            return Err(format!(
                "route '{}': max_frames {} must be in 1..={MAX_FRAMES}",
                r.name, r.max_frames
            ));
        }
        if !matches!(r.sram_mode.as_str(), "blank" | "garbage") {
            return Err(format!(
                "route '{}': sram_mode must be 'blank' or 'garbage'",
                r.name
            ));
        }
        if r.pad_events.len() > MAX_EVENTS {
            return Err(format!(
                "route '{}': pad_events {} exceeds cap {MAX_EVENTS}",
                r.name,
                r.pad_events.len()
            ));
        }
        if let Some(sr) = &r.expect_sram_hex {
            let decoded = parse_hex_bytes(&sr.bytes, "expect_sram_hex.bytes")?;
            if sr.offset + decoded.len() > 32 * 1024 {
                return Err(format!(
                    "route '{}': expect_sram_hex range out of 32 KiB PRG-RAM",
                    r.name
                ));
            }
        }
        if let Some(cr) = &r.cold_reload
            && (cr.max_frames == 0 || cr.max_frames > MAX_FRAMES)
        {
            return Err(format!(
                "route '{}': cold_reload.max_frames {} must be in 1..={MAX_FRAMES}",
                r.name, cr.max_frames
            ));
        }
    }
    if !saw_preview {
        return Err(format!(
            "preview_route '{}' does not match any route name",
            exp.preview_route
        ));
    }
    Ok(())
}

pub fn scaffold(out_dir: &Path) -> Result<(), String> {
    if out_dir.exists() {
        let mut entries = fs::read_dir(out_dir)
            .map_err(|e| format!("cannot read {}: {e}", out_dir.display()))?;
        if entries.next().is_some() {
            return Err(format!(
                "utility-starter scaffold needs a fresh or empty directory: {}",
                out_dir.display()
            ));
        }
    }
    fs::create_dir_all(out_dir)
        .map_err(|e| format!("cannot create {}: {e}", out_dir.display()))?;
    fs::write(out_dir.join("rom.s"), TPL_ROM).map_err(|e| e.to_string())?;
    fs::write(out_dir.join("app.inc"), TPL_APP).map_err(|e| e.to_string())?;
    fs::write(out_dir.join("font.inc"), TPL_FONT_INC).map_err(|e| e.to_string())?;
    fs::write(out_dir.join("sxrom.cfg"), TPL_SXROM_CFG).map_err(|e| e.to_string())?;
    fs::write(out_dir.join("expectations.json"), TPL_EXPECTATIONS).map_err(|e| e.to_string())?;
    fs::write(out_dir.join("README.md"), TPL_README).map_err(|e| e.to_string())?;
    println!(
        "Scaffolded authored utility starter (Field Tally) in {}",
        out_dir.display()
    );
    Ok(())
}

fn assemble_local(project_dir: &Path, rom_name: &str, cfg_name: &str, build_dir: &Path) -> Result<(PathBuf, PathBuf), String> {
    let rom_src = resolve_inside(project_dir, &check_local_filename(rom_name, "rom")?, "rom")?;
    let cfg_path = resolve_inside(project_dir, &check_local_filename(cfg_name, "cfg")?, "cfg")?;
    let obj = build_dir.join("utility.o");
    let nes = build_dir.join("utility.nes");
    let map = build_dir.join("utility.map");

    let ca = Command::new("ca65")
        .arg("--cpu")
        .arg("6502")
        .arg("-I")
        .arg(project_dir)
        .arg("-o")
        .arg(&obj)
        .arg(&rom_src)
        .output()
        .map_err(|e| format!("failed to run ca65: {e}"))?;
    if !ca.status.success() {
        return Err(format!(
            "ca65 failed:\n{}",
            String::from_utf8_lossy(&ca.stderr)
        ));
    }

    let ld = Command::new("ld65")
        .arg("-C")
        .arg(&cfg_path)
        .arg("-m")
        .arg(&map)
        .arg("-o")
        .arg(&nes)
        .arg(&obj)
        .output()
        .map_err(|e| format!("failed to run ld65: {e}"))?;
    if !ld.status.success() {
        return Err(format!(
            "ld65 failed:\n{}",
            String::from_utf8_lossy(&ld.stderr)
        ));
    }
    Ok((nes, map))
}

fn check_captions(
    nt: &[u8],
    contains: &[String],
    not_contains: &[String],
    ctx: &str,
) -> Result<(), String> {
    let screen = String::from_utf8_lossy(&nt[0..960]);
    for needle in contains {
        if !screen.contains(needle.as_str()) {
            return Err(format!("{ctx}: missing expected caption '{needle}'"));
        }
    }
    for bad in not_contains {
        if screen.contains(bad.as_str()) {
            return Err(format!("{ctx}: unexpected caption '{bad}' present"));
        }
    }
    Ok(())
}

fn garbage_sram() -> Vec<u8> {
    let mut buf = vec![0u8; 32 * 1024];
    let mut seed: u64 = 0x5A17_C0DE_1337_BEEF;
    crate::nes_emu::power_fill(&mut seed, &mut buf);
    // Also plant a torn FT01 header with bad CRC to test damaged-save recovery.
    buf[0x0F80..0x0F84].copy_from_slice(b"FT01");
    buf[0x0F84] = 42;
    buf[0x0F85] = 1;
    buf[0x0F86] ^= 0xFF;
    buf
}

pub fn verify(project_dir: &Path, report_dir: Option<&Path>) -> Result<VerifyReport, String> {
    let exp = load_expectations(project_dir)?;
    let work = RunDirectory::create(&std::env::temp_dir())?;
    let (nes_path, map_path) = assemble_local(project_dir, &exp.rom, &exp.cfg, &work.0)?;
    let hdr = verify_nes2_file(&nes_path)?;
    let pre = crate::preflight::run_preflight(&nes_path, Some(&map_path), None)?;
    if !pre.passed {
        return Err(format!("utility preflight failed: {:?}", pre.findings));
    }
    let rom_bytes = fs::read(&nes_path).map_err(|e| e.to_string())?;
    let rom_sha = sha256_hex(&rom_bytes);

    let mut outcomes = Vec::with_capacity(exp.routes.len());
    let mut worst_nmi = 0u64;
    let mut all_passed = true;
    let mut preview_rgb: Option<Vec<u8>> = None;

    for route in &exp.routes {
        let sram_in = if route.sram_mode == "garbage" {
            Some(garbage_sram())
        } else {
            None
        };
        let events: Vec<(u32, u8)> = route.pad_events.iter().map(|e| (e.frame, e.mask)).collect();
        let run = run_nes_rom(
            &nes_path,
            RunConfig {
                max_frames: route.max_frames,
                sram_in: sram_in.clone(),
                pad_events: events.clone(),
                power_seed: Some(42),
                ..Default::default()
            },
        )?;
        let mut route_worst = run.max_nmi_cyc;
        let mut detail = String::from("ok");
        let mut passed = true;

        if run.max_nmi_cyc > exp.max_nmi_cycles {
            passed = false;
            detail = format!(
                "NMI {} exceeded limit {}",
                run.max_nmi_cyc, exp.max_nmi_cycles
            );
        }
        if passed
            && let Err(e) = check_captions(
                &run.nametable,
                &route.expect_contains,
                &route.expect_not_contains,
                &route.name,
            )
        {
            passed = false;
            detail = e;
        }
        if passed && let Some(sr) = &route.expect_sram_hex {
            let want = parse_hex_bytes(&sr.bytes, "expect_sram_hex")?;
            let got = &run.prg_ram[sr.offset..sr.offset + want.len()];
            if got != want.as_slice() {
                passed = false;
                detail = format!(
                    "{}: SRAM mismatch at 0x{:04X}: got {:02X?}, want {:02X?}",
                    route.name, sr.offset, got, want
                );
            }
        }

        let mut cold_ok = None;
        if passed && let Some(cr) = &route.cold_reload {
            let reload = run_nes_rom(
                &nes_path,
                RunConfig {
                    max_frames: cr.max_frames,
                    sram_in: Some(run.prg_ram.clone()),
                    power_seed: Some(0xDEAD_BEEF),
                    ..Default::default()
                },
            )?;
            route_worst = route_worst.max(reload.max_nmi_cyc);
            if reload.max_nmi_cyc > exp.max_nmi_cycles {
                passed = false;
                cold_ok = Some(false);
                detail = format!(
                    "{} cold_reload: NMI {} exceeded {}",
                    route.name, reload.max_nmi_cyc, exp.max_nmi_cycles
                );
            } else if let Err(e) = check_captions(
                &reload.nametable,
                &cr.expect_contains,
                &cr.expect_not_contains,
                &format!("{} cold_reload", route.name),
            ) {
                passed = false;
                cold_ok = Some(false);
                detail = e;
            } else {
                cold_ok = Some(true);
            }
        }

        if route.name == exp.preview_route {
            let mut m = crate::nes_emu::machine::Machine::open(&rom_bytes, sram_in.as_deref())?;
            let mut mask = 0u8;
            let mut ev_idx = 0usize;
            for f in 0..route.max_frames {
                while ev_idx < events.len() && events[ev_idx].0 == f {
                    mask = events[ev_idx].1;
                    ev_idx += 1;
                }
                m.step(mask)?;
            }
            preview_rgb = Some(m.pixels());
        }

        worst_nmi = worst_nmi.max(route_worst);
        if !passed {
            all_passed = false;
        }
        outcomes.push(RouteOutcome {
            name: route.name.clone(),
            passed,
            worst_nmi_cycles: route_worst,
            cold_reload_passed: cold_ok,
            detail,
        });
    }

    let report = VerifyReport {
        schema: SCHEMA_V1.to_string(),
        title: exp.title,
        rom_sha256: rom_sha,
        rom_bytes: rom_bytes.len(),
        mapper: hdr.mapper,
        worst_nmi_cycles: worst_nmi,
        passed: all_passed,
        routes: outcomes,
    };

    if let Some(out) = report_dir {
        fs::create_dir_all(out).map_err(|e| format!("create report dir: {e}"))?;
        if let Some(rgb) = preview_rgb {
            let native_png = crate::save::png_encode(256, 240, &rgb)?;
            fs::write(out.join("preview.png"), &native_png).map_err(|e| e.to_string())?;
            let big = crate::save::png_encode(1024, 960, &crate::save::upscale(256, 240, &rgb, 4))?;
            fs::write(out.join("preview-4x.png"), big).map_err(|e| e.to_string())?;
        }
        let receipt = json!({
            "schema": report.schema,
            "title": report.title,
            "rom_sha256": report.rom_sha256,
            "rom_bytes": report.rom_bytes,
            "mapper": report.mapper,
            "worst_nmi_cycles": report.worst_nmi_cycles,
            "passed": report.passed,
            "routes": report.routes,
        });
        fs::write(
            out.join("receipt.json"),
            serde_json::to_string_pretty(&receipt).map_err(|e| e.to_string())? + "\n",
        )
        .map_err(|e| e.to_string())?;

        let mut summary = format!(
            "Utility: {}\nROM SHA-256: {}\nMapper: {}\nWorst NMI: {} cycles\nResult: {}\n\nRoutes:\n",
            report.title,
            report.rom_sha256,
            report.mapper,
            report.worst_nmi_cycles,
            if report.passed { "PASS" } else { "FAIL" }
        );
        for r in &report.routes {
            summary.push_str(&format!(
                "- {}: {} (worst NMI {} cyc) - {}\n",
                r.name,
                if r.passed { "PASS" } else { "FAIL" },
                r.worst_nmi_cycles,
                r.detail
            ));
        }
        fs::write(out.join("summary.txt"), summary).map_err(|e| e.to_string())?;
    }

    Ok(report)
}

/// CI check for #133: scaffold out-of-tree, verify baseline, verify an
/// out-of-tree edit, and prove that an incorrect caption, a broken action,
/// and a stale save fail independently.
pub fn check() -> Result<(), String> {
    let work = RunDirectory::create(&std::env::temp_dir())?;
    let proj = work.0.join("field_tally");
    let report_dir = work.0.join("report");
    scaffold(&proj)?;

    // 1. Baseline scaffold must pass and emit native + 4x previews, summary, and JSON receipt.
    let base = verify(&proj, Some(&report_dir))?;
    if !base.passed || base.routes.len() != 4 {
        return Err(format!("utility starter baseline failed: {base:?}"));
    }
    let (w1, h1, _) =
        crate::save::png_decode(&fs::read(report_dir.join("preview.png")).map_err(|e| e.to_string())?)?;
    let (w4, h4, _) =
        crate::save::png_decode(&fs::read(report_dir.join("preview-4x.png")).map_err(|e| e.to_string())?)?;
    if (w1, h1) != (256, 240) || (w4, h4) != (1024, 960) {
        return Err(format!(
            "utility starter preview dimensions wrong: native={w1}x{h1}, 4x={w4}x{h4}"
        ));
    }
    if !report_dir.join("summary.txt").exists() || !report_dir.join("receipt.json").exists() {
        return Err("utility starter did not write summary.txt and receipt.json".into());
    }

    // 2. Out-of-tree edit: change title caption in app.inc + expectations.json, verify pass.
    let orig_app = fs::read_to_string(proj.join("app.inc")).map_err(|e| e.to_string())?;
    let orig_exp = fs::read_to_string(proj.join("expectations.json")).map_err(|e| e.to_string())?;
    fs::write(
        proj.join("app.inc"),
        orig_app.replace("FIELD TALLY", "TRAIL LOG  "),
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        proj.join("expectations.json"),
        orig_exp.replace("FIELD TALLY", "TRAIL LOG"),
    )
    .map_err(|e| e.to_string())?;
    let edited = verify(&proj, None)?;
    if !edited.passed || edited.rom_sha256 == base.rom_sha256 {
        return Err("out-of-tree edit did not rebuild and pass cleanly".into());
    }
    fs::write(proj.join("app.inc"), &orig_app).map_err(|e| e.to_string())?;
    fs::write(proj.join("expectations.json"), &orig_exp).map_err(|e| e.to_string())?;

    // 3. Negative control A: incorrect caption fails independently.
    fs::write(
        proj.join("expectations.json"),
        orig_exp.replace("FIELD TALLY", "WRONG TITLE"),
    )
    .map_err(|e| e.to_string())?;
    let neg_cap = verify(&proj, None)?;
    if neg_cap.passed || !neg_cap.routes[0].detail.contains("WRONG TITLE") {
        return Err("negative control (incorrect caption) did not fail as expected".into());
    }
    fs::write(proj.join("expectations.json"), &orig_exp).map_err(|e| e.to_string())?;

    // 4. Negative control B: broken A action fails value_change independently.
    fs::write(
        proj.join("app.inc"),
        orig_app.replace("inc ZP_COUNT", "nop"),
    )
    .map_err(|e| e.to_string())?;
    let neg_act = verify(&proj, None)?;
    if neg_act.passed || neg_act.routes[0].passed || !neg_act.routes[3].passed {
        return Err("negative control (broken action) did not isolate value_change failure".into());
    }
    fs::write(proj.join("app.inc"), &orig_app).map_err(|e| e.to_string())?;

    // 5. Negative control C: stale save (skip ft_sram_save) fails save_and_reload independently.
    fs::write(
        proj.join("app.inc"),
        orig_app.replace("jsr ft_sram_save", "nop"),
    )
    .map_err(|e| e.to_string())?;
    let neg_save = verify(&proj, None)?;
    if neg_save.passed
        || !neg_save.routes[0].passed
        || !neg_save.routes[1].passed
        || neg_save.routes[2].passed
    {
        return Err(
            "negative control (stale save) did not isolate save_and_reload failure".into(),
        );
    }

    println!(
        "  [PASS] Utility starter (#133): out-of-tree scaffold, edit, 4/4 routes, 3/3 negative controls, native+4x previews (worst_nmi={} cyc)",
        base.worst_nmi_cycles
    );
    Ok(())
}

pub fn cmd(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("scaffold") => match args.get(1) {
            Some(dir) => scaffold(Path::new(dir)),
            None => Err("usage: tokens4nes-cli utility-starter scaffold <new-dir>".into()),
        },
        Some("verify") => {
            let dir = args
                .get(1)
                .ok_or("usage: tokens4nes-cli utility-starter verify <dir> [--out <report-dir>]")?;
            let mut out: Option<PathBuf> = None;
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--out" {
                    i += 1;
                    out = Some(PathBuf::from(
                        args.get(i).ok_or("--out requires a directory")?,
                    ));
                } else {
                    return Err(format!("unknown utility-starter verify flag '{}'", args[i]));
                }
                i += 1;
            }
            let report = verify(Path::new(dir), out.as_deref())?;
            println!(
                "utility-starter verify ({}): {} ({}/{} routes, worst NMI {} cyc, ROM {})",
                report.title,
                if report.passed { "PASS" } else { "FAIL" },
                report.routes.iter().filter(|r| r.passed).count(),
                report.routes.len(),
                report.worst_nmi_cycles,
                &report.rom_sha256[..16]
            );
            if !report.passed {
                for r in &report.routes {
                    if !r.passed {
                        eprintln!("  FAIL {}: {}", r.name, r.detail);
                    }
                }
                return Err("utility-starter verification failed".into());
            }
            Ok(())
        }
        Some("check") => check(),
        _ => Err(
            "usage: tokens4nes-cli utility-starter <scaffold <dir> | verify <dir> [--out <dir>] | check>"
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_path_traversal_and_oversized_limits() {
        let mut exp: Expectations = serde_json::from_str(TPL_EXPECTATIONS).unwrap();
        assert!(validate_expectations(&exp).is_ok());

        exp.rom = "../escape.s".to_string();
        assert!(validate_expectations(&exp).is_err());

        exp.rom = "rom.s".to_string();
        exp.routes[0].max_frames = MAX_FRAMES + 1;
        assert!(validate_expectations(&exp).is_err());
    }
}
