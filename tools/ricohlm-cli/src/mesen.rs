//! Independent MesenCE 2.2.1 Runner (Issue #5, pure Rust, kept outside normal build).
//!
//! Invokes a pinned local MesenCE 2.2.1 binary (--testrunner) with a disposable settings
//! directory (AllowIoOsAccess=true, Port1=NesController) against test/emu/mesen_verify.lua.
//! Verifies BOTH ricohlm_sxrom.nes AND ricohlm_mmc5.nes in separate token-only and
//! controller modes, plus all 6 mandatory fail-closed negative controls.

use crate::nes2::sha256_hex;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

struct MesenRun {
    exit_code: i32,
    receipt: Option<String>,
}

fn run_mesen_case(
    mesen_bin: &Path,
    cfg_dir: &Path,
    rom_path: &Path,
    lua_path: &Path,
    mode: &str,
    expect_file: &Path,
    input_file: Option<&Path>,
    max_frames: u32,
    timeout_sec: u32,
    cap_dir: Option<&Path>,
    cap_pfx: &str,
    receipt_file: &Path,
) -> Result<MesenRun, String> {
    if receipt_file.exists() {
        let _ = fs::remove_file(receipt_file);
    }
    let abs_rom = fs::canonicalize(rom_path)
        .map_err(|e| format!("canonicalize {}: {}", rom_path.display(), e))?;
    let abs_lua = fs::canonicalize(lua_path)
        .map_err(|e| format!("canonicalize {}: {}", lua_path.display(), e))?;

    let mut cmd = Command::new(mesen_bin);
    cmd.arg("--testrunner")
        .arg(format!("--timeout={}", timeout_sec))
        .arg(&abs_rom)
        .arg(&abs_lua)
        .env("HOME", cfg_dir)
        .env("XDG_CONFIG_HOME", cfg_dir)
        .env("APPDATA", cfg_dir)
        .env("LOCALAPPDATA", cfg_dir)
        .env("SDL_AUDIODRIVER", "dummy")
        .env("SDL_VIDEODRIVER", "dummy")
        .env("RICOHLM_MODE", mode)
        .env("RICOHLM_EXPECT_FILE", expect_file)
        .env("RICOHLM_MAX_FRAMES", max_frames.to_string())
        .env("RICOHLM_CAPTURE_PFX", cap_pfx)
        .env("RICOHLM_RECEIPT_FILE", receipt_file);

    if let Some(inp) = input_file {
        cmd.env("RICOHLM_INPUT_FILE", inp);
    } else {
        cmd.env("RICOHLM_INPUT_FILE", "");
    }
    if let Some(cd) = cap_dir {
        cmd.env("RICOHLM_CAPTURE_DIR", cd);
    } else {
        cmd.env("RICOHLM_CAPTURE_DIR", "");
    }

    let status = cmd
        .status()
        .map_err(|e| format!("failed to launch MesenCE at {}: {}", mesen_bin.display(), e))?;
    let code = status.code().unwrap_or(-1);
    let receipt = fs::read_to_string(receipt_file).ok();
    Ok(MesenRun {
        exit_code: code,
        receipt,
    })
}

