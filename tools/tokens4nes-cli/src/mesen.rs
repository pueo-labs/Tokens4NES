//! Independent MesenCE 2.2.1 Runner (Issue #5, pure Rust, kept outside normal build).
//!
//! Invokes a pinned local MesenCE 2.2.1 binary (--testrunner) with a disposable settings
//! directory (AllowIoOsAccess=true, Port1=NesController) running the one generic driver,
//! test/emu/mesen_driver.lua. Case logic and verdicts live in mesen_cases.rs.
//! Verifies BOTH tokens4nes_sxrom.nes AND tokens4nes_mmc5.nes in separate token-only and
//! controller modes, plus all 6 mandatory fail-closed negative controls.

use crate::nes2::sha256_hex;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::mesen_cases::{Case, MidnightExpect, Script};
use crate::mesen_link::Link;
use crate::run_directory::RunDirectory;

pub(crate) fn prepare_disposable_cfg(cfg: &Path, source: &Path) -> Result<(), String> {
    fs::create_dir(cfg).map_err(|e| format!("create {}: {e}", cfg.display()))?;
    let binary = cfg.join("Mesen");
    fs::copy(source, &binary).map_err(|e| format!(
        "Cannot stage the MesenCE standalone executable from {}: {e}", source.display()
    ))?;
    // The driver blocks inside frame callbacks while Rust judges the frame. MesenCE aborts a
    // callback after ScriptTimeout seconds (default 1), which a loaded host can exceed, so the
    // limit is raised; the --timeout wall clock still bounds every run.
    write_settings(cfg, "AllZeros")
}

fn write_settings(cfg: &Path, ram: &str) -> Result<(), String> {
    let settings = serde_json::json!({
        "Debug":{"ScriptWindow":{"AllowIoOsAccess":true,"ScriptTimeout":3600}},
        "Nes":{"Port1":{"Type":"NesController"},"RamPowerOnState":ram}
    }).to_string();
    fs::write(cfg.join("settings.json"), settings).map_err(|e| e.to_string())
}

pub(crate) fn portable_command(cfg: &Path) -> Command {
    let mut command = Command::new(cfg.join("Mesen"));
    command.current_dir(cfg);
    for key in ["HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "APPDATA", "LOCALAPPDATA", "TMPDIR", "DOTNET_BUNDLE_EXTRACT_BASE_DIR"] {
        command.env(key, cfg);
    }
    command
}

fn publish_captures(root: &Path, captures: &Path, names: &[&str]) -> Result<(), String> {
    let gallery = root.join("docs/captures");
    fs::create_dir_all(&gallery).map_err(|e| e.to_string())?;
    let staged = RunDirectory::create(&gallery)?;
    for name in names {
        let output = staged.0.join(name);
        fs::copy(captures.join(name), &output).map_err(|e| format!("stage {name}: {e}"))?;
        crate::nes_emu::upscale_png_3x_in_place(&output)?;
    }
    for name in names {
        fs::rename(staged.0.join(name), gallery.join(name)).map_err(|e| format!("publish {name}: {e}"))?;
    }
    Ok(())
}

struct MesenRun {
    exit_code: i32,
    receipt: String,
    observed: Option<KitObservation>,
    rom_sha: String,
}

struct KitObservation {
    reason: String,
    frames: u32,
    count: usize,
    tokens: Vec<(usize, usize, u16)>,
}

impl KitObservation {
    fn parse(detail: &str, mode: &str, verdict: &str) -> Result<Self, String> {
        let mut lines = detail.lines();
        if [lines.next(), lines.next(), lines.next()] != [Some("kit-observation-v1"), Some(mode), Some(verdict)] {
            return Err(format!("Invalid kit observation for {mode}"));
        }
        let reason = lines.next().ok_or("missing kit reason")?.to_string();
        let frames = lines.next().and_then(|n| n.parse().ok()).ok_or("missing kit frame")?;
        let count = lines.next().and_then(|n| n.parse().ok()).ok_or("missing kit count")?;
        let mut tokens = Vec::new();
        for line in lines {
            let fields: Vec<_> = line.split_whitespace().collect();
            let [pos, id, crc, "1", "0"] = fields.as_slice() else {
                return Err(format!("unhealthy or malformed kit token: {line}"));
            };
            tokens.push((pos.parse().map_err(|_| "bad position")?, id.parse().map_err(|_| "bad token")?,
                u16::from_str_radix(crc, 16).map_err(|_| "bad CRC")?));
        }
        Ok(Self { reason, frames, count, tokens })
    }
}

fn read_case_result(
    receipt: &Path, code: i32, mode: &str, case: &str, rom: &Path, sha: &str,
) -> Result<MesenRun, String> {
    let detail = fs::read_to_string(receipt)
        .map_err(|e| format!("Missing Mesen case receipt {} (exit {code}): {e}", receipt.display()))?;
    let proof = fs::read_to_string(receipt.with_extension("proof"))
        .map_err(|e| format!("Missing Mesen case identity for {case}: {e}"))?;
    // Fixed-order, newline-delimited fields from the emulator callback.
    let fields: Vec<_> = proof.lines().collect();
    let verdict = if code == 0 { "pass" } else { "fail" };
    if fields.len() != 6
        || fields[..4] != ["mesen-case-v1", mode, case, verdict]
        || Path::new(fields[4]) != rom || fields[5] != sha
    {
        return Err(format!("Mesen case identity mismatch for {case}: {fields:?}"));
    }
    let observed = if mode.starts_with("kit-") {
        Some(KitObservation::parse(&detail, mode, verdict)?)
    } else {
        None
    };
    Ok(MesenRun { exit_code: code, receipt: detail, observed, rom_sha: sha.to_string() })
}

pub(crate) fn stage_rom(cfg: &Path, rom: &Path) -> Result<(PathBuf, String), String> {
    let bytes = fs::read(rom).map_err(|e| format!("read {}: {e}", rom.display()))?;
    crate::nes2::require_ntsc(&bytes)?;
    let hash = sha256_hex(&bytes);
    let path = cfg.join(format!("{hash}.nes"));
    fs::write(&path, bytes).map_err(|e| format!("stage {}: {e}", path.display()))?;
    Ok((path, hash))
}

#[allow(clippy::too_many_arguments)]
fn run_mesen_case(
    source: &Path,
    rom_path: &Path,
    script: Script,
    mode: &str,
    expect_file: &Path,
    input_file: Option<&Path>,
    max_frames: u32,
    timeout_sec: u32,
    cap_dir: Option<&Path>,
    cap_pfx: &str,
    receipt_file: &Path,
) -> Result<MesenRun, String> {
    run_mesen_case_with_battery(source, rom_path, script, mode, expect_file, input_file,
        max_frames, timeout_sec, cap_dir, cap_pfx, receipt_file, None)
}

#[allow(clippy::too_many_arguments)]
fn run_mesen_case_with_battery(
    source: &Path,
    rom_path: &Path,
    script: Script,
    mode: &str,
    expect_file: &Path,
    input_file: Option<&Path>,
    max_frames: u32,
    timeout_sec: u32,
    cap_dir: Option<&Path>,
    cap_pfx: &str,
    receipt_file: &Path,
    battery: Option<&[u8]>,
) -> Result<MesenRun, String> {
    let cfg_dir = receipt_file.with_extension("profile");
    prepare_disposable_cfg(&cfg_dir, source)?;
    if receipt_file.exists() {
        return Err(format!("Case receipt path already occupied: {}", receipt_file.display()));
    }
    let (abs_rom, sha) = stage_rom(&cfg_dir, rom_path)?;
    if let Some(bytes) = battery {
        if bytes.len() != 32768 { return Err("invalid SXROM battery length".into()); }
        let saves = cfg_dir.join("Saves");
        fs::create_dir_all(&saves).map_err(|e| e.to_string())?;
        fs::write(saves.join(format!("{sha}.sav")), bytes).map_err(|e| e.to_string())?;
    }
    let case = Case {
        mode: mode.into(),
        expect: expect_file.to_path_buf(),
        input: input_file.map(Path::to_path_buf),
        max_frames,
        cap_dir: cap_dir.map(Path::to_path_buf),
        cap_pfx: cap_pfx.into(),
        scratch: cfg_dir.clone(),
        midnight: None,
    };
    execute(&cfg_dir, &abs_rom, &sha, timeout_sec, script, &case, receipt_file)
}

/// Run one case through the generic driver, then write its receipt and identity
/// proof exactly where the per-test scripts used to.
fn execute(
    cfg_dir: &Path, rom: &Path, sha: &str, timeout_sec: u32, script: Script, case: &Case, receipt_file: &Path,
) -> Result<MesenRun, String> {
    let mut cmd = portable_command(cfg_dir);
    cmd.arg("--testrunner")
        .arg(format!("--timeout={timeout_sec}"))
        .arg(rom)
        .env("SDL_AUDIODRIVER", "dummy")
        .env("SDL_VIDEODRIVER", "dummy");
    let mut link = Link::launch(cmd, cfg_dir, receipt_file)?;
    let verdict = match crate::mesen_cases::run(script, &mut link, case) {
        Ok(verdict) => verdict,
        Err(err) => {
            let recent = link.transcript().iter().rev().take(6).rev().cloned().collect::<Vec<_>>().join("; ");
            let _ = link.stop(70);
            return Err(format!("{} ({script:?}): {err} [last commands: {recent}]", case.cap_pfx));
        }
    };
    let loaded = link.rom_path()?;
    let code = link.stop(verdict.code)?;
    if code != verdict.code {
        return Err(format!("{}: MesenCE exited {code} after the case requested {}", case.cap_pfx, verdict.code));
    }
    fs::write(receipt_file, &verdict.receipt).map_err(|e| format!("write receipt: {e}"))?;
    let outcome = if code == 0 { "pass" } else { "fail" };
    fs::write(receipt_file.with_extension("proof"),
        format!("mesen-case-v1\n{}\n{}\n{outcome}\n{loaded}\n{sha}\n", case.mode, case.cap_pfx))
        .map_err(|e| format!("write proof: {e}"))?;
    read_case_result(receipt_file, code, &case.mode, &case.cap_pfx, rom, sha)
}

