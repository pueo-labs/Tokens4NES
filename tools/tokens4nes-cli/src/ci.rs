//! `tokens4nes-cli ci`: every step of `.github/workflows/ci.yml`, in Rust.
//!
//! The workflow only checks out, restores caches, installs the SDL2 runtime and
//! calls `cargo t4n ci <stage>` once per step. `ci local` runs the same stages in
//! the same order on a maintainer's machine, so nobody needs a private script.
//!
//! Verbs run in-process through [`crate::dispatch`]. Only stages that must capture
//! a verb's standard output into a receipt start this executable again. Every
//! receipt and gallery comparison fails the stage and prints the first difference.

use crate::nes2::sha256_hex;
use crate::run_directory::RunDirectory;
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// cc65 commit that ca65, ld65 and sim65 are built from. The workflow cache key
/// passes the same value in `CC65_COMMIT`; a different value fails closed.
pub const CC65_COMMIT: &str = "02647328e9d19ca765c3b209f619b0320335f2f0";
pub const CC65_REPO: &str = "https://github.com/cc65/cc65.git";

/// cargo-deny release that `ci advisories` installs on the runner. The workflow
/// cache key passes the same value in `CARGO_DENY_VERSION`.
pub const CARGO_DENY_VERSION: &str = "0.22.3";

pub const MESENCE_VERSION: &str = "2.2.1";
const MESEN_ZIP_URL: &str =
    "https://github.com/nesdev-org/MesenCE/releases/download/2.2.1/Mesen_2.2.1_Linux_x64.zip";
const MESEN_ZIP_BYTES: u64 = 39_623_318;
const MESEN_ZIP_SHA256: &str = "c88ff4d251b407515c43d3332d641927655cd69fb538996b6a21da4509dbb58f";
const MESEN_BYTES: u64 = 83_517_872;
pub const MESEN_SHA256: &str = "64bc63dc04ae9dfe78fc6089155d5321b68fd4e5198b3c973a80532a8e285334";

const MODEL_URL: &str =
    "https://huggingface.co/karpathy/tinyllamas/resolve/main/stories260K/stories260K.bin";
const MODEL_BYTES: u64 = 1_056_540;
const MODEL_SHA256: &str = "b0a507e7ad0f626624f17112325e66691f9076d622e1d3274d103d00299f2696";
const TOKENIZER_URL: &str =
    "https://huggingface.co/karpathy/tinyllamas/resolve/main/stories260K/tok512.bin";
const TOKENIZER_BYTES: u64 = 6_227;
const TOKENIZER_SHA256: &str = "037cb335abb25d1fa9e8ecae30ed2a3a8ace9302862ebcdc05d51a6bbb10c312";

pub(crate) const CMUDICT_URL: &str = "https://raw.githubusercontent.com/cmusphinx/cmudict/74790861f652b15e4ac49015a90074ad62a27690/cmudict.dict";
pub(crate) const CMUDICT_BYTES: u64 = 3_618_488;

const MODEL: &str = "models/stories260K.bin";
const TOKENIZER: &str = "models/tok512.bin";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Job {
    Verify,
    Mesen,
}

struct Stage {
    name: &'static str,
    job: Job,
    /// Network or toolchain setup that `ci local` runs only when asked by name,
    /// or that is skipped when its output is already present and verified.
    setup: bool,
    needs_mesen: bool,
    about: &'static str,
}

const STAGES: &[Stage] = &[
    Stage { name: "toolchain", job: Job::Verify, setup: false, needs_mesen: false, about: "print rustc and cargo versions" },
    Stage { name: "cc65", job: Job::Verify, setup: true, needs_mesen: false, about: "build ca65, ld65 and sim65 from the pinned cc65 commit (skipped when already pinned)" },
    Stage { name: "cc65-path", job: Job::Verify, setup: false, needs_mesen: false, about: "check the pinned cc65 tools and add them to GITHUB_PATH" },
    Stage { name: "models", job: Job::Verify, setup: false, needs_mesen: false, about: "fetch stories260K.bin and tok512.bin with exact size and SHA-256" },
    Stage { name: "rust", job: Job::Verify, setup: false, needs_mesen: false, about: "cargo test and cargo build --release, both --locked" },
    Stage { name: "clippy", job: Job::Verify, setup: false, needs_mesen: false, about: "cargo clippy -D warnings on tokens4nes-cli and mesen-wav-shim" },
    Stage { name: "advisories", job: Job::Verify, setup: false, needs_mesen: false, about: "cargo-deny advisories, licenses, bans and sources on both crates" },
    Stage { name: "audit", job: Job::Verify, setup: false, needs_mesen: false, about: "doctor and the 6502 language-rule auditor" },
    Stage { name: "build-all", job: Job::Verify, setup: false, needs_mesen: false, about: "converter reproducibility and every NES 2.0 cartridge" },
    Stage { name: "t0", job: Job::Verify, setup: false, needs_mesen: false, about: "T0 kernel parity under sim65 -c" },
    Stage { name: "t3", job: Job::Verify, setup: false, needs_mesen: false, about: "T3 integer versus float fidelity gate" },
    Stage { name: "t1t2", job: Job::Verify, setup: false, needs_mesen: false, about: "T1 layer and T2 token parity on both mappers" },
    Stage { name: "replay", job: Job::Verify, setup: false, needs_mesen: false, about: "fail-closed controller replay and negative controls" },
    Stage { name: "midnight", job: Job::Verify, setup: false, needs_mesen: false, about: "Midnight Signal EN and JA suite" },
    Stage { name: "kit", job: Job::Verify, setup: false, needs_mesen: false, about: "kit reference games, the Pulse Deck save gallery and the wait companion on Midnight Desk" },
    Stage { name: "idea-forge", job: Job::Verify, setup: false, needs_mesen: false, about: "Idea Forge evidence receipt and cartridge parity on both mappers with a corrupted-model control" },
    Stage { name: "research", job: Job::Verify, setup: false, needs_mesen: false, about: "research ROMs" },
    Stage { name: "preflight", job: Job::Verify, setup: false, needs_mesen: false, about: "rom-check on every built ROM, playtest, speedrun and the route smoke" },
    Stage { name: "playtest-kit", job: Job::Verify, setup: false, needs_mesen: false, about: "build the flash-cart playtest kit in a temporary directory and match its manifest to build-all" },
    Stage { name: "foundry", job: Job::Verify, setup: false, needs_mesen: false, about: "custom foundry smoke export and frozen eval" },
    Stage { name: "train-check", job: Job::Verify, setup: false, needs_mesen: false, about: "trainer derivatives, exact resume and student replay" },
    Stage { name: "evals", job: Job::Verify, setup: false, needs_mesen: false, about: "run, agent, eval, game-maker smoke, scene-check and starter-check" },
    Stage { name: "readme-captures", job: Job::Verify, setup: false, needs_mesen: false, about: "regenerate the README screenshots from build-all ROMs and match docs/captures/readme byte for byte" },
    Stage { name: "docs-links", job: Job::Verify, setup: false, needs_mesen: false, about: "every relative link, anchor and image in the project Markdown resolves (no network)" },
    Stage { name: "hygiene", job: Job::Verify, setup: false, needs_mesen: false, about: "repository hygiene" },
    Stage { name: "mesen-fetch", job: Job::Mesen, setup: true, needs_mesen: true, about: "download and unpack Linux x64 MesenCE 2.2.1 with SHA-256 checks (skipped when already pinned)" },
    Stage { name: "mesen-build", job: Job::Mesen, setup: false, needs_mesen: true, about: "check the MesenCE executable hash and build every cartridge" },
    Stage { name: "packed-head", job: Job::Mesen, setup: false, needs_mesen: true, about: "packed heads in MesenCE" },
    Stage { name: "mesen-stock", job: Job::Mesen, setup: false, needs_mesen: true, about: "strict stock suite in MesenCE" },
    Stage { name: "mesen-midnight", job: Job::Mesen, setup: false, needs_mesen: true, about: "Midnight Signal EN and JA in MesenCE" },
    Stage { name: "mesen-kit", job: Job::Mesen, setup: false, needs_mesen: true, about: "kit routes in MesenCE and the docs/verification.md coverage table" },
    Stage { name: "mesen-route", job: Job::Mesen, setup: false, needs_mesen: true, about: "cold-start completion movies for Comet Dispatch, Museum and Tin Roof complete on the same frame in MesenCE" },
    Stage { name: "specialty", job: Job::Mesen, setup: false, needs_mesen: false, about: "train and verify specialty cartridges against committed receipts and galleries (MesenCE replays unless --no-mesen)" },
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum PinnedKind {
    Json,
    Tree,
    File,
    MarkdownBlock,
}

struct PinnedOutput {
    path: &'static str,
    stage: &'static str,
    command: &'static str,
    kind: PinnedKind,
}

/// Every committed receipt, capture tree, frame, and provenance block compared by `ci`.
const PINNED_OUTPUTS: &[PinnedOutput] = &[
    PinnedOutput { path: "docs/companion-chat.json", stage: "kit", command: "cargo t4n ci kit --write", kind: PinnedKind::Json },
    PinnedOutput { path: "docs/captures/companion/desk", stage: "kit", command: "cargo t4n ci kit --write", kind: PinnedKind::Tree },
    PinnedOutput { path: "test/corpus/registry.json", stage: "evals", command: "cargo t4n ci evals --write", kind: PinnedKind::Json },
    PinnedOutput { path: "docs/eval-receipts.json", stage: "evals", command: "cargo t4n ci evals --write", kind: PinnedKind::Json },
    PinnedOutput { path: "docs/verification-summary.json", stage: "evals", command: "cargo t4n receipt-lint --write", kind: PinnedKind::Json },
    PinnedOutput { path: "README.md", stage: "evals", command: "cargo t4n receipt-lint --write", kind: PinnedKind::MarkdownBlock },
    PinnedOutput { path: "docs/captures/game-art", stage: "evals", command: "cargo t4n scene-check --write", kind: PinnedKind::Tree },
    PinnedOutput { path: "docs/captures.md", stage: "evals", command: "cargo t4n scene-check --write", kind: PinnedKind::MarkdownBlock },
    PinnedOutput { path: "docs/verification.md", stage: "mesen-kit", command: "cargo t4n ci mesen-kit --write --mesen <path>", kind: PinnedKind::MarkdownBlock },
    PinnedOutput { path: "docs/captures/readme", stage: "readme-captures", command: "cargo t4n ci readme-captures --write", kind: PinnedKind::Tree },
    PinnedOutput { path: "docs/imagine-pixels.json", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Json },
    PinnedOutput { path: "docs/imagine-grade.json", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Json },
    PinnedOutput { path: "docs/stroke-controls.json", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Json },
    PinnedOutput { path: "docs/captures/imagine", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Tree },
    PinnedOutput { path: "docs/companion-imagine.json", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Json },
    PinnedOutput { path: "docs/captures/companion/imagine", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Tree },
    PinnedOutput { path: "docs/transfer.json", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Json },
    PinnedOutput { path: "docs/captures/transfer", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Tree },
    PinnedOutput { path: "docs/imagine-refinement.json", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Json },
    PinnedOutput { path: "docs/imagine-refined-pixels.json", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Json },
    PinnedOutput { path: "docs/captures/imagine-refinement/bicycle.png", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::File },
    PinnedOutput { path: "docs/captures/imagine-refinement/cat.png", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::File },
    PinnedOutput { path: "docs/captures/imagine-refinement/whale.png", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::File },
    PinnedOutput { path: "docs/studio-pixels.json", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Json },
    PinnedOutput { path: "docs/captures/studio", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Tree },
    PinnedOutput { path: "docs/studio-grade.json", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Json },
    PinnedOutput { path: "docs/studio-nib.json", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Json },
    PinnedOutput { path: "docs/captures/companion/studio", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Tree },
    PinnedOutput { path: "docs/voice-study.json", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Json },
    PinnedOutput { path: "docs/voice-booth-replay.json", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Json },
    PinnedOutput { path: "docs/captures/voice-booth", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Tree },
    PinnedOutput { path: "docs/game-image-replay.json", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Json },
    PinnedOutput { path: "docs/game-speech-replay.json", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Json },
    PinnedOutput { path: "docs/captures/game-components", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Tree },
    PinnedOutput { path: "docs/studio-prints.json", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Json },
    PinnedOutput { path: "docs/captures/studio-prints", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Tree },
    PinnedOutput { path: "docs/captures/tile-study/report.json", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Json },
    PinnedOutput { path: "docs/captures/tile-study", stage: "specialty", command: "cargo t4n ci specialty --write --no-mesen", kind: PinnedKind::Tree },
];

/// JSON keys whose changes represent build/provenance digest drift rather than content changes.
/// Content-bearing digests (pixels_sha256, tile_stream_sha256, model_sha256, etc.) are excluded.
const PROVENANCE_KEYS: &[&str] = &[
    "rom_sha256",
    "sxrom_rom_sha256",
    "mmc5_rom_sha256",
    "packed_tables_sha256",
    "emulator_source_sha256",
    "controller_driver_sha256",
    "plan_commit",
];

fn pinned_command(path: &str, expected_kind: PinnedKind) -> Result<&'static str, String> {
    PINNED_OUTPUTS
        .iter()
        .find(|p| p.path == path && p.kind == expected_kind)
        .map(|p| p.command)
        .ok_or_else(|| format!("unregistered pinned output: {path}"))
}

