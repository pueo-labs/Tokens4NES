//! Verifiable input movies (`docs/movie-format.md`).
//!
//! A movie is plain text: a header naming the ROM by SHA-256, the emulator
//! build and core, the start state and the goal; one line per frame of
//! Controller 1 input; periodic RAM, PRG-RAM and frame hashes; and final full
//! hashes. Replaying it from the stated start state in this emulator must
//! reproduce every hash bit for bit.

use super::goal::Goal;
use crate::nes2::sha256_hex;
use crate::nes_emu::machine::{Machine, EMU_CORE};

pub const MAGIC: &str = "tokens4nes-movie 1";
pub const LABEL: &str = "tool-assisted";
/// Controller 1 bits from 7 down to 0: A, B, Select, Start, Up, Down, Left, Right.
pub const BUTTONS: &[u8; 8] = b"ABsSUDLR";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    /// Frames run since power-on when the hashes were taken.
    pub frames: u32,
    pub ram: String,
    pub prg: String,
    pub fb: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Movie {
    pub rom_sha256: String,
    pub rom_name: String,
    pub emulator: String,
    pub core: String,
    pub commit: String,
    pub battery_sha256: Option<String>,
    pub goal: Option<String>,
    /// A completion category from `completion.rs`; verify then requires its exact
    /// goal, reached with no rule broken.
    pub category: Option<String>,
    pub inputs: Vec<u8>,
    pub check_interval: u32,
    pub checks: Vec<Check>,
    pub final_ram: String,
    pub final_prg: String,
    pub final_fb: String,
    pub final_state: String,
    /// Frames run when the goal first held, if a goal was given and reached.
    pub goal_frames: Option<u32>,
    pub lag_frames: u32,
}

pub fn mask_text(mask: u8) -> String {
    (0..8).map(|i| if mask & (0x80 >> i) != 0 { BUTTONS[i] as char } else { '.' }).collect()
}

pub fn parse_mask(text: &str) -> Result<u8, String> {
    let b = text.as_bytes();
    if b.len() != 8 {
        return Err(format!("input line '{text}' must be 8 characters"));
    }
    let mut mask = 0u8;
    for (i, &c) in b.iter().enumerate() {
        if c == BUTTONS[i] {
            mask |= 0x80 >> i;
        } else if c != b'.' {
            return Err(format!("input line '{text}': column {} must be '{}' or '.'", i + 1, BUTTONS[i] as char));
        }
    }
    Ok(mask)
}

/// Commit of the checkout this tool runs in, when `git` can tell.
pub fn tool_commit() -> String {
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| String::from_utf8(o.stdout).ok())
    };
    match git(&["rev-parse", "--short=12", "HEAD"]).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        // Uncommitted changes to tracked files mean the commit alone does not identify the build.
        Some(c) if git(&["status", "--porcelain", "--untracked-files=no"]).is_some_and(|s| !s.trim().is_empty()) => format!("{c}+dirty"),
        Some(c) => c,
        None => "unknown".into(),
    }
}

fn short(bytes: &[u8]) -> String {
    sha256_hex(bytes)[..16].to_string()
}

/// Expand `frame:mask` taps (hex masks, each held until the next tap) into one
/// mask per frame for `frames` frames. Uses the `RunConfig::pad_events` timing.
pub fn events_to_inputs(events: &[(u32, u8)], frames: u32) -> Vec<u8> {
    let mut sorted = events.to_vec();
    sorted.sort_by_key(|e| e.0);
    let mut inputs = vec![0u8; frames as usize];
    let mut held = 0u8;
    let mut next = 0;
    for (f, slot) in inputs.iter_mut().enumerate() {
        while next < sorted.len() && sorted[next].0 as usize <= f {
            held = sorted[next].1;
            next += 1;
        }
        *slot = held;
    }
    inputs
}

