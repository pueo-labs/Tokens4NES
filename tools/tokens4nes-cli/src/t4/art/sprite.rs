//! Sprites: frames cut into 8 by 8 or 8 by 16 pieces, with flips, palettes
//! and the eight sprites that fit on a line.

use super::super::run::game::advice;
use super::super::shelf::report::{Evidence, Finding, Fix};
use super::color::codes_text;
use super::fit::{
    CLEAR, Picture, Set, Tile, Trouble, flip, merge_words, merges, pack, palette_of, plain, set_of,
    spread,
};
use super::plan::{Change, Plan, TABLE};
use std::collections::{BTreeMap, BTreeSet};

pub const ON_A_LINE: usize = 8;
const IN_A_FRAME: usize = 64;

/// One hardware sprite of a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    /// From the top left corner of the frame.
    pub x: usize,
    pub y: usize,
    pub tile: u8,
    pub palette: u8,
    pub across: bool,
    pub down: bool,
}

#[derive(Clone, Debug)]
pub struct Sprites {
    pub frames: Vec<Vec<Piece>>,
    pub palettes: [[u8; 3]; 4],
    pub used: [bool; 4],
    /// The colours its pieces take from each palette.
    pub needs: [Set; 4],
    pub tiles: Vec<Tile>,
    pub base: usize,
    pub tall: bool,
    /// The most sprites on one line of one frame, and where that is.
    pub peak: usize,
    pub peak_at: (usize, usize),
    /// Pieces that reuse a tile, and pieces that do so mirrored.
    pub repeats: usize,
    pub flips: usize,
}

/// The frames of a sheet, row by row.
pub struct Sheet<'a> {
    pub picture: Picture<'a>,
    /// Width and height of one frame.
    pub frame: (usize, usize),
    pub tall: bool,
}

/// One piece before it has a tile: its corner in the picture.
type Corner = (usize, usize);

impl Sheet<'_> {
    fn height(&self) -> usize {
        if self.tall { 16 } else { 8 }
    }

    fn corners(&self) -> Vec<Corner> {
        let (width, height) = self.frame;
        let rows = (0..self.picture.height / height).map(move |row| row * height);
        rows.flat_map(|y| (0..self.picture.width / width).map(move |column| (column * width, y)))
            .collect()
    }

    /// The code at a place of a frame, clear outside of it.
    fn code(&self, frame: Corner, x: usize, y: usize) -> u8 {
        if x >= self.frame.0 || y >= self.frame.1 {
            return CLEAR;
        }
        self.picture.codes[(frame.1 + y) * self.picture.width + frame.0 + x]
    }

    fn occupied(
        &self,
        frame: Corner,
        xs: std::ops::Range<usize>,
        ys: std::ops::Range<usize>,
    ) -> bool {
        ys.into_iter()
            .any(|y| xs.clone().any(|x| self.code(frame, x, y) != CLEAR))
    }

    /// Cut along the 8 by 8 grid.
    fn by_grid(&self, frame: Corner) -> Vec<Corner> {
        let high = self.height();
        let rows = (0..self.frame.1).step_by(high);
        rows.flat_map(|y| (0..self.frame.0).step_by(8).map(move |x| (x, y)))
            .filter(|&(x, y)| self.occupied(frame, x..x + 8, y..y + high))
            .collect()
    }

    /// Start each row and each piece at the first pixel that needs one.
    fn by_shape(&self, frame: Corner) -> Vec<Corner> {
        let (width, height) = self.frame;
        let high = self.height();
        let mut out = Vec::new();
        let mut y = 0;
        while y < height {
            if !self.occupied(frame, 0..width, y..y + 1) {
                y += 1;
                continue;
            }
            let mut x = 0;
            while x < width {
                if self.occupied(frame, x..x + 1, y..y + high) {
                    out.push((x, y));
                    x += 8;
                } else {
                    x += 1;
                }
            }
            y += high;
        }
        out
    }

    fn cut(&self, frame: Corner, at: Corner) -> Vec<u8> {
        let pixels = (0..self.height() * 8).map(|i| self.code(frame, at.0 + i % 8, at.1 + i / 8));
        pixels.collect()
    }

    /// Whichever way of cutting needs less: first lines that are too full,
    /// then tiles, then pieces.
    pub fn pieces(&self) -> Vec<(Corner, Vec<Corner>)> {
        let cut = |way: &dyn Fn(Corner) -> Vec<Corner>| -> Vec<(Corner, Vec<Corner>)> {
            self.corners()
                .into_iter()
                .map(|frame| (frame, way(frame)))
                .collect()
        };
        let price = |frames: &[(Corner, Vec<Corner>)]| {
            let crowd = frames
                .iter()
                .map(|(_, pieces)| self.peak(pieces).0)
                .max()
                .unwrap_or(0);
            let mut known: BTreeSet<Vec<u8>> = BTreeSet::new();
            let mut pieces = 0;
            for (frame, corners) in frames {
                for &at in corners {
                    let piece = self.cut(*frame, at);
                    known.insert(smallest(&piece));
                    pieces += 1;
                }
            }
            (crowd.saturating_sub(ON_A_LINE), known.len(), pieces)
        };
        let grid = cut(&|frame| self.by_grid(frame));
        let shape = cut(&|frame| self.by_shape(frame));
        if price(&shape) < price(&grid) {
            shape
        } else {
            grid
        }
    }

    /// The most pieces on one line, and the first line that has as many.
    fn peak(&self, pieces: &[Corner]) -> (usize, usize) {
        let count = |line: usize| {
            pieces
                .iter()
                .filter(|(_, y)| (*y..y + self.height()).contains(&line))
                .count()
        };
        let lines = (0..self.frame.1).map(|line| (count(line), std::cmp::Reverse(line)));
        lines.max().map_or((0, 0), |(count, line)| (count, line.0))
    }

    /// The colours of one piece.
    pub fn counts(&self, frame: Corner, at: Corner) -> BTreeMap<u8, usize> {
        let mut counts = BTreeMap::new();
        for code in self
            .cut(frame, at)
            .into_iter()
            .filter(|&code| code != CLEAR)
        {
            *counts.entry(code).or_insert(0) += 1;
        }
        counts
    }
}