fn check_write_allowed(write: bool, in_ci: bool, stage_name: Option<&str>) -> Result<(), String> {
    if !write {
        return Ok(());
    }
    if in_ci {
        return Err("ci --write is not allowed in CI (GITHUB_ACTIONS is set)".into());
    }
    if let Some(name) = stage_name
        && !PINNED_OUTPUTS.iter().any(|p| p.stage == name)
    {
        return Err(format!("ci {name} has no pinned outputs to regenerate with --write"));
    }
    Ok(())
}

struct Options {
    mesen: Option<PathBuf>,
    cc65_prefix: PathBuf,
    mesen_prefix: PathBuf,
    write: bool,
}

fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

fn usage() -> String {
    let mut text = String::from(
        "usage:\n  tokens4nes-cli ci <stage> [--write] [--no-mesen] [--mesen <path>] [--cc65-prefix <dir>] [--mesen-prefix <dir>]\n  tokens4nes-cli ci verify | mesen          run one CI job's stages in order\n  tokens4nes-cli ci local [--no-mesen] [--only a,b] [--skip a,b] [--with-setup] [--mesen <path>]\n  tokens4nes-cli ci list\n\nstages:\n",
    );
    for s in STAGES {
        let job = if s.job == Job::Verify { "verify" } else { "mesen " };
        text.push_str(&format!("  {:<15} [{job}] {}\n", s.name, s.about));
    }
    text
}

pub fn run(args: &[String]) -> Result<(), String> {
    enter_repo_root()?;
    check_pins()?;
    let mut opts = Options {
        mesen: None,
        cc65_prefix: home().join(".local/cc65"),
        mesen_prefix: home().join(".local/mesen"),
        write: false,
    };
    let mut positional = Vec::new();
    let mut only: Option<Vec<String>> = None;
    let mut skip: Vec<String> = Vec::new();
    let (mut no_mesen, mut with_setup) = (false, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| format!("{a} needs a value"));
        match a.as_str() {
            "--mesen" => opts.mesen = Some(PathBuf::from(value()?)),
            "--cc65-prefix" => opts.cc65_prefix = PathBuf::from(value()?),
            "--mesen-prefix" => opts.mesen_prefix = PathBuf::from(value()?),
            "--only" => only = Some(value()?.split(',').map(str::to_owned).collect()),
            "--skip" => skip.extend(value()?.split(',').map(str::to_owned)),
            "--no-mesen" => no_mesen = true,
            "--with-setup" => with_setup = true,
            "--write" => opts.write = true,
            "-h" | "--help" => {
                print!("{}", usage());
                return Ok(());
            }
            flag if flag.starts_with("--") => return Err(format!("unknown ci flag {flag}\n{}", usage())),
            _ => positional.push(a.clone()),
        }
    }
    let in_ci = std::env::var_os("GITHUB_ACTIONS").is_some();
    for name in only.iter().flatten().chain(&skip) {
        if !STAGES.iter().any(|s| s.name == name) {
            return Err(format!("unknown ci stage {name}\n{}", usage()));
        }
    }
    let [what] = positional.as_slice() else {
        return Err(usage());
    };
    match what.as_str() {
        "list" => {
            print!("{}", usage());
            Ok(())
        }
        "local" => {
            if opts.write {
                return Err("ci --write applies to one stage at a time (for example: cargo t4n ci kit --write)".into());
            }
            let picked: Vec<&Stage> = STAGES
                .iter()
                .filter(|s| match &only {
                    Some(names) => names.iter().any(|n| n == s.name),
                    None => with_setup || !s.setup,
                })
                .filter(|s| !skip.iter().any(|n| n == s.name))
                .filter(|s| !(no_mesen && s.needs_mesen))
                .collect();
            if picked.is_empty() {
                return Err("no local stages selected. Check --only, --skip and --no-mesen".into());
            }
            add_cc65_to_path(&opts.cc65_prefix, picked.iter().any(|s| s.name == "cc65"));
            run_sequence(&picked, &opts, no_mesen)
        }
        "verify" | "mesen" => {
            if opts.write {
                return Err(format!("ci {what} cannot use --write; run one stage locally"));
            }
            let job = if what == "verify" { Job::Verify } else { Job::Mesen };
            let picked: Vec<&Stage> = STAGES.iter().filter(|s| s.job == job && !s.setup).collect();
            run_sequence(&picked, &opts, false)
        }
        name => match STAGES.iter().find(|s| s.name == name) {
            Some(stage) => {
                check_write_allowed(opts.write, in_ci, Some(stage.name))?;
                check_host(stage, no_mesen, cfg!(all(target_os = "linux", target_arch = "x86_64")))?;
                run_stage(stage.name, &opts, no_mesen)
            }
            None => Err(format!("unknown ci stage {name}\n{}", usage())),
        },
    }
}

fn check_host(stage: &Stage, no_mesen: bool, linux_x64: bool) -> Result<(), String> {
    if !linux_x64 && (stage.needs_mesen || (stage.name == "specialty" && !no_mesen)) {
        return Err(format!(
            "ci {} uses the pinned Linux x64 MesenCE build. For the portable stages run cargo t4n ci local --no-mesen",
            stage.name
        ));
    }
    Ok(())
}

fn run_sequence(stages: &[&Stage], opts: &Options, no_mesen: bool) -> Result<(), String> {
    // Reject an incompatible plan before downloading or building anything.
    for stage in stages {
        check_host(stage, no_mesen, cfg!(all(target_os = "linux", target_arch = "x86_64")))?;
    }
    let started = std::time::Instant::now();
    for (i, stage) in stages.iter().enumerate() {
        println!("\n==== ci {} ({}/{}): {} ====", stage.name, i + 1, stages.len(), stage.about);
        let t = std::time::Instant::now();
        run_stage(stage.name, opts, no_mesen).map_err(|e| format!("ci stage {} failed: {e}", stage.name))?;
        println!("==== ci {} passed in {:.1} s ====", stage.name, t.elapsed().as_secs_f64());
    }
    let names: Vec<&str> = stages.iter().map(|s| s.name).collect();
    println!(
        "\nci: {} stages passed in {:.1} s: {}",
        stages.len(),
        started.elapsed().as_secs_f64(),
        names.join(", ")
    );
    Ok(())
}