pub fn check_packed_head(root: &Path, binary: &Path, rom: &Path, width: usize, wrong: bool) -> Result<(), String> {
    let scratch = RunDirectory::create(&root.join("build"))?;
    let mode = format!("head-{width}-{}", if wrong { "wrong" } else { "exact" });
    let receipt = scratch.0.join("receipt");
    let r = run_mesen_case(binary, rom, Script::PackedHead,
        &mode, &receipt, None, 2000, 60, None, &mode, &receipt)?;
    let (code, detail) = if wrong { (3, "wrong accumulator 511") } else { (0, "512 exact accumulators") };
    if r.exit_code != code || r.receipt.trim() != detail {
        return Err(format!("{mode}: exit {} reported {}", r.exit_code, r.receipt));
    }
    println!("Independent {mode} {} {detail}", r.rom_sha);
    Ok(())
}

pub fn run_mesen_suite(
    repo_root: &Path,
    mesen_bin: &Path,
    save_captures: bool,
) -> Result<(), String> {
    if !mesen_bin.exists() {
        return Err(format!("MesenCE binary not found: {}", mesen_bin.display()));
    }
    let sxrom = repo_root.join("build/tokens4nes_sxrom.nes");
    let mmc5 = repo_root.join("build/tokens4nes_mmc5.nes");
    let lua = Script::Verify;
    if !sxrom.exists() || !mmc5.exists() {
        return Err("Build tokens4nes_sxrom.nes and tokens4nes_mmc5.nes first (`tokens4nes-cli build-all`)".to_string());
    }

    let scratch = RunDirectory::create(&repo_root.join("build"))?;
    let work = &scratch.0;

    let (sxrom, sx_sha) = stage_rom(work, &sxrom)?;
    let (mmc5, m5_sha) = stage_rom(work, &mmc5)?;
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

    println!("=== Independent MesenCE 2.2.1 Strict Verification Suite (#5) ===");
    println!("  SXROM SHA-256 : {}", sx_sha);
    println!("  MMC5  SHA-256 : {}", m5_sha);

    let cap_dir = work.join("caps");
    fs::create_dir(&cap_dir).map_err(|e| e.to_string())?;

    // 1. SXROM token-only
    let r1 = run_mesen_case(
        mesen_bin, &sxrom, lua, "token-only", &expect4, None, 6000, 45, None, "sx_t",
        &work.join("r_sx_tok.json"),
    )?;
    if r1.exit_code != 0 {
        return Err(format!("MesenCE SXROM token-only FAILED (rc={}): {:?}", r1.exit_code, r1.receipt));
    }
    println!("  [PASS] MesenCE 2.2.1 SXROM [token-only]: 4/4 greedy tokens exact (rc=0)");

    // 2. FIXED MMC5 token-only
    let r2 = run_mesen_case(
        mesen_bin, &mmc5, lua, "token-only", &expect4, None, 6000, 45, None, "m5_t",
        &work.join("r_m5_tok.json"),
    )?;
    if r2.exit_code != 0 {
        return Err(format!("MesenCE MMC5 token-only FAILED (rc={}): {:?}", r2.exit_code, r2.receipt));
    }
    println!("  [PASS] MesenCE 2.2.1 MMC5  [token-only]: 4/4 greedy tokens exact (Mode 3 boot fix proven!, rc=0)");

    // 3. SXROM controller mode (Terminal -> Inspector w/ live Top-4 -> Amber -> Terminal w/ live text)
    let r3 = run_mesen_case(
        mesen_bin, &sxrom, lua, "controller", &expect4, Some(&pad_sx), 6000, 45,
        Some(&cap_dir), "mesen_sxrom", &work.join("r_sx_ctrl.json"),
    )?;
    if r3.exit_code != 0 {
        return Err(format!("MesenCE SXROM controller FAILED (rc={}): {:?}", r3.exit_code, r3.receipt));
    }
    println!("  [PASS] MesenCE 2.2.1 SXROM [controller]: 4/4 tokens + visible Terminal->Inspector->Terminal + Amber (rc=0)");

    // 4. FIXED MMC5 controller mode
    let r4 = run_mesen_case(
        mesen_bin, &mmc5, lua, "controller", &expect4, Some(&pad_m5), 6000, 45,
        Some(&cap_dir), "mesen_mmc5", &work.join("r_m5_ctrl.json"),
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
        mesen_bin, &sxrom, lua, "token-only", &bad_crc, None, 6000, 30, None, "n1",
        &work.join("r_n1.json"),
    )?;
    if n1.exit_code != 3 {
        return Err(format!("Mesen case n1 expected exit 3, observed {}: {}", n1.exit_code, n1.receipt));
    }
    println!("  [PASS] MesenCE Neg 1 (wrong CRC) failed closed (rc={})", n1.exit_code);

    // Neg 2: Swapped rows
    let swapped = work.join("swapped.txt");
    fs::write(&swapped, "1 407 0x7FEE\n0 403 0x4096\n2 261 0xEB53\n3 378 0x516D\n").map_err(|e| e.to_string())?;
    let n2 = run_mesen_case(
        mesen_bin, &sxrom, lua, "token-only", &swapped, None, 6000, 30, None, "n2",
        &work.join("r_n2.json"),
    )?;
    if n2.exit_code != 3 {
        return Err(format!("Mesen case n2 expected exit 3, observed {}: {}", n2.exit_code, n2.receipt));
    }
    println!("  [PASS] MesenCE Neg 2 (swapped rows) failed closed (rc={})", n2.exit_code);

    // Neg 3: Frame timeout (500 frames < 4352 frames)
    let n3 = run_mesen_case(
        mesen_bin, &sxrom, lua, "token-only", &expect4, None, 500, 30, None, "n3",
        &work.join("r_n3.json"),
    )?;
    if n3.exit_code != 6 {
        return Err(format!("Mesen case n3 expected exit 6, observed {}: {}", n3.exit_code, n3.receipt));
    }
    println!("  [PASS] MesenCE Neg 3 (frame timeout) failed closed (rc={})", n3.exit_code);

    // Neg 4: Missing/unreadable pad file in controller mode
    let missing_pad = work.join("does_not_exist.txt");
    let n4 = run_mesen_case(
        mesen_bin, &sxrom, lua, "controller", &expect4, Some(&missing_pad), 6000, 20, None, "n4",
        &work.join("r_n4.json"),
    )?;
    if n4.exit_code != 2 {
        return Err(format!("Mesen case n4 expected exit 2, observed {}: {}", n4.exit_code, n4.receipt));
    }
    println!("  [PASS] MesenCE Neg 4 (missing pad file in controller mode) failed closed (rc={})", n4.exit_code);

    // Neg 5: Malformed pad file in controller mode
    let bad_pad = work.join("malformed_pad.txt");
    fs::write(&bad_pad, "not_a_frame garbage\n").map_err(|e| e.to_string())?;
    let n5 = run_mesen_case(
        mesen_bin, &sxrom, lua, "controller", &expect4, Some(&bad_pad), 6000, 20, None, "n5",
        &work.join("r_n5.json"),
    )?;
    if n5.exit_code != 2 {
        return Err(format!("Mesen case n5 expected exit 2, observed {}: {}", n5.exit_code, n5.receipt));
    }
    println!("  [PASS] MesenCE Neg 5 (malformed pad file in controller mode) failed closed (rc={})", n5.exit_code);

    // Neg 6: Valid no-Select pad plan (UP press+release only; all 4 tokens still match!) MUST FAIL controller verdict!
    let no_sel_pad = work.join("no_select_pad.txt");
    fs::write(&no_sel_pad, "250 0x08\n254 0x00\n").map_err(|e| e.to_string())?;
    // The cart keeps generating, so the verdict must land after the fourth token and before
    // a fifth. Derive the window from the measured token-only run instead of a fixed frame,
    // so a faster kernel cannot turn this control into an extra-token failure.
    let fourth = last_token_frame(&r1.receipt)
        .ok_or_else(|| format!("token-only receipt has no token frames: {}", r1.receipt))?;
    let n6_frames = fourth + 240;
    let n6 = run_mesen_case(
        mesen_bin, &sxrom, lua, "controller", &expect4, Some(&no_sel_pad), n6_frames, 45, None, "n6",
        &work.join("r_n6.json"),
    )?;
    if n6.exit_code != 5 {
        return Err(format!("Mesen case n6 expected exit 5, observed {}: {}", n6.exit_code, n6.receipt));
    }
    println!(
        "  [PASS] MesenCE Neg 6 (valid no-Select plan despite 4/4 matching tokens) failed controller verdict (rc={})",
        n6.exit_code
    );

    verify_stock_editor(repo_root, mesen_bin, work, &sxrom, &mmc5)?;
    verify_story_cards(repo_root, mesen_bin, work, &sxrom, &mmc5)?;

    if save_captures {
        publish_captures(repo_root, &cap_dir, &[
            "mesen_sxrom_terminal.png", "mesen_sxrom_inspector.png",
            "mesen_mmc5_terminal.png", "mesen_mmc5_inspector.png",
        ])?;
    }
    println!("INDEPENDENT MESENCE 2.2.1 SUITE PASSED (SXROM + FIXED MMC5 + 6/6 NEGATIVE CONTROLS)!");
    Ok(())
}

