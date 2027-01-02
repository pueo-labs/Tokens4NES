//! Making a picture fit with the least visible change: which colours, which
//! palette where, which pixels, and which tiles may become one.
//!
//! Only whole numbers, and ties go to the lower number, so the same picture
//! always gives the same answer.

use super::color::{self, Rgb, choices, distance, rgb};
use super::fit::{Tile, plain};
use std::collections::BTreeMap;

/// Mixes of two colours, in quarters of the second one.
const MIXES: [u32; 3] = [1, 2, 3];
/// Where the second colour of a mix goes first, in a 2 by 2 square. Small
/// squares keep the number of different tiles low.
const ORDER: [[u32; 2]; 2] = [[0, 2], [3, 1]];
/// How much a mix of two very different colours is held against it, because it
/// looks like noise. Smaller means more.
const CALM: u32 = 16;
/// How much a visible border between two squares counts, in pixels.
const SEAM: u64 = 100;
/// Rounds of choosing palettes. It settles long before this.
const ROUNDS: usize = 12;

/// A square that gets one palette: how often each colour is in it.
pub type Counts = Vec<(usize, u32)>;

pub struct Search<'a> {
    /// Every colour of the picture, or of a coarser version of it.
    pub colors: &'a [Rgb],
    pub squares: &'a [Counts],
    /// Shared fourth colour. `None` tries several. Sprites have none at all.
    pub backdrop: Backdrop,
    pub fixed: [Option<[u8; 3]>; 4],
    pub mix: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backdrop {
    /// Sprites: the fourth colour is clear.
    Clear,
    Fixed(u8),
    Free,
}

#[derive(Clone, Debug)]
pub struct Found {
    pub backdrop: Option<u8>,
    pub palettes: [[u8; 3]; 4],
    /// Palette of each square.
    pub squares: Vec<u8>,
    cost: u64,
}

pub fn mixed(a: Rgb, b: Rgb, quarters: u32) -> Rgb {
    std::array::from_fn(|i| {
        ((u32::from(a[i]) * (4 - quarters) + u32::from(b[i]) * quarters + 2) / 4) as u8
    })
}

/// How far the best mix of two codes is from a colour, and which mix that is.
fn best_mix(wanted: Rgb, a: u8, b: u8) -> (u32, u32) {
    let (one, two) = (rgb(a), rgb(b));
    let noise = distance(one, two) / CALM;
    let tried = MIXES.map(|q| (distance(wanted, mixed(one, two, q)) + noise, q));
    tried.into_iter().min().unwrap_or((u32::MAX, 0))
}

/// Costs of every colour with every pair of codes.
struct Table {
    codes: Vec<u8>,
    costs: Vec<u32>,
}

impl Table {
    fn new(colors: &[Rgb], mix: bool) -> Self {
        let codes: Vec<u8> = choices().collect();
        let n = codes.len();
        let mut costs = vec![u32::MAX / 4; colors.len() * n * n];
        for (wanted, costs) in colors.iter().zip(costs.chunks_exact_mut(n * n)) {
            for a in 0..n {
                costs[a * n + a] = distance(*wanted, rgb(codes[a]));
                for b in (0..a).take_while(|_| mix) {
                    let cost = best_mix(*wanted, codes[a], codes[b]).0;
                    costs[a * n + b] = cost;
                    costs[b * n + a] = cost;
                }
            }
        }
        Self { codes, costs }
    }

    fn of(&self, color: usize) -> &[u32] {
        let size = self.codes.len() * self.codes.len();
        &self.costs[color * size..][..size]
    }

    fn index(&self, code: u8) -> usize {
        let code = plain(code);
        self.codes
            .iter()
            .position(|&c| c == code)
            .unwrap_or_else(|| {
                // One of the two greys that are never chosen.
                let (near, _) = self.nearest_choice(rgb(code));
                near
            })
    }

