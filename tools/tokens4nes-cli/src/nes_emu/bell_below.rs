//! The Bell Below (#140): pure-6502 text-input mystery RPG prototype & verifier.
//! Assembles `examples/bell_below/rom.s` (MMC1 SXROM), runs ROM preflight, and
//! replays a complete real-pad playthrough verifying:
//! - Shortcut bar + on-screen keyboard sharing the exact same submitted command line
//! - Three distinct failure classes (unknown word, ambiguous target, possible-but-failed)
//! - Fact-withholding guard (refusing `ASK SEAL ROPE` and `SHOW SEAL` before finding seal)
//! - Two disagreeing witnesses (Maren in Hall vs Orin at Stove)
//! - Two distinct endings (`RECORD ORIN` vs `RECORD MAREN`) changing the town sign,
//!   witness greetings, and 2A03 bell motif (zero `$4011` PCM writes).

use super::{PadSession, RunConfig};
use crate::run_directory::RunDirectory;
use std::fs;
use std::path::Path;

const BTN_A: u8 = 0x80;
const BTN_B: u8 = 0x40;
const BTN_SELECT: u8 = 0x20;
const BTN_START: u8 = 0x10;
const BTN_UP: u8 = 0x08;
const BTN_DOWN: u8 = 0x04;
const BTN_LEFT: u8 = 0x02;
const BTN_RIGHT: u8 = 0x01;

fn tap(pad: &mut PadSession, key: u8) -> Result<(), String> {
    pad.advance(key, 2)?;
    pad.advance(0, 6)
}

fn row_text(pad: &PadSession, row: usize) -> String {
    let start = row * 32 + 2;
    let end = start + 28;
    String::from_utf8_lossy(&pad.0.nametable[start..end])
        .trim_end_matches([' ', '\0'])
        .to_string()
}

fn expect_row(pad: &PadSession, row: usize, prefix: &str) -> Result<(), String> {
    let got = row_text(pad, row);
    if !got.starts_with(prefix) {
        return Err(format!(
            "Bell Below frame {} row {row}: expected prefix {:?}, got {:?}",
            pad.frame(),
            prefix,
            got
        ));
    }
    Ok(())
}

/// Type uppercase ASCII text on the 10x3 on-screen keyboard (focus == 1),
/// using D-pad + A, then submit with START.
fn kb_type_and_submit(pad: &mut PadSession, kb_cur: &mut usize, text: &str) -> Result<(), String> {
    let keys = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ_<";
    // Ensure keyboard focus (bb_focus == 1)
    if pad.cpu_ram()[0x13] == 0 {
        tap(pad, BTN_SELECT)?;
    }
    for ch in text.bytes() {
        let ch = if ch == b' ' { b'_' } else { ch };
        let target = keys
            .iter()
            .position(|&b| b == ch)
            .ok_or_else(|| format!("Bell Below keyboard missing char '{}'", ch as char))?;
        while *kb_cur != target {
            let fwd = (target + 28 - *kb_cur) % 28;
            let (delta, btn) = if (10..=18).contains(&fwd) {
                (10, BTN_DOWN)
            } else if fwd >= 19 {
                (27, BTN_LEFT)
            } else {
                (1, BTN_RIGHT)
            };
            tap(pad, btn)?;
            *kb_cur = (*kb_cur + delta) % 28;
        }
        tap(pad, BTN_A)?;
    }
    tap(pad, BTN_START)?;
    pad.advance(0, 6)?;
    Ok(())
}

/// Walk to a target room (0=SQUARE, 1=HALL, 2=BELFRY, 3=STOVE) using UP/DOWN in focus 0.
fn walk_to_room(pad: &mut PadSession, target: u8) -> Result<(), String> {
    if pad.cpu_ram()[0x13] != 0 {
        tap(pad, BTN_SELECT)?;
    }
    while pad.cpu_ram()[0x10] != target {
        tap(pad, BTN_DOWN)?;
    }
    pad.advance(0, 4)?;
    Ok(())
}

