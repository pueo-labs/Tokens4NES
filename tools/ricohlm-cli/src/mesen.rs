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
        // Remove the intermediate terminal_before captures so docs/captures only stores crisp inspector + live terminal
        if let Some(ref d) = cap_dir_opt {
            let _ = fs::remove_file(d.join("mesen_sxrom_terminal_before.png"));
            let _ = fs::remove_file(d.join("mesen_mmc5_terminal_before.png"));
        }
    }
    println!("INDEPENDENT MESENCE 2.2.1 SUITE PASSED (SXROM + FIXED MMC5 + 6/6 NEGATIVE CONTROLS)!");
    Ok(())
}
