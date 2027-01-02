//! Making a picture fit with the least visible change: which colours, which
//! palette where, which pixels, and which tiles may become one.
//!
//! Only whole numbers, and ties go to the lower number, so the same picture
//! always gives the same answer.

use super::color::{self, Parts, Rgb, Target, choices, distance, parts, rgb};
use super::fit::{Tile, plain};
use std::collections::BTreeMap;

/// Mixes of two colours, in quarters of the second one, to choose palettes by.
const MIXES: [u32; 3] = [1, 2, 3];
/// Where the second colour of a mix goes first, in a 4 by 4 square. Tiles are
/// a multiple of that, so the same mix is the same tile everywhere.
const ORDER: [[u32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
/// How much a mix of two very different colours is held against it, because it
/// looks like noise. Smaller means more.
const CALM: u32 = 20;
/// Two colours that differ more in brightness than this are never mixed.
const HARSH: i32 = 96 * 16;
/// Rounds of choosing palettes. It settles long before this.
const ROUNDS: usize = 12;
/// Backdrops to try, and how many of them are worth a closer look.
const BACKDROPS: usize = 6;
const CLOSER: usize = 3;
/// Which of the worst served squares may get a palette of its own in turn, and
/// how often that is tried.
const NEWCOMERS: [usize; 4] = [0, 3, 10, 30];
const TRIES: usize = 40;
/// The most squares that change their palette together.
const PATCH: usize = 40;
/// How many codes near each colour are considered for a palette.
const NEAR: usize = 3;

/// A square that gets one palette: how much each colour counts in it.
pub type Counts = Vec<(usize, u32)>;

pub struct Search<'a> {
    /// Every colour of the picture, or of a coarser version of it.
    pub colors: &'a [Rgb],
    pub squares: &'a [Counts],
    /// Shared fourth colour. `None` tries several. Sprites have none at all.
    pub backdrop: Backdrop,
    pub fixed: [Option<[u8; 3]>; 4],
    pub mix: bool,
    /// Where the squares are, when a border between two of them shows.
    pub grid: Option<Grid<'a>>,
}

/// The colours along the left, right, top and bottom edge of each square.
pub type Edges = [Counts; 4];

pub struct Grid<'a> {
    pub edges: &'a [Edges],
    /// Squares in a row.
    pub wide: usize,
    /// How much a visible border between two squares counts, in pixels.
    pub seam: u64,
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
}

pub fn mixed(a: Rgb, b: Rgb, part: u32, of: u32) -> Rgb {
    std::array::from_fn(|i| {
        ((u32::from(a[i]) * (of - part) + u32::from(b[i]) * part + of / 2) / of) as u8
    })
}

/// What a mix of these two costs for being one, or `None` if it is too harsh.
fn noise(one: Rgb, two: Rgb) -> Option<u32> {
    let calm = (parts(one)[0] - parts(two)[0]).abs() <= HARSH;
    calm.then(|| distance(one, two).max(distance(two, one)) / CALM)
}

/// Costs of every colour with every pair of codes.
struct Table {
    codes: Vec<u8>,
    costs: Vec<u32>,
    /// What each pair shows at its best: itself, or its three mixes.
    shows: Vec<Vec<(Parts, u32)>>,
    targets: Vec<Target>,
}

impl Table {
    fn new(search: &Search) -> Self {
        let codes = Self::worth_trying(search);
        let n = codes.len();
        let mut shows = vec![Vec::new(); n * n];
        for a in 0..n {
            shows[a * n + a] = vec![(parts(rgb(codes[a])), 0)];
            for b in (0..a).take_while(|_| search.mix) {
                let (one, two) = (rgb(codes[a]), rgb(codes[b]));
                if let Some(noise) = noise(one, two) {
                    let all = MIXES.map(|q| (parts(mixed(one, two, q, 4)), noise));
                    shows[a * n + b] = all.to_vec();
                }
            }
        }
        let targets: Vec<Target> = search.colors.iter().map(|&c| Target::new(c)).collect();
        let mut costs = vec![u32::MAX / 4; targets.len() * n * n];
        for (target, costs) in targets.iter().zip(costs.chunks_exact_mut(n * n)) {
            for a in 0..n {
                for b in 0..=a {
                    let all = shows[a * n + b].iter();
                    if let Some(cost) = all.map(|&(shown, noise)| target.off(shown) + noise).min() {
                        costs[a * n + b] = cost;
                        costs[b * n + a] = cost;
                    }
                }
            }
        }
        Self {
            codes,
            costs,
            shows,
            targets,
        }
    }