/// Find the checkout that contains this CLI and work from there, because every
/// verb resolves `build/`, `docs/` and `models/` relative to the repository root.
pub(crate) fn enter_repo_root() -> Result<(), String> {
    let start = std::env::current_dir().map_err(|e| e.to_string())?;
    let root = start
        .ancestors()
        .find(|d| d.join("tools/tokens4nes-cli/Cargo.toml").is_file() && d.join("AGENTS.md").is_file())
        .ok_or_else(|| format!("{} is not inside a Tokens4NES checkout", start.display()))?;
    std::env::set_current_dir(root).map_err(|e| e.to_string())
}

fn check_pins() -> Result<(), String> {
    for (key, pinned) in [("CC65_COMMIT", CC65_COMMIT), ("MESENCE_VERSION", MESENCE_VERSION), ("CARGO_DENY_VERSION", CARGO_DENY_VERSION)] {
        if let Ok(value) = std::env::var(key)
            && value != pinned
        {
            return Err(format!("{key}={value} disagrees with the pin {pinned} in ci.rs"));
        }
    }
    Ok(())
}

fn add_cc65_to_path(prefix: &Path, installing: bool) {
    let bin = prefix.join("bin");
    let path = std::env::var_os("PATH").unwrap_or_default();
    if (!installing && !cc65_bins(prefix)[0].is_file()) || std::env::split_paths(&path).next().as_ref() == Some(&bin) {
        return;
    }
    let joined = std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(&path)));
    if let Ok(joined) = joined {
        // SAFETY: called from `ci local` before any stage starts a thread.
        unsafe { std::env::set_var("PATH", joined) };
    }
}

fn verb(args: &[&str]) -> Result<(), String> {
    let owned: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    println!("-- tokens4nes-cli {}", args.join(" "));
    crate::dispatch(&owned)
}

/// Run this executable with `args` and write its standard output to `out`,
/// for verbs whose receipt is what they print.
fn capture(args: &[&str], out: &Path) -> Result<(), String> {
    println!("-- tokens4nes-cli {} > {}", args.join(" "), out.display());
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let file = fs::File::create(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let status = Command::new(exe)
        .args(args)
        .stdout(Stdio::from(file))
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("tokens4nes-cli {} failed ({status})", args.join(" ")));
    }
    Ok(())
}

// Launch the installed binary from a creator's directory, with no checkout in cwd.
fn external_starter(parent: &Path) -> Result<(), String> {
    let cwd = parent.join("first game");
    fs::create_dir(&cwd).map_err(|e| e.to_string())?;
    let kit = std::env::current_dir().map_err(|e| e.to_string())?;
    let cli = std::env::current_exe().map_err(|e| e.to_string())?;
    let run = |args: &[&str], success: bool| {
        let result = Command::new(&cli)
            .current_dir(&cwd)
            .arg("game-maker")
            .args(args)
            .arg("--repo-root")
            .arg(&kit)
            .arg("--json")
            .output()
            .map_err(|e| e.to_string())?;
        if result.status.success() != success {
            return Err(format!("external maker {args:?}: {result:?}"));
        }
        Ok(result.stdout)
    };
    run(
        &["scaffold", "--name", "clock", "--tokenizer", "absent.bin"],
        false,
    )?;
    let json = |output: Vec<u8>| {
        serde_json::from_slice::<serde_json::Value>(&output).map_err(|e| e.to_string())
    };
    let spec = json(run(
        &[
            "scaffold", "--name", "clock", "--genre", "cozy", "--out", "clock",
        ],
        true,
    )?)?;
    let source = cwd.join("clock/clock.inc");
    let before = fs::read_to_string(&source).map_err(|e| e.to_string())?;
    let edit = before.replace("A GREEN SPARK AT DUSK.", "TWO FIREFLIES RETURN. ");
    if edit == before || spec["status"] != "pass" {
        return Err("cozy starter has no editable dusk line".into());
    }
    fs::write(&source, &edit).map_err(|e| e.to_string())?;
    let args = [
        "verify",
        "--source",
        "clock",
        "--out",
        "out",
        "--capture",
        "preview.png",
    ];
    let report = json(run(&args, true)?)?;
    let read = |name| fs::read(cwd.join(name)).map_err(|e| e.to_string());
    let artifacts = || {
        Ok::<_, String>((
            read("out/rom_clock_sxrom.nes")?,
            read("out/rom_clock_sxrom.map")?,
            read("preview.png")?,
        ))
    };
    let good = artifacts()?;
    let (width, height, _) = crate::save::png_decode(&good.2)?;
    if report["rom_sha256"] != sha256_hex(&good.0)
        || report["live_tokens"] != 4
        || !good.0.windows(21).any(|w| w == b"TWO FIREFLIES RETURN.")
        || (width, height) != (1024, 960)
    {
        return Err(format!(
            "external starter receipt or edited scene mismatch: {report}"
        ));
    }
    fs::write(source, format!("{edit}\n.error \"broken scene\"\n")).map_err(|e| e.to_string())?;
    let failed = json(run(&args, false)?)?;
    if failed["ok"] != false || artifacts()? != good {
        return Err("broken external starter replaced a verified build".into());
    }
    Ok(())
}
fn tool(program: &str, args: &[&str]) -> Result<(), String> {
    tool_in(Path::new("."), program, args)
}

