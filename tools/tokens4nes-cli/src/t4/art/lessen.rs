//! `--reduce`: from any picture to one that fits, with the least visible
//! change. Works out colours and tiles, and leaves the checking to `fit`.

use super::color::{Rgb, rgb};
use super::fit::{self, Background, CLEAR, Decided, Picture, Tile, Trouble};
use super::plan::{Plan, Source, TABLE};
use super::reduce::{self, Backdrop, Counts, Edges, Search, Square};
use super::sprite::{self, Sheet, Sprites};
use std::collections::{BTreeMap, BTreeSet};

/// More colours than this, and it is a painting or a photo. Mixing two colours
/// helps those, and spoils drawings made of single pixels.
const PAINTING: usize = 64;

pub fn is_painting(source: &Source) -> bool {
    source.used.len() > PAINTING
}

pub fn mixes(plan: &Plan, source: &Source) -> bool {
    plan.dither.unwrap_or_else(|| is_painting(source))
}

/// The colours to look for, and which one each pixel has.
struct Wanted {
    colors: Vec<Rgb>,
    of_pixel: Vec<usize>,
    /// What each pixel should look like.
    rgb: Vec<Rgb>,
}

fn wanted(source: &Source) -> Wanted {
    let painting = is_painting(source);
    let rgb: Vec<Rgb> = source
        .rgb
        .iter()
        .zip(&source.codes)
        .map(|(&own, code)| match code {
            // A drawing means the NES colours it names.
            Some(code) if !painting => rgb(*code),
            _ => own,
        })
        .collect();
    // Paintings have thousands of colours. Similar ones may share a choice.
    let key = |[r, g, b]: Rgb| {
        if painting {
            [r >> 4, g >> 4, b >> 4]
        } else {
            [r, g, b]
        }
    };
    let mut sums: BTreeMap<Rgb, ([u64; 3], u64)> = BTreeMap::new();
    for (color, _) in rgb
        .iter()
        .zip(&source.codes)
        .filter(|(_, code)| code.is_some())
    {
        let (sum, count) = sums.entry(key(*color)).or_default();
        sum.iter_mut()
            .zip(color)
            .for_each(|(sum, c)| *sum += u64::from(*c));
        *count += 1;
    }
    let numbers: BTreeMap<Rgb, usize> = sums.keys().enumerate().map(|(i, k)| (*k, i)).collect();
    Wanted {
        colors: sums
            .values()
            .map(|(sum, count)| sum.map(|s| (s / count) as u8))
            .collect(),
        of_pixel: rgb
            .iter()
            .map(|c| numbers.get(&key(*c)).copied().unwrap_or(0))
            .collect(),
        rgb,
    }
}

fn count(pixels: impl Iterator<Item = usize>, wanted: &Wanted, source: &Source) -> Counts {
    let mut counts: BTreeMap<usize, u32> = BTreeMap::new();
    for pixel in pixels.filter(|&pixel| source.codes[pixel].is_some()) {
        *counts.entry(wanted.of_pixel[pixel]).or_insert(0) += 1;
    }
    counts.into_iter().collect()
}

/// The outer four rows and columns of each 16 by 16 square.
fn edges(corners: &[(usize, usize)], wanted: &Wanted, source: &Source) -> Vec<Edges> {
    let strip = |left: usize, top: usize, across: usize, down: usize| -> Counts {
        let rows = top..(top + down).min(source.height);
        let pixels = rows.flat_map(|y| {
            (left..(left + across).min(source.width)).map(move |x| y * source.width + x)
        });
        count(pixels, wanted, source)
    };
    let sides = |&(x, y): &(usize, usize)| {
        [
            strip(x, y, 4, 16),
            strip(x + 12, y, 4, 16),
            strip(x, y, 16, 4),
            strip(x, y + 12, 16, 4),
        ]
    };
    corners.iter().map(sides).collect()
}

