//! Wait companion checks (issue #81, docs/wait-companion.md).
//!
//! Each cartridge runs twice from power-on with the same controller input: once
//! as built (Nib enabled) and once with the companion's enable byte cleared
//! before the job. Tokens with CRCs, cartridge RAM, APU writes, pictures and
//! the final nametable must match exactly (T2). The on run also records the
//! frame each routine first holds the screen, the status line it shows, the
//! poke latency, the shortest gap before a scheduled performance repeats,
//! sprite and NMI or vblank peaks, and the cycles the companion took.

use super::{write_png_rgb24, NesState, RunConfig, NTSC_VBLANK_BUDGET};
use crate::nes2::sha256_hex;
use serde_json::{json, Map, Value};
use std::{fs, path::Path};

/// Mirror of `cp_perm` in src/ui/companion.inc (a unit test keeps them equal).
const PERM: [[u8; 8]; 4] = [
    [0, 6, 3, 1, 7, 4, 2, 5],
    [2, 7, 0, 5, 3, 6, 1, 4],
    [4, 1, 6, 2, 5, 0, 7, 3],
    [5, 3, 7, 0, 4, 1, 6, 2],
];
const ROUTINES: [&str; 9] = ["think", "read", "sketch", "rummage", "magnify", "erase", "hum", "cheer", "poke"];
const STEPS: [&str; 12] = [
    "", "READING", "THINKING", "PLANNING", "FETCHING", "SKETCHING", "CHECKING", "FIXING", "SPEAKING",
    "WRITING", "DONE!", "STOPPED",
];
const R_SKETCH: u8 = 2;
const S_DONE: u8 = 10;
/// Nothing scheduled may repeat inside 30 seconds of NTSC frames.
const REPEAT_FLOOR: u32 = 1800;

/// Byte offsets inside the companion's 24-byte RAM block.
mod at {
    pub const ON: usize = 0;
    pub const STEP: usize = 1;
    pub const SEED: usize = 4;
    pub const SLOT: usize = 7;
    pub const ROUTINE: usize = 8;
    pub const RX: usize = 9;
    pub const RX_T: usize = 10;
    pub const VIS: usize = 15;
}

fn step(n: &mut NesState, mask: u8) -> Result<(), String> {
    n.pad_state = mask;
    let end = n.frame_count + 1;
    while n.frame_count < end && !n.done {
        n.step_cpu();
    }
    if let Some(e) = &n.fail_msg {
        return Err(e.clone());
    }
    if n.done {
        return Err("cartridge stopped".into());
    }
    Ok(())
}

/// What the on run saw of the companion, frame by frame.
struct Watch {
    base: usize,
    status_at: usize,
    /// Per frame: routine, pose record offset, visible.
    history: Vec<(u8, u8, bool)>,
    captured: [Option<(u32, String)>; 9],
    shots: Vec<(String, Vec<u8>)>,
    prefix: &'static str,
    /// Scheduled showings: (routine, performance, slot, first frame, last frame).
    shows: Vec<(u8, u8, u8, u32, u32)>,
    word_reactions: u32,
    last_rx_t: u8,
    sprite_peak: u8,
}

impl Watch {
    fn new(base: usize, status_at: usize, prefix: &'static str) -> Self {
        Self {
            base,
            status_at,
            history: Vec::new(),
            captured: Default::default(),
            shots: Vec::new(),
            prefix,
            shows: Vec::new(),
            word_reactions: 0,
            last_rx_t: 0,
            sprite_peak: 0,
        }
    }

    fn status(&self, n: &NesState) -> String {
        let row = &n.nametable[self.status_at..self.status_at + 18];
        String::from_utf8_lossy(row).trim_end_matches([' ', '\0']).to_string()
    }