const WAYS: [(bool, bool); 4] = [(false, false), (true, false), (false, true), (true, true)];

/// Mirror a piece of any height.
fn turn(piece: &[u8], across: bool, down: bool) -> Vec<u8> {
    let rows = piece.len() / 8;
    (0..piece.len())
        .map(|i| {
            let x = if across { 7 - i % 8 } else { i % 8 };
            let y = if down { rows - 1 - i / 8 } else { i / 8 };
            piece[y * 8 + x]
        })
        .collect()
}

/// The same for a piece and its mirror images.
fn smallest(piece: &[u8]) -> Vec<u8> {
    let ways = WAYS.map(|(across, down)| turn(piece, across, down));
    ways.into_iter().min().unwrap_or_default()
}

/// Fit a sheet of sprites, or say everything that is in the way.
pub fn sprites(plan: &Plan, sheet: &Sheet) -> Result<Sprites, Vec<Trouble>> {
    let frames = sheet.pieces();
    let mut troubles = Vec::new();
    let mut peak = (0, (0, 0));
    for (number, (frame, pieces)) in frames.iter().enumerate() {
        let (count, line) = sheet.peak(pieces);
        if count > peak.0 {
            peak = (count, (number, line));
        }
        if count > ON_A_LINE {
            troubles.push(crowded_line(
                plan,
                sheet,
                number,
                *frame,
                pieces,
                (count, line),
            ));
        }
        if pieces.len() > IN_A_FRAME {
            troubles.push(plain_trouble(
                plan,
                "nes.sprites",
                format!("Frame {number} needs too many sprites"),
                number,
                (pieces.len().to_string(), IN_A_FRAME.to_string()),
                "Draw the large still parts as background.",
            ));
        }
        for &at in pieces {
            let counts = sheet.counts(*frame, at);
            if counts.len() > 3 {
                troubles.push(crowded_piece(plan, sheet, number, *frame, at, &counts));
            }
        }
    }
    if !troubles.is_empty() {
        return Err(troubles);
    }

    let mut sets: Vec<Set> = Vec::new();
    for (frame, pieces) in &frames {
        for &at in pieces {
            let codes: Vec<u8> = sheet.counts(*frame, at).into_keys().collect();
            sets.push(set_of(&codes));
        }
    }
    let fixed = plan
        .palettes
        .map(|palette| palette.map(|p| set_of(&p.map(plain))));
    let Some(found) = pack(&sets, &fixed) else {
        return Err(vec![too_many_palettes(plan, &frames, &sets, &fixed)]);
    };
    let palettes: [[u8; 3]; 4] =
        std::array::from_fn(|i| plan.palettes[i].unwrap_or_else(|| palette_of(found[i])));
    // Palettes the maker named come first. An empty one is not a place for black.
    let mut order: Vec<usize> = (0..4).collect();
    order.sort_by_key(|&i| fixed[i].is_none());
    let holder = |set: Set| {
        let holds = |i: &&usize| found[**i] & set == set && found[**i] != 0;
        order.iter().find(holds).copied().unwrap_or(0)
    };

    let rows = if sheet.tall { 2 } else { 1 };
    let base = if sheet.tall {
        plan.reserve.next_multiple_of(2)
    } else {
        plan.reserve
    };
    let mut known: Vec<Vec<u8>> = Vec::new();
    // Where each piece is in `known`, by the smallest of its four mirror images.
    let mut slots: BTreeMap<Vec<u8>, usize> = BTreeMap::new();
    let mut out = Sprites {
        frames: Vec::new(),
        palettes,
        used: [false; 4],
        needs: [0; 4],
        tiles: Vec::new(),
        base,
        tall: sheet.tall,
        peak: peak.0,
        peak_at: peak.1,
        repeats: 0,
        flips: 0,
    };
    let mut sets = sets.into_iter();
    for (frame, pieces) in &frames {
        let mut layout = Vec::new();
        for &at in pieces {
            let set = sets.next().unwrap_or(0);
            let palette = holder(set);
            out.used[palette] = true;
            out.needs[palette] |= set;
            let index = |code: u8| {
                let at = palettes[palette].iter().position(|&c| plain(c) == code);
                at.map_or(0, |at| at as u8 + 1)
            };
            let piece: Vec<u8> = sheet.cut(*frame, at).into_iter().map(index).collect();
            let key = smallest(&piece);
            let (slot, (across, down)) = match slots.get(&key) {
                Some(&slot) => {
                    let way = WAYS
                        .iter()
                        .find(|(a, d)| turn(&known[slot], *a, *d) == piece);
                    let way = way.copied().unwrap_or_default();
                    out.repeats += 1;
                    out.flips += usize::from(way != (false, false));
                    (slot, way)
                }
                None => {
                    slots.insert(key, known.len());
                    known.push(piece);
                    (known.len() - 1, (false, false))
                }
            };
            // Too many tiles is reported below, so a wrong number here is never used.
            // Tall sprites name their table with the lowest bit.
            let table = if sheet.tall { plan.table } else { 0 };
            let tile = ((base + slot * rows + table) & 0xff) as u8;
            let palette = palette as u8;
            layout.push(Piece {
                x: at.0,
                y: at.1,
                tile,
                palette,
                across,
                down,
            });
        }
        out.frames.push(layout);
    }
    out.tiles = known
        .iter()
        .flat_map(|tile| tile.as_chunks::<64>().0.iter().copied())
        .collect();
    if base + out.tiles.len() > TABLE {
        return Err(vec![plain_trouble(
            plan,
            "nes.tiles",
            "Too many different tiles".into(),
            0,
            (
                format!("{} different 8 by 8 tiles", out.tiles.len()),
                (TABLE - base).to_string(),
            ),
            "Split the sheet in two, and load only the one that is needed.",
        )]);
    }
    Ok(out)
}

