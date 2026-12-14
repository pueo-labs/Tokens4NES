//! Save gallery replays (docs/save-format.md): make a picture or a song on the cartridge,
//! save it, power-cycle with the battery image, load it, and compare the screen with
//! the exported PNG and the APU register stream with the one the WAV is rendered from.

use super::pictures::{step, tap, type_text, wait};
use super::{NesState, RunConfig, CYCLES_PER_FRAME};
use crate::save::{self, Slot, IMAGINE, PULSE_DECK};
use std::path::Path;

fn boot(rom: &[u8], sav: Option<&[u8]>, record_apu: bool) -> Result<NesState, String> {
    NesState::from_bytes(rom, RunConfig { record_apu, sram_in: sav.map(<[u8]>::to_vec), ..Default::default() })
}

fn wait_for(n: &mut NesState, limit: u32, what: &str, done: impl Fn(&NesState) -> bool) -> Result<(), String> {
    let start = n.frame_count;
    while !done(n) {
        step(n, 0, 1)?;
        if n.frame_count - start > limit {
            return Err(format!("timed out waiting for {what}"));
        }
    }
    Ok(())
}

fn nt_text(n: &NesState, index: usize, len: usize) -> String {
    String::from_utf8_lossy(&n.nametable[index..index + len]).into_owned()
}

/// MMC1B PRG-RAM enable bit as the cartridge last wrote it.
fn ram_disabled(n: &NesState) -> bool {
    n.mmc1_prg & 0x10 != 0
}

// ---------------------------------------------------------------------------
// Pulse Deck
// ---------------------------------------------------------------------------

const PD_GENRE: usize = 0xB0;
const PD_TEMPO: usize = 0xB3;
const PD_LANES: usize = 0x200;
const PD_SV_REQ: usize = 0x2E8;
const PD_SV_NOTE: usize = 0x2EA;
const PD_SV_CUR: usize = 0x2EC;
const SAVE_CHORD: u8 = 0x22; // SELECT + LEFT
const LOAD_CHORD: u8 = 0x60; // SELECT + B
const NOTE_ROW: usize = 0x2A2; // row 21, column 2
/// NTSC front-loader reset at an instruction boundary. Keep the current memory,
/// mapper, and video phase. The emulator only logs APU writes, so this tests
/// the cartridge's recovery, not the analog output at the instant of reset.
pub(super) fn soft_reset(n: &mut NesState) {
    n.sp = n.sp.wrapping_sub(3);
    n.p |= super::F_I;
    n.ppuctrl = 0;
    n.ppumask = 0;
    n.ppu_latch = 0;
    n.ppu_buf = 0;
    n.in_nmi = false;
    n.nmi_pending = false;
    n.nmi_delayed = false;
    n.nmi_edge_dot = None;
    n.instr_bus = 0;
    n.pc = n.read16(0xfffc);
    n.cycles += super::RESET_CYCLES;
    n.ppu_tick(super::RESET_CYCLES);
}

/// Start the ordinary kit route. Interrupt an active job and compare with
/// a fresh console powered on with exactly the same battery contents.
pub(crate) fn live_reset(path: &Path, taps: &[(u32, u8)]) -> Result<(), String> {
    let rom = std::fs::read(path).map_err(|e| e.to_string())?;
    let mut n = boot(&rom, None, false)?;
    let limit = taps.last().ok_or("missing live controls")?.0 + 500;
    while n.frame_count < limit && !n.saw_busy {
        let frame = n.frame_count;
        let mask = taps.iter().find(|(f,_)| (*f..*f+2).contains(&frame)).map_or(0, |t| t.1);
        step(&mut n, mask, 1)?;
    }
    step(&mut n, 0, 25)?;
    if !n.saw_busy || n.ram[0xa0] != 2 || n.ram[0x4b] != 1 || !n.tokens.is_empty() {
        return Err("did not reach active inference before token one".into());
    }
    let mut cold = boot(&rom, Some(&n.prg_ram), false)?;
    soft_reset(&mut n);
    // The first vblank can fall on either side of the reset handler's
    // initial PPUSTATUS read. Allow one frame of phase, never per-frame drift.
    let observe = |state: &mut NesState, start: u32, count: usize| {
        step(state, 0, start)?;
        let mut frames = Vec::new();
        for _ in 0..count {
            step(state, 0, 1)?;
            frames.push((state.render_rgb24(), state.ram[0xa0], state.ram[0x4b]));
        }
        Ok::<_, String>(frames)
    };
    let expected = observe(&mut cold, 208, 5)?;
    let resumed = observe(&mut n, 209, 3)?;
    if !expected.windows(3).any(|window| window == resumed)
        || !n.tokens.is_empty() || !cold.tokens.is_empty()
        || n.max_nmi_cyc > super::NTSC_VBLANK_BUDGET
    {
        return Err(format!("reset differs from battery boot, runtime states {}/{} (cold {}/{})",
            n.ram[0xa0], n.ram[0x4b], cold.ram[0xa0], cold.ram[0x4b]));
    }
    Ok(())
}