    /// Call after every frame of the on run.
    fn observe(&mut self, n: &NesState) -> Result<(), String> {
        let c = &n.ram[self.base..self.base + 24];
        let visible = c[at::VIS] & 1 == 1 && c[at::STEP] != 0;
        let routine = c[at::ROUTINE];
        self.sprite_peak = self.sprite_peak.max(n.sprite_peak());
        // The screen of frame f shows the pose chosen at the end of frame f-1.
        let len = self.history.len();
        if len >= 4 && n.ppumask & 0x18 == 0x18 {
            let (r1, p1, v1) = self.history[len - 1];
            let steady = self.history[len - 4..].iter().all(|h| h.0 == r1 && h.2);
            // The idle stand is shared by every routine; capture a pose of its own,
            // held for two frames so the screen already shows it.
            let own = p1 != 0 && self.history[len - 2].1 == p1;
            let r = usize::from(r1);
            if v1 && steady && own && r < 9 && self.captured[r].is_none() {
                let status = self.status(n);
                if !status.is_empty() && !STEPS[1..].iter().any(|w| status.starts_with(w)) {
                    return Err(format!("status line shows {status:?}"));
                }
                self.captured[r] = Some((n.frame_count, status));
                self.shots.push((format!("{}-{}.png", self.prefix, ROUTINES[r]), n.render_rgb24()));
            }
        }
        self.history.push((routine, c[20], visible));
        if c[at::RX_T] > self.last_rx_t && c[at::RX] == R_SKETCH {
            self.word_reactions += 1;
        }
        self.last_rx_t = c[at::RX_T];
        if visible && c[at::RX_T] == 0 && c[at::STEP] < S_DONE {
            let seed = c[at::SEED];
            let p = PERM[usize::from((seed >> 3) & 3)][usize::from(c[at::SLOT].wrapping_add(seed) & 7)];
            let slot = c[at::SLOT];
            let f = n.frame_count;
            match self.shows.last_mut() {
                Some(s) if (s.0, s.1, s.2) == (routine, p, slot) && f - s.4 <= 300 => s.4 = f,
                _ => {
                    if let Some(s) = self.shows.iter_mut().rev().find(|s| (s.0, s.1, s.2) == (routine, p, slot) && f - s.4 <= 300) {
                        s.4 = f;
                    } else {
                        self.shows.push((routine, p, slot, f, f));
                    }
                }
            }
        }
        Ok(())
    }

    /// Shortest interval from the end of one showing of a scheduled performance
    /// to the start of its next showing in another slot.
    fn min_repeat_gap(&self) -> Option<u32> {
        let mut best: Option<u32> = None;
        for (i, a) in self.shows.iter().enumerate() {
            if let Some(b) = self.shows[i + 1..].iter().find(|b| (b.0, b.1) == (a.0, a.1) && b.2 != a.2) {
                let gap = b.3.saturating_sub(a.4);
                best = Some(best.map_or(gap, |g| g.min(gap)));
            }
        }
        best
    }

    fn routines(&self) -> Value {
        let mut m = Map::new();
        for (r, seen) in self.captured.iter().enumerate() {
            if let Some((frame, status)) = seen {
                m.insert(ROUTINES[r].into(), json!({"frame": frame, "status": status}));
            }
        }
        Value::Object(m)
    }
}