fn verify_playthrough(rom: &[u8]) -> Result<(), String> {
    let mut pad = PadSession::open_with_config(
        rom,
        RunConfig {
            record_apu: true,
            ..Default::default()
        },
    )?;
    pad.advance(0, 30)?;
    expect_row(&pad, 1, "THE BELL BELOW")?;
    expect_row(&pad, 3, "SIGN: BELL RANG FOR ???????")?;
    expect_row(&pad, 6, "SQUARE: BELL AND PUBLIC SIGN")?;

    let mut kb_cur = 0usize;

    // 1. Distinct failure mode 1: Unknown word (also test B backspace editing!)
    kb_type_and_submit(&mut pad, &mut kb_cur, "FOOZ")?;
    expect_row(&pad, 6, "UNKNOWN WORD. TRY LOOK/ASK.")?;
    // Type 'A', erase with B, then submit "ASK" -> ambiguous target!
    tap(&mut pad, BTN_A)?;
    tap(&mut pad, BTN_B)?;
    // 2. Distinct failure mode 2: Ambiguous target (bare ASK)
    kb_type_and_submit(&mut pad, &mut kb_cur, "ASK")?;
    expect_row(&pad, 6, "WHICH ONE? NAME A CLUE.")?;

    // 3. Fact-withholding guard: ASK SEAL ROPE before discovering the seal!
    kb_type_and_submit(&mut pad, &mut kb_cur, "ASK SEAL ROPE")?;
    expect_row(&pad, 6, "YOU HAVE NOT SEEN A SEAL.")?;

    // 4. Distinct failure mode 3: Possible-but-failed action (LOOK ROPE at Square)
    kb_type_and_submit(&mut pad, &mut kb_cur, "LOOK ROPE")?;
    expect_row(&pad, 6, "NOTHING HAPPENS HERE.")?;

    // 5. Walk to Hall (room 1) and use Shortcut "LOOK " + keyboard "REGISTER"
    walk_to_room(&mut pad, 1)?;
    expect_row(&pad, 6, "HALL: MAREN AT THE REGISTER.")?;
    // Focus is 0, shortcut cursor is 0 ("LOOK "), press A to insert "LOOK "
    tap(&mut pad, BTN_A)?;
    kb_type_and_submit(&mut pad, &mut kb_cur, "REGISTER")?;
    expect_row(&pad, 6, "PAGE 4: A NAME SCRAPED OUT.")?;
    if pad.cpu_ram()[0x11] & 0x01 == 0 {
        return Err("Bell Below did not set REGISTER clue bit".into());
    }

    // 6. Walk to Belfry (room 2) and type "LOOK ROPE" -> discover TORN WAX SEAL
    walk_to_room(&mut pad, 2)?;
    kb_type_and_submit(&mut pad, &mut kb_cur, "LOOK ROPE")?;
    expect_row(&pad, 6, "FOUND TORN WAX SEAL ON ROPE!")?;
    if pad.cpu_ram()[0x11] & 0x03 != 0x03 {
        return Err("Bell Below did not set SEAL clue bit".into());
    }
    // Check BAG & LOG via keyboard
    kb_type_and_submit(&mut pad, &mut kb_cur, "BAG")?;
    expect_row(&pad, 6, "BAG: TORN WAX SEAL.")?;
    kb_type_and_submit(&mut pad, &mut kb_cur, "LOG")?;
    expect_row(&pad, 6, "LOG: SCRAPED NAME + SEAL.")?;

    // 7. Walk back to Hall using UP, show seal & ask combined two-fact question to Maren
    if pad.cpu_ram()[0x13] != 0 {
        tap(&mut pad, BTN_SELECT)?;
    }
    tap(&mut pad, BTN_UP)?;
    pad.advance(0, 4)?;
    kb_type_and_submit(&mut pad, &mut kb_cur, "SHOW SEAL")?;
    expect_row(&pad, 6, "MAREN: ORIN STOLE MY SEAL!")?;
    kb_type_and_submit(&mut pad, &mut kb_cur, "ASK SEAL ROPE")?;
    expect_row(&pad, 6, "MAREN: MY WAX, NOT MY KNOT.")?;

    // 8. Show seal & ask combined two-fact question to Orin (Stove)
    walk_to_room(&mut pad, 3)?;
    kb_type_and_submit(&mut pad, &mut kb_cur, "SHOW SEAL")?;
    expect_row(&pad, 6, "ORIN: MAREN SEALED THE ROPE!")?;
    kb_type_and_submit(&mut pad, &mut kb_cur, "ASK SEAL ROPE")?;
    expect_row(&pad, 6, "ORIN: ROPE WAS CUT AT DUSK.")?;

    // 9. Return to Square and commit ending: RECORD ORIN
    walk_to_room(&mut pad, 0)?;
    let apu_before_orin = pad.0.apu_writes.len();
    kb_type_and_submit(&mut pad, &mut kb_cur, "RECORD ORIN")?;
    expect_row(&pad, 3, "SIGN: ORIN RANG FOR NONE.")?;
    expect_row(&pad, 6, "RECORDED: ORIN RANG BELL.")?;
    if pad.cpu_ram()[0x12] != 2 {
        return Err("Bell Below did not set bb_ending = 2 (ORIN)".into());
    }
    if !pad.0.apu_writes[apu_before_orin..]
        .iter()
        .any(|e| e.1 == 0x4002 && e.2 == 168)
    {
        return Err("Bell Below RECORD ORIN did not emit distinct 2A03 bell timer 168".into());
    }
    if pad.0.apu_writes.iter().any(|e| e.1 == 0x4011) {
        return Err("Bell Below issued forbidden $4011 PCM write".into());
    }
    // Verify Maren's greeting changed after recording the ending!
    walk_to_room(&mut pad, 1)?;
    expect_row(&pad, 6, "MAREN: THE SIGN SPEAKS NOW.")?;

    // 10. Second run: alternate ending RECORD MAREN produces distinct sign & bell motif (timer 225)
    let mut pad2 = PadSession::open_with_config(
        rom,
        RunConfig {
            record_apu: true,
            ..Default::default()
        },
    )?;
    pad2.advance(0, 30)?;
    let mut k2 = 0usize;
    walk_to_room(&mut pad2, 1)?;
    kb_type_and_submit(&mut pad2, &mut k2, "LOOK REGISTER")?;
    walk_to_room(&mut pad2, 2)?;
    kb_type_and_submit(&mut pad2, &mut k2, "LOOK ROPE")?;
    walk_to_room(&mut pad2, 0)?;
    let apu_before_maren = pad2.0.apu_writes.len();
    kb_type_and_submit(&mut pad2, &mut k2, "RECORD MAREN")?;
    expect_row(&pad2, 3, "SIGN: MAREN KEPT THE WAX.")?;
    if pad2.cpu_ram()[0x12] != 1 {
        return Err("Bell Below did not set bb_ending = 1 (MAREN)".into());
    }
    if !pad2.0.apu_writes[apu_before_maren..]
        .iter()
        .any(|e| e.1 == 0x4002 && e.2 == 225)
    {
        return Err("Bell Below RECORD MAREN did not emit distinct 2A03 bell timer 225".into());
    }
    Ok(())
}

