//! Execute two independent game callers and verify their model and visible output.
use super::{NesState, PadSession, RunConfig, png_rgb24};
use crate::{
    imagine,
    nes2::{parse_ld65_map, sha256_hex, verify_sxrom_bytes},
    run_directory::{RunDirectory, publish},
    voice_model,
};
use serde_json::{Value, json};
use std::{fs, path::Path};

fn linked_game(root: &Path, target: &str, weights: &[u8]) -> Result<(Vec<u8>, Value), String> {
    let dir = root.join("build");
    let name = format!("{}_sxrom.nes", target.replace('-', "_"));
    let raw = imagine::bounded_file(&dir.join(&name), 16 + 512 * 1024)?;
    verify_sxrom_bytes(&name, &raw)?;
    if raw[16..16 + weights.len()] != *weights {
        return Err("linked game has wrong model".into());
    }
    let segments = parse_ld65_map(&dir.join(format!("{target}.map")))?;
    let banks: Vec<_> = segments
        .iter()
        .filter(|s| s.name.starts_with("BANK"))
        .collect();
    if banks.len() != weights.len().div_ceil(16384)
        || banks
            .iter()
            .zip(weights.chunks(16384))
            .enumerate()
            .any(|(i, (bank, chunk))| {
                bank.name != format!("BANK{i:02}") || bank.size_bytes != chunk.len()
            })
    {
        return Err("linker segments do not match the selected model banks".into());
    }
    let mut fixed = 0;
    for part in ["FIXED_A", "FIXED_B", "VECTORS_A", "VECTORS_B"] {
        let size = segments
            .iter()
            .find(|s| s.name == part)
            .ok_or("missing fixed cartridge segment")?
            .size_bytes;
        if (part.starts_with("VECTORS") && size != 6) || size > 16378 {
            return Err("invalid fixed segment occupancy".into());
        }
        fixed += size;
    }
    let mut report = json!({"target":target,"rom_sha256":sha256_hex(&raw),"model_sha256":sha256_hex(weights),
        "model_bytes":weights.len(),"model_banks":banks.len(),"fixed_bytes_both_copies_and_vectors":fixed,
        "linked_prg_bytes":weights.len()+fixed,"prg_capacity":raw.len()-16});
    if imagine::layered(weights) {
        let part = segments.iter().find(|s| s.name == "PAINT").ok_or("missing paint code")?;
        let start = 0x8000 + weights.len() % 16384;
        if part.start != format!("{start:06X}") || part.size_bytes == 0 || part.size_bytes > 0xc000 - start {
            return Err("paint code must follow the last coefficient bank".into());
        }
        report["paint_bytes"] = json!(part.size_bytes);
        report["linked_prg_bytes"] = json!(weights.len()+fixed+part.size_bytes);
    }
    Ok((raw, report))
}
fn tap(p: &mut PadSession, button: u8) -> Result<(), String> {
    p.advance(button, 2)?;
    p.advance(0, 3)
}
fn until(p: &mut PadSession, addr: usize, want: u8, limit: u32) -> Result<(), String> {
    for _ in 0..limit {
        if p.0.ram[addr] == want {
            return Ok(());
        }
        p.advance(0, 1)?;
    }
    Err(format!("game state at {addr:02x} did not reach {want}"))
}
fn save_gallery(
    frames: &[(&str, Vec<u8>)],
    dest: Option<&Path>,
    source: &Path,
) -> Result<(), String> {
    let Some(dest) = dest else { return Ok(()) };
    let tmp = RunDirectory::create(&std::env::temp_dir())?;
    let mut files = Vec::new();
    for (name, pixels) in frames {
        let src = tmp.0.join(name);
        fs::write(&src, png_rgb24::<1>(pixels)?).map_err(|e| e.to_string())?;
        files.push((src, dest.join(name)));
    }
    publish(
        &files
            .iter()
            .map(|(a, b)| (a.as_path(), b.as_path()))
            .collect::<Vec<_>>(),
        true,
        Some(source),
    )
}
fn check_canvas(
    p: &mut PadSession,
    picture: &imagine::learn::Picture,
    base: u8,
) -> Result<(), String> {
    for (i, &level) in picture.pixels.iter().enumerate() {
        if p.0.cpu_read(0x6c00 + i as u16) != level {
            return Err(format!("model pixel mismatch at {i}"));
        }
    }
    check_display(p, picture, base)
}
fn check_display(
    p: &PadSession,
    picture: &imagine::learn::Picture,
    base: u8,
) -> Result<(), String> {
    let ramps = [[6, 22, 54], [7, 23, 55], [9, 25, 57], [1, 33, 49]];
    for (palette, hue) in [
        (2, picture.first),
        (3, picture.second.unwrap_or(picture.first)),
    ] {
        if p.0.palette[4 * palette + 1..4 * palette + 4] != ramps[hue] {
            return Err("game ink ramp differs".into());
        }
    }
    for row in 10..18 {
        for col in 12..20 {
            let attr = p.0.nametable[960 + row / 4 * 8 + col / 4];
            let bank = (attr >> ((row & 2) * 2 + (col & 2))) & 3;
            if bank != 2 + u8::from(col >= 16) {
                return Err("wrong physical palette on field card".into());
            }
        }
    }
    let page = if p.0.ppuctrl & 0x10 != 0 { 4096 } else { 0 };
    for y in 0..64 {
        for x in 0..64 {
            let slot = y / 8 * 8 + x / 8;
            let tile = p.0.nametable[0x14c + y / 8 * 32 + x / 8];
            if tile != base + slot as u8 {
                return Err("game displayed the wrong CHR page".into());
            }
            let start = page + usize::from(tile) * 16 + y % 8;
            let bit = 7 - x % 8;
            let color =
                (p.0.chr_mem[start] >> bit) & 1 | ((p.0.chr_mem[start + 8] >> bit) & 1) << 1;
            if color != picture.pixels[(y / 2) * 32 + x / 2] {
                return Err(format!("physical game pixel mismatch at {x},{y}"));
            }
        }
    }
    Ok(())
}
pub(crate) fn image(root: &Path, model: &Path, dest: Option<&Path>) -> Result<(), String> {
    let weights = imagine::load(model)?;
    let (raw, mut report) = linked_game(root, "game-image", &weights)?;
    let mut p = PadSession::open(&raw)?;
    p.advance(0, 40)?;
    tap(&mut p, 128)?;
    tap(&mut p, 64)?;
    if p.0.ram[0x43] != 0 {
        return Err("cancel published an incomplete picture".into());
    }
    let mut cases = Vec::new();
    let mut gallery = Vec::new();
    let mut cancelled_tiles = 0;
    for (i, (text, seed)) in [("CAT", 0), ("SUN AND MOON", 1)].into_iter().enumerate() {
        if i > 0 {
            let palette = p.0.palette;
            let cat = imagine::learn::picture(&weights, "CAT", 0);
            tap(&mut p, 1)?;
            tap(&mut p, 128)?;
            until(&mut p, 0x40, 2, 500)?;
            until(&mut p, 0x45, 32, 100)?;
            cancelled_tiles = p.0.ram[0x45];
            check_display(&p, &cat, 0x80)?;
            tap(&mut p, 64)?;
            // Give a stale upload enough frames to publish if cancellation failed.
            p.advance(0, 70)?;
            if p.0.ram[0x40] != 0 || p.0.ram[0x42..=0x44] != [1, 1, 0] || p.0.palette != palette {
                return Err(
                    "cancelled upload changed the collection, displayed sighting or palette".into(),
                );
            }
            check_display(&p, &cat, 0x80)?;
        }
        let start = p.frame();
        tap(&mut p, 128)?;
        until(&mut p, 0x43, (i + 1) as u8, 500)?;
        p.advance(0, 2)?;
        let painting = imagine::learn::picture(&weights, text, seed);
        let base = if i == 0 { 0x80 } else { 0xc0 };
        check_canvas(&mut p, &painting, base)?;
        if p.0.ram[0x42] != ((1 << (i + 1)) - 1) as u8 || p.0.ram[0x44] != i as u8 {
            return Err("field collection failed".into());
        }
        cases.push(json!({"text":text,"seed":seed,"frames":p.frame()-start,"pixels_sha256":sha256_hex(&painting.pixels),"screen_sha256":sha256_hex(&p.pixels())}));
        let file = if i == 0 {
            "field-cat.png"
        } else {
            "field-pair.png"
        };
        gallery.push((file, p.pixels()));
        if i == 0 {
            let mut wrong = imagine::learn::picture(&weights, text, seed);
            wrong.pixels[0] ^= 1;
            if check_canvas(&mut p, &wrong, base).is_ok() {
                return Err("wrong reference pixel accepted".into());
            }
        }
    }
    save_gallery(&gallery, dest, model)?;
    report["cancel_after_uploaded_tiles"] = json!(cancelled_tiles);
    report["cases"] = json!(cases);
    println!("{report}");
    Ok(())
}
pub(crate) fn phrase(model: &[u8], text: &str) -> Vec<u8> {
    let mut events = Vec::new();
    let bytes = text.to_ascii_lowercase();
    let mut word = Vec::new();
    for ch in bytes.bytes() {
        if ch.is_ascii_lowercase() {
            word.push(ch);
        } else {
            events.extend(voice_model::pronounce(model, &word));
            word.clear();
            events.push(0);
        }
    }
    events.extend(voice_model::pronounce(model, &word));
    events
}
pub(crate) fn speech(root: &Path, dict: &Path, dest: Option<&Path>) -> Result<(), String> {
    let (model, _) = voice_model::train(dict)?;
    let (raw, mut report) = linked_game(root, "game-speech", &model)?;
    let mut p = PadSession(NesState::from_bytes(
        &raw,
        RunConfig {
            record_apu: true,
            ..RunConfig::default()
        },
    )?);
    p.advance(0, 40)?;
    tap(&mut p, 128)?;
    tap(&mut p, 64)?;
    let muted = |p: &PadSession| {
        p.0.apu_writes
            .iter()
            .rev()
            .find(|(_, r, _)| *r == 0x4015)
            .map(|e| e.2)
            == Some(0)
    };
    if p.0.ram[0x46] != 3 || !muted(&p) {
        return Err("cut did not mute the speech game".into());
    }
    let mut cases = Vec::new();
    let mut gallery = Vec::new();
    for (i, text) in ["SHIP THE BLUE LANTERN TO THE NORTH PIER", "FOG-HORN?!"]
        .into_iter()
        .enumerate()
    {
        if i != 0 {
            tap(&mut p, 32)?;
        }
        let start = p.frame();
        tap(&mut p, 16)?;
        until(&mut p, 0x46, 2, 1500)?;
        p.advance(0, 1)?;
        let expected = phrase(&model, text);
        let len = usize::from(p.0.ram[0x47]);
        if p.0.ram[0x500..0x500 + len] != expected
            || !muted(&p)
            || p.0.nametable[0xc5..0xce] != *b"DELIVERED"
        {
            return Err("harbor delivery or phone stream differs".into());
        }
        let mut audio = Vec::new();
        let mut audible = false;
        for &(f, reg, val) in p.0.apu_writes.iter().filter(|(f, _, _)| *f >= start) {
            audio.extend((f - start).to_le_bytes());
            audio.extend(reg.to_le_bytes());
            audio.push(val);
            audible |= reg == 0x4015 && val != 0;
        }
        if !audible {
            return Err("game delivered an inaudible call".into());
        }
        gallery.push((
            if i == 0 {
                "harbor-signal.png"
            } else {
                "fog-horn.png"
            },
            p.pixels(),
        ));
        cases.push(json!({"text":text,"phones_and_boundaries":expected,"frames":p.frame()-start,"apu_sha256":sha256_hex(&audio),"screen_sha256":sha256_hex(&p.pixels())}));
    }
    save_gallery(&gallery, dest, dict)?;
    report["cases"] = json!(cases);
    println!("{report}");
    Ok(())
}
