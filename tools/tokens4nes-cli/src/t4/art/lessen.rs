//! `--reduce`: from any picture to one that fits, with the least visible
//! change. Works out colours and tiles, and leaves the checking to `fit`.

use super::color::{Rgb, parts, rgb};
use super::fit::{self, Background, CLEAR, Decided, Picture, Tile, Trouble};
use super::plan::{Plan, Source, TABLE};
use super::reduce::{self, Backdrop, Counts, Edges, Grid, Search, Square};
use super::sprite::{self, Sheet, Sprites};
use std::collections::{BTreeMap, BTreeSet};

/// More colours than this, and it is a painting or a photo. Mixing two colours
/// helps those, and spoils drawings made of single pixels.
const PAINTING: usize = 64;
/// Groups of colours that palettes are chosen by.
const GROUPS: usize = 250;
/// How much a border between two palettes counts, in pixels.
const SEAM: u64 = 200;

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
    // Paintings have thousands of colours. Similar ones may share a choice, as
    // few as it takes to answer at once.
    let fine = |bits: [u32; 3]| move |[r, g, b]: Rgb| [r >> bits[0], g >> bits[1], b >> bits[2]];
    let many = |bits: [u32; 3]| {
        let all: BTreeSet<Rgb> = source.used.keys().map(|&rgb| fine(bits)(rgb)).collect();
        all.len() > GROUPS
    };
    let steps = [[0; 3], [3, 3, 3], [4, 3, 4], [4; 3], [5, 4, 5]];
    let bits = steps
        .into_iter()
        .find(|&bits| !many(bits))
        .unwrap_or([5; 3]);
    let key = fine(if painting { bits } else { [0; 3] });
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

/// Count the colours of some pixels. Each pixel counts as often as `weights`
/// says.
fn count(
    pixels: impl Iterator<Item = usize>,
    wanted: &Wanted,
    source: &Source,
    weights: &[u32],
) -> Counts {
    let mut counts: BTreeMap<usize, u32> = BTreeMap::new();
    for pixel in pixels.filter(|&pixel| source.codes[pixel].is_some()) {
        *counts.entry(wanted.of_pixel[pixel]).or_insert(0) += weights[pixel];
    }
    counts.into_iter().collect()
}

/// An ordinary pixel, and one at the sharpest edge of a painting and of a
/// drawing. In a painting, one star must not cost the whole sky its colour.
const PLAIN: u32 = 4;
const SHARP: [u32; 2] = [8, 12];

/// Letters, outlines and small lights are few pixels, and what people look at.
/// So a pixel counts more the more it differs from the ones beside it.
fn weights(source: &Source, wanted: &Wanted) -> Vec<u32> {
    let (width, height) = (source.width, source.height);
    let sharp = SHARP[usize::from(!is_painting(source))];
    let light: Vec<i32> = wanted.rgb.iter().map(|&rgb| parts(rgb)[0] / 16).collect();
    let weight = |(x, y): (usize, usize)| {
        let at = y * width + x;
        let beside = [
            (x > 0).then(|| at - 1),
            (x + 1 < width).then(|| at + 1),
            (y > 0).then(|| at - width),
            (y + 1 < height).then(|| at + width),
        ];
        let steps = beside
            .iter()
            .flatten()
            .map(|&other| (light[at] - light[other]).unsigned_abs());
        PLAIN + (steps.max().unwrap_or(0) / 6).min(sharp - PLAIN)
    };
    (0..width * height)
        .map(|i| weight((i % width, i / width)))
        .collect()
}

/// In a drawing of few colours each one means something, so a small one counts
/// for more than its pixels.
fn level(counts: &mut Counts) {
    for (_, count) in counts {
        let root = (*count * 1024).isqrt();
        *count = (root * 1024).isqrt();
    }
}

/// The outer four rows and columns of each 16 by 16 square.
fn edges(corners: &[(usize, usize)], wanted: &Wanted, source: &Source) -> Vec<Edges> {
    let flat = vec![1; source.codes.len()];
    let strip = |left: usize, top: usize, across: usize, down: usize| -> Counts {
        let rows = top..(top + down).min(source.height);
        let pixels = rows.flat_map(|y| {
            (left..(left + across).min(source.width)).map(move |x| y * source.width + x)
        });
        count(pixels, wanted, source, &flat)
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
    let painting = is_painting(source);
    let weights = weights(source, &wanted);
    let corners: Vec<(usize, usize)> = (0..height)
        .step_by(16)
        .flat_map(|y| (0..width).step_by(16).map(move |x| (x, y)))
        .collect();
    let squares: Vec<Counts> = corners
        .iter()
        .map(|&(x, y)| {
            let rows = y..(y + 16).min(height);
            let pixels = rows.flat_map(|y| (x..(x + 16).min(width)).map(move |x| y * width + x));
            let mut counts = count(pixels, &wanted, source, &weights);
            if !painting {
                level(&mut counts);
            }
            counts
        })
        .collect();
    let edges = edges(&corners, &wanted, source);
    let found = reduce::palettes(&Search {
        colors: &wanted.colors,
        squares: &squares,
        backdrop: plan.backdrop.map_or(Backdrop::Free, Backdrop::Fixed),
        fixed: plan.palettes,
        mix,
        grid: Some(Grid {
            edges: &edges,
            wide: width.div_ceil(16),
            seam: SEAM,
        }),
    });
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
                    // Mixed dots would fray the edge of a letter.
                    Some(_) => {
                        let mix = mix && weights[pixel] < SHARP[0];
                        reduce::pixel(wanted.rgb[pixel], at, look, 0, mix)
                    }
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
    let weights = weights(source, &wanted);
    let squares: Vec<Counts> = pieces
        .iter()
        .map(|piece| {
            let pixels = piece.iter().map(|(x, y)| y * width + x);
            count(pixels, &wanted, source, &weights)
        })
        .collect();
    let found = reduce::palettes(&Search {
        colors: &wanted.colors,
        squares: &squares,
        backdrop: Backdrop::Clear,
        fixed: plan.palettes,
        mix,
        grid: None,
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
    plan.palettes = std::array::from_fn(|i| {
        let used = found.squares.contains(&(i as u8)) || plan.palettes[i].is_some();
        used.then_some(found.palettes[i])
    });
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