    /// The codes near some colour of the picture. The others cannot win.
    fn worth_trying(search: &Search) -> Vec<u8> {
        let all: Vec<(u8, Parts)> = choices().map(|code| (code, parts(rgb(code)))).collect();
        let mut wanted = std::collections::BTreeSet::from([color::BLACK]);
        for &color in search.colors {
            let target = Target::new(color);
            let mut near: Vec<(u32, u8)> = all
                .iter()
                .map(|&(code, shown)| (target.off(shown), code))
                .collect();
            near.sort_unstable();
            wanted.extend(near.iter().take(NEAR).map(|&(_, code)| code));
        }
        let named = search.fixed.iter().flatten().flatten().copied();
        let backdrop = match search.backdrop {
            Backdrop::Fixed(code) => Some(code),
            _ => None,
        };
        for code in named.chain(backdrop) {
            let code = plain(code);
            let near = all
                .iter()
                .map(|&(own, _)| (distance(rgb(code), rgb(own)), own));
            wanted.extend(near.min().map(|(_, own)| own));
        }
        // Enough to fill every palette with different colours.
        let more = all
            .iter()
            .map(|&(code, _)| code)
            .find(|code| !wanted.contains(code));
        wanted.extend(more.filter(|_| wanted.len() < 4));
        let missing = 5usize.saturating_sub(wanted.len());
        let rest: Vec<u8> = all
            .iter()
            .map(|&(code, _)| code)
            .filter(|code| !wanted.contains(code))
            .collect();
        wanted.extend(rest.into_iter().take(missing));
        wanted.into_iter().collect()
    }

    fn of(&self, color: usize) -> &[u32] {
        let size = self.codes.len() * self.codes.len();
        &self.costs[color * size..][..size]
    }

    fn index(&self, code: u8) -> usize {
        let code = plain(code);
        // The two greys that are never chosen count as their neighbours.
        let same = self.codes.iter().position(|&own| own == code);
        same.unwrap_or_else(|| self.nearest_choice(rgb(code)))
    }

    fn nearest_choice(&self, wanted: Rgb) -> usize {
        let all = self.codes.iter().enumerate();
        let all = all.map(|(i, &code)| (distance(wanted, rgb(code)), i));
        all.min().map_or(0, |(_, i)| i)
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

    /// What a colour turns into with a palette, less what it should be.
    fn error(&self, color: usize, palette: &[usize]) -> Parts {
        let n = self.codes.len();
        let target = &self.targets[color];
        let mut best = (u32::MAX, [0; 3]);
        for (i, &a) in palette.iter().enumerate() {
            for &b in &palette[..=i] {
                let costs = self.shows[a.max(b) * n + a.min(b)].iter();
                best = costs.fold(best, |best, &(shown, noise)| {
                    best.min((target.off(shown) + noise, shown))
                });
            }
        }
        let wanted = target.parts();
        std::array::from_fn(|i| best.1[i] - wanted[i])
    }
}

/// One palette while it is being improved. The backdrop comes first, if any.
type Draft = Vec<usize>;

struct Work<'a> {
    search: &'a Search<'a>,
    table: Table,
    /// The colours nearest to each colour of the picture.
    near: Vec<usize>,
}

/// Four palettes, which one each square has, and what that costs.
#[derive(Clone)]
struct Plan {
    drafts: Vec<Draft>,
    holders: Vec<usize>,
    cost: u64,
}

