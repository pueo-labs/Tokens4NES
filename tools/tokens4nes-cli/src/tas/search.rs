//! Savestate search for the fewest frames to a goal.
//!
//! Every method spends the same currency, emulated frames, and stops when its
//! budget is gone. Restoring a snapshot is free; every frame stepped costs one.
//! All methods share one action model: tap a button mask for `hold` frames,
//! then release for `wait` frames, with the goal checked after every frame.
//!
//! - `random`: restart from power-on with random actions until the horizon.
//! - `beam`: keep the best `width` states per depth, scored by goal progress
//!   and novelty of their cell (discovered RAM variables plus screen text).
//! - `go-explore`: archive the earliest-reached state of every cell, pick
//!   rarely chosen cells, restore and explore from them (Ecoffet et al. 2021).
//! - `optimize`: frame-perfect local search on a finished route. Each press is
//!   moved to the earliest frame within a window, shortened or removed, and
//!   kept only if the goal is still reached no later.

use super::goal::Goal;
use super::observe::Rng;
use crate::nes_emu::machine::Machine;
use crate::nes_emu::snapshot::Snapshot;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Random,
    Beam,
    GoExplore,
}

impl Method {
    pub fn name(self) -> &'static str {
        match self {
            Method::Random => "random",
            Method::Beam => "beam",
            Method::GoExplore => "go-explore",
        }
    }
    pub fn parse(s: &str) -> Result<Method, String> {
        match s {
            "random" => Ok(Method::Random),
            "beam" => Ok(Method::Beam),
            "go-explore" | "goexplore" => Ok(Method::GoExplore),
            _ => Err(format!("unknown search method '{s}' (random, beam, go-explore)")),
        }
    }
}

pub struct Problem<'a> {
    pub rom: &'a [u8],
    pub battery: Option<&'a [u8]>,
    pub goal: Goal,
    /// No route may run longer than this many frames.
    pub horizon: u32,
    /// Button masks the search may tap (zero, a wait, is always allowed).
    pub actions: Vec<u8>,
    /// RAM addresses whose values, with the screen text, form a novelty cell.
    pub cell_vars: Vec<u16>,
    /// End the search at the first route to the goal instead of spending the
    /// rest of the budget on faster ones.
    pub stop_at_first: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Outcome {
    /// Frames from power-on until the goal first held, if found.
    pub goal_frames: Option<u32>,
    /// One mask per frame, ending on the goal frame.
    pub inputs: Vec<u8>,
    pub frames_used: u64,
    /// Budget spent when the first route to the goal was found.
    pub first_hit_after: Option<u64>,
    pub cells: usize,
}

const WAITS: [u32; 8] = [0, 1, 2, 4, 8, 12, 16, 32];

/// Go-Explore selection weight per unit of goal progress (see `Cell::weight`).
const LEVEL_WEIGHT: f64 = 60.0;

struct Run<'a> {
    p: &'a Problem<'a>,
    m: Machine,
    budget: u64,
    used: u64,
    best: Outcome,
    power_on: Snapshot,
}