    fn nearest_choice(&self, wanted: Rgb) -> (usize, u32) {
        let all = self.codes.iter().enumerate();
        let all = all.map(|(i, &code)| (distance(wanted, rgb(code)), i));
        all.min().map_or((0, 0), |(off, i)| (i, off))
    }

    /// Cost of one colour with a whole palette.
    fn cost(&self, color: usize, palette: &[usize]) -> u32 {
        let costs = self.of(color);
        let n = self.codes.len();
        let mut best = u32::MAX;
        for (i, &a) in palette.iter().enumerate() {
            for &b in &palette[..=i] {
                best = best.min(costs[a * n + b]);
            }
        }
        best
    }
}

/// One palette while it is being improved. The backdrop comes first, if any.
type Draft = Vec<usize>;

struct Work<'a> {
    search: &'a Search<'a>,
    table: Table,
}

/// Choose the backdrop, four palettes, and one of them for every square.
pub fn palettes(search: &Search) -> Found {
    let work = Work {
        search,
        table: Table::new(search.colors, search.mix),
    };
    let backdrops: Vec<Option<u8>> = match search.backdrop {
        Backdrop::Clear => vec![None],
        Backdrop::Fixed(code) => vec![Some(code)],
        Backdrop::Free => work.likely_backdrops().into_iter().map(Some).collect(),
    };
    let found = backdrops.into_iter().map(|backdrop| work.with(backdrop));
    let best = found.min_by_key(|found| found.cost);
    best.unwrap_or(Found {
        backdrop: None,
        palettes: [[color::BLACK; 3]; 4],
        squares: vec![0; search.squares.len()],
        cost: 0,
    })
}