pub fn parse_events(text: &str) -> Result<Vec<(u32, u8)>, String> {
    text.split_whitespace()
        .map(|tap| {
            let (f, m) = tap.split_once(':').ok_or_else(|| format!("tap '{tap}' needs FRAME:HEXMASK"))?;
            Ok((
                f.parse().map_err(|_| format!("bad frame in '{tap}'"))?,
                u8::from_str_radix(m, 16).map_err(|_| format!("bad mask in '{tap}'"))?,
            ))
        })
        .collect()
}

/// Everything a replay observes, shared by record and verify.
struct Trace {
    checks: Vec<Check>,
    final_ram: String,
    final_prg: String,
    final_fb: String,
    final_state: String,
    goal_frames: Option<u32>,
    lag_frames: u32,
    /// The first path constraint or rule broken before the goal held: (frame, spec).
    broken: Option<(u32, String)>,
}

fn trace(rom: &[u8], battery: Option<&[u8]>, inputs: &[u8], goal: Option<&Goal>, interval: u32) -> Result<Trace, String> {
    if interval == 0 {
        return Err("check interval must be at least 1".into());
    }
    let mut m = Machine::open(rom, battery)?;
    let mut checks = Vec::new();
    let mut goal_frames = None;
    let mut lag_frames = 0;
    let mut broken = None;
    for (i, &mask) in inputs.iter().enumerate() {
        if !m.step(mask)? {
            lag_frames += 1;
        }
        let frames = i as u32 + 1;
        if let (None, None, Some(g)) = (goal_frames, &broken, goal) {
            if let Some(rule) = g.broken(&m) {
                broken = Some((frames, rule));
            } else if g.holds(&m) {
                goal_frames = Some(frames);
            }
        }
        if frames.is_multiple_of(interval) && frames as usize != inputs.len() {
            checks.push(Check { frames, ram: short(m.ram()), prg: short(m.prg_ram()), fb: short(&m.pixels()) });
        }
    }
    Ok(Trace {
        checks,
        final_ram: sha256_hex(m.ram()),
        final_prg: sha256_hex(m.prg_ram()),
        final_fb: sha256_hex(&m.pixels()),
        final_state: m.state_sha256(),
        goal_frames,
        lag_frames,
        broken,
    })
}

impl Movie {
    pub fn record(
        rom: &[u8],
        rom_name: &str,
        battery: Option<&[u8]>,
        inputs: Vec<u8>,
        goal: Option<&Goal>,
        check_interval: u32,
    ) -> Result<Movie, String> {
        if inputs.is_empty() {
            return Err("a movie needs at least one frame".into());
        }
        let t = trace(rom, battery, &inputs, goal, check_interval)?;
        Ok(Movie {
            rom_sha256: sha256_hex(rom),
            rom_name: rom_name.chars().filter(|c| !c.is_whitespace()).collect(),
            emulator: format!("tokens4nes-cli {}", env!("CARGO_PKG_VERSION")),
            core: EMU_CORE.into(),
            commit: tool_commit(),
            battery_sha256: battery.map(sha256_hex),
            goal: goal.map(Goal::spec),
            category: None,
            inputs,
            check_interval,
            checks: t.checks,
            final_ram: t.final_ram,
            final_prg: t.final_prg,
            final_fb: t.final_fb,
            final_state: t.final_state,
            goal_frames: t.goal_frames,
            lag_frames: t.lag_frames,
        })
    }

    pub fn to_text(&self) -> String {
        let mut s = String::new();
        let mut line = |l: String| {
            s.push_str(&l);
            s.push('\n');
        };
        line(MAGIC.into());
        line(format!("label {LABEL}"));
        line(format!("rom_sha256 {}", self.rom_sha256));
        line(format!("rom_name {}", if self.rom_name.is_empty() { "-" } else { &self.rom_name }));
        line(format!("emulator {}", self.emulator));
        line(format!("core {}", self.core));
        line(format!("commit {}", self.commit));
        line("start power-on".into());
        line(format!("battery {}", self.battery_sha256.as_deref().map_or("none".into(), |h| format!("sha256:{h}"))));
        line(format!("goal {}", self.goal.as_deref().unwrap_or("none")));
        line(format!("category {}", self.category.as_deref().unwrap_or("none")));
        line(format!("frames {}", self.inputs.len()));
        line(format!("lag_frames {}", self.lag_frames));
        line(format!("goal_frames {}", self.goal_frames.map_or("none".into(), |f| f.to_string())));
        line(format!("check_interval {}", self.check_interval));
        line("input".into());
        for &m in &self.inputs {
            line(mask_text(m));
        }
        line("checks".into());
        for c in &self.checks {
            line(format!("{} ram:{} prg:{} fb:{}", c.frames, c.ram, c.prg, c.fb));
        }
        line(format!("final ram:{} prg:{} fb:{} state:{}", self.final_ram, self.final_prg, self.final_fb, self.final_state));
        line("end".into());
        s
    }