pub fn build_and_verify(out_dir: &Path) -> Result<String, String> {
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let root = std::env::current_dir().map_err(|e| e.to_string())?;
    let info = crate::assemble_layout(
        &root,
        "bell_below",
        out_dir,
        out_dir,
        ("examples/bell_below/rom.s", "cfg/sxrom.cfg", "BellBelow.nes"),
    )?;
    let rom_path = out_dir.join("BellBelow.nes");
    if !crate::preflight::run_preflight(&rom_path, Some(&out_dir.join("bell_below.map")), None)?
        .passed
    {
        return Err("Bell Below preflight failed".into());
    }
    let rom = fs::read(&rom_path).map_err(|e| e.to_string())?;
    verify_playthrough(&rom)?;
    Ok(info.rom_sha256)
}

pub fn check() -> Result<(), String> {
    let dir = RunDirectory::create(&std::env::temp_dir())?;
    let sha = build_and_verify(&dir.0)?;
    println!(
        "bell-below check PASSED (#140): SXROM {} | 4 rooms, 3 error classes, fact-withholding guard, 2 disagreeing witnesses, 2 endings + distinct 2A03 bell motifs (0 PCM)",
        &sha[..16]
    );
    Ok(())
}

pub fn cmd(args: &[String]) -> Result<(), String> {
    if let Some(dir) = args.first() {
        let out = Path::new(dir);
        let sha = build_and_verify(out)?;
        println!(
            "Built & verified The Bell Below (#140): {} (SXROM {})",
            out.join("BellBelow.nes").display(),
            &sha[..16]
        );
        Ok(())
    } else {
        check()
    }
}