impl Work<'_> {
    /// Black, and the colours found in the most squares.
    fn likely_backdrops(&self) -> Vec<u8> {
        let near: Vec<u8> = self
            .search
            .colors
            .iter()
            .map(|&c| self.table.codes[self.table.nearest_choice(c).0])
            .collect();
        let mut popular: BTreeMap<u8, u32> = BTreeMap::new();
        for square in self.search.squares {
            let mut seen: Vec<u8> = square.iter().map(|&(color, _)| near[color]).collect();
            seen.sort();
            seen.dedup();
            for code in seen {
                *popular.entry(code).or_insert(0) += 1;
            }
        }
        let mut order: Vec<(u32, u8)> = popular.into_iter().map(|(code, n)| (n, code)).collect();
        order.sort_by_key(|&(n, code)| (std::cmp::Reverse(n), code));
        let mut out = vec![color::BLACK];
        out.extend(
            order
                .into_iter()
                .map(|(_, code)| code)
                .filter(|&c| c != color::BLACK)
                .take(4),
        );
        out
    }

    fn square_cost(&self, square: &Counts, palette: &Draft) -> u64 {
        let costs = square
            .iter()
            .map(|&(color, count)| u64::from(self.table.cost(color, palette)) * u64::from(count));
        costs.sum()
    }

    fn with(&self, backdrop: Option<u8>) -> Found {
        let base: Draft = backdrop
            .iter()
            .map(|&code| self.table.index(code))
            .collect();
        let squares = self.search.squares;
        let fixed: Vec<Option<Draft>> = self
            .search
            .fixed
            .iter()
            .map(|palette| {
                palette.map(|codes| {
                    let own = codes.iter().map(|&code| self.table.index(code));
                    base.iter().copied().chain(own).collect()
                })
            })
            .collect();
        // Start with one palette for everything, then give the square that
        // suffers most a palette of its own, until there are four.
        let all: Vec<usize> = (0..squares.len()).collect();
        let mut drafts: Vec<Draft> = fixed.iter().flatten().cloned().collect();
        if drafts.is_empty() {
            drafts.push(self.improve(&all, self.seed(&base, &all), base.len()));
        }
        while drafts.len() < 4 {
            let suffers = |&square: &usize| {
                let costs = drafts
                    .iter()
                    .map(|draft| self.square_cost(&squares[square], draft));
                (costs.min().unwrap_or(0), std::cmp::Reverse(square))
            };
            let worst = all.iter().copied().max_by_key(suffers).unwrap_or(0);
            let own = if squares.is_empty() {
                Vec::new()
            } else {
                vec![worst]
            };
            drafts.push(self.improve(&own, self.seed(&base, &own), base.len()));
            // Let the newcomers settle before the next one is added.
            self.settle(&mut drafts, fixed.iter().flatten().count(), base.len(), 3);
        }
        let (holders, cost) = self.settle(
            &mut drafts,
            fixed.iter().flatten().count(),
            base.len(),
            ROUNDS,
        );
        // Put fixed palettes back at their own numbers.
        let mut numbers: Vec<usize> = (0..4).filter(|&i| fixed[i].is_some()).collect();
        numbers.extend((0..4).filter(|&i| fixed[i].is_none()));
        let mut palettes = [[color::BLACK; 3]; 4];
        let mut order = [[0usize; 3]; 4];
        for (draft, &number) in drafts.iter().zip(&numbers) {
            order[number] = [
                draft[base.len()],
                draft[base.len() + 1],
                draft[base.len() + 2],
            ];
            palettes[number] = match self.search.fixed[number] {
                Some(codes) => codes,
                None => {
                    let mut codes = order[number].map(|i| self.table.codes[i]);
                    codes.sort_by_key(|&code| (color::light(code), code));
                    codes
                }
            };
        }
        Found {
            backdrop,
            palettes,
            squares: holders
                .into_iter()
                .map(|holder| numbers[holder] as u8)
                .collect(),
            cost,
        }
    }

    /// Three different colours to start from: the nearest to what is there.
    fn seed(&self, base: &Draft, squares: &[usize]) -> Draft {
        let mut popular: BTreeMap<usize, u64> = BTreeMap::new();
        for &square in squares {
            for &(color, count) in &self.search.squares[square] {
                let near = self.table.nearest_choice(self.search.colors[color]).0;
                *popular.entry(near).or_insert(0) += u64::from(count);
            }
        }
        let mut order: Vec<(u64, usize)> = popular.into_iter().map(|(i, n)| (n, i)).collect();
        order.sort_by_key(|&(n, i)| (std::cmp::Reverse(n), i));
        let mut draft = base.clone();
        for i in order
            .into_iter()
            .map(|(_, i)| i)
            .chain(0..self.table.codes.len())
        {
            if draft.len() == base.len() + 3 {
                break;
            }
            if !draft.contains(&i) {
                draft.push(i);
            }
        }
        draft
    }

    /// Exchange one colour at a time for a better one.
    fn improve(&self, squares: &[usize], mut draft: Draft, first: usize) -> Draft {
        let mut counts: BTreeMap<usize, u64> = BTreeMap::new();
        for &square in squares {
            for &(color, count) in &self.search.squares[square] {
                *counts.entry(color).or_insert(0) += u64::from(count);
            }
        }
        let n = self.table.codes.len();
        for _ in 0..ROUNDS {
            let mut better = false;
            for slot in first..draft.len() {
                let others: Draft = draft
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != slot)
                    .map(|(_, &c)| c)
                    .collect();
                let mut totals = vec![0u64; n];
                for (&color, &count) in &counts {
                    let costs = self.table.of(color);
                    let without = self.table.cost(color, &others);
                    for (candidate, total) in totals.iter_mut().enumerate() {
                        let mut best = without.min(costs[candidate * n + candidate]);
                        for &other in &others {
                            best = best.min(costs[candidate * n + other]);
                        }
                        *total += u64::from(best) * count;
                    }
                }
                let now = totals[draft[slot]];
                let free = (0..n).filter(|candidate| !others.contains(candidate));
                let best = free.min_by_key(|&candidate| (totals[candidate], candidate));
                if let Some(best) = best.filter(|&best| totals[best] < now) {
                    draft[slot] = best;
                    better = true;
                }
            }
            if !better {
                break;
            }
        }
        draft
    }

    /// Give every square its best palette, improve the palettes, and repeat
    /// until nothing changes.
    fn settle(
        &self,
        drafts: &mut [Draft],
        fixed: usize,
        first: usize,
        rounds: usize,
    ) -> (Vec<usize>, u64) {
        let hold = |drafts: &[Draft]| -> (Vec<usize>, u64) {
            let mut total = 0;
            let holders = self.search.squares.iter().map(|square| {
                let costs = drafts
                    .iter()
                    .enumerate()
                    .map(|(i, d)| (self.square_cost(square, d), i));
                let (cost, holder) = costs.min().unwrap_or((0, 0));
                total += cost;
                holder
            });
            (holders.collect(), total)
        };
        let mut best = hold(drafts);
        for _ in 0..rounds {
            let mut tried = drafts.to_vec();
            for (i, draft) in tried.iter_mut().enumerate().skip(fixed) {
                let own: Vec<usize> = (0..best.0.len())
                    .filter(|&square| best.0[square] == i)
                    .collect();
                if !own.is_empty() {
                    *draft = self.improve(&own, draft.clone(), first);
                }
            }
            let result = hold(&tried);
            if result.1 >= best.1 {
                break;
            }
            drafts.clone_from_slice(&tried);
            best = result;
        }
        best
    }
}

