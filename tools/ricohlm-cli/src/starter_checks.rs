//! Exercise the documented starter from disposable source and output directories.
use crate::game_maker::{CartPalette, Genre, default_spec, scaffold_game, verify_game};
use crate::nes_emu::{NTSC_VBLANK_BUDGET, RunConfig, run_nes_rom};
use crate::ref_model::Tokenizer;
use crate::run_directory::RunDirectory;
use std::{fs, path::Path};

fn copy_sources(source: &Path, dest: &Path) -> Result<(), String> {
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(source).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let target = dest.join(entry.file_name());
        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            copy_sources(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn board(root: &Path, workspace: &Path, model: &Path, tok: &Path) -> Result<(), String> {
    let source = workspace.join("starter checkout");
    for tree in ["src", "cfg", "examples/notice_board"] {
        copy_sources(&root.join(tree), &source.join(tree))?;
    }
    let inc = source.join("examples/notice_board/notice_board.inc");
    let guide = fs::read_to_string(root.join("docs/kit-guide.md")).map_err(|e| e.to_string())?;
    let original = "MILL OPENS AT DAWN.";
    let edited = "MILL OPENS AT NOON.";
    if !guide.contains(&format!("replaces `{original}` with `{edited}`")) {
        return Err("kit guide and tested edit differ".into());
    }
    let mut hashes = Vec::new();
    for (name, fact) in [("original", original), ("edited", edited)] {
        if name == "edited" {
            let assembly = fs::read_to_string(&inc).map_err(|e| e.to_string())?;
            if assembly.matches(original).count() != 1 {
                return Err("documented starter edit must change exactly one posting".into());
            }
            fs::write(&inc, assembly.replace(original, edited)).map_err(|e| e.to_string())?;
        }
        let out = workspace.join(format!("{name} build"));
        crate::cmd_build(&[
            "--target".into(),
            "notice-board".into(),
            "--repo-root".into(),
            source.display().to_string(),
            "--out".into(),
            out.display().to_string(),
            "--model".into(),
            model.display().to_string(),
            "--tokenizer".into(),
            tok.display().to_string(),
        ])?;
        let rom = out.join("notice_board_sxrom.nes");
        hashes.push(crate::nes2::sha256_hex(
            &fs::read(&rom).map_err(|e| e.to_string())?,
        ));
        for (button, text) in [(0x80, fact.to_owned()), (1, format!("M1: {fact}"))] {
            let run = run_nes_rom(
                &rom,
                RunConfig {
                    pad_events: vec![(220, 0x20), (222, 0), (240, button), (242, 0)],
                    max_frames: 350,
                    ..Default::default()
                },
            )?;
            if !String::from_utf8_lossy(&run.nametable[..960]).contains(&text)
                || !run.tokens.is_empty()
                || run.max_nmi_cyc > NTSC_VBLANK_BUDGET
            {
                return Err(format!("{name} controller route did not display {text}"));
            }
        }
        let reopened = run_nes_rom(&rom, RunConfig {
            max_frames: 900,
            pad_events: [(220,128),(260,64),(650,32),(680,4),(710,1),(745,8),(780,1)]
                .into_iter().flat_map(|(f,b)| [(f,b),(f+2,0)]).collect(),
            ..Default::default()
        })?;
        let reopened_text = String::from_utf8_lossy(&reopened.nametable[480..610]);
        if !reopened_text.contains(&format!("M1: {fact}")) || reopened_text.contains("NETS")
            || !reopened.saw_busy || !reopened.tokens.is_empty() || reopened.max_nmi_cyc > NTSC_VBLANK_BUDGET {
            return Err(format!("{name} did not reopen the current posting: {reopened_text}"));
        }
        let mut reference = crate::ref_model::IntTransformer::load(&root.join("tables"))?;
        let run = run_nes_rom(
            &rom,
            RunConfig {
                pad_events: vec![(220, 0x80), (222, 0)],
                max_frames: 6500,
                ..Default::default()
            },
        )?;
        if !run
            .tokens
            .iter()
            .map(|t| (t.pos, t.id, t.crc))
            .eq(reference.expected_tuples(&[1, 385], 4))
        {
            return Err(format!("{name} starter changed the live token trace"));
        }
    }
    if hashes[0] == hashes[1] {
        return Err("walkthrough reused the stale ROM".into());
    }
    println!(
        "  [PASS] starter before {} and after {}: posting, cited time and four live tokens",
        hashes[0], hashes[1]
    );
    Ok(())
}

fn maker(root: &Path, workspace: &Path, model: &Path, tok: &Path) -> Result<(), String> {
    let src = workspace.join("maker source");
    let out = workspace.join("maker results");
    let cap = out.join("preview.png");
    let tokenizer = Tokenizer::load(tok)?;
    let spec = default_spec(
        "moon_garden",
        Some("MOON GARDEN"),
        Genre::Cozy,
        CartPalette::Scene,
        true,
        true,
    );
    let (_, inc) = scaffold_game(&spec, &src, Some(&tokenizer), false)?;
    let verify = || verify_game(&src, root, model, tok, &out, Some(&cap));
    let assemble = fs::read_to_string(&inc).map_err(|e| e.to_string())?;
    let mut captures = Vec::new();
    for (before, after) in [
        ("MOON GARDEN", "MOON GARDEN"),
        ("MOON GARDEN", "MOON MEADOW"),
    ] {
        if !assemble.contains(before) {
            return Err("missing editable title".into());
        }
        fs::write(&inc, assemble.replace(before, after)).map_err(|e| e.to_string())?;
        let result = verify();
        if !result.ok {
            return Err(result.diagnostics);
        }
        captures.push(fs::read(&cap).map_err(|e| e.to_string())?);
    }
    if captures[0] == captures[1] {
        return Err("maker preview did not reflect the edit".into());
    }
    for (from, to) in [
        ("@authored_only:", "@authored_only:\n    jmp @authored_only"),
        ("@done_fin:", "@done_fin:\n    lda #2\n    sta ZP_GM_SEL"),
    ] {
        fs::write(&inc, assemble.replace(from, to)).map_err(|e| e.to_string())?;
        let result = verify();
        if result.ok || result.stage != "controller_routes" {
            return Err(format!("bad route escaped: {}", result.diagnostics));
        }
    }
    fs::write(src.join("stray.dat"), b"arbitrary output").map_err(|e| e.to_string())?;
    if verify().stage != "static_audit" {
        return Err("unexpected source file accepted".into());
    }
    if fs::read(cap).map_err(|e| e.to_string())? != captures[1] {
        return Err("failed run replaced the previous preview".into());
    }
    println!(
        "  [PASS] maker rebuild and edited preview, model-off completion, cancellation and planted route failures"
    );
    Ok(())
}

pub fn run(root: &Path, model: &Path, tok: &Path) -> Result<(), String> {
    let scratch = RunDirectory::create(&root.join("build"))?;
    board(root, &scratch.0, model, tok)?;
    maker(root, &scratch.0, model, tok)
}