fn tool_in(dir: &Path, program: &str, args: &[&str]) -> Result<(), String> {
    println!("-- {program} {}", args.join(" "));
    let status = Command::new(program)
        .current_dir(dir)
        .args(args)
        .status()
        .map_err(|e| format!("cannot run {program}: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("{program} {} failed ({status})", args.join(" "))) }
}

fn mesen_binary(opts: &Options) -> PathBuf {
    opts.mesen.clone().unwrap_or_else(|| opts.mesen_prefix.join("Mesen"))
}

fn run_stage(name: &str, opts: &Options, no_mesen: bool) -> Result<(), String> {
    let mesen = mesen_binary(opts);
    let mesen_s = mesen.display().to_string();
    let m = mesen_s.as_str();
    match name {
        "toolchain" => {
            tool("rustc", &["--version"])?;
            tool(&cargo(), &["--version"])
        }
        "cc65" => build_cc65(&opts.cc65_prefix),
        "cc65-path" => cc65_path(&opts.cc65_prefix),
        "models" => fetch_models(),
        "rust" => {
            let manifest = "tools/tokens4nes-cli/Cargo.toml";
            tool(&cargo(), &["test", "--locked", "--manifest-path", manifest])?;
            tool(&cargo(), &["build", "--locked", "--release", "--manifest-path", manifest])
        }
        "clippy" => {
            for manifest in CRATES {
                if !cfg!(target_os = "linux") && manifest.contains("mesen-wav-shim") {
                    println!("-- [SKIP] clippy on {manifest} (Linux LD_PRELOAD shim)");
                    continue;
                }
                tool(&cargo(), &["clippy", "--locked", "--all-targets", "--manifest-path", manifest, "--", "-D", "warnings"])?;
            }
            Ok(())
        }
        "advisories" => advisories(),
        "playtest-kit" => crate::playtest_kit::ci_check(),
        "audit" => {
            verb(&["doctor", "--model", MODEL, "--tokenizer", TOKENIZER])?;
            verb(&["audit"])
        }
        "kit" => {
            verb(&["kit"])?;
            verb(&["console-bench", "decisions"])?;
            verb(&["prefix-check"])?;
            verb(&["save", "check", "pulse-deck"])?;
            let run = RunDirectory::create(&std::env::temp_dir())?;
            let gallery = run.0.join("companion");
            capture(&["console-bench", "companion-chat", &gallery.display().to_string()], &run.0.join("companion.json"))?;
            check_pinned_json("docs/companion-chat.json", &run.0.join("companion.json"), opts.write)?;
            check_pinned_tree("docs/captures/companion/desk", &gallery, opts.write)
        }
        "idea-forge" => {
            let scratch = RunDirectory::create(&std::env::temp_dir())?;
            for target in ["idea-forge", "idea-forge-mmc5"] {
                let dest = scratch.0.join(target);
                let out = dest.to_str().ok_or("invalid build path")?;
                let args = ["build", "--target", target, "--out-dir", out];
                verb(&[&args[..], &["--dry-run", "--json"]].concat())?;
                if verb(&[&args[..], &["--model", MODEL]].concat()).is_ok() || dest.exists() {
                    return Err("Idea Forge accepted an override or wrote output during planning".into());
                }
                let (_, _, file) = crate::target_spec(target)?;
                for extra in [&[][..], &["--force"]] {
                    verb(&[&args[..], extra].concat())?;
                    same_file(&Path::new("build").join(file), &dest.join(file))?;
                }
            }
            verb(&["idea-forge", "evidence"])?;
            verb(&["idea-forge", "check"])?;
            verb(&["idea-forge", "phase2"])
        }
        "t3" => verb(&["t3", "--check-readme"]),
        "t1t2" => verb(&["t1t2", "--check-readme"]),
        "build-all" | "t0" | "replay" | "midnight" | "research" => verb(&[name]),
        "hygiene" => {
            verb(&["hygiene"])?;
            crate::receipt_lint::check(Path::new("."), false)
        }
        "preflight" => {
            let mut roms: Vec<PathBuf> = fs::read_dir("build")
                .map_err(|e| format!("build/: {e}"))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "nes") && p.is_file())
                .collect();
            roms.sort();
            if roms.is_empty() {
                return Err("no build/*.nes to preflight; run build-all first".into());
            }
            for rom in &roms {
                verb(&["rom-check", &rom.display().to_string()])?;
            }
            println!("rom-check passed on {} ROMs", roms.len());
            verb(&["playtest"])?;
            verb(&["player-check"])?;
            verb(&["speedrun", "--budget", "16"])?;
            verb(&["route", "smoke"])
        }
        "foundry" => {
            verb(&["foundry", "smoke-export", "--out-model", "build/ci_smoke.bin", "--out-manifest", "build/ci_smoke.json"])?;
            verb(&["foundry", "eval", "--stock", MODEL, "--student", "build/ci_smoke.bin", "--manifest", "build/ci_smoke.json", "--tokenizer", TOKENIZER, "--work-dir", "build/ci_foundry"])
        }
        "train-check" => verb(&["foundry", "train-check"]),
        "evals" => {
            verb(&["run", "--prompt", "One sunny day,", "--max-tokens", "16", "--rep-pen", "--json"])?;
            verb(&["agent", "--max-turns", "4", "--json"])?;
            let scratch = RunDirectory::create(&std::env::temp_dir())?;
            let file = scratch.0.join("registry.json");
            capture(&["eval-registry"], &file)?;
            check_pinned_json("test/corpus/registry.json", &file, opts.write)?;
            let receipt = scratch.0.join("receipt.json");
            verb(&["eval", "--out", receipt.to_str().ok_or("invalid evaluation path")?])?;
            check_pinned_json("docs/eval-receipts.json", &receipt, opts.write)?;
            verb(&["game-maker", "create", "--idea", "Starlight Harbor", "--name", "ci_gm_smoke", "--genre", "cozy", "--voice", "--sram", "--provider", "mock", "--out", "build/ci_gm_smoke", "--force"])?;
            external_starter(&scratch.0)?;
            crate::nes_emu::saga::check()?;
            crate::utility_starter::check()?;
            crate::scene_composer::check()?;
            crate::tool_routing::check()?;
            crate::region::check()?;
            crate::formant_speech::check(Path::new("."))?;
            crate::eval_rigor::check(Path::new("."))?;
            crate::receipt_lint::check(Path::new("."), opts.write)?;
            crate::chat_foundry::check()?;
            crate::native_graphics::check(Path::new("."))?;
            crate::lookback::check()?;
            crate::fact_ledger::check(Path::new("."))?;
            crate::kv_ring::check()?;
            crate::equal_cost::check()?;
            crate::music_deadline::check()?;
            crate::g2p_tree::check()?;
            crate::nes_emu::bell_below::check()?;
            crate::bell_cart::check::check(false)?;
            if opts.write {
                verb(&["scene-check", "--write"])?;
            } else {
                verb(&["scene-check"])?;
            }
            verb(&["starter-check"])?;
            fs::remove_dir_all("build/ci_gm_smoke").map_err(|e| format!("remove build/ci_gm_smoke: {e}"))
        }
        "mesen-fetch" => fetch_mesen(&opts.mesen_prefix),
        "mesen-build" => {
            check_mesen(&mesen)?;
            verb(&["build-all"])
        }
        "packed-head" => verb(&["packed-head-check", "--mesen", m]),
        "mesen-stock" => verb(&["mesen-verify", "--mesen", m]),
        "mesen-midnight" => verb(&["mesen-midnight", "--mesen", m]),
        "mesen-kit" => {
            verb(&["mesen-kit", "--mesen", m])?;
            let report = fs::read_to_string("build/mesen-kit.md").map_err(|e| format!("build/mesen-kit.md: {e}"))?;
            append_step_summary(&report)?;
            let coverage = kit_coverage(&report);
            fs::write("build/kit-coverage.md", &coverage).map_err(|e| e.to_string())?;
            check_pinned_kit_coverage("docs/verification.md", &coverage, opts.write)
        }
        "mesen-route" => verb(&["route", "mesen-gate", "--mesen", m]),
        "readme-captures" => {
            let run = RunDirectory::create(&std::env::temp_dir())?;
            let out = run.0.join("readme");
            verb(&["captures", "readme", "--out", &out.display().to_string()])?;
            check_pinned_tree("docs/captures/readme", &out, opts.write)?;
            crate::readme_captures::check_committed(Path::new("."))
        }
        "docs-links" => verb(&["docs-links"]),
        "specialty" => specialty(if no_mesen { None } else { Some(m) }, opts.write),
        other => Err(format!("unknown ci stage {other}")),
    }
}

/// Both host crates, for the clippy and advisories stages.
const CRATES: [&str; 2] = ["tools/tokens4nes-cli/Cargo.toml", "tools/mesen-wav-shim/Cargo.toml"];

/// Fetch stories260K.bin and tok512.bin into `models/` with exact size and SHA-256.
pub(crate) fn fetch_models() -> Result<(), String> {
    fs::create_dir_all("models").map_err(|e| e.to_string())?;
    fetch_pinned(MODEL_URL, Path::new(MODEL), MODEL_BYTES, MODEL_SHA256, 300)?;
    fetch_pinned(TOKENIZER_URL, Path::new(TOKENIZER), TOKENIZER_BYTES, TOKENIZER_SHA256, 120)
}

/// cargo-deny over both crates with `tools/deny.toml`: RustSec advisories, licenses,
/// duplicate or wildcard versions and crate sources. On the runner it installs the
/// pinned release with `cargo install --locked` when the cached one is missing;
/// on a workstation without cargo-deny the stage says so and skips.
fn advisories() -> Result<(), String> {
    let version = Command::new(cargo()).args(["deny", "--version"]).output().ok().filter(|o| o.status.success());
    let version = version.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    let pinned = format!("cargo-deny {CARGO_DENY_VERSION}");
    if version.as_deref() != Some(pinned.as_str()) {
        if std::env::var_os("GITHUB_ACTIONS").is_some() {
            tool(&cargo(), &["install", "--locked", "--force", "cargo-deny", "--version", CARGO_DENY_VERSION])?;
        } else if version.is_none() {
            println!("-- [SKIP] cargo-deny is not installed; CI runs this stage with {pinned} (cargo install --locked cargo-deny --version {CARGO_DENY_VERSION})");
            return Ok(());
        } else {
            println!("-- note: local {} differs from the CI pin {pinned}", version.unwrap_or_default());
        }
    }
    for manifest in CRATES {
        if !cfg!(target_os = "linux") && manifest.contains("mesen-wav-shim") {
            println!("-- [SKIP] cargo-deny on {manifest} (Linux LD_PRELOAD shim)");
            continue;
        }
        tool(&cargo(), &["deny", "--manifest-path", manifest, "--config", "tools/deny.toml", "--locked", "check"])?;
    }
    Ok(())
}

fn cargo() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".into())
}

fn cc65_bins(prefix: &Path) -> [PathBuf; 3] {
    ["ca65", "ld65", "sim65"].map(|t| prefix.join("bin").join(format!("{t}{}", std::env::consts::EXE_SUFFIX)))
}

/// Each tool must run and report the pinned commit, e.g. `ca65 V2.19 - Git 02647328e`.
fn cc65_pinned(prefix: &Path) -> Result<(), String> {
    for bin in cc65_bins(prefix) {
        let out = Command::new(&bin)
            .arg("--version")
            .output()
            .map_err(|e| format!("{}: {e}", bin.display()))?;
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        let line = text.lines().next().unwrap_or("").trim().to_string();
        println!("{line}");
        if !out.status.success() || !line.contains(&format!("Git {}", &CC65_COMMIT[..9])) {
            return Err(format!("{} does not report pinned cc65 commit {}: {line}", bin.display(), &CC65_COMMIT[..9]));
        }
    }
    Ok(())
}

fn cc65_path(prefix: &Path) -> Result<(), String> {
    cc65_pinned(prefix)?;
    if let Some(file) = std::env::var_os("GITHUB_PATH") {
        use std::io::Write;
        let mut f = fs::OpenOptions::new().append(true).create(true).open(&file).map_err(|e| e.to_string())?;
        writeln!(f, "{}", prefix.join("bin").display()).map_err(|e| e.to_string())?;
        println!("added {} to GITHUB_PATH", prefix.join("bin").display());
    }
    Ok(())
}