/// Align to the first downbeat so reset phase cannot mask a shifted note.
/// Compare every APU write through the mute at the end of the new take.
pub(crate) fn second_shift_reset(path: &Path, reference: &super::RunResult) -> Result<(), String> {
    let rom = std::fs::read(path).map_err(|e| e.to_string())?;
    let mut n = NesState::from_bytes(&rom, RunConfig {
        record_apu: true, watch_ram: Some((0x264, 0x265)), ..Default::default()
    })?;
    step(&mut n, 0, 600)?;
    if !(1..=16).contains(&n.ram[0x264]) || n.ram[0x265] != 0 || n.apu_writes.is_empty() {
        return Err("Second Shift not playing before reset".into());
    }
    soft_reset(&mut n);
    n.apu_writes.clear();
    n.ram_writes.clear();
    step(&mut n, 0, 2400)?;
    let take = |clock: &[(u32, u16, u8)], audio: &[(u32, u16, u8)]| {
        let first = clock.iter().find(|&&(_, a, v)| a == 0x264 && v == 1)
            .ok_or("missing Second Shift downbeat")?.0;
        Ok::<Vec<_>, String>(audio.iter().filter(|e| e.0 >= first)
            .map(|&(f, a, v)| (f - first, a, v)).collect())
    };
    if take(&n.ram_writes, &n.apu_writes)? != take(&reference.ram_writes, &reference.apu_writes)?
        || n.ram[0x265] != 1 || n.max_nmi_cyc > super::NTSC_VBLANK_BUDGET
        || !n.tokens.is_empty()
    {
        return Err("Second Shift failed to restart a clean take during playback".into());
    }
    live_reset(path, &[(230, 1)])
}

/// Start from the real first ending, with the receiver set to authored mode.
/// Reset during live inference, then again in the middle of saving ending two.
pub(crate) fn midnight_resets(path: &Path, saved: &[u8]) -> Result<(), String> {
    let rom = std::fs::read(path).map_err(|e| e.to_string())?;
    let mut n = NesState::from_bytes(&rom, RunConfig {
        power_seed: Some(42),
        sram_in: Some(saved.to_vec()),
        ..Default::default()
    })?;
    let press = |n: &mut NesState, button| {
        tap(n, button)?;
        step(n, 0, 20)
    };
    let title = |n: &NesState, model| {
        n.ram[0xb0] == 0 && n.ram[0xb5] == 1 && n.ram[0x9c] == 1
            && n.ram[0xa9] == model && n.ram[0x4b] == 0
    };
    step(&mut n, 0, 210)?;
    if !title(&n, 0) {
        return Err("Midnight lost the first ending on cold boot".into());
    }
    for button in [4, 128, 128] {
        press(&mut n, button)?;
    }
    if n.ram[0x4b] != 1 || n.ram[0xb0] != 2 {
        return Err("Midnight did not reach live reception".into());
    }
    soft_reset(&mut n);
    step(&mut n, 0, 210)?;
    if !title(&n, 1) {
        return Err("Midnight lost history or stayed busy after reset".into());
    }
    for button in [4, 128, 4, 128, 128, 4] {
        press(&mut n, button)?;
    }
    if n.ram[0xb0..=0xb2] != [3, 1, 1] {
        return Err("Midnight did not reach the second choice".into());
    }
    let before = n.prg_ram.clone();
    let start = n.frame_count;
    while n.frame_count < start + 30 && !n.done {
        n.pad_state = if n.frame_count < start + 2 { 128 } else { 0 };
        n.step_cpu();
        for base in [0xf80, 0xfc0] {
            if n.prg_ram[base + 8] == before[base + 8] {
                continue;
            }
            let other = base ^ 0x40;
            let previous = other..other + 17;
            if n.prg_ram[base + 16] != 0 || n.prg_ram[base + 8] != 11
                || before[other + 16] != 0xa5
            {
                return Err("Midnight published an incomplete ending".into());
            }
            soft_reset(&mut n);
            step(&mut n, 0, 210)?;
            if !title(&n, 0) || n.prg_ram[previous.clone()] != before[previous] {
                return Err("Midnight lost the previous record after interrupted save".into());
            }
            return Ok(());
        }
    }
    Err("Midnight never wrote the second ending".into())
}

