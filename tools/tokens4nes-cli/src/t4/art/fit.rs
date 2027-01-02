//! Exact fitting: every pixel keeps its colour, or we say which place breaks
//! which limit. Backgrounds here. Palettes are shared with sprites.

use super::super::run::game::advice;
use super::super::shelf::report::{Evidence, Finding, Fix, Level};
use super::color::{self, code_text, codes_text, distance, rgb, rgb_text};
use super::plan::{Change, Pin, Plan, TABLE};
use super::reduce;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

/// Stands for a clear pixel, which shows the backdrop.
pub const CLEAR: u8 = 0xff;
/// Findings of one kind that are spelled out.
const MOST: usize = 8;
/// Steps the palette search may take before it gives up.
const PATIENCE: u32 = 200_000;

/// A tile as four-colour numbers, row by row.
pub type Tile = [u8; 64];

/// A set of NES colours, one bit each.
pub type Set = u64;

/// Something that breaks a limit, with the change that would mend it.
#[derive(Clone, Debug)]
pub struct Trouble {
    /// What `--apply` calls it.
    pub name: String,
    pub finding: Finding,
    pub changes: Vec<Change>,
}

/// A picture that fits.
#[derive(Clone, Debug)]
pub struct Background {
    /// Width and height in tiles.
    pub size: (usize, usize),
    pub backdrop: u8,
    /// Colours 1 to 3 of each palette. Unused ones are black.
    pub palettes: [[u8; 3]; 4],
    pub used: [bool; 4],
    /// Palette of each 16 by 16 block, row by row.
    pub blocks: Vec<u8>,
    /// Tile number of each 8 by 8 square, row by row.
    pub map: Vec<u8>,
    /// The tiles from number `base` on. Slots nobody uses are empty.
    pub tiles: Vec<Tile>,
    pub base: usize,
    /// The tile number of an empty square, for the screen around a small picture.
    pub empty: u8,
    /// How many of them the picture needs.
    pub count: usize,
    /// Pairs that are mirror images of each other, with a place of each.
    pub mirrored: Vec<((usize, usize), (usize, usize))>,
}

/// What an earlier search already decided.
#[derive(Clone, Debug)]
pub struct Decided {
    pub backdrop: u8,
    pub palettes: [[u8; 3]; 4],
    pub blocks: Vec<u8>,
    /// The tile of each 8 by 8 square.
    pub cells: Vec<Tile>,
}

/// The same look has one code here, whatever the maker wrote.
pub fn plain(code: u8) -> u8 {
    static TABLE: OnceLock<[u8; 64]> = OnceLock::new();
    if code == CLEAR {
        return CLEAR;
    }
    let table = TABLE.get_or_init(|| {
        std::array::from_fn(|i| match i as u8 {
            // We never choose these greys, and a maker may.
            grey @ (0x2d | 0x3d) => grey,
            code => color::nearest(rgb(code)).0,
        })
    });
    table[usize::from(code & 0x3f)]
}

pub fn members(set: Set) -> impl Iterator<Item = u8> {
    (0..64).filter(move |code| set >> code & 1 == 1)
}

fn bit(code: u8) -> Set {
    1 << (code & 63)
}

pub fn set_of(codes: &[u8]) -> Set {
    codes.iter().fold(0, |set, &code| set | bit(code))
}

/// Put every set of colours into one of the palettes, three colours each.
/// Palettes with `fixed` colours take no others.
pub fn pack(sets: &[Set], fixed: &[Option<Set>]) -> Option<Vec<Set>> {
    let mut sets: Vec<Set> = sets.to_vec();
    sets.sort_by_key(|set| (std::cmp::Reverse(set.count_ones()), *set));
    sets.dedup();
    // A set inside a larger one needs no thought of its own.
    let whole = sets.clone();
    sets.retain(|set| {
        !whole
            .iter()
            .any(|other| other != set && other & set == *set)
    });
    sets.retain(|set| !fixed.iter().flatten().any(|palette| palette & set == *set));
    let mut palettes: Vec<Set> = fixed.iter().map(|set| set.unwrap_or(0)).collect();
    let mut patience = PATIENCE;
    place(&sets, fixed, &mut palettes, &mut patience).then_some(palettes)
}