/// Build ca65, ld65 and sim65 from the pinned commit with the runner's git, make
/// and C compiler, then install them under `prefix/bin`.
fn build_cc65(prefix: &Path) -> Result<(), String> {
    if cc65_pinned(prefix).is_ok() {
        println!("pinned cc65 already present in {}", prefix.join("bin").display());
        return Ok(());
    }
    let work = RunDirectory::create(&std::env::temp_dir())?;
    let src = work.0.join("cc65");
    // Pass the canonical temporary path as the working directory. Git for
    // Windows rejects a verbatim Windows path as its clone destination.
    tool_in(&work.0, "git", &["clone", "--quiet", "-c", "core.abbrev=9", CC65_REPO, "cc65"])?;
    tool_in(&src, "git", &["checkout", "--quiet", CC65_COMMIT])?;
    let head = Command::new("git").current_dir(&src).args(["rev-parse", "HEAD"]).output().map_err(|e| e.to_string())?;
    let head = String::from_utf8_lossy(&head.stdout).trim().to_string();
    if head != CC65_COMMIT {
        return Err(format!("cc65 checkout is at {head}, expected {CC65_COMMIT}"));
    }
    let jobs = std::thread::available_parallelism().map_or(2, |n| n.get());
    let mut make_cmd = Command::new("make");
    make_cmd.current_dir(&src).args([&format!("-j{jobs}"), "ca65", "ld65", "sim65"]);
    #[cfg(windows)]
    {
        let mut dirs: Vec<PathBuf> = [
            r"C:\msys64\ucrt64\bin",
            r"C:\msys64\mingw64\bin",
            r"C:\msys64\usr\bin",
        ]
        .into_iter()
        .map(PathBuf::from)
        .filter(|d| d.is_dir())
        .collect();
        if !dirs.is_empty() {
            let current = std::env::var_os("PATH").unwrap_or_default();
            dirs.extend(std::env::split_paths(&current));
            if let Ok(joined) = std::env::join_paths(dirs) {
                make_cmd.env("PATH", joined);
            }
            make_cmd.env("MSYSTEM", "UCRT64");
        }
    }
    println!("-- make -j{jobs} ca65 ld65 sim65");
    let status = make_cmd.status().map_err(|e| format!("cannot run make: {e}"))?;
    if !status.success() {
        return Err(format!("make -j{jobs} ca65 ld65 sim65 failed ({status})"));
    }
    let bin = prefix.join("bin");
    fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
    for (from, to) in cc65_bins(&src).into_iter().zip(cc65_bins(prefix)) {
        fs::copy(&from, &to).map_err(|e| format!("install {} at {}: {e}", from.display(), to.display()))?;
    }
    cc65_pinned(prefix)
}

/// Download `url` to `dest` with curl, refusing more than `bytes` bytes, then
/// require exactly `bytes` bytes with SHA-256 `sha`. An existing `dest` is kept
/// only if it already matches; a mismatching one is an error, never overwritten.
pub(crate) fn fetch_pinned(url: &str, dest: &Path, bytes: u64, sha: &str, max_time: u32) -> Result<(), String> {
    let matches = |p: &Path| -> Result<bool, String> {
        let data = read_bounded(p, bytes)?;
        Ok(data.len() as u64 == bytes && sha256_hex(&data) == sha)
    };
    if dest.exists() {
        if matches(dest)? {
            println!("{} already present (SHA-256 {sha})", dest.display());
            return Ok(());
        }
        return Err(format!("existing {} does not match pinned SHA-256 {sha}; remove it to fetch again", dest.display()));
    }
    let parent = dest.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let staging = RunDirectory::create(parent)?;
    let staged = staging.0.join("download");
    println!("-- fetch {url}");
    let status = Command::new("curl")
        .args(["-q", "--fail", "--silent", "--show-error", "--location", "--proto", "=https", "--proto-redir", "=https", "--retry", "2", "--max-time"])
        .arg(max_time.to_string())
        .arg("--max-filesize")
        .arg(bytes.to_string())
        .arg("--output")
        .arg(&staged)
        .arg(url)
        .status()
        .map_err(|e| format!("cannot run curl: {e}"))?;
    if !status.success() {
        return Err(format!("download of {url} failed ({status})"));
    }
    if !matches(&staged)? {
        return Err(format!("{url} does not match the pinned size {bytes} and SHA-256 {sha}"));
    }
    fs::rename(&staged, dest).map_err(|e| e.to_string())?;
    println!("{} verified (SHA-256 {sha})", dest.display());
    Ok(())
}

fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut data = Vec::new();
    file.take(limit + 1).read_to_end(&mut data).map_err(|e| e.to_string())?;
    Ok(data)
}

fn check_mesen(binary: &Path) -> Result<(), String> {
    let data = read_bounded(binary, MESEN_BYTES)?;
    let got = sha256_hex(&data);
    if data.len() as u64 != MESEN_BYTES || got != MESEN_SHA256 {
        return Err(format!("{} is not the pinned MesenCE {MESENCE_VERSION} executable (SHA-256 {got}, expected {MESEN_SHA256})", binary.display()));
    }
    println!("{}: OK (SHA-256 {MESEN_SHA256})", binary.display());
    Ok(())
}

/// Download the official MesenCE release, check the archive and the unpacked
/// executable against their pinned SHA-256, and install it as `prefix/Mesen`.
fn fetch_mesen(prefix: &Path) -> Result<(), String> {
    let binary = prefix.join("Mesen");
    if check_mesen(&binary).is_ok() {
        return Ok(());
    }
    if binary.exists() {
        return Err(format!("{} exists but is not the pinned MesenCE; remove it to fetch again", binary.display()));
    }
    fs::create_dir_all(prefix).map_err(|e| e.to_string())?;
    let work = RunDirectory::create(prefix)?;
    let zip = work.0.join("mesen.zip");
    fetch_pinned(MESEN_ZIP_URL, &zip, MESEN_ZIP_BYTES, MESEN_ZIP_SHA256, 600)?;
    let archive = fs::read(&zip).map_err(|e| e.to_string())?;
    let exe = unzip_entry(&archive, "Mesen", MESEN_BYTES)?;
    let staged = work.0.join("Mesen");
    fs::write(&staged, exe).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&staged, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    check_mesen(&staged)?;
    fs::rename(&staged, &binary).map_err(|e| e.to_string())?;
    check_mesen(&binary)
}

fn le16(b: &[u8], at: usize) -> Result<usize, String> {
    b.get(at..at + 2).map(|s| usize::from(u16::from_le_bytes([s[0], s[1]]))).ok_or_else(|| "truncated zip".to_string())
}
fn le32(b: &[u8], at: usize) -> Result<usize, String> {
    b.get(at..at + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize).ok_or_else(|| "truncated zip".to_string())
}

/// Read one stored or deflated entry from a zip archive through its central
/// directory, refusing more than `limit` bytes and checking its CRC-32.
pub(crate) fn unzip_entry(zip: &[u8], name: &str, limit: u64) -> Result<Vec<u8>, String> {
    let floor = zip.len().saturating_sub(22 + 65_535);
    let eocd = (floor..zip.len().saturating_sub(21))
        .rev()
        .find(|&i| zip[i..i + 4] == [0x50, 0x4b, 0x05, 0x06])
        .ok_or("zip end of central directory not found")?;
    let entries = le16(zip, eocd + 10)?;
    let mut at = le32(zip, eocd + 16)?;
    for _ in 0..entries {
        if zip.get(at..at + 4) != Some(&[0x50, 0x4b, 0x01, 0x02][..]) {
            return Err("bad zip central directory".into());
        }
        let (method, crc) = (le16(zip, at + 10)?, le32(zip, at + 16)? as u32);
        let (packed, size) = (le32(zip, at + 20)?, le32(zip, at + 24)?);
        let (n, extra, comment) = (le16(zip, at + 28)?, le16(zip, at + 30)?, le16(zip, at + 32)?);
        let local = le32(zip, at + 42)?;
        let entry = zip.get(at + 46..at + 46 + n).ok_or("truncated zip")?;
        at += 46 + n + extra + comment;
        if entry != name.as_bytes() {
            continue;
        }
        if size as u64 > limit {
            return Err(format!("zip entry {name} is {size} bytes, over the {limit} byte limit"));
        }
        if zip.get(local..local + 4) != Some(&[0x50, 0x4b, 0x03, 0x04][..]) {
            return Err("bad zip local header".into());
        }
        let start = local + 30 + le16(zip, local + 26)? + le16(zip, local + 28)?;
        let raw = zip.get(start..start + packed).ok_or("truncated zip entry")?;
        let data = match method {
            0 => raw.to_vec(),
            8 => {
                let mut out = Vec::with_capacity(size);
                flate2::read::DeflateDecoder::new(raw)
                    .take(limit + 1)
                    .read_to_end(&mut out)
                    .map_err(|e| format!("inflate {name}: {e}"))?;
                out
            }
            m => return Err(format!("unsupported zip method {m} for {name}")),
        };
        let mut check = flate2::Crc::new();
        check.update(&data);
        if data.len() != size || check.sum() != crc {
            return Err(format!("zip entry {name} fails its size or CRC-32 check"));
        }
        return Ok(data);
    }
    Err(format!("zip has no entry {name}"))
}

fn append_step_summary(text: &str) -> Result<(), String> {
    let Some(file) = std::env::var_os("GITHUB_STEP_SUMMARY") else { return Ok(()) };
    use std::io::Write;
    let mut f = fs::OpenOptions::new().append(true).create(true).open(file).map_err(|e| e.to_string())?;
    f.write_all(text.as_bytes()).map_err(|e| e.to_string())
}

/// Group the routes of `build/mesen-kit.md` by cartridge, in first-seen order:
/// a row `| name | route | ...` with a lowercase build name adds `route`.
fn kit_coverage(report: &str) -> String {
    let mut order: Vec<(String, Vec<String>)> = Vec::new();
    for line in report.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let is_row = fields.len() >= 4
            && fields[0] == "|"
            && fields[2] == "|"
            && !fields[1].is_empty()
            && fields[1].bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        if !is_row {
            continue;
        }
        let (name, route) = (fields[1].to_string(), fields[3].to_string());
        match order.iter_mut().find(|(n, _)| *n == name) {
            Some((_, routes)) => routes.push(route),
            None => order.push((name, vec![route])),
        }
    }
    let mut out = String::from("| Cartridge build | Routes verified by MesenCE |\n| --- | --- |\n");
    for (name, routes) in order {
        out.push_str(&format!("| {name} | {} |\n", routes.join(", ")));
    }
    out
}