fn plain_trouble(
    plan: &Plan,
    rule: &str,
    title: String,
    frame: usize,
    (found, limit): (String, String),
    fix: &str,
) -> Trouble {
    Trouble {
        name: format!("frame {frame}"),
        finding: Finding {
            rule: rule.into(),
            title,
            file: Some(plan.file.clone()),
            found: Some(found),
            limit: Some(limit),
            evidence: Some(Evidence::Calculated),
            fixes: vec![advice(fix)],
            ..Finding::default()
        },
        changes: Vec::new(),
    }
}

fn crowded_line(
    plan: &Plan,
    sheet: &Sheet,
    number: usize,
    frame: Corner,
    pieces: &[Corner],
    (count, line): (usize, usize),
) -> Trouble {
    let high = sheet.height();
    let on_line: Vec<Corner> = pieces
        .iter()
        .copied()
        .filter(|(_, y)| (*y..y + high).contains(&line))
        .collect();
    // The piece with the fewest pixels is the easiest to go without.
    let pixels = |at: Corner| {
        sheet
            .cut(frame, at)
            .iter()
            .filter(|&&code| code != CLEAR)
            .count()
    };
    let small = on_line.iter().map(|&at| (pixels(at), at)).min();
    let (small, (x, y)) = small.unwrap_or((0, (0, 0)));
    let lines = (0..sheet.frame.1).filter(|line| {
        pieces
            .iter()
            .filter(|(_, y)| (*y..y + high).contains(line))
            .count()
            > ON_A_LINE
    });
    let lines: Vec<usize> = lines.collect();
    let last = lines.last().copied().unwrap_or(line);
    Trouble {
        name: format!("line {line}"),
        finding: Finding {
            rule: "nes.sprite-line".into(),
            title: format!("Frame {number} has too many sprites on one line"),
            file: Some(plan.file.clone()),
            area: Some(format!(
                "frame {number}, lines {line} to {last}, which is y {} to {} in the picture",
                frame.1 + line,
                frame.1 + last
            )),
            found: Some(format!("{count} sprites")),
            limit: Some(ON_A_LINE.to_string()),
            evidence: Some(Evidence::Calculated),
            why: Some("The ninth and later sprites are not drawn on that line.".into()),
            fixes: vec![
                Fix {
                    text: format!(
                        "Clear the {small} pixels of the smallest piece, at {},{} in the picture. Its lines drop to {}.",
                        frame.0 + x,
                        frame.1 + y,
                        count - 1
                    ),
                    evidence: Some(Evidence::Calculated),
                },
                advice(format!(
                    "Make the figure {} pixels wide or less.",
                    ON_A_LINE * 8
                )),
            ],
            ..Finding::default()
        },
        changes: Vec::new(),
    }
}