fn place(sets: &[Set], fixed: &[Option<Set>], palettes: &mut [Set], patience: &mut u32) -> bool {
    let Some((&first, rest)) = sets.split_first() else {
        return true;
    };
    if *patience == 0 {
        return false;
    }
    *patience -= 1;
    // Fullest match first. Two palettes that hold the same are one choice.
    let mut choices: Vec<(u32, usize)> = (0..palettes.len())
        .filter(|&i| fixed[i].is_none() && (palettes[i] | first).count_ones() <= 3)
        .filter(|&i| !(0..i).any(|j| fixed[j].is_none() && palettes[j] == palettes[i]))
        .map(|i| {
            (
                (palettes[i] | first).count_ones() - palettes[i].count_ones(),
                i,
            )
        })
        .collect();
    choices.sort();
    for (_, i) in choices {
        let before = palettes[i];
        palettes[i] |= first;
        if place(rest, fixed, palettes, patience) {
            return true;
        }
        palettes[i] = before;
    }
    false
}

/// Put every set into a palette, with as many more palettes as that takes.
pub fn spread(sets: &[Set], fixed: &mut Vec<Option<Set>>) -> Vec<Set> {
    // A few more are worth a search for the best way.
    for _ in 0..4 {
        fixed.push(None);
        if let Some(found) = pack(sets, fixed) {
            return found;
        }
    }
    // With an empty palette for every set, nothing can be in the way.
    fixed.extend(sets.iter().map(|_| None));
    pack(sets, fixed).unwrap_or_default()
}

fn count_blocks(count: usize) -> String {
    format!("{count} block{}", if count == 1 { "" } else { "s" })
}

/// Three colours from dark to light, black for the empty places.
pub fn palette_of(set: Set) -> [u8; 3] {
    let mut codes: Vec<u8> = members(set).collect();
    codes.sort_by_key(|&code| (color::light(code), code));
    let mut palette = [color::BLACK; 3];
    for (place, code) in palette.iter_mut().zip(codes) {
        *place = code;
    }
    palette
}

/// A square of the picture, for messages and choices.
struct Block {
    at: (usize, usize),
    counts: BTreeMap<u8, usize>,
}

pub struct Picture<'a> {
    pub width: usize,
    pub height: usize,
    /// One plain code for each pixel, or [`CLEAR`].
    pub codes: &'a [u8],
}

impl Picture<'_> {
    fn block(&self, at: (usize, usize), side: usize) -> Block {
        let mut counts = BTreeMap::new();
        for y in at.1..(at.1 + side).min(self.height) {
            for &code in &self.codes[y * self.width..][at.0..(at.0 + side).min(self.width)] {
                if code != CLEAR {
                    *counts.entry(code).or_insert(0) += 1;
                }
            }
        }
        Block { at, counts }
    }

    fn blocks(&self) -> Vec<Block> {
        let corners = (0..self.height)
            .step_by(16)
            .flat_map(|y| (0..self.width).step_by(16).map(move |x| (x, y)));
        corners.map(|at| self.block(at, 16)).collect()
    }

    /// The pixels of one colour in a square.
    pub fn pixels(&self, at: (usize, usize), side: (usize, usize), code: u8) -> Vec<usize> {
        let rows = at.1..(at.1 + side.1).min(self.height);
        rows.flat_map(|y| (at.0..(at.0 + side.0).min(self.width)).map(move |x| y * self.width + x))
            .filter(|&pixel| self.codes[pixel] == code)
            .collect()
    }
}

/// How to get a square down to `limit` colours by the least visible changes:
/// which colour, into which, and how many pixels.
pub fn merges(
    counts: &BTreeMap<u8, usize>,
    keep: Option<u8>,
    limit: usize,
) -> Vec<(u8, u8, usize)> {
    let mut left = counts.clone();
    let mut out: Vec<(u8, u8, usize)> = Vec::new();
    let extra = |left: &BTreeMap<u8, usize>| left.keys().filter(|&&c| Some(c) != keep).count();
    while extra(&left) > limit {
        let mut best: Option<(u64, u8, u8)> = None;
        for (&from, &count) in left.iter().filter(|(from, _)| Some(**from) != keep) {
            for to in left.keys().copied().chain(keep).filter(|&to| to != from) {
                let cost = count as u64 * u64::from(distance(rgb(from), rgb(to)));
                if best.is_none_or(|known| (cost, from, to) < known) {
                    best = Some((cost, from, to));
                }
            }
        }
        let Some((_, from, to)) = best else { break };
        let count = left.remove(&from).unwrap_or(0);
        *left.entry(to).or_insert(0) += count;
        // Pixels that were already to become `from` go to `to` at once.
        for known in out.iter_mut().filter(|known| known.1 == from) {
            known.1 = to;
        }
        out.push((from, to, counts[&from]));
    }
    out
}

