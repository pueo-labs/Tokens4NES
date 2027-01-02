//! Writing what the cartridge needs, and reading it back. The preview is made
//! from the written bytes alone, so it shows what the console will show.

use super::super::run::stale;
use super::super::shelf::png::{Color, Image, Pixels};
use super::color::{self, codes_text};
use super::fit::{Background, CLEAR};
use super::plan::{Plan, SCREEN};
use super::sprite::{Piece, Sprites};
use crate::scene_composer::{
    encode_pixels, format_ca65_bytes, pack_attributes_from_grid, reconstruct_rgb24,
};
use std::fmt::Write;

/// Files for the game, by name, and the picture they make.
pub struct Written {
    pub files: Vec<(String, Vec<u8>)>,
    pub rebuilt: Image,
}

fn heading(plan: &Plan, what: &str) -> String {
    let stamp = plan.stamp.as_deref().map(stale::stamp_line);
    format!(
        "; {}: {what}\n; Made from {} by cargo t4 art. Change the picture, not this file.\n{}\n",
        plan.name,
        plan.file,
        stamp.unwrap_or_default()
    )
}

/// `kite-loop` is `kite_loop` in assembly.
pub fn label(name: &str) -> String {
    name.replace('-', "_")
}

fn palette_bytes(backdrop: u8, palettes: &[[u8; 3]; 4]) -> [u8; 16] {
    std::array::from_fn(|i| match i % 4 {
        0 => backdrop,
        own => palettes[i / 4][own - 1],
    })
}

pub fn background(plan: &Plan, codes: &[u8], fitted: &Background) -> Result<Written, String> {
    let (across, down) = fitted.size;
    let chr: Vec<u8> = fitted.tiles.iter().flat_map(encode_pixels).collect();
    let palette = palette_bytes(fitted.backdrop, &fitted.palettes);
    let mut grid = [[0u8; 16]; 15];
    let wide = across.div_ceil(2);
    for (block, &own) in fitted.blocks.iter().enumerate() {
        grid[block / wide][block % wide] = own;
    }
    let attributes = pack_attributes_from_grid(&grid);
    let mut screen = [fitted.empty; 960];
    for (row, tiles) in fitted.map.chunks_exact(across).enumerate() {
        screen[row * 32..][..across].copy_from_slice(tiles);
    }

    let name = label(&plan.name);
    let upper = name.to_uppercase();
    let what = format!("a background of {across} by {down} tiles");
    let mut text = heading(plan, &what);
    for (constant, value) in [
        ("TILE_BASE", fitted.base),
        ("TILE_COUNT", fitted.tiles.len()),
        ("WIDTH", across),
        ("HEIGHT", down),
    ] {
        let _ = writeln!(text, "{upper}_{constant} = {value}");
    }
    let _ = writeln!(text, "\n; 16 bytes for $3F00: {}", codes_text(&palette));
    text += &format_ca65_bytes(&format!("{name}_palette"), &palette);
    let _ = writeln!(
        text,
        "\n; 16 bytes a tile, for the picture table from tile {} on",
        fitted.base
    );
    text += &format_ca65_bytes(&format!("{name}_tiles"), &chr);
    text += "\n; tile numbers, row by row from the top left\n";
    text += &format_ca65_bytes(&format!("{name}_map"), &fitted.map);
    text += "\n; 64 bytes for $23C0: which palette each 16 by 16 block has\n";
    text += &format_ca65_bytes(&format!("{name}_colors"), &attributes);

    // From here on, only the bytes count.
    let base = fitted.base as u8;
    let shown = reconstruct_rgb24(base, &chr, &screen, &attributes, &palette)?;
    let (width, height) = (across * 8, down * 8);
    let mut pixels: Vec<Color> = Vec::with_capacity(width * height);
    for y in 0..height {
        let row = &shown[y * SCREEN.0 * 3..][..width * 3];
        pixels.extend(row.as_chunks().0.iter().map(|&[r, g, b]| [r, g, b, 255]));
    }
    let wanted = codes
        .iter()
        .map(|&code| color::color(if code == CLEAR { fitted.backdrop } else { code }));
    compare(&pixels, wanted, width)?;
    for pin in &plan.pins {
        if usize::from(screen[pin.y / 8 * 32 + pin.x / 8]) != pin.slot {
            return Err(format!("the pinned tile at {},{} moved", pin.x, pin.y));
        }
    }
    let whole_screen = [screen.as_slice(), &attributes].concat();
    Ok(Written {
        files: vec![
            (format!("{}.inc", plan.name), text.into_bytes()),
            ("tiles.chr".into(), chr),
            ("screen.nam".into(), whole_screen),
            ("palette.pal".into(), palette.to_vec()),
        ],
        rebuilt: Image {
            width,
            height,
            pixels: Pixels::Direct(pixels),
        },
    })
}

