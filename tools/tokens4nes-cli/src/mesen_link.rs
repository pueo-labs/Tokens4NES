//! Rust side of the one generic MesenCE driver (`test/emu/mesen_driver.lua`).
//!
//! MesenCE can only be scripted in Lua, so a single fixed Lua file runs inside the
//! emulator and obeys line commands sent over two named pipes. Every case's input
//! schedule, adaptive wait, observation and verdict lives in `mesen_cases.rs`, which
//! talks to the emulator only through the [`Emu`] trait below. The same trait is
//! implemented by a scripted fake so the case logic is unit tested without MesenCE.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;

/// The only Lua in the repository. Written into each disposable profile per run.
pub const DRIVER: &str = include_str!("../../../test/emu/mesen_driver.lua");

/// Memory spaces the cases observe. Each maps to a MesenCE `emu.memType` name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mem {
    /// CPU address space, read without side effects.
    Cpu,
    /// PPU address space (pattern tables, nametables), read without side effects.
    Ppu,
    /// The 32-byte palette RAM.
    Palette,
}

impl Mem {
    fn name(self) -> &'static str {
        match self {
            Mem::Cpu => "nesDebug",
            Mem::Ppu => "nesPpuDebug",
            Mem::Palette => "nesPaletteRam",
        }
    }
}

/// A CPU write observed by a watch, with the requested bytes read inside the write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WriteEvent {
    /// Frames completed when the write happened (the old scripts' `frame`).
    pub frame: u32,
    pub addr: u16,
    pub value: u8,
    /// Concatenated snapshot of the watch ranges, in order.
    pub snap: Vec<u8>,
}

impl WriteEvent {
    /// Little-endian word from two snapshot offsets.
    pub fn word(&self, lo: usize, hi: usize) -> u16 {
        u16::from(self.snap[lo]) | u16::from(self.snap[hi]) << 8
    }
}

/// What a case may do to the emulator: the whole vocabulary of the Lua driver.
pub trait Emu {
    /// Register a write watch on a CPU address before the first frame.
    /// `ranges` are (address, length) pairs read inside every matching write.
    fn watch(&mut self, addr: u16, ranges: &[(u16, u16)]) -> Result<(), String>;
    /// Run `frames` frames. Returns the watched writes that happened, in order.
    fn advance(&mut self, frames: u32) -> Result<Vec<WriteEvent>, String>;
    /// Frames completed so far.
    fn frame(&self) -> u32;
    /// One byte of the given memory at the current frame boundary.
    fn read(&mut self, mem: Mem, addr: u16) -> Result<u8, String>;
    /// A numeric field of `emu.getState()`, if the emulator exposes it.
    fn state(&mut self, key: &str) -> Result<Option<i64>, String>;
    /// Save a screenshot. Returns the PNG bytes, or `None` if none was produced.
    fn shot(&mut self, path: &Path) -> Result<Option<Vec<u8>>, String>;
    /// Port 1 buttons applied from the next poll: A B Select Start Up Down Left Right.
    fn pad(&mut self, mask: u8) -> Result<(), String>;

    fn cpu(&mut self, addr: u16) -> Result<u8, String> {
        self.read(Mem::Cpu, addr)
    }
    fn ppu(&mut self, addr: u16) -> Result<u8, String> {
        self.read(Mem::Ppu, addr)
    }
    fn cpu_word(&mut self, lo: u16, hi: u16) -> Result<u16, String> {
        Ok(u16::from(self.cpu(lo)?) | u16::from(self.cpu(hi)?) << 8)
    }
    fn bytes(&mut self, mem: Mem, addr: u16, len: usize) -> Result<Vec<u8>, String> {
        (0..len).map(|i| self.read(mem, addr.wrapping_add(i as u16))).collect()
    }
    /// PPU bytes as text, one char per byte (Latin-1), like the old `string.char` loops.
    fn ppu_text(&mut self, addr: u16, len: usize) -> Result<String, String> {
        Ok(self.bytes(Mem::Ppu, addr, len)?.into_iter().map(char::from).collect())
    }
    /// CPU bytes as text, one char per byte.
    fn cpu_text(&mut self, addr: u16, len: usize) -> Result<String, String> {
        Ok(self.bytes(Mem::Cpu, addr, len)?.into_iter().map(char::from).collect())
    }
}