/// Say which pixels of a square change, where the first one is, and into what.
pub fn merge_words(
    picture: &Picture,
    at: (usize, usize),
    side: (usize, usize),
    merges: &[(u8, u8, usize)],
) -> String {
    let look = |code: u8| format!("{} {}", code_text(code), rgb_text(rgb(code)));
    let words: Vec<String> = merges
        .iter()
        .map(|&(from, to, count)| {
            let first = picture.pixels(at, side, from).first().copied().unwrap_or(0);
            let (x, y) = (first % picture.width, first / picture.width);
            let pixels = if count == 1 {
                format!("1 pixel of {}, at {x},{y},", look(from))
            } else {
                format!("{count} pixels of {}, the first at {x},{y},", look(from))
            };
            format!("{pixels} to {}", look(to))
        })
        .collect();
    format!("Change {}.", words.join(", and "))
}

/// Fit a background, or say everything that is in the way.
pub fn background(
    plan: &Plan,
    picture: &Picture,
    decided: Option<&Decided>,
) -> Result<Background, Vec<Trouble>> {
    let blocks = picture.blocks();
    let sets: Vec<Set> = blocks
        .iter()
        .map(|b| set_of(&b.counts.keys().copied().collect::<Vec<_>>()))
        .collect();
    let fixed = plan
        .palettes
        .map(|palette| palette.map(|p| set_of(&p.map(plain))));

    let (backdrop, palettes) = match decided {
        Some(decided) => (decided.backdrop, decided.palettes),
        None => {
            let backdrop = plan
                .backdrop
                .map_or_else(|| backdrop(&blocks, &sets, &fixed), plain);
            (
                backdrop,
                palettes(plan, picture, &blocks, &sets, backdrop, &fixed)?,
            )
        }
    };
    let chosen = match decided {
        Some(decided) => Chosen {
            backdrop,
            palettes,
            blocks: decided.blocks.clone(),
            cells: decided.cells.clone(),
        },
        None => choose(plan, picture, &sets, backdrop, palettes),
    };
    tiles(plan, picture, chosen)
}

/// The colour behind everything: one that lets the picture fit, or else the
/// one that leaves the fewest blocks in trouble.
fn backdrop(blocks: &[Block], sets: &[Set], fixed: &[Option<Set>; 4]) -> u8 {
    let mut popular: BTreeMap<u8, (usize, usize)> = BTreeMap::new();
    for block in blocks {
        for (&code, &count) in &block.counts {
            let entry = popular.entry(code).or_default();
            entry.0 += 1;
            entry.1 += count;
        }
    }
    let mut order: Vec<(usize, usize, u8)> = popular
        .iter()
        .map(|(&code, &(blocks, pixels))| (blocks, pixels, code))
        .collect();
    order.sort_by_key(|&(blocks, pixels, code)| (std::cmp::Reverse((blocks, pixels)), code));
    let without = |code: u8| -> Vec<Set> { sets.iter().map(|set| set & !bit(code)).collect() };
    let crowded = |code: u8| {
        without(code)
            .iter()
            .filter(|set| set.count_ones() > 3)
            .count()
    };
    let fits = |code: u8| crowded(code) == 0 && pack(&without(code), fixed).is_some();
    let codes = order.iter().map(|&(_, _, code)| code);
    codes
        .clone()
        .take(12)
        .find(|&code| fits(code))
        .or_else(|| codes.min_by_key(|&code| crowded(code)))
        .unwrap_or(color::BLACK)
}

fn palettes(
    plan: &Plan,
    picture: &Picture,
    blocks: &[Block],
    sets: &[Set],
    backdrop: u8,
    fixed: &[Option<Set>; 4],
) -> Result<[[u8; 3]; 4], Vec<Trouble>> {
    let sets: Vec<Set> = sets.iter().map(|set| set & !bit(backdrop)).collect();
    type Sorted<'a> = Vec<(&'a Block, Set)>;
    let (crowded, calm): (Sorted, Sorted) = blocks
        .iter()
        .zip(sets)
        .partition(|(_, set)| set.count_ones() > 3);
    let (blocks, sets): (Vec<&Block>, Vec<Set>) = calm.into_iter().unzip();
    let packed = pack(&sets, fixed);
    if !crowded.is_empty() {
        // Say all at once. Mending the blocks does not mend the palettes.
        let mut troubles: Vec<Trouble> = crowded
            .iter()
            .map(|(block, _)| crowded_block(plan, picture, block, backdrop))
            .collect();
        if packed.is_none() {
            troubles.extend(too_many_palettes(
                plan, picture, &blocks, &sets, backdrop, fixed,
            ));
        }
        return Err(troubles);
    }
    match packed {
        Some(found) => Ok(std::array::from_fn(|i| {
            plan.palettes[i].unwrap_or_else(|| palette_of(found[i]))
        })),
        None => Err(too_many_palettes(
            plan, picture, &blocks, &sets, backdrop, fixed,
        )),
    }
}