/// Begin a real second save. Stop immediately after the cartridge has
/// written evidence of a partial payload, before it can publish the commit byte.
fn interrupt_second_save(
    n: &mut NesState,
    gallery: &save::Gallery,
    buttons: u8,
) -> Result<(), String> {
    let second = gallery.offset(1);
    let part = second + save::HEADER..second + save::HEADER + 16;
    let original = n.prg_ram[part.clone()].to_vec();
    let previous = n.prg_ram[gallery.offset(0)..second].to_vec();
    let start = n.frame_count;
    while n.frame_count < start + 120 && !n.done {
        n.pad_state = if n.frame_count < start + 2 {
            buttons
        } else {
            0
        };
        n.step_cpu();
        if n.prg_ram[part.clone()] != original {
            if n.prg_ram[second] != 0
                || save::newest(&n.prg_ram, gallery) != Some((0, 1))
            {
                return Err(format!("{}: partial save visible", gallery.name));
            }
            soft_reset(n);
            step(n, 0, 200)?;
            if n.prg_ram[gallery.offset(0)..second] != previous
                || save::newest(&n.prg_ram, gallery) != Some((0, 1))
            {
                return Err(format!("{}: reset lost previous slot", gallery.name));
            }
            return Ok(());
        }
    }
    Err(format!(
        "{}: never observed second save payload",
        gallery.name
    ))
}

fn pulse_resets(rom: &[u8], sav: &[u8], payload: &[u8]) -> Result<(), String> {
    let mut n = boot(rom, Some(sav), true)?;
    step(&mut n, 0, 200)?;
    if n.ram[0xb5] != 1 || n.apu_writes.is_empty() {
        return Err("Pulse Deck did not start live generation and music".into());
    }
    soft_reset(&mut n);
    step(&mut n, 0, 200)?;
    if nt_text(&n, NOTE_ROW, 22) != "SEL+L:SAVE  SEL+B:LOAD" || n.ram[0xb5] != 1 {
        return Err("Pulse Deck did not restart after generation reset".into());
    }
    record_load(&mut n, 0, 1)?;
    soft_reset(&mut n);
    step(&mut n, 0, 200)?;
    record_load(&mut n, 0, 1)?;
    tap(&mut n, 0x04)?;
    if song_ram(&n) == payload {
        return Err("tempo edit before reset did not apply".into());
    }
    interrupt_second_save(&mut n, &PULSE_DECK, SAVE_CHORD)?;
    let song = record_load(&mut n, 0, 1)?;
    if song_ram(&n) != payload || song.frames.is_empty() {
        return Err("Pulse Deck could not play previous song after interrupted save".into());
    }
    println!("Pulse Deck: reset during live generation, playback and save recovered song 01");
    Ok(())
}

/// Playback of one saved song, from the frame its load finished.
pub struct SongRun {
    /// Frame-level register stream, frames relative to the load.
    pub frames: Vec<(u32, u16, u8)>,
    timed: Vec<(u64, u16, u8)>,
    cpu_hi: Vec<u8>,
    start: u64,
    end: u64,
    pub frame_count: u32,
}

impl SongRun {
    pub fn stream_digest(&self) -> String {
        let mut bytes = Vec::with_capacity(self.frames.len() * 7);
        for &(f, a, v) in &self.frames {
            bytes.extend_from_slice(&f.to_le_bytes());
            bytes.extend_from_slice(&a.to_le_bytes());
            bytes.push(v);
        }
        crate::nes2::sha256_hex(&bytes)
    }