fn verify_stock_editor(root: &Path, mesen: &Path, work: &Path, sxrom: &Path, mmc5: &Path) -> Result<(), String> {
    use std::fmt::Write;
    let tok = crate::ref_model::Tokenizer::load(&root.join("models/tok512.bin"))?;
    let mut model = crate::ref_model::IntTransformer::load(&root.join("tables"))?;
    let mut damaged = fs::read(sxrom).map_err(|e| e.to_string())?;
    let first_merge_pointer = 16 + 22 * 16384 + 512;
    *damaged.get_mut(first_merge_pointer).ok_or("missing Bank 22")? ^= 1;
    let broken_rom = work.join("bad-encoder-index.nes");
    fs::write(&broken_rom, damaged).map_err(|e| e.to_string())?;
    let cold = crate::nes_emu::run_nes_rom(&broken_rom, crate::nes_emu::RunConfig {
        max_frames: 350, ..Default::default()
    })?;
    if cold.selftest != 2 {
        return Err(format!("damaged Bank 22 produced cold self-test {}", cold.selftest));
    }
    let script = Script::StockEditor;
    for (name, rom, wrong) in [("sx-editor", sxrom, false), ("m5-editor", mmc5, false), ("sx-bad-id", sxrom, true)] {
        let mut fixture = String::new();
        for prompt in ["A", "Ab", "Ab#"] {
            let mut ids = tok.encode(prompt, true, false);
            let (_, next, crc) = model.expected_tuples(&ids, 1)[0];
            let visible = format!("{prompt}{}", tok.decode(*ids.last().unwrap(), usize::from(next)));
            if wrong && prompt == "A" { ids[1] ^= 1; }
            let list = ids.iter().map(usize::to_string).collect::<Vec<_>>().join(" ");
            writeln!(fixture, "{prompt}|{list}|{next}|{crc}|{visible}").unwrap();
        }
        let expect = work.join(format!("{name}-expected.txt"));
        fs::write(&expect, fixture).map_err(|e| e.to_string())?;
        let run = run_mesen_case(mesen, rom, script, "stock-editor", &expect, None, 18000,
            120, None, name, &work.join(format!("{name}.txt")))?;
        let (code, reason) = if wrong { (3, "prompt ID mismatch: A") } else { (0, "stock editor passed") };
        if run.exit_code != code || run.receipt.lines().next() != Some(reason) {
            return Err(format!("{name} ({}): {}", run.exit_code, run.receipt));
        }
        println!("  [PASS] {name} MesenCE 2.2.1 {} {}", run.rom_sha, run.receipt.trim());
    }
    Ok(())
}

pub fn run_story_cards(root: &Path, mesen: &Path) -> Result<(), String> {
    let scratch = RunDirectory::create(&root.join("build"))?;
    let (sx, _) = stage_rom(&scratch.0, &root.join("build/tokens4nes_sxrom.nes"))?;
    let (m5, _) = stage_rom(&scratch.0, &root.join("build/tokens4nes_mmc5.nes"))?;
    verify_story_cards(root, mesen, &scratch.0, &sx, &m5)
}