fn crowded_block(plan: &Plan, picture: &Picture, block: &Block, backdrop: u8) -> Trouble {
    let (x, y) = block.at;
    let merges = merges(&block.counts, Some(backdrop), 3);
    let changes: Vec<Change> = merges
        .iter()
        .map(|&(from, to, _)| Change {
            pixels: picture.pixels(block.at, (16, 16), from),
            to,
        })
        .collect();
    let codes: Vec<u8> = block.counts.keys().copied().collect();
    let has_backdrop = block.counts.contains_key(&backdrop);
    let limit = if has_backdrop {
        "4".to_string()
    } else {
        format!("3, and the backdrop {}", code_text(backdrop))
    };
    let pixels: Vec<usize> = changes
        .iter()
        .flat_map(|c| c.pixels.iter().copied())
        .collect();
    let finding = Finding {
        rule: "nes.block-colors".into(),
        title: "Too many colours in one 16 by 16 block".into(),
        file: Some(plan.file.clone()),
        area: Some(format!("block at {x},{y}")),
        found: Some(format!("{} colours: {}", codes.len(), codes_text(&codes))),
        limit: Some(limit),
        evidence: Some(Evidence::Calculated),
        why: Some(
            "The NES gives each 16 by 16 block one palette, so the picture cannot be shown.".into(),
        ),
        fixes: vec![
            Fix {
                text: format!(
                    "{} The block then fits. Or let --apply {x},{y} do it.",
                    merge_words(picture, block.at, (16, 16), &merges)
                ),
                evidence: Some(Evidence::Calculated),
            },
            as_sprite(&pixels, picture.width),
        ],
        ..Finding::default()
    };
    Trouble {
        name: format!("{x},{y}"),
        finding,
        changes,
    }
}

/// The other way out: draw the extra pixels with sprites.
fn as_sprite(pixels: &[usize], width: usize) -> Fix {
    let (mut left, mut top, mut right, mut bottom) = (usize::MAX, usize::MAX, 0, 0);
    for pixel in pixels {
        let (x, y) = (pixel % width, pixel / width);
        (left, top) = (left.min(x), top.min(y));
        (right, bottom) = (right.max(x), bottom.max(y));
    }
    let across = (right - left) / 8 + 1;
    let count = across * ((bottom - top) / 8 + 1);
    let word = if count == 1 { "sprite" } else { "sprites" };
    Fix {
        text: format!(
            "Draw those pixels as {count} {word} on top, which puts {across} more on lines {top} to {bottom}. A line can have 8."
        ),
        evidence: Some(Evidence::Calculated),
    }
}