/// The lines between the kit-coverage markers of docs/verification.md.
fn documented_coverage(doc: &str) -> Result<String, String> {
    let mut inside = false;
    let mut found = false;
    let mut out = String::new();
    for line in doc.lines() {
        if line.contains("<!-- kit-coverage-begin -->") {
            inside = true;
            found = true;
        }
        if inside && !line.contains("<!--") {
            out.push_str(line);
            out.push('\n');
        }
        if line.contains("<!-- kit-coverage-end -->") {
            inside = false;
        }
    }
    if found { Ok(out) } else { Err("docs/verification.md has no kit-coverage block".into()) }
}

/// Fail with the first differing lines when `actual` is not `expected`.
fn same_text(expected_name: &str, expected: &str, actual_name: &str, actual: &str) -> Result<(), String> {
    if expected == actual {
        println!("same: {expected_name} == {actual_name}");
        return Ok(());
    }
    Err(format!("{expected_name} differs from {actual_name}:\n{}", first_difference(expected, actual)))
}

fn first_difference(expected: &str, actual: &str) -> String {
    let (a, b): (Vec<&str>, Vec<&str>) = (expected.lines().collect(), actual.lines().collect());
    let first = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
    let mut out = format!(
        "  expected {} lines, got {}; first difference at line {}\n",
        a.len(),
        b.len(),
        first + 1
    );
    let clip = |s: &str| if s.len() > 240 { format!("{}...", &s[..s.floor_char_boundary(240)]) } else { s.to_string() };
    for line in &a[first.saturating_sub(2)..first] {
        out.push_str(&format!("   {}\n", clip(line)));
    }
    for line in first..(first + 6) {
        if let Some(x) = a.get(line) {
            out.push_str(&format!("  -{}\n", clip(x)));
        }
    }
    for line in first..(first + 6) {
        if let Some(y) = b.get(line) {
            out.push_str(&format!("  +{}\n", clip(y)));
        }
    }
    if a.len() == b.len() && a == b {
        out.push_str("  (lines agree; the files differ in line endings or a final newline)\n");
    }
    out
}

fn same_file(expected: &Path, actual: &Path) -> Result<(), String> {
    let a = fs::read(expected).map_err(|e| format!("{}: {e}", expected.display()))?;
    let b = fs::read(actual).map_err(|e| format!("{}: {e}", actual.display()))?;
    if a == b {
        println!("same: {} == {}", expected.display(), actual.display());
        return Ok(());
    }
    fn text(d: &[u8]) -> Option<&str> {
        std::str::from_utf8(d).ok().filter(|s| !s.bytes().any(|c| c < 9))
    }
    match (text(&a), text(&b)) {
        (Some(x), Some(y)) => Err(format!("{} differs from {}:\n{}", expected.display(), actual.display(), first_difference(x, y))),
        _ => {
            let at = a.iter().zip(&b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
            Err(format!(
                "{} ({} bytes, SHA-256 {}) differs from {} ({} bytes, SHA-256 {}) first at byte {at}",
                expected.display(),
                a.len(),
                sha256_hex(&a),
                actual.display(),
                b.len(),
                sha256_hex(&b)
            ))
        }
    }
}

fn tree(root: &Path) -> Result<Vec<(PathBuf, bool)>, String> {
    let mut out = Vec::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        let dir = root.join(&rel);
        for entry in fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = rel.join(entry.file_name());
            let is_dir = entry.file_type().map_err(|e| e.to_string())?.is_dir();
            if is_dir {
                stack.push(path.clone());
            }
            out.push((path, is_dir));
        }
    }
    out.sort();
    Ok(out)
}

/// Recursive comparison like `diff -qr`: the same entries on both sides and
/// byte-identical files. Lists every difference, with detail for the first.
pub(crate) fn same_tree(expected: &Path, actual: &Path) -> Result<(), String> {
    let (a, b) = (tree(expected)?, tree(actual)?);
    let mut problems = Vec::new();
    for (p, dir) in &a {
        match b.iter().find(|(q, _)| q == p) {
            None => problems.push(format!("only in {}: {}", expected.display(), p.display())),
            Some((_, d)) if d != dir => problems.push(format!("{} is a file on one side and a directory on the other", p.display())),
            Some(_) if !dir => {
                if let Err(e) = same_file(&expected.join(p), &actual.join(p)) {
                    problems.push(e);
                }
            }
            Some(_) => {}
        }
    }
    for (p, _) in &b {
        if !a.iter().any(|(q, _)| q == p) {
            problems.push(format!("only in {}: {}", actual.display(), p.display()));
        }
    }
    if problems.is_empty() {
        println!("same tree: {} == {} ({} entries)", expected.display(), actual.display(), a.len());
        return Ok(());
    }
    let shown: Vec<String> = problems.iter().take(12).cloned().collect();
    Err(format!(
        "{} differs from {} in {} entries:\n{}",
        expected.display(),
        actual.display(),
        problems.len(),
        shown.join("\n")
    ))
}

fn replace_documented_coverage(doc: &str, coverage: &str) -> Result<String, String> {
    let begin = "<!-- kit-coverage-begin -->";
    let end = "<!-- kit-coverage-end -->";
    let mut out = String::with_capacity(doc.len() + coverage.len());
    let mut inside = false;
    let mut found = false;
    for line in doc.split_inclusive('\n') {
        if line.contains(begin) {
            out.push_str(line);
            let eol = if line.ends_with("\r\n") { "\r\n" } else { "\n" };
            for cov_line in coverage.lines() {
                out.push_str(cov_line);
                out.push_str(eol);
            }
            inside = true;
            found = true;
            continue;
        }
        if line.contains(end) {
            inside = false;
            out.push_str(line);
            continue;
        }
        if !inside {
            out.push_str(line);
        }
    }
    if found && !inside {
        Ok(out)
    } else {
        Err("docs/verification.md has no balanced kit-coverage block".into())
    }
}

fn diff_json_values(
    key: Option<&str>,
    expected: &serde_json::Value,
    actual: &serde_json::Value,
    prov: &mut BTreeMap<String, usize>,
    content: &mut usize,
) {
    if expected == actual {
        return;
    }
    match (expected, actual) {
        (serde_json::Value::Object(a), serde_json::Value::Object(b)) => {
            for (k, av) in a {
                match b.get(k) {
                    Some(bv) => diff_json_values(Some(k), av, bv, prov, content),
                    None => *content += 1,
                }
            }
            for k in b.keys() {
                if !a.contains_key(k) {
                    *content += 1;
                }
            }
        }
        (serde_json::Value::Array(a), serde_json::Value::Array(b)) if a.len() == b.len() => {
            for (av, bv) in a.iter().zip(b) {
                diff_json_values(key, av, bv, prov, content);
            }
        }
        _ => {
            if let Some(k) = key
                && PROVENANCE_KEYS.contains(&k)
            {
                *prov.entry(k.to_string()).or_insert(0) += 1;
            } else {
                *content += 1;
            }
        }
    }
}

fn classify_json_diff(expected_bytes: &[u8], actual_bytes: &[u8]) -> Option<String> {
    let expected: serde_json::Value = serde_json::from_slice(expected_bytes).ok()?;
    let actual: serde_json::Value = serde_json::from_slice(actual_bytes).ok()?;
    let mut prov = BTreeMap::new();
    let mut content = 0usize;
    diff_json_values(None, &expected, &actual, &mut prov, &mut content);
    if content == 0 && prov.is_empty() {
        return Some("formatting only: parsed JSON values are identical".into());
    }
    if content == 0 {
        let total: usize = prov.values().sum();
        let keys: Vec<&str> = prov.keys().map(String::as_str).collect();
        return Some(format!(
            "provenance only: content equal; only {} changed in {} {}",
            keys.join(", "),
            total,
            if total == 1 { "entry" } else { "entries" }
        ));
    }
    let prov_total: usize = prov.values().sum();
    if prov_total == 0 {
        Some(format!("content changed ({content} field(s) differ)"))
    } else {
        Some(format!(
            "content changed ({content} content field(s), {prov_total} provenance field(s) differ)"
        ))
    }
}

fn sync_file(dest: &Path, src: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let data = fs::read(src).map_err(|e| format!("{}: {e}", src.display()))?;
    fs::write(dest, data).map_err(|e| format!("{}: {e}", dest.display()))?;
    println!("wrote: {}", dest.display());
    Ok(())
}

fn sync_tree(dest: &Path, src: &Path) -> Result<(), String> {
    fs::create_dir_all(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let src_entries = tree(src)?;
    let dest_entries = tree(dest)?;
    for (rel, is_dir) in &src_entries {
        let target = dest.join(rel);
        if *is_dir {
            fs::create_dir_all(&target).map_err(|e| format!("{}: {e}", target.display()))?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
            }
            let data = fs::read(src.join(rel)).map_err(|e| format!("{}: {e}", rel.display()))?;
            fs::write(&target, data).map_err(|e| format!("{}: {e}", target.display()))?;
        }
    }
    for (rel, is_dir) in dest_entries.iter().rev() {
        if !src_entries.iter().any(|(s, sd)| s == rel && sd == is_dir) {
            let stale = dest.join(rel);
            if *is_dir {
                let _ = fs::remove_dir_all(&stale);
            } else {
                fs::remove_file(&stale).map_err(|e| format!("{}: {e}", stale.display()))?;
            }
        }
    }
    println!("wrote tree: {} ({} entries)", dest.display(), src_entries.len());
    Ok(())
}

fn check_pinned_json(path: &str, actual: &Path, write: bool) -> Result<(), String> {
    let command = pinned_command(path, PinnedKind::Json)?;
    let expected = Path::new(path);
    if write {
        return sync_file(expected, actual);
    }
    match same_file(expected, actual) {
        Ok(()) => Ok(()),
        Err(err) => {
            let classification = fs::read(expected)
                .ok()
                .zip(fs::read(actual).ok())
                .and_then(|(a, b)| classify_json_diff(&a, &b));
            match classification {
                Some(note) => Err(format!("{err}\nclassification: {note}\nto regenerate and review: {command}")),
                None => Err(format!("{err}\nto regenerate and review: {command}")),
            }
        }
    }
}