fn verify_story_cards(
    root: &Path,
    mesen: &Path,
    work: &Path,
    sxrom: &Path,
    mmc5: &Path,
) -> Result<(), String> {
    use std::fmt::Write;
    let tok = crate::ref_model::Tokenizer::load(&root.join("models/tok512.bin"))?;
    let mut model = crate::ref_model::IntTransformer::load(&root.join("tables"))?;
    for (name, rom) in [("sx", sxrom), ("m5", mmc5)] {
        for (scene, prompt) in [
            ("sky", "The bird flew"),
            ("sea", "The fish swam"),
            ("wrong", "The bird flew"),
        ] {
            if name == "m5" && scene == "wrong" {
                continue;
            }
            let initial = tok.encode(prompt, true, false);
            let mut context = initial.clone();
            let mut phrase = String::new();
            let mut fixture = format!("{prompt}\n");
            for (_, id, crc) in model.expected_tuples(&initial, 20) {
                phrase.push_str(&tok.decode(*context.last().unwrap(), usize::from(id)));
                context.push(usize::from(id));
                let expected_id = if scene == "wrong" && context.len() == initial.len() + 1 {
                    id ^ 1
                } else {
                    id
                };
                writeln!(fixture, "{expected_id} {crc}").unwrap();
                if phrase.contains('.') {
                    break;
                }
            }
            if !phrase.contains('.') || phrase.len() > 28 {
                return Err(format!("{scene}: missing bounded whole phrase: {phrase}"));
            }
            if context.len() > 13 {
                context.drain(1..context.len() - 12);
            }
            let (_, next, crc) = model.expected_tuples(&context, 1)[0];
            writeln!(fixture, "TEXT{phrase}").unwrap();
            writeln!(
                fixture,
                "RECALL {}",
                context
                    .iter()
                    .map(usize::to_string)
                    .collect::<Vec<_>>()
                    .join(" ")
            )
            .unwrap();
            writeln!(fixture, "NEXT {next} {crc}").unwrap();
            let mode = format!("card-{scene}");
            let id = format!("{name}-{mode}");
            let expected = work.join(format!("{id}-expected.txt"));
            fs::write(&expected, fixture).map_err(|e| e.to_string())?;
            let run = run_mesen_case(
                mesen,
                rom,
                Script::StoryCards,
                &mode,
                &expected,
                None,
                42000,
                220,
                None,
                &id,
                &work.join(format!("{id}.txt")),
            )?;
            let (code, reason) = if scene == "wrong" {
                (3, "wrong generated card token 1")
            } else {
                (0, "postcard kept and continued")
            };
            if run.exit_code != code || run.receipt.lines().next() != Some(reason) {
                return Err(format!("{id}: {}", run.receipt));
            }
            println!("  [PASS] {id} {} {}", run.rom_sha, run.receipt.trim());
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_midnight_mesen_case(
    cfg_dir: &Path,
    rom_path: &Path,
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
        return Err(format!("Case receipt path already occupied: {}", receipt_file.display()));
    }
    let (abs_rom, sha) = stage_rom(cfg_dir, rom_path)?;
    let case = Case {
        mode: "midnight".into(),
        expect: PathBuf::new(),
        input: Some(input_file.to_path_buf()),
        max_frames,
        cap_dir: cap_dir.map(Path::to_path_buf),
        cap_pfx: cap_pfx.into(),
        scratch: cfg_dir.to_path_buf(),
        midnight: Some(MidnightExpect {
            ending: exp_ending,
            tokens: exp_tokens,
            crc: exp_crc,
            text: exp_text.into(),
            amber: exp_amber,
            cancel: exp_cancel,
            trace: (exp_tokens > 0).then(|| receipt_file.with_file_name("answer-tokens.txt")),
            fragment: if exp_tokens > 0 {
                fs::read_to_string(receipt_file.with_file_name("answer-fragment.txt")).map_err(|e| e.to_string())?
            } else {
                String::new()
            },
        }),
    };
    execute(cfg_dir, &abs_rom, &sha, timeout_sec, Script::Midnight, &case, receipt_file)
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
    if !sx_en.exists() || !m5_en.exists() || !sx_ja.exists() {
        return Err("Build Midnight Signal ROMs first (`tokens4nes-cli build-all`)".to_string());
    }

    let scratch = RunDirectory::create(&repo_root.join("build"))?;
    let work = &scratch.0;
    let (sx_en, _) = stage_rom(work, &sx_en)?;
    let (m5_en, _) = stage_rom(work, &m5_en)?;
    let (sx_ja, ja_sha) = stage_rom(work, &sx_ja)?;
    let mut oracle = crate::ref_model::IntTransformer::load(&repo_root.join("tables"))?;
    let answer = oracle.expected_tuples(&crate::verify::MIDNIGHT_PROMPT_T0, 4);
    let trace: String = answer.iter()
        .map(|(pos, id, crc)| format!("{pos} {id} {crc}\n")).collect();
    fs::write(work.join("answer-tokens.txt"), trace).map_err(|e| e.to_string())?;
    // The listen screen must show the oracle's answer: the shortest prefix of the four tokens
    // whose decoded text has at least three visible characters.
    let tok = crate::ref_model::Tokenizer::load(&repo_root.join("models/tok512.bin"))?;
    let ids: Vec<usize> = answer.iter().map(|t| t.1 as usize).collect();
    let fragment = (1..=ids.len())
        .map(|n| tok.decode_ids(&ids[..n]).trim().to_string())
        .find(|text| text.chars().count() >= 3)
        .ok_or("Midnight oracle answer has fewer than three visible characters")?;
    fs::write(work.join("answer-fragment.txt"), &fragment).map_err(|e| e.to_string())?;
    let answer_crc = answer.last().map(|t| t.2).ok_or("empty Midnight oracle answer")?;
    let wrong_crc = answer_crc ^ 1;
    let cap_dir = work.join("caps");
    fs::create_dir(&cap_dir).map_err(|e| e.to_string())?;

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
        &cfg1, &sx_en, &pad_off_e1, 0, 0, 0, "CORRECTION FILED", false, false,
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
        &cfg2, &sx_en, &pad_off_e2, 1, 0, 0, "RAW ENTRY KEPT", false, false,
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
        &cfg3, &sx_en, &pad_on_live, 0, 4, answer_crc, "CORRECTION FILED", false, false,
        6120, 60, Some(&cap_dir), "mesen_ms_live", &work.join("r3.json"),
    )?;
    if r3.exit_code != 0 {
        return Err(format!("MesenCE Midnight SXROM MODEL ON live route failed (rc={}): {:?}", r3.exit_code, r3.receipt));
    }
    println!("  [PASS] EN SXROM live MesenCE 2.2.1 ROM {} {}", r3.rom_sha, r3.receipt.trim());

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
        &cfg4, &sx_en, &pad_cancel, 1, 0, 0, "RAW ENTRY KEPT", false, true,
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
        &cfg5, &sx_en, &pad_pref, -1, 0, 0, "RADIO AI: OFF", true, false,
        270, 30, None, "ms_pref_a", &work.join("r5a.json"),
    )?;
    if r5a.exit_code != 0 {
        return Err(format!("MesenCE pref save launch 1 failed (rc={}): {:?}", r5a.exit_code, r5a.receipt));
    }
    let pad_idle = work.join("pad_idle.txt");
    fs::write(&pad_idle, "220 0x00\n").map_err(|e| e.to_string())?;
    let r5b = run_midnight_mesen_case(
        &cfg5, &sx_en, &pad_idle, -1, 0, 0, "RADIO AI: OFF", true, false,
        240, 30, None, "ms_pref_b", &work.join("r5b.json"),
    )?;
    if r5b.exit_code != 0 {
        return Err(format!("MesenCE pref reload launch 2 failed (rc={}): {:?}", r5b.exit_code, r5b.receipt));
    }
    println!("  [PASS] MesenCE 2.2.1 EN SXROM [MS02 Save Reload]: Amber + MODEL OFF persisted across cold launches");

    let cold_cfg = work.join("cfg_pref_control");
    prepare_disposable_cfg(&cold_cfg, mesen_bin)?;
    write_settings(&cold_cfg, "Random")?;
    let cold = run_midnight_mesen_case(
        &cold_cfg, &sx_en, &pad_idle, -1, 0, 0, "RADIO AI: ON", false, false,
        240, 30, None, "ms_pref_cold", &work.join("cold.json"),
    )?;
    if cold.exit_code != 0 {
        return Err(format!("Fresh Mesen case inherited preferences: {}", cold.receipt));
    }

    // 6. Negative Control: Wrong Ending MUST FAIL CLOSED (rc=4)
    let cfg6 = work.join("cfg_neg_wrong_end");
    prepare_disposable_cfg(&cfg6, mesen_bin)?;
    let r6 = run_midnight_mesen_case(
        &cfg6, &sx_en, &pad_off_e1, 1, 0, 0, "RAW ENTRY KEPT", false, false,
        345, 30, None, "ms_neg", &work.join("r6.json"),
    )?;
    if r6.exit_code != 4 {
        return Err(format!("Mesen case r6 expected exit 4, observed {}: {}", r6.exit_code, r6.receipt));
    }
    println!("  [PASS] MesenCE 2.2.1 Negative Control (wrong ending): failed closed (rc={})", r6.exit_code);

    // 7. EN MMC5 Separate Smoke (MODEL OFF Ending 1 + B-cancel)
    let cfg7 = work.join("cfg_m5");
    prepare_disposable_cfg(&cfg7, mesen_bin)?;
    let r7 = run_midnight_mesen_case(
        &cfg7, &m5_en, &pad_off_e1, 0, 0, 0, "CORRECTION FILED", false, false,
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
        &cfg8, &sx_ja, &pad_ja, -1, 0, 0, "ACT 1", false, false,
        250, 30, None, "ms_ja", &work.join("r8.json"),
    )?;
    if r8.exit_code != 0 {
        return Err(format!("MesenCE Midnight JA SXROM smoke failed (rc={}): {:?}", r8.exit_code, r8.receipt));
    }
    println!("  [PASS] MesenCE 2.2.1 JA SXROM [Kana-First Smoke]: cold boot + Title -> Act 1 verified");

    for (case, pads, ending, count, crc, tiles, cancel, frames, code) in [
        ("ja_live", &pad_on_live, 0, 4, answer_crc, "tiles:9F9493", false, 6120, 0),
        ("ja_cancel", &pad_cancel, 1, 0, 0, "tiles:8B8CAF85", true, 800, 0),
        ("ja_wrong_crc", &pad_on_live, 0, 4, wrong_crc, "tiles:9F9493", false, 6120, 3),
    ] {
        let cfg = work.join(case);
        prepare_disposable_cfg(&cfg, mesen_bin)?;
        let result = run_midnight_mesen_case(&cfg, &sx_ja, pads, ending, count, crc,
            tiles, false, cancel, frames, 90, Some(&cap_dir), case, &work.join(format!("{case}.json")))?;
        if result.exit_code != code || (code == 3 && !result.receipt.contains(&format!("final CRC mismatch: got 0x{answer_crc:04X} expected 0x{wrong_crc:04X}"))) {
            return Err(format!("{case}: unexpected result ({}): {}", result.exit_code, result.receipt));
        }
        println!("  [PASS] {case} MesenCE 2.2.1 ROM {} {}", result.rom_sha, result.receipt.trim());
    }

    // The leading kana in the two original ending headers are ミナト and シズカ.
    for (case, pads, ending, tiles, frames, expected_code) in [
        ("ja_ending_1", &pad_off_e1, 0, "tiles:9F9493", 345, 0),
        ("ja_ending_2", &pad_off_e2, 1, "tiles:8B8CAF85", 370, 0),
        ("ja_wrong_kana", &pad_off_e1, 0, "tiles:FFFFFFFFFFFF", 345, 4),
    ] {
        let cfg = work.join(case);
        prepare_disposable_cfg(&cfg, mesen_bin)?;
        let result = run_midnight_mesen_case(
            &cfg, &sx_ja, pads, ending, 0, 0, tiles, false, false, frames, 30,
            Some(&cap_dir), case, &work.join(format!("{case}.json")),
        )?;
        if result.exit_code != expected_code {
            return Err(format!("{case} expected {expected_code}, observed {}: {}", result.exit_code, result.receipt));
        }
        println!("  [PASS] MesenCE {case} (rc={expected_code})");
    }

    // Same controller route and tile numbers, with one damaged glyph in Bank 21.
    let mut bad_glyph = fs::read(&sx_ja).map_err(|e| e.to_string())?;
    let row = bad_glyph.get_mut(16 + 21 * 16384 + 0x9F * 16)
        .ok_or("Japanese ROM is missing the Bank 21 font")?;
    *row ^= 1;
    let damaged = work.join("ja-bad-glyph.nes");
    fs::write(&damaged, bad_glyph).map_err(|e| e.to_string())?;
    let cfg = work.join("cfg_bad_glyph");
    prepare_disposable_cfg(&cfg, mesen_bin)?;
    let run = run_midnight_mesen_case(&cfg, &damaged, &pad_off_e1, 0, 0, 0,
        "tiles:9F9493", false, false, 345, 30, None, "ja_bad_glyph", &work.join("bad_glyph.json"))?;
    if run.exit_code != 4 || !run.receipt.contains("wrong kana glyph pattern in PPU") {
        return Err(format!("damaged kana pattern escaped detection: {}", run.receipt));
    }
    println!("  [PASS] correct ending tile IDs with a damaged Japanese glyph rejected");

    for (rom,mode,negative) in [
        (&sx_en,"witness-en",false),(&m5_en,"witness-mmc5",false),(&sx_ja,"witness-ja",false),
        (&sx_en,"witness-retune",false),(&sx_ja,"witness-ja-wrong",true)
    ] {
        let receipt=work.join(format!("{mode}.txt"));
        let result=run_mesen_case(mesen_bin,rom,Script::Witness,
            mode,&receipt,None,700,30,None,mode,&receipt)?;
        let (code,reason)=if negative {(3,"witness mismatch")} else {(0,"station row exact")};
        if result.exit_code!=code || result.receipt.trim()!=reason {return Err(format!("{mode}: {}",result.receipt));}
        println!("  [PASS] {mode}: {reason}, {}",result.rom_sha);
    }
    if save_captures {
        let mut names: Vec<String> = ["mesen_ms_e1_title.png", "mesen_ms_e1_ending.png", "mesen_ms_e2_ending.png"]
            .into_iter().map(String::from).collect();
        for case in ["ja_live", "ja_ending_1", "ja_ending_2"] {
            let name = format!("mesence-2.2.1-{ja_sha}-{case}-ending.png");
            fs::rename(cap_dir.join(format!("{case}_ending.png")), cap_dir.join(&name))
                .map_err(|e| format!("{case} capture: {e}"))?;
            names.push(name);
        }
        let names: Vec<_> = names.iter().map(String::as_str).collect();
        publish_captures(repo_root, &cap_dir, &names)?;
    }
    println!("INDEPENDENT MESENCE 2.2.1 MIDNIGHT SIGNAL SUITE PASSED (including both Japanese endings and wrong-kana control)!");
    Ok(())
}

/// Read-only independent replay of the kit's ordinary Port 1 paths.
fn verify_roof(repo_root: &Path, mesen_bin: &Path, work: &Path) -> Result<String,String> {
    let mut hash = String::new();
    for (name, expected, code, reason) in [("roof-match","VISITORS WIN",0,"completed match and restarted"),("roof-wrong","ROOF CHAMPIONS!",3,"wrong match outcome")] {
        let fixture=work.join(format!("{name}.txt"));
        fs::write(&fixture,expected).map_err(|e|e.to_string())?;
        let run=run_mesen_case(mesen_bin,&repo_root.join("build/tin_roof_sxrom.nes"),Script::Roof,"roof",&fixture,None,2300,35,None,name,&work.join(format!("{name}.receipt")))?;
        if run.exit_code!=code || run.receipt.trim()!=reason{return Err(format!("{name} failed: {} {}",run.exit_code,run.receipt));}
        println!("  [PASS] {name} {} {reason}",run.rom_sha);
        hash = run.rom_sha;
    }
    Ok(hash)
}