/// The colours along the left, right, top and bottom edge of each square.
pub type Edges = [Counts; 4];

/// Let squares change to another palette where that hides their borders. In a
/// smooth sky, an error that stops at the border of a square is seen at once.
pub fn smooth(search: &Search, found: &mut Found, edges: &[Edges], wide: usize) {
    let looks: [Vec<u8>; 4] = std::array::from_fn(|i| {
        found
            .backdrop
            .into_iter()
            .chain(found.palettes[i])
            .collect()
    });
    // How far every colour ends up from itself with each palette.
    let shown: Vec<[([i32; 3], u32); 4]> = search
        .colors
        .iter()
        .map(|&wanted| std::array::from_fn(|i| off(wanted, &looks[i], search.mix)))
        .collect();
    let own = |square: usize, palette: usize| -> u64 {
        let costs = search.squares[square].iter();
        costs
            .map(|&(color, count)| u64::from(shown[color][palette].1) * u64::from(count))
            .sum()
    };
    let average = |square: usize, side: usize, palette: usize| -> [i32; 3] {
        let edge = &edges[square][side];
        let all: i32 = edge.iter().map(|&(_, count)| count as i32).sum();
        let sum = |i: usize| -> i32 {
            edge.iter()
                .map(|&(color, count)| shown[color][palette].0[i] * count as i32)
                .sum()
        };
        std::array::from_fn(|i| sum(i) / all.max(1))
    };
    let high = search.squares.len().div_ceil(wide);
    for _ in 0..ROUNDS {
        let mut better = false;
        for square in 0..search.squares.len() {
            let (x, y) = (square % wide, square / wide);
            let neighbours = [
                (x > 0).then(|| (square - 1, 0, 1)),
                (x + 1 < wide).then(|| (square + 1, 1, 0)),
                (y > 0).then(|| (square - wide, 2, 3)),
                (y + 1 < high).then(|| (square + wide, 3, 2)),
            ];
            let cost = |palette: usize| -> u64 {
                let seams = neighbours.iter().flatten().map(|&(other, mine, theirs)| {
                    let a = average(square, mine, palette);
                    let b = average(other, theirs, usize::from(found.squares[other]));
                    let [r, g, b] = std::array::from_fn(|i| i64::from(a[i] - b[i]));
                    (3 * r * r + 4 * g * g + 2 * b * b) as u64
                });
                own(square, palette) + seams.sum::<u64>() * SEAM
            };
            let now = usize::from(found.squares[square]);
            let best = (0..4).min_by_key(|&palette| (cost(palette), palette != now, palette));
            if let Some(best) = best.filter(|&best| best != now) {
                found.squares[square] = best as u8;
                better = true;
            }
        }
        if !better {
            break;
        }
    }
}