/// Choose the backdrop, four palettes, and one of them for every square.
pub fn palettes(search: &Search) -> Found {
    let table = Table::new(search);
    let near = search
        .colors
        .iter()
        .map(|&c| table.nearest_choice(c))
        .collect();
    let work = Work {
        search,
        table,
        near,
    };
    let backdrops: Vec<Option<u8>> = match search.backdrop {
        Backdrop::Clear => vec![None],
        Backdrop::Fixed(code) => vec![Some(code)],
        Backdrop::Free => work.likely_backdrops().into_iter().map(Some).collect(),
    };
    let mut plans: Vec<(Option<u8>, Plan)> = backdrops
        .into_iter()
        .map(|backdrop| (backdrop, work.start(&work.base(backdrop))))
        .collect();
    plans.sort_by_key(|(_, plan)| plan.cost);
    plans.truncate(CLOSER);
    let closer = plans
        .into_iter()
        .map(|(backdrop, plan)| (backdrop, work.closer(&work.base(backdrop), plan)));
    let best = closer.min_by_key(|(_, plan)| plan.cost);
    match best {
        Some((backdrop, plan)) => work.found(backdrop, plan),
        None => Found {
            backdrop: None,
            palettes: [[color::BLACK; 3]; 4],
            squares: vec![0; search.squares.len()],
        },
    }
}

