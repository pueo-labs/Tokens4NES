use super::{NesState, RunConfig, write_png_rgb24};
use crate::{
    imagine::bounded_file,
    nes2::sha256_hex,
    run_directory::{RunDirectory, publish},
    voice_model,
};
use serde_json::{Value, json};
use std::{fs, path::Path};

fn step(n: &mut NesState, pad: u8) -> Result<(), String> {
    let f = n.frame_count;
    n.pad_state = pad;
    while n.frame_count == f && !n.done {
        n.step_cpu();
    }
    if n.done {
        return Err(n
            .fail_msg
            .clone()
            .unwrap_or_else(|| "Voice Booth stopped".into()));
    }
    Ok(())
}
/// Hold a pad state until the game has read the controller. The booth waits for
/// VBlank by polling PPUSTATUS, so a read that races the flag skips a VBlank and
/// leaves a frame without a $4016 read (a lag frame), on hardware and in MesenCE;
/// a press or release only on that frame would be lost.
fn hold(n: &mut NesState, pad: u8) -> Result<(), String> {
    for _ in 0..4 {
        let polls = n.pad_polls;
        step(n, pad)?;
        if n.pad_polls > polls {
            return Ok(());
        }
    }
    Err("Voice Booth stopped reading the controller".into())
}
fn tap(n: &mut NesState, button: u8) -> Result<(), String> {
    hold(n, button)?;
    hold(n, 0)
}
pub(crate) fn pose(name: &str) -> u8 {
    match name {
        "_" => 0,
        "B" | "M" | "P" => 1,
        "F" | "V" => 2,
        "AA" | "AE" | "AH" | "AW" | "AY" | "EH" | "EY" => 3,
        "AO" | "OW" | "OY" | "UH" | "UW" | "W" => 4,
        _ => 5,
    }
}
fn assert_mouth(n: &NesState, expected: u8) -> Result<(), String> {
    let first = 0xc5 + 2 * expected;
    if n.nametable[0x14f..0x151] != [first, first + 1] {
        return Err("visible mouth differs from phone".into());
    }
    Ok(())
}
fn replay(
    rom: &[u8],
    model: &[u8],
    text: &str,
    preset: usize,
    out: Option<&Path>,
    wrong: bool,
) -> Result<Value, String> {
    let mut n = NesState::from_bytes(
        rom,
        RunConfig {
            record_apu: true,
            ..RunConfig::default()
        },
    )?;
    for _ in 0..40 {
        step(&mut n, 0)?;
    }
    if preset < 3 {
        for _ in 0..preset {
            tap(&mut n, 32)?;
        }
    } else {
        // Start from the cold-boot draft and enter a genuinely new line.
        for _ in 0..9 {
            tap(&mut n, 64)?;
        }
        tap(&mut n, 16)?;
        if n.ram[0x13] != 0 {
            return Err("empty line started speaking".into());
        }
        let keys = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ .?!-'";
        let mut cursor = 0usize;
        for ch in text.bytes() {
            let target = keys
                .iter()
                .position(|&b| b == ch)
                .ok_or("key unavailable")?;
            while cursor != target {
                let distance = (target + 32 - cursor) % 32;
                let (mask, delta) = match distance {
                    8..=23 => (4, 8),
                    24..=28 => (8, 24),
                    29..=31 => (2, 31),
                    _ => (1, 1),
                };
                tap(&mut n, mask)?;
                cursor = (cursor + delta) % 32;
            }
            tap(&mut n, 128)?;
        }
        if text.len() == 24 {
            tap(&mut n, 128)?;
        }
    }
    if n.nametable[0x1e3..0x1e3 + text.len()] != *text.as_bytes() {
        return Err(format!("missing draft {text}"));
    }
    let names: Vec<_> = voice_model::PHONES.split_whitespace().collect();
    let mut expected: Vec<_> = text
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_lowercase())
        .flat_map(|w| voice_model::pronounce(model, w.as_bytes()))
        .collect();
    if wrong {
        expected[0] ^= 1;
    }
    let mut spoken = Vec::new();
    let mut timeline = Vec::new();
    let start = n.frame_count;
    for f in 0..400 {
        step(&mut n, if f == 0 { 16 } else { 0 })?;
        if n.ram[0x19] as usize > spoken.len() {
            let phone = n.ram[0x17];
            if Some(&phone) != expected.get(spoken.len()) {
                return Err("native phone differs from model".into());
            }
            let name = names[phone as usize];
            let shape = pose(name);
            assert_mouth(&n, shape)?;
            let gate = n
                .apu_writes
                .iter()
                .rev()
                .find(|(_, r, _)| *r == 0x4015)
                .ok_or("missing APU gate")?;
            if ![3, 8].contains(&gate.2) || gate.0 + 1 < n.frame_count {
                return Err("audio and mouth onsets diverged".into());
            }
            spoken.push(phone);
            timeline
                .push(json!({"frame":n.frame_count-start,"phone":name,"mouth":shape,"apu":gate.2}));
            if let Some(dir) = out {
                let file = dir.join(format!("mouth-{shape}.png"));
                if !file.exists() {
                    write_png_rgb24(&file, &n.render_rgb24())?;
                }
            }
        }
        if f > 1 && n.ram[0x13] == 0 {
            break;
        }
    }
    if spoken != expected || n.ram[0x13] != 0 {
        return Err("speech did not finish".into());
    }
    assert_mouth(&n, 0)?;
    if n.apu_writes
        .iter()
        .rev()
        .find(|(_, r, _)| *r == 0x4015)
        .map(|w| w.2)
        != Some(0)
    {
        return Err("audio did not stop".into());
    }
    let frames = n.frame_count - start;
    let mut trace = Vec::new();
    for &(f, addr, v) in n.apu_writes.iter().filter(|(f, _, _)| *f >= start) {
        trace.extend((f - start).to_le_bytes());
        trace.extend(addr.to_le_bytes());
        trace.push(v);
    }
    if let Some(dir) = out.filter(|_| preset == 0) {
        write_png_rgb24(&dir.join("booth.png"), &n.render_rgb24())?;
    }
    tap(&mut n, 16)?;
    tap(&mut n, 64)?;
    if n.ram[0x13] != 0 || n.nametable[0x1e3..0x1e3 + text.len()] != *text.as_bytes() {
        return Err("cancel lost speech draft".into());
    }
    if n.apu_writes
        .iter()
        .rev()
        .find(|(_, r, _)| *r == 0x4015)
        .map(|e| e.2)
        != Some(0)
    {
        return Err("cancel left an audio channel active".into());
    }
    assert_mouth(&n, 0)?;
    Ok(json!({"text":text,"frames":frames,"apu_sha256":sha256_hex(&trace),"events":timeline}))
}
pub fn verify(root: &Path, dict: &Path, dest: Option<&Path>) -> Result<(), String> {
    let (model, _) = voice_model::train(dict)?;
    let rom = bounded_file(&root.join("build/voice_booth_sxrom.nes"), 524304)?;
    crate::nes2::verify_sxrom_bytes("voice-booth", &rom)?;
    if rom.get(16..16 + model.len()) != Some(model.as_slice()) {
        return Err("ROM does not contain selected voice model".into());
    }
    if let Some(dest) = dest {
        fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    }
    let staging = dest.map(RunDirectory::create).transpose()?;
    let mut cases = Vec::new();
    for (i, text) in [
        "MOON BEAM",
        "FIVE FISH",
        "QUIET NOW",
        "BAD",
        "ZXQ-FROST?",
        "ABCD EFGH IJKL MNOP QRST",
    ]
    .iter()
    .enumerate()
    {
        cases.push(replay(
            &rom,
            &model,
            text,
            i,
            staging.as_ref().map(|r| r.0.as_path()),
            false,
        )?);
    }
    if !replay(&rom, &model, "MOON BEAM", 0, None, true)
        .is_err_and(|e| e == "native phone differs from model")
    {
        return Err("wrong phone accepted".into());
    }
    if let (Some(dir), Some(dest)) = (staging.as_ref(), dest) {
        let files = fs::read_dir(&dir.0)
            .map_err(|e| e.to_string())?
            .map(|e| e.map(|x| (x.path(), dest.join(x.file_name()))))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        publish(
            &files
                .iter()
                .map(|(a, b)| (a.as_path(), b.as_path()))
                .collect::<Vec<_>>(),
            true,
            Some(dict),
        )?;
    }
    println!(
        "{}",
        json!({"schema":1,"model_sha256":sha256_hex(&model),"rom_sha256":sha256_hex(&rom),"cases":cases})
    );
    Ok(())
}