pub fn background(plan: &Plan, source: &Source) -> Result<(Vec<u8>, Background), Vec<Trouble>> {
    let (width, height) = (source.width, source.height);
    let wanted = wanted(source);
    let mix = mixes(plan, source);
    let corners: Vec<(usize, usize)> = (0..height)
        .step_by(16)
        .flat_map(|y| (0..width).step_by(16).map(move |x| (x, y)))
        .collect();
    let squares: Vec<Counts> = corners
        .iter()
        .map(|&(x, y)| {
            let rows = y..(y + 16).min(height);
            let pixels = rows.flat_map(|y| (x..(x + 16).min(width)).map(move |x| y * width + x));
            count(pixels, &wanted, source)
        })
        .collect();
    let search = Search {
        colors: &wanted.colors,
        squares: &squares,
        backdrop: plan.backdrop.map_or(Backdrop::Free, Backdrop::Fixed),
        fixed: plan.palettes,
        mix,
    };
    let mut found = reduce::palettes(&search);
    if is_painting(source) {
        let edges = edges(&corners, &wanted, source);
        reduce::smooth(&search, &mut found, &edges, width.div_ceil(16));
    }
    let backdrop = found.backdrop.unwrap_or(super::color::BLACK);
    let looks = fit::looks(backdrop, &found.palettes);

    let across = width / 8;
    let wide = width.div_ceil(16);
    let palette_of = |cell: usize| found.squares[cell / across / 2 * wide + cell % across / 2];
    let pixel_of = |cell: usize, i: usize| (cell % across * 8 + i % 8, cell / across * 8 + i / 8);
    let mut cells: Vec<Tile> = (0..across * (height / 8))
        .map(|cell| {
            let look = &looks[usize::from(palette_of(cell))];
            std::array::from_fn(|i| {
                let at = pixel_of(cell, i);
                let pixel = at.1 * width + at.0;
                match source.codes[pixel] {
                    None => 0,
                    Some(_) => reduce::pixel(wanted.rgb[pixel], at, look, 0, mix),
                }
            })
        })
        .collect();

    // Pinned tiles are the game's own. The rest share what is left.
    let pinned: BTreeSet<usize> = plan
        .pins
        .iter()
        .map(|pin| pin.y / 8 * across + pin.x / 8)
        .collect();
    let slots: BTreeSet<usize> = plan.pins.iter().map(|pin| pin.slot).collect();
    let small = usize::from((width, height) != super::plan::SCREEN);
    let limit = (TABLE - plan.reserve)
        .saturating_sub(slots.len() + small)
        .max(1);
    let free: Vec<usize> = (0..cells.len())
        .filter(|cell| !pinned.contains(cell))
        .collect();
    let shared: Vec<Square> = free
        .iter()
        .map(|&cell| Square {
            tile: cells[cell],
            palette: palette_of(cell),
        })
        .collect();
    for (&cell, tile) in free.iter().zip(reduce::merge(&shared, &looks, limit, mix)) {
        cells[cell] = tile;
    }

    let mut codes = vec![CLEAR; width * height];
    for (cell, tile) in cells.iter().enumerate() {
        for (i, &index) in tile.iter().enumerate() {
            let (x, y) = pixel_of(cell, i);
            codes[y * width + x] = looks[usize::from(palette_of(cell))][usize::from(index)];
        }
    }
    let decided = Decided {
        backdrop,
        palettes: found.palettes,
        blocks: found.squares.clone(),
        cells,
    };
    let picture = Picture {
        width,
        height,
        codes: &codes,
    };
    let fitted = fit::background(plan, &picture, Some(&decided))?;
    Ok((codes, fitted))
}

pub fn sprites(
    plan: &Plan,
    source: &Source,
    frame: (usize, usize),
    tall: bool,
) -> Result<(Vec<u8>, Sprites), Vec<Trouble>> {
    let (width, height) = (source.width, source.height);
    let wanted = wanted(source);
    let mix = mixes(plan, source);
    let mut codes: Vec<u8> = source
        .codes
        .iter()
        .map(|code| code.unwrap_or(CLEAR))
        .collect();
    let high = if tall { 16 } else { 8 };
    let pixels_of = |(frame_x, frame_y): (usize, usize), (x, y): (usize, usize)| {
        let rows = y..(y + high).min(frame.1);
        let columns = x..(x + 8).min(frame.0);
        rows.flat_map(move |y| columns.clone().map(move |x| (frame_x + x, frame_y + y)))
    };
    // Where the pieces are depends on what is clear, and that does not change.
    let sheet = Sheet {
        picture: Picture {
            width,
            height,
            codes: &codes,
        },
        frame,
        tall,
    };
    let pieces: Vec<Vec<(usize, usize)>> = sheet
        .pieces()
        .into_iter()
        .flat_map(|(corner, pieces)| {
            pieces
                .into_iter()
                .map(move |at| pixels_of(corner, at).collect())
                .collect::<Vec<_>>()
        })
        .collect();
    let squares: Vec<Counts> = pieces
        .iter()
        .map(|piece| count(piece.iter().map(|(x, y)| y * width + x), &wanted, source))
        .collect();
    let found = reduce::palettes(&Search {
        colors: &wanted.colors,
        squares: &squares,
        backdrop: Backdrop::Clear,
        fixed: plan.palettes,
        mix,
    });
    let looks = fit::looks(super::color::BLACK, &found.palettes);
    for (piece, &palette) in pieces.iter().zip(&found.squares) {
        let look = &looks[usize::from(palette)];
        for &(x, y) in piece {
            let pixel = y * width + x;
            if codes[pixel] != CLEAR {
                let index = reduce::pixel(wanted.rgb[pixel], (x, y), look, 1, mix);
                codes[pixel] = fit::plain(look[usize::from(index)]);
            }
        }
    }
    let mut plan = plan.clone();
    plan.palettes = found.palettes.map(Some);
    let sheet = Sheet {
        picture: Picture {
            width,
            height,
            codes: &codes,
        },
        frame,
        tall,
    };
    let fitted = sprite::sprites(&plan, &sheet)?;
    Ok((codes, fitted))
}
