//! `observe`: learn what a ROM's RAM means from play.
//!
//! A seeded probe plays random taps from power-on and keeps every frame's RAM,
//! input, controller-poll flag and screen text. At evenly spaced points it then
//! asks savestate counterfactuals: from the same snapshot, tap one button for a
//! frame or press nothing, run a short horizon, and diff RAM. Bytes that differ
//! are causally driven by that button, not merely correlated with it. Each
//! changing byte is then classified from its history and its counterfactual
//! responses: frame counter, timer, input latch, position, score, mode or
//! other input-driven state. The stack page $0100-$01FF is left out: its bytes
//! are return addresses and saved registers, not game variables.

use super::movie::mask_text;
use crate::nes_emu::machine::Machine;
use crate::nes_emu::snapshot::Snapshot;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Position,
    Score,
    Mode,
    InputDriven,
    InputLatch,
    Timer,
    FrameCounter,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Mode => "mode",
            Kind::Position => "position",
            Kind::Score => "score",
            Kind::InputDriven => "input-driven",
            Kind::InputLatch => "input-latch",
            Kind::Timer => "timer",
            Kind::FrameCounter => "frame-counter",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub addr: u16,
    pub kind: Kind,
    pub distinct: usize,
    pub changes: u32,
    /// Buttons whose one-frame tap changed this byte in at least one counterfactual.
    pub buttons: u8,
    /// Counterfactual samples (of all buttons) in which the byte responded.
    pub responses: u32,
    pub evidence: String,
}

pub struct Config {
    pub frames: u32,
    pub seed: u64,
    pub samples: usize,
    pub horizon: u32,
    /// Inputs played before the probe starts, for example a route to a level.
    pub prefix: Vec<u8>,
}

impl Default for Config {
    fn default() -> Self {
        Self { frames: 1800, seed: 1, samples: 24, horizon: 12, prefix: Vec::new() }
    }
}

pub struct Observation {
    pub rom_sha256: String,
    pub mapper: u8,
    pub frames: u32,
    pub inputs: Vec<u8>,
    pub ram: Vec<[u8; 2048]>,
    pub polled: Vec<bool>,
    /// First frame of each new screen text, with the text trimmed.
    pub screens: Vec<(u32, String)>,
    pub candidates: Vec<Candidate>,
    /// Buttons that changed a search cell variable in a counterfactual.
    pub live_buttons: u8,
    pub emulated_frames: u64,
}

/// How many discovered variables a search cell keys on.
pub const CELL_VARS: usize = 16;

pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub(crate) fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    pub(crate) fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    pub(crate) fn chance(&mut self, num: u64, den: u64) -> bool {
        self.next() % den < num
    }
}

/// Random taps: about one press every 12 frames, one button, held 1 to 4 frames.
pub(crate) fn probe_inputs(frames: u32, seed: u64) -> Vec<u8> {
    let mut rng = Rng::new(seed);
    let mut out = Vec::with_capacity(frames as usize);
    while out.len() < frames as usize {
        if rng.chance(1, 12) {
            let mask = 0x80u8 >> rng.below(8);
            for _ in 0..1 + rng.below(4) {
                out.push(mask);
            }
        } else {
            out.push(0);
        }
    }
    out.truncate(frames as usize);
    out
}