pub fn run_mesen_kit(root: &Path, binary: &Path, cart: Option<&str>) -> Result<(), String> {
    use crate::ref_model::IntTransformer;
    use std::fmt::Write;

    let executable_sha = sha256_hex(&fs::read(binary).map_err(|e| format!("read MesenCE: {e}"))?);
    let scratch = RunDirectory::create(&root.join("build"))?;
    let mut reference = IntTransformer::load(&root.join("tables"))?;
    let script = Script::Verify;
    let mut report = format!("# Independent kit controller receipts\n\nMesen executable SHA-256: `{executable_sha}`.\n\n| Cartridge | Route | ROM SHA-256 | Frames | Tokens | Final CRC | Negative controls |\n| --- | --- | --- | ---: | ---: | --- | --- |\n");
    let mut special = String::new();
    let mut passed = 0;
    let mut roms = std::collections::BTreeMap::new();
    for row in include_str!("../../../test/emu/kit-routes.txt").lines().filter(|r| !r.starts_with('#') && !r.is_empty()) {
        let fields: Vec<_> = row.split('|').collect();
        let [name, route, frames, prompt, taps, screen] = fields.as_slice() else {
            return Err(format!("malformed kit replay: {row}"));
        };
        if cart.is_some_and(|selected| selected != *name) { continue; }
        let frames: u32 = frames.parse().map_err(|_| format!("invalid frame bound: {row}"))?;
        let rom = match roms.entry(*name) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => {
                let path = root.join("build").join(crate::kit_rom_name(name));
                entry.insert(stage_rom(&scratch.0, &path)?.0)
            }
        };
        // This cartridge uses its own decision engine and complete-match probe.
        if *name == "tin_roof" {
            let sha = verify_roof(root, binary, &scratch.0)?;
            writeln!(report, "| {name} | {route} | `{sha}` | complete match and restart | 0 | none | wrong outcome rejected |").unwrap();
            passed += 1;
            continue;
        }
        let mut accepted = None;
        let mut pads = String::new();
        for tap in taps.split_whitespace() {
            let (frame, mask) = tap.split_once(':').ok_or_else(|| format!("invalid tap {tap}"))?;
            let frame: u32 = frame.parse().map_err(|_| format!("invalid frame {frame}"))?;
            writeln!(pads, "{frame} 0x{mask}\n{} 0x00", frame + 2).unwrap();
        }
        let pad_file = scratch.0.join("pad.txt");
        fs::write(&pad_file, pads).map_err(|e| e.to_string())?;
        let tokens = if *route == "live" && name.starts_with("idea_forge") {
            // Idea Forge drafts with its own student under a constrained decoder;
            // the prompt field holds the typed words.
            crate::idea_forge::cart::live_tokens(prompt)?
        } else if *route == "live" {
            let mut ids = vec![1];
            for id in prompt.split(',') {
                ids.push(id.parse().map_err(|_| format!("invalid prompt {prompt}"))?);
            }
            reference.expected_tuples(&ids, 4)
        } else {
            Vec::new()
        };
        let mut controls = vec![("pass", 0)];
        if *route == "live" {
            controls.push(("wrong-crc", 3));
            if *name == "notice_board" { controls.push(("wrong-screen", 5)); }
        }
        for (control, code) in controls {
            let required_screen = if control == "wrong-screen" { "ABSENT ROUTE CONTROL" } else { screen };
            let mut expected = format!("#screen {required_screen}\n");
            for (i, &(pos, id, crc)) in tokens.iter().enumerate() {
                let crc = crc ^ u16::from(i == 0 && control == "wrong-crc");
                writeln!(expected, "{pos} {id} 0x{crc:04X}").unwrap();
            }
            let case = format!("{name}-{route}-{control}");
            // Wall-clock bound: 90 s, or 50 frames a second for long routes such as
            // Idea Forge's first title, since the driver reads memory every frame.
            let wall = 90.max(frames / 50);
            let case_dir = RunDirectory::create(&scratch.0)?;
            let expect_file = case_dir.0.join("expect.txt");
            fs::write(&expect_file, expected).map_err(|e| e.to_string())?;
            let run = run_mesen_case(binary, rom, script, &format!("kit-{route}"),
                &expect_file, Some(&pad_file), frames, wall, None, &case, &case_dir.0.join("case.json"))?;
            if run.exit_code != code {
                return Err(format!("{case}: expected {code}, got {}: {}", run.exit_code, run.receipt));
            }
            let observed = run.observed.ok_or("missing kit observations")?;
            let observed_frames = observed.frames;
            let rows = &observed.tokens;
            let expected_rows = if control == "wrong-crc" { &tokens[..1] } else { &tokens[..] };
            if observed.count != rows.len() || rows.len() != expected_rows.len()
                || !rows.iter().zip(expected_rows).all(|(&(pos, id, crc), &(ep, ei, ec))|
                    pos == ep && id == ei as usize && crc == ec)
            {
                return Err(format!("{case}: unexpected token observations: {}", run.receipt));
            }
            let reason = observed.reason;
            let correct_result = match control {
                "pass" => reason == format!("controller route and expected screen: {screen}"),
                "wrong-screen" => reason == format!("kit screen missing: {required_screen}"),
                "wrong-crc" => reason.starts_with("tuple mismatch at row #1:"),
                _ => false,
            };
            if !correct_result || observed_frames > frames
                || (control != "wrong-crc" && observed_frames != frames)
            {
                return Err(format!("{case}: unexpected completion: {}", run.receipt));
            }
            if control == "pass" {
                let crc = rows.last().map(|row| format!("{:04X}", row.2)).unwrap_or_else(|| "none".into());
                accepted = Some((run.rom_sha, observed_frames, rows.len(), crc));
            } else if accepted.as_ref().is_none_or(|(sha, _, _, _)| sha != &run.rom_sha) {
                return Err(format!("{case}: control ROM differs from accepted ROM"));
            }
            println!("  [PASS] {case} (rc={code})");
        }
        let (sha, frames, count, crc) = accepted.ok_or_else(|| format!("missing pass for {name}-{route}"))?;
        let controls = match (*name, *route) {
            ("notice_board", "live") => "wrong CRC and wrong screen rejected",
            (_, "live") => "wrong CRC rejected",
            _ => "",
        };
        writeln!(report, "| {name} | {route} | `{sha}` | {frames} | {count} | {crc} | {controls} |").unwrap();
        passed += 1;
    }
    if cart.is_none_or(|name| name == "prompt_painter") {
        let rom = &roms["prompt_painter"];
        let script = Script::Painter;
        let mut scenes = Vec::new();
        for subject in 0..3 {
            for weather in 0..3 {
                let mut pads = Vec::new();
                for i in 0..subject { pads.extend([(210+i*8,4),(212+i*8,0)]); }
                for i in 0..weather { pads.extend([(240+i*8,1),(242+i*8,0)]); }
                pads.extend([(280,128),(282,0)]);
                let play = crate::nes_emu::run_nes_rom(rom, crate::nes_emu::RunConfig {
                    max_frames: 6500, pad_events: pads, ..Default::default()
                })?;
                if play.tokens.len() != 4 || play.max_nmi_cyc > crate::nes_emu::NTSC_VBLANK_BUDGET {
                    return Err(format!("Painter {subject}/{weather} incomplete"));
                }
                let mut crc = 0xffffu16;
                for row in 0..10 {
                    crc = crate::convert::crc16_ccitt(&play.nametable[260+row*32..284+row*32], crc);
                }
                scenes.push((subject,weather,crc));
            }
        }
        for (mode, code, reason) in [
            ("painter-gallery",0,"nine completed scene CRCs match"),
            ("painter-wrong-crc",5,"postcard CRC mismatch at scene 1"),
        ] {
            let expected = scratch.0.join(format!("{mode}-canvas.txt"));
            let mut data = String::new();
            for &(s,w,crc) in &scenes {
                let value = if code != 0 && s == 0 && w == 0 { crc ^ 1 } else { crc };
                writeln!(data,"{s} {w} {value:04X}").unwrap();
            }
            fs::write(&expected,data).map_err(|e| e.to_string())?;
            let receipt = scratch.0.join(format!("{mode}.txt"));
            let run = run_mesen_case(binary,rom,script,mode,&expected,None,60000,240,None,mode,&receipt)?;
            if run.exit_code != code || run.receipt.trim() != reason {
                return Err(format!("{mode}: unexpected receipt ({}): {}",run.exit_code,run.receipt));
            }
            writeln!(special,"- {mode} on `{}`: {}", run.rom_sha,run.receipt.trim()).unwrap();
            println!("  [PASS] {mode} {}",run.rom_sha);
        }
    }
    for (name, script, mode, code, reason) in [
        ("museum",Script::Museum,"museum-on",0,"six cases, eighteen clues and six wrong accusations passed"),
        ("museum",Script::Museum,"museum-off",0,"six cases, eighteen clues and six wrong accusations passed"),
        ("museum",Script::Museum,"museum-wrong-clue",5,"clue mismatch at step 9"),
        ("comet_dispatch",Script::Comet,"comet-on",0,"all gameplay edges and shift fact verified"),
        ("comet_dispatch",Script::Comet,"comet-off",0,"all gameplay edges and shift fact verified"),
        ("comet_dispatch",Script::Comet,"comet-rescue",0,"all gameplay edges and shift fact verified"),
        ("comet_dispatch",Script::Comet,"comet-rescue-off",0,"all gameplay edges and shift fact verified"),
        ("comet_dispatch",Script::Comet,"comet-missed",0,"all gameplay edges and shift fact verified"),
        ("comet_dispatch",Script::Comet,"comet-dropped-input",5,"gameplay edge mismatch at frame 144"),
    ] {
        if cart.is_some_and(|selected| selected != name) { continue; }
        let receipt = scratch.0.join(format!("{mode}.txt"));
        let run = run_mesen_case(binary, &roms[name], script,
            mode, &receipt, None, 7000, 120, None, mode, &receipt)?;
        if run.exit_code != code || run.receipt.trim() != reason {
            return Err(format!("{mode}: unexpected receipt ({}): {}", run.exit_code, run.receipt));
        }
        writeln!(special,"- {mode} on `{}`: {}", run.rom_sha,run.receipt.trim()).unwrap();
        println!("  [PASS] {mode} {}", run.rom_sha);
    }
    if cart.is_none_or(|name| name == "notice_board") {
        let rom = &roms["notice_board"];
        let script = Script::Guide;
        for (mode, code, reason) in [
            ("guide", 0, "two current facts, revoked query, no match and authored lookup passed"),
            ("guide-wrong-fact", 5, "wrong source passage at step 4"),
        ] {
            let receipt = scratch.0.join(format!("{mode}.txt"));
            let run = run_mesen_case(binary, rom, script, mode, &receipt, None,
                20000, 120, None, mode, &receipt)?;
            if run.exit_code != code || run.receipt.trim() != reason {
                return Err(format!("{mode} failed ({}): {}", run.exit_code, run.receipt));
            }
            writeln!(special,"- {mode} on `{}`: {}", run.rom_sha,run.receipt.trim()).unwrap();
        println!("  [PASS] {mode} {}", run.rom_sha);
        }
    }
    if cart.is_none_or(|name| name == "pi_harness") {
        let rom = &roms["pi_harness"];
        let script = Script::Studio;
        let tok = crate::ref_model::Tokenizer::load(&root.join("models/tok512.bin"))?;
        for (mode, code, reason) in [
            ("studio-tokens", 0, "SYS save/cancel and Chat presets passed"),
            ("studio-wrong-token", 3, "token mismatch at step 6"),
            ("studio-editor", 0, "SYS save/cancel and Chat presets passed"),
            ("studio-wrong-mode", 5, "step 12 field 2 expected 0"),
        ] {
            let receipt = scratch.0.join(format!("{mode}.txt"));
            let expected = scratch.0.join(format!("{mode}-tokens.txt"));
            let mut fixture = String::new();
            for prompt in ["Hi!", "The moon", "The moon#"] {
                let mut ids = tok.encode(prompt, true, false);
                if mode == "studio-wrong-token" && prompt == "The moon" { ids[2] ^= 1; }
                let list = ids.iter().map(usize::to_string).collect::<Vec<_>>().join(" ");
                writeln!(fixture, "{prompt}|{list}").unwrap();
            }
            fs::write(&expected, fixture).map_err(|e| e.to_string())?;
            let run = run_mesen_case(binary, rom, script, mode, &expected, None,
                2500, 35, None, mode, &receipt)?;
            if run.exit_code != code || run.receipt.trim() != reason {
                return Err(format!("{mode}: unexpected receipt ({}): {}", run.exit_code, run.receipt));
            }
            writeln!(special,"- {mode} on `{}`: {}", run.rom_sha,run.receipt.trim()).unwrap();
        println!("  [PASS] {mode} {}", run.rom_sha);
        }
    }
    if cart.is_none_or(|name| name == "pulse_deck") {
        let ids = reference.expected_tuples(&[1,403],4);
        for (mode,code,reason) in [
            ("music-score",0,"four token edits matched on their downbeats"),
            ("music-bad-note",5,"music score mismatch at revision 1"),
        ] {
            let expected = scratch.0.join(format!("{mode}-expected.txt"));
            let receipt = scratch.0.join(format!("{mode}.txt"));
            let mut fixture = String::new();
            for ((_,id,_),(step,note)) in ids.iter().zip([(15,7),(11,7),(13,9),(9,3)]) {
                let value = if code!=0 && step==15 {note^1} else {note};
                writeln!(fixture,"{id} {step} {value}").unwrap();
            }
            fs::write(&expected,fixture).map_err(|e|e.to_string())?;
            let run = run_mesen_case(binary,&roms["pulse_deck"], Script::Music,
                mode,&expected,None,5000,120,None,mode,&receipt)?;
            if run.exit_code!=code || run.receipt.trim()!=reason {
                return Err(format!("{mode}: unexpected ({}): {}",run.exit_code,run.receipt));
            }
            writeln!(special,"- {mode} on `{}`: {}",run.rom_sha,run.receipt.trim()).unwrap();
        }
        let line = gallery_song(binary, &roms["pulse_deck"], &scratch.0)?;
        writeln!(special, "{line}").unwrap();
    }
    if cart.is_none_or(|name|name=="second_shift"){
        for (mode,code,reason) in [
            ("producer-floor",0,"continuous floor with exact two-operation return"),
            ("producer-floor-gap",5,"floor broke before admission"),
            ("producer-space",0,"two exact operations and a finished model take"),
            ("producer-lift",0,"two exact operations and a finished model take"),
            ("producer-bad-note",5,"producer return score mismatch"),
            ("producer-cancel",0,"cancel returned only the rules take"),
            ("producer-missing-cancel",5,"admitted request never canceled"),
        ]{
            let receipt=scratch.0.join(format!("{mode}.txt"));
            let run=run_mesen_case(binary,&roms["second_shift"],Script::Producer,mode,&receipt,None,6500,120,None,mode,&receipt)?;
            if run.exit_code!=code || run.receipt.trim()!=reason {
                return Err(format!("{mode}: unexpected ({}): {}",run.exit_code,run.receipt.trim()));
            }
            writeln!(special,"- {mode} on `{}`: {}",run.rom_sha,run.receipt.trim()).unwrap();
            println!("  [PASS] {mode} {}",run.rom_sha);
        }
    }
    let script = Script::Scenarios;
    let mut battery = None;
    for (cart_name, mode, prompt, code, reason) in [
        ("turtle", "turtle-visit", 403, 0, "firefly approached and hovered over the turtle"),
        ("turtle", "turtle-no-call", 403, 5, "missing sustained two-pose visit"),
        ("turtle", "turtle-hop", 403, 0, "visible crossing and four exact journal tokens"),
        ("turtle", "turtle-no-hop", 403, 5, "missed visible crossing"),
        ("turtle", "turtle-walk", 403, 0, "all six live inputs and four journal tokens observed"),
        ("turtle", "turtle-dropped", 403, 5, "motion mismatch at frame 405"),
        ("turtle", "turtle-untucked", 403, 5, "motion mismatch at frame 555"),
        ("intermission_club", "club-live-switch", 385, 0, "live room switch cancelled before emission and cleared the stage"),
        ("intermission_club", "club-isolation", 385, 0, "after-hours setup and tag cleared in all-ages room"),
        ("intermission_club", "club-stale", 385, 5, "previous room tag survived"),
        ("nowhere_am", "radio-boot-1", 338, 0, "cold edition 1"),
        ("nowhere_am", "radio-boot-18", 338, 0, "cold edition 18 with four tokens and zero DAC writes"),
        ("nowhere_am", "radio-boot-35", 338, 0, "cold edition 35"),
        ("nowhere_am", "radio-code", 338, 0, "entered edition 18 with four tokens and zero DAC writes"),
    ] {
        if cart.is_some_and(|name| name != cart_name) { continue; }
        let receipt = scratch.0.join(format!("{mode}.txt"));
        let expected = scratch.0.join(format!("{mode}-tokens.txt"));
        let ids = reference.expected_tuples(&[1, prompt], 4).iter()
            .map(|(_, id, _)| id.to_string()).collect::<Vec<_>>().join(",");
        fs::write(&expected, ids).map_err(|e| e.to_string())?;
        let cold_boot = mode.starts_with("radio-boot-");
        let initial = if cold_boot { battery.as_deref() } else { None };
        let run = run_mesen_case_with_battery(binary, &roms[cart_name], script, mode, &expected,
            None, 7000, 120, None, mode, &receipt, initial)?;
        if run.exit_code != code || run.receipt.trim() != reason {
            return Err(format!("{mode}: unexpected receipt ({}): {}", run.exit_code, run.receipt));
        }
        if cold_boot {
            let path = receipt.with_extension("profile").join("Saves").join(format!("{}.sav",run.rom_sha));
            let saved = fs::read(path).map_err(|e| format!("{mode} battery: {e}"))?;
            if saved.len() != 32768 { return Err(format!("{mode}: incomplete SXROM battery")); }
            battery = Some(saved);
        }
        writeln!(special, "- {mode} on `{}`: {}",run.rom_sha,run.receipt.trim()).unwrap();
        println!("  [PASS] {mode} {}",run.rom_sha);
    }
    if passed == 0 { return Err("no matching kit replay".into()); }
    let name = cart.map(|c| format!("mesen-kit-{c}.md")).unwrap_or_else(|| "mesen-kit.md".into());
    if !special.is_empty() { write!(report,"\n## Scenario checks\n\n{special}").unwrap(); }
    let staged = scratch.0.join(&name);
    fs::write(&staged, report).map_err(|e| e.to_string())?;
    fs::rename(staged, root.join("build").join(&name)).map_err(|e| e.to_string())?;
    println!("Independent kit suite passed {passed} routes. Report: build/{name}");
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
mod isolation_tests {
    use super::*;