fn save_shots(dest: Option<&Path>, shots: &[(String, Vec<u8>)]) -> Result<(), String> {
    if let Some(d) = dest {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        for (name, fb) in shots {
            write_png_rgb24(&d.join(name), fb)?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Midnight Desk (Signal Chat), both mappers
// ---------------------------------------------------------------------------

const CHAT_RAM: usize = 0x68;
const CHAT_STATUS: usize = 0x348;
const CHAT_PRESS: u32 = 220;
const CHAT_POKE: u32 = 1500;
const CHAT_END: u32 = 8500;

struct ChatRun {
    tokens: Vec<(usize, u16, u16)>,
    token_cycles: u64,
    start_cycles: u64,
    prg_ram: Vec<u8>,
    apu: Vec<(u32, u16, u8)>,
    nametable: Vec<u8>,
    peak_nmi: u64,
    poke_frames: Option<u32>,
}

fn chat_run(rom: &[u8], on: bool, taps: &[(u32, u8)], end: u32, mut watch: Option<&mut Watch>) -> Result<ChatRun, String> {
    let mut n = NesState::from_bytes(rom, RunConfig { record_apu: true, ..Default::default() })?;
    let mut start_cycles = 0;
    let mut poke_frames = None;
    while n.frame_count < end {
        if n.frame_count == 200 && !on {
            n.ram[CHAT_RAM + at::ON] = 0;
        }
        if n.frame_count == CHAT_PRESS {
            start_cycles = n.cycles;
        }
        let mask = taps.iter().find(|t| t.0 <= n.frame_count && n.frame_count < t.0 + 2).map_or(0, |t| t.1);
        step(&mut n, mask)?;
        if let Some(w) = watch.as_deref_mut() {
            w.observe(&n)?;
        }
        // Poke acknowledged: the exclamation tile is in OAM (sprite 0).
        if on && poke_frames.is_none() && taps.iter().any(|t| t.0 == CHAT_POKE) && n.frame_count > CHAT_POKE && n.oam[1] == 0x23 && n.oam[0] < 0xEF {
            poke_frames = Some(n.frame_count - CHAT_POKE);
        }
    }
    Ok(ChatRun {
        tokens: n.tokens.iter().map(|t| (t.pos, t.id, t.crc)).collect(),
        token_cycles: n.tokens.iter().map(|t| t.cycles).sum(),
        start_cycles,
        prg_ram: n.prg_ram.clone(),
        apu: n.apu_writes.clone(),
        nametable: n.nametable[..960].to_vec(),
        peak_nmi: n.max_nmi_cyc,
        poke_frames,
    })
}

fn same_outcome(name: &str, on: &ChatRun, off: &ChatRun) -> Result<(), String> {
    if on.tokens != off.tokens {
        return Err(format!("{name}: tokens differ with the companion off: {:?} vs {:?}", on.tokens, off.tokens));
    }
    if on.prg_ram != off.prg_ram {
        return Err(format!("{name}: cartridge RAM differs with the companion off"));
    }
    if on.apu != off.apu {
        return Err(format!("{name}: APU writes differ with the companion off"));
    }
    if on.nametable != off.nametable {
        return Err(format!("{name}: final screen differs with the companion off"));
    }
    Ok(())
}

pub fn chat(root: &Path, dest: Option<&Path>) -> Result<(), String> {
    let mut reference = crate::ref_model::IntTransformer::load(&root.join("tables"))?;
    let expected = reference.expected_tuples(&[1, 338, 336, 403], 4);
    let mut carts = Vec::new();
    let mut shots = Vec::new();
    for (cart, prefix) in [("signal_chat_sxrom", "desk-sxrom"), ("signal_chat_mmc5", "desk-mmc5")] {
        let rom = fs::read(root.join("build").join(format!("{cart}.nes"))).map_err(|e| format!("{cart}: {e}"))?;
        let taps = [(CHAT_PRESS, 0x80), (CHAT_POKE, 0x80)];
        let mut watch = Watch::new(CHAT_RAM, CHAT_STATUS, prefix);
        let on = chat_run(&rom, true, &taps, CHAT_END, Some(&mut watch))?;
        let off = chat_run(&rom, false, &taps, CHAT_END, None)?;
        same_outcome(cart, &on, &off)?;
        if on.tokens != expected {
            return Err(format!("{cart}: tokens differ from the integer reference"));
        }
        let cancel_taps = [(CHAT_PRESS, 0x80), (1200, 0x40)];
        let mut cancel_watch = Watch::new(CHAT_RAM, CHAT_STATUS, prefix);
        let c_on = chat_run(&rom, true, &cancel_taps, 1600, Some(&mut cancel_watch))?;
        let cancel_watch_jots = cancel_watch.word_reactions;
        let c_off = chat_run(&rom, false, &cancel_taps, 1600, None)?;
        same_outcome(cart, &c_on, &c_off)?;
        if !c_on.tokens.is_empty() {
            return Err(format!("{cart}: cancel emitted a token"));
        }
        for (r, seen) in cancel_watch.captured.iter().enumerate() {
            if watch.captured[r].is_none() && seen.is_some() {
                watch.captured[r] = seen.clone();
            }
        }
        for (name, fb) in cancel_watch.shots {
            if !watch.shots.iter().any(|s| s.0 == name) {
                watch.shots.push((name, fb));
            }
        }
        let peak = on.peak_nmi.max(c_on.peak_nmi);
        if peak > NTSC_VBLANK_BUDGET || watch.sprite_peak > 8 {
            return Err(format!("{cart}: NMI peak {peak} or {} sprites on a line", watch.sprite_peak));
        }
        let gap = watch.min_repeat_gap();
        if gap.is_some_and(|g| g < REPEAT_FLOOR) {
            return Err(format!("{cart}: a scheduled performance repeated after {gap:?} frames"));
        }
        // Each committed word draws exactly one jot, the last one included.
        if watch.word_reactions != 4 || cancel_watch_jots != 0 {
            return Err(format!("{cart}: {} jots for four committed words, {cancel_watch_jots} after cancel", watch.word_reactions));
        }
        let poke = on.poke_frames.ok_or(format!("{cart}: poke never acknowledged"))?;
        if poke > 4 {
            return Err(format!("{cart}: poke acknowledged after {poke} frames"));
        }
        let on_cycles = on.token_cycles - on.start_cycles;
        let off_cycles = off.token_cycles - off.start_cycles;
        let ppm = (on_cycles as i64 - off_cycles as i64) * 1_000_000 / off_cycles as i64;
        eprintln!(
            "[T2] {cart}: companion on and off agree on 4/4 tokens, RAM, APU and screen; {on_cycles} vs {off_cycles} cycles to the fourth word ({:.3}% slower), peak NMI {} on, {} off, poke in {poke} frames, shortest repeat {gap:?} frames",
            ppm as f64 / 10_000.0,
            peak,
            off.peak_nmi.max(c_off.peak_nmi)
        );
        carts.push(json!({
            "rom": cart,
            "rom_sha256": sha256_hex(&rom),
            "tokens": on.tokens,
            "cycles_to_fourth_word_on": on_cycles,
            "cycles_to_fourth_word_off": off_cycles,
            "slowdown_ppm": ppm,
            "peak_nmi_on": peak,
            "peak_nmi_off": off.peak_nmi.max(c_off.peak_nmi),
            "sprite_peak": watch.sprite_peak,
            "poke_frames": poke,
            "word_reactions": watch.word_reactions,
            "min_repeat_gap_frames": gap,
            "routines": watch.routines(),
        }));
        shots.extend(watch.shots);
    }
    save_shots(dest, &shots)?;
    println!("{}", json!({"schema": 1, "parity": "T2", "carts": carts}));
    Ok(())
}

// ---------------------------------------------------------------------------
// Imagine
// ---------------------------------------------------------------------------

const IM_RAM: usize = 0x300;
const IM_STATUS: usize = 0x2E3;

struct PictureRun {
    frames: u32,
    chr: Vec<u8>,
    palette: [u8; 32],
    picture_nt: Vec<u8>,
    busy_cycles: u64,
    vblank_peak: u64,
    late_writes: u32,
    poke_frames: Option<u32>,
}

fn picture_run(rom: &[u8], prompt: &str, painting: &crate::imagine::learn::Picture, on: bool, poke: bool, watch: Option<&mut Watch>) -> Result<PictureRun, String> {
    let mut n = NesState::from_bytes(rom, RunConfig::default())?;
    super::pictures::step(&mut n, 0, 30)?;
    if !on {
        n.ram[IM_RAM + at::ON] = 0;
    }
    super::pictures::step(&mut n, 0, 10)?;
    super::pictures::type_text(&mut n, prompt)?;
    let mut watch = watch;
    let start = n.frame_count;
    let (cycles0, polls0) = (n.cycles, n.poll_cycles);
    n.vblank_write_peak = 0;
    n.late_ppu_writes = 0;
    let mut frames = None;
    let mut chr = Vec::new();
    let mut cost = 0;
    let mut poke_frames = None;
    while n.frame_count < start + 400 {
        let t = n.frame_count - start;
        let mask = if t < 2 { 0x10 } else if poke && (8..10).contains(&t) { 0x80 } else { 0 };
        step(&mut n, mask)?;
        if let Some(w) = watch.as_deref_mut() {
            w.observe(&n)?;
        }
        if poke && poke_frames.is_none() && t >= 8 && n.oam[0xA1] == 0xA3 && n.oam[0xA0] < 0xEF {
            poke_frames = Some(t + 1 - 8);
        }
        if frames.is_none() && n.ram[0x10] == 2 && n.ppuctrl & 0x10 != 0 {
            frames = Some(n.frame_count - start);
            cost = (n.cycles - cycles0) - (n.poll_cycles - polls0);
        } else if frames.is_some() && chr.is_empty() {
            super::pictures::check_picture(&n, painting).map_err(|e| format!("{prompt} (companion {}): {e}", if on { "on" } else { "off" }))?;
            chr = n.chr_mem.to_vec();
        }
    }
    let frames = frames.ok_or(format!("{prompt}: picture did not appear"))?;
    Ok(PictureRun {
        frames,
        chr,
        palette: n.palette,
        picture_nt: n.nametable[..0x400].to_vec(),
        busy_cycles: cost,
        vblank_peak: n.vblank_write_peak,
        late_writes: n.late_ppu_writes,
        poke_frames,
    })
}

pub fn imagine(root: &Path, model: &Path, dest: Option<&Path>) -> Result<(), String> {
    let bytes = crate::imagine::load(model)?;
    let rom = fs::read(root.join("build/imagine_sxrom.nes")).map_err(|e| format!("imagine: {e}"))?;
    if rom.get(16..16 + bytes.len()) != Some(bytes.as_slice()) {
        return Err("ROM and selected Imagine model differ".into());
    }
    let mut watch = Watch::new(IM_RAM, IM_STATUS, "imagine");
    let mut cases = Vec::new();
    let mut poke_frames = None;
    for (prompt, poke) in [("CAT", true), ("SUN AND MOON", false)] {
        let painting = crate::imagine::learn::picture(&bytes, prompt, 0);
        let on = picture_run(&rom, prompt, &painting, true, poke, Some(&mut watch))?;
        let off = picture_run(&rom, prompt, &painting, false, poke, None)?;
        if on.chr != off.chr {
            return Err(format!("{prompt}: picture tiles differ with the companion off"));
        }
        if on.frames != off.frames || on.palette != off.palette || on.picture_nt != off.picture_nt {
            return Err(format!("{prompt}: picture timing, inks or tiles differ with the companion off"));
        }
        if on.vblank_peak.max(off.vblank_peak) > NTSC_VBLANK_BUDGET || on.late_writes != off.late_writes {
            return Err(format!(
                "{prompt}: vblank writes peaked at {} and {} cycles, {} and {} late",
                on.vblank_peak, off.vblank_peak, on.late_writes, off.late_writes
            ));
        }
        if poke {
            let f = on.poke_frames.ok_or("Imagine poke never acknowledged")?;
            if f > 4 {
                return Err(format!("Imagine poke acknowledged after {f} frames"));
            }
            poke_frames = Some(f);
        }
        let extra = on.busy_cycles as i64 - off.busy_cycles as i64;
        eprintln!(
            "[T2] Imagine {prompt}: identical pixels, inks and {} frames with the companion on and off; companion {extra} cycles ({} per frame), vblank writes end {} cycles in (off {})",
            on.frames,
            extra / i64::from(on.frames),
            on.vblank_peak,
            off.vblank_peak
        );
        cases.push(json!({
            "prompt": prompt,
            "frames_on": on.frames,
            "frames_off": off.frames,
            "pixels_sha256": sha256_hex(&painting.pixels),
            "busy_cycles_on": on.busy_cycles,
            "busy_cycles_off": off.busy_cycles,
            "companion_cycles": extra,
            "vblank_write_peak_on": on.vblank_peak,
            "vblank_write_peak_off": off.vblank_peak,
            "late_ppu_writes": on.late_writes,
        }));
    }
    // Cancel with B during the job: Nib erases, the caption stays.
    let mut n = NesState::from_bytes(&rom, RunConfig::default())?;
    super::pictures::step(&mut n, 0, 40)?;
    super::pictures::type_text(&mut n, "CAT")?;
    let start = n.frame_count;
    while n.frame_count < start + 120 {
        let t = n.frame_count - start;
        let mask = if t < 2 { 0x10 } else if (12..14).contains(&t) { 0x40 } else { 0 };
        step(&mut n, mask)?;
        watch.observe(&n)?;
    }
    if n.ram[0x10] != 0 || &n.nametable[0x103..0x106] != b"CAT" {
        return Err("cancel lost the caption".into());
    }
    if watch.sprite_peak > 8 {
        return Err(format!("{} sprites on one scanline", watch.sprite_peak));
    }
    save_shots(dest, &watch.shots)?;
    println!(
        "{}",
        json!({"schema": 1, "parity": "T2", "rom_sha256": sha256_hex(&rom), "model_sha256": sha256_hex(&bytes), "sprite_peak": watch.sprite_peak, "poke_frames": poke_frames, "cases": cases, "routines": watch.routines()})
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every runtime zero page symbol in src/zp_defs.inc (with its size from the
    /// "nB:" comment) lies inside the declared ranges, so a consumer that passes
    /// ZP_ASSERT_FREE cannot collide with the runtime.
    #[test]
    fn runtime_zero_page_stays_inside_declared_ranges() {
        let src = include_str!("../../../../src/zp_defs.inc");
        let runtime = &src[..src.find("; Game state machine").expect("consumer block")];
        let ranges = [(0x00, 0x60), (0x80, 0x9C), (0xA0, 0xB0)];
        let mut seen = 0;
        for line in runtime.lines() {
            let Some((name, rest)) = line.split_once('=') else { continue };
            let name = name.trim();
            let value = rest.split(';').next().unwrap().trim();
            let Some(hex) = value.strip_prefix('$') else { continue };
            let Ok(addr) = usize::from_str_radix(hex, 16) else { continue };
            if addr > 0xFF || name.starts_with("ZP_KERNEL_END") || name.starts_with("ZP_UI_") || name.starts_with("ZP_RT_ABI_") || name.starts_with("ZP_GAME_END") {
                continue;
            }
            let size = rest
                .split_once(';')
                .and_then(|(_, c)| c.trim().split_once("B:"))
                .and_then(|(n, _)| n.trim().parse::<usize>().ok())
                .unwrap_or(1);
            assert!(
                ranges.iter().any(|&(lo, hi)| addr >= lo && addr + size <= hi),
                "{name} at ${addr:02X} ({size} bytes) is outside the declared runtime ranges"
            );
            seen += 1;
        }
        assert!(seen > 100, "parsed only {seen} zero page symbols");
    }

    /// The host mirror of the schedule must equal the cartridge table, and every
    /// row must be a permutation, so a performance recurs only 8 slots later.
    #[test]
    fn schedule_matches_cartridge_and_never_repeats_early() {
        let src = include_str!("../../../../src/ui/companion.inc");
        let start = src.find("cp_perm:").expect("cp_perm table");
        let rows: Vec<Vec<u8>> = src[start..]
            .lines()
            .skip(1)
            .take(4)
            .map(|l| l.trim().trim_start_matches(".byte").split(',').map(|v| v.trim().parse().unwrap()).collect())
            .collect();
        for (row, mirror) in rows.iter().zip(PERM) {
            assert_eq!(row.as_slice(), mirror.as_slice());
            let mut seen = [false; 8];
            for &p in row {
                seen[usize::from(p)] = true;
            }
            assert!(seen.iter().all(|&s| s));
        }
        // 7 whole slots of 32 beats of 9 frames lie between two showings.
        const _: () = assert!(7 * 32 * 9 >= REPEAT_FLOOR);
        assert_eq!(STEPS.len(), 12);
    }
}