fn too_many_palettes(
    plan: &Plan,
    picture: &Picture,
    blocks: &[&Block],
    sets: &[Set],
    backdrop: u8,
    fixed: &[Option<Set>; 4],
) -> Vec<Trouble> {
    // Ask for more palettes than there are, and see which ones stand out. Those
    // of the last conversion that fit are kept first, so that the blame falls
    // on what was added since.
    let old = |i: usize| fixed[i].is_none().then(|| plan.before[i]).flatten();
    let mut more: Vec<Option<Set>> = (0..4).map(|i| fixed[i].or(old(i))).collect();
    let found = spread(sets, &mut more);
    let holder = |set: Set| found.iter().position(|palette| palette & set == set);
    let mut groups: Vec<(usize, Set, Vec<&Block>)> = found
        .iter()
        .enumerate()
        .map(|(i, &set)| (i, set, Vec::new()))
        .collect();
    for (&block, set) in blocks.iter().zip(sets).filter(|(_, set)| **set != 0) {
        if let Some(i) = holder(*set) {
            groups[i].2.push(block);
        }
    }
    groups
        .retain(|(i, _, blocks)| !blocks.is_empty() || fixed.get(*i).is_some_and(Option::is_some));
    let pinned = |i: usize| fixed.get(i).is_some_and(Option::is_some);
    let kept = |i: usize| i < 4 && old(i).is_some();
    groups.sort_by_key(|(i, _, blocks)| {
        (!pinned(*i), !kept(*i), std::cmp::Reverse(blocks.len()), *i)
    });
    let needed = groups.len();
    let extra = groups.split_off(groups.len().min(4));
    let in_use: Vec<String> = groups
        .iter()
        .map(|(_, set, blocks)| {
            let codes: Vec<u8> = members(*set).collect();
            format!("{} in {}", codes_text(&codes), count_blocks(blocks.len()))
        })
        .collect();
    let in_use = in_use.join(", ");
    extra
        .iter()
        .map(|(_, set, blocks)| {
            let mut changes: BTreeMap<u8, Vec<usize>> = BTreeMap::new();
            let mut moved = 0;
            for block in blocks {
                let into = groups.iter().map(|(_, palette, _)| {
                    let choices: Vec<u8> = members(*palette).chain([backdrop]).collect();
                    let to = |from: u8| {
                        let best = choices.iter().min_by_key(|&&to| (distance(rgb(from), rgb(to)), to));
                        *best.unwrap_or(&backdrop)
                    };
                    let all: Vec<(u8, u8, usize)> =
                        block.counts.iter().map(|(&from, &count)| (from, to(from), count)).collect();
                    let cost: u64 = all
                        .iter()
                        .map(|(from, to, count)| *count as u64 * u64::from(distance(rgb(*from), rgb(*to))))
                        .sum();
                    (cost, all)
                });
                let Some((_, all)) = into.min() else { continue };
                for (from, to, count) in all.into_iter().filter(|(from, to, _)| from != to) {
                    moved += count;
                    let pixels = picture.pixels(block.at, (16, 16), from);
                    changes.entry(to).or_default().extend(pixels);
                }
            }
            let (x, y) = blocks.first().map_or((0, 0), |block| block.at);
            let places: Vec<String> =
                blocks.iter().take(6).map(|b| format!("{},{}", b.at.0, b.at.1)).collect();
            let more = blocks.len().saturating_sub(6);
            let more = if more > 0 { format!(" and {more} more") } else { String::new() };
            let colors: Vec<u8> = members(*set).collect();
            let finding = Finding {
                rule: "nes.palettes".into(),
                title: format!("The colours {} need a palette of their own", codes_text(&colors)),
                file: Some(plan.file.clone()),
                area: Some(format!("blocks at {}{more}", places.join(" "))),
                found: Some(format!("{needed} palettes")),
                limit: Some("4".into()),
                evidence: Some(Evidence::Calculated),
                why: Some(format!(
                    "A palette is the backdrop {} and 3 more colours, and the background has 4 of them. In use are {in_use}.",
                    code_text(backdrop)
                )),
                fixes: vec![
                    Fix {
                        text: format!(
                            "Repaint these blocks with the nearest colours of another palette, {moved} pixels. --apply {x},{y} does it."
                        ),
                        evidence: Some(Evidence::Calculated),
                    },
                    advice("See what the least visible change looks like with --reduce."),
                ],
                ..Finding::default()
            };
            let changes = changes.into_iter().map(|(to, pixels)| Change { pixels, to }).collect();
            Trouble { name: format!("{x},{y}"), finding, changes }
        })
        .collect()
}

/// Everything about colour that is settled before tiles are counted.
struct Chosen {
    backdrop: u8,
    palettes: [[u8; 3]; 4],
    blocks: Vec<u8>,
    /// A tile for each 8 by 8 square.
    cells: Vec<Tile>,
}

fn index_in(palette: &[u8; 3], backdrop: u8, code: u8) -> u8 {
    if code == CLEAR || code == backdrop {
        return 0;
    }
    let at = palette.iter().position(|&own| plain(own) == code);
    at.map_or(0, |at| at as u8 + 1)
}

fn cut(picture: &Picture, cell: usize, palette: &[u8; 3], backdrop: u8) -> Tile {
    let across = picture.width / 8;
    let (left, top) = (cell % across * 8, cell / across * 8);
    std::array::from_fn(|i| {
        let code = picture.codes[(top + i / 8) * picture.width + left + i % 8];
        index_in(palette, backdrop, code)
    })
}

