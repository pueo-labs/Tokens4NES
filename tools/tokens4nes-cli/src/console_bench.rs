//! Fixed controller, model and workload identities for cartridge comparisons.
use crate::{
    convert, foundry,
    nes2::sha256_hex,
    ref_model::{IntTransformer, Tokenizer},
    run_directory::RunDirectory,
};
use serde::Deserialize;
use serde_json::json;
use std::{fs, path::Path};

const PANEL: &str = include_str!("../../../test/bench/terminal-v1.json");
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Panel {
    version: u8,
    budget: usize,
    cases: Vec<Case>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    task: String,
    prompt: String,
}

pub fn run(root: &Path, args: &[String]) -> Result<(), String> {
    match args {
        [kind,rest @ ..] if kind=="tiles" && rest.len()<=1 => crate::nes_emu::tile_study::run(root,rest.first().map(Path::new)),
        [kind,input,rest @ ..] if rest.len()<=1 && matches!(kind.as_str(),"game-image"|"game-speech") => {
            let dest=rest.first().map(Path::new);
            if kind=="game-image" {crate::nes_emu::components::image(root,Path::new(input),dest)}
            else {crate::nes_emu::components::speech(root,Path::new(input),dest)}
        },
        [kind,model] if kind=="imagine"=>crate::nes_emu::pictures::verify(root,Path::new(model),None),
        [kind,model,dir] if kind=="imagine"=>crate::nes_emu::pictures::verify(root,Path::new(model),Some(Path::new(dir))),
        [kind,dict] if kind=="voice" => crate::nes_emu::voice_booth::verify(root,Path::new(dict),None),
        [kind,dict,dir] if kind=="voice" => crate::nes_emu::voice_booth::verify(root,Path::new(dict),Some(Path::new(dir))),
        [kind] if kind=="companion-chat" => crate::nes_emu::companion::chat(root,None),
        [kind,dir] if kind=="companion-chat" => crate::nes_emu::companion::chat(root,Some(Path::new(dir))),
        [kind,model] if kind=="companion-imagine" => crate::nes_emu::companion::imagine(root,Path::new(model),None),
        [kind,model,dir] if kind=="companion-imagine" => crate::nes_emu::companion::imagine(root,Path::new(model),Some(Path::new(dir))),
        [kind] if kind=="decisions" => crate::nes_emu::roof::verify(root,None),
        [kind,dir] if kind=="decisions" => crate::nes_emu::roof::verify(root,Some(Path::new(dir))),
        [kind] if kind == "play" => crate::player::verify(root),
        [kind] if kind == "music" => crate::music_checks::verify(root, false),
        [kind] if kind == "display" => crate::scene_profile::run(root, false),
        [kind] if kind == "routes" => crate::playtest::run_playtest_suite(root, true),
        [kind] if kind == "terminal" => {
            terminal(root, &root.join("models/stories260K.bin"), "stock")
        }
        [kind, model, manifest] if kind == "terminal" => terminal(root, Path::new(model), manifest),
        _ => Err(
            "console-bench terminal [model manifest-or-stock] | play | music | display | routes | decisions [gallery] | companion-chat [gallery] | companion-imagine <decoder> [gallery] | imagine <decoder> [gallery] | voice <dictionary> [gallery] | game-speech <dictionary> [gallery] | game-image <decoder> [gallery] | tiles [gallery]"
                .into(),
        ),
    }
}

fn terminal(root: &Path, model: &Path, identity: &str) -> Result<(), String> {
    let dir = RunDirectory::create(&std::env::temp_dir())?;
    let tokenizer = root.join("models/tok512.bin");
    let tok = Tokenizer::load(&tokenizer)?;
    let hash = if identity == "stock" {
        convert::EXPECTED_MODEL_SHA256.to_owned()
    } else {
        foundry::student_identity(Path::new(identity))?
    };
    let banks = dir.0.join("banks");
    let conv = convert::convert_with_identity(model, &tokenizer, &banks, Some(&hash), false)?;
    let mut oracle = IntTransformer::load(&banks)?;
    let panel: Panel = serde_json::from_str(PANEL).map_err(|e| e.to_string())?;
    let mut results = Vec::new();
    for (target, filename) in [
        ("stock-sxrom", "tokens4nes_sxrom.nes"),
        ("stock-mmc5", "tokens4nes_mmc5.nes"),
    ] {
        let mut build = vec![
            "--target".into(),
            target.into(),
            "--model".into(),
            model.display().to_string(),
            "--tokenizer".into(),
            tokenizer.display().to_string(),
            "--repo-root".into(),
            root.display().to_string(),
            "--out-dir".into(),
            dir.0.display().to_string(),
        ];
        if identity != "stock" {
            build.extend(["--student-manifest".into(), identity.into()]);
        }
        crate::cmd_build(&build)?;
        let rom = fs::read(dir.0.join(filename)).map_err(|e| e.to_string())?;
        let mut cases = vec![];
        for case in &panel.cases {
            let input = tok.encode(&case.prompt, true, false);
            let mut expected = oracle.expected_tuples(&input, panel.budget);
            if let Some(n) = expected.iter().position(|r| r.1 == 2) {
                expected.truncate(n + 1);
            }
            let mut receipt =
                crate::nes_emu::terminal::run(&rom, &case.prompt, &input, &expected, &tok)?;
            if identity == "stock" && target == "stock-sxrom" && case.task == "greeting" {
                let mut wrong = expected.clone();
                wrong[0].1 ^= 1;
                match crate::nes_emu::terminal::run(&rom, &case.prompt, &input, &wrong, &tok) {
                    Err(reason) if reason.contains("expected") => {}
                    _ => {
                        return Err(
                            "altered terminal token control passed or failed for the wrong reason"
                                .into(),
                        );
                    }
                }
            }
            receipt["task"] = json!(case.task);
            cases.push(receipt);
        }
        results.push(json!({"target":target,"rom_sha256":sha256_hex(&rom),"cases":cases}));
    }
    println!(
        "{}",
        json!({"workload":"terminal","schema":panel.version,"protocol":"cold-boot-pad-editor-v1","emulator":"tokens4nes-cli","emulator_source_sha256":sha256_hex(include_bytes!("nes_emu.rs")),"controller_driver_sha256":sha256_hex(include_bytes!("nes_emu/terminal.rs")),"panel_sha256":sha256_hex(PANEL.as_bytes()),"region":"NTSC","model_sha256":hash,"tokenizer_sha256":sha256_hex(&fs::read(tokenizer).map_err(|e|e.to_string())?),"tables_crc16":conv.master_crc16,"decoding":"greedy","max_output_tokens_including_eos":panel.budget,"context_limit":84,"results":results})
    );
    Ok(())
}