    /// SHA-256 of the movie's canonical text: the identity reported beside every time.
    pub fn sha256(&self) -> String {
        sha256_hex(self.to_text().as_bytes())
    }

    pub fn parse(text: &str) -> Result<Movie, String> {
        let mut lines = text.lines().enumerate().map(|(i, l)| (i + 1, l.trim_end()));
        let mut next = |want: &str| -> Result<String, String> {
            let (n, l) = lines.next().ok_or_else(|| format!("movie ends before '{want}'"))?;
            if want.is_empty() {
                return Ok(l.to_string());
            }
            if l == want {
                return Ok(String::new());
            }
            l.strip_prefix(want)
                .and_then(|r| r.strip_prefix(' '))
                .map(str::to_string)
                .ok_or_else(|| format!("line {n}: expected '{want}', found '{l}'"))
        };
        if next("")? != MAGIC {
            return Err(format!("not a movie: first line must be '{MAGIC}'"));
        }
        if next("label")? != LABEL {
            return Err(format!("movie label must be '{LABEL}'"));
        }
        let rom_sha256 = next("rom_sha256")?;
        if rom_sha256.len() != 64 || !rom_sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("rom_sha256 must be 64 hex digits".into());
        }
        let rom_name = next("rom_name")?;
        let emulator = next("emulator")?;
        let core = next("core")?;
        let commit = next("commit")?;
        if next("start")? != "power-on" {
            return Err("only 'start power-on' movies are defined in format 1".into());
        }
        let battery = next("battery")?;
        let battery_sha256 = match battery.as_str() {
            "none" => None,
            b => Some(b.strip_prefix("sha256:").ok_or("battery must be 'none' or 'sha256:HEX'")?.to_string()),
        };
        let goal = Some(next("goal")?).filter(|g| g != "none");
        if let Some(g) = &goal {
            Goal::parse(g)?;
        }
        let category = Some(next("category")?).filter(|c| c != "none");
        let frames: usize = next("frames")?.parse().map_err(|_| "bad frame count")?;
        let lag_frames = next("lag_frames")?.parse().map_err(|_| "bad lag frame count")?;
        let goal_frames = match next("goal_frames")?.as_str() {
            "none" => None,
            f => Some(f.parse().map_err(|_| "bad goal_frames")?),
        };
        let check_interval = next("check_interval")?.parse().map_err(|_| "bad check interval")?;
        next("input")?;
        let mut inputs = Vec::with_capacity(frames);
        for _ in 0..frames {
            inputs.push(parse_mask(&next("")?)?);
        }
        next("checks")?;
        let mut checks = Vec::new();
        let finals = loop {
            let l = next("")?;
            if let Some(rest) = l.strip_prefix("final ") {
                break rest.to_string();
            }
            let mut f = l.split(' ');
            let bad = || format!("bad check line '{l}'");
            let frames = f.next().and_then(|v| v.parse().ok()).ok_or_else(bad)?;
            let mut field = |k: &str| f.next().and_then(|v| v.strip_prefix(k)).map(str::to_string).ok_or_else(bad);
            checks.push(Check { frames, ram: field("ram:")?, prg: field("prg:")?, fb: field("fb:")? });
        };
        let mut f = finals.split(' ');
        let mut field = |k: &str| f.next().and_then(|v| v.strip_prefix(k)).map(str::to_string).ok_or("bad final line");
        let (final_ram, final_prg, final_fb, final_state) = (field("ram:")?, field("prg:")?, field("fb:")?, field("state:")?);
        next("end")?;
        Ok(Movie {
            rom_sha256,
            rom_name: if rom_name == "-" { String::new() } else { rom_name },
            emulator,
            core,
            commit,
            battery_sha256,
            goal,
            category,
            inputs,
            check_interval,
            checks,
            final_ram,
            final_prg,
            final_fb,
            final_state,
            goal_frames,
            lag_frames,
        })
    }

    /// Replay from power-on and require every recorded hash. Returns the goal frames.
    pub fn verify(&self, rom: &[u8], battery: Option<&[u8]>) -> Result<Option<u32>, String> {
        let rom_sha = sha256_hex(rom);
        if rom_sha != self.rom_sha256 {
            return Err(format!("ROM SHA-256 {rom_sha} is not the movie's {}", self.rom_sha256));
        }
        match (&self.battery_sha256, battery) {
            (None, None) => {}
            (Some(want), Some(b)) if *want == sha256_hex(b) => {}
            (Some(want), _) => return Err(format!("movie starts from battery contents sha256:{want}; supply exactly those bytes")),
            (None, Some(_)) => return Err("movie starts with no battery contents; do not supply any".into()),
        }
        if self.core != EMU_CORE {
            return Err(format!("movie was recorded on emulator core {}, this build is {EMU_CORE}", self.core));
        }
        let goal = self.goal.as_deref().map(Goal::parse).transpose()?;
        let completion = match &self.category {
            None => None,
            Some(name) => {
                let c = super::completion::find(name).ok_or_else(|| format!("unknown category '{name}'"))?;
                if !c.roms.contains(&self.rom_name.as_str()) {
                    return Err(format!("category {name} is defined for {}, not ROM '{}'", c.roms.join(" or "), self.rom_name));
                }
                let want = Goal::parse(c.goal)?;
                if goal.as_ref() != Some(&want) {
                    return Err(format!("category {name} requires goal {}, movie has {}", want.spec(), self.goal.as_deref().unwrap_or("none")));
                }
                Some(c)
            }
        };
        let t = trace(rom, battery, &self.inputs, goal.as_ref(), self.check_interval)?;
        if let Some(c) = completion {
            if let Some((frame, rule)) = &t.broken {
                return Err(format!("{} rule broken at frame {frame}: {rule}", c.category));
            }
            if t.goal_frames.is_none() {
                return Err(format!("movie never reaches {} ({})", c.category, c.title));
            }
        }
        if t.checks.len() != self.checks.len() {
            return Err(format!("movie lists {} checks, replay produced {}", self.checks.len(), t.checks.len()));
        }
        for (want, got) in self.checks.iter().zip(&t.checks) {
            if want != got {
                return Err(format!("desync by frame {}: recorded {want:?}, replay {got:?}", want.frames));
            }
        }
        for (what, want, got) in [
            ("RAM", &self.final_ram, &t.final_ram),
            ("PRG-RAM", &self.final_prg, &t.final_prg),
            ("frame", &self.final_fb, &t.final_fb),
            ("machine state", &self.final_state, &t.final_state),
        ] {
            if want != got {
                return Err(format!("final {what} hash {got} differs from the movie's {want}"));
            }
        }
        if t.goal_frames != self.goal_frames || t.lag_frames != self.lag_frames {
            return Err(format!(
                "replay reached the goal at {:?} with {} lag frames; movie says {:?} and {}",
                t.goal_frames, t.lag_frames, self.goal_frames, self.lag_frames
            ));
        }
        Ok(t.goal_frames)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nes_emu::machine::tests::{input, mmc1_probe_rom};

    fn sample() -> (Vec<u8>, Movie) {
        let rom = mmc1_probe_rom();
        let inputs: Vec<u8> = (0..150).map(|f| input(f, 3)).collect();
        let goal = Goal::parse("ram:0x11>=100&notokens").unwrap();
        let movie = Movie::record(&rom, "probe.nes", None, inputs, Some(&goal), 32).unwrap();
        (rom, movie)
    }

    #[test]
    fn records_parses_and_verifies() {
        let (rom, movie) = sample();
        assert_eq!(movie.checks.len(), 4);
        // $11 counts NMIs; one fires in every frame after the short first frame.
        assert_eq!(movie.goal_frames, Some(101));
        let text = movie.to_text();
        let parsed = Movie::parse(&text).unwrap();
        assert_eq!(parsed, movie);
        assert_eq!(parsed.to_text(), text);
        assert_eq!(parsed.verify(&rom, None).unwrap(), Some(101));
    }

    #[test]
    fn verification_fails_closed() {
        let (rom, movie) = sample();
        // One changed input frame desyncs at the next check.
        let mut edited = movie.clone();
        edited.inputs[40] ^= 0x80;
        let err = edited.verify(&rom, None).unwrap_err();
        assert!(err.contains("desync by frame 64"), "{err}");
        // A different ROM, battery or core is refused before replay.
        let mut other = rom.clone();
        other[100] ^= 1;
        assert!(movie.verify(&other, None).unwrap_err().contains("ROM SHA-256"));
        assert!(movie.verify(&rom, Some(&[0u8; 32768])).is_err());
        let mut core = movie.clone();
        core.core = "t4n-core-0".into();
        assert!(core.verify(&rom, None).is_err());
        // A tampered final hash or goal frame is caught.
        let mut fin = movie.clone();
        fin.final_state.replace_range(0..1, if fin.final_state.starts_with('0') { "1" } else { "0" });
        assert!(fin.verify(&rom, None).is_err());
        let mut goal = movie;
        goal.goal_frames = Some(99);
        assert!(goal.verify(&rom, None).is_err());
    }

    #[test]
    fn rules_and_categories_fail_closed() {
        let rom = mmc1_probe_rom();
        let inputs: Vec<u8> = (0..150).map(|f| input(f, 3)).collect();
        // $11 counts NMIs: it equals 50 on one frame before the goal, so the rule
        // breaks there and the goal no longer counts.
        let goal = Goal::parse("ram:0x11>=100&never(ram:0x11==50)").unwrap();
        let m = Movie::record(&rom, "probe.nes", None, inputs.clone(), Some(&goal), 32).unwrap();
        assert_eq!(m.goal_frames, None);
        let t = trace(&rom, None, &inputs, Some(&goal), 32).unwrap();
        assert_eq!(t.broken, Some((51, "never(ram:0x011==50)".into())));
        // Categories: unknown names, and ROMs a category is not defined for, are refused.
        let (_, movie) = sample();
        let mut unknown = movie.clone();
        unknown.category = Some("any%".into());
        assert!(unknown.verify(&rom, None).unwrap_err().contains("unknown category"));
        let mut other = movie.clone();
        other.category = Some("museum-complete".into());
        assert!(other.verify(&rom, None).unwrap_err().contains("is defined for"));
        let text = other.to_text();
        assert!(text.contains("\ncategory museum-complete\n"));
        assert_eq!(Movie::parse(&text).unwrap(), other);
    }

    #[test]
    fn rejects_malformed_text() {
        let (_, movie) = sample();
        let text = movie.to_text();
        assert!(Movie::parse(&text.replace("label tool-assisted", "label unassisted")).is_err());
        assert!(Movie::parse(&text.replace("start power-on", "start savestate")).is_err());
        let at = text.find("input\n").unwrap() + 6;
        let mut bad = text.clone();
        bad.replace_range(at..at + 1, "x");
        assert!(Movie::parse(&bad).is_err());
        assert!(Movie::parse(&text[..text.len() - 4]).is_err());
    }

    #[test]
    fn events_expand_with_pad_event_timing() {
        assert_eq!(events_to_inputs(&[(2, 0x80), (4, 0)], 6), vec![0, 0, 0x80, 0x80, 0, 0]);
        assert_eq!(parse_events("2:80 4:0").unwrap(), vec![(2, 0x80), (4, 0)]);
        assert_eq!(mask_text(0x81), "A......R");
        assert_eq!(parse_mask("A......R").unwrap(), 0x81);
    }
}