fn compact(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn observe(rom: &[u8], battery: Option<&[u8]>, cfg: &Config) -> Result<Observation, String> {
    let mut m = Machine::open(rom, battery)?;
    let mut emulated = 0u64;
    for &mask in &cfg.prefix {
        m.step(mask)?;
        emulated += 1;
    }
    let inputs = probe_inputs(cfg.frames, cfg.seed);
    let sample_at: Vec<usize> = (0..cfg.samples).map(|i| (i + 1) * cfg.frames as usize / (cfg.samples + 1)).collect();
    let mut snaps: Vec<Snapshot> = Vec::new();
    let mut ram = Vec::with_capacity(inputs.len());
    let mut polled = Vec::with_capacity(inputs.len());
    let mut screens: Vec<(u32, String)> = Vec::new();
    let mut seen_screens = std::collections::HashSet::new();
    for (i, &mask) in inputs.iter().enumerate() {
        if sample_at.contains(&i) {
            snaps.push(m.save());
        }
        polled.push(m.step(mask)?);
        emulated += 1;
        ram.push(*m.ram());
        let text = compact(&m.screen_text());
        if seen_screens.insert(text.clone()) {
            screens.push((m.frame(), text));
        }
    }

    // Counterfactuals: per byte, which buttons move it, and the signed effect.
    let mut buttons = vec![0u8; 2048];
    let mut responses = vec![0u32; 2048];
    let mut signed = vec![[0i32; 8]; 2048];
    for snap in &snaps {
        m.load(snap)?;
        let mut base = Vec::with_capacity(cfg.horizon as usize);
        for _ in 0..cfg.horizon {
            m.step(0)?;
            emulated += 1;
            base.push(*m.ram());
        }
        for b in 0..8 {
            m.load(snap)?;
            let mut moved = vec![false; 2048];
            let mut last = [0u8; 2048];
            for (f, base_ram) in base.iter().enumerate() {
                m.step(if f == 0 { 0x80 >> b } else { 0 })?;
                emulated += 1;
                for (a, flag) in moved.iter_mut().enumerate() {
                    *flag |= m.ram()[a] != base_ram[a];
                }
                last = *m.ram();
            }
            let end = base.last().expect("horizon is at least one frame");
            for (a, row) in signed.iter_mut().enumerate() {
                if moved[a] {
                    buttons[a] |= 0x80 >> b;
                    responses[a] += 1;
                    row[b] += (i32::from(last[a]) - i32::from(end[a])).signum();
                }
            }
        }
    }

    let frames = inputs.len();
    let text_change: Vec<u32> = screens.iter().map(|s| s.0).collect();
    let mut candidates = Vec::new();
    for a in (0..2048usize).filter(|a| !(0x100..0x200).contains(a)) {
        let series: Vec<u8> = ram.iter().map(|r| r[a]).collect();
        let mut distinct = [false; 256];
        let (mut changes, mut up1, mut down1, mut ups, mut downs) = (0u32, 0u32, 0u32, 0u32, 0u32);
        for w in series.windows(2) {
            distinct[usize::from(w[1])] = true;
            if w[0] != w[1] {
                changes += 1;
                let d = w[1].wrapping_sub(w[0]);
                up1 += u32::from(d == 1);
                down1 += u32::from(d == 0xFF);
                ups += u32::from(w[1] > w[0]);
                downs += u32::from(w[1] < w[0]);
            }
        }
        distinct[usize::from(series[0])] = true;
        let distinct = distinct.iter().filter(|&&d| d).count();
        if changes == 0 && responses[a] == 0 {
            continue;
        }
        let latch_hits = (0..frames)
            .filter(|&f| inputs[f] != 0 && polled[f] && (series[f] == inputs[f] || series[f] == inputs[f].reverse_bits()))
            .count();
        let pressed = (0..frames).filter(|&f| inputs[f] != 0 && polled[f]).count();
        let near_text = (1..frames)
            .filter(|&f| series[f] != series[f - 1])
            .filter(|&f| text_change.iter().any(|&t| (t as i64 - f as i64 - 1).abs() <= 3))
            .count() as u32;
        let dir = |plus: usize, minus: usize| signed[a][plus] > 0 && signed[a][minus] < 0;
        // Bit order matches Controller 1: 0 A, 1 B, 2 Select, 3 Start, 4 Up, 5 Down, 6 Left, 7 Right.
        let (kind, evidence) = if changes as usize * 10 >= frames * 9 && up1 * 20 >= changes * 19 {
            (Kind::FrameCounter, format!("+1 on {changes} of {} frames", frames - 1))
        } else if pressed >= 4 && latch_hits * 10 >= pressed * 9 {
            (Kind::InputLatch, format!("equals the pad mask on {latch_hits} of {pressed} pressed frames"))
        } else if changes >= 8 && down1 * 10 >= changes * 9 {
            (Kind::Timer, format!("-1 on {down1} of {changes} changes"))
        } else if responses[a] > 0 && (dir(7, 6) || dir(5, 4) || dir(6, 7) || dir(4, 5)) {
            (Kind::Position, format!("opposite directions move it opposite ways ({:?})", &signed[a][4..]))
        } else if responses[a] > 0 && changes >= 2 && downs == 0 && ups >= 2 {
            (Kind::Score, format!("rose {ups} times, never fell"))
        } else if responses[a] > 0 && distinct <= 16 && changes > 0 && near_text * 2 >= changes {
            (Kind::Mode, format!("{distinct} values; {near_text} of {changes} changes within 3 frames of new screen text"))
        } else if responses[a] > 0 {
            (Kind::InputDriven, format!("{distinct} values, {changes} changes"))
        } else {
            continue;
        };
        candidates.push(Candidate { addr: a as u16, kind, distinct, changes, buttons: buttons[a], responses: responses[a], evidence });
    }
    candidates.sort_by_key(|c| (c.kind, std::cmp::Reverse(c.responses), c.addr));
    let mut obs = Observation {
        rom_sha256: m.rom_sha256().to_string(),
        mapper: m.mapper(),
        frames: cfg.frames,
        inputs,
        ram,
        polled,
        screens,
        candidates,
        live_buttons: 0,
        emulated_frames: emulated,
    };
    // Buttons that move the state variables a search keys on. Buttons that only
    // touch animation, latches or counters are left out of the action set.
    let vars = obs.cell_vars(CELL_VARS);
    obs.live_buttons = obs.candidates.iter().filter(|c| vars.contains(&c.addr)).fold(0u8, |acc, c| acc | c.buttons);
    Ok(obs)
}

impl Observation {
    pub fn lag_ranges(&self) -> Vec<(u32, u32)> {
        let mut out: Vec<(u32, u32)> = Vec::new();
        for (f, &p) in self.polled.iter().enumerate() {
            if !p {
                let f = f as u32;
                match out.last_mut() {
                    Some(r) if r.1 + 1 == f => r.1 = f,
                    _ => out.push((f, f)),
                }
            }
        }
        out
    }

    /// RAM bytes a search should key its novelty cells on: discrete,
    /// input-driven state, never counters, timers or the raw pad latch.
    pub fn cell_vars(&self, limit: usize) -> Vec<u16> {
        let mut vars: Vec<&Candidate> = self
            .candidates
            .iter()
            .filter(|c| matches!(c.kind, Kind::Mode | Kind::Position | Kind::Score | Kind::InputDriven) && c.distinct <= 64)
            // Bytes that change in more than one frame of eight are animation, not state.
            .filter(|c| c.changes as usize * 8 <= self.ram.len())
            .collect();
        vars.sort_by_key(|c| (c.kind, std::cmp::Reverse(c.responses), c.addr));
        vars.into_iter().take(limit).map(|c| c.addr).collect()
    }

    /// Changes of RAM bytes in `lo..=hi`, frame by frame (`frame addr old new`).
    pub fn watch(&self, lo: u16, hi: u16) -> Vec<(u32, u16, u8, u8)> {
        let mut out = Vec::new();
        for f in 1..self.ram.len() {
            for a in lo..=hi.min(0x7FF) {
                let (old, new) = (self.ram[f - 1][usize::from(a)], self.ram[f][usize::from(a)]);
                if old != new {
                    out.push((f as u32, a, old, new));
                }
            }
        }
        out
    }

    /// Bytes that differ between the RAM after frame `a` and after frame `b`.
    pub fn diff(&self, a: u32, b: u32) -> Result<Vec<(u16, u8, u8)>, String> {
        let get = |f: u32| self.ram.get(f as usize).ok_or(format!("frame {f} is outside the probe (0..{})", self.ram.len()));
        let (ra, rb) = (get(a)?, get(b)?);
        Ok((0..2048u16).filter(|&i| ra[usize::from(i)] != rb[usize::from(i)]).map(|i| (i, ra[usize::from(i)], rb[usize::from(i)])).collect())
    }

    pub fn report(&self) -> String {
        let lag = self.lag_ranges();
        let lag_total: u32 = lag.iter().map(|r| r.1 - r.0 + 1).sum();
        let mut s = format!(
            "# Observation report (tool-assisted)\n\nROM SHA-256 {}, mapper {}\nProbe: {} frames of seeded random taps, {} emulated frames including counterfactuals.\n\n",
            self.rom_sha256, self.mapper, self.frames, self.emulated_frames
        );
        s += &format!("## Lag frames\n\n{lag_total} of {} frames never read $4016.", self.frames);
        if !lag.is_empty() {
            let shown: Vec<String> = lag.iter().take(12).map(|(a, b)| if a == b { format!("{a}") } else { format!("{a}-{b}") }).collect();
            s += &format!(" Ranges: {}{}", shown.join(", "), if lag.len() > 12 { ", ..." } else { "" });
        }
        s += &format!("\n\nButtons that change game state: {}\n\n", mask_text(self.live_buttons));
        s += "## Candidate variables\n\n| Address | Kind | Values | Changes | Buttons | Evidence |\n| --- | --- | --- | --- | --- | --- |\n";
        for c in self.candidates.iter().take(40) {
            s += &format!("| ${:04X} | {} | {} | {} | {} | {} |\n", c.addr, c.kind.name(), c.distinct, c.changes, mask_text(c.buttons), c.evidence);
        }
        if self.candidates.len() > 40 {
            s += &format!("\n{} more candidates omitted.\n", self.candidates.len() - 40);
        }
        s += &format!("\nSearch cell variables: {}\n\n## Screens\n\n", self.cell_vars(CELL_VARS).iter().map(|a| format!("${a:04X}")).collect::<Vec<_>>().join(" "));
        for (f, text) in self.screens.iter().take(30) {
            let shown: String = text.chars().take(100).collect();
            s += &format!("- frame {f}: {shown}\n");
        }
        if self.screens.len() > 30 {
            s += &format!("- ... {} more distinct screens\n", self.screens.len() - 30);
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nes_emu::machine::tests::mmc1_probe_rom;

    #[test]
    fn finds_the_probe_cartridge_variables() {
        let rom = mmc1_probe_rom();
        let obs = observe(&rom, None, &Config { frames: 400, samples: 8, horizon: 6, ..Default::default() }).unwrap();
        let kind = |a: u16| obs.candidates.iter().find(|c| c.addr == a).map(|c| c.kind);
        // $11 counts NMIs, $10 latches the pad, $12 sums pad values.
        assert_eq!(kind(0x11), Some(Kind::FrameCounter));
        assert_eq!(kind(0x10), Some(Kind::InputLatch));
        assert!(matches!(kind(0x12), Some(Kind::Score | Kind::InputDriven)), "{:?}", kind(0x12));
        // Only the short first frame, which ends before the first VBlank, lags.
        assert_eq!(obs.lag_ranges(), vec![(0, 0)]);
        assert!(!obs.cell_vars(8).contains(&0x11));
        assert!(obs.report().contains("$0011 | frame-counter"));
        assert!(!obs.watch(0x11, 0x11).is_empty());
        assert_eq!(obs.diff(10, 10).unwrap(), vec![]);
    }
}