fn crowded_piece(
    plan: &Plan,
    sheet: &Sheet,
    number: usize,
    frame: Corner,
    at: Corner,
    counts: &BTreeMap<u8, usize>,
) -> Trouble {
    let (x, y) = (frame.0 + at.0, frame.1 + at.1);
    let high = sheet.height();
    // A piece may reach over the edge of its frame, where nothing is.
    let side = (8.min(sheet.frame.0 - at.0), high.min(sheet.frame.1 - at.1));
    let merges = merges(counts, None, 3);
    let changes = merges
        .iter()
        .map(|&(from, to, _)| Change {
            pixels: sheet.picture.pixels((x, y), side, from),
            to,
        })
        .collect();
    let codes: Vec<u8> = counts.keys().copied().collect();
    let last = y + side.1 - 1;
    let more = (counts.len() - 3).div_ceil(3);
    let word = if more == 1 { "sprite" } else { "sprites" };
    Trouble {
        name: format!("{x},{y}"),
        finding: Finding {
            rule: "nes.sprite-colors".into(),
            title: format!("Too many colours in one 8 by {high} sprite"),
            file: Some(plan.file.clone()),
            area: Some(format!("sprite at {x},{y}, in frame {number}")),
            found: Some(format!("{} colours: {}", codes.len(), codes_text(&codes))),
            limit: Some("3, and clear".into()),
            evidence: Some(Evidence::Calculated),
            why: Some("A sprite has one palette of three colours, so it cannot be shown.".into()),
            fixes: vec![
                Fix {
                    text: format!(
                        "{} The sprite then fits. Or let --apply {x},{y} do it.",
                        merge_words(&sheet.picture, (x, y), side, &merges)
                    ),
                    evidence: Some(Evidence::Calculated),
                },
                Fix {
                    text: format!(
                        "Draw the extra colours as {more} {word} on top, which puts {more} more on lines {y} to {last}. A line can have 8."
                    ),
                    evidence: Some(Evidence::Calculated),
                },
            ],
            ..Finding::default()
        },
        changes,
    }
}

fn too_many_palettes(
    plan: &Plan,
    frames: &[(Corner, Vec<Corner>)],
    sets: &[Set],
    fixed: &[Option<Set>; 4],
) -> Trouble {
    let mut more: Vec<Option<Set>> = fixed.to_vec();
    let found = spread(sets, &mut more);
    let holder = |set: Set| found.iter().position(|palette| palette & set == set);
    let places = frames
        .iter()
        .enumerate()
        .flat_map(|(number, (frame, pieces))| {
            pieces
                .iter()
                .map(move |at| (number, frame.0 + at.0, frame.1 + at.1))
        });
    let mut groups: BTreeMap<usize, Vec<(usize, usize, usize)>> = BTreeMap::new();
    for (place, set) in places.zip(sets) {
        if let Some(i) = holder(*set) {
            groups.entry(i).or_default().push(place);
        }
    }
    let rare = groups.iter().min_by_key(|(i, pieces)| (pieces.len(), **i));
    let (codes, at) = rare.map_or((Vec::new(), (0, 0, 0)), |(i, pieces)| {
        (super::fit::members(found[*i]).collect(), pieces[0])
    });
    let needed = groups.len().max(fixed.iter().flatten().count());
    let mut trouble = plain_trouble(
        plan,
        "nes.palettes",
        "These sprites need too many palettes".into(),
        at.0,
        (format!("{needed} palettes"), "4".into()),
        "Give sprites that are never together on the screen pictures of their own.",
    );
    trouble.finding.area = Some(format!(
        "the rarest colours are {}, first at {},{} in frame {}",
        codes_text(&codes),
        at.1,
        at.2,
        at.0
    ));
    trouble.finding.fixes.push(advice(
        "See what the least visible change looks like with --reduce.",
    ));
    trouble
}

/// A piece as it shows: its tile turned the way the piece says.
pub fn shown(tiles: &[Tile], piece: &Piece, base: usize, tall: bool) -> Option<Vec<u8>> {
    let count = if tall { 2 } else { 1 };
    let tile = if tall { piece.tile & !1 } else { piece.tile };
    let first = usize::from(tile).checked_sub(base)?;
    let parts = tiles.get(first..first + count)?;
    let mut out = Vec::new();
    for i in 0..count {
        let part = if piece.down { count - 1 - i } else { i };
        out.extend(flip(&parts[part], piece.across, piece.down));
    }
    Some(out)
}