/// Named button masks, matching the bit order of `pad`.
pub fn button(name: &str) -> u8 {
    match name {
        "a" => 0x80,
        "b" => 0x40,
        "select" => 0x20,
        "start" => 0x10,
        "up" => 0x08,
        "down" => 0x04,
        "left" => 0x02,
        "right" => 0x01,
        _ => 0,
    }
}

/// A live MesenCE process running the generic driver.
pub struct Link {
    tx: File,
    rx: BufReader<File>,
    frame: u32,
    cache: HashMap<(Mem, u16), Vec<u8>>,
    exited: mpsc::Receiver<i32>,
    transcript: Vec<String>,
}

#[cfg(unix)]
fn make_fifo(path: &Path) -> Result<(), String> {
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn mkfifo(path: *const std::ffi::c_char, mode: u32) -> i32;
    }
    let name = std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    // SAFETY: `name` is a valid NUL-terminated path that outlives the call.
    if unsafe { mkfifo(name.as_ptr(), 0o600) } != 0 {
        return Err(format!("mkfifo {}: {}", path.display(), std::io::Error::last_os_error()));
    }
    Ok(())
}

#[cfg(not(unix))]
fn make_fifo(path: &Path) -> Result<(), String> {
    Err(format!("named pipes are unavailable for {}", path.display()))
}

impl Link {
    /// Launch `command` (a prepared MesenCE `--testrunner` invocation without its
    /// script argument) on the driver, with pipes named after `stem`.
    pub fn launch(mut command: Command, profile: &Path, stem: &Path) -> Result<Self, String> {
        let script = profile.join("mesen_driver.lua");
        fs::write(&script, DRIVER).map_err(|e| format!("stage driver: {e}"))?;
        let to_lua = stem.with_extension("link-in");
        let from_lua = stem.with_extension("link-out");
        for pipe in [&to_lua, &from_lua] {
            make_fifo(pipe)?;
        }
        // Read-write opens never block and keep both pipes alive for the whole run.
        let open = |p: &PathBuf| OpenOptions::new().read(true).write(true).open(p)
            .map_err(|e| format!("open {}: {e}", p.display()));
        let tx = open(&to_lua)?;
        let rx = open(&from_lua)?;
        let mut sentinel = open(&from_lua)?;
        command.arg(&script)
            .env("TOKENS4NES_LINK_IN", &to_lua)
            .env("TOKENS4NES_LINK_OUT", &from_lua);
        let mut child = command.spawn().map_err(|e| format!("failed to launch MesenCE: {e}"))?;
        let (done, exited) = mpsc::channel();
        std::thread::spawn(move || {
            let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
            // Wake a reader blocked on the pipe; the line can never come from the driver.
            let _ = writeln!(sentinel, "exit {code}");
            let _ = done.send(code);
        });
        let mut link = Self { tx, rx: BufReader::new(rx), frame: 0, cache: HashMap::new(), exited, transcript: Vec::new() };
        match link.line()?.as_str() {
            "ready" => Ok(link),
            other => Err(format!("driver did not start: {other}")),
        }
    }

    fn line(&mut self) -> Result<String, String> {
        let mut line = String::new();
        self.rx.read_line(&mut line).map_err(|e| format!("driver pipe: {e}"))?;
        let line = line.trim_end().to_string();
        if line.is_empty() {
            return Err("driver pipe closed".into());
        }
        if let Some(code) = line.strip_prefix("exit ") {
            return Err(format!("MesenCE exited with code {code} at frame {} before the case finished", self.frame));
        }
        Ok(line)
    }

    fn send(&mut self, command: &str) -> Result<(), String> {
        if self.transcript.len() == 32 {
            self.transcript.remove(0);
        }
        self.transcript.push(format!("{} {command}", self.frame));
        writeln!(self.tx, "{command}").map_err(|e| format!("driver pipe: {e}"))
    }

    fn ask(&mut self, command: &str) -> Result<String, String> {
        self.send(command)?;
        let line = self.line()?;
        line.strip_prefix("= ").map(str::to_string)
            .ok_or_else(|| format!("unexpected driver reply to {command}: {line}"))
    }