    #[test]
    fn each_kit_cartridge_has_its_applicable_routes() {
        use std::collections::BTreeSet;
        let routes = include_str!("../../../test/emu/kit-routes.txt");
        let mut expected = BTreeSet::new();
        for target in crate::ALL_TARGETS {
            let (source, _, rom) = crate::target_spec(target).unwrap();
            if !source.starts_with("examples/") { continue; }
            let name = rom.strip_suffix("_sxrom.nes").unwrap_or_else(|| rom.strip_suffix(".nes").unwrap());
            if matches!(name, "second_shift" | "tin_roof") {
                expected.insert((name, "authored"));
                continue;
            }
            expected.insert((name, "live"));
            expected.insert((name, "cancel"));
            if name != "pi_harness" && name != "pulse_deck" {
                expected.insert((name, "authored"));
            }
        }
        for row in routes.lines().filter(|s| !s.starts_with('#') && !s.is_empty()) {
            let fields: Vec<_> = row.split('|').collect();
            assert_eq!(fields.len(), 6);
            assert!(expected.remove(&(fields[0], fields[1])), "unexpected or duplicate {row}");
        }
        assert!(expected.is_empty(), "missing kit routes: {expected:?}");
    }

    #[test]
    fn rejects_receipts_from_other_roms_and_cases() {
        let scratch = RunDirectory::create(&std::env::temp_dir()).unwrap();
        let receipt = scratch.0.join("test.json");
        fs::write(&receipt, "{}").unwrap();
        let rom = Path::new("/kit.nes");
        let check = |mode, case, hash| read_case_result(&receipt, 0, mode, case, rom, hash);
        for proof in ["", "malformed", "mesen-case-v1\nkit-live\na\npass\n/other.nes\nhash\n"] {
            fs::write(receipt.with_extension("proof"), proof).unwrap();
            assert!(check("kit-live", "a", "hash").is_err());
        }
        fs::write(receipt.with_extension("proof"), "mesen-case-v1\nkit-live\na\npass\n/kit.nes\nhash\n").unwrap();
        assert!(check("kit-live", "a", "hash").is_err());
        fs::write(&receipt, "kit-observation-v1\nkit-live\nfail\nwrong\n1\n0\n").unwrap();
        assert!(check("kit-live", "a", "hash").is_err());
        fs::write(&receipt, "kit-observation-v1\nkit-live\npass\ndone\n1\n0\n").unwrap();
        assert!(check("kit-live", "a", "hash").is_ok());
        assert!(check("kit-live", "b", "hash").is_err());
        assert!(check("kit-cancel", "a", "hash").is_err());
        assert!(check("kit-live", "a", "different").is_err());
    }

