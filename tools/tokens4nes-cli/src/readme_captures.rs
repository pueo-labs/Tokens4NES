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
    "docs/captures/studio/cat.png",
    "Imagine building CAT in layers",
    "docs/studio-pixels.json",
    "specialty",
),(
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

/// Preserve the original frame for replay checks. Older gallery shots already
/// have 3x pixels. Recover a native pixel only if the entire block agrees.
fn native_pixels(source: &[u8]) -> Result<Vec<u8>, String> {
    let (w, h, pixels) = crate::save::png_decode(source)?;
    let scale = match (w, h) {
        (256, 240) => 1,
        (768, 720) => 3,
        _ => return Err(format!("unexpected NES screenshot dimensions {w}x{h}")),
    };
    let mut native = Vec::with_capacity(256 * 240 * 3);
    for y in (0..h).step_by(scale) {
        for x in (0..w).step_by(scale) {
            let i = (y * w + x) * 3;
            native.extend_from_slice(&pixels[i..i + 3]);
        }
    }
    if scale > 1 && crate::save::upscale(256, 240, &native, scale) != pixels {
        return Err("source pixels do not match the NES grid".into());
    }
    Ok(native)
}

fn enlarged(source: &[u8]) -> Result<Vec<u8>, String> {
    crate::nes_emu::png_rgb24::<4>(&native_pixels(source)?)
}

fn zoom(out: &Path, name: &str, png: &[u8]) -> Result<Value, String> {
    let bytes = enlarged(png).map_err(|e| format!("{name}: {e}"))?;
    let file = format!("4x/{name}");
    let path = out.join(&file);
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(json!({"file":format!("{DIR}/{file}"),"width":1024,"height":960,"png_sha256":sha256_hex(&bytes)}))
}

// Compare the hand, tool and expression at the same scale and position.
// The desk's status starts at x=64. Leave the entire prop inside the crop.
fn nib_strip(root: &Path, out: &Path) -> Result<Value, String> {
    let poses = ["read", "think", "sketch", "cheer"];
    let width = 48 * poses.len();
    let mut rgb = vec![0; width * 40 * 3];
    for (i, pose) in poses.iter().enumerate() {
        let file = root.join(format!("docs/captures/companion/desk/desk-sxrom-{pose}.png"));
        let png = fs::read(file).map_err(|e| e.to_string())?;
        let pixels = native_pixels(&png)?;
        for y in 0..40 {
            let src = ((y + 191) * 256 + 8) * 3;
            let dst = (y * width + i * 48) * 3;
            rgb[dst..dst + 144].copy_from_slice(&pixels[src..src + 144]);
        }
    }
    fs::write(out.join("nib.png"), crate::save::png_encode(width, 40, &rgb)?).map_err(|e| e.to_string())?;
    let bytes = crate::save::png_encode(width * 4, 160, &crate::save::upscale(width, 40, &rgb, 4))?;
    fs::write(out.join("4x/nib.png"), &bytes).map_err(|e| e.to_string())?;
    Ok(json!({"file":format!("{DIR}/4x/nib.png"),"poses":poses,"crop":[8,191,48,40],
              "source":"companion/desk/desk-sxrom","png_sha256":sha256_hex(&bytes)}))
}

/// Write every README frame and `manifest.json` into `out`.
pub fn write(root: &Path, out: &Path) -> Result<(), String> {
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut images = Vec::new();
    for scene in SCENES {
        let (png, mut entry) = render(root, scene)?;
        let path = out.join(scene.file);
        fs::write(&path, &png).map_err(|e| format!("{}: {e}", path.display()))?;
        println!("{} frame {} from {} ({})", path.display(), entry["frame"], scene.rom, entry["rom_sha256"].as_str().unwrap_or(""));
        entry["zoom"] = zoom(out, scene.file, &png)?;
        images.push(entry);
    }
    // The player guide shows a decision, with the second clue opened by B.
    let choice = Scene {
        file: "ferry.png",
        title: "Midnight Signal: comparing the recording date and the test code",
        rom: "midnight_signal_sxrom.nes",
        script: &["wait 210", "tap U", "tap A", "wait 22", "tap D", "tap A",
                  "wait 22", "tap A", "wait 22", "tap B", "wait 22"],
    };
    let (png, mut guide) = render(root, &choice)?;
    fs::write(out.join(choice.file), &png).map_err(|e| e.to_string())?;
    guide["zoom"] = zoom(out, choice.file, &png)?;
    let rescue = Scene {
        file: "pip.png",
        title: "Comet Dispatch: the catch cue appears over Pip",
        rom: "comet_dispatch_sxrom.nes",
        script: &["wait 94", "hold s 2", "wait 34"],
    };
    let (png, mut gate) = render(root, &rescue)?;
    fs::write(out.join(rescue.file), &png).map_err(|e| e.to_string())?;
    gate["zoom"] = zoom(out, rescue.file, &png)?;
    let mut endings = Vec::new();
    for scene in [
        Scene {
            file: "night-choice.png",
            title: "Low Water: lend the ferry lamp or take the long way",
            rom: "low_water_sxrom.nes",
            script: &["wait 220", "tap s", "tap A", "tap R", "tap A", "tap R", "tap A", "tap U"],
        },
        Scene {
            file: "night-skiff.png",
            title: "Low Water: the skiff slips from its post",
            rom: "low_water_sxrom.nes",
            script: &["wait 220", "tap s", "tap A", "tap R", "tap A", "tap R", "tap A", "tap U", "tap B"],
        },
        Scene {
            file: "night-home.png",
            title: "Low Water: Kit counts six wet socks",
            rom: "low_water_mmc5.nes",
            script: &["wait 220", "tap s", "tap A", "tap R", "tap A", "tap R", "tap B", "tap U", "tap A", "tap R", "tap B", "wait 20"],
        },
        Scene {
            file: "seed-jar.png",
            title: "Low Water: a last jar of dry seed",
            rom: "low_water_sxrom.nes",
            script: &["wait 220", "tap A", "tap R", "tap A", "tap R", "tap A",
                      "tap L", "tap B", "wait 20"],
        },
        Scene {
            file: "footpath.png",
            title: "Low Water: the keeper leads the children home",
            rom: "low_water_mmc5.nes",
            script: &["wait 220", "tap A", "tap R", "tap A", "tap R", "tap B",
                      "tap L", "tap L", "tap B", "wait 20"],
        },
    ] {
        let (png, mut entry) = render(root, &scene)?;
        fs::write(out.join(scene.file), &png).map_err(|e| e.to_string())?;
        entry["zoom"] = zoom(out, scene.file, &png)?;
        endings.push(entry);
    }
    let mut external = elsewhere(root)?;
    for entry in &mut external {
        let file = entry["file"].as_str().ok_or("missing external image")?;
        let name = file.strip_prefix("docs/captures/").ok_or("unexpected capture path")?;
        let png = fs::read(root.join(file)).map_err(|e| e.to_string())?;
        entry["zoom"] = zoom(out, name, &png)?;
    }
    let mut gallery = Vec::new();
    for folder in ["", "game-art", "tile-study", "transfer", "voice-booth", "idea-forge", "imagine", "saga",
                   "studio", "studio-prints", "imagine-refinement", "game-components", "companion/studio", "companion/desk", "companion/imagine"] {
        let base = root.join("docs/captures").join(folder);
        for item in fs::read_dir(base).map_err(|e| e.to_string())? {
            let item = item.map_err(|e| e.to_string())?;
            let name = item.file_name().into_string().map_err(|_| "invalid gallery filename")?;
            if !name.ends_with(".png") || !item.file_type().map_err(|e| e.to_string())?.is_file() { continue; }
            let name = if folder.is_empty() { name } else { format!("{folder}/{name}") };
            // Images shared with the README already have a checked zoom.
            if ELSEWHERE.iter().any(|(file, ..)| file.strip_prefix("docs/captures/") == Some(&name)) {
                continue;
            }
            let png = fs::read(item.path()).map_err(|e| e.to_string())?;
            gallery.push(zoom(out, &format!("gallery/{name}"), &png)?);
        }
    }
    gallery.sort_by(|a,b| a["file"].as_str().cmp(&b["file"].as_str()));
    let manifest = json!({
        "schema": 2,
        "command": "cargo t4n captures readme",
        "check": "cargo t4n ci readme-captures",
        "emulator": "tokens4nes-cli Rust NES emulator, NTSC, native 256x240 RGB with separate integer 4x views",
        "images": images,
        "player_guide": guide,
        "comet_gate": gate,
        "village_endings": endings,
        "nib": nib_strip(root, out)?,
        "verified_elsewhere": external,
        "gallery_zoom": gallery,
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
    let gallery_doc =
        fs::read_to_string(root.join("docs/captures.md")).map_err(|e| format!("docs/captures.md: {e}"))?;
    let mut zooms = std::collections::BTreeMap::new();
    for kind in ["images", "verified_elsewhere"] {
        for entry in manifest[kind].as_array().ok_or("missing image list")? {
            let file = entry["file"].as_str().ok_or("missing thumbnail")?;
            let zoom = entry["zoom"]["file"].as_str().ok_or("missing enlarged view")?;
            let docs_file = file.strip_prefix("docs/").unwrap_or(file);
            let docs_zoom = zoom.strip_prefix("docs/").unwrap_or(zoom);
            let in_readme = readme.contains(&format!("]({file})]({zoom})"));
            let in_gallery = gallery_doc.contains(&format!("]({docs_file})]({docs_zoom})"));
            if !in_readme && !in_gallery {
                return Err(format!(
                    "manifest screenshot {file} must open {zoom} in README.md or docs/captures.md"
                ));
            }
            zooms.insert(file.to_string(), zoom.to_string());
        }
    }
    let embedded = image_targets(&readme);
    let local_targets: Vec<&String> = embedded.iter().filter(|t| !t.starts_with("https://")).collect();
    if local_targets.is_empty() || local_targets.len() > 2 {
        return Err(format!(
            "README.md must embed 1 or 2 local screenshots, found {}",
            local_targets.len()
        ));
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
        let zoom = zooms.get(target).ok_or_else(|| format!("missing zoom for {target}"))?;
        if !readme.contains(&format!("]({target})]({zoom})")) {
            return Err(format!("README screenshot {target} must open {zoom}"));
        }
    }
    let local = local_targets.len();
    for file in fs::read_dir(root.join("docs")).map_err(|e| e.to_string())? {
        let path = file.map_err(|e| e.to_string())?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("md") { continue; }
        let page = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        for line in page.lines() {
            for image in image_targets(line) {
                let Some(name) = image.strip_prefix("captures/") else { continue };
                if !name.ends_with(".png") || name.starts_with("graphics-ceiling/") { continue; }
                let zoom = if let Some(file) = name.strip_prefix("readme/") {
                    file.to_string()
                } else if ELSEWHERE.iter().any(|(file,..)| file.strip_prefix("docs/captures/") == Some(name)) {
                    name.to_string()
                } else {
                    format!("gallery/{name}")
                };
                let target = format!("captures/readme/4x/{zoom}");
                if !line.contains(&format!("]({image})]({target})")) || !root.join("docs").join(&target).is_file() {
                    return Err(format!("{}: {image} must open {target}", path.display()));
                }
            }
        }
    }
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
    fn fourfold_views_preserve_each_native_pixel() {
        let rgb: Vec<_> = (0..256 * 240 * 3).map(|i| (i * 13) as u8).collect();
        let native = crate::nes_emu::png_rgb24::<1>(&rgb).unwrap();
        let triple = crate::nes_emu::png_rgb24::<3>(&rgb).unwrap();
        let large = enlarged(&native).unwrap();
        assert_eq!(enlarged(&triple).unwrap(), large);
        let (width, height, pixels) = crate::save::png_decode(&large).unwrap();
        assert_eq!((width, height), (1024, 960));
        assert_eq!(pixels, crate::save::upscale(256, 240, &rgb, 4));
        let mut blurred = crate::save::upscale(256, 240, &rgb, 3);
        blurred[4] ^= 1;
        assert!(enlarged(&crate::save::png_encode(768, 720, &blurred).unwrap()).is_err());
    }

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

    #[test]
    fn readme_keeps_at_most_two_local_screenshots_and_gallery_covers_manifest() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let readme = fs::read_to_string(root.join("README.md")).unwrap();
        let gallery = fs::read_to_string(root.join("docs/captures.md")).unwrap();
        let manifest: Value =
            serde_json::from_str(&fs::read_to_string(root.join(DIR).join("manifest.json")).unwrap()).unwrap();
        let local: Vec<String> = image_targets(&readme)
            .into_iter()
            .filter(|t| !t.starts_with("https://"))
            .collect();
        assert!((1..=2).contains(&local.len()), "README local screenshots: {local:?}");
        for kind in ["images", "verified_elsewhere"] {
            for entry in manifest[kind].as_array().unwrap() {
                let file = entry["file"].as_str().unwrap();
                let zoom = entry["zoom"]["file"].as_str().unwrap();
                let docs_file = file.strip_prefix("docs/").unwrap_or(file);
                let docs_zoom = zoom.strip_prefix("docs/").unwrap_or(zoom);
                assert!(
                    readme.contains(&format!("]({file})]({zoom})"))
                        || gallery.contains(&format!("]({docs_file})]({docs_zoom})")),
                    "missing {file} -> {zoom} in README.md and docs/captures.md"
                );
            }
        }
    }
}