/// The attribute byte of a sprite.
fn attributes(piece: &Piece) -> u8 {
    piece.palette | u8::from(piece.across) << 6 | u8::from(piece.down) << 7
}

pub fn sprites(
    plan: &Plan,
    codes: &[u8],
    (width, height): (usize, usize),
    frame: (usize, usize),
    fitted: &Sprites,
) -> Result<Written, String> {
    let chr: Vec<u8> = fitted.tiles.iter().flat_map(encode_pixels).collect();
    let palette = palette_bytes(color::BLACK, &fitted.palettes);
    let rows = if fitted.tall { 16 } else { 8 };
    let name = label(&plan.name);
    let upper = name.to_uppercase();
    let what = format!(
        "{} frames of {} by {} pixels",
        fitted.frames.len(),
        frame.0,
        frame.1
    );
    let mut text = heading(plan, &what);
    for (constant, value) in [
        ("TILE_BASE", fitted.base),
        ("TILE_COUNT", fitted.tiles.len()),
        ("FRAMES", fitted.frames.len()),
        ("SPRITE_HEIGHT", rows),
        ("HITS", plan.hits.len()),
    ] {
        let _ = writeln!(text, "{upper}_{constant} = {value}");
    }
    if fitted.tall {
        let _ = writeln!(
            text,
            "{upper}_TABLE = ${0:04X}\n; A tall sprite names its table with the lowest bit of its tile number: even is\n; $0000 and odd is $1000. These say ${0:04X}, so copy the tiles there. For the\n; other table, write under the art line: table ${1:04X}",
            plan.table * 0x1000,
            (1 - plan.table) * 0x1000
        );
    }
    let mine: Vec<String> = (0..4)
        .filter(|&i| fitted.used[i])
        .map(|i| {
            format!(
                "4 from {name}_palette + {} to $3F{:02X}",
                i * 4,
                0x10 + i * 4
            )
        })
        .collect();
    let _ = writeln!(
        text,
        "\n; 16 bytes for $3F10: {}\n; This picture uses {}. Copy only\n; those if other sprites have palettes too. Write them before the background's\n; palette. The first byte is the backdrop of both, and the one written last counts.",
        codes_text(&palette),
        mine.join(" and ")
    );
    text += &format_ca65_bytes(&format!("{name}_palette"), &palette);
    let _ = writeln!(
        text,
        "\n; 16 bytes a tile, for the sprites' table from tile {} on{}",
        fitted.base,
        if fitted.tall {
            format!(", which is {upper}_TABLE + {upper}_TILE_BASE * 16")
        } else {
            String::new()
        }
    );
    text += &format_ca65_bytes(&format!("{name}_tiles"), &chr);
    let names: Vec<String> = (0..fitted.frames.len())
        .map(|i| format!("{name}_frame{i}"))
        .collect();
    text += "\n; where each frame starts, low and high bytes\n";
    for (half, sign) in [("lo", '<'), ("hi", '>')] {
        let _ = writeln!(text, "{name}_frames_{half}:");
        for some in names.chunks(4) {
            let some: Vec<String> = some.iter().map(|name| format!("{sign}{name}")).collect();
            let _ = writeln!(text, "    .byte {}", some.join(","));
        }
    }
    if !plan.ticks.is_empty() {
        text += "\n; how many pictures each frame stays\n";
        let ticks: Vec<u8> = (0..fitted.frames.len())
            .map(|i| plan.ticks.get(&i).copied().unwrap_or(8))
            .collect();
        text += &format_ca65_bytes(&format!("{name}_ticks"), &ticks);
    }
    if !plan.hits.is_empty() {
        text += "\n; what can be hit: left, top, width and height\n";
        text += &format_ca65_bytes(&format!("{name}_hits"), plan.hits.as_flattened());
    }
    text += "\n; each frame: how many sprites, then down, tile, attributes and right for each.\n; Sprites show one line lower than the number in the sprite memory.\n";
    let mut layouts = Vec::new();
    for (name, pieces) in names.iter().zip(&fitted.frames) {
        let mut layout = vec![pieces.len() as u8];
        for piece in pieces {
            layout.extend([piece.y as u8, piece.tile, attributes(piece), piece.x as u8]);
        }
        text += &format_ca65_bytes(name, &layout);
        layouts.push(layout);
    }

    // From here on, only the bytes count.
    let tiles: Vec<[u8; 64]> = chr.as_chunks().0.iter().map(decode).collect();
    let mut shown = vec![[0u8; 4]; width * height];
    for (number, layout) in layouts.iter().enumerate() {
        let columns = width / frame.0;
        let corner = (number % columns * frame.0, number / columns * frame.1);
        for &[y, tile, attributes, x] in layout[1..].as_chunks().0 {
            let piece = Piece {
                x: x.into(),
                y: y.into(),
                tile,
                palette: attributes & 3,
                across: attributes & 0x40 != 0,
                down: attributes & 0x80 != 0,
            };
            let pixels = super::sprite::shown(&tiles, &piece, fitted.base, fitted.tall)
                .ok_or("a frame names a tile that is not there")?;
            for (i, &index) in pixels.iter().enumerate().filter(|(_, index)| **index != 0) {
                let (px, py) = (corner.0 + piece.x + i % 8, corner.1 + piece.y + i / 8);
                if px >= width || py >= height {
                    return Err("a sprite reaches out of the picture".into());
                }
                let code = palette[usize::from(piece.palette * 4 + index)];
                shown[py * width + px] = color::color(code);
            }
        }
    }
    let wanted = codes.iter().map(|&code| {
        if code == CLEAR {
            [0; 4]
        } else {
            color::color(code)
        }
    });
    compare(&shown, wanted, width)?;
    Ok(Written {
        files: vec![
            (format!("{}.inc", plan.name), text.into_bytes()),
            ("tiles.chr".into(), chr),
            ("palette.pal".into(), palette.to_vec()),
        ],
        rebuilt: Image {
            width,
            height,
            pixels: Pixels::Direct(shown),
        },
    })
}

