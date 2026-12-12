//! Cross-check a movie in MesenCE through the one generic driver.
//!
//! The driver already offers `pad MASK` and `run N`, so a movie plays frame by
//! frame with no new Lua. After every frame the goal's state clauses (screen
//! text, RAM, PRG-RAM) are read back over the link and judged here in Rust.
//! Both emulators end a frame at the same PPU dot (scanline 240 dot 0), so the
//! verdict is exact: MesenCE must reach the goal on the very frame this
//! emulator recorded. Path constraints (`notokens`, `nmi<=`) rely on this
//! emulator's harness and are listed as checked here only. `--trace` compares
//! CPU RAM after every frame and reports the first byte that differs beyond
//! what the instruction in flight at a frame end wrote.

use super::goal::{Goal, StateSource};
use super::movie::Movie;
use crate::mesen_link::{Emu, Mem};

struct EmuSource<'a, E: Emu>(&'a mut E);

impl<E: Emu> StateSource for EmuSource<'_, E> {
    fn ram(&mut self, addr: u16) -> Result<u8, String> {
        self.0.read(Mem::Cpu, addr)
    }
    fn prg(&mut self, offset: u16) -> Result<u8, String> {
        self.0.read(Mem::SaveRam, offset)
    }
    fn text(&mut self) -> Result<String, String> {
        Ok(self.0.bytes(Mem::Ppu, 0x2000, 960)?.into_iter().map(|b| if (0x20..0x7F).contains(&b) { b as char } else { ' ' }).collect())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct CrossCheck {
    /// Frames until the goal's state clauses first held in MesenCE.
    pub mesen_goal_frames: Option<u32>,
    pub skipped: Vec<String>,
}

/// Play `movie` into `emu` from power-on, judging `goal` after every frame.
/// Stops at the first frame the goal holds.
pub fn replay<E: Emu>(emu: &mut E, movie: &Movie, goal: &Goal) -> Result<CrossCheck, String> {
    let mut held: Option<u8> = None;
    for &mask in &movie.inputs {
        if held != Some(mask) {
            emu.pad(mask)?;
            held = Some(mask);
        }
        emu.advance(1)?;
        // `never(...)` rules are state checks, so MesenCE is held to them on every frame too.
        if let Some(rule) = goal.state_rule_broken(&mut EmuSource(emu))? {
            return Err(format!("MesenCE broke rule {rule} at frame {}", emu.frame()));
        }
        if goal.state_holds(&mut EmuSource(emu))? {
            return Ok(CrossCheck { mesen_goal_frames: Some(emu.frame()), skipped: goal.path_clauses() });
        }
    }
    Ok(CrossCheck { mesen_goal_frames: None, skipped: goal.path_clauses() })
}

/// The cross-check verdict: MesenCE reached the goal on the frame this emulator did.
pub fn same_goal_frame(ours: Option<u32>, mesen: Option<u32>) -> Result<(), String> {
    match (ours, mesen) {
        (Some(a), Some(b)) if a == b => Ok(()),
        (Some(a), Some(b)) => Err(format!("MesenCE reached the goal after {b} frames, this emulator after {a}")),
        (Some(a), None) => Err(format!("MesenCE did not reach the goal this emulator reached after {a} frames")),
        (None, _) => Err("the movie does not reach its goal in this emulator".into()),
    }
}

/// Launch MesenCE on `rom` (with optional battery contents) and cross-check `movie`.
pub fn run(binary: &std::path::Path, rom: &std::path::Path, battery: Option<&[u8]>, movie: &Movie) -> Result<CrossCheck, String> {
    let goal = Goal::parse(movie.goal.as_deref().ok_or("the movie has no goal to cross-check")?)?;
    with_mesen(binary, rom, battery, movie, |link| replay(link, movie, &goal))
}

/// CPU RAM ($0000-$07FF) after every frame of `movie`, played from power-on.
pub fn ram_trace<E: Emu>(emu: &mut E, movie: &Movie) -> Result<Vec<Vec<u8>>, String> {
    let mut out = Vec::with_capacity(movie.inputs.len());
    let mut held: Option<u8> = None;
    for &mask in &movie.inputs {
        if held != Some(mask) {
            emu.pad(mask)?;
            held = Some(mask);
        }
        emu.advance(1)?;
        out.push(emu.bytes(Mem::Cpu, 0, 0x800)?);
    }
    Ok(out)
}

/// CPU RAM after one frame, and the addresses the instruction in flight at the
/// frame end wrote.
pub type FrameRam = (Vec<u8>, Vec<u16>);

/// A RAM byte that differs: address, this emulator, MesenCE.
pub type ByteDiff = (u16, u8, u8);

/// This emulator's trace: CPU RAM after every frame, with the RAM addresses the
/// instruction in flight at that frame end wrote.
pub fn our_trace(rom: &[u8], battery: Option<&[u8]>, movie: &Movie) -> Result<Vec<FrameRam>, String> {
    let mut m = crate::nes_emu::machine::Machine::open(rom, battery)?;
    movie.inputs.iter().map(|&mask| m.step(mask).map(|_| (m.ram().to_vec(), m.in_flight_writes().to_vec()))).collect()
}

/// How two per-frame RAM traces compare.
#[derive(Debug, PartialEq, Eq)]
pub struct TraceCompare {
    /// Frames that differ only in bytes written by the instruction in flight.
    pub in_flight_frames: usize,
    /// First frame (frames completed) with any other differing byte, and up to
    /// `max` such (address, ours, MesenCE).
    pub divergence: Option<(u32, Vec<ByteDiff>)>,
}

/// Compare RAM traces. MesenCE ends a frame in the middle of the instruction in
/// flight and this emulator at the next instruction boundary, so the bytes that
/// one instruction writes may differ at a frame end without any change in the
/// run. Every other byte must match.
pub fn compare_traces(ours: &[(Vec<u8>, Vec<u16>)], mesen: &[Vec<u8>], max: usize) -> TraceCompare {
    let mut in_flight_frames = 0;
    for (i, ((a, flight), b)) in ours.iter().zip(mesen).enumerate() {
        let other: Vec<_> = (0..a.len())
            .filter(|&k| a[k] != b[k] && !flight.contains(&(k as u16)))
            .take(max)
            .map(|k| (k as u16, a[k], b[k]))
            .collect();
        if !other.is_empty() {
            return TraceCompare { in_flight_frames, divergence: Some((i as u32 + 1, other)) };
        }
        in_flight_frames += usize::from(a != b);
    }
    TraceCompare { in_flight_frames, divergence: None }
}

/// CPU RAM after every frame of `movie` played in MesenCE.
pub fn trace(binary: &std::path::Path, rom: &std::path::Path, battery: Option<&[u8]>, movie: &Movie) -> Result<Vec<Vec<u8>>, String> {
    with_mesen(binary, rom, battery, movie, |link| ram_trace(link, movie))
}

/// Run `f` against MesenCE on `rom` in a disposable profile.
fn with_mesen<T>(
    binary: &std::path::Path,
    rom: &std::path::Path,
    battery: Option<&[u8]>,
    movie: &Movie,
    f: impl FnOnce(&mut crate::mesen_link::Link) -> Result<T, String>,
) -> Result<T, String> {
    use crate::mesen::{portable_command, prepare_disposable_cfg, stage_rom};
    let scratch = crate::run_directory::RunDirectory::create(&std::env::temp_dir())?;
    let cfg = scratch.0.join("profile");
    prepare_disposable_cfg(&cfg, binary)?;
    let (staged, sha) = stage_rom(&cfg, rom)?;
    if sha != movie.rom_sha256 {
        return Err(format!("ROM SHA-256 {sha} is not the movie's {}", movie.rom_sha256));
    }
    if let Some(bytes) = battery {
        let saves = cfg.join("Saves");
        std::fs::create_dir_all(&saves).map_err(|e| e.to_string())?;
        std::fs::write(saves.join(format!("{sha}.sav")), bytes).map_err(|e| e.to_string())?;
    }
    let timeout = 120 + movie.inputs.len() / 10;
    let mut cmd = portable_command(&cfg);
    cmd.arg("--testrunner")
        .arg(format!("--timeout={timeout}"))
        .arg(&staged)
        .env("SDL_AUDIODRIVER", "dummy")
        .env("SDL_VIDEODRIVER", "dummy");
    let mut link = crate::mesen_link::Link::launch(cmd, &cfg, &scratch.0.join("link"))?;
    let result = f(&mut link);
    let code = link.stop(0)?;
    let r = result?;
    if code != 0 {
        return Err(format!("MesenCE exited {code}"));
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesen_link::Fake;

    #[test]
    fn plays_each_frame_and_judges_in_rust() {
        // A fake console: pressing A (0x80) sets $0010 to 1 on that frame and
        // writes "DONE" to the nametable and "OK" to save RAM.
        let mut fake = Fake::new(Box::new(|_, mem, pad| {
            if pad & 0x80 != 0 {
                mem.insert((Mem::Cpu, 0x10), 1);
                for (i, b) in b"DONE".iter().enumerate() {
                    mem.insert((Mem::Ppu, 0x2000 + i as u16), *b);
                }
                mem.insert((Mem::SaveRam, 0x80), b'O');
                mem.insert((Mem::SaveRam, 0x81), b'K');
            }
            Vec::new()
        }));
        let rom = crate::nes_emu::machine::tests::mmc1_probe_rom();
        let mut inputs = vec![0u8; 12];
        inputs[5] = 0x80;
        let goal = Goal::parse("ram:0x10==1&text:DONE&prgtext:0x80=OK&notokens").unwrap();
        let movie = Movie::record(&rom, "probe", None, inputs, None, 60).unwrap();
        let r = replay(&mut fake, &movie, &goal).unwrap();
        assert_eq!(r.mesen_goal_frames, Some(6));
        assert_eq!(r.skipped, vec!["notokens".to_string()]);
        // The goal holds after frame 6, before the release would be sent.
        assert_eq!(fake.pads, vec![(5, 0x80)]);
        // Never reached: no press.
        let mut idle = Fake::new(Box::new(|_, _, _| Vec::new()));
        let quiet = Movie::record(&rom, "probe", None, vec![0; 8], None, 60).unwrap();
        assert_eq!(replay(&mut idle, &quiet, &goal).unwrap().mesen_goal_frames, None);
    }
}