/// What the nearest colour or mix of a palette is off by, and its cost.
fn off(wanted: Rgb, look: &[u8], mix: bool) -> ([i32; 3], u32) {
    let mut best = (u32::MAX, [0; 3]);
    for (i, &a) in look.iter().enumerate() {
        best = best.min((distance(wanted, rgb(a)), rgb(a)));
        for &b in look[..i].iter().take_while(|_| mix) {
            let (cost, quarters) = best_mix(wanted, a, b);
            best = best.min((cost, mixed(rgb(a), rgb(b), quarters)));
        }
    }
    (
        std::array::from_fn(|i| i32::from(best.1[i]) - i32::from(wanted[i])),
        best.0,
    )
}

/// The colour number for one pixel. `look` holds the codes a pixel can have,
/// in order, and `first` is the first one it may use.
pub fn pixel(wanted: Rgb, at: (usize, usize), look: &[u8; 4], first: usize, mix: bool) -> u8 {
    let all = first..4;
    let single = all
        .clone()
        .map(|i| (distance(wanted, rgb(look[i])), i))
        .min()
        .unwrap_or((0, first));
    if !mix {
        return single.1 as u8;
    }
    let mut best = (single.0, single.1, single.1, 0);
    for a in all {
        for b in first..a {
            // The darker one first, whatever the order in the palette is.
            let key = |i: usize| (color::light(look[i]), look[i]);
            let (a, b) = if key(a) <= key(b) { (a, b) } else { (b, a) };
            let (cost, quarters) = best_mix(wanted, look[a], look[b]);
            best = best.min((cost, a, b, quarters));
        }
    }
    let (_, a, b, quarters) = best;
    (if ORDER[at.1 % 2][at.0 % 2] < quarters {
        b
    } else {
        a
    }) as u8
}

/// An 8 by 8 square with its palette.
#[derive(Clone, Copy, Debug)]
pub struct Square {
    pub tile: Tile,
    pub palette: u8,
}

/// How a tile looks: its pixels, and the average of each 2 by 2 part.
struct Look {
    pixels: [Rgb; 64],
    parts: [Rgb; 16],
}

impl Look {
    fn new(tile: &Tile, look: &[u8; 4]) -> Self {
        let pixels = tile.map(|i| rgb(look[usize::from(i)]));
        let parts = std::array::from_fn(|part| {
            let (x, y) = (part % 4 * 2, part / 4 * 2);
            let four =
                [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| pixels[(y + dy) * 8 + x + dx]);
            std::array::from_fn(|i| (four.iter().map(|p| u32::from(p[i])).sum::<u32>() / 4) as u8)
        });
        Self { pixels, parts }
    }

    /// The eye sees the average of small parts first. Two halves of one
    /// pattern are close. An edge in another place is not.
    fn distance(&self, other: &Self, mix: bool) -> u32 {
        let parts = self
            .parts
            .iter()
            .zip(&other.parts)
            .map(|(a, b)| distance(*a, *b) / 16);
        let pixels = self
            .pixels
            .iter()
            .zip(&other.pixels)
            .map(|(a, b)| distance(*a, *b) / 16);
        let weight = if mix { 24 } else { 4 };
        parts.sum::<u32>() * weight + pixels.sum::<u32>()
    }
}