fn check_pinned_file(path: &str, actual: &Path, write: bool) -> Result<(), String> {
    let command = pinned_command(path, PinnedKind::File)?;
    let expected = Path::new(path);
    if write {
        return sync_file(expected, actual);
    }
    same_file(expected, actual).map_err(|err| format!("{err}\nto regenerate and review: {command}"))
}

fn check_pinned_tree(path: &str, actual: &Path, write: bool) -> Result<(), String> {
    let command = pinned_command(path, PinnedKind::Tree)?;
    let expected = Path::new(path);
    if write {
        return sync_tree(expected, actual);
    }
    same_tree(expected, actual).map_err(|err| format!("{err}\nto regenerate and review: {command}"))
}

fn check_pinned_kit_coverage(path: &str, coverage: &str, write: bool) -> Result<(), String> {
    let command = pinned_command(path, PinnedKind::MarkdownBlock)?;
    let doc = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    if write {
        let updated = replace_documented_coverage(&doc, coverage)?;
        fs::write(path, updated).map_err(|e| format!("{path}: {e}"))?;
        println!("wrote: {path} (kit-coverage block)");
        return Ok(());
    }
    same_text("docs/verification.md kit-coverage block", &documented_coverage(&doc)?, "build/kit-coverage.md", coverage)
        .map_err(|err| format!("{err}\nto regenerate and review: {command}"))
}

