use super::{NesState, RunConfig, write_png_rgb24};
use crate::{imagine, nes2::sha256_hex};
use serde_json::json;
use std::{fs, path::Path};

pub(super) fn step(n: &mut NesState, mask: u8, frames: u32) -> Result<(), String> {
    n.pad_state = mask;
    let end = n.frame_count + frames;
    while n.frame_count < end && !n.done {
        n.step_cpu();
    }
    if let Some(e) = &n.fail_msg {
        return Err(e.clone());
    }
    if n.done {
        return Err("Imagine cartridge stopped".into());
    }
    Ok(())
}
pub(super) fn tap(n: &mut NesState, button: u8) -> Result<(), String> {
    step(n, button, 2)?;
    step(n, 0, 3)
}
pub(super) fn type_text(n: &mut NesState, text: &str) -> Result<(), String> {
    let keys = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 !?.";
    let (mut x, mut y) = (0usize, 0usize);
    for c in text.bytes() {
        let k = keys
            .iter()
            .position(|&v| v == c)
            .ok_or("unavailable keyboard character")?;
        let (nx, ny) = (k % 8, k / 8);
        while x != nx {
            let right = (nx + 8 - x) % 8 <= 4;
            tap(n, if right { 1 } else { 2 })?;
            x = (x + if right { 1 } else { 7 }) % 8;
        }
        while y != ny {
            let down = (ny + 5 - y) % 5 <= 2;
            tap(n, if down { 4 } else { 8 })?;
            y = (y + if down { 1 } else { 4 }) % 5;
        }
        tap(n, 128)?;
    }
    if &n.nametable[0x103..0x103 + text.len()] != text.as_bytes() {
        return Err(format!("editor did not show {text}"));
    }
    Ok(())
}
pub(super) fn check_picture(n: &NesState, img: &imagine::learn::Picture) -> Result<(), String> {
    let pixels = &img.pixels;
    if usize::from(n.ram[0x3f]) != img.first
        || img.second.is_some_and(|h| usize::from(n.ram[0x2c]) != h)
    {
        return Err("cartridge chose another ink".into());
    }
    // Physical PPU palette bytes are independent of the CPU's selected ink.
    const INKS: [[u8; 16]; 4] = [
        [15, 6, 22, 54, 15, 7, 22, 38, 15, 6, 38, 55, 15, 22, 39, 48],
        [15, 7, 23, 39, 15, 8, 24, 40, 15, 7, 39, 56, 15, 23, 40, 48],
        [15, 9, 25, 41, 15, 10, 26, 42, 15, 9, 41, 57, 15, 25, 42, 48],
        [15, 1, 17, 33, 15, 2, 18, 34, 15, 12, 44, 49, 15, 17, 33, 48],
    ];
    for index in 0..16 {
        let color = match (index >= 8, img.second) {
            (true, Some(second)) => INKS[second][index - 8],
            _ => INKS[img.first][index],
        };
        if n.palette[index] != color {
            return Err(format!("wrong PPU ink at {index}"));
        }
    }
    for y in 0..16 {
        for x in 0..16 {
            let i = y * 64 + x * 2;
            let want = pixels[i] | pixels[i + 1] << 2 | pixels[i + 32] << 4 | pixels[i + 33] << 6;
            let got = n.nametable[0x108 + y * 32 + x];
            if got != want {
                return Err(format!("visible picture tile {x},{y}: {got} != {want}"));
            }
        }
    }
    for y in 0..8 {
        for x in 0..8 {
            let amount: u16 = (0..4)
                .flat_map(|dy| {
                    (0..4).map(move |dx| u16::from(pixels[(4 * y + dy) * 32 + 4 * x + dx]))
                })
                .sum();
            let pal = u8::from(amount >= 8) + u8::from(amount >= 17) + u8::from(amount >= 31);
            let attr = n.nametable[0x3d2 + (y / 2) * 8 + x / 2];
            if (attr >> (2 * (x % 2) + 4 * (y % 2))) & 3 != img.palette(x * 4, y * 4, pal) {
                return Err("displayed quadrant color differs from reference".into());
            }
        }
    }
    // Check both actual bitplanes for every atlas tile. This detects a wrong
    // upload even when all output tile indices agree.
    for t in 0..256 {
        for plane in 0..2 {
            for y in 0..8 {
                let shift = plane + if y >= 4 { 4 } else { 0 };
                let want = if (t >> shift) & 1 != 0 { 0xf0 } else { 0 }
                    | if (t >> (shift + 2)) & 1 != 0 { 15 } else { 0 };
                if usize::from(n.chr_mem[4096 + t * 16 + plane * 8 + y]) != want {
                    return Err("2bpp expansion atlas differs".into());
                }
            }
        }
    }
    Ok(())
}
pub(super) fn wait(n: &mut NesState) -> Result<(), String> {
    let start = n.frame_count;
    while n.ram[0x10] != 2 || n.ppuctrl & 0x10 == 0 {
        step(n, 0, 1)?;
        if n.frame_count - start > 350 {
            return Err("picture did not appear".into());
        }
    }
    step(n, 0, 1)
}
pub fn verify(root: &Path, model: &Path, dest: Option<&Path>) -> Result<(), String> {
    let bytes = imagine::load(model)?;
    let rom = imagine::bounded_file(&root.join("build/imagine_sxrom.nes"), 16 + 512 * 1024)?;
    crate::nes2::verify_sxrom_bytes("imagine", &rom)?;
    if rom.get(16..16 + bytes.len()) != Some(bytes.as_slice()) {
        return Err("ROM and selected Imagine model differ".into());
    }
    if let Some(d) = dest {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let staged = dest
        .map(crate::run_directory::RunDirectory::create)
        .transpose()?;
    let mut cases = Vec::new();
    let mut remix_distance = 0;
    let mut pair_pixels = None;
    for prompt in include_str!("../../../../test/imagine/panel.txt").lines() {
        let mut n = NesState::from_bytes(&rom, RunConfig::default())?;
        step(&mut n, 0, 40)?;
        type_text(&mut n, prompt)?;
        if prompt.len() == 24 {
            // The next key press must preserve the full visible draft.
            tap(&mut n, 128)?;
            if &n.nametable[0x103..0x11b] != prompt.as_bytes() {
                return Err("full draft changed on a 25th key press".into());
            }
        }
        let start = n.frame_count;
        tap(&mut n, 16)?;
        wait(&mut n)?;
        let mut painting = imagine::learn::picture(&bytes, prompt, 0);
        let pixels = painting.pixels;
        if prompt == "SUN AND MOON" {
            pair_pixels = Some(pixels);
        }
        if prompt == "SUN BESIDE MOON" && pair_pixels != Some(pixels) {
            return Err("equivalent spatial captions changed generated pixels".into());
        }
        let hue = painting.first;
        check_picture(&n, &painting)?;
        let image = n.render_rgb24();
        if let Some(d) = staged.as_ref().map(|run| &run.0) {
            write_png_rgb24(
                &d.join(format!(
                    "{}.png",
                    prompt.replace(' ', "-").to_ascii_lowercase()
                )),
                &image,
            )?;
        }
        cases.push(json!({"prompt":prompt,"seed":0,"frames":n.frame_count-start,"hue":hue,"pixels_sha256":sha256_hex(&pixels),"rgb_sha256":sha256_hex(&image)}));
        if prompt == "CAT" {
            painting.pixels[21] ^= 1;
            if !check_picture(&n, &painting).is_err_and(|e| e.starts_with("visible picture tile")) {
                return Err("bad picture accepted".into());
            }
            tap(&mut n, 16)?;
            wait(&mut n)?;
            if n.render_rgb24() != image {
                return Err("repeat seed picture changed".into());
            }
            tap(&mut n, 128)?;
            wait(&mut n)?;
            let remix = imagine::learn::picture(&bytes, prompt, 1);
            let next = remix.pixels;
            check_picture(&n, &remix)?;
            remix_distance = next.iter().zip(pixels).filter(|(a, b)| **a != *b).count();
            if remix_distance == 0 {
                return Err("style seed failed to vary pixels".into());
            }
            tap(&mut n, 64)?;
            tap(&mut n, 16)?;
            tap(&mut n, 64)?;
            if n.ram[0x10] != 0 || &n.nametable[0x103..0x106] != b"CAT" {
                return Err("cancel lost caption".into());
            }
            if let Some(d) = staged.as_ref().map(|run| &run.0) {
                write_png_rgb24(&d.join("keyboard.png"), &n.render_rgb24())?;
            }
        }
    }
    if let (Some(staged), Some(dest)) = (&staged, dest) {
        let files = fs::read_dir(&staged.0)
            .map_err(|e| e.to_string())?
            .map(|entry| entry.map(|e| (e.path(), dest.join(e.file_name()))))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let pairs = files
            .iter()
            .map(|(a, b)| (a.as_path(), b.as_path()))
            .collect::<Vec<_>>();
        crate::run_directory::publish(&pairs, true, Some(model))?;
    }
    println!(
        "{}",
        json!({"schema":1,"rom_sha256":sha256_hex(&rom),"model_sha256":sha256_hex(&bytes),"width":32,"height":32,"cat_remix_changed_pixels":remix_distance,"cases":cases})
    );
    Ok(())
}

pub(crate) fn transfer_frame(
    rom: &[u8], prompt: &str, expected: &imagine::learn::Picture,
) -> Result<Vec<u8>, String> {
    let mut n = NesState::from_bytes(rom, RunConfig::default())?;
    step(&mut n, 0, 40)?;
    type_text(&mut n, prompt)?;
    tap(&mut n, 16)?;
    wait(&mut n)?;
    check_picture(&n, expected)?;
    super::png_rgb24::<1>(&n.render_rgb24())
}