    /// 44.1 kHz 16-bit mono with the NES-001 filter profile, from the load onward.
    pub fn wav(&self) -> Result<Vec<u8>, String> {
        let hi = &self.cpu_hi;
        let mem = |a: u16| if a >= 0x8000 { hi[usize::from(a - 0x8000)] } else { 0 };
        let samples = crate::apu::render_with(&self.timed, self.start, self.end, &mem, crate::apu::Filter::Nes);
        let (pcm, _) = crate::apu::to_pcm16(&samples, 1.0);
        Ok(crate::apu::wav_bytes(&pcm, crate::apu::SAMPLE_RATE))
    }
}

fn chord(n: &mut NesState, mask: u8) -> Result<(), String> {
    step(n, mask, 1)?;
    step(n, 0, 2)
}

/// Press SELECT+B until slot `slot` is the loaded song, then record `loops` passes.
fn record_load(n: &mut NesState, slot: usize, loops: u32) -> Result<SongRun, String> {
    for _ in 0..=PULSE_DECK.slots {
        let apu_from = n.apu_writes.len();
        let timed_from = n.apu_timed.len();
        chord(n, LOAD_CHORD)?;
        wait_for(n, 4000, "a Pulse Deck load", |n| n.ram[PD_SV_REQ] == 0 && matches!(n.ram[PD_SV_NOTE], 4..=6))?;
        match n.ram[PD_SV_NOTE] {
            6 => return Err("Pulse Deck found no saved songs".into()),
            4 if usize::from(n.ram[PD_SV_CUR]) == slot + 1 => {
                // The load ends with $4015 = $0F; the stream is every write after it, timed
                // from the next write (the music NMI), as the MesenCE case does.
                let song = save::Song::decode(&song_ram(n))?;
                let window = loops * song.loop_frames();
                let status = n.apu_writes[apu_from..].iter().position(|w| w.1 == 0x4015).ok_or("load wrote no $4015")?;
                let apu_from = apu_from + status + 1;
                while n.apu_writes.len() <= apu_from {
                    step(n, 0, 1)?;
                }
                let first = n.apu_writes[apu_from].0;
                let start = n.apu_timed[timed_from..].iter().find(|w| w.1 == 0x4015).ok_or("load wrote no $4015")?.0;
                step(n, 0, window + 1 - (n.frame_count - first))?;
                let frames = n.apu_writes[apu_from..]
                    .iter()
                    .filter(|w| w.0 >= first && w.0 < first + window)
                    .map(|&(f, a, v)| (f - first, a, v))
                    .collect();
                return Ok(SongRun {
                    frames,
                    timed: n.apu_timed.clone(),
                    cpu_hi: (0x8000..=0xFFFFu16).map(|a| n.cpu_read(a)).collect(),
                    start,
                    end: n.cycles,
                    frame_count: window,
                });
            }
            _ => {}
        }
    }
    Err(format!("slot {} never loaded", slot + 1))
}

fn song_ram(n: &NesState) -> Vec<u8> {
    let mut p = vec![n.ram[PD_GENRE], n.ram[PD_TEMPO]];
    p.extend_from_slice(&n.ram[PD_LANES..PD_LANES + save::SONG_LANES]);
    p
}

/// Boot the Pulse Deck ROM with `sav`, load `slot` and record its playback.
pub fn song_playback(rom: &[u8], sav: &[u8], slot: usize, loops: u32) -> Result<SongRun, String> {
    crate::nes2::verify_sxrom_bytes("pulse_deck", rom)?;
    let mut n = boot(rom, Some(sav), true)?;
    step(&mut n, 0, 200)?;
    record_load(&mut n, slot, loops)
}