/// The specialty step: train the picture decoder and fetch the pinned CMUdict,
/// rebuild the specialty cartridges, replay them in the Rust console against the
/// committed receipts and galleries, and (with MesenCE) replay them independently.
fn specialty(mesen: Option<&str>, write: bool) -> Result<(), String> {
    let run = RunDirectory::create(&std::env::temp_dir())?;
    let w = |name: &str| run.0.join(name).display().to_string();
    let replay = |args: &[&str]| -> Result<(), String> {
        match mesen {
            Some(m) => verb(&[args, &["--mesen", m]].concat()),
            None => {
                println!("-- [SKIP] tokens4nes-cli {} (MesenCE disabled)", args.join(" "));
                Ok(())
            }
        }
    };
    let (drawings, decoder, refined, dict) = (w("drawings"), w("decoder"), w("refined"), w("dict"));

    verb(&["imagine", "fetch", &drawings])?;
    verb(&["imagine", "train", &drawings, &decoder])?;
    verb(&["build", "--target", "imagine", "--image-model", &decoder, "--out-dir", "build", "--force"])?;
    capture(&["console-bench", "imagine", &decoder, &w("gallery")], &run.0.join("pixels.json"))?;
    capture(&["imagine", "grade", &drawings, &decoder], &run.0.join("grade.json"))?;
    check_pinned_json("docs/imagine-pixels.json", &run.0.join("pixels.json"), write)?;
    check_pinned_json("docs/imagine-grade.json", &run.0.join("grade.json"), write)?;
    capture(&["raster-controls", &drawings], &run.0.join("stroke-controls.json"))?;
    check_pinned_json("docs/stroke-controls.json", &run.0.join("stroke-controls.json"), write)?;
    check_pinned_tree("docs/captures/imagine", &run.0.join("gallery"), write)?;
    capture(&["console-bench", "companion-imagine", &decoder, &w("companion")], &run.0.join("companion.json"))?;
    check_pinned_json("docs/companion-imagine.json", &run.0.join("companion.json"), write)?;
    check_pinned_tree("docs/captures/companion/imagine", &run.0.join("companion"), write)?;
    verb(&["save", "check", "imagine"])?;
    replay(&["mesen-imagine", &decoder])?;
    fetch_pinned(CMUDICT_URL, Path::new(&dict), CMUDICT_BYTES, crate::voice_model::DIGEST, 90)?;
    capture(&["eval-transfer", &drawings, &decoder, &dict, &w("transfer-gallery")], &run.0.join("transfer.json"))?;
    check_pinned_json("docs/transfer.json", &run.0.join("transfer.json"), write)?;
    check_pinned_tree("docs/captures/transfer", &run.0.join("transfer-gallery"), write)?;
    capture(&["imagine", "refine", &drawings, &refined], &run.0.join("refinement.json"))?;
    check_pinned_json("docs/imagine-refinement.json", &run.0.join("refinement.json"), write)?;
    verb(&["build", "--target", "imagine", "--image-model", &refined, "--out-dir", "build", "--force"])?;
    capture(&["console-bench", "imagine", &refined, &w("refined-gallery")], &run.0.join("refined-pixels.json"))?;
    check_pinned_json("docs/imagine-refined-pixels.json", &run.0.join("refined-pixels.json"), write)?;
    for (pinned, subject) in [
        ("docs/captures/imagine-refinement/bicycle.png", "bicycle"),
        ("docs/captures/imagine-refinement/cat.png", "cat"),
        ("docs/captures/imagine-refinement/whale.png", "whale"),
    ] {
        check_pinned_file(pinned, &run.0.join("refined-gallery").join(format!("{subject}.png")), write)?;
    }
    replay(&["mesen-imagine", &refined])?;

    // Keep the previous two model receipts intact. The player build
    // has its own text panel, layer checks and independent replay.
    let studio = w("studio");
    verb(&["imagine", "illustrate", &drawings, &studio])?;
    verb(&["build", "--target", "imagine", "--image-model", &studio, "--out-dir", "build", "--force"])?;
    capture(&["console-bench", "imagine", &studio, &w("studio-gallery")], &run.0.join("studio-pixels.json"))?;
    check_pinned_json("docs/studio-pixels.json", &run.0.join("studio-pixels.json"), write)?;
    check_pinned_tree("docs/captures/studio", &run.0.join("studio-gallery"), write)?;
    capture(&["imagine", "grade", &drawings, &studio], &run.0.join("studio-grade.json"))?;
    check_pinned_json("docs/studio-grade.json", &run.0.join("studio-grade.json"), write)?;
    capture(&["console-bench", "companion-imagine", &studio, &w("studio-nib")], &run.0.join("studio-nib.json"))?;
    check_pinned_json("docs/studio-nib.json", &run.0.join("studio-nib.json"), write)?;
    check_pinned_tree("docs/captures/companion/studio", &run.0.join("studio-nib"), write)?;
    verb(&["save", "check", "imagine"])?;
    replay(&["mesen-imagine", &studio])?;

    capture(&["voice-study", &dict], &run.0.join("study.json"))?;
    check_pinned_json("docs/voice-study.json", &run.0.join("study.json"), write)?;
    verb(&["build", "--target", "voice-booth", "--voice-dictionary", &dict, "--out-dir", "build", "--force"])?;
    capture(&["console-bench", "voice", &dict, &w("voice-gallery")], &run.0.join("replay.json"))?;
    check_pinned_json("docs/voice-booth-replay.json", &run.0.join("replay.json"), write)?;
    check_pinned_tree("docs/captures/voice-booth", &run.0.join("voice-gallery"), write)?;
    replay(&["mesen-booth", &dict])?;

    verb(&["build", "--target", "game-image", "--image-model", &decoder, "--out-dir", "build", "--force"])?;
    verb(&["build", "--target", "game-speech", "--voice-dictionary", &dict, "--out-dir", "build", "--force"])?;
    capture(&["console-bench", "game-image", &decoder, &w("game-gallery")], &run.0.join("game-image.json"))?;
    capture(&["console-bench", "game-speech", &dict, &w("game-gallery")], &run.0.join("game-speech.json"))?;
    check_pinned_json("docs/game-image-replay.json", &run.0.join("game-image.json"), write)?;
    check_pinned_json("docs/game-speech-replay.json", &run.0.join("game-speech.json"), write)?;
    check_pinned_tree("docs/captures/game-components", &run.0.join("game-gallery"), write)?;
    replay(&["mesen-game-components", &decoder, &dict])?;
    verb(&["build", "--target", "game-image", "--image-model", &studio, "--out-dir", "build", "--force"])?;
    capture(&["console-bench", "game-image", &studio, &w("prints")], &run.0.join("prints.json"))?;
    check_pinned_json("docs/studio-prints.json", &run.0.join("prints.json"), write)?;
    check_pinned_tree("docs/captures/studio-prints", &run.0.join("prints"), write)?;
    capture(&["console-bench", "tiles", &w("tile-gallery")], &run.0.join("tile-study.json"))?;
    check_pinned_json("docs/captures/tile-study/report.json", &run.0.join("tile-study.json"), write)?;
    check_pinned_tree("docs/captures/tile-study", &run.0.join("tile-gallery"), write)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_plan_skips_the_linux_download_and_keeps_local_specialty() {
        for stage in STAGES {
            assert!(check_host(stage, false, true).is_ok());
            match stage.job {
                Job::Verify => assert!(check_host(stage, false, false).is_ok()),
                Job::Mesen => {
                    let error = check_host(stage, false, false).unwrap_err();
                    assert!(error.contains(stage.name) && error.contains("--no-mesen"));
                    assert_eq!(stage.needs_mesen, stage.name != "specialty");
                    if !stage.needs_mesen {
                        assert!(check_host(stage, true, false).is_ok());
                    }
                }
            }
        }
    }

    #[test]
    fn cc65_paths_use_the_native_executable_suffix() {
        let prefix = Path::new("tools with spaces");
        let expected = if cfg!(windows) {
            ["ca65.exe", "ld65.exe", "sim65.exe"]
        } else {
            ["ca65", "ld65", "sim65"]
        };
        assert_eq!(cc65_bins(prefix), expected.map(|name| prefix.join("bin").join(name)));
    }

    #[test]
    fn coverage_groups_routes_like_the_old_awk() {
        let report = "# Independent kit controller receipts\n\n| Cartridge | Route | ROM SHA-256 |\n| --- | --- | --- |\n| museum | live | `aa` | 1 |\n| museum | cancel | `aa` | 1 |\n| tin_roof | authored | `bb` | 1 |\n| museum | authored | `aa` | 1 |\n\n## Scenario checks\n\n- x\n";
        assert_eq!(
            kit_coverage(report),
            "| Cartridge build | Routes verified by MesenCE |\n| --- | --- |\n| museum | live, cancel, authored |\n| tin_roof | authored |\n"
        );
    }

    #[test]
    fn documented_block_drops_marker_lines() {
        let doc = "a\n<!-- kit-coverage-begin -->\n| x | y |\n<!-- kit-coverage-end -->\nb\n";
        assert_eq!(documented_coverage(doc).unwrap(), "| x | y |\n");
        assert!(documented_coverage("nothing").is_err());
    }

    #[test]
    fn text_difference_names_the_first_line() {
        let err = same_text("e", "a\nb\nc\n", "f", "a\nB\nc\n").unwrap_err();
        assert!(err.contains("first difference at line 2") && err.contains("-b") && err.contains("+B"), "{err}");
        assert!(same_text("e", "a\n", "f", "a").unwrap_err().contains("final newline"));
    }

    #[test]
    fn tree_comparison_reports_missing_and_changed_files() {
        let run = RunDirectory::create(&std::env::temp_dir()).unwrap();
        let (a, b) = (run.0.join("a"), run.0.join("b"));
        for d in [&a, &b] {
            fs::create_dir_all(d.join("sub")).unwrap();
            fs::write(d.join("sub/same.png"), [1, 2, 3]).unwrap();
        }
        assert!(same_tree(&a, &b).is_ok());
        fs::write(a.join("only.json"), "{}").unwrap();
        fs::write(b.join("sub/same.png"), [1, 2, 4]).unwrap();
        let err = same_tree(&a, &b).unwrap_err();
        assert!(err.contains("only in") && err.contains("only.json") && err.contains("first at byte 2"), "{err}");
    }

    #[test]
    fn zip_reader_inflates_and_checks_crc() {
        use std::io::Write;
        let payload = b"MesenCE stand-in payload, repeated repeated repeated".to_vec();
        let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(&payload).unwrap();
        let packed = enc.finish().unwrap();
        let mut crc = flate2::Crc::new();
        crc.update(&payload);
        let name = b"Mesen";
        let mut zip = Vec::new();
        let local = |z: &mut Vec<u8>| {
            z.extend([0x50, 0x4b, 0x03, 0x04, 20, 0, 0, 0, 8, 0, 0, 0, 0, 0]);
            z.extend(crc.sum().to_le_bytes());
            z.extend((packed.len() as u32).to_le_bytes());
            z.extend((payload.len() as u32).to_le_bytes());
            z.extend((name.len() as u16).to_le_bytes());
            z.extend([0, 0]);
            z.extend(name);
        };
        local(&mut zip);
        zip.extend(&packed);
        let cd = zip.len();
        zip.extend([0x50, 0x4b, 0x01, 0x02, 20, 0, 20, 0, 0, 0, 8, 0, 0, 0, 0, 0]);
        zip.extend(crc.sum().to_le_bytes());
        zip.extend((packed.len() as u32).to_le_bytes());
        zip.extend((payload.len() as u32).to_le_bytes());
        zip.extend((name.len() as u16).to_le_bytes());
        zip.extend([0u8; 12]);
        zip.extend(0u32.to_le_bytes());
        zip.extend(name);
        let cd_len = zip.len() - cd;
        zip.extend([0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0, 1, 0, 1, 0]);
        zip.extend((cd_len as u32).to_le_bytes());
        zip.extend((cd as u32).to_le_bytes());
        zip.extend([0, 0]);
        assert_eq!(unzip_entry(&zip, "Mesen", 1000).unwrap(), payload);
        assert!(unzip_entry(&zip, "Mesen", 10).is_err());
        assert!(unzip_entry(&zip, "Other", 1000).is_err());
        let mut broken = zip.clone();
        broken[cd + 16] ^= 1; // CRC in the central directory
        assert!(unzip_entry(&broken, "Mesen", 1000).unwrap_err().contains("CRC"));
    }

    #[test]
    fn every_stage_has_a_runner() {
        let names: Vec<&str> = STAGES.iter().map(|s| s.name).collect();
        let mut sorted = names.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len(), "duplicate stage names");
        let source = include_str!("ci.rs");
        for name in names {
            let arm = [format!("\"{name}\" =>"), format!("\"{name}\" |"), format!("| \"{name}\"")];
            assert!(arm.iter().any(|a| source.contains(a.as_str())), "{name} has no runner");
        }
    }

    #[test]
    fn every_pinned_output_is_registered_unique_and_present() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut paths = Vec::new();
        for entry in PINNED_OUTPUTS {
            assert!(
                STAGES.iter().any(|s| s.name == entry.stage),
                "unknown stage {} for {}",
                entry.stage,
                entry.path
            );
            assert!(
                entry.command.contains("--write"),
                "pinned output {} command lacks --write: {}",
                entry.path,
                entry.command
            );
            let full = root.join(entry.path);
            match entry.kind {
                PinnedKind::Tree => assert!(full.is_dir(), "missing pinned dir {}", entry.path),
                PinnedKind::Json | PinnedKind::File | PinnedKind::MarkdownBlock => {
                    assert!(full.is_file(), "missing pinned file {}", entry.path)
                }
            }
            paths.push(entry.path);
        }
        let mut sorted = paths.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), paths.len(), "duplicate pinned output path");

        // Every check_pinned_* call site in ci.rs must reference a registered path.
        let source = include_str!("ci.rs");
        let code = source.split("#[cfg(test)]").next().unwrap();
        for (marker, kind) in [
            ("check_pinned_json(\"", PinnedKind::Json),
            ("check_pinned_tree(\"", PinnedKind::Tree),
            ("check_pinned_kit_coverage(\"", PinnedKind::MarkdownBlock),
        ] {
            for part in code.split(marker).skip(1) {
                let path = part.split('"').next().unwrap();
                assert!(
                    pinned_command(path, kind).is_ok(),
                    "unregistered path in {marker}: {path}"
                );
            }
        }
        assert!(
            !code.contains("same_json("),
            "bare same_json call remains in ci.rs"
        );
    }

    #[test]
    fn json_diff_separates_provenance_drift_from_content_changes() {
        let base = br#"{"carts":[{"rom":"a","rom_sha256":"1111","tokens":[1,2]},{"rom":"b","rom_sha256":"2222","tokens":[3,4]}],"packed_tables_sha256":"aaaa"}"#;
        let prov_only = br#"{"carts":[{"rom":"a","rom_sha256":"9999","tokens":[1,2]},{"rom":"b","rom_sha256":"8888","tokens":[3,4]}],"packed_tables_sha256":"aaaa"}"#;
        let msg = classify_json_diff(base, prov_only).unwrap();
        assert!(
            msg.contains("provenance only") && msg.contains("rom_sha256") && msg.contains("2 entries"),
            "{msg}"
        );

        let pixel_change = br#"{"cases":[{"pixels_sha256":"1111"}],"rom_sha256":"aaaa"}"#;
        let pixel_diff = br#"{"cases":[{"pixels_sha256":"2222"}],"rom_sha256":"bbbb"}"#;
        let msg2 = classify_json_diff(pixel_change, pixel_diff).unwrap();
        assert!(
            msg2.contains("content changed") && msg2.contains("1 content field(s)"),
            "{msg2}"
        );
    }

    #[test]
    fn write_mode_refuses_ci_and_syncs_files_trees_and_coverage() {
        assert!(check_write_allowed(true, true, Some("kit")).unwrap_err().contains("GITHUB_ACTIONS"));
        assert!(check_write_allowed(true, false, Some("rust")).unwrap_err().contains("no pinned outputs"));
        assert!(check_write_allowed(true, false, Some("kit")).is_ok());

        let run = RunDirectory::create(&std::env::temp_dir()).unwrap();
        let src_file = run.0.join("src.json");
        let dst_file = run.0.join("nested/dst.json");
        fs::write(&src_file, b"{\"ok\":true}\n").unwrap();
        sync_file(&dst_file, &src_file).unwrap();
        assert_eq!(fs::read(&dst_file).unwrap(), b"{\"ok\":true}\n");

        let src_tree = run.0.join("src_tree");
        let dst_tree = run.0.join("dst_tree");
        fs::create_dir_all(src_tree.join("sub")).unwrap();
        fs::write(src_tree.join("sub/fresh.png"), [9, 8, 7]).unwrap();
        fs::create_dir_all(dst_tree.join("old_dir")).unwrap();
        fs::write(dst_tree.join("old_dir/stale.png"), [1]).unwrap();
        sync_tree(&dst_tree, &src_tree).unwrap();
        assert!(same_tree(&dst_tree, &src_tree).is_ok());

        let doc = "head\n<!-- kit-coverage-begin -->\n| old | x |\n<!-- kit-coverage-end -->\ntail\n";
        let updated = replace_documented_coverage(doc, "| new | y |\n").unwrap();
        assert_eq!(
            updated,
            "head\n<!-- kit-coverage-begin -->\n| new | y |\n<!-- kit-coverage-end -->\ntail\n"
        );
    }
}