    #[test]
    fn staged_runner_never_writes_beside_source() {
        let fixture = RunDirectory::create(&std::env::temp_dir()).unwrap();
        let source = fixture.0.join("installation");
        fs::create_dir_all(source.join("Saves/campaign")).unwrap();
        fs::write(source.join("settings.json"), "player settings").unwrap();
        fs::write(source.join("Saves/campaign/slot"), "player save").unwrap();
        let binary = source.join("Mesen");
        fs::copy("/bin/true", &binary).unwrap();
        let original = fs::read(&binary).unwrap();
        let sibling = RunDirectory::create(&fixture.0).unwrap();
        let sandbox_path;
        {
            let sandbox = RunDirectory::create(&fixture.0).unwrap();
            sandbox_path = sandbox.0.clone();
            assert_ne!(sandbox_path, sibling.0);
            let cfg = sandbox.0.join("portable");
            prepare_disposable_cfg(&cfg, &binary).unwrap();
            assert!(portable_command(&cfg).status().unwrap().success());
            let rom = sandbox.0.join("fixture.nes");
            let mut image = vec![0; 16 + 16384];
            image[..8].copy_from_slice(b"NES\x1a\x01\x00\x00\x08");
            fs::write(&rom, image).unwrap();
            let result = run_mesen_case(&binary, &rom, Script::Verify, "token-only", &binary,
                None, 2, 5, None, "fake", &sandbox.0.join("receipt"));
            // A process that never speaks the driver protocol cannot produce a verdict.
            assert!(result.err().unwrap().contains("MesenCE exited with code 0 at frame 0"));
            assert!(!sandbox.0.join("receipt").exists());
            fs::copy("/bin/false", cfg.join("Mesen")).unwrap();
            assert!(!portable_command(&cfg).status().unwrap().success());
            fs::remove_file(cfg.join("Mesen")).unwrap();
            assert!(portable_command(&cfg).status().is_err());
        }
        assert!(!sandbox_path.exists());
        assert!(sibling.0.is_dir());
        assert!(RunDirectory::create(&binary).is_err());
        assert_eq!(fs::read_to_string(source.join("settings.json")).unwrap(), "player settings");
        assert_eq!(fs::read_to_string(source.join("Saves/campaign/slot")).unwrap(), "player save");
        assert_eq!(fs::read(binary).unwrap(), original);
        assert_eq!(fs::read_dir(source).unwrap().count(), 3);
    }
}

// Freeze a verified native model and ROM together for all positive and negative cases.
fn native_fixture(root: &Path, name: &str, model: &[u8], work: &Path) -> Result<PathBuf, String> {
    let bytes = crate::imagine::bounded_file(&root.join("build").join(name), 16 + 512*1024)?;
    if bytes.get(16..16+model.len()) != Some(model) {
        return Err(format!("{name} does not contain the selected model"));
    }
    crate::nes2::verify_sxrom_bytes(name, &bytes)?;
    let path = work.join(name);
    fs::write(&path, bytes).map_err(|e|e.to_string())?;
    Ok(path)
}

/// Compare a typed canvas and all four controller examples in MesenCE.
pub fn run_imagine(root: &Path, binary: &Path, model: &Path) -> Result<(), String> {
    let weights = crate::imagine::load(model)?;
    let scratch = RunDirectory::create(&root.join("build"))?;
    let rom=native_fixture(root,"imagine_sxrom.nes",&weights,&scratch.0)?;
    for (name, mode, prompt, seed) in [
        ("cat", "imagine", "CAT", 0),
        ("wrong", "imagine", "CAT", 0),
        ("pair", "example-pair", "TWO BLUE CATS", 0),
        ("night", "example-night", "GOLD MOON OVER BLUE CAT", 1),
        ("trio", "example-trio", "THREE RED HOUSES", 2),
        ("four", "example-four", "FOUR GREEN FROGS", 3),
        ("magic", "book-magic", "FISH WITH TWO CAT TAILS", 0),
    ] {
        let mode = if mode == "book-magic" && crate::imagine::layered(&weights) { "paint-magic" } else { mode };
        let (code, reason) = if name == "wrong" { (3,"wrong visible tile") } else { (0,"256 exact visible tiles") };
        let p = crate::imagine::learn::picture(&weights, prompt, seed).pixels;
        let mut tiles = Vec::with_capacity(256);
        for y in 0..16 {
            for x in 0..16 {
                let i = y * 64 + x * 2;
                tiles.push(p[i] | p[i+1]<<2 | p[i+32]<<4 | p[i+33]<<6);
            }
        }
        let expect = scratch.0.join(format!("{name}.pixels"));
        if code != 0 { tiles[0] ^= 1; }
        fs::write(&expect,&tiles).map_err(|e| e.to_string())?;
        let run = run_mesen_case(binary,&rom,
            Script::Imagine,mode,&expect,None,if mode.ends_with("-magic") {960} else {420},30,None,name,
            &scratch.0.join(format!("{name}.receipt")))?;
        if run.exit_code != code || run.receipt.trim() != reason {
            return Err(format!("Imagine {name}: {} {}",run.exit_code,run.receipt));
        }
        println!("  [PASS] Imagine {name} {} {reason}",run.rom_sha);
    }
    gallery_imagine(binary, &rom, &scratch.0)?;
    Ok(())
}

pub fn run_voice_booth(root:&Path, binary:&Path, dict:&Path)->Result<(),String>{
    use std::fmt::Write;
    let (weights,_)=crate::voice_model::train(dict)?;
    let names:Vec<_>=crate::voice_model::PHONES.split_whitespace().collect();
    let phones=b"moon beam".split(|b|*b==b' ').flat_map(|word|crate::voice_model::pronounce(&weights,word)).collect::<Vec<_>>();
    let work=RunDirectory::create(&root.join("build"))?;
    let rom=native_fixture(root,"voice_booth_sxrom.nes",&weights,&work.0)?;
    for (case,code,reason) in [("portrait",0,"complete spoken portrait"),("wrong-mouth",3,"phone or pose mismatch")] {
        let mut data=String::new();
        for (i,&phone) in phones.iter().enumerate(){
            let pose=crate::nes_emu::voice_booth::pose(names[phone as usize]);
            let tile=0xc5+2*pose+u8::from(i==0 && code!=0);
            writeln!(data,"{phone} {tile}").unwrap();
        }
        let fixture=work.0.join(format!("{case}.txt"));
        fs::write(&fixture,data).map_err(|e|e.to_string())?;
        let run=run_mesen_case(binary,&rom,
            Script::Booth,"booth",&fixture,None,300,30,None,case,
            &work.0.join(format!("{case}.receipt")))?;
        if run.exit_code!=code ||run.receipt.trim()!=reason{return Err(format!("{case}: {} {}",run.exit_code,run.receipt))}
        println!("  [PASS] {case} {} {reason}",run.rom_sha);
    }
    Ok(())
}