/// Let similar tiles become one until no more than `limit` are left. Gives
/// the new tile of every square.
pub fn merge(squares: &[Square], looks: &[[u8; 4]; 4], limit: usize, mix: bool) -> Vec<Tile> {
    let mut ids: BTreeMap<Tile, usize> = BTreeMap::new();
    let mut tiles: Vec<Tile> = Vec::new();
    let mut kinds: BTreeMap<(usize, u8), u32> = BTreeMap::new();
    let mut of_square = Vec::with_capacity(squares.len());
    for square in squares {
        let id = *ids.entry(square.tile).or_insert_with(|| {
            tiles.push(square.tile);
            tiles.len() - 1
        });
        *kinds.entry((id, square.palette)).or_insert(0) += 1;
        of_square.push((id, square.palette));
    }
    let n = tiles.len();
    if n <= limit {
        return squares.iter().map(|square| square.tile).collect();
    }
    // Every tile as it looks with every palette.
    let seen: Vec<[Look; 4]> = tiles
        .iter()
        .map(|tile| std::array::from_fn(|p| Look::new(tile, &looks[p])))
        .collect();
    // What it costs to show tile `b` wherever tile `a` belongs.
    let mut costs: Vec<Vec<u64>> = vec![vec![0; n]; n];
    for (&(id, palette), &count) in &kinds {
        let p = usize::from(palette);
        for b in 0..n {
            costs[id][b] += u64::from(seen[id][p].distance(&seen[b][p], mix)) * u64::from(count);
        }
    }
    let mut into: Vec<usize> = (0..n).collect();
    let mut alive = vec![true; n];
    let closest = |costs: &[Vec<u64>], alive: &[bool], a: usize| -> (u64, usize) {
        let others = (0..n).filter(|&b| b != a && alive[b]);
        let best = others
            .map(|b| (costs[a][b].saturating_sub(costs[a][a]), b))
            .min();
        best.unwrap_or((u64::MAX, a))
    };
    let mut best: Vec<(u64, usize)> = (0..n).map(|a| closest(&costs, &alive, a)).collect();
    for _ in limit.max(1)..n {
        let Some(a) = (0..n).filter(|&a| alive[a]).min_by_key(|&a| (best[a].0, a)) else {
            break;
        };
        let b = best[a].1;
        alive[a] = false;
        let row = std::mem::take(&mut costs[a]);
        costs[b]
            .iter_mut()
            .zip(row)
            .for_each(|(sum, more)| *sum += more);
        into.iter_mut()
            .filter(|to| **to == a)
            .for_each(|to| *to = b);
        for c in (0..n).filter(|&c| alive[c]) {
            if c == b || best[c].1 == a {
                best[c] = closest(&costs, &alive, c);
            }
        }
    }
    // Now that the survivors are known, let every kind of square choose again,
    // and let every tile become what most of its squares want.
    let live: Vec<usize> = (0..n).filter(|&i| alive[i]).collect();
    let mut table: Vec<Tile> = live.iter().map(|&i| tiles[i]).collect();
    let kinds: Vec<((usize, u8), u32)> = kinds.into_iter().collect();
    let assign = |table: &[Tile]| -> (Vec<usize>, u64) {
        let shown: Vec<[Look; 4]> = table
            .iter()
            .map(|tile| std::array::from_fn(|p| Look::new(tile, &looks[p])))
            .collect();
        let mut total = 0;
        let chosen = kinds.iter().map(|&((id, palette), count)| {
            let p = usize::from(palette);
            let costs = shown
                .iter()
                .enumerate()
                .map(|(i, s)| (seen[id][p].distance(&s[p], mix), i));
            let (cost, chosen) = costs.min().unwrap_or((0, 0));
            total += u64::from(cost) * u64::from(count);
            chosen
        });
        (chosen.collect(), total)
    };
    let (mut chosen, mut total) = assign(&table);
    for _ in 0..4 {
        let mut tried = table.clone();
        for (slot, tile) in tried.iter_mut().enumerate() {
            let own: Vec<&((usize, u8), u32)> = kinds
                .iter()
                .zip(&chosen)
                .filter(|(_, c)| **c == slot)
                .map(|(k, _)| k)
                .collect();
            if own.len() < 2 {
                continue;
            }
            for (i, value) in tile.iter_mut().enumerate() {
                let cost = |v: u8| -> u64 {
                    let costs = own.iter().map(|&&((id, palette), count)| {
                        let p = usize::from(palette);
                        let off = distance(seen[id][p].pixels[i], rgb(looks[p][usize::from(v)]));
                        u64::from(off) * u64::from(count)
                    });
                    costs.sum()
                };
                *value = (0..4)
                    .min_by_key(|&v| (cost(v), v != *value, v))
                    .unwrap_or(0);
            }
        }
        let (next, sum) = assign(&tried);
        if sum >= total {
            break;
        }
        (table, chosen, total) = (tried, next, sum);
    }
    let chosen: BTreeMap<(usize, u8), Tile> = kinds
        .iter()
        .zip(&chosen)
        .map(|((kind, _), &slot)| (*kind, table[slot]))
        .collect();
    of_square.iter().map(|kind| chosen[kind]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stripes(a: u8, b: u8) -> Tile {
        std::array::from_fn(|i| if i % 2 == 0 { a } else { b })
    }

    #[test]
    fn colours_that_fit_are_kept() {
        let codes = [0x0f, 0x01, 0x21, 0x30, 0x06, 0x16, 0x36];
        let colors: Vec<Rgb> = codes.iter().map(|&c| rgb(c)).collect();
        let squares = vec![
            vec![(0, 200), (1, 20), (2, 20), (3, 16)],
            vec![(0, 200), (4, 20), (5, 20), (6, 16)],
        ];
        let found = palettes(&Search {
            colors: &colors,
            squares: &squares,
            backdrop: Backdrop::Free,
            fixed: [None; 4],
            mix: false,
        });
        assert_eq!(found.cost, 0);
        assert_ne!(found.squares[0], found.squares[1]);
    }

    #[test]
    fn fixed_palettes_stay_where_they_are() {
        let colors = [rgb(0x21), rgb(0x16)];
        let fixed = [None, Some([0x16, 0x26, 0x36]), None, None];
        let found = palettes(&Search {
            colors: &colors,
            squares: &[vec![(0, 64)], vec![(1, 64)]],
            backdrop: Backdrop::Fixed(0x0f),
            fixed,
            mix: false,
        });
        assert_eq!(found.palettes[1], [0x16, 0x26, 0x36]);
        assert_eq!((found.squares[1], found.cost), (1, 0));
    }

    #[test]
    fn the_closest_tiles_become_one() {
        let looks = [[0x0f, 0x00, 0x10, 0x30]; 4];
        let mut dot = [0; 64];
        dot[9] = 1;
        let squares =
            [[0; 64], dot, [3; 64], stripes(0, 3)].map(|tile| Square { tile, palette: 0 });
        let merged = merge(&squares, &looks, 3, false);
        assert_eq!(merged[0], merged[1]);
        assert_eq!((merged[2], merged[3]), ([3; 64], stripes(0, 3)));
        assert_eq!(merge(&squares, &looks, 4, false)[1], dot);
        assert_eq!(merge(&squares, &looks, 1, false).len(), 4);
    }

    #[test]
    fn a_mix_of_two_colours_stands_for_one_between() {
        let look = [0x0f, 0x00, 0x10, 0x30];
        let between = mixed(rgb(0x00), rgb(0x10), 2);
        let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|at| pixel(between, at, &look, 0, true));
        assert_eq!(four.iter().filter(|&&i| i == 1).count(), 2);
        assert_eq!(four.iter().filter(|&&i| i == 2).count(), 2);
        assert!(
            [(0, 0), (1, 0)]
                .iter()
                .all(|&at| pixel(rgb(0x10), at, &look, 0, true) == 2)
        );
    }
}