pub fn check_pulse_deck(root: &Path, shots: Option<&Path>) -> Result<(), String> {
    let shot = |n: &NesState, name: &str| -> Result<(), String> {
        match shots {
            Some(d) => super::write_png_rgb24(&d.join(name), &n.render_rgb24()),
            None => Ok(()),
        }
    };
    let rom = std::fs::read(root.join("build/pulse_deck_sxrom.nes")).map_err(|e| format!("pulse_deck_sxrom.nes: {e}"))?;
    // 1. Make a song: TRANCE, one step faster, a drop, and live model edits.
    let mut a = boot(&rom, None, true)?;
    step(&mut a, 0, 200)?;
    if nt_text(&a, NOTE_ROW, 22) != "SEL+L:SAVE  SEL+B:LOAD" {
        return Err("gallery controls hint missing on row 21".into());
    }
    for key in [0x01, 0x08, 0x80] {
        tap(&mut a, key)?;
        step(&mut a, 0, 20)?;
    }
    step(&mut a, 0, 2400)?;
    if a.ram[0x252] == 0 {
        return Err("no live model edit before the save".into());
    }
    chord(&mut a, SAVE_CHORD)?;
    wait_for(&mut a, 4000, "the song save", |n| n.ram[PD_SV_REQ] == 0 && n.ram[PD_SV_NOTE] == 3)?;
    step(&mut a, 0, 4)?;
    let saved_note = nt_text(&a, NOTE_ROW, 13);
    shot(&a, "pulse-saved.png")?;
    let playing = song_ram(&a);
    let sav = a.prg_ram.clone();
    let payload = match save::read_slot(&sav, &PULSE_DECK, 0) {
        Slot::Valid { payload, seq: 1, .. } => payload,
        other => return Err(format!("slot 01 after save: {other:?}")),
    };
    if saved_note != "SAVED SONG 01" || payload != playing || a.ram[0x250] != 0 {
        return Err(format!("save did not freeze and store the playing song ({saved_note})"));
    }
    step(&mut a, 0, 30)?;
    if !ram_disabled(&a) {
        return Err("PRG-RAM stayed enabled while Pulse Deck was idle".into());
    }
    // 2. Reload in the same session: the reference stream.
    pulse_resets(&rom, &sav, &payload)?;
    let here = record_load(&mut a, 0, 2)?;
    // 3. Power cycle: a fresh console with only the battery image.
    let mut b = boot(&rom, Some(&sav), true)?;
    step(&mut b, 0, 200)?;
    let cold = record_load(&mut b, 0, 2)?;
    for seed in [0, 42, 0xdeadbeef] {
        let mut dirty = NesState::from_bytes(&rom, RunConfig {
            power_seed: Some(seed), sram_in: Some(sav.clone()), record_apu: true,
            ..Default::default()
        })?;
        step(&mut dirty, 0, 200)?;
        let loaded = record_load(&mut dirty, 0, 2)?;
        if loaded.frames != cold.frames || song_ram(&dirty) != payload {
            return Err(format!("Pulse Deck: different song after boot with seed {seed}"));
        }
    }
    shot(&b, "pulse-loaded.png")?;
    if song_ram(&b) != payload || nt_text(&b, NOTE_ROW, 14) != "LOADED SONG 01" {
        return Err("cold load restored a different pattern or note".into());
    }
    if cold.frames != here.frames || cold.frames.is_empty() {
        return Err(format!(
            "APU stream after a power cycle differs ({} vs {} writes)",
            cold.frames.len(),
            here.frames.len()
        ));
    }
    // 4. The exported WAV comes from that same stream.
    let dir = crate::run_directory::RunDirectory::create(&std::env::temp_dir())?;
    let rom_path = dir.0.join("pulse_deck_sxrom.nes");
    std::fs::write(&rom_path, &rom).map_err(|e| e.to_string())?;
    let opts = save::ExportOptions { cart: None, rom: Some(rom_path), tokenizer: None, loops: 2 };
    let m = save::export(&sav, &dir.0.join("out"), &opts)?;
    let s = &m["slots"][0];
    let wav = std::fs::read(dir.0.join("out").join(s["wav"].as_str().ok_or("no WAV exported")?)).map_err(|e| e.to_string())?;
    let (rate, samples) = crate::apu::read_wav(&wav)?;
    if s["apu_stream_sha256"] != here.stream_digest() || rate != 44_100 || wav[34] != 16 || samples.len() < 44_100 {
        return Err("exported WAV was not rendered from the reloaded APU stream".into());
    }
    if save::import(&dir.0.join("out"), Some(&sav))? != sav {
        return Err("import of the exported song changed the .sav".into());
    }
    // 5. Negative controls: a flipped payload bit and an uncommitted write are refused.
    for (what, offset, mask) in [("CRC", save::HEADER + 5, 0x01u8), ("commit", 0, 0xFF)] {
        let mut bad = sav.clone();
        bad[PULSE_DECK.offset(0) + offset] ^= mask;
        let mut c = boot(&rom, Some(&bad), false)?;
        step(&mut c, 0, 200)?;
        let before = song_ram(&c);
        chord(&mut c, LOAD_CHORD)?;
        wait_for(&mut c, 4000, "the damaged load", |n| n.ram[PD_SV_REQ] == 0 && matches!(n.ram[PD_SV_NOTE], 4..=6))?;
        let bar = c.ram[0xB4];
        step(&mut c, 0, 240)?;
        if offset == 0 {
            shot(&c, "pulse-damaged.png")?;
        }
        if c.ram[PD_SV_NOTE] != 5 || nt_text(&c, NOTE_ROW, 15) != "DAMAGED SONG 01" || song_ram(&c) != before || c.ram[0xB4] == bar {
            return Err(format!("{what}-damaged slot was not refused with the groove still running (note {}, text {:?}, same {}, bar {} -> {})", c.ram[PD_SV_NOTE], nt_text(&c, NOTE_ROW, 15), song_ram(&c) == before, bar, c.ram[0xB4]));
        }
    }
    let mut empty = boot(&rom, None, false)?;
    step(&mut empty, 0, 200)?;
    chord(&mut empty, LOAD_CHORD)?;
    wait_for(&mut empty, 4000, "the empty load", |n| n.ram[PD_SV_REQ] == 0 && n.ram[PD_SV_NOTE] == 6)?;
    step(&mut empty, 0, 4)?;
    if nt_text(&empty, NOTE_ROW, 14) != "NO SAVED SONGS" {
        return Err("empty gallery not reported".into());
    }
    println!(
        "save check pulse-deck: SAVED SONG 01 ({} bytes, CRC {}), power-cycled load matched {} APU writes over {} frames (stream {}), WAV {}, CRC and commit damage refused, empty gallery reported",
        payload.len(),
        s["crc16"].as_str().unwrap_or(""),
        cold.frames.len(),
        cold.frame_count,
        here.stream_digest(),
        s["wav_sha256"].as_str().unwrap_or("")
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Imagine
// ---------------------------------------------------------------------------

const IM_NOTE: usize = 0x343; // row 26, column 3

/// The 128x128 picture area at nametable column 8, row 8.
fn picture_crop(n: &NesState) -> Vec<u8> {
    let full = n.render_rgb24();
    let mut out = Vec::with_capacity(save::PICTURE_PX * save::PICTURE_PX * 3);
    for y in 64..64 + save::PICTURE_PX {
        out.extend_from_slice(&full[(y * 256 + 64) * 3..(y * 256 + 64 + save::PICTURE_PX) * 3]);
    }
    out
}

/// The visible note: row 26 in the editor, eight sprites under the picture otherwise.
fn note(n: &NesState) -> String {
    let text = if n.ram[0x10] == 0 {
        nt_text(n, IM_NOTE, 11)
    } else {
        (0..8).map(|i| char::from(n.ram[0x2D1 + 4 * i])).collect()
    };
    text.trim_end().to_string()
}

fn wait_note(n: &mut NesState, text: &str) -> Result<(), String> {
    let t = text.to_string();
    wait_for(n, 600, text, move |n| note(n) == t)
}

fn exported_png(dir: &Path, slot: usize) -> Result<Vec<u8>, String> {
    let png = std::fs::read(dir.join(format!("slot-{:02}.png", slot + 1))).map_err(|e| e.to_string())?;
    Ok(save::png_decode(&png)?.2)
}

fn export_to(sav: &[u8], dir: &Path) -> Result<serde_json::Value, String> {
    save::export(sav, dir, &save::ExportOptions { cart: Some(IMAGINE), rom: None, tokenizer: None, loops: 1 })
}

pub fn check_imagine(root: &Path, shots: Option<&Path>) -> Result<(), String> {
    let shot = |n: &NesState, name: &str| -> Result<(), String> {
        match shots {
            Some(d) => super::write_png_rgb24(&d.join(name), &n.render_rgb24()),
            None => Ok(()),
        }
    };
    let rom = std::fs::read(root.join("build/imagine_sxrom.nes")).map_err(|e| format!("imagine_sxrom.nes: {e}"))?;
    let work = crate::run_directory::RunDirectory::create(&std::env::temp_dir())?;
    // 1. Draw CAT, save it, remix it and save the remix.
    let mut a = boot(&rom, None, false)?;
    step(&mut a, 0, 40)?;
    type_text(&mut a, "CAT")?;
    tap(&mut a, 0x10)?;
    wait(&mut a)?;
    let cat = picture_crop(&a);
    tap(&mut a, 0x20)?;
    wait_note(&mut a, "SAVED 01")?;
    shot(&a, "imagine-saved.png")?;
    tap(&mut a, 0x80)?;
    wait(&mut a)?;
    let remix = picture_crop(&a);
    if remix == cat {
        return Err("remix did not change the picture".into());
    }
    let before_cut = a.snapshot()?;
    interrupt_second_save(&mut a, &IMAGINE, 0x20)?;
    tap(&mut a, 0x10)?;
    wait(&mut a)?;
    wait_note(&mut a, "SLOT 01")?;
    if picture_crop(&a) != cat { return Err("Imagine lost CAT after interrupted remix save".into()); }
    println!("Imagine: reset during save recovered CAT from slot 01");
    a.restore(&before_cut)?;
    tap(&mut a, 0x20)?;
    wait_note(&mut a, "SAVED 02")?;
    step(&mut a, 0, 3)?;
    if !ram_disabled(&a) {
        return Err("PRG-RAM stayed enabled while a picture was on screen".into());
    }
    let sav = a.prg_ram.clone();
    if save::newest(&sav, &IMAGINE) != Some((1, 2)) {
        return Err("host and cartridge disagree on the newest picture".into());
    }
    // 2. The exported PNGs are the pictures the cartridge displayed.
    let out = work.0.join("export");
    export_to(&sav, &out)?;
    if exported_png(&out, 0)? != cat || exported_png(&out, 1)? != remix {
        return Err("exported PNG differs from the picture the cartridge drew".into());
    }
    if save::import(&out, Some(&sav))? != sav {
        return Err("import of the exported pictures changed the .sav".into());
    }
    // 3. Power cycle: START on an empty description opens the newest picture,
    //    LEFT steps back, and START repeats the restored caption and style.
    let mut b = boot(&rom, Some(&sav), false)?;
    step(&mut b, 0, 40)?;
    tap(&mut b, 0x10)?;
    wait(&mut b)?;
    wait_note(&mut b, "SLOT 02")?;
    for seed in [0, 42, 0xdeadbeef] {
        let mut dirty = NesState::from_bytes(&rom, RunConfig {
            power_seed: Some(seed), sram_in: Some(sav.clone()), ..Default::default()
        })?;
        step(&mut dirty, 0, 40)?;
        tap(&mut dirty, 0x10)?;
        wait(&mut dirty)?;
        wait_note(&mut dirty, "SLOT 02")?;
        if picture_crop(&dirty) != remix {
            return Err(format!("Imagine: different picture after boot with seed {seed}"));
        }
    }
    shot(&b, "imagine-gallery.png")?;
    if picture_crop(&b) != remix {
        return Err("cold gallery picture 02 differs from its PNG".into());
    }
    tap(&mut b, 0x02)?;
    wait_note(&mut b, "SLOT 01")?;
    if picture_crop(&b) != cat || b.ram[0x10] != 2 {
        return Err("cold gallery picture 01 differs from its PNG".into());
    }
    tap(&mut b, 0x10)?;
    wait(&mut b)?;
    if picture_crop(&b) != cat {
        return Err("restored caption and style did not redraw the same CAT".into());
    }
    // A freshly drawn picture has no slot: RIGHT starts from the newest one.
    tap(&mut b, 0x01)?;
    wait_note(&mut b, "SLOT 02")?;
    if picture_crop(&b) != remix {
        return Err("browsing from a fresh picture did not open the newest slot".into());
    }
    // 4. Negative control: one flipped pixel byte in slot 02.
    let mut bad = sav.clone();
    bad[IMAGINE.offset(1) + save::HEADER + 100] ^= 0x40;
    let m = export_to(&bad, &work.0.join("damaged"))?;
    if m["slots"][1]["status"] != "damaged" || m["slots"][0]["status"] != "valid" {
        return Err("export did not report the damaged slot".into());
    }
    let mut c = boot(&rom, Some(&bad), false)?;
    step(&mut c, 0, 40)?;
    tap(&mut c, 0x10)?;
    wait(&mut c)?;
    wait_note(&mut c, "SLOT 01")?;
    tap(&mut c, 0x01)?;
    wait_note(&mut c, "BAD 02")?;
    shot(&c, "imagine-damaged.png")?;
    step(&mut c, 0, 10)?;
    if picture_crop(&c) != cat || c.ram[0x10] != 2 {
        return Err("damaged slot changed the picture on screen".into());
    }
    let mut empty = boot(&rom, None, false)?;
    step(&mut empty, 0, 40)?;
    tap(&mut empty, 0x10)?;
    wait_note(&mut empty, "NO PICTURES")?;
    shot(&empty, "imagine-empty.png")?;
    if empty.ram[0x10] != 0 {
        return Err("empty gallery left the editor".into());
    }
    // A story page saves the editable drawing. A restored slot should never
    // intercept the player's directional input as a story choice.
    let mut story = boot(&rom, None, false)?;
    step(&mut story, 0, 40)?;
    tap(&mut story, 64)?;
    tap(&mut story, 16)?;
    wait(&mut story)?;
    tap(&mut story, 4)?;
    wait(&mut story)?;
    let moon = picture_crop(&story);
    tap(&mut story, 32)?;
    wait_note(&mut story, "SAVED 01")?;
    let mut restored = boot(&rom, Some(&story.prg_ram), false)?;
    step(&mut restored, 0, 40)?;
    tap(&mut restored, 16)?;
    wait(&mut restored)?;
    wait_note(&mut restored, "SLOT 01")?;
    tap(&mut restored, 4)?;
    if restored.ram[0x10] != 2 || picture_crop(&restored) != moon {
        return Err("saved moon scene changed on Down".into());
    }
    tap(&mut restored, 64)?;
    step(&mut restored, 0, 10)?;
    if !restored.nametable[0x103..].starts_with(b"GOLD MOON OVER BLUE CAT ") {
        return Err("restored story page lost its editable caption".into());
    }
    // Continue from the fork. A hybrid is a normal picture after a load,
    // even when opened directly from the bonus screen in the same session.
    for button in [4, 4, 8, 4] {
        tap(&mut story, button)?;
        wait(&mut story)?;
    }
    let fins = picture_crop(&story);
    tap(&mut story, 32)?;
    wait_note(&mut story, "SAVED 02")?;
    tap(&mut story, 8)?;
    wait(&mut story)?;
    if picture_crop(&story) == fins {
        return Err("swap after save had no effect".into());
    }
    tap(&mut story, 1)?;
    wait_note(&mut story, "SLOT 02")?;
    tap(&mut story, 8)?;
    if story.ram[0x10] != 2 || picture_crop(&story) != fins {
        return Err("gallery inherited bonus controls".into());
    }
    let mut loaded = boot(&rom, Some(&story.prg_ram), false)?;
    step(&mut loaded, 0, 40)?;
    tap(&mut loaded, 16)?;
    wait_note(&mut loaded, "SLOT 02")?;
    if picture_crop(&loaded) != fins {
        return Err("hybrid lost on power cycle".into());
    }
    tap(&mut loaded, 64)?;
    step(&mut loaded, 0, 10)?;
    if !loaded.nametable[0x103..].starts_with(b"CAT WITH TWO FISH TAILS ") {
        return Err("saved hybrid lost its caption".into());
    }
    let cycles = a.cycles / CYCLES_PER_FRAME;
    println!(
        "save check imagine: CAT and its remix saved to slots 01 and 02, exported PNGs equal both displayed pictures pixel for pixel, a power-cycled console redrew both, repeated CAT and browsed back to the newest, a damaged slot 02 was refused (BAD 02) with CAT kept on screen, empty gallery reported ({cycles} frames in the first session)"
    );
    Ok(())
}