/// Run the real second game consumers in independently configured emulator instances.
pub fn run_game_components(
    root: &Path,
    binary: &Path,
    image: &Path,
    dict: &Path,
) -> Result<(), String> {
    let decoder = crate::imagine::load(image)?;
    let pixels = crate::imagine::learn::picture(&decoder, "CAT", 0).pixels;
    let (voice, _) = crate::voice_model::train(dict)?;
    let phones =
        crate::nes_emu::components::phrase(&voice, "SHIP THE BLUE LANTERN TO THE NORTH PIER");
    let work = RunDirectory::create(&root.join("build"))?;
    for (mode, name, model, expected) in [
        (
            "image-game",
            "game_image_sxrom.nes",
            decoder.as_slice(),
            pixels.as_slice(),
        ),
        (
            "speech-game",
            "game_speech_sxrom.nes",
            voice.as_slice(),
            phones.as_slice(),
        ),
    ] {
        let rom = native_fixture(root, name, model, &work.0)?;
        for (tag, code, reason) in [
            ("ok", 0, "game output verified"),
            ("wrong", 3, "wrong game output"),
        ] {
            let case = format!("{mode}-{tag}");
            let mut target = expected.to_vec();
            if code != 0 {
                target[0] ^= 1;
            }
            let fixture = work.0.join(format!("{case}.data"));
            fs::write(&fixture, target).map_err(|e| e.to_string())?;
            let run = run_mesen_case(
                binary,
                &rom,
                Script::GameComponents,
                mode,
                &fixture,
                None,
                720,
                45,
                None,
                &case,
                &work.0.join(format!("{case}.receipt")),
            )?;
            if run.exit_code != code || run.receipt.trim() != reason {
                return Err(format!("{case}: {} {}", run.exit_code, run.receipt));
            }
            println!("  [PASS] {case} {} {reason}", run.rom_sha);
        }
    }
    Ok(())
}

/// Frame of the last token tuple in a MesenCE stock receipt (`"frame":N` entries in the token list).
fn last_token_frame(receipt: &str) -> Option<u32> {
    let tokens = &receipt[receipt.find("\"tokens\"")?..];
    tokens
        .match_indices("\"frame\":")
        .filter_map(|(i, key)| {
            let digits: String = tokens[i + key.len()..].chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok()
        })
        .last()
}

/// Battery path MesenCE wrote for a case run with `run_mesen_case_with_battery`.
fn battery_after(receipt: &Path, sha: &str) -> Result<Vec<u8>, String> {
    let path = receipt.with_extension("profile").join("Saves").join(format!("{sha}.sav"));
    let saved = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    if saved.len() != crate::save::SAV_BYTES {
        return Err("incomplete SXROM battery".into());
    }
    Ok(saved)
}

/// Pulse Deck battery case: save and reload in one MesenCE session, power-cycle
/// with the battery MesenCE wrote, load again, and refuse a damaged copy. The
/// restored song and the APU stream from the load onward must match across the
/// power cycle and the Rust console's replay of the same battery.
fn gallery_song(binary: &Path, rom: &Path, scratch: &Path) -> Result<String, String> {
    use crate::save::{read_slot, Slot, PULSE_DECK};
    let unused = scratch.join("gallery-unused.txt");
    fs::write(&unused, "").map_err(|e| e.to_string())?;
    let case = |mode: &str, name: &str, battery: Option<&[u8]>| -> Result<(MesenRun, PathBuf), String> {
        let receipt = scratch.join(format!("{name}.txt"));
        let run = run_mesen_case_with_battery(binary, rom, Script::Gallery, mode, &unused, None, 2400, 120, None, name, &receipt, battery)?;
        Ok((run, receipt))
    };
    let (first, receipt) = case("song-save", "gallery-song-save", None)?;
    let lines: Vec<_> = first.receipt.lines().collect();
    if first.exit_code != 0 || lines.len() != 3 || lines[0] != "song slot 01 loaded" {
        return Err(format!("song-save: unexpected ({}): {}", first.exit_code, first.receipt));
    }
    let sav = battery_after(&receipt, &first.rom_sha)?;
    let payload = match read_slot(&sav, &PULSE_DECK, 0) {
        Slot::Valid { payload, .. } => payload,
        other => return Err(format!("MesenCE battery slot 01: {other:?}")),
    };
    let hex: String = payload.iter().map(|b| format!("{b:02X}")).collect();
    if hex != lines[1] {
        return Err("MesenCE battery holds a different song than the one playing".into());
    }
    let (cold, _) = case("song-load", "gallery-song-load", Some(&sav))?;
    if cold.exit_code != 0 || cold.receipt != first.receipt {
        return Err(format!("song-load after a power cycle differs: {} vs {}", cold.receipt, first.receipt));
    }
    let rom_bytes = fs::read(rom).map_err(|e| e.to_string())?;
    let rust = crate::nes_emu::gallery::song_playback(&rom_bytes, &sav, 0, 2)?;
    let stream: Vec<_> = lines[2].split(' ').collect();
    let rust_note = if stream.get(2) == Some(&rust.stream_digest().as_str()) {
        "equal to the Rust console stream".to_string()
    } else {
        return Err(format!(
            "MesenCE APU stream {} differs from the Rust console stream {} ({} writes)",
            lines[2], rust.stream_digest(), rust.frames.len()
        ));
    };
    let mut bad = sav.clone();
    bad[PULSE_DECK.offset(0) + crate::save::HEADER + 5] ^= 1;
    let (damaged, _) = case("song-load", "gallery-song-damaged", Some(&bad))?;
    if damaged.exit_code != 5 || damaged.receipt.trim() != "refused damaged song 01" {
        return Err(format!("damaged song: unexpected ({}): {}", damaged.exit_code, damaged.receipt));
    }
    println!("  [PASS] gallery-song {} power cycle kept {} APU writes, {rust_note}; damaged slot refused", first.rom_sha, stream[0]);
    Ok(format!(
        "- gallery-song on `{}`: saved, power-cycled and reloaded; {} APU writes over {} frames ({rust_note}); a damaged slot was refused",
        first.rom_sha, stream[0], stream.get(1).unwrap_or(&"?")
    ))
}

/// Imagine battery case: draw CAT and save it in MesenCE, power-cycle with the
/// battery MesenCE wrote, open the gallery and compare tiles, palette and
/// attributes with the slot; a damaged copy must be refused.
fn gallery_imagine(binary: &Path, rom: &Path, scratch: &Path) -> Result<(), String> {
    use crate::save::{read_slot, Picture, Slot, IMAGINE};
    let receipt = scratch.join("gallery-save.receipt");
    let unused = scratch.join("gallery-unused.txt");
    fs::write(&unused, "").map_err(|e| e.to_string())?;
    let run = run_mesen_case_with_battery(binary, rom, Script::Gallery, "imagine-save", &unused, None, 600, 60, None, "gallery-save", &receipt, None)?;
    if run.exit_code != 0 || run.receipt.trim() != "saved picture slot 01" {
        return Err(format!("Imagine gallery-save: {} {}", run.exit_code, run.receipt));
    }
    let sav = battery_after(&receipt, &run.rom_sha)?;
    let pic = match read_slot(&sav, &IMAGINE, 0) {
        Slot::Valid { payload, .. } => Picture::decode(&payload)?,
        other => return Err(format!("MesenCE battery slot 01: {other:?}")),
    };
    if pic.caption != "CAT" {
        return Err(format!("saved caption {:?}", pic.caption));
    }
    let mut fixture = Vec::with_capacity(288);
    for y in 0..16 {
        for x in 0..16 {
            let i = y * 64 + x * 2;
            let p = &pic.pixels;
            fixture.push(p[i] | p[i + 1] << 2 | p[i + 32] << 4 | p[i + 33] << 6);
        }
    }
    fixture.extend_from_slice(&pic.palette);
    fixture.extend_from_slice(&pic.attributes);
    let expect = scratch.join("gallery.fixture");
    fs::write(&expect, &fixture).map_err(|e| e.to_string())?;
    let mut bad = sav.clone();
    bad[IMAGINE.offset(0) + crate::save::HEADER + 100] ^= 0x40;
    for (name, battery, code, reason) in [
        ("gallery-open", &sav, 0, "restored picture slot 01 exactly"),
        ("gallery-damaged", &bad, 5, "refused damaged picture (DAMAGED 01)"),
    ] {
        let receipt = scratch.join(format!("{name}.receipt"));
        let run = run_mesen_case_with_battery(binary, rom, Script::Gallery, "imagine-open", &expect, None, 600, 60, None, name, &receipt, Some(battery))?;
        if run.exit_code != code || run.receipt.trim() != reason {
            return Err(format!("Imagine {name}: {} {}", run.exit_code, run.receipt));
        }
        println!("  [PASS] Imagine {name} {} {reason}", run.rom_sha);
    }
    Ok(())
}

#[cfg(test)]
mod receipt_tests {
    use super::last_token_frame;

    #[test]
    fn last_token_frame_reads_the_final_tuple() {
        let r = r#"{"frames": 4175, "tokens": [{"pos":0,"frame":866}, {"pos":3,"id":378,"frame":3338}]}"#;
        assert_eq!(last_token_frame(r), Some(3338));
        assert_eq!(last_token_frame(r#"{"frames": 10, "tokens": []}"#), None);
    }
}