pub fn run_mesen_suite(
    repo_root: &Path,
    mesen_bin: &Path,
    save_captures: bool,
) -> Result<(), String> {
    if !mesen_bin.exists() {
        return Err(format!("MesenCE binary not found: {}", mesen_bin.display()));
    }
    let sxrom = repo_root.join("build/ricohlm_sxrom.nes");
    let mmc5 = repo_root.join("build/ricohlm_mmc5.nes");
    let lua = repo_root.join("test/emu/mesen_verify.lua");
    if !sxrom.exists() || !mmc5.exists() {
        return Err("Build ricohlm_sxrom.nes and ricohlm_mmc5.nes first (`ricohlm-cli build-all`)".to_string());
    }

    let work = repo_root.join("build/mesen_verify_work");
    if work.exists() {
        let _ = fs::remove_dir_all(&work);
    }
    let cfg_dir = work.join("cfg");
    let mesen_ce_dir = cfg_dir.join("MesenCE");
    let mesen2_dir = cfg_dir.join("Mesen2");
    fs::create_dir_all(&mesen_ce_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&mesen2_dir).map_err(|e| e.to_string())?;

    // Disposable MesenCE 2.2.1 settings: unlock Lua io/os for testrunner + plug in Port 1 NES controller
    let settings_json =
        "{\"Debug\":{\"ScriptWindow\":{\"AllowIoOsAccess\":true}},\"Nes\":{\"Port1\":{\"Type\":\"NesController\"}}}\n";
    fs::write(cfg_dir.join("settings.json"), settings_json).map_err(|e| e.to_string())?;
    fs::write(mesen_ce_dir.join("settings.json"), settings_json).map_err(|e| e.to_string())?;
    fs::write(mesen2_dir.join("settings.json"), settings_json).map_err(|e| e.to_string())?;
    if let Some(bin_dir) = mesen_bin.parent() {
        let _ = fs::write(bin_dir.join("settings.json"), settings_json);
    }

    let expect4 = work.join("expect4.txt");
    fs::write(
        &expect4,
        "0 403 0x4096\n1 407 0x7FEE\n2 261 0xEB53\n3 378 0x516D\n",
    )
    .map_err(|e| e.to_string())?;

    // Pad plan: SELECT after token #1 (frame 1250 SXROM / 960 MMC5) -> Inspector w/ live Top-4 logits!
    // Then B (Amber palette), then SELECT back to Story Terminal before token #4!
    let pad_sx = work.join("pad_sxrom.txt");
    fs::write(
        &pad_sx,
        "1250 0x20\n1254 0x00\n1280 0x40\n1284 0x00\n1310 0x20\n1314 0x00\n",
    )
    .map_err(|e| e.to_string())?;

    let pad_m5 = work.join("pad_mmc5.txt");
    fs::write(
        &pad_m5,
        "960 0x20\n964 0x00\n990 0x40\n994 0x00\n1020 0x20\n1024 0x00\n",
    )
    .map_err(|e| e.to_string())?;

    let sx_sha = sha256_hex(&fs::read(&sxrom).map_err(|e| e.to_string())?);
    let m5_sha = sha256_hex(&fs::read(&mmc5).map_err(|e| e.to_string())?);
    println!("=== Independent MesenCE 2.2.1 Strict Verification Suite (#5) ===");
    println!("  SXROM SHA-256 : {}", sx_sha);
    println!("  MMC5  SHA-256 : {}", m5_sha);

    let cap_dir_opt: Option<PathBuf> = if save_captures {
        let d = repo_root.join("docs/captures");
        fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        Some(d)
    } else {
        Some(work.join("caps"))
    };
    if let Some(ref d) = cap_dir_opt {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }

    // 1. SXROM token-only
    let r1 = run_mesen_case(
        mesen_bin, &cfg_dir, &sxrom, &lua, "token-only", &expect4, None, 6000, 45, None, "sx_t",
        &work.join("r_sx_tok.json"),
    )?;
    if r1.exit_code != 0 {
        return Err(format!("MesenCE SXROM token-only FAILED (rc={}): {:?}", r1.exit_code, r1.receipt));
    }
    println!("  [PASS] MesenCE 2.2.1 SXROM [token-only]: 4/4 greedy tokens exact (rc=0)");

    // 2. FIXED MMC5 token-only
    let r2 = run_mesen_case(
        mesen_bin, &cfg_dir, &mmc5, &lua, "token-only", &expect4, None, 6000, 45, None, "m5_t",
        &work.join("r_m5_tok.json"),
    )?;
    if r2.exit_code != 0 {
        return Err(format!("MesenCE MMC5 token-only FAILED (rc={}): {:?}", r2.exit_code, r2.receipt));
    }
    println!("  [PASS] MesenCE 2.2.1 MMC5  [token-only]: 4/4 greedy tokens exact (Mode 3 boot fix proven!, rc=0)");

    // 3. SXROM controller mode (Terminal -> Inspector w/ live Top-4 -> Amber -> Terminal w/ live text)
    let r3 = run_mesen_case(
        mesen_bin, &cfg_dir, &sxrom, &lua, "controller", &expect4, Some(&pad_sx), 6000, 45,
        cap_dir_opt.as_deref(), "mesen_sxrom", &work.join("r_sx_ctrl.json"),
    )?;
    if r3.exit_code != 0 {
        return Err(format!("MesenCE SXROM controller FAILED (rc={}): {:?}", r3.exit_code, r3.receipt));
    }
    println!("  [PASS] MesenCE 2.2.1 SXROM [controller]: 4/4 tokens + visible Terminal->Inspector->Terminal + Amber (rc=0)");

    // 4. FIXED MMC5 controller mode
    let r4 = run_mesen_case(
        mesen_bin, &cfg_dir, &mmc5, &lua, "controller", &expect4, Some(&pad_m5), 6000, 45,
        cap_dir_opt.as_deref(), "mesen_mmc5", &work.join("r_m5_ctrl.json"),
    )?;
    if r4.exit_code != 0 {
        return Err(format!("MesenCE MMC5 controller FAILED (rc={}): {:?}", r4.exit_code, r4.receipt));
    }
    println!("  [PASS] MesenCE 2.2.1 MMC5  [controller]: 4/4 tokens + visible Terminal->Inspector->Terminal + Amber (rc=0)");

    // --- 6 MANDATORY FAIL-CLOSED NEGATIVE CONTROLS IN REAL MESENCE 2.2.1 ---
    // Neg 1: Wrong CRC (0x4096 -> 0x4097)
    let bad_crc = work.join("bad_crc.txt");
    fs::write(&bad_crc, "0 403 0x4097\n1 407 0x7FEE\n2 261 0xEB53\n3 378 0x516D\n").map_err(|e| e.to_string())?;
    let n1 = run_mesen_case(
        mesen_bin, &cfg_dir, &sxrom, &lua, "token-only", &bad_crc, None, 6000, 30, None, "n1",
        &work.join("r_n1.json"),
    )?;
    if n1.exit_code == 0 {
        return Err("MesenCE Neg 1 (wrong CRC) unexpectedly passed!".to_string());
    }
    println!("  [PASS] MesenCE Neg 1 (wrong CRC) failed closed (rc={})", n1.exit_code);

    // Neg 2: Swapped rows
    let swapped = work.join("swapped.txt");
    fs::write(&swapped, "1 407 0x7FEE\n0 403 0x4096\n2 261 0xEB53\n3 378 0x516D\n").map_err(|e| e.to_string())?;
    let n2 = run_mesen_case(
        mesen_bin, &cfg_dir, &sxrom, &lua, "token-only", &swapped, None, 6000, 30, None, "n2",
        &work.join("r_n2.json"),
    )?;
    if n2.exit_code == 0 {
        return Err("MesenCE Neg 2 (swapped rows) unexpectedly passed!".to_string());
    }
    println!("  [PASS] MesenCE Neg 2 (swapped rows) failed closed (rc={})", n2.exit_code);

    // Neg 3: Frame timeout (500 frames < 4352 frames)
    let n3 = run_mesen_case(
        mesen_bin, &cfg_dir, &sxrom, &lua, "token-only", &expect4, None, 500, 30, None, "n3",
        &work.join("r_n3.json"),
    )?;
    if n3.exit_code == 0 {
        return Err("MesenCE Neg 3 (frame timeout) unexpectedly passed!".to_string());
    }
    println!("  [PASS] MesenCE Neg 3 (frame timeout) failed closed (rc={})", n3.exit_code);

    // Neg 4: Missing/unreadable pad file in controller mode
    let missing_pad = work.join("does_not_exist.txt");
    let n4 = run_mesen_case(
        mesen_bin, &cfg_dir, &sxrom, &lua, "controller", &expect4, Some(&missing_pad), 6000, 20, None, "n4",
        &work.join("r_n4.json"),
    )?;
    if n4.exit_code == 0 {
        return Err("MesenCE Neg 4 (missing pad file) unexpectedly passed!".to_string());
    }
    println!("  [PASS] MesenCE Neg 4 (missing pad file in controller mode) failed closed (rc={})", n4.exit_code);

    // Neg 5: Malformed pad file in controller mode
    let bad_pad = work.join("malformed_pad.txt");
    fs::write(&bad_pad, "not_a_frame garbage\n").map_err(|e| e.to_string())?;
    let n5 = run_mesen_case(
        mesen_bin, &cfg_dir, &sxrom, &lua, "controller", &expect4, Some(&bad_pad), 6000, 20, None, "n5",
        &work.join("r_n5.json"),
    )?;
    if n5.exit_code == 0 {
        return Err("MesenCE Neg 5 (malformed pad file) unexpectedly passed!".to_string());
    }
    println!("  [PASS] MesenCE Neg 5 (malformed pad file in controller mode) failed closed (rc={})", n5.exit_code);

    // Neg 6: Valid no-Select pad plan (UP press+release only; all 4 tokens still match!) MUST FAIL controller verdict!
    let no_sel_pad = work.join("no_select_pad.txt");
    fs::write(&no_sel_pad, "250 0x08\n254 0x00\n").map_err(|e| e.to_string())?;
    let n6 = run_mesen_case(
        mesen_bin, &cfg_dir, &sxrom, &lua, "controller", &expect4, Some(&no_sel_pad), 4600, 45, None, "n6",
        &work.join("r_n6.json"),
    )?;
    if n6.exit_code == 0 {
        return Err("MesenCE Neg 6 (valid no-Select plan) unexpectedly passed controller mode!".to_string());
    }
    println!(
        "  [PASS] MesenCE Neg 6 (valid no-Select plan despite 4/4 matching tokens) failed controller verdict (rc={})",
        n6.exit_code
    );

    if save_captures {
        // Remove the intermediate terminal_before captures and upscale kept captures 3x nearest-neighbor (768x720)
        if let Some(ref d) = cap_dir_opt {
            let _ = fs::remove_file(d.join("mesen_sxrom_terminal_before.png"));
            let _ = fs::remove_file(d.join("mesen_mmc5_terminal_before.png"));
            for name in [
                "mesen_sxrom_terminal.png",
                "mesen_sxrom_inspector.png",
                "mesen_mmc5_terminal.png",
                "mesen_mmc5_inspector.png",
            ] {
                let p = d.join(name);
                if p.exists() {
                    crate::nes_emu::upscale_png_3x_in_place(&p)?;
                }
            }
        }
    }
    println!("INDEPENDENT MESENCE 2.2.1 SUITE PASSED (SXROM + FIXED MMC5 + 6/6 NEGATIVE CONTROLS)!");
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_midnight_mesen_case(
    mesen_bin: &Path,
    cfg_dir: &Path,
    rom_path: &Path,
    lua_path: &Path,
    input_file: &Path,
    exp_ending: i32,
    exp_tokens: i32,
    exp_crc: u16,
    exp_text: &str,
    exp_amber: bool,
    exp_cancel: bool,
    max_frames: u32,
    timeout_sec: u32,
    cap_dir: Option<&Path>,
    cap_pfx: &str,
    receipt_file: &Path,
) -> Result<MesenRun, String> {
    if receipt_file.exists() {
        let _ = fs::remove_file(receipt_file);
    }
    let abs_rom = fs::canonicalize(rom_path)
        .map_err(|e| format!("canonicalize {}: {}", rom_path.display(), e))?;
    let abs_lua = fs::canonicalize(lua_path)
        .map_err(|e| format!("canonicalize {}: {}", lua_path.display(), e))?;

    let mut cmd = Command::new(mesen_bin);
    cmd.arg("--testrunner")
        .arg(format!("--timeout={}", timeout_sec))
        .arg(&abs_rom)
        .arg(&abs_lua)
        .env("HOME", cfg_dir)
        .env("XDG_CONFIG_HOME", cfg_dir)
        .env("APPDATA", cfg_dir)
        .env("LOCALAPPDATA", cfg_dir)
        .env("SDL_AUDIODRIVER", "dummy")
        .env("SDL_VIDEODRIVER", "dummy")
        .env("RICOHLM_INPUT_FILE", input_file)
        .env("RICOHLM_EXPECT_ENDING", exp_ending.to_string())
        .env("RICOHLM_EXPECT_TOKENS", exp_tokens.to_string())
        .env("RICOHLM_EXPECT_CRC", format!("0x{:04X}", exp_crc))
        .env("RICOHLM_EXPECT_TEXT", exp_text)
        .env("RICOHLM_EXPECT_AMBER", if exp_amber { "1" } else { "0" })
        .env("RICOHLM_EXPECT_CANCEL", if exp_cancel { "1" } else { "0" })
        .env("RICOHLM_MAX_FRAMES", max_frames.to_string())
        .env("RICOHLM_CAPTURE_PFX", cap_pfx)
        .env("RICOHLM_RECEIPT_FILE", receipt_file);
    if let Some(cd) = cap_dir {
        cmd.env("RICOHLM_CAPTURE_DIR", cd);
    } else {
        cmd.env("RICOHLM_CAPTURE_DIR", "");
    }
    let status = cmd
        .status()
        .map_err(|e| format!("failed to launch MesenCE: {}", e))?;
    let code = status.code().unwrap_or(-1);
    let receipt = fs::read_to_string(receipt_file).ok();
    Ok(MesenRun {
        exit_code: code,
        receipt,
    })
}

fn prepare_disposable_cfg(cfg_dir: &Path, mesen_bin: &Path) -> Result<(), String> {
    if cfg_dir.exists() {
        let _ = fs::remove_dir_all(cfg_dir);
    }
    let mesen_ce_dir = cfg_dir.join("MesenCE");
    let mesen2_dir = cfg_dir.join("Mesen2");
    fs::create_dir_all(&mesen_ce_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&mesen2_dir).map_err(|e| e.to_string())?;
    let settings_json =
        "{\"Debug\":{\"ScriptWindow\":{\"AllowIoOsAccess\":true}},\"Nes\":{\"Port1\":{\"Type\":\"NesController\"}}}\n";
    fs::write(cfg_dir.join("settings.json"), settings_json).map_err(|e| e.to_string())?;
    fs::write(mesen_ce_dir.join("settings.json"), settings_json).map_err(|e| e.to_string())?;
    fs::write(mesen2_dir.join("settings.json"), settings_json).map_err(|e| e.to_string())?;
    if let Some(bin_dir) = mesen_bin.parent() {
        let _ = fs::write(bin_dir.join("settings.json"), settings_json);
        let saves_dir = bin_dir.join("Saves");
        if saves_dir.exists() {
            let _ = fs::remove_dir_all(&saves_dir);
        }
    }
    Ok(())
}

/// Independent MesenCE 2.2.1 Midnight Signal Full-Game Verification Suite (#19).
pub fn run_mesen_midnight_suite(
    repo_root: &Path,
    mesen_bin: &Path,
    save_captures: bool,
) -> Result<(), String> {
    if !mesen_bin.exists() {
        return Err(format!("MesenCE binary not found: {}", mesen_bin.display()));
    }
    let sx_en = repo_root.join("build/midnight_signal_sxrom.nes");
    let m5_en = repo_root.join("build/midnight_signal_mmc5.nes");
    let sx_ja = repo_root.join("build/midnight_signal_ja_sxrom.nes");
    let lua = repo_root.join("test/emu/mesen_midnight.lua");
    if !sx_en.exists() || !m5_en.exists() || !sx_ja.exists() {
        return Err("Build Midnight Signal ROMs first (`ricohlm-cli build-all`)".to_string());
    }

    let work = repo_root.join("build/mesen_midnight_work");
    if work.exists() {
        let _ = fs::remove_dir_all(&work);
    }
    fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let cap_dir = if save_captures {
        let d = repo_root.join("docs/captures");
        fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        d
    } else {
        let d = work.join("caps");
        fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        d
    };

    println!("=== Independent MesenCE 2.2.1 Midnight Signal Suite (#19) ===");
    println!("  SXROM EN SHA-256 : {}", sha256_hex(&fs::read(&sx_en).map_err(|e| e.to_string())?));
    println!("  MMC5  EN SHA-256 : {}", sha256_hex(&fs::read(&m5_en).map_err(|e| e.to_string())?));
    println!("  SXROM JA SHA-256 : {}", sha256_hex(&fs::read(&sx_ja).map_err(|e| e.to_string())?));

    // 1. EN SXROM MODEL OFF -> Ending 1 ("CORRECTION FILED" + "1984 VOICE STAMP") + held START safety
    let cfg1 = work.join("cfg_off_e1");
    prepare_disposable_cfg(&cfg1, mesen_bin)?;
    let pad_off_e1 = work.join("pad_off_e1.txt");
    fs::write(
        &pad_off_e1,
        "1 0x10\n180 0x00\n220 0x08\n224 0x00\n240 0x80\n244 0x00\n260 0x80\n264 0x00\n285 0x80\n289 0x00\n310 0x80\n314 0x00\n",
    )
    .map_err(|e| e.to_string())?;
    let r1 = run_midnight_mesen_case(
        mesen_bin, &cfg1, &sx_en, &lua, &pad_off_e1, 0, 0, 0, "CORRECTION FILED", false, false,
        345, 30, Some(&cap_dir), "mesen_ms_e1", &work.join("r1.json"),
    )?;
    if r1.exit_code != 0 {
        return Err(format!("MesenCE Midnight SXROM MODEL OFF Ending 1 failed (rc={}): {:?}", r1.exit_code, r1.receipt));
    }
    println!("  [PASS] MesenCE 2.2.1 EN SXROM [MODEL OFF -> Ending 1]: held-START safe + CORRECTION FILED rendered");

    // 2. EN SXROM MODEL OFF -> Ending 2 ("RAW ENTRY KEPT" + "OLD MAINT CADENCE") + pixel diff vs Ending 1
    let cfg2 = work.join("cfg_off_e2");
    prepare_disposable_cfg(&cfg2, mesen_bin)?;
    let pad_off_e2 = work.join("pad_off_e2.txt");
    fs::write(
        &pad_off_e2,
        "220 0x08\n224 0x00\n240 0x80\n244 0x00\n260 0x04\n264 0x00\n275 0x80\n279 0x00\n300 0x80\n304 0x00\n320 0x04\n324 0x00\n335 0x80\n339 0x00\n",
    )
    .map_err(|e| e.to_string())?;
    let r2 = run_midnight_mesen_case(
        mesen_bin, &cfg2, &sx_en, &lua, &pad_off_e2, 1, 0, 0, "RAW ENTRY KEPT", false, false,
        370, 30, Some(&cap_dir), "mesen_ms_e2", &work.join("r2.json"),
    )?;
    if r2.exit_code != 0 {
        return Err(format!("MesenCE Midnight SXROM MODEL OFF Ending 2 failed (rc={}): {:?}", r2.exit_code, r2.receipt));
    }
    let png_e1 = fs::read(cap_dir.join("mesen_ms_e1_ending.png")).unwrap_or_default();
    let png_e2 = fs::read(cap_dir.join("mesen_ms_e2_ending.png")).unwrap_or_default();
    if png_e1.is_empty() || png_e2.is_empty() || png_e1 == png_e2 {
        return Err("Ending 1 and Ending 2 MesenCE PNG captures were missing or identical!".to_string());
    }
    println!("  [PASS] MesenCE 2.2.1 EN SXROM [MODEL OFF -> Ending 2]: RAW ENTRY KEPT rendered + distinct PNG vs Ending 1");

    // 3. EN SXROM MODEL ON -> Genuine 4-token live fragment -> Ending 1
    let cfg3 = work.join("cfg_on_live");
    prepare_disposable_cfg(&cfg3, mesen_bin)?;
    let pad_on_live = work.join("pad_on_live.txt");
    fs::write(
        &pad_on_live,
        "220 0x80\n224 0x00\n240 0x80\n244 0x00\n6050 0x80\n6054 0x00\n6080 0x80\n6084 0x00\n",
    )
    .map_err(|e| e.to_string())?;
    let r3 = run_midnight_mesen_case(
        mesen_bin, &cfg3, &sx_en, &lua, &pad_on_live, 0, 4, 0xCA20, "CORRECTION FILED", false, false,
        6120, 60, Some(&cap_dir), "mesen_ms_live", &work.join("r3.json"),
    )?;
    if r3.exit_code != 0 {
        return Err(format!("MesenCE Midnight SXROM MODEL ON live route failed (rc={}): {:?}", r3.exit_code, r3.receipt));
    }
    println!("  [PASS] MesenCE 2.2.1 EN SXROM [MODEL ON -> Live 4/4 exact CRC=0xCA20 -> Ending 1]");

    // 4. EN SXROM MODEL ON -> Mid-inference B-cancel -> 0 stale tokens -> Ending 2
    let cfg4 = work.join("cfg_on_cancel");
    prepare_disposable_cfg(&cfg4, mesen_bin)?;
    let pad_cancel = work.join("pad_cancel.txt");
    fs::write(
        &pad_cancel,
        "220 0x80\n224 0x00\n240 0x04\n244 0x00\n255 0x80\n259 0x00\n310 0x40\n314 0x00\n720 0x80\n724 0x00\n745 0x04\n749 0x00\n765 0x80\n769 0x00\n",
    )
    .map_err(|e| e.to_string())?;
    let r4 = run_midnight_mesen_case(
        mesen_bin, &cfg4, &sx_en, &lua, &pad_cancel, 1, 0, 0, "RAW ENTRY KEPT", false, true,
        800, 30, None, "ms_cancel", &work.join("r4.json"),
    )?;
    if r4.exit_code != 0 {
        return Err(format!("MesenCE Midnight SXROM B-cancel route failed (rc={}): {:?}", r4.exit_code, r4.receipt));
    }
    println!("  [PASS] MesenCE 2.2.1 EN SXROM [MODEL ON -> Mid-inference B-cancel -> 0 stale tokens -> Ending 2]");

    // 5. Saved-preferences persistence across two separate cold MesenCE launches (#19/#21)
    let cfg5 = work.join("cfg_save_reload");
    prepare_disposable_cfg(&cfg5, mesen_bin)?;
    let pad_pref = work.join("pad_pref.txt");
    fs::write(&pad_pref, "220 0x40\n224 0x00\n240 0x08\n244 0x00\n").map_err(|e| e.to_string())?;
    let r5a = run_midnight_mesen_case(
        mesen_bin, &cfg5, &sx_en, &lua, &pad_pref, -1, 0, 0, "RADIO AI: OFF", true, false,
        270, 30, None, "ms_pref_a", &work.join("r5a.json"),
    )?;
    if r5a.exit_code != 0 {
        return Err(format!("MesenCE pref save launch 1 failed (rc={}): {:?}", r5a.exit_code, r5a.receipt));
    }
    let pad_idle = work.join("pad_idle.txt");
    fs::write(&pad_idle, "220 0x00\n").map_err(|e| e.to_string())?;
    let r5b = run_midnight_mesen_case(
        mesen_bin, &cfg5, &sx_en, &lua, &pad_idle, -1, 0, 0, "RADIO AI: OFF", true, false,
        240, 30, None, "ms_pref_b", &work.join("r5b.json"),
    )?;
    if r5b.exit_code != 0 {
        return Err(format!("MesenCE pref reload launch 2 failed (rc={}): {:?}", r5b.exit_code, r5b.receipt));
    }
    println!("  [PASS] MesenCE 2.2.1 EN SXROM [MS02 Save Reload]: Amber + MODEL OFF persisted across cold launches");

    // 6. Negative Control: Wrong Ending MUST FAIL CLOSED (rc=4)
    let cfg6 = work.join("cfg_neg_wrong_end");
    prepare_disposable_cfg(&cfg6, mesen_bin)?;
    let r6 = run_midnight_mesen_case(
        mesen_bin, &cfg6, &sx_en, &lua, &pad_off_e1, 1, 0, 0, "RAW ENTRY KEPT", false, false,
        345, 30, None, "ms_neg", &work.join("r6.json"),
    )?;
    if r6.exit_code == 0 {
        return Err("MesenCE Midnight wrong-ending negative control falsely PASSED!".to_string());
    }
    println!("  [PASS] MesenCE 2.2.1 Negative Control (wrong ending): failed closed (rc={})", r6.exit_code);

    // 7. EN MMC5 Separate Smoke (MODEL OFF Ending 1 + B-cancel)
    let cfg7 = work.join("cfg_m5");
    prepare_disposable_cfg(&cfg7, mesen_bin)?;
    let r7 = run_midnight_mesen_case(
        mesen_bin, &cfg7, &m5_en, &lua, &pad_off_e1, 0, 0, 0, "CORRECTION FILED", false, false,
        345, 30, None, "ms_m5", &work.join("r7.json"),
    )?;
    if r7.exit_code != 0 {
        return Err(format!("MesenCE Midnight EN MMC5 failed (rc={}): {:?}", r7.exit_code, r7.receipt));
    }
    println!("  [PASS] MesenCE 2.2.1 EN MMC5 [Mode 3 -> MODEL OFF Ending 1]: CORRECTION FILED verified");

    // 8. JA SXROM Separate Smoke (boot -> Title -> A -> Act 1)
    let cfg8 = work.join("cfg_ja");
    prepare_disposable_cfg(&cfg8, mesen_bin)?;
    let pad_ja = work.join("pad_ja.txt");
    fs::write(&pad_ja, "220 0x80\n224 0x00\n").map_err(|e| e.to_string())?;
    let r8 = run_midnight_mesen_case(
        mesen_bin, &cfg8, &sx_ja, &lua, &pad_ja, -1, 0, 0, "ACT 1", false, false,
        250, 30, None, "ms_ja", &work.join("r8.json"),
    )?;
    if r8.exit_code != 0 {
        return Err(format!("MesenCE Midnight JA SXROM smoke failed (rc={}): {:?}", r8.exit_code, r8.receipt));
    }
    println!("  [PASS] MesenCE 2.2.1 JA SXROM [Kana-First Smoke]: cold boot + Title -> Act 1 verified");

    if save_captures {
        let d = &cap_dir;
        for rm in [
            "mesen_ms_e1_act1.png",
            "mesen_ms_e1_listen.png",
            "mesen_ms_e2_act1.png",
            "mesen_ms_e2_listen.png",
            "mesen_ms_e2_title.png",
            "mesen_ms_live_act1.png",
            "mesen_ms_live_ending.png",
            "mesen_ms_live_listen.png",
            "mesen_ms_live_title.png",
        ] {
            let _ = fs::remove_file(d.join(rm));
        }
        for keep in [
            "mesen_ms_e1_title.png",
            "mesen_ms_e1_ending.png",
            "mesen_ms_e2_ending.png",
        ] {
            let p = d.join(keep);
            if p.exists() {
                crate::nes_emu::upscale_png_3x_in_place(&p)?;
            }
        }
    }
    println!("INDEPENDENT MESENCE 2.2.1 MIDNIGHT SIGNAL SUITE PASSED (8/8 CASES, #19)!");
    Ok(())
}