/// Read a tile back from its 16 bytes.
fn decode(bytes: &[u8; 16]) -> [u8; 64] {
    std::array::from_fn(|i| {
        let bit = 7 - i % 8;
        (bytes[i / 8] >> bit & 1) | (bytes[i / 8 + 8] >> bit & 1) << 1
    })
}

fn compare(
    shown: &[Color],
    wanted: impl Iterator<Item = Color>,
    width: usize,
) -> Result<(), String> {
    match shown.iter().zip(wanted).position(|(a, b)| *a != b) {
        None => Ok(()),
        Some(at) => Err(format!(
            "the converted bytes show another colour at {},{} than they should",
            at % width,
            at / width
        )),
    }
}

/// The same picture with every pixel `times` as large. Clear becomes grey, so
/// that dark outlines stay visible.
pub fn enlarge(image: &Image, times: usize) -> Image {
    let colors = image.colors();
    let mut out = Vec::with_capacity(colors.len() * times * times);
    for row in colors.chunks_exact(image.width) {
        let wide: Vec<Color> = row
            .iter()
            .flat_map(|&c| {
                std::iter::repeat_n(if c[3] == 0 { [110, 110, 120, 255] } else { c }, times)
            })
            .collect();
        (0..times).for_each(|_| out.extend_from_slice(&wide));
    }
    Image {
        width: image.width * times,
        height: image.height * times,
        pixels: Pixels::Direct(out),
    }
}
