//! `tokens4nes-cli captures readme`: the screenshots README.md embeds.
//!
//! Each frame comes from a cartridge that `build-all` writes to `build/`, driven
//! from power-on by a fixed controller script in the Rust NES emulator and saved
//! at native 256x240 with the cartridge's own palette. `manifest.json` records
//! the script, frame, PNG digest and the SHA-256 of the ROM it came from.
//!
//! Imagine is not a `build-all` target: its ROM needs the trained picture
//! decoder. Its README picture is the committed gallery image that the
//! `specialty` CI stage regenerates byte for byte; the manifest records that
//! image's digest with the ROM and model hashes from `docs/imagine-pixels.json`.
//!
//! `ci readme-captures` regenerates everything into a temporary directory and
//! requires the committed directory to match byte for byte.

use crate::nes2::sha256_hex;
use crate::nes_emu::PadSession;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

/// Where the README frames and their manifest live.
pub const DIR: &str = "docs/captures/readme";

pub struct Scene {
    pub file: &'static str,
    pub title: &'static str,
    pub rom: &'static str,
    /// `shots` script lines; the frame is saved after the last line.
    pub script: &'static [&'static str],
}

pub const SCENES: &[Scene] = &[
    Scene { file: "midnight-signal.png", title: "Midnight Signal", rom: "midnight_signal_sxrom.nes", script: &["wait 210"] },
    Scene {
        file: "nib-midnight-desk.png",
        title: "Nib sketching while the model thinks on Midnight Desk",
        rom: "signal_chat_sxrom.nes",
        script: &["wait 220", "hold A 2", "wait 2867"],
    },
    Scene { file: "pulse-deck.png", title: "Pulse Deck", rom: "pulse_deck_sxrom.nes", script: &["wait 120", "hold R 2", "wait 668"] },
    Scene { file: "second-shift.png", title: "Second Shift", rom: "second_shift_sxrom.nes", script: &["wait 790"] },
    Scene { file: "tin-roof-rally.png", title: "Tin Roof Rally", rom: "tin_roof_sxrom.nes", script: &["wait 30", "tap S", "wait 600"] },
    Scene {
        file: "turtle.png",
        title: "TURTLE",
        rom: "turtle_sxrom.nes",
        script: &["wait 120", "hold A 2", "wait 238", "hold s 2", "wait 288"],
    },
    Scene { file: "low-water.png", title: "Low Water Village", rom: "low_water_sxrom.nes", script: &["wait 220", "hold R 2", "wait 38"] },
    Scene {
        file: "idea-forge.png",
        title: "Idea Forge card 1 of 10 while Nib drafts the next title",
        rom: "idea_forge_sxrom.nes",
        script: &["wait 120", "tap S", "wait 10500"],
    },
];

/// Committed images that another CI stage regenerates from a ROM outside
/// `build-all`: (README path, title, receipt with the ROM and model hashes, stage).
const ELSEWHERE: &[(&str, &str, &str, &str)] = &[(
    "docs/captures/imagine/cat.png",
    "Imagine drawing the typed prompt CAT",
    "docs/imagine-pixels.json",
    "specialty",
)];

fn render(root: &Path, scene: &Scene) -> Result<(Vec<u8>, Value), String> {
    let path = root.join("build").join(scene.rom);
    let rom = fs::read(&path).map_err(|e| format!("{}: {e} (run build-all first)", path.display()))?;
    let mut pad = PadSession::open(&rom)?;
    for line in scene.script {
        if crate::shots::step(&mut pad, line).map_err(|e| format!("{}: {line}: {e}", scene.file))?.is_some() {
            return Err(format!("{}: scripts end with an implicit shot", scene.file));
        }
    }
    let png = pad.screen()?;
    let entry = json!({
        "file": format!("{DIR}/{}", scene.file),
        "title": scene.title,
        "rom": scene.rom,
        "rom_sha256": sha256_hex(&rom),
        "script": scene.script,
        "frame": pad.frame(),
        "width": 256,
        "height": 240,
        "png_sha256": sha256_hex(&png),
    });
    Ok((png, entry))
}

fn elsewhere(root: &Path) -> Result<Vec<Value>, String> {
    let mut out = Vec::new();
    for &(file, title, receipt, stage) in ELSEWHERE {
        let png = fs::read(root.join(file)).map_err(|e| format!("{file}: {e}"))?;
        let text = fs::read_to_string(root.join(receipt)).map_err(|e| format!("{receipt}: {e}"))?;
        let v: Value = serde_json::from_str(&text).map_err(|e| format!("{receipt}: {e}"))?;
        let field = |k: &str| v[k].as_str().map(str::to_owned).ok_or(format!("{receipt} has no {k}"));
        out.push(json!({
            "file": file,
            "title": title,
            "rom_sha256": field("rom_sha256")?,
            "model_sha256": field("model_sha256")?,
            "png_sha256": sha256_hex(&png),
            "receipt": receipt,
            "regenerated_by_ci_stage": stage,
        }));
    }
    Ok(out)
}