    /// Emulator-reported path of the loaded ROM.
    pub fn rom_path(&mut self) -> Result<String, String> {
        self.ask("rom")
    }

    /// Stop the emulator with `code` and return the process exit code.
    pub fn stop(mut self, code: i32) -> Result<i32, String> {
        self.send(&format!("stop {code}"))?;
        self.exited.recv().map_err(|_| "MesenCE watcher vanished".to_string())
    }

    /// The most recent commands sent, for diagnosing a failed run.
    pub fn transcript(&self) -> &[String] {
        &self.transcript
    }
}

fn parse_hex(text: &str) -> Result<Vec<u8>, String> {
    if text.len() % 2 != 0 {
        return Err(format!("odd hex reply: {text}"));
    }
    (0..text.len()).step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).map_err(|_| format!("bad hex reply: {text}")))
        .collect()
}

/// Parse one `w FRAME ADDR VALUE HEX` line written by the driver.
pub fn parse_event(line: &str) -> Result<WriteEvent, String> {
    let mut fields = line.split(' ');
    let bad = || format!("malformed driver event: {line}");
    if fields.next() != Some("w") {
        return Err(bad());
    }
    let frame = fields.next().and_then(|f| f.parse().ok()).ok_or_else(bad)?;
    let addr = fields.next().and_then(|f| u16::from_str_radix(f, 16).ok()).ok_or_else(bad)?;
    let value = fields.next().and_then(|f| u8::from_str_radix(f, 16).ok()).ok_or_else(bad)?;
    let snap = parse_hex(fields.next().unwrap_or(""))?;
    if fields.next().is_some() {
        return Err(bad());
    }
    Ok(WriteEvent { frame, addr, value, snap })
}

impl Emu for Link {
    fn watch(&mut self, addr: u16, ranges: &[(u16, u16)]) -> Result<(), String> {
        let mut command = format!("watch {addr:X}");
        for (a, l) in ranges {
            command.push_str(&format!(" {a:X}:{l:X}"));
        }
        self.send(&command)
    }

    fn advance(&mut self, frames: u32) -> Result<Vec<WriteEvent>, String> {
        if frames == 0 {
            return Ok(Vec::new());
        }
        self.cache.clear();
        self.send(&format!("run {frames}"))?;
        let mut events = Vec::new();
        loop {
            let line = self.line()?;
            if let Some(frame) = line.strip_prefix("f ") {
                let frame: u32 = frame.parse().map_err(|_| format!("bad frame line: {line}"))?;
                if frame != self.frame + frames {
                    return Err(format!("driver skipped to frame {frame}, expected {}", self.frame + frames));
                }
                self.frame = frame;
                return Ok(events);
            }
            events.push(parse_event(&line)?);
        }
    }

    fn frame(&self) -> u32 {
        self.frame
    }

    fn read(&mut self, mem: Mem, addr: u16) -> Result<u8, String> {
        // Whole 256-byte pages of CPU and PPU space per frame keep round trips few.
        let (base, len) = match mem {
            Mem::Palette => (addr, 1),
            _ => (addr & 0xFF00, 0x100),
        };
        if !self.cache.contains_key(&(mem, base)) {
            let reply = self.ask(&format!("read {} {base:X} {len:X}", mem.name()))?;
            let bytes = parse_hex(&reply)?;
            if bytes.len() != len as usize {
                return Err(format!("short read at {base:04X}: {reply}"));
            }
            self.cache.insert((mem, base), bytes);
        }
        Ok(self.cache[&(mem, base)][usize::from(addr - base)])
    }

    fn state(&mut self, key: &str) -> Result<Option<i64>, String> {
        let reply = self.ask(&format!("state {key}"))?;
        Ok(reply.parse::<f64>().ok().map(|v| v as i64))
    }

    fn shot(&mut self, path: &Path) -> Result<Option<Vec<u8>>, String> {
        let bytes: usize = self.ask(&format!("shot {}", path.display()))?.parse()
            .map_err(|_| "bad screenshot reply".to_string())?;
        if bytes == 0 {
            return Ok(None);
        }
        let png = fs::read(path).map_err(|e| format!("read screenshot {}: {e}", path.display()))?;
        if png.len() != bytes {
            return Err(format!("screenshot {} is {} bytes, driver wrote {bytes}", path.display(), png.len()));
        }
        Ok(Some(png))
    }

