//! tokens4nes-cli: Offline, Python-free Rust developer & verification CLI for tokens4nes.
//!
//! All maintained host utilities and test suites live here in pure Rust (6502 on cart, Rust on host).

mod bell_cart;
mod agent;
mod apu;
mod apu_reference;
mod ci;
mod audit;
mod roof;
mod imagine;
mod idea_forge;
mod graphics_ceiling;
mod raster_bench;
mod voice_model;
mod console_bench;
mod convert;
mod corpus_eval;
mod eval_ablation;
mod cost_model;
mod crt_diorama;
mod evals;
mod foundry;
mod holdout;
mod backprop;
mod trainer;
mod teacher_panel;
mod training_checks;
mod scene_student;
mod game_maker;
mod mesen;
mod mesen_cases;
mod mesen_link;
mod run_directory;
mod prefix;
mod save;
mod nes2;
mod nes_emu;
mod playtest;
mod playtest_kit;
mod player;
mod stats;
mod transfer;
mod synth_geometry;
mod shots;
mod readme_captures;
mod utility_starter;
mod scene_composer;
mod tool_routing;
mod region;
mod formant_speech;
mod eval_rigor;
mod receipt_lint;
mod chat_foundry;
mod native_graphics;
mod fact_ledger;
mod lookback;
mod kv_ring;
mod equal_cost;
mod music_deadline;
mod g2p_tree;
mod docs_links;
mod preflight;
mod profiler;
mod ref_model;
mod starter_checks;
mod story_vignette;
mod scene_profile;
mod ternary;
mod t0;
mod t4;
mod tas;
mod typing_prefill;
mod verify;
mod vocab_early_stop;
mod voice_checks;
mod game_checks;
mod music_checks;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