/// Write every README frame and `manifest.json` into `out`.
pub fn write(root: &Path, out: &Path) -> Result<(), String> {
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut images = Vec::new();
    for scene in SCENES {
        let (png, entry) = render(root, scene)?;
        let path = out.join(scene.file);
        fs::write(&path, &png).map_err(|e| format!("{}: {e}", path.display()))?;
        println!("{} frame {} from {} ({})", path.display(), entry["frame"], scene.rom, entry["rom_sha256"].as_str().unwrap_or(""));
        images.push(entry);
    }
    let manifest = json!({
        "schema": 1,
        "command": "cargo t4n captures readme",
        "check": "cargo t4n ci readme-captures",
        "emulator": "tokens4nes-cli Rust NES emulator, NTSC, native 256x240 RGB, no scaling",
        "images": images,
        "verified_elsewhere": elsewhere(root)?,
    });
    let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())? + "\n";
    fs::write(out.join("manifest.json"), text).map_err(|e| e.to_string())
}

/// Image targets of Markdown `![alt](target)` and `<img src="target">` in `text`.
pub fn image_targets(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("![") {
        rest = &rest[i + 2..];
        let Some(close) = rest.find("](") else { break };
        let after = &rest[close + 2..];
        if let Some(end) = after.find(')') {
            out.push(after[..end].split_whitespace().next().unwrap_or("").to_string());
        }
        rest = after;
    }
    let mut rest = text;
    while let Some(i) = rest.find("<img") {
        rest = &rest[i + 4..];
        let tag = &rest[..rest.find('>').unwrap_or(rest.len())];
        if let Some(s) = tag.find("src=\"") {
            let v = &tag[s + 5..];
            out.push(v[..v.find('"').unwrap_or(v.len())].to_string());
        }
    }
    out
}

/// Status badges: shields.io images and GitHub's own workflow badge.
fn is_badge(url: &str) -> bool {
    url.starts_with("https://img.shields.io/")
        || (url.starts_with("https://github.com/") && url.split('?').next().is_some_and(|u| u.ends_with("/badge.svg")))
}

/// Every image README.md embeds must be listed in the committed manifest, and
/// each `build-all` frame must name the ROM digest that `build/` holds now.
pub fn check_committed(root: &Path) -> Result<(), String> {
    let path = root.join(DIR).join("manifest.json");
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let manifest: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut listed = Vec::new();
    for entry in manifest["images"].as_array().ok_or("manifest has no images")? {
        let file = entry["file"].as_str().ok_or("image without file")?;
        let rom = entry["rom"].as_str().ok_or("image without rom")?;
        let bytes = fs::read(root.join("build").join(rom)).map_err(|e| format!("build/{rom}: {e}"))?;
        let built = sha256_hex(&bytes);
        if entry["rom_sha256"].as_str() != Some(built.as_str()) {
            return Err(format!("{file} came from {rom} {} but build-all made {built}; run cargo t4n captures readme", entry["rom_sha256"]));
        }
        listed.push(file.to_string());
    }
    for entry in manifest["verified_elsewhere"].as_array().ok_or("manifest has no verified_elsewhere")? {
        listed.push(entry["file"].as_str().ok_or("entry without file")?.to_string());
    }
    let readme = fs::read_to_string(root.join("README.md")).map_err(|e| format!("README.md: {e}"))?;
    let embedded = image_targets(&readme);
    if embedded.is_empty() {
        return Err("README.md embeds no images".into());
    }
    for target in &embedded {
        if target.starts_with("https://") {
            if !is_badge(target) {
                return Err(format!("README.md embeds the external image {target}; only status badges may be remote"));
            }
            continue;
        }
        if !listed.contains(target) {
            return Err(format!("README.md embeds {target}, which {DIR}/manifest.json does not list"));
        }
    }
    let local = embedded.iter().filter(|t| !t.starts_with("https://")).count();
    println!("README.md embeds {local} screenshots, all listed in {DIR}/manifest.json with their ROM digests, and {} status badges", embedded.len() - local);
    Ok(())
}

pub fn cmd(root: &Path, args: &[String]) -> Result<(), String> {
    match args {
        [kind] if kind == "readme" => write(root, &root.join(DIR)),
        [kind, flag, out] if kind == "readme" && flag == "--out" => write(root, Path::new(out)),
        _ => Err("usage: captures readme [--out <dir>]".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_markdown_and_html_images() {
        let text = "x ![a](docs/a.png) y [link](b.md) <img src=\"docs/c.png\" width=\"256\"> ![d](d.png \"t\")";
        assert_eq!(image_targets(text), ["docs/a.png", "d.png", "docs/c.png"]);
        assert!(is_badge("https://github.com/o/r/actions/workflows/ci.yml/badge.svg?branch=main"));
        assert!(is_badge("https://img.shields.io/github/license/o/r"));
        assert!(!is_badge("https://example.org/shot.png"));
    }

    #[test]
    fn scene_files_are_unique_pngs() {
        let mut names: Vec<&str> = SCENES.iter().map(|s| s.file).collect();
        assert!(names.iter().all(|n| n.ends_with(".png")));
        names.sort();
        names.dedup();
        assert_eq!(names.len(), SCENES.len());
    }
}