    fn pad(&mut self, mask: u8) -> Result<(), String> {
        self.send(&format!("pad {mask:X}"))
    }
}


/// A scripted stand-in for MesenCE used by unit tests. `step` runs once per frame
/// with the new frame number, the memory and the current pad mask, and returns the
/// watched writes of that frame.
#[cfg(test)]
pub type FakeStep = Box<dyn FnMut(u32, &mut HashMap<(Mem, u16), u8>, u8) -> Vec<WriteEvent>>;

#[cfg(test)]
pub struct Fake {
    pub frame: u32,
    pub mem: HashMap<(Mem, u16), u8>,
    pub state: HashMap<String, i64>,
    pub pad_now: u8,
    pub pads: Vec<(u32, u8)>,
    pub watches: Vec<u16>,
    pub shots: u32,
    pub step: FakeStep,
}

#[cfg(test)]
impl Fake {
    pub fn new(step: FakeStep) -> Self {
        Fake { frame: 0, mem: HashMap::new(), state: HashMap::new(), pad_now: 0, pads: Vec::new(),
            watches: Vec::new(), shots: 0, step }
    }
    pub fn set(&mut self, mem: Mem, addr: u16, bytes: &[u8]) {
        for (i, b) in bytes.iter().enumerate() {
            self.mem.insert((mem, addr + i as u16), *b);
        }
    }
}

#[cfg(test)]
impl Emu for Fake {
    fn watch(&mut self, addr: u16, _: &[(u16, u16)]) -> Result<(), String> {
        self.watches.push(addr);
        Ok(())
    }
    fn advance(&mut self, frames: u32) -> Result<Vec<WriteEvent>, String> {
        let mut events = Vec::new();
        for _ in 0..frames {
            self.frame += 1;
            events.extend((self.step)(self.frame, &mut self.mem, self.pad_now));
        }
        Ok(events)
    }
    fn frame(&self) -> u32 {
        self.frame
    }
    fn read(&mut self, mem: Mem, addr: u16) -> Result<u8, String> {
        Ok(*self.mem.get(&(mem, addr)).unwrap_or(&0))
    }
    fn state(&mut self, key: &str) -> Result<Option<i64>, String> {
        Ok(self.state.get(key).copied())
    }
    fn shot(&mut self, _: &Path) -> Result<Option<Vec<u8>>, String> {
        self.shots += 1;
        let screen = self.bytes(Mem::Ppu, 0x2000, 960)?;
        Ok(Some([&[self.read(Mem::Cpu, 0x88)?][..], &screen].concat()))
    }
    fn pad(&mut self, mask: u8) -> Result<(), String> {
        if mask != self.pad_now {
            self.pads.push((self.frame, mask));
        }
        self.pad_now = mask;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_driver_events() {
        let e = parse_event("w 12 004F 80 0102A0").unwrap();
        assert_eq!(e, WriteEvent { frame: 12, addr: 0x4F, value: 0x80, snap: vec![1, 2, 0xA0] });
        assert_eq!(e.word(0, 1), 0x0201);
        assert_eq!(parse_event("w 3 0263 01").unwrap().snap, Vec::<u8>::new());
        for bad in ["", "f 3", "w x 004F 80", "w 1 004F 80 0", "w 1 004F 80 00 extra", "w 1 004F 100"] {
            assert!(parse_event(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn button_bits_match_driver_order() {
        let names = ["a", "b", "select", "start", "up", "down", "left", "right"];
        for (i, name) in names.iter().enumerate() {
            assert_eq!(button(name), 0x80 >> i);
        }
        assert_eq!(button("turbo"), 0);
    }

    #[test]
    fn driver_stays_generic_and_small() {
        assert!(DRIVER.lines().count() <= 150);
        // No game addresses, strings or verdicts: only the protocol vocabulary.
        for forbidden in ["0x4F", "0x4f", "pass", "fail", "expected", "TOKENS4NES_MODE", "EXPECT"] {
            assert!(!DRIVER.contains(forbidden), "driver mentions {forbidden}");
        }
    }
}