fn print_help() {
    println!(
        "tokens4nes-cli {} - offline Rust developer & verification CLI for Tokens4NES

USAGE:
  tokens4nes-cli <VERB> [OPTIONS]

DEVELOPER VERBS:
  doctor    [--model <path>] [--tokenizer <path>] [--json]
            Check required host tools (ca65, ld65, sim65) without modifying anything.
  inspect   <rom.nes> [--map <file.map>] [--json]
            Validate NES 2.0 header, mapper profile, SXROM Bank 15/31 mirror, and SHA-256.
  rom-check <rom.nes> [--map <file.map>] [--manifest <file>] [--json]
            Offline read-only deep ROM preflight (#29: boot vectors, map residency, digests).
  pack      <rom.nes> --out-dir <dir> [--force] [--dry-run] [--json]
            Extract raw PRG/CHR chip payloads for verified supported profiles only.
  convert   --model <stories260K.bin> --tokenizer <tok512.bin> --out-dir <dir>
            [--check-repro] [--allow-custom-hashes] [--dry-run] [--json]
  build     --target <TARGET> --model <path> --tokenizer <path> [--out-dir <dir>]
            [--repo-root <dir>] [--student-manifest <file>] [--bake-prefix] [--dry-run] [--force] [--json]
            Targets: voice-booth or game-speech (--voice-dictionary <CMUdict>) | imagine or game-image (--image-model <decoder>) | tin-roof | stock-sxrom | stock-mmc5 | midnight-sxrom | midnight-mmc5 |
                     midnight-ja | notice-board | museum | comet-dispatch |
                     signal-chat | signal-chat-mmc5 | prompt-painter | signal-voice |
                     intermission-club | intermission-club-mmc5 | low-water | low-water-mmc5 | nowhere-am | turtle | turtle-mmc5 |
                     pulse-deck | second-shift | pi-harness
  prefix-check  Verify stock and baked signal-chat and low-water after build-all
  typing-prefill-check [--json]
            Verify typing-time incremental prompt prefill, pause speculation, and staggered reveal (#146)
  story-vignette-check [--json]
            Build and verify the animated NES story vignette on SXROM and MMC5 (#154)
  foundry   prepare | smoke-export | eval | train-check
            verify-run <run-dir> <corpus.jsonl> <tokenizer> [--card | --check <receipt.json>]
            train --corpus <jsonl> --out <new-dir> [--warm-start <stock>] [--seed N]
                  [--updates N] [--batch N] [--stop-after N] [--resume <step-dir>]
            phrase-corpus <phrases-or-viewer-page> <new-jsonl> [--nvidia-activities]
            fresh-phrases <new-viewer-page> <previous-jsonl> <new-jsonl>
            refine <jsonl> <new-directory>
            phrase-eval <jsonl> <model> <manifest-or-stock> <tokenizer> <dev|test>
            scene-corpus <new-jsonl> | scene-replay <step-dir> | teacher-check <panel-jsonl>
            scene-eval <jsonl> <model> <manifest-or-stock> <tokenizer> <train|dev|test>
  run       --prompt <text> [--max-tokens N] [--top-k K] [--temp T] [--rep-pen | --dry]
            [--seed HEX] [--load-prefix <file.rkv>] [--save-prefix <file.rkv>] [--json]
            Run arbitrary prompts on the bit-exact 6502 integer transformer with KV prefix cache.
  agent     [--goal <text>] [--max-turns N] [--json]
            Run the constrained Q9 logit-guided tool-calling agent within the 84-tok SRAM budget.
  game-maker scaffold | tokenize | verify | create | prompt
            Agentic 6502 NES Game Maker (offline scaffold/verify + Ollama / OpenRouter / OpenAI-compatible self-repair loop).

VERIFICATION VERBS (100% Rust, zero Python):
  audit     Run pure-6502 language-rule auditor under sim65 (+ 6 planted self-tests)
  scene-check [--write]  Profile real title and live nametables, span costs and interrupt deadlines
  t0        Run T0 6502 kernel parity & cycle benchmark suite under sim65 -c
  t3        Run T3 integer vs float model fidelity gate (240 positions, 5 prompts)
  build-all Convert + assemble + link + NES 2.0 verify all present ROM targets
  profile   [--tokens N] [--out <report.json>] [--work-dir <dir>]
            Profile stock SXROM and MMC5 per routine (ld65 labels), check T2 parity, fit
            and leave-one-out validate the cost model (default 8 tokens, build/profile/)
  profile-synth [--stock-tokens N] [--seeds N] [--quick] [--out <report.json>] [--work-dir <dir>]
  apu-render <rom.nes> --frames N [--from FRAME] [--pad FRAME:MASK,...] [--gain G] [--filter nes|flat] --out <file.wav>
  apu-compare <ours.wav> <reference.wav>
            Run the real kernels on synthetic matvec and vector shapes in the Rust emulator,
            check each against the integer reference, refit and validate the cost model and
            predict candidate geometries (default build/profile/synth-geometry.json)
  apu-reference <rom.nes> --frames N --out <ref.wav> --mesen <path> [--shim <lib.so>]
            Record MesenCE's own WAV output for N frames from power-on (Linux, LD_PRELOAD of
            tools/mesen-wav-shim; see docs/apu-synth.md)
  t1t2      Run T1 per-layer & T2 per-token parity on stock SXROM & MMC5 ROMs
  replay    Run Wave 6 fail-closed pad replay + 4 mandatory negative controls
  midnight  Run Waves 7-9 Midnight Signal EN/JA + SRAM + cancel + fallback suite
  kit       Run Waves 10-11 Notice Board, Museum & Comet Dispatch suite
  player <notice_board|comet_dispatch> [--pace]  Use a local controller session
  shots     <rom.nes> <script.txt> <out-dir>  Drive any cartridge from a pad script and save native frames
  chat-preview <new-dir>    Build and replay the model-off Saga Chat interface study
  captures  readme [--out <dir>]
            Regenerate the README screenshots and manifest.json from build/ ROMs (docs/captures/readme)
  crt-diorama check | render | session [--scene <name>] [--scale <1..4>] [--out-dir <dir>] [--json]
            Exploratory host-only CRT diorama around an unchanged verified NES 256x240 frame (#143)
  docs-links  Check every relative link, anchor and image in the project Markdown (no network)
  packed-head-check  Compare signed-byte and packed ternary fixture heads on both mappers
  ternary-cost-check [--json]  Fit group-major ternary op cost on both mappers, check <=2% held-out CV & controls (#149)
  vocab-early-stop [--json]  Measure exact greedy early-stop pruning on stock vocab rows (#158)
  research  Run Waves 13-15 Signal Chat, Prompt Painter & Signal Voice suite
  eval-registry  Verify the frozen source hashes and print the evaluation registry
  eval-transfer <drawings> <decoder> <CMUdict> <gallery>  Check new nouns and spelling families
  eval      Run full LLM evals (held-out PPL/BPB, 70-tok all-4-RAM-bank stress,
            decoding bake-off, on-ROM Top-4+RepPen parity, TTFT/TPS telemetry)
  eval-ablation [--model <path>] [--tokenizer <path>] [--tables <dir>] [--out <json>]
            [--stories N] [--threads N]
            Walk the 300-story set from float to the cart integer rule one stage at a time (#54).
            Without --tables, converts the stock checkpoint into build/eval_ablation_tables.
            Default output build/eval-ablation.json.
  mesen-verify --mesen <path> [--save-captures | --cards]
            Run strict mode-separated independent MesenCE 2.2.1 stock suite (#5)
  card-check  Replay written postcards and cancellation at stock token sampling
  performance-check  Verify the radio slot, stage deadlines and pond audio
  edit-check  Verify harbor picture edits and last-column comet rescues
  memory-check  Replay saved transmissions, corrected places and village power cuts
  studio-guide  Check lookup, correction and draft preservation on Agent Studio
  music-check [--write]    Verify score edits and their APU trace.
  voice-check [--write]    Check or regenerate the shipped speech coverage and trace hashes.
  save export <file.sav> <out-dir> [--rom <rom.nes>] [--cart imagine|pulse-deck] [--tokenizer <tok512.bin>] [--loops N]
            Write saved pictures, songs and stories as PNG, WAV, text and manifest.json
  save import <export-dir> <out.sav> [--base <file.sav>]
            Rebuild a .sav from an export directory with fresh CRCs
  save check imagine|pulse-deck [--shots <dir>]
            Save, power-cycle, load and damage-check a cartridge gallery
  mesen-kit --mesen <path> [--cart <name>]
            Replay kit cartridges and write a coverage report under build/.
  mesen-midnight --mesen <path> [--save-captures]
            Run independent MesenCE 2.2.1 Midnight Signal full-game suite (#19)
  playtest  [--json]
            Run zero-cost Rust 2x2 graph coverage & rough-edge pad fuzzer (#25)
  playtest-kit <out-dir> [--force]
  playtest-kit --verify <original-kit> <copied-kit>
            Fetch pinned inputs, build every cartridge, rom-check each and copy the ROMs
            with MANIFEST.md, manifest.json and SHA256SUMS for a flash-cart playtest
  imagine fetch <directory> | train <directory> <new-model> | illustrate <directory> <new-model> | grade <directory> <model> | refine <directory> <new-model>
  graphics-ceiling <drawing-directory> <out-directory>
            Fetch pinned Quick Draw strokes and score oracle encodings per NES format (E1, #77)
  raster-controls <drawing-directory>   Compare E2 training sketches and fixed controls
  raster-bench <drawing-directory> [--out report.json] [--work-dir dir] [--limit n]
            Time the 6502 stroke rasterizer on held-out drawings with pixel parity (E2, #77)
  voice-study <CMUdict>
  mesen-imagine <model> --mesen <path>
  mesen-booth <CMUdict> --mesen <path>
  mesen-game-components <decoder> <CMUdict> --mesen <path>
  console-bench game-image <decoder> [gallery] | game-speech <CMUdict> [gallery] | tiles [gallery]
  console-bench decisions [gallery] | voice <CMUdict> [gallery] | imagine <decoder> [gallery]
  console-bench terminal [model manifest-or-stock] | play | music | display | routes
  speedrun  [--seed N] [--budget N] [--json]
            Run zero-cost evolutionary speedrun bench (Midnight Signal + Comet Dispatch, #25)
{}  hygiene   Run repository hygiene & policy check
  ci        <stage> [--write] | verify | mesen | local [--no-mesen] [--only a,b] [--skip a,b] | list
            Run the CI workflow steps in Rust (`cargo t4n ci list` shows every stage)
  all       Run the complete end-to-end verification pipeline (zero Python)"
,
        env!("CARGO_PKG_VERSION"),
        tas::USAGE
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

    let check_file_sha = |opt: &Option<PathBuf>, expected: &str| -> (Option<bool>, Option<String>, Option<String>) {
        match opt {
            None => (None, None, None),
            Some(p) => match fs::read(p) {
                Ok(raw) => {
                    let h = nes2::sha256_hex(&raw);
                    if h == expected {
                        (Some(true), Some(h), None)
                    } else {
                        (
                            Some(false),
                            Some(h.clone()),
                            Some(format!("SHA-256 mismatch: got {} expected {}", &h[..16], &expected[..16])),
                        )
                    }
                }
                Err(_) => (
                    Some(false),
                    None,
                    Some(format!("file missing at {} (download verified karpathy/tinyllamas stories260K input)", p.display())),
                ),
            },
        }
    };

    let (model_ok, model_sha, model_err) =
        check_file_sha(&model, "b0a507e7ad0f626624f17112325e66691f9076d622e1d3274d103d00299f2696");
    let (tok_ok, tok_sha, tok_err) =
        check_file_sha(&tok, "037cb335abb25d1fa9e8ecae30ed2a3a8ace9302862ebcdc05d51a6bbb10c312");
    let all_ok = tools_ok && model_ok.unwrap_or(true) && tok_ok.unwrap_or(true);

    let opt_str_json = |o: &Option<String>| {
        o.as_ref()
            .map(|s| format!("\"{}\"", json_escape(s)))
            .unwrap_or_else(|| "null".to_string())
    };
    let opt_bool_json = |o: Option<bool>| {
        o.map(|b| if b { "true" } else { "false" })
            .unwrap_or("null")
            .to_string()
    };

    if json {
        println!(
            "{{\"schema_version\":\"1.1\",\"command\":\"doctor\",\"status\":\"{}\",\"ca65\":{},\"ld65\":{},\"sim65\":{},\"model_ok\":{},\"model_sha256\":{},\"tokenizer_ok\":{},\"tokenizer_sha256\":{}}}",
            if all_ok { "pass" } else { "fail" },
            opt_str_json(&ca65),
            opt_str_json(&ld65),
            opt_str_json(&sim65),
            opt_bool_json(model_ok),
            opt_str_json(&model_sha),
            opt_bool_json(tok_ok),
            opt_str_json(&tok_sha),
        );
    } else {
        println!("Tokens4NES doctor (read-only):");
        println!("  ca65  : {}", ca65.as_deref().unwrap_or("MISSING (install pinned cc65 toolchain)"));
        println!("  ld65  : {}", ld65.as_deref().unwrap_or("MISSING (install pinned cc65 toolchain)"));
        println!("  sim65 : {}", sim65.as_deref().unwrap_or("MISSING (install pinned cc65 toolchain)"));
        if let Some(p) = &model {
            println!(
                "  model : {} ({})",
                p.display(),
                model_err.as_deref().unwrap_or("SHA-256 verified OK")
            );
        }
        if let Some(p) = &tok {
            println!(
                "  tok   : {} ({})",
                p.display(),
                tok_err.as_deref().unwrap_or("SHA-256 verified OK")
            );
        }
        println!("Status: {}", if all_ok { "PASS" } else { "FAIL" });
    }

    if !all_ok {
        return Err("one or more required tools or verified inputs failed doctor check".to_string());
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
        return Err("ROM does not match a verified supported Tokens4NES hardware profile".to_string());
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

const ALL_TARGETS: [&str; 25] = [
    "tin-roof",
    "stock-sxrom",
    "stock-mmc5",
    "midnight-sxrom",
    "midnight-mmc5",
    "midnight-ja",
    "notice-board",
    "museum",
    "comet-dispatch",
    "signal-chat",
    "signal-chat-mmc5",
    "prompt-painter",
    "signal-voice",
    "intermission-club",
    "intermission-club-mmc5",
    "low-water",
    "low-water-mmc5",
    "nowhere-am",
    "turtle",
    "turtle-mmc5",
    "pulse-deck",
    "second-shift",
    "pi-harness",
    "idea-forge",
    "idea-forge-mmc5",
];

fn kit_rom_name(cart: &str) -> String {
    if cart.ends_with("_mmc5") { format!("{cart}.nes") } else { format!("{cart}_sxrom.nes") }
}

fn target_spec(target: &str) -> Result<(&'static str, &'static str, &'static str), String> {
    match target {
        "game-speech" => Ok((
            "examples/game_speech/rom.s",
            "cfg/sxrom.cfg",
            "game_speech_sxrom.nes",
        )),
        "game-image" => Ok((
            "examples/game_image/rom.s",
            "cfg/sxrom.cfg",
            "game_image_sxrom.nes",
        )),
        "voice-booth" => Ok((
            "examples/voice_booth/rom.s",
            "cfg/sxrom.cfg",
            "voice_booth_sxrom.nes",
        )),
        "imagine" => Ok((
            "examples/imagine/rom.s",
            "cfg/sxrom.cfg",
            "imagine_sxrom.nes",
        )),
        "tin-roof" => Ok((
            "examples/tin_roof/rom.s",
            "cfg/sxrom.cfg",
            "tin_roof_sxrom.nes",
        )),
        "stock-sxrom" => Ok(("src/rom_sxrom.s", "cfg/sxrom.cfg", "tokens4nes_sxrom.nes")),
        "stock-mmc5" => Ok(("src/rom_mmc5.s", "cfg/mmc5.cfg", "tokens4nes_mmc5.nes")),
        "midnight-sxrom" => Ok(("src/rom_midnight_sxrom.s", "cfg/sxrom.cfg", "midnight_signal_sxrom.nes")),
        "midnight-mmc5" => Ok(("src/rom_midnight_mmc5.s", "cfg/mmc5.cfg", "midnight_signal_mmc5.nes")),
        "midnight-ja" => Ok(("src/rom_midnight_ja_sxrom.s", "cfg/sxrom.cfg", "midnight_signal_ja_sxrom.nes")),
        "notice-board" => Ok(("examples/notice_board/rom_notice_sxrom.s", "cfg/sxrom.cfg", "notice_board_sxrom.nes")),
        "museum" => Ok(("examples/museum/rom_museum_sxrom.s", "cfg/sxrom.cfg", "museum_sxrom.nes")),
        "comet-dispatch" => Ok(("examples/comet_dispatch/rom_comet_sxrom.s", "cfg/sxrom.cfg", "comet_dispatch_sxrom.nes")),
        "signal-chat-mmc5" => Ok(("examples/signal_chat/rom_chat_mmc5.s", "cfg/mmc5.cfg", "signal_chat_mmc5.nes")),
        "signal-chat" => Ok(("examples/signal_chat/rom_chat_sxrom.s", "cfg/sxrom.cfg", "signal_chat_sxrom.nes")),
        "prompt-painter" => Ok(("examples/prompt_painter/rom_painter_sxrom.s", "cfg/sxrom.cfg", "prompt_painter_sxrom.nes")),
        "signal-voice" => Ok(("examples/signal_voice/rom_voice_sxrom.s", "cfg/sxrom.cfg", "signal_voice_sxrom.nes")),
        "intermission-club-mmc5" => Ok(("examples/intermission_club/rom_club_mmc5.s", "cfg/mmc5.cfg", "intermission_club_mmc5.nes")),
        "intermission-club" => Ok(("examples/intermission_club/rom_club_sxrom.s", "cfg/sxrom.cfg", "intermission_club_sxrom.nes")),
        "low-water-mmc5" => Ok(("examples/low_water/rom_lowwater_mmc5.s", "cfg/mmc5.cfg", "low_water_mmc5.nes")),
        "low-water" => Ok(("examples/low_water/rom_lowwater_sxrom.s", "cfg/sxrom.cfg", "low_water_sxrom.nes")),
        "nowhere-am" => Ok(("examples/nowhere_am/rom_nowhere_sxrom.s", "cfg/sxrom.cfg", "nowhere_am_sxrom.nes")),
        "turtle" => Ok(("examples/turtle/rom_turtle_sxrom.s", "cfg/sxrom.cfg", "turtle_sxrom.nes")),
        "turtle-mmc5" => Ok(("examples/turtle/rom_turtle_mmc5.s", "cfg/mmc5.cfg", "turtle_mmc5.nes")),
        "second-shift" => Ok(("examples/second_shift/rom_second_shift_sxrom.s","cfg/sxrom.cfg","second_shift_sxrom.nes")),
        "pulse-deck" => Ok(("examples/pulse_deck/rom_pulsedeck_sxrom.s", "cfg/sxrom.cfg", "pulse_deck_sxrom.nes")),
        "pi-harness" => Ok(("examples/pi_harness/rom_pi_sxrom.s", "cfg/sxrom.cfg", "pi_harness_sxrom.nes")),
        "idea-forge" => Ok(("examples/idea_forge/rom_forge_sxrom.s", "cfg/sxrom.cfg", "idea_forge_sxrom.nes")),
        "idea-forge-mmc5" => Ok(("examples/idea_forge/rom_forge_mmc5.s", "cfg/mmc5.cfg", "idea_forge_mmc5.nes")),
        other => Err(format!(
            "unknown build target '{}'; expected one of: {}",
            other,
            ALL_TARGETS.join(" | ")
        )),
    }
}

fn cmd_build(args: &[String]) -> Result<(), String> {
    let mut bake = false;
    let mut target = "midnight-sxrom".to_string();
    let mut model: Option<PathBuf> = None;
    let mut tok: Option<PathBuf> = None;
    let mut student_manifest = None;
    let mut image_model = None;
    let mut voice_dictionary = None;
    let mut out_dir = None;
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
            "--voice-dictionary" if i+1 < args.len()=>{i+=1; voice_dictionary=Some(PathBuf::from(&args[i]));}
            "--image-model" if i+1 < args.len()=>{i+=1; image_model=Some(PathBuf::from(&args[i]));}
            "--student-manifest" if i + 1 < args.len() => {
                i += 1;
                student_manifest = Some(PathBuf::from(&args[i]));
            }
            "--tokenizer" if i + 1 < args.len() => {
                tok = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--out-dir" | "--out" if i + 1 < args.len() => {
                out_dir = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--repo-root" if i + 1 < args.len() => {
                repo_root = PathBuf::from(&args[i + 1]);
                i += 1;
            }
            "--dry-run" => dry_run = true,
            "--bake-prefix" => bake = true,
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

    // Canonical Windows paths have a verbatim prefix. ca65 appends include
    // names with forward slashes, which Windows rejects under that prefix.
    let checkout = repo_root.canonicalize().map_err(|e|format!("repository root: {e}"))?;
    let repo_root = std::path::absolute(repo_root).map_err(|e|format!("repository root: {e}"))?;
    let (src_rel, cfg_rel, rom_name) = target_spec(&target)?;
    if bake && (student_manifest.is_some() || prefix::prompt(&target).is_none()) {
        return Err("--bake-prefix requires stock signal-chat or low-water on either mapper".into());
    }
    let out_dir = out_dir.unwrap_or_else(|| PathBuf::from(if bake { "build/baked" } else { "build" }));
    let abs_out_dir = if out_dir.is_absolute() {
        out_dir.clone()
    } else {
        env::current_dir()
            .map_err(|e| format!("cwd error: {}", e))?
            .join(&out_dir)
    };
    let out_rom = abs_out_dir.join(rom_name);
    let out_map = abs_out_dir.join(format!("{}.map", target));
    let forge = matches!(target.as_str(), "idea-forge" | "idea-forge-mmc5");
    if forge {
        if model.is_some() || tok.is_some() || student_manifest.is_some()
            || image_model.is_some() || voice_dictionary.is_some()
        {
            return Err("Idea Forge uses its own title student. Omit model and tokenizer overrides.".into());
        }
        if checkout != Path::new(".").canonicalize().map_err(|e|e.to_string())? {
            return Err("build Idea Forge from its checkout so the title corpus and runtime match".into());
        }
        if dry_run {
            // A cold plan cannot give a student CRC without training and writing files.
            if json {
                println!("{}",serde_json::json!({"schema_version":"1.1","command":"build","status":"pass",
                    "dry_run":true,"target":target,"out_rom":out_rom,"model":"idea-forge-title","master_crc16":null}));
            } else {
                println!("Would train or reuse the Idea Forge title student, stage its tables and verify {}",out_rom.display());
            }
            return Ok(());
        }
    }

    if !force && !dry_run && out_rom.exists() {
        return Err(format!(
            "refusing to overwrite existing {} (choose a fresh --out dir or pass --force)",
            out_rom.display()
        ));
    }

    // Isolated per-build staging directory (#23): never mutates shared repo tables/
    // and validates ROM + preflight BEFORE publishing into out_dir!
    let stage = if dry_run {
        None
    } else {
        fs::create_dir_all(&abs_out_dir).map_err(|e| e.to_string())?;
        Some(run_directory::RunDirectory::create(&abs_out_dir)?)
    };
    let stage_dir = stage.as_ref().map(|dir| dir.0.clone()).unwrap_or_else(||abs_out_dir.join("dry-run"));
    let stage_tables = stage_dir.join("tables");
    let stage_obj = stage_dir.join(format!("{}.o", target));
    let stage_rom = stage_dir.join(rom_name);
    let stage_map = stage_dir.join(format!("{}.map", target));

    let expected = student_manifest
        .as_deref()
        .map(foundry::student_identity)
        .transpose()?;
    let speech = matches!(target.as_str(), "voice-booth" | "game-speech");
    let image = matches!(target.as_str(), "imagine" | "game-image");
    let native = speech || image || target == "tin-roof";
    if !image && image_model.is_some() {
        return Err("--image-model requires an image target".into());
    }
    if !speech && voice_dictionary.is_some() {
        return Err("--voice-dictionary requires a speech target".into());
    }
    let mut native_model = Vec::new();
    let master_crc16 = if forge {
        idea_forge::evidence::stage(&stage_tables)?.1
    } else if native {
        if expected.is_some() || model.is_some() || tok.is_some() {
            return Err(
                "omit transformer inputs when building a native image, speech or decision model"
                    .into(),
            );
        }
        native_model = if speech {
            let (payload, _) = voice_model::train(
                voice_dictionary
                    .as_deref()
                    .ok_or("Voice Booth requires --voice-dictionary <cmudict file>")?,
            )?;
            if !dry_run {
                fs::create_dir_all(&stage_tables).map_err(|e|e.to_string())?;
                fs::write(stage_tables.join("voice_context.bin"),&payload).map_err(|e|e.to_string())?;
            }
            payload
        } else if image {
            let payload = imagine::load(
                image_model
                    .as_deref()
                    .ok_or("Imagine requires --image-model <local trained decoder>")?,
            )?;
            if !dry_run {
                imagine::stage(&payload, &stage_tables)?;
            }
            payload
        }else if dry_run {roof::train()?}else{roof::stage(&stage_tables)?};
        convert::crc16_ccitt(&native_model, 0xffff)
    }else{
    let model = model.ok_or_else(|| "build requires explicit local --model <stories260K.bin>".to_string())?;
    let tok = tok.ok_or_else(|| "build requires explicit local --tokenizer <tok512.bin>".to_string())?;
        convert::convert_with_identity(&model, &tok, &stage_tables,
            Some(expected.as_deref().unwrap_or(convert::EXPECTED_MODEL_SHA256)), dry_run)?.master_crc16
    };
    if dry_run {
        if json {
            println!(
                "{{\"schema_version\":\"1.1\",\"command\":\"build\",\"status\":\"pass\",\"dry_run\":true,\"target\":\"{}\",\"out_rom\":\"{}\",\"master_crc16\":\"0x{:04X}\"}}",
                target,
                json_escape(&out_rom.display().to_string()),
                master_crc16
            );
        } else {
            println!("Build plan (dry-run, no files written): target={} -> {}", target, out_rom.display());
            println!("  1. Isolated Rust convert -> {} (master CRC-16=0x{:04X})", stage_tables.display(), master_crc16);
            println!("  2. ca65 {} -> {}", src_rel, stage_obj.display());
            println!("  3. ld65 {} -> {}", cfg_rel, stage_rom.display());
            println!("  4. Rust NES 2.0 inspect + preflight -> publish {}", out_rom.display());
        }
        return Ok(());
    }

    let build_res = (|| -> Result<nes2::Nes2Report, String> {
        fs::create_dir_all(&stage_dir)
            .map_err(|e| format!("failed to create staging dir {}: {}", stage_dir.display(), e))?;

        let mut assembler = Command::new("ca65");
        if image && imagine::layered(&native_model) {
            assembler.args(["-D", "INK_LAYERS=1"]);
        }
        let baked = if bake {
            assembler.args(["-D", "BAKED_PREFIX=1"]);
            Some(prefix::stage(&target, &stage_tables, master_crc16)?)
        } else { None };
        if expected.is_some() && matches!(target.as_str(), "low-water" | "low-water-mmc5") {
            assembler.args(["-D","FOUNDRY_STUDENT=1"]);
        }
        let ca_out = assembler
            .current_dir(&stage_dir)
            .arg("-t")
            .arg("none")
            .arg("-I")
            .arg(".")
            .arg("--bin-include-dir")
            .arg(".")
            .arg("-I")
            .arg(&repo_root)
            .arg("--bin-include-dir")
            .arg(&repo_root)
            .arg(repo_root.join(src_rel))
            .arg("-o")
            .arg(&stage_obj)
            .output()
            .map_err(|e| format!("failed to invoke ca65: {} (run `tokens4nes-cli doctor`)", e))?;
        if !ca_out.status.success() {
            let err_txt = String::from_utf8_lossy(&ca_out.stderr);
            return Err(format!("ca65 assembly failed:\n{}", err_txt.trim()));
        }

        let ld_out = Command::new("ld65")
            .current_dir(&repo_root)
            .arg("-C")
            .arg(repo_root.join(cfg_rel))
            .arg(&stage_obj)
            .arg("-o")
            .arg(&stage_rom)
            .arg("-m")
            .arg(&stage_map)
            .output()
            .map_err(|e| format!("failed to invoke ld65: {}", e))?;
        if !ld_out.status.success() {
            let err_txt = String::from_utf8_lossy(&ld_out.stderr);
            return Err(format!("ld65 linking failed:\n{}", err_txt.trim()));
        }

        // Validate staged ROM (NES 2.0 + deep preflight) BEFORE touching destination!
        let rep = nes2::verify_nes2_file(&stage_rom)?;
        let rom_bytes=fs::read(&stage_rom).map_err(|e|e.to_string())?;
        if let Some(bytes) = baked { prefix::verify_link(&rom_bytes, &bytes)?; }
        if native {
            if rom_bytes.get(16..16 + native_model.len()) != Some(native_model.as_slice()) {
                return Err("linked native model differs from the selected payload".into());
            }
        } else {
            for bank in (0..15).chain(16..=20) {
                let packed = fs::read(stage_tables.join(format!("bank_{bank:02}.bin")))
                    .map_err(|e| e.to_string())?;
                let start = 16 + bank * 16384;
                if rom_bytes.get(start..start + packed.len()) != Some(packed.as_slice()) {
                    return Err(format!(
                        "linked bank {bank} differs from the qualified conversion"
                    ));
                }
            }
        }
        let pf = preflight::run_preflight(&stage_rom, Some(&stage_map), None)?;
        if !pf.passed {
            return Err("staged ROM failed deep preflight; destination untouched".to_string());
        }

        let native_input = image_model.as_deref().or(voice_dictionary.as_deref());
        run_directory::publish(
            &[(&stage_rom, &out_rom), (&stage_map, &out_map)],
            force,
            native_input,
        )?;
        Ok(rep)
    })();

    let rep = build_res?;

    if json {
        println!(
            "{{\"schema_version\":\"1.1\",\"command\":\"build\",\"status\":\"pass\",\"target\":\"{}\",\"out_rom\":\"{}\",\"out_map\":\"{}\",\"mapper\":\"{}\",\"rom_sha256\":\"{}\",\"prg_sha256\":\"{}\",\"master_crc16\":\"0x{:04X}\"}}",
            target,
            json_escape(&out_rom.display().to_string()),
            json_escape(&out_map.display().to_string()),
            json_escape(&rep.mapper_name),
            rep.rom_sha256,
            rep.prg_sha256,
            master_crc16
        );
    } else {
        println!("Built & verified {} ({}):", out_rom.display(), rep.mapper_name);
        println!("  ROM SHA-256 : {}", rep.rom_sha256);
        println!("  PRG SHA-256 : {}", rep.prg_sha256);
        println!("  Linker Map  : {}", out_map.display());
        println!("  Next step   : open {} in MesenCE, or run `tokens4nes-cli rom-check {} --map {}`", out_rom.display(), out_rom.display(), out_map.display());
    }
    Ok(())
}

fn assemble_target(repo_root: &Path, target: &str, out_dir: &Path) -> Result<nes2::Nes2Report, String> {
    assemble_target_in(repo_root, target, out_dir, repo_root)
}

/// Assemble with `stage` (a directory holding its own `tables/`) searched first,
/// so a cartridge built on a custom model links that model's banks.
fn assemble_target_in(repo_root: &Path, target: &str, out_dir: &Path, stage: &Path) -> Result<nes2::Nes2Report, String> {
    assemble_layout(repo_root, target, out_dir, stage, target_spec(target)?)
}

fn assemble_layout(repo_root: &Path, target: &str, out_dir: &Path, stage: &Path,
    (src_rel, cfg_rel, rom_name): (&str, &str, &str)) -> Result<nes2::Nes2Report, String> {
    fs::create_dir_all(out_dir).map_err(|e| format!("mkdir {}: {}", out_dir.display(), e))?;
    // The assembler runs in stage and the linker in repo_root. Resolve the
    // caller's output directory before either changes its working directory.
    let out_dir = std::path::absolute(out_dir).map_err(|e| e.to_string())?;
    let out_rom = out_dir.join(rom_name);
    let out_obj = out_dir.join(format!("{}.o", target));
    let out_map = out_dir.join(format!("{}.map", target));

    let st_ca = Command::new("ca65")
        .current_dir(stage)
        .args(["-t", "none", "-I"])
        .arg(".")
        .arg("--bin-include-dir")
        .arg(".")
        .arg("-I")
        .arg(repo_root)
        .arg("--bin-include-dir")
        .arg(repo_root)
        .arg(repo_root.join(src_rel))
        .arg("-o")
        .arg(&out_obj)
        .status()
        .map_err(|e| format!("ca65 failed: {}", e))?;
    if !st_ca.success() {
        return Err(format!("ca65 assembly failed for {}", target));
    }
    let st_ld = Command::new("ld65")
        .current_dir(repo_root)
        .arg("-C")
        .arg(repo_root.join(cfg_rel))
        .arg(&out_obj)
        .arg("-o")
        .arg(&out_rom)
        .arg("-m")
        .arg(&out_map)
        .status()
        .map_err(|e| format!("ld65 failed: {}", e))?;
    if !st_ld.success() {
        return Err(format!("ld65 linking failed for {}", target));
    }
    nes2::verify_nes2_file(&out_rom)
}

fn build_all_present(repo_root: &Path, model: &Path, tok: &Path) -> Result<(), String> {
    let tables_dir = repo_root.join("tables");
    let build_dir = repo_root.join("build");
    roof::stage(&tables_dir)?;
    let c1 = convert::convert_stock_checkpoint(model, tok, &tables_dir, false, false)?;
    // Reproducibility check: second convert into temp dir must be 100% byte-identical
    let repro_dir = build_dir.join("repro_check");
    if repro_dir.exists() {
        let _ = fs::remove_dir_all(&repro_dir);
    }
    let c2 = convert::convert_stock_checkpoint(model, tok, &repro_dir, false, false)?;
    if c1.master_crc16 != c2.master_crc16 {
        return Err("converter reproducibility CRC mismatch".to_string());
    }
    for entry in fs::read_dir(&repro_dir).map_err(|e| e.to_string())? {
        let p = entry.map_err(|e| e.to_string())?.path();
        if p.is_file() {
            let name = p.file_name().unwrap();
            let a = fs::read(tables_dir.join(name)).map_err(|e| e.to_string())?;
            let b = fs::read(&p).map_err(|e| e.to_string())?;
            if a != b {
                return Err(format!("reproducibility diff in {:?}", name));
            }
        }
    }
    let _ = fs::remove_dir_all(&repro_dir);
    println!(
        "Rust converter reproducibility PASSED (20 banks, master CRC-16=0x{:04X}, frob mean={:.3}%).",
        c1.master_crc16,
        c1.frob_mean * 100.0
    );

    let mut built = 0usize;
    for target in ALL_TARGETS {
        let (src_rel, _, rom_name) = target_spec(target)?;
        if !repo_root.join(src_rel).exists() {
            continue;
        }
        let rep = if target.starts_with("idea-forge") {
            let stage = idea_forge::evidence::stage_dir(repo_root)?;
            assemble_target_in(repo_root, target, &build_dir, &stage)?
        } else {
            assemble_target(repo_root, target, &build_dir)?
        };
        if !rep.supported_profile {
            return Err(format!("{} failed NES 2.0 supported profile check", rom_name));
        }
        println!(
            "  NES 2.0 OK: {:<29} | Mapper {} ({:<13}) | SHA-256 {}",
            rom_name,
            rep.mapper,
            rep.mapper_name,
            &rep.rom_sha256[..16]
        );
        built += 1;
    }
    println!("Built & verified {} NES 2.0 ROM targets (pure Rust).", built);
    Ok(())
}

fn cmd_foundry(args: &[String]) -> Result<(), String> {
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        println!("tokens4nes-cli foundry <prepare | train | smoke-export | eval> [OPTIONS]");
        return Ok(());
    }
    match args[0].as_str() {
        "refine" if args.len()==3 => foundry::refine::run(Path::new(&args[1]),Path::new(&args[2])),
        "fresh-phrases" if args.len()==4 => foundry::phrases::write_corpus(Path::new(&args[1]),Path::new(&args[3]), &ref_model::Tokenizer::load(Path::new("models/tok512.bin"))?,true,Some(Path::new(&args[2]))),
        "phrase-corpus" if args.len()==3 || (args.len()==4 && args[3]=="--nvidia-activities") => foundry::phrases::corpus(Path::new(&args[1]),Path::new(&args[2]), &ref_model::Tokenizer::load(Path::new("models/tok512.bin"))?, args.len()==4),
        "phrase-eval" if args.len()==6 => foundry::phrases::evaluate(Path::new(&args[1]),Path::new(&args[2]),&args[3],Path::new(&args[4]),&args[5]),
        "scene-replay" if args.len()==2 => training_checks::replay_checkpoint(&env::current_dir().map_err(|e|e.to_string())?,Path::new("models/tok512.bin"),Path::new(&args[1])),
        "teacher-check" if args.len()==2 => teacher_panel::audit(Path::new(&args[1]),Path::new("models/tok512.bin")),
        "scene-corpus" if args.len()==2 => scene_student::corpus(Path::new(&args[1])),
        "scene-eval" if args.len()==6 => scene_student::evaluate(Path::new(&args[1]),Path::new(&args[2]),&args[3],Path::new(&args[4]),&args[5]).map(|_|()),
        "train" => trainer::run(&args[1..]),
        "verify-run" => trainer::verify_run(&args[1..]),
        "train-check" if args.len()==1 => training_checks::check(&env::current_dir().map_err(|e|e.to_string())?, Path::new("models/stories260K.bin"),Path::new("models/tok512.bin")),
        "prepare" => {
            let mut corpus: Option<PathBuf> = None;
            let mut tok = PathBuf::from("models/tok512.bin");
            let mut out = PathBuf::from("build/foundry_corpus_manifest.json");
            let mut teacher = "local-curated".to_string();
            let mut terms = "user-verified-local".to_string();
            let mut seed = 42u64;
            let mut dry_run = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--corpus" if i + 1 < args.len() => { corpus = Some(PathBuf::from(&args[i + 1])); i += 1; }
                    "--tokenizer" if i + 1 < args.len() => { tok = PathBuf::from(&args[i + 1]); i += 1; }
                    "--out" if i + 1 < args.len() => { out = PathBuf::from(&args[i + 1]); i += 1; }
                    "--teacher-id" if i + 1 < args.len() => { teacher = args[i + 1].clone(); i += 1; }
                    "--terms" if i + 1 < args.len() => { terms = args[i + 1].clone(); i += 1; }
                    "--seed" if i + 1 < args.len() => { seed = args[i + 1].parse().map_err(|_| "bad --seed")?; i += 1; }
                    "--dry-run" => dry_run = true,
                    other => return Err(format!("unknown flag for foundry prepare: {}", other)),
                }
                i += 1;
            }
            let corpus = corpus.ok_or("foundry prepare requires --corpus <file.jsonl>")?;
            let s = foundry::prepare_corpus(&corpus, &tok, &out, &teacher, &terms, seed, dry_run)?;
            println!(
                "Foundry corpus PASSED: {} records (train={} [{} fams], held_out={} [{} fams]), max_toks={}/84, sha256={}",
                s.total_records, s.train_count, s.train_families, s.held_out_count, s.held_out_families, s.max_total_tokens, s.corpus_sha256
            );
            Ok(())
        }
        "smoke-export" => {
            let mut out_model = PathBuf::from("build/foundry_smoke_student.bin");
            let mut out_manifest = PathBuf::from("build/foundry_smoke_manifest.json");
            let mut seed = 1337u64;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--out-model" if i + 1 < args.len() => { out_model = PathBuf::from(&args[i + 1]); i += 1; }
                    "--out-manifest" if i + 1 < args.len() => { out_manifest = PathBuf::from(&args[i + 1]); i += 1; }
                    "--seed" if i + 1 < args.len() => { seed = args[i + 1].parse().map_err(|_| "bad --seed")?; i += 1; }
                    other => return Err(format!("unknown flag for foundry smoke-export: {}", other)),
                }
                i += 1;
            }
            let sha = foundry::export_smoke_student(&out_model, &out_manifest, seed)?;
            println!("Exported deterministic smoke student {} (SHA-256={})", out_model.display(), sha);
            Ok(())
        }
        "eval" => {
            let mut stock = PathBuf::from("models/stories260K.bin");
            let mut student: Option<PathBuf> = None;
            let mut manifest: Option<PathBuf> = None;
            let mut tok = PathBuf::from("models/tok512.bin");
            let mut work = PathBuf::from("build/foundry_eval");
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--stock" if i + 1 < args.len() => { stock = PathBuf::from(&args[i + 1]); i += 1; }
                    "--student" if i + 1 < args.len() => { student = Some(PathBuf::from(&args[i + 1])); i += 1; }
                    "--manifest" if i + 1 < args.len() => { manifest = Some(PathBuf::from(&args[i + 1])); i += 1; }
                    "--tokenizer" if i + 1 < args.len() => { tok = PathBuf::from(&args[i + 1]); i += 1; }
                    "--work-dir" if i + 1 < args.len() => { work = PathBuf::from(&args[i + 1]); i += 1; }
                    other => return Err(format!("unknown flag for foundry eval: {}", other)),
                }
                i += 1;
            }
            let student = student.ok_or("foundry eval requires --student <custom.bin>")?;
            let manifest = manifest.ok_or("foundry eval requires --manifest <custom_manifest.json>")?;
            foundry::eval_custom_student(&stock, &student, &manifest, &tok, &work)
        }
        other => Err(format!("unknown foundry subcommand '{}'", other)),
    }
}

fn parse_model_tok_caps(args: &[String]) -> (PathBuf, PathBuf, PathBuf, bool) {
    let mut repo_root = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut model = PathBuf::from("models/stories260K.bin");
    let mut tok = PathBuf::from("models/tok512.bin");
    let mut save_caps = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--repo-root" if i + 1 < args.len() => { repo_root = PathBuf::from(&args[i + 1]); i += 1; }
            "--model" if i + 1 < args.len() => { model = PathBuf::from(&args[i + 1]); i += 1; }
            "--tokenizer" if i + 1 < args.len() => { tok = PathBuf::from(&args[i + 1]); i += 1; }
            "--save-captures" => save_caps = true,
            _ => {}
        }
        i += 1;
    }
    (repo_root, model, tok, save_caps)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        print_help();
        return ExitCode::SUCCESS;
    }

    if args[0] == "t4" { return t4::main(&args[1..]); }
    match dispatch(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {}", msg);
            ExitCode::FAILURE
        }
    }
}

/// Run one verb in-process. `ci` calls this so its stages reuse every verb as a
/// function instead of starting the CLI again.
pub(crate) fn dispatch(args: &[String]) -> Result<(), String> {
    let Some(verb) = args.first() else {
        print_help();
        return Ok(());
    };
    match verb.as_str() {
        "ci" => ci::run(&args[1..]),
        "agent-kit" => t4::agent::command::run(&args[1..]),
        "link" => t4::link::command::run(&args[1..]),
        "apu-reference" => apu_reference::run(&args[1..]),
        "mesen-imagine" => match &args[1..] {
            [model,flag,binary] if flag=="--mesen" => mesen::run_imagine(Path::new("."),Path::new(binary),Path::new(model)),
            _ => Err("mesen-imagine <model> --mesen <path>".into())
        },
        "mesen-game-components" => match &args[1..] {
            [image, dict, flag, bin] if flag == "--mesen" => mesen::run_game_components(
                Path::new("."),
                Path::new(bin),
                Path::new(image),
                Path::new(dict),
            ),
            _ => Err("mesen-game-components <decoder> <CMUdict> --mesen <path>".into()),
        },
        "mesen-booth" => match &args[1..] {
            [dict,flag,bin] if flag=="--mesen" => mesen::run_voice_booth(Path::new("."),Path::new(bin),Path::new(dict)),
            _ => Err("mesen-booth <CMUdict> --mesen <path>".into())
        },
        "voice-study" => match &args[1..] {
            [path] => voice_model::score(Path::new(path),true).map(|(_,result)|println!("{result}")),
            _ => Err("voice-study <pinned-cmudict-file>".into())
        },
        "imagine" => imagine::run(&args[1..]),
        "idea-forge" => idea_forge::run(&args[1..]),
        "graphics-ceiling" => match &args[1..] {
            [dir, out] => graphics_ceiling::run(Path::new(dir), Path::new(out)),
            _ => Err("graphics-ceiling <drawing-directory> <out-directory>".into()),
        },
        "raster-controls" => raster_bench::controls::run(&args[1..]),
        "raster-bench" => raster_bench::run(&args[1..]),
        "console-bench" => console_bench::run(Path::new("."), &args[1..]),
        "player-check" => player::verify(Path::new(".")),
        "player" => player::run(Path::new("."), &args[1..]),
        "shots" => shots::run(&args[1..]),
        "music-check" => match &args[1..] {
            [] => music_checks::verify(Path::new("."), false),
            [flag] if flag == "--write" => music_checks::verify(Path::new("."), true),
            _ => Err("usage: music-check [--write]".into()),
        },
        "voice-check" => match &args[1..] {
            [] => voice_checks::verify(Path::new("."), false),
            [flag] if flag == "--write" => voice_checks::verify(Path::new("."), true),
            _ => Err("usage: voice-check [--write]".into()),
        },
        "doctor" => cmd_doctor(&args[1..]),
        "inspect" => cmd_inspect(&args[1..]),
        "rom-check" => (|| -> Result<(), String> {
            if args.len() < 2 || args[1] == "-h" || args[1] == "--help" {
                print_help();
                return Ok(());
            }
            let rom = PathBuf::from(&args[1]);
            let mut map_p: Option<PathBuf> = None;
            let mut man_p: Option<PathBuf> = None;
            let mut json = false;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--map" if i + 1 < args.len() => {
                        map_p = Some(PathBuf::from(&args[i + 1]));
                        i += 1;
                    }
                    "--manifest" if i + 1 < args.len() => {
                        man_p = Some(PathBuf::from(&args[i + 1]));
                        i += 1;
                    }
                    "--json" => json = true,
                    other => return Err(format!("unknown flag for rom-check: {}", other)),
                }
                i += 1;
            }
            let rep = preflight::run_preflight(&rom, map_p.as_deref(), man_p.as_deref())?;
            preflight::print_preflight_report(&rep, json);
            if rep.passed {
                Ok(())
            } else {
                Err("ROM preflight failed one or more checks".to_string())
            }
        })(),
        "movie" => tas::cmd_movie(&args[1..]),
        "observe" => tas::cmd_observe(&args[1..]),
        "route" => tas::cmd_route(&args[1..]),
        "playtest" => {
            let (root, _, _, _) = parse_model_tok_caps(&args[1..]);
            let json = args.iter().any(|a| a == "--json");
            playtest::run_playtest_suite(&root, json)
        }
        "playtest-kit" => playtest_kit::run(&args[1..]),
        "speedrun" => {
            let (root, _, _, _) = parse_model_tok_caps(&args[1..]);
            let json = args.iter().any(|a| a == "--json");
            let mut seed = 1337u64;
            let mut budget = 24usize;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--seed" if i + 1 < args.len() => {
                        seed = args[i + 1].parse().unwrap_or(1337);
                        i += 1;
                    }
                    "--budget" if i + 1 < args.len() => {
                        budget = args[i + 1].parse().unwrap_or(24);
                        i += 1;
                    }
                    _ => {}
                }
                i += 1;
            }
            playtest::run_speedrun_bench(&root, seed, budget, json)
        }
        "pack" => cmd_pack(&args[1..]),
        "convert" => cmd_convert(&args[1..]),
        "prefix-check" => prefix::check(),
        "typing-prefill-check" => {
            let emit_json = args[1..].iter().any(|a| a == "--json");
            typing_prefill::check(&PathBuf::from("."), emit_json).map(|_| ())
        }
        "story-vignette-check" => {
            let emit_json = args[1..].iter().any(|a| a == "--json");
            story_vignette::check(&PathBuf::from("."), emit_json).map(|_| ())
        }
        "build" => cmd_build(&args[1..]),
        "foundry" => cmd_foundry(&args[1..]),
        "audit" => {
            let (root, _, _, _) = parse_model_tok_caps(&args[1..]);
            audit::run_6502_audit(&root)
        }
        "t0" => {
            let (root, _, _, _) = parse_model_tok_caps(&args[1..]);
            t0::run_t0_suite(&root, &root.join("tables"))
        }
        "t3" => {
            let (root, model, tok, _) = parse_model_tok_caps(&args[1..]);
            let published = args.iter().any(|a| a == "--check-readme").then_some(root.as_path());
            ref_model::run_t3_fidelity_suite(&model, &tok, &root.join("tables"), 48, published)
        }
        "profile" => cost_model::run_profile(&args[1..]),
        "profile-synth" => synth_geometry::run_profile_synth(&args[1..]),
        "apu-render" => apu::cmd_apu_render(&args[1..]),
        "save" => save::cmd(&args[1..]),
        "captures" => {
            let root = env::current_dir().map_err(|e| e.to_string())?;
            readme_captures::cmd(&root, &args[1..])
        }
        "docs-links" => {
            let root = env::current_dir().map_err(|e| e.to_string())?;
            docs_links::run(&root)
        }
        "apu-compare" => apu::cmd_apu_compare(&args[1..]),
        "build-all" => {
            let (root, model, tok, _) = parse_model_tok_caps(&args[1..]);
            build_all_present(&root, &model, &tok)
        }
        "t1t2" => {
            let (root, _, tok, _) = parse_model_tok_caps(&args[1..]);
            verify::verify_t1t2(&root, &tok, &root.join("tables"), 8, args.iter().any(|a| a == "--check-readme"))
        }
        "replay" => {
            let (root, _, _, _) = parse_model_tok_caps(&args[1..]);
            verify::verify_replay_controls(&root, &root.join("tables"))
        }
        "midnight" => {
            let (root, _, _, caps) = parse_model_tok_caps(&args[1..]);
            verify::verify_midnight_signal(&root, &root.join("tables"), caps)
        }
        "kit" => {
            let (root, _, _, caps) = parse_model_tok_caps(&args[1..]);
            verify::verify_kit_games(&root, &root.join("tables"), caps)
        }
        "research" => {
            let (root, _, _, caps) = parse_model_tok_caps(&args[1..]);
            verify::verify_research_roms(&root, &root.join("tables"), caps)
        }
        "eval-registry" => holdout::check().map(|()| println!("{}",serde_json::to_string_pretty(&holdout::registry()).unwrap())),
        "eval-transfer" => transfer::run(&args[1..]),
        "eval" => {
            let (root, model, tok, _) = parse_model_tok_caps(&args[1..]);
            let mut out_json: Option<PathBuf> = None;
            let mut i = 1;
            while i < args.len() {
                if args[i] == "--out" && i + 1 < args.len() {
                    out_json = Some(PathBuf::from(&args[i + 1]));
                    i += 1;
                }
                i += 1;
            }
            evals::run_full_evals(&root, &model, &tok, &root.join("tables"), out_json.as_deref())
        }
        "eval-ablation" => (|| {
            let (root, model, tok, _) = parse_model_tok_caps(&args[1..]);
            let mut tables: Option<PathBuf> = None;
            let mut out = root.join("build/eval-ablation.json");
            let (mut stories, mut threads) = (300usize, std::thread::available_parallelism().map_or(4, |n| n.get()));
            let mut i = 1;
            while i < args.len() {
                let val = args.get(i + 1).cloned();
                match (args[i].as_str(), val) {
                    ("--tables", Some(v)) => tables = Some(PathBuf::from(v)),
                    ("--out", Some(v)) => out = PathBuf::from(v),
                    ("--stories", Some(v)) => stories = v.parse().map_err(|_| "--stories needs a number")?,
                    ("--threads", Some(v)) => threads = v.parse().map_err(|_| "--threads needs a number")?,
                    ("--model" | "--tokenizer" | "--repo-root", Some(_)) => {}
                    (other, _) => return Err(format!("eval-ablation: unexpected argument {other}")),
                }
                i += 2;
            }
            let tables = match tables {
                Some(t) => t,
                None => {
                    let t = root.join("build/eval_ablation_tables");
                    convert::convert_stock_checkpoint(&model, &tok, &t, false, false)?;
                    t
                }
            };
            eval_ablation::run(&model, &tok, &tables, &out, stories, threads)
        })(),
        "card-check" => verify::verify_card_controls(Path::new(".")),
        "performance-check" => game_checks::check_performance_cues(Path::new(".")),
        "edit-check" => (|| {
            let mut reference = ref_model::IntTransformer::load(Path::new("tables"))?;
            game_checks::check_harbor_edit(Path::new("build/prompt_painter_sxrom.nes"))?;
            game_checks::check_comet_rescue(Path::new("build/comet_dispatch_sxrom.nes"), &mut reference)
        })(),
        "memory-check" => (|| {
            let root = std::env::current_dir().map_err(|e| e.to_string())?;
            let mut model = ref_model::IntTransformer::load(&root.join("tables"))?;
            for (cart, ja) in [("midnight_signal_sxrom",false),("midnight_signal_mmc5",false),("midnight_signal_ja_sxrom",true)] {
                game_checks::check_transmission(&root.join(format!("build/{cart}.nes")),ja)?;
            }
            for suffix in ["sxrom","mmc5"] {
                game_checks::check_desk_places(&root.join(format!("build/signal_chat_{suffix}.nes")), &mut model)?;
            }
            game_checks::check_village(&root, &mut model)
        })(),
        "studio-guide" => verify::verify_studio_guide(Path::new("build/pi_harness_sxrom.nes")),
        "mesen-verify" => {
            let (root, _, _, caps) = parse_model_tok_caps(&args[1..]);
            let mut mesen_bin: Option<PathBuf> = None;
            let mut i = 1;
            while i < args.len() {
                if args[i] == "--mesen" && i + 1 < args.len() {
                    mesen_bin = Some(PathBuf::from(&args[i + 1]));
                    i += 1;
                }
                i += 1;
            }
            match mesen_bin {
                Some(mb) if args.iter().any(|a|a=="--cards") => mesen::run_story_cards(&root, &mb),
                Some(mb) => mesen::run_mesen_suite(&root, &mb, caps),
                None => Err("mesen-verify requires --mesen <path/to/Mesen>".to_string()),
            }
        }
        "mesen-kit" => (|| {
            let root = env::current_dir().map_err(|e| e.to_string())?;
            let mut binary = None;
            let mut cart = None;
            let mut options = args[1..].iter();
            while let Some(flag) = options.next() {
                let value = options.next().ok_or_else(|| format!("missing value for {flag}"))?;
                match flag.as_str() {
                    "--mesen" => binary = Some(Path::new(value)),
                    "--cart" => cart = Some(value.as_str()),
                    _ => return Err(format!("unknown mesen-kit flag {flag}")),
                }
            }
            mesen::run_mesen_kit(&root, binary.ok_or("mesen-kit requires --mesen")?, cart)
        })(),
        "mesen-midnight" => {
            let (root, _, _, caps) = parse_model_tok_caps(&args[1..]);
            let mut mesen_bin: Option<PathBuf> = None;
            let mut i = 1;
            while i < args.len() {
                if args[i] == "--mesen" && i + 1 < args.len() {
                    mesen_bin = Some(PathBuf::from(&args[i + 1]));
                    i += 1;
                }
                i += 1;
            }
            match mesen_bin {
                Some(mb) => mesen::run_mesen_midnight_suite(&root, &mb, caps),
                None => Err("mesen-midnight requires --mesen <path/to/Mesen>".to_string()),
            }
        }
        "run" => (|| -> Result<(), String> {
            let (root, _, tok, _) = parse_model_tok_caps(&args[1..]);
            let mut opts = agent::RunOptions {
                prompt: "Once upon a time".to_string(),
                max_tokens: 24,
                top_k: 1,
                temp: 1.0,
                rep_pen: false,
                dry: false,
                seed: 0x1234,
                json: false,
            };
            let mut load_pfx: Option<PathBuf> = None;
            let mut save_pfx: Option<PathBuf> = None;
            let mut flags = args[1..].iter();
            while let Some(flag) = flags.next() {
                let mut value = || flags.next().filter(|v| !v.starts_with("--"))
                    .ok_or_else(|| format!("{flag} requires a value"));
                match flag.as_str() {
                    "--prompt" => opts.prompt = value()?.clone(),
                    "--max-tokens" => opts.max_tokens = value()?.parse().map_err(|_| "invalid token count")?,
                    "--top-k" => {
                        opts.top_k = value()?.parse().map_err(|_| "invalid top-k")?;
                        if !(1..=512).contains(&opts.top_k) { return Err("top-k must be in 1..512".into()); }
                    }
                    "--temp" => {
                        opts.temp = value()?.parse().map_err(|_| "invalid temperature")?;
                        if !(opts.temp.is_finite() && opts.temp > 0.0) {
                            return Err("temperature must be finite and positive".into());
                        }
                    }
                    "--seed" => {
                        let s = value()?.trim_start_matches("0x").trim_start_matches("0X");
                        opts.seed = u16::from_str_radix(s, 16).map_err(|_| "invalid hexadecimal seed")?;
                    }
                    "--rep-pen" => opts.rep_pen = true,
                    "--dry" => opts.dry = true,
                    "--load-prefix" => load_pfx = Some(PathBuf::from(value()?)),
                    "--save-prefix" => save_pfx = Some(PathBuf::from(value()?)),
                    "--repo-root" | "--model" | "--tokenizer" => { value()?; }
                    "--json" => opts.json = true,
                    _ => return Err(format!("unknown run option {flag}")),
                }
            }
            agent::run_local_inference(
                &tok,
                &root.join("tables"),
                &opts,
                load_pfx.as_deref(),
                save_pfx.as_deref(),
            )
        })(),
        "agent" => {
            let (root, _, tok, _) = parse_model_tok_caps(&args[1..]);
            let mut goal = "The sea was dark and a boat was near the rocks.".to_string();
            let mut max_turns = 4usize;
            let mut json = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--goal" if i + 1 < args.len() => {
                        goal = args[i + 1].clone();
                        i += 1;
                    }
                    "--max-turns" if i + 1 < args.len() => {
                        max_turns = args[i + 1].parse().unwrap_or(4);
                        i += 1;
                    }
                    "--json" => json = true,
                    _ => {}
                }
                i += 1;
            }
            agent::run_constrained_agent(&tok, &root.join("tables"), &goal, max_turns, json)
        }
        "packed-head-check" => {
            let (root, _, _, _) = parse_model_tok_caps(&args[1..]);
            match &args[1..] {
                [] => ternary::run(&root,None),
                [flag, binary] if flag == "--mesen" => ternary::run(&root,Some(Path::new(binary))),
                _ => Err("packed-head-check accepts optional --mesen <path>".into()),
            }
        }
        "ternary-cost-check" => {
            let json = args[1..].iter().any(|a| a == "--json");
            let filtered: Vec<String> = args[1..]
                .iter()
                .filter(|a| a.as_str() != "--json")
                .cloned()
                .collect();
            let (root, _, _, _) = parse_model_tok_caps(&filtered);
            synth_geometry::run_ternary_cost_check(&root, json)
        }
        "vocab-early-stop" => {
            let json = args[1..].iter().any(|a| a == "--json");
            let filtered: Vec<String> = args[1..]
                .iter()
                .filter(|a| a.as_str() != "--json")
                .cloned()
                .collect();
            let (root, _, tok_path, _) = parse_model_tok_caps(&filtered);
            let tables_dir = root.join("tables");
            vocab_early_stop::run(&root, &tok_path, &tables_dir, json)
        }
        "scene-check" => {
            let write = args[1..].iter().any(|a| a == "--write");
            let filtered: Vec<String> = args[1..]
                .iter()
                .filter(|a| a.as_str() != "--write")
                .cloned()
                .collect();
            let (root, _, _, _) = parse_model_tok_caps(&filtered);
            scene_profile::run(&root, write)
        }
        "chat-preview" => match &args[1..] {
            [dest] => nes_emu::saga::build(Path::new(dest)),
            _ => Err("usage: chat-preview <new-dir>".into()),
        },
        "utility-starter" => utility_starter::cmd(&args[1..]),
        "scene-compose" => scene_composer::cmd(&args[1..]),
        "tool-route" => tool_routing::cmd(&args[1..]),
        "region-check" => region::check(),
        "formant-check" => formant_speech::check(&PathBuf::from(".")),
        "eval-rigor" => eval_rigor::check(&PathBuf::from(".")),
        "receipt-lint" => {
            let write = args[1..].iter().any(|a| a == "--write");
            receipt_lint::check(&PathBuf::from("."), write)
        }
        "chat-foundry-check" => chat_foundry::check(),
        "native-gfx-check" => native_graphics::check(&PathBuf::from(".")),
        "lookback-check" => lookback::check(),
        "ledger-check" => fact_ledger::check(&PathBuf::from(".")).map(|_| ()),
        "kv-ring-check" => kv_ring::check(),
        "equal-cost-check" => equal_cost::check(),
        "music-deadline-check" => music_deadline::check(),
        "g2p-tree-check" => g2p_tree::check(),
        "bell-below" => nes_emu::bell_below::cmd(&args[1..]),
        "bell-cart" => bell_cart::cmd(&args[1..]),
        "crt-diorama" => crt_diorama::cmd(&PathBuf::from("."), &args[1..]),
        "starter-check" => {
            let (root, model, tok, _) = parse_model_tok_caps(&args[1..]);
            starter_checks::run(&root, &model, &tok)
        }
        "game-maker" => game_maker::cmd_game_maker(&args[1..]),
        "hygiene" => {
            let (root, _, _, _) = parse_model_tok_caps(&args[1..]);
            audit::run_hygiene_check(&root)
        }
        "all" => {
            let (root, model, tok, caps) = parse_model_tok_caps(&args[1..]);
            let tables = root.join("tables");
            (|| -> Result<(), String> {
                audit::run_6502_audit(&root)?;
                build_all_present(&root, &model, &tok)?;
                t0::run_t0_suite(&root, &tables)?;
                ref_model::run_t3_fidelity_suite(&model, &tok, &tables, 48, None)?;
                verify::verify_t1t2(&root, &tok, &tables, 8, false)?;
                verify::verify_replay_controls(&root, &tables)?;
                verify::verify_midnight_signal(&root, &tables, caps)?;
                verify::verify_kit_games(&root, &tables, caps)?;
                starter_checks::run(&root, &model, &tok)?;
                nes_emu::saga::check()?;
                utility_starter::check()?;
                scene_composer::check()?;
                tool_routing::check()?;
                region::check()?;
                formant_speech::check(&root)?;
                eval_rigor::check(&root)?;
                receipt_lint::check(&root, false)?;
                chat_foundry::check()?;
                native_graphics::check(&root)?;
                lookback::check()?;
                fact_ledger::check(&root)?;
                kv_ring::check()?;
                equal_cost::check()?;
                music_deadline::check()?;
                g2p_tree::check()?;
                nes_emu::bell_below::check()?;
                bell_cart::check::check(true)?;
                scene_profile::run(&root, false)?;
                player::verify(&root)?;
                nes_emu::roof::verify(&root,None)?;
                console_bench::run(&root, &["terminal".into()])?;
                ternary::run(&root,None)?;
                verify::verify_research_roms(&root, &tables, caps)?;
                // Deep ROM preflight (#29) across all built ROMs + zero-cost playtest & speedrun (#25)
                let mut pf_count = 0usize;
                for t in ALL_TARGETS {
                    let (_, _, rom_name) = target_spec(t)?;
                    let rom_p = root.join("build").join(rom_name);
                    if rom_p.exists() {
                        let pf = preflight::run_preflight(&rom_p, None, None)?;
                        if !pf.passed {
                            return Err(format!("ROM preflight failed on {}", rom_name));
                        }
                        pf_count += 1;
                    }
                }
                println!("=== Deep ROM Preflight (#29): {}/{} ROMs PASSED ===", pf_count, ALL_TARGETS.len());
                playtest::run_playtest_suite(&root, false)?;
                playtest::run_speedrun_bench(&root, 1337, 16, false)?;
                // Smoke-test custom foundry export -> manifest verify -> frozen eval
                let fdir = root.join("build/foundry_ci");
                let sm_bin = fdir.join("smoke.bin");
                let sm_man = fdir.join("smoke_manifest.json");
                foundry::export_smoke_student(&sm_bin, &sm_man, 1337)?;
                foundry::eval_custom_student(&model, &sm_bin, &sm_man, &tok, &fdir)?;
                training_checks::check(&root, &model, &tok)?;
                let _ = fs::remove_dir_all(&fdir);
                audit::run_hygiene_check(&root)?;
                println!("\nALL PURE-RUST VERIFICATION STAGES PASSED (ZERO PYTHON)!");
                Ok(())
            })()
        }
        other => Err(format!(
            "unknown command '{}'. Run `tokens4nes-cli --help` to see available verbs.",
            other
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idea_forge_compares_checkout_identity_even_on_windows() {
        let plan = |root: &str| {
            cmd_build(&["--target", "idea-forge", "--repo-root", root, "--dry-run"].map(String::from))
        };
        plan(".").unwrap();
        assert!(plan("..").unwrap_err().contains("from its checkout"));
    }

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
    fn timing_is_checked_before_execution_or_staging() {
        let dir = env::temp_dir().join(format!("t4n-timing-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("ntsc.nes");
        for mut rom in [make_valid_sxrom(), make_valid_mmc5()] {
            for (byte, region) in [(1, "PAL"), (2, "Multi-region"), (3, "Dendy"), (4, "NTSC")] {
                rom[12] = byte;
                let report = nes2::verify_nes2_bytes("test", &rom).unwrap();
                assert_eq!(report.region, region);
                assert!(!report.supported_profile);
                let error = nes_emu::machine::Machine::open(&rom, None).err().unwrap();
                assert!(error.contains("byte 12"));
                fs::write(&path, &rom).unwrap();
                assert_eq!(mesen::stage_rom(&dir, &path).unwrap_err(), error);
                let check = preflight::run_preflight(&path, None, None).unwrap();
                assert!(!check.passed);
                assert!(check.findings.iter().any(|f| f.message == error && f.status == preflight::RuleStatus::Fail));
            }
            rom[7] = 0;
            rom[9] = 1;
            assert!(nes2::require_ntsc(&rom).unwrap_err().contains("PAL"));
            rom[9] = 0;
            assert!(nes2::require_ntsc(&rom).is_ok());
        }
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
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
        let tmp = env::temp_dir().join("tokens4nes_test_bad_sha");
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
        let tmp = env::temp_dir().join("tokens4nes_test_bad_shape");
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
        let tmp = env::temp_dir().join("tokens4nes_test_nan");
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

    #[test]
    fn foundry_rejects_near_copy_leakage_and_truncation() {
        let tmp = env::temp_dir().join("tokens4nes_test_foundry");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        // Minimal 512-entry tokenizer with single-byte ASCII fallback
        let tok_path = tmp.join("tok.bin");
        let mut tok = Vec::new();
        tok.extend_from_slice(&7i32.to_le_bytes());
        for i in 0..512u32 {
            tok.extend_from_slice(&0.0f32.to_le_bytes());
            if i == 32 {
                tok.extend_from_slice(&1i32.to_le_bytes());
                tok.push(b' ');
            } else {
                tok.extend_from_slice(&1i32.to_le_bytes());
                tok.push((i & 0x7F) as u8);
            }
        }
        fs::write(&tok_path, &tok).unwrap();

        // 1. Valid disjoint corpus passes
        let ok_corpus = tmp.join("ok.jsonl");
        fs::write(
            &ok_corpus,
            "{\"family\":\"harbor\",\"prompt\":\"A\",\"completion\":\" calm sea\"}\n\
             {\"family\":\"forest\",\"prompt\":\"B\",\"completion\":\" pine wind\"}\n\
             {\"family\":\"desert\",\"prompt\":\"C\",\"completion\":\" warm dune\"}\n\
             {\"family\":\"alpine\",\"prompt\":\"D\",\"completion\":\" crisp snow\"}\n",
        )
        .unwrap();
        let sum = foundry::prepare_corpus(
            &ok_corpus,
            &tok_path,
            &tmp.join("ok_manifest.json"),
            "local-test",
            "mit-reviewed",
            7,
            false,
        )
        .unwrap();
        assert!(sum.train_count > 0 && sum.held_out_count > 0);

        // 2. Exact/near-copy leakage across families is rejected
        let leak_corpus = tmp.join("leak.jsonl");
        fs::write(
            &leak_corpus,
            "{\"family\":\"f1\",\"prompt\":\"Signal\",\"completion\":\" echoes in the dark bay\"}\n\
             {\"family\":\"f2\",\"prompt\":\"Signal\",\"completion\":\" echoes in the dark bay\"}\n",
        )
        .unwrap();
        let err = foundry::prepare_corpus(
            &leak_corpus,
            &tok_path,
            &tmp.join("leak_m.json"),
            "local-test",
            "mit",
            1,
            true,
        )
        .err()
        .unwrap();
        assert!(err.contains("leakage"));

        // 3. Over-budget (>84 tokens) is rejected (no silent truncation)
        let long_corpus = tmp.join("long.jsonl");
        let long_txt = "x".repeat(100);
        fs::write(
            &long_corpus,
            format!(
                "{{\"family\":\"f1\",\"prompt\":\"A\",\"completion\":\"{}\"}}\n\
                 {{\"family\":\"f2\",\"prompt\":\"B\",\"completion\":\"short\"}}\n",
                long_txt
            ),
        )
        .unwrap();
        let err = foundry::prepare_corpus(
            &long_corpus,
            &tok_path,
            &tmp.join("long_m.json"),
            "local-test",
            "mit",
            1,
            true,
        )
        .err()
        .unwrap();
        assert!(err.contains("cart limit"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn emu_rejects_zero_prg_and_unsupported_mapper() {
        let tmp = env::temp_dir().join("tokens4nes_test_emu_sec");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // 1. 0 PRG banks with valid mapper 1 header must return Err, never divide by zero
        let zero_prg = tmp.join("zero_prg.nes");
        let mut h1 = [0u8; 16];
        h1[0..4].copy_from_slice(b"NES\x1a");
        h1[4] = 0; // 0 PRG banks
        h1[6] = 0x10; // mapper 1
        fs::write(&zero_prg, h1).unwrap();
        let err = nes_emu::run_nes_rom(&zero_prg, nes_emu::RunConfig::default()).err().unwrap();
        assert!(err.contains("0 PRG-ROM"), "unexpected err: {}", err);

        // 2. Unsupported mapper (mapper 7 AxROM) must be rejected fail-closed
        let bad_mapper = tmp.join("bad_mapper.nes");
        let mut h2 = vec![0u8; 16 + 16384];
        h2[0..4].copy_from_slice(b"NES\x1a");
        h2[4] = 1;
        h2[6] = 0x70; // mapper 7 (AxROM, unsupported)
        fs::write(&bad_mapper, h2).unwrap();
        let err2 = nes_emu::run_nes_rom(&bad_mapper, nes_emu::RunConfig::default()).err().unwrap();
        assert!(err2.contains("unsupported NES mapper"), "unexpected err: {}", err2);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ref_model_rejects_malformed_tokenizer_and_table_defs() {
        let tmp = env::temp_dir().join("tokens4nes_test_ref_sec");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // 1. Negative string length in tokenizer must fail cleanly
        let bad_tok = tmp.join("bad_tok.bin");
        let mut raw = Vec::new();
        raw.extend_from_slice(&7i32.to_le_bytes());
        raw.extend_from_slice(&0.0f32.to_le_bytes());
        raw.extend_from_slice(&(-5i32).to_le_bytes());
        fs::write(&bad_tok, raw).unwrap();
        let err = ref_model::Tokenizer::load(&bad_tok).err().unwrap();
        assert!(err.contains("negative tokenizer"), "unexpected err: {}", err);

        // 2. table_defs.inc address < $8000 must fail cleanly instead of underflowing
        let bad_tables = tmp.join("bad_tables");
        fs::create_dir_all(&bad_tables).unwrap();
        fs::write(bad_tables.join("table_defs.inc"), "LUT_QSQ_BIASED_LO = $0040\n").unwrap();
        fs::write(bad_tables.join("bank_19.bin"), vec![0u8; 16384]).unwrap();
        let err2 = ref_model::IntTransformer::load(&bad_tables).err().unwrap();
        assert!(err2.contains("invalid table_defs.inc"), "unexpected err: {}", err2);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn kv_snapshot_roundtrip_and_rejects_corrupt() {
        let tmp = env::temp_dir().join("tokens4nes_test_kv_snap");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let q_len = 5 * ref_model::MAX_POS * 32;
        let m_len = 5 * ref_model::MAX_POS;
        let snap = ref_model::KvSnapshot {
            pos: 12,
            k_cache_q: vec![-7i8; q_len],
            k_cache_m: vec![190u8; m_len],
            k_cache_e: vec![14u8; m_len],
            v_cache_q: vec![42i8; q_len],
            v_cache_m: vec![201u8; m_len],
            v_cache_e: vec![15u8; m_len],
        };
        let p = tmp.join("prefix.rkv");
        snap.save_file(&p).unwrap();
        let loaded = ref_model::KvSnapshot::load_file(&p).unwrap();
        assert_eq!(loaded.pos, 12);
        assert_eq!(loaded.k_cache_q[0], -7);
        assert_eq!(loaded.v_cache_q[q_len - 1], 42);

        // Tampered magic header must fail closed
        let mut raw = fs::read(&p).unwrap();
        raw[0] = b'X';
        fs::write(&p, &raw).unwrap();
        assert!(ref_model::KvSnapshot::load_file(&p).is_err());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn preflight_catches_bad_mmc5_mode3_reset_and_passes_clean_twin() {
        let tmp = env::temp_dir().join("tokens4nes_test_preflight");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // 1. Header-valid MMC5 ROM with RESET=$C000 (invalid under Mode 3 power-on!)
        let mut bad_m5 = make_valid_mmc5();
        let last_bank = 16 + 31 * 16384;
        bad_m5[last_bank + 0x3FFA] = 0x00;
        bad_m5[last_bank + 0x3FFB] = 0xC1; // NMI=$C100
        bad_m5[last_bank + 0x3FFC] = 0x00;
        bad_m5[last_bank + 0x3FFD] = 0xC0; // BAD RESET=$C000 (< $E000!)
        bad_m5[last_bank + 0x3FFE] = 0x10;
        bad_m5[last_bank + 0x3FFF] = 0xC1; // IRQ=$C110
        let p_bad = tmp.join("bad_m5.nes");
        fs::write(&p_bad, &bad_m5).unwrap();
        // Basic header inspect passes, but deep preflight MUST FAIL PF02_BOOT_VECTORS!
        assert!(nes2::verify_nes2_file(&p_bad).is_ok());
        let rep_bad = preflight::run_preflight(&p_bad, None, None).unwrap();
        assert!(!rep_bad.passed);
        assert!(rep_bad.findings.iter().any(|f| {
            f.rule_id == "PF02_BOOT_VECTORS" && f.status == preflight::RuleStatus::Fail
        }));

        // 2. Clean twin with RESET=$FFE0 (valid Mode 3) + instruction-like weight bytes ($4C $00 $80) in Bank 0
        let mut ok_m5 = bad_m5.clone();
        ok_m5[16] = 0x4C;
        ok_m5[17] = 0x00;
        ok_m5[18] = 0x80; // looks like JMP $8000 inside data bank 0; must NOT false-positive!
        ok_m5[last_bank + 0x3FFC] = 0xE0;
        ok_m5[last_bank + 0x3FFD] = 0xFF; // RESET=$FFE0 in $E000-$FFFF!
        let p_ok = tmp.join("ok_m5.nes");
        fs::write(&p_ok, &ok_m5).unwrap();
        let rep_ok = preflight::run_preflight(&p_ok, None, None).unwrap();
        assert!(rep_ok.passed);
        // Missing --map MUST report PF03_MAP_RESIDENCY as not_checked (never fake pass!)
        assert!(rep_ok.findings.iter().any(|f| {
            f.rule_id == "PF03_MAP_RESIDENCY" && f.status == preflight::RuleStatus::NotChecked
        }));
        assert!(rep_ok.findings.iter().any(|f| {
            f.rule_id == "PF04_MANIFEST_DIGEST" && f.status == preflight::RuleStatus::NotChecked
        }));

        // 3. Bad manifest with mismatched bank_00 digest MUST fail PF04_MANIFEST_DIGEST!
        let p_man = tmp.join("bad_manifest.txt");
        fs::write(&p_man, "bank_00=0000000000000000000000000000000000000000000000000000000000000000\n").unwrap();
        let rep_man = preflight::run_preflight(&p_ok, None, Some(&p_man)).unwrap();
        assert!(!rep_man.passed);
        assert!(rep_man.findings.iter().any(|f| {
            f.rule_id == "PF04_MANIFEST_DIGEST" && f.status == preflight::RuleStatus::Fail
        }));

        let _ = fs::remove_dir_all(&tmp);
    }
}