fn choose(
    plan: &Plan,
    picture: &Picture,
    sets: &[Set],
    backdrop: u8,
    mut palettes: [[u8; 3]; 4],
) -> Chosen {
    let across = picture.width / 8;
    let down = picture.height / 8;
    let wide = picture.width.div_ceil(16);
    let corners = |block: usize| -> Vec<usize> {
        let (bx, by) = (block % wide * 2, block / wide * 2);
        let cells = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| (bx + dx, by + dy));
        let inside = cells.into_iter().filter(|&(x, y)| x < across && y < down);
        inside.map(|(x, y)| y * across + x).collect()
    };
    let pick = |palettes: &[[u8; 3]; 4]| -> (Vec<u8>, Vec<Tile>) {
        let holds: Vec<Vec<u8>> = sets
            .iter()
            .map(|set| {
                let set = set & !bit(backdrop);
                let holds = |i: &u8| {
                    let own = set_of(&palettes[usize::from(*i)].map(plain));
                    own & set == set
                };
                (0..4).filter(holds).collect()
            })
            .collect();
        let mut blocks = vec![0u8; sets.len()];
        let mut cells = vec![[0u8; 64]; across * down];
        let mut known: BTreeSet<Tile> = BTreeSet::new();
        // Blocks with one choice first. The others then take the palette that
        // needs the fewest new tiles.
        let mut order: Vec<usize> = (0..sets.len()).collect();
        order.sort_by_key(|&block| holds[block].len() > 1);
        for block in order {
            let cut_all = |p: u8| -> Vec<Tile> {
                let palette = &palettes[usize::from(p)];
                corners(block)
                    .iter()
                    .map(|&cell| cut(picture, cell, palette, backdrop))
                    .collect()
            };
            let fresh = |tiles: &[Tile]| tiles.iter().filter(|tile| !known.contains(*tile)).count();
            let best = holds[block]
                .iter()
                .map(|&p| (p, cut_all(p)))
                .min_by_key(|(p, tiles)| (fresh(tiles), *p));
            let (p, tiles) = best.unwrap_or_else(|| (0, cut_all(0)));
            blocks[block] = p;
            for (cell, tile) in corners(block).into_iter().zip(tiles) {
                known.insert(tile);
                cells[cell] = tile;
            }
        }
        (blocks, cells)
    };
    let different = |cells: &[Tile]| cells.iter().collect::<BTreeSet<_>>().len();
    let mut best = pick(&palettes);
    // Another order of the colours can make more tiles equal. Dark to
    // light stays unless that saves something.
    const ORDERS: [[usize; 3]; 5] = [[0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
    for i in (0..4).filter(|&i| plan.palettes[i].is_none()) {
        let before = palettes[i];
        for order in ORDERS {
            let mut tried = palettes;
            tried[i] = order.map(|from| before[from]);
            let result = pick(&tried);
            if different(&result.1) < different(&best.1) {
                (palettes, best) = (tried, result);
            }
        }
    }
    Chosen {
        backdrop,
        palettes,
        blocks: best.0,
        cells: best.1,
    }
}

fn place_text(cell: usize, across: usize) -> String {
    format!("{},{}", cell % across * 8, cell / across * 8)
}

fn tiles(plan: &Plan, picture: &Picture, chosen: Chosen) -> Result<Background, Vec<Trouble>> {
    let across = picture.width / 8;
    let size = (across, picture.height / 8);
    let pins = pins(plan, picture, &chosen.cells)?;
    let mut map = vec![0u8; chosen.cells.len()];
    let mut table: Vec<Option<Tile>> = vec![None; TABLE];
    // A pinned tile is the game's to change, so nothing else may use it.
    for (&cell, &slot) in &pins {
        table[slot] = Some(chosen.cells[cell]);
        map[cell] = slot as u8;
    }
    let mut slots: BTreeMap<Tile, usize> = BTreeMap::new();
    let mut order: Vec<(Tile, usize)> = Vec::new();
    // A picture smaller than the screen leaves room that needs an empty tile.
    if size != (32, 30) {
        slots.insert([0; 64], 0);
        order.push(([0; 64], 0));
    }
    for (cell, tile) in chosen
        .cells
        .iter()
        .enumerate()
        .filter(|(cell, _)| !pins.contains_key(cell))
    {
        slots.entry(*tile).or_insert_with(|| {
            order.push((*tile, cell));
            0
        });
    }
    let pinned: BTreeSet<usize> = pins.values().copied().collect();
    let free: Vec<usize> = (plan.reserve..TABLE)
        .filter(|slot| !pinned.contains(slot))
        .collect();
    if order.len() > free.len() {
        return Err(vec![too_many_tiles(
            plan,
            picture,
            &chosen,
            &pins,
            order.len(),
            free.len(),
        )]);
    }
    for ((tile, _), slot) in order.iter().zip(&free) {
        table[*slot] = Some(*tile);
        slots.insert(*tile, *slot);
    }
    for (cell, tile) in chosen
        .cells
        .iter()
        .enumerate()
        .filter(|(cell, _)| !pins.contains_key(cell))
    {
        map[cell] = slots[tile] as u8;
    }
    let last = table
        .iter()
        .rposition(Option::is_some)
        .map_or(plan.reserve, |last| last + 1);
    let tiles = table[plan.reserve.min(last)..last]
        .iter()
        .map(|tile| tile.unwrap_or([0; 64]));
    let mut used = [false; 4];
    for (block, &palette) in chosen.blocks.iter().enumerate() {
        let (x, y) = (
            block % picture.width.div_ceil(16) * 16,
            block / picture.width.div_ceil(16) * 16,
        );
        let only_backdrop = picture
            .block((x, y), 16)
            .counts
            .keys()
            .all(|&code| code == chosen.backdrop);
        used[usize::from(palette)] |= !only_backdrop;
    }
    Ok(Background {
        size,
        backdrop: plan.backdrop.unwrap_or(chosen.backdrop),
        palettes: chosen.palettes,
        used,
        blocks: chosen.blocks,
        map,
        tiles: tiles.collect(),
        base: plan.reserve,
        empty: slots.get(&[0; 64]).map_or(0, |&slot| slot as u8),
        count: order.len() + pinned.len(),
        mirrored: mirrored(&order, across),
    })
}

/// Which square has which pinned tile number.
fn pins(
    plan: &Plan,
    picture: &Picture,
    cells: &[Tile],
) -> Result<BTreeMap<usize, usize>, Vec<Trouble>> {
    let across = picture.width / 8;
    let mut pins: BTreeMap<usize, usize> = BTreeMap::new();
    let mut owner: BTreeMap<usize, Pin> = BTreeMap::new();
    let mut troubles = Vec::new();
    for pin in &plan.pins {
        let Pin { x, y, slot } = *pin;
        let cell = y / 8 * across + x / 8;
        let problem = if x >= picture.width || y >= picture.height {
            Some((
                "This pinned place is outside the picture".to_string(),
                "Move the pin into the picture.",
            ))
        } else if slot < plan.reserve {
            Some((
                format!("Tile {slot} is pinned and also reserved"),
                "Pin a higher number, or reserve fewer tiles.",
            ))
        } else if pins.get(&cell).is_some_and(|&known| known != slot) {
            Some((
                "One place is pinned to two tile numbers".to_string(),
                "Keep one of the two pin lines.",
            ))
        } else if let Some(other) = owner.get(&slot)
            && cells[other.y / 8 * across + other.x / 8] != cells[cell]
        {
            Some((
                format!(
                    "Tile {slot} is pinned for two places that look different, {},{} and {x},{y}",
                    other.x, other.y
                ),
                "Make the two places look the same, or pin one of them to another number.",
            ))
        } else {
            None
        };
        if let Some((title, fix)) = problem {
            troubles.push(Trouble {
                name: format!("{x},{y}"),
                finding: Finding {
                    rule: "nes.pin".into(),
                    title,
                    file: Some(plan.file.clone()),
                    area: Some(format!("pin {x} {y} at {slot}")),
                    fixes: vec![advice(fix)],
                    ..Finding::default()
                },
                changes: Vec::new(),
            });
            continue;
        }
        pins.insert(cell, slot);
        owner.insert(slot, *pin);
    }
    if troubles.is_empty() {
        Ok(pins)
    } else {
        Err(troubles)
    }
}

fn too_many_tiles(
    plan: &Plan,
    picture: &Picture,
    chosen: &Chosen,
    pins: &BTreeMap<usize, usize>,
    needed: usize,
    limit: usize,
) -> Trouble {
    let across = picture.width / 8;
    let wide = picture.width.div_ceil(16);
    let free: Vec<usize> = (0..chosen.cells.len())
        .filter(|cell| !pins.contains_key(cell))
        .collect();
    let squares: Vec<reduce::Square> = free
        .iter()
        .map(|&cell| reduce::Square {
            tile: chosen.cells[cell],
            palette: chosen.blocks[cell / across / 2 * wide + cell % across / 2],
        })
        .collect();
    let looks = looks(chosen.backdrop, &chosen.palettes);
    // Each empty tile for the rest of the screen takes a slot as well.
    let room = if picture.width == 256 && picture.height == 240 {
        limit
    } else {
        limit.saturating_sub(1)
    };
    let merged = reduce::merge(&squares, &looks, room.max(1), false);
    let mut changes: BTreeMap<u8, Vec<usize>> = BTreeMap::new();
    let mut examples: Vec<(usize, usize)> = Vec::new();
    for ((&cell, square), new) in free.iter().zip(&squares).zip(&merged) {
        let (left, top) = (cell % across * 8, cell / across * 8);
        let mut moved = 0;
        for i in (0..64).filter(|&i| square.tile[i] != new[i]) {
            let code = looks[usize::from(square.palette)][usize::from(new[i])];
            changes
                .entry(code)
                .or_default()
                .push((top + i / 8) * picture.width + left + i % 8);
            moved += 1;
        }
        if moved > 0 {
            examples.push((moved, cell));
        }
    }
    examples.sort();
    let moved: usize = changes.values().map(Vec::len).sum();
    let places: Vec<String> = examples
        .iter()
        .take(4)
        .map(|(moved, cell)| format!("{} ({moved} pixels)", place_text(*cell, across)))
        .collect();
    let reserved = if plan.reserve > 0 {
        format!(", with {} reserved", plan.reserve)
    } else {
        String::new()
    };
    let finding = Finding {
        rule: "nes.tiles".into(),
        title: "Too many different tiles".into(),
        file: Some(plan.file.clone()),
        area: Some(format!("easiest to change: {}", places.join(", "))),
        found: Some(format!("{needed} different 8 by 8 tiles")),
        limit: Some(format!("{limit}{reserved}")),
        evidence: Some(Evidence::Calculated),
        why: Some("The background takes its tiles from one table of 256.".into()),
        fixes: vec![
            Fix {
                text: format!(
                    "Let similar tiles become one: {moved} pixels change in {} squares. Look first with --reduce, then --apply tiles.",
                    examples.len()
                ),
                evidence: Some(Evidence::Calculated),
            },
            advice(
                "Line up walls, floors and patterns with the 8 by 8 grid, so that their tiles repeat.",
            ),
        ],
        ..Finding::default()
    };
    let changes = changes
        .into_iter()
        .map(|(to, pixels)| Change { pixels, to })
        .collect();
    Trouble {
        name: "tiles".into(),
        finding,
        changes,
    }
}

/// The four colours of each palette as they look on the screen.
pub fn looks(backdrop: u8, palettes: &[[u8; 3]; 4]) -> [[u8; 4]; 4] {
    palettes.map(|[a, b, c]| [backdrop, a, b, c])
}

pub fn flip(tile: &Tile, across: bool, down: bool) -> Tile {
    std::array::from_fn(|i| {
        let x = if across { 7 - i % 8 } else { i % 8 };
        let y = if down { 7 - i / 8 } else { i / 8 };
        tile[y * 8 + x]
    })
}

fn mirrored(order: &[(Tile, usize)], across: usize) -> Vec<((usize, usize), (usize, usize))> {
    let known: BTreeMap<Tile, usize> = order.iter().copied().collect();
    let place = |cell: usize| (cell % across * 8, cell / across * 8);
    let mut out = Vec::new();
    for (tile, cell) in order {
        let twin = [(true, false), (false, true), (true, true)]
            .iter()
            .filter_map(|&(a, d)| {
                let other = flip(tile, a, d);
                known.get(&other).filter(|_| other != *tile)
            })
            .min();
        if let Some(twin) = twin.filter(|twin| **twin < *cell) {
            out.push((place(*twin), place(*cell)));
        }
    }
    out
}

/// Keep the list short enough to read, and say how many are left out.
pub fn shorten(troubles: &[Trouble]) -> Vec<Finding> {
    let mut out: Vec<Finding> = Vec::new();
    let mut left: BTreeMap<&str, usize> = BTreeMap::new();
    for trouble in troubles {
        let rule = trouble.finding.rule.as_str();
        if out.iter().filter(|f| f.rule == rule).count() < MOST {
            out.push(trouble.finding.clone());
        } else {
            *left.entry(rule).or_insert(0) += 1;
        }
    }
    for (rule, count) in left {
        out.push(Finding {
            rule: rule.into(),
            level: Level::Error,
            title: format!(
                "The same in {count} more places. Mend these first, or look at --reduce"
            ),
            ..Finding::default()
        });
    }
    out
}