fn fnv(bytes: impl IntoIterator<Item = u8>) -> u64 {
    bytes.into_iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

impl<'a> Run<'a> {
    fn new(p: &'a Problem<'a>, budget: u64) -> Result<Self, String> {
        let m = Machine::open(p.rom, p.battery)?;
        let power_on = m.save();
        Ok(Self { p, m, budget, used: 0, best: Outcome::default(), power_on })
    }

    fn exhausted(&self) -> bool {
        self.used >= self.budget || self.limit() == 0 || (self.p.stop_at_first && self.best.goal_frames.is_some())
    }

    /// Frames any new route must beat.
    fn limit(&self) -> u32 {
        self.best.goal_frames.map_or(self.p.horizon, |f| f.saturating_sub(1)).min(self.p.horizon)
    }

    fn cell(&self) -> u64 {
        let ram = self.m.ram();
        // Letters and digits only: borders, tracks and cursors drawn in punctuation
        // animate every few frames and would make every frame a new cell.
        // The bytes the goal names come first: a step toward completion is always a new cell.
        fnv(self.p.goal.state_bytes(&self.m).into_iter().chain(self.p.cell_vars.iter().map(|&a| ram[usize::from(a)])).chain(self.m.screen_text().bytes().filter(u8::is_ascii_alphanumeric)))
    }

    /// Step `mask` for `n` frames, appending to `log`. Returns Some(true) when
    /// the goal holds, Some(false) when the run is dead or over the limit or
    /// budget, None to continue.
    fn play(&mut self, mask: u8, n: u32, log: &mut Vec<u8>) -> Result<Option<bool>, String> {
        for _ in 0..n {
            if self.exhausted() || self.m.frame() >= self.limit() {
                return Ok(Some(false));
            }
            self.m.step(mask)?;
            self.used += 1;
            log.push(mask);
            if self.p.goal.holds(&self.m) {
                let frames = self.m.frame();
                if self.best.goal_frames.is_none_or(|b| frames < b) {
                    self.best.goal_frames = Some(frames);
                    self.best.inputs = log.clone();
                    self.best.first_hit_after.get_or_insert(self.used);
                }
                return Ok(Some(true));
            }
            if self.p.goal.dead(&self.m) {
                return Ok(Some(false));
            }
        }
        Ok(None)
    }

    fn random_action(&self, rng: &mut Rng) -> (u8, u32, u32) {
        let mask = if self.p.actions.is_empty() || rng.chance(1, 5) { 0 } else { self.p.actions[rng.below(self.p.actions.len())] };
        let hold = 1 + rng.below(2) as u32;
        (mask, hold, WAITS[rng.below(WAITS.len())])
    }

    /// Tap then release. Same return convention as [`Run::play`].
    fn act(&mut self, (mask, hold, wait): (u8, u32, u32), log: &mut Vec<u8>) -> Result<Option<bool>, String> {
        if mask == 0 {
            return self.play(0, hold + wait, log);
        }
        if let Some(r) = self.play(mask, hold, log)? {
            return Ok(Some(r));
        }
        self.play(0, wait.max(1), log)
    }

    fn finish(mut self, cells: usize) -> Outcome {
        self.best.frames_used = self.used;
        self.best.cells = cells;
        self.best
    }
}

pub fn search(p: &Problem, method: Method, budget: u64, seed: u64) -> Result<Outcome, String> {
    match method {
        Method::Random => random(p, budget, seed),
        Method::Beam => beam(p, budget, seed, 16),
        Method::GoExplore => go_explore(p, budget, seed),
    }
}

fn random(p: &Problem, budget: u64, seed: u64) -> Result<Outcome, String> {
    let mut run = Run::new(p, budget)?;
    let mut rng = Rng::new(seed);
    let mut cells = HashSet::new();
    while !run.exhausted() {
        let snap = run.power_on.clone();
        run.m.load(&snap)?;
        let mut log = Vec::new();
        loop {
            let a = run.random_action(&mut rng);
            let r = run.act(a, &mut log)?;
            cells.insert(run.cell());
            if r.is_some() {
                break;
            }
        }
    }
    let n = cells.len();
    Ok(run.finish(n))
}

struct Node {
    snap: Snapshot,
    log: Vec<u8>,
    score: f64,
    found: u32,
}

fn beam(p: &Problem, budget: u64, seed: u64, width: usize) -> Result<Outcome, String> {
    let mut run = Run::new(p, budget)?;
    let mut rng = Rng::new(seed);
    let mut seen: HashSet<u64> = HashSet::new();
    seen.insert(run.cell());
    let mut beam = vec![Node { snap: run.power_on.clone(), log: Vec::new(), score: 0.0, found: 0 }];
    while !run.exhausted() {
        let mut children: Vec<(u64, Node)> = Vec::new();
        for node in &beam {
            // Every button once with a random wait, plus two pure waits.
            let mut actions: Vec<(u8, u32, u32)> = p.actions.iter().map(|&m| (m, 1, WAITS[rng.below(WAITS.len())])).collect();
            actions.push((0, 1, 7));
            actions.push((0, 1, 31));
            for a in actions {
                if run.exhausted() {
                    break;
                }
                run.m.load(&node.snap)?;
                let mut log = node.log.clone();
                if run.act(a, &mut log)?.is_some() {
                    continue;
                }
                let cell = run.cell();
                let novel = !seen.contains(&cell);
                let found = node.found + u32::from(novel);
                let frame = f64::from(run.m.frame());
                let score = 10.0 * p.goal.progress(&run.m) + f64::from(found) + if novel { 2.0 } else { 0.0 } - frame / f64::from(p.horizon.max(1));
                children.push((cell, Node { snap: run.m.save(), log, score, found }));
            }
        }
        for (cell, _) in &children {
            seen.insert(*cell);
        }
        if children.is_empty() {
            // Every branch ended (goal, death or limit): start over from power-on.
            beam = vec![Node { snap: run.power_on.clone(), log: Vec::new(), score: 0.0, found: 0 }];
            continue;
        }
        // One node per cell (the best scoring), then the top `width`.
        children.sort_by(|a, b| b.1.score.total_cmp(&a.1.score));
        let mut kept = HashSet::new();
        beam = children.into_iter().filter(|(c, _)| kept.insert(*c)).map(|(_, n)| n).take(width).collect();
    }
    let n = seen.len();
    Ok(run.finish(n))
}

struct Cell {
    snap: Snapshot,
    log: Vec<u8>,
    frame: u32,
    chosen: u32,
    seen: u32,
    since_new: u32,
    /// Goal level (`Goal::level`, 0..=1) when the cell was archived.
    progress: f64,
}

impl Cell {
    fn new(snap: Snapshot, log: Vec<u8>, frame: u32, progress: f64) -> Self {
        Self { snap, log, frame, chosen: 0, seen: 0, since_new: 0, progress }
    }
    /// Count-based selection weight from Go-Explore: cells rarely chosen,
    /// rarely re-reached, or recently productive are picked more often.
    fn weight(&self) -> f64 {
        let w = |n: u32| 1.0 / (1.0 + f64::from(n)).sqrt();
        // Cells nearer the goal are worth far more, like the level preference in
        // Go-Explore with domain knowledge: one more Tin Roof point (a level
        // step of 0.05) multiplies the weight by 20, one more solved Museum case
        // or caught comet (0.083) by about 150, so search spends its frames at
        // the furthest level while the counts still spread it across that level.
        (w(self.chosen) + w(self.seen) + w(self.since_new)) * (LEVEL_WEIGHT * self.progress).exp()
    }
}

fn go_explore(p: &Problem, budget: u64, seed: u64) -> Result<Outcome, String> {
    let mut run = Run::new(p, budget)?;
    let mut rng = Rng::new(seed);
    let mut archive: HashMap<u64, Cell> = HashMap::new();
    let mut order: Vec<u64> = Vec::new();
    let start = run.cell();
    archive.insert(start, Cell::new(run.power_on.clone(), Vec::new(), 0, 0.0));
    order.push(start);
    while !run.exhausted() {
        // Cells at or past the current best can never lead to a faster route.
        let limit = run.limit();
        order.retain(|k| archive[k].frame < limit || *k == start);
        // `order` is insertion order, so selection is deterministic per seed.
        let weights: Vec<f64> = order.iter().map(|k| archive[k].weight()).collect();
        let total: f64 = weights.iter().sum();
        let mut pick = (rng.next() as f64 / u64::MAX as f64) * total;
        let mut key = *order.last().expect("the start cell is never removed");
        for (k, w) in order.iter().zip(&weights) {
            if pick < *w {
                key = *k;
                break;
            }
            pick -= w;
        }
        let entry = archive.get_mut(&key).expect("picked from the archive");
        entry.chosen += 1;
        entry.since_new += 1;
        let (snap, mut log) = (entry.snap.clone(), entry.log.clone());
        run.m.load(&snap)?;
        let mut productive = false;
        for _ in 0..8 {
            let a = run.random_action(&mut rng);
            let r = run.act(a, &mut log)?;
            if r.is_some() {
                break;
            }
            let cell = run.cell();
            let frame = run.m.frame();
            match archive.get_mut(&cell) {
                Some(c) if frame < c.frame => {
                    c.snap = run.m.save();
                    c.log = log.clone();
                    c.frame = frame;
                    c.seen += 1;
                    productive = true;
                }
                Some(c) => c.seen += 1,
                None => {
                    archive.insert(cell, Cell::new(run.m.save(), log.clone(), frame, p.goal.level(&run.m)));
                    order.push(cell);
                    productive = true;
                }
            }
        }
        if productive {
            archive.get_mut(&key).expect("still archived").since_new = 0;
        }
    }
    let n = archive.len();
    Ok(run.finish(n))
}

/// Contiguous runs of one nonzero mask: (start frame, length, mask).
fn presses(inputs: &[u8]) -> Vec<(usize, usize, u8)> {
    let mut out: Vec<(usize, usize, u8)> = Vec::new();
    for (f, &m) in inputs.iter().enumerate() {
        if m == 0 {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.2 == m && last.0 + last.1 == f => last.1 += 1,
            _ => out.push((f, 1, m)),
        }
    }
    out
}

fn render(presses: &[(usize, usize, u8)], len: usize) -> Vec<u8> {
    let mut v = vec![0u8; len];
    for &(s, l, m) in presses {
        for slot in v.iter_mut().skip(s).take(l) {
            *slot = m;
        }
    }
    v
}

pub struct Optimized {
    pub goal_frames: u32,
    pub inputs: Vec<u8>,
    pub frames_used: u64,
    pub passes: u32,
}

/// Frame-perfect local search on a route that reaches the goal in `inputs.len()`
/// frames. Snapshots along the current best route make each trial cost only
/// the frames from the edit point to the goal.
pub fn optimize(p: &Problem, inputs: &[u8], window: usize, budget: u64) -> Result<Optimized, String> {
    let mut m = Machine::open(p.rom, p.battery)?;
    let mut used = 0u64;
    // Replay the route, keeping the state before every frame.
    let trace = |m: &mut Machine, inputs: &[u8], used: &mut u64| -> Result<(Vec<Snapshot>, Option<u32>), String> {
        m.load(&Machine::open(p.rom, p.battery)?.save())?;
        let mut snaps = Vec::with_capacity(inputs.len());
        for &mask in inputs {
            snaps.push(m.save());
            m.step(mask)?;
            *used += 1;
            if p.goal.holds(m) {
                return Ok((snaps, Some(m.frame())));
            }
        }
        Ok((snaps, None))
    };
    let (mut snaps, reached) = trace(&mut m, inputs, &mut used)?;
    let mut best_frames = reached.ok_or("the route given to optimize does not reach the goal")?;
    let mut best = inputs[..best_frames as usize].to_vec();
    let mut passes = 0;
    // Try a candidate from frame `from` on; Some(goal frames) if it is no worse.
    let trial = |m: &mut Machine, snaps: &[Snapshot], cand: &[u8], from: usize, limit: u32, used: &mut u64| -> Result<Option<u32>, String> {
        m.load(&snaps[from])?;
        for &mask in &cand[from..] {
            if m.frame() >= limit {
                return Ok(None);
            }
            m.step(mask)?;
            *used += 1;
            if p.goal.holds(m) {
                return Ok(Some(m.frame()));
            }
            if p.goal.dead(m) {
                return Ok(None);
            }
        }
        Ok(None)
    };
    loop {
        passes += 1;
        let mut improved = false;
        let mut i = 0;
        while i < presses(&best).len() && used < budget {
            let ps = presses(&best);
            let (start, len, mask) = ps[i];
            let floor = if i == 0 { 0 } else { ps[i - 1].0 + ps[i - 1].1 };
            let mut edits: Vec<Vec<(usize, usize, u8)>> = Vec::new();
            // Removal first, then the earliest shift within the window, then a 1-frame hold.
            let mut without = ps.clone();
            without.remove(i);
            edits.push(without);
            for d in (1..=window.min(start - floor)).rev() {
                let mut moved = ps.clone();
                moved[i].0 = start - d;
                edits.push(moved);
            }
            if len > 1 {
                let mut shorter = ps.clone();
                shorter[i].1 = 1;
                edits.push(shorter);
            }
            let mut accepted = false;
            for e in edits {
                if used >= budget {
                    break;
                }
                let cand = render(&e, best.len());
                let from = cand.iter().zip(&best).position(|(a, b)| a != b).unwrap_or(best.len());
                if from >= best.len() {
                    continue;
                }
                if let Some(f) = trial(&mut m, &snaps, &cand, from, best_frames + 1, &mut used)? {
                    let shorter_route = f < best_frames;
                    let fewer_presses = presses(&cand).len() < ps.len();
                    let earlier = e.get(i).is_some_and(|x| x.0 < start && x.2 == mask);
                    if shorter_route || fewer_presses || earlier || f == best_frames {
                        improved |= shorter_route || fewer_presses || earlier;
                        best = cand[..f as usize].to_vec();
                        best_frames = f;
                        snaps = trace(&mut m, &best, &mut used)?.0;
                        accepted = true;
                        break;
                    }
                }
            }
            if !accepted || presses(&best).len() == ps.len() {
                i += 1;
            }
        }
        if !improved || used >= budget || passes >= 8 {
            break;
        }
    }
    Ok(Optimized { goal_frames: best_frames, inputs: best, frames_used: used, passes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nes_emu::machine::tests::mmc1_probe_rom;

    fn problem(rom: &[u8]) -> Problem<'_> {
        // The probe adds the pad byte to $12 every frame: reach $12 >= $C0 (A then B, or B three times).
        Problem {
            rom,
            battery: None,
            goal: Goal::parse("ram:0x12>=0xC0").unwrap(),
            horizon: 120,
            actions: vec![0x80, 0x40, 0x01],
            cell_vars: vec![0x12],
            stop_at_first: false,
        }
    }

    #[test]
    fn every_method_finds_a_verifiable_route_within_budget() {
        let rom = mmc1_probe_rom();
        let p = problem(&rom);
        for method in [Method::Random, Method::Beam, Method::GoExplore] {
            let o = search(&p, method, 3000, 7).unwrap();
            assert!(o.frames_used <= 3000 + 64, "{method:?} overspent: {}", o.frames_used);
            let f = o.goal_frames.unwrap_or_else(|| panic!("{method:?} found no route"));
            assert_eq!(o.inputs.len(), f as usize);
            // The route replays to the goal on a fresh machine.
            let mut m = Machine::open(&rom, None).unwrap();
            for &mask in &o.inputs {
                m.step(mask).unwrap();
            }
            assert!(p.goal.holds(&m), "{method:?}");
            assert_eq!(search(&p, method, 3000, 7).unwrap().inputs, o.inputs, "{method:?} must be deterministic");
        }
    }

    #[test]
    fn optimizer_never_regresses_and_beats_a_slow_route() {
        let rom = mmc1_probe_rom();
        let mut p = problem(&rom);
        // A slow route: A on frame 30 and B on frame 60 make the sum $C0.
        p.goal = Goal::parse("ram:0x12==0xC0").unwrap();
        let slow: Vec<u8> = (0..120).map(|f| match f { 30 => 0x80, 60 => 0x40, _ => 0 }).collect();
        let o = optimize(&p, &slow, 16, 50_000).unwrap();
        let mut m = Machine::open(&rom, None).unwrap();
        let mut reached = None;
        for (f, &mask) in slow.iter().enumerate() {
            m.step(mask).unwrap();
            if p.goal.holds(&m) {
                reached = Some(f as u32 + 1);
                break;
            }
        }
        assert_eq!(reached, Some(61));
        assert!(o.goal_frames < 10, "{} frames after {} passes", o.goal_frames, o.passes);
        let mut m = Machine::open(&rom, None).unwrap();
        for &mask in &o.inputs {
            m.step(mask).unwrap();
        }
        assert!(p.goal.holds(&m));
    }
}