impl Work<'_> {
    /// Black, and the colours found in the most squares.
    fn likely_backdrops(&self) -> Vec<u8> {
        let mut popular: BTreeMap<usize, u32> = BTreeMap::new();
        for square in self.search.squares {
            let mut seen: Vec<usize> = square.iter().map(|&(color, _)| self.near[color]).collect();
            seen.sort_unstable();
            seen.dedup();
            for code in seen {
                *popular.entry(code).or_insert(0) += 1;
            }
        }
        let mut order: Vec<(u32, u8)> = popular
            .into_iter()
            .map(|(code, n)| (n, self.table.codes[code]))
            .collect();
        order.sort_by_key(|&(n, code)| (std::cmp::Reverse(n), code));
        let others = order
            .into_iter()
            .map(|(_, code)| code)
            .filter(|&c| c != color::BLACK);
        std::iter::once(color::BLACK)
            .chain(others.take(BACKDROPS - 1))
            .collect()
    }

    fn base(&self, backdrop: Option<u8>) -> Draft {
        backdrop
            .iter()
            .map(|&code| self.table.index(code))
            .collect()
    }

    /// The palettes that may not change, with the backdrop.
    fn fixed(&self, base: &Draft) -> Vec<Draft> {
        let fixed = self.search.fixed.iter().flatten();
        fixed
            .map(|codes| {
                let own = codes.iter().map(|&code| self.table.index(code));
                base.iter().copied().chain(own).collect()
            })
            .collect()
    }

    fn square_cost(&self, square: &Counts, palette: &Draft) -> u64 {
        let costs = square
            .iter()
            .map(|&(color, count)| u64::from(self.table.cost(color, palette)) * u64::from(count));
        costs.sum()
    }

    /// Start with one palette for everything, then give the square that suffers
    /// most a palette of its own, until there are four.
    fn start(&self, base: &Draft) -> Plan {
        let squares = self.search.squares;
        let all: Vec<usize> = (0..squares.len()).collect();
        let mut drafts = self.fixed(base);
        let fixed = drafts.len();
        if drafts.is_empty() {
            drafts.push(self.improve(&all, self.seed(base, &all), base.len()));
        }
        while drafts.len() < 4 {
            self.add(&mut drafts, base, 0);
            // Let the newcomers settle before the next one is added.
            self.settle(&mut drafts, fixed, base.len(), 3, false);
        }
        let (holders, cost) = self.settle(&mut drafts, fixed, base.len(), ROUNDS, false);
        Plan {
            drafts,
            holders,
            cost,
        }
    }

    /// A palette for the square that is served worst, or for one that is served
    /// a little less badly.
    fn add(&self, drafts: &mut Vec<Draft>, base: &Draft, rank: usize) {
        let squares = self.search.squares;
        let suffers = |square: usize| {
            let costs = drafts
                .iter()
                .map(|draft| self.square_cost(&squares[square], draft));
            (std::cmp::Reverse(costs.min().unwrap_or(0)), square)
        };
        let mut order: Vec<_> = (0..squares.len()).map(suffers).collect();
        order.sort_unstable();
        let worst: Vec<usize> = order
            .iter()
            .skip(rank)
            .take(1)
            .map(|(_, square)| *square)
            .collect();
        drafts.push(self.improve(&worst, self.seed(base, &worst), base.len()));
    }

    /// Look at the borders between squares as well, and try to do without each
    /// palette in turn, for a better use of its place.
    fn closer(&self, base: &Draft, mut plan: Plan) -> Plan {
        let fixed = self.search.fixed.iter().flatten().count();
        let settle = |drafts: &mut Vec<Draft>| self.settle(drafts, fixed, base.len(), ROUNDS, true);
        (plan.holders, plan.cost) = settle(&mut plan.drafts);
        // Every palette with every newcomer, until a whole round brings nothing.
        let choices: Vec<(usize, usize)> = NEWCOMERS
            .iter()
            .flat_map(|&rank| (fixed..4).map(move |out| (out, rank)))
            .collect();
        let (mut at, mut since) = (0, 0);
        for _ in 0..TRIES {
            if since >= choices.len() || plan.cost == 0 {
                break;
            }
            let (out, rank) = choices[at % choices.len()];
            (at, since) = (at + 1, since + 1);
            let mut drafts = plan.drafts.clone();
            drafts.remove(out);
            self.settle(&mut drafts, fixed, base.len(), 2, false);
            self.add(&mut drafts, base, rank);
            let (holders, cost) = settle(&mut drafts);
            if cost < plan.cost {
                plan = Plan {
                    drafts,
                    holders,
                    cost,
                };
                since = 0;
            }
        }
        plan
    }

    /// Put fixed palettes back at their own numbers, and order the others.
    fn found(&self, backdrop: Option<u8>, plan: Plan) -> Found {
        let fixed = self.search.fixed;
        let first = usize::from(backdrop.is_some());
        let mut numbers: Vec<usize> = (0..4).filter(|&i| fixed[i].is_some()).collect();
        numbers.extend((0..4).filter(|&i| fixed[i].is_none()));
        let mut palettes = [[color::BLACK; 3]; 4];
        for (draft, &number) in plan.drafts.iter().zip(&numbers) {
            palettes[number] = fixed[number].unwrap_or_else(|| {
                let mut codes: [u8; 3] =
                    std::array::from_fn(|i| self.table.codes[draft[first + i]]);
                codes.sort_by_key(|&code| (color::light(code), code));
                codes
            });
        }
        Found {
            backdrop,
            palettes,
            squares: plan
                .holders
                .iter()
                .map(|&holder| numbers[holder] as u8)
                .collect(),
        }
    }

    /// Three different colours to start from: the nearest to what is there.
    fn seed(&self, base: &Draft, squares: &[usize]) -> Draft {
        let mut popular: BTreeMap<usize, u64> = BTreeMap::new();
        for &square in squares {
            for &(color, count) in &self.search.squares[square] {
                *popular.entry(self.near[color]).or_insert(0) += u64::from(count);
            }
        }
        let mut order: Vec<(u64, usize)> = popular.into_iter().map(|(i, n)| (n, i)).collect();
        order.sort_by_key(|&(n, i)| (std::cmp::Reverse(n), i));
        let mut draft = base.clone();
        let rest = 0..self.table.codes.len();
        for i in order.into_iter().map(|(_, i)| i).chain(rest) {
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
        let mut counts = vec![0u64; self.search.colors.len()];
        for &square in squares {
            for &(color, count) in &self.search.squares[square] {
                counts[color] += u64::from(count);
            }
        }
        let counts: Vec<(usize, u64)> = counts
            .into_iter()
            .enumerate()
            .filter(|(_, count)| *count > 0)
            .collect();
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
                for &(color, count) in &counts {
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
    /// until nothing gets better.
    fn settle(
        &self,
        drafts: &mut [Draft],
        fixed: usize,
        first: usize,
        rounds: usize,
        seams: bool,
    ) -> (Vec<usize>, u64) {
        let mut best = self.hold(drafts, seams);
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
            let result = self.hold(&tried, seams);
            if result.1 >= best.1 {
                break;
            }
            drafts.clone_from_slice(&tried);
            best = result;
        }
        best
    }

    /// The best palette for every square, and what that costs. An error that
    /// stops at the border of a square is seen at once in a smooth sky, so
    /// with `seams` a square may take another palette to hide its borders.
    fn hold(&self, drafts: &[Draft], seams: bool) -> (Vec<usize>, u64) {
        let own: Vec<Vec<u64>> = self
            .search
            .squares
            .iter()
            .map(|square| {
                drafts
                    .iter()
                    .map(|draft| self.square_cost(square, draft))
                    .collect()
            })
            .collect();
        let cheapest = |costs: &Vec<u64>| (0..costs.len()).min_by_key(|&i| (costs[i], i));
        let mut holders: Vec<usize> = own.iter().map(|c| cheapest(c).unwrap_or(0)).collect();
        let Some(grid) = self.search.grid.as_ref().filter(|_| seams) else {
            let cost = own
                .iter()
                .zip(&holders)
                .map(|(costs, &holder)| costs[holder])
                .sum();
            return (holders, cost);
        };
        // How far every colour ends up from itself with each palette.
        let errors: Vec<Vec<Parts>> = (0..self.search.colors.len())
            .map(|color| {
                drafts
                    .iter()
                    .map(|draft| self.table.error(color, draft))
                    .collect()
            })
            .collect();
        let averages: Vec<[Vec<Parts>; 4]> = grid
            .edges
            .iter()
            .map(|sides| {
                std::array::from_fn(|side| {
                    let edge = &sides[side];
                    let all: i32 = edge.iter().map(|&(_, count)| count as i32).sum();
                    let average = |palette: usize| -> Parts {
                        std::array::from_fn(|i| {
                            let sum: i32 = edge
                                .iter()
                                .map(|&(color, count)| errors[color][palette][i] * count as i32)
                                .sum();
                            sum / all.max(1)
                        })
                    };
                    (0..drafts.len()).map(average).collect()
                })
            })
            .collect();
        let high = holders.len().div_ceil(grid.wide);
        let border = |square: usize, palette: usize, side: Side, holders: &[usize]| -> u64 {
            let (other, mine, theirs) = side;
            let a = averages[square][mine][palette];
            let b = averages[other][theirs][holders[other]];
            let [light, blue, red] = std::array::from_fn(|i| i64::from(a[i] - b[i]));
            let off = (6 * light * light + 10 * (blue * blue + red * red)) as u64 / 256;
            // Every pixel counts as four, see `Counts`.
            off * grid.seam * 4
        };
        let seam = |square: usize, palette: usize, holders: &[usize]| -> u64 {
            sides(square % grid.wide, square / grid.wide, grid.wide, high)
                .map(|side| border(square, palette, side, holders))
                .sum()
        };
        for _ in 0..ROUNDS {
            let mut better = false;
            for square in 0..holders.len() {
                let now = holders[square];
                let cost = |palette: usize| own[square][palette] + seam(square, palette, &holders);
                let best = (0..drafts.len())
                    .min_by_key(|&palette| (cost(palette), palette != now, palette));
                if let Some(best) = best.filter(|&best| best != now) {
                    holders[square] = best;
                    better = true;
                }
            }
            // A patch of several squares cannot change one by one, because each
            // would stand out from the rest. So let whole patches change too.
            for patch in patches(&holders, grid.wide) {
                let now = holders[patch[0]];
                let mut cost = |palette: usize| -> u64 {
                    patch.iter().for_each(|&square| holders[square] = palette);
                    let costs = patch.iter().map(|&square| {
                        let (x, y) = (square % grid.wide, square / grid.wide);
                        let inside = sides(x, y, grid.wide, high)
                            .filter(|(other, _, _)| patch.binary_search(other).is_ok());
                        // Borders inside the patch are counted from both sides.
                        let twice: u64 = inside
                            .map(|side| border(square, palette, side, &holders))
                            .sum();
                        2 * own[square][palette] + 2 * seam(square, palette, &holders) - twice
                    });
                    costs.sum()
                };
                let best = (0..drafts.len())
                    .map(|palette| (cost(palette), palette != now, palette))
                    .min()
                    .map_or(now, |(_, _, palette)| palette);
                patch.iter().for_each(|&square| holders[square] = best);
                better |= best != now;
            }
            if !better {
                break;
            }
        }
        // Every seam is seen from both sides.
        let cost = (0..holders.len()).map(|square| {
            own[square][holders[square]] + seam(square, holders[square], &holders) / 2
        });
        let cost = cost.sum();
        (holders, cost)
    }
}

/// A neighbour of a square, which edge of the square touches it, and which of
/// its own edges that is.
type Side = (usize, usize, usize);

fn sides(x: usize, y: usize, wide: usize, high: usize) -> impl Iterator<Item = Side> {
    let square = y * wide + x;
    let all = [
        (x > 0).then(|| (square - 1, 0, 1)),
        (x + 1 < wide).then(|| (square + 1, 1, 0)),
        (y > 0).then(|| (square - wide, 2, 3)),
        (y + 1 < high).then(|| (square + wide, 3, 2)),
    ];
    all.into_iter().flatten()
}

/// Neighbouring squares with the same palette, where that is more than one
/// square and less than a large part of the picture. Each list is in order.
fn patches(holders: &[usize], wide: usize) -> Vec<Vec<usize>> {
    let high = holders.len().div_ceil(wide);
    let mut seen = vec![false; holders.len()];
    let mut out = Vec::new();
    for first in 0..holders.len() {
        if seen[first] {
            continue;
        }
        seen[first] = true;
        let mut patch = vec![first];
        let mut at = 0;
        while let Some(&square) = patch.get(at) {
            at += 1;
            for (other, _, _) in sides(square % wide, square / wide, wide, high) {
                if !seen[other] && holders[other] == holders[square] {
                    seen[other] = true;
                    patch.push(other);
                }
            }
        }
        if (2..=PATCH).contains(&patch.len()) {
            patch.sort_unstable();
            out.push(patch);
        }
    }
    out
}

/// The colour number for one pixel. `look` holds the codes a pixel can have,
/// in order, and `first` is the first one it may use.
pub fn pixel(wanted: Rgb, at: (usize, usize), look: &[u8; 4], first: usize, mix: bool) -> u8 {
    let target = Target::new(wanted);
    let all = first..4;
    let shown = look.map(|code| parts(rgb(code)));
    let single = all.clone().map(|i| (target.off(shown[i]), i)).min();
    let single = single.unwrap_or((0, first));
    if !mix {
        return single.1 as u8;
    }
    let mut best = (single.0, single.1, single.1, 0);
    for a in all {
        for b in first..a {
            // The darker one first, whatever the order in the palette is.
            let key = |i: usize| (color::light(look[i]), look[i]);
            let (a, b) = if key(a) <= key(b) { (a, b) } else { (b, a) };
            let (one, two) = (rgb(look[a]), rgb(look[b]));
            let Some(noise) = noise(one, two) else {
                continue;
            };
            let part = share(target.parts(), shown[a], shown[b]);
            let cost = target.off(parts(mixed(one, two, part, 16))) + noise;
            best = best.min((cost, a, b, part));
        }
    }
    let (_, a, b, part) = best;
    (if ORDER[at.1 % 4][at.0 % 4] < part {
        b
    } else {
        a
    }) as u8
}

/// How much of `b` to mix into `a` to come closest to `wanted`, in sixteenths.
fn share(wanted: Parts, a: Parts, b: Parts) -> u32 {
    let (mut along, mut whole) = (0i64, 0i64);
    for i in 0..3 {
        let step = i64::from(b[i] - a[i]);
        along += step * i64::from(wanted[i] - a[i]);
        whole += step * step;
    }
    let part = (along * 16 + whole / 2) / whole.max(1);
    // Even steps only. Every step is another pattern, and tiles are few.
    (part.clamp(0, 16) as u32).div_ceil(2) * 2
}

/// An 8 by 8 square with its palette.
#[derive(Clone, Copy, Debug)]
pub struct Square {
    pub tile: Tile,
    pub palette: u8,
}

/// How a tile looks: its pixels, and the average of each 2 by 2 part.
struct Look {
    pixels: [Parts; 64],
    parts: [Parts; 16],
}

/// How different two looks are. Nobody wanted one of the two more than the
/// other here, so this is simpler than [`distance`], and it runs a million
/// times.
fn apart<const N: usize>(one: &[Parts; N], two: &[Parts; N]) -> u32 {
    let mut sum = 0;
    for (a, b) in one.iter().zip(two) {
        let (light, blue, red) = (a[0] - b[0], a[1] - b[1], a[2] - b[2]);
        sum += (6 * light * light + 10 * (blue * blue + red * red)) as u32 / 4096;
    }
    sum
}

impl Look {
    fn new(tile: &Tile, look: &[Parts; 4]) -> Self {
        let pixels = tile.map(|i| look[usize::from(i)]);
        let parts = std::array::from_fn(|part| {
            let (x, y) = (part % 4 * 2, part / 4 * 2);
            let four =
                [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| pixels[(y + dy) * 8 + x + dx]);
            std::array::from_fn(|i| four.iter().map(|p| p[i]).sum::<i32>() / 4)
        });
        Self { pixels, parts }
    }

    /// The eye sees the average of small parts first. Two halves of one
    /// pattern are close. An edge in another place is not.
    fn distance(&self, other: &Self, mix: bool) -> u32 {
        let weight = if mix { 24 } else { 4 };
        apart(&self.parts, &other.parts) * weight + apart(&self.pixels, &other.pixels)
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
    let looks = looks.map(|look| look.map(|code| parts(rgb(code))));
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
                        let off = apart(&[seen[id][p].pixels[i]], &[looks[p][usize::from(v)]]);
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

    /// Whether every square can show each of its colours as it is.
    fn exact(found: &Found, colors: &[Rgb], squares: &[Counts]) -> bool {
        squares
            .iter()
            .zip(&found.squares)
            .all(|(square, &palette)| {
                let own = found.palettes[usize::from(palette)];
                let shown = own.into_iter().chain(found.backdrop).map(rgb);
                square
                    .iter()
                    .all(|&(color, _)| shown.clone().any(|rgb| rgb == colors[color]))
            })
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
            grid: None,
        });
        assert!(exact(&found, &colors, &squares));
        assert_ne!(found.squares[0], found.squares[1]);
    }

    #[test]
    fn fixed_palettes_stay_where_they_are() {
        let colors = [rgb(0x21), rgb(0x16)];
        let fixed = [None, Some([0x16, 0x26, 0x36]), None, None];
        let squares = [vec![(0, 64)], vec![(1, 64)]];
        let found = palettes(&Search {
            colors: &colors,
            squares: &squares,
            backdrop: Backdrop::Fixed(0x0f),
            fixed,
            mix: false,
            grid: None,
        });
        assert_eq!(found.palettes[1], [0x16, 0x26, 0x36]);
        assert_eq!(found.squares[1], 1);
        assert!(exact(&found, &colors, &squares));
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
        let between = mixed(rgb(0x00), rgb(0x10), 2, 4);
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
