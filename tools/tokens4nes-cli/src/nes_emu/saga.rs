//! Reproducible controller study for chat UI and arithmetic, separate from the
//! release kit and all model parity claims.
use super::PadSession;
use crate::run_directory::RunDirectory;
use std::fs;
use std::path::Path;
fn landscape(stage: &Path) -> Result<(), String> {
    let mut tiles = vec![];
    let mut map = vec![];
    for y in 0..6 {
        for x in 0..32 {
            let mut t = [0u8; 16];
            for dy in 0..8 {
                for dx in 0..8 {
                    let (i, j) = (x * 8 + dx, y * 8 + dy);
                    let mut c = 0;
                    let peaks: [(i32, i32); 8] = [
                        (0, 21),
                        (36, 9),
                        (61, 19),
                        (91, 26),
                        (157, 27),
                        (195, 12),
                        (219, 19),
                        (249, 6),
                    ];
                    for (k, (a, b)) in peaks.into_iter().enumerate() {
                        let d = i - a;
                        let h = b + d.abs() * 3 / 5 + (i * 23 / 4) % 2;
                        if j >= h {
                            c = if j - h < 3 && j < b + 7 {
                                3
                            } else if d < 0 || j - h < 2 {
                                2
                            } else {
                                1
                            };
                        }
                        if k == 0 && c == 0 && (i * 11 + j * 79) % 173 == 0 {
                            c = 2;
                        }
                    }
                    let moon = (i - 128) * (i - 128) + (j - 15) * (j - 15);
                    if moon < 58 {
                        c = 3;
                    }
                    let bank = 36 + (i / 12 % 5) - (i - 128).abs() / 15;
                    if j >= bank {
                        c = 1;
                    }
                    for (tx, ty) in [
                        (9, 13),
                        (20, 29),
                        (54, 23),
                        (75, 32),
                        (174, 27),
                        (201, 21),
                        (212, 30),
                        (231, 11),
                        (244, 25),
                    ] {
                        let h = j - ty;
                        if (0..32).contains(&h)
                            && (i - tx).abs() <= ((h % 7) * 2 + h / 2) / 4
                            && j < bank + 2
                        {
                            c = 0;
                        }
                    }
                    if j > 40 {
                        c = 0;
                    }
                    if c & 1 != 0 {
                        t[dy as usize] |= 128 >> dx
                    }
                    if c & 2 != 0 {
                        t[dy as usize + 8] |= 128 >> dx
                    }
                }
            }
            let k = tiles.iter().position(|a| a == &t).unwrap_or_else(|| {
                tiles.push(t);
                tiles.len() - 1
            });
            if k >= 128 {
                return Err("Saga scenery exceeds 128 background tiles".into());
            }
            map.push(128 + k as u8);
        }
    }
    let mut chr = tiles.concat();
    chr.resize(2048, 0);
    fs::write(stage.join("saga_sky.chr"), chr)
        .and_then(|_| fs::write(stage.join("saga_sky.map"), map))
        .map_err(|e| e.to_string())
}

fn line(pad: &PadSession, row: usize, expected: &str) -> Result<(), String> {
    let offset = row * 32 + 2;
    let actual = &pad.0.nametable[offset..offset + 28];
    if !actual.starts_with(expected.as_bytes())
        || actual[expected.len()..].iter().any(|&v| v != 0 && v != 32)
    {
        return Err(format!(
            "Saga frame {} row {row}: expected {expected:?}, got {:?}",
            pad.frame(),
            String::from_utf8_lossy(actual)
        ));
    }
    Ok(())
}

fn replay(rom: &[u8], gallery: &Path) -> Result<(), String> {
    let mut pad = PadSession::open(rom)?;
    let tap = |pad: &mut PadSession, key: u8| {
        pad.advance(key, 2)?;
        pad.advance(0, 8)
    };
    pad.advance(0, 48)?;
    let capture = |pad: &PadSession, name: &str| {
        fs::write(gallery.join(format!("{name}.png")), pad.screen()?).map_err(|e| e.to_string())
    };
    // Send a greeting, then load the next suggestion. Leave the follow-up
    // unsent while asking the other contact to double a number she lacks.
    for key in [16, 16, 128, 16] {
        tap(&mut pad, key)?;
    }
    line(&pad, 5, "SIX TIMES NINE_")?;
    capture(&pad, "question")?;
    tap(&mut pad, 16)?;
    line(&pad, 10, "I GET 54.")?;
    capture(&pad, "reply")?;
    tap(&mut pad, 128)?;
    tap(&mut pad, 32)?;
    line(&pad, 5, "_")?;
    tap(&mut pad, 16)?;
    tap(&mut pad, 16)?;
    line(&pad, 10, "HEY THERE. I'M MARA.")?;
    capture(&pad, "mara")?;
    tap(&mut pad, 128)?;
    let mut cursor = 0;
    type_line(&mut pad, &mut cursor, "DOUBLE THAT")?;
    tap(&mut pad, 16)?;
    line(&pad, 10, "WHAT SHOULD I DOUBLE?")?;
    tap(&mut pad, 32)?;
    line(&pad, 5, "DOUBLE THAT_")?;
    tap(&mut pad, 16)?;
    line(&pad, 10, "I GET 108.")?;
    capture(&pad, "follow-up")?;
    tap(&mut pad, 32)?;
    line(&pad, 10, "WHAT SHOULD I DOUBLE?")?;

    // Exercise the real keyboard, including column and row wrap. B restores
    // the sent line for editing. Clear it by hand before the next request.
    let mut pad = PadSession::open(rom)?;
    pad.advance(0, 48)?;
    let mut cursor = 0;
    for (prompt, answer) in [
        ("DOUBLE THAT", "WHAT SHOULD I DOUBLE?"),
        ("0X9", "I GET 0."),
        ("12+7", "I GET 19."),
        ("99+99", "I GET 198."),
        ("17X15", "I GET 255."),
        ("16X16", "THAT'S OVER MY 255 LIMIT."),
        ("8+", "I CAN'T ANSWER THAT YET."),
        ("HALF OF SEVEN", "I GET 3 R1."),
        ("10 MINUS 3", "I GET 7."),
        ("3 MINUS 10", "THAT'S BELOW ZERO."),
        ("DOUBLE THAT", "I GET 14."),
        ("6X9", "I GET 54."),
        ("DOUBLE THAT", "I GET 108."),
        ("TELL ME A CAT FACT", "A CAT'S WHISKERS HELP IT"),
        ("WHY?", "THEY PICK UP TINY SHIFTS"),
        ("HELLO", "HI! I'M NIB."),
        ("WHY?", "WHY WHAT? ASK A CAT FACT."),
    ] {
        type_line(&mut pad, &mut cursor, prompt)?;
        tap(&mut pad, 16)?;
        line(&pad, 5, prompt)?;
        line(&pad, 10, answer)?;
        tap(&mut pad, 64)?;
        line(&pad, 5, &format!("{prompt}_"))?;
        for _ in prompt.bytes() {
            tap(&mut pad, 64)?;
        }
        line(&pad, 5, "_")?;
    }
    type_line(&mut pad, &mut cursor, "ABCDEFGHIJKLMNOPQRSTUVWXYZ!")?;
    line(&pad, 5, "ABCDEFGHIJKLMNOPQRSTUVWXYZ_")?;

    // Private per-thread notes, explicit sharing and later-edit privacy (#137).
    let mut pad = PadSession::open(rom)?;
    pad.advance(0, 48)?;
    let mut c_nib = 0usize;
    let mut c_mara = 0usize;
    let send_and_clear = |pad: &mut PadSession, cur: &mut usize, prompt: &str, expect: &str| -> Result<(), String> {
        type_line(pad, cur, prompt)?;
        tap(pad, 16)?;
        line(pad, 10, expect)?;
        tap(pad, 64)?;
        for _ in prompt.bytes() {
            tap(pad, 64)?;
        }
        Ok(())
    };
    send_and_clear(&mut pad, &mut c_nib, "NOTE CAT IS MOSS", "NOTED PRIVATELY.")?;
    send_and_clear(&mut pad, &mut c_nib, "MY NOTE", "CAT IS MOSS")?;
    tap(&mut pad, 32)?; // Switch to Mara: Nib's private note must not leak!
    send_and_clear(&mut pad, &mut c_mara, "MY NOTE", "NO NOTE SAVED YET.")?;
    tap(&mut pad, 32)?; // Back to Nib: explicitly share snapshot with Mara.
    send_and_clear(&mut pad, &mut c_nib, "SHARE NOTE", "SHARED NOTE SNAPSHOT.")?;
    tap(&mut pad, 32)?; // Mara now sees the shared snapshot.
    send_and_clear(&mut pad, &mut c_mara, "MY NOTE", "CAT IS MOSS")?;
    tap(&mut pad, 32)?; // Nib updates his private note; Mara's snapshot must stay unchanged.
    send_and_clear(&mut pad, &mut c_nib, "NOTE CAT IS PIP", "NOTED PRIVATELY.")?;
    send_and_clear(&mut pad, &mut c_nib, "MY NOTE", "CAT IS PIP")?;
    tap(&mut pad, 32)?;
    send_and_clear(&mut pad, &mut c_mara, "MY NOTE", "CAT IS MOSS")?;

    // Per-contact Up/Down exchange scrollback without losing current turn (#137/#129).
    let mut pad = PadSession::open(rom)?;
    pad.advance(0, 48)?;
    let mut c_nib = 0usize;
    let mut c_mara = 0usize;
    type_line(&mut pad, &mut c_nib, "6X9")?;
    tap(&mut pad, 16)?; // Send 6X9 -> 54
    line(&pad, 5, "6X9")?;
    line(&pad, 10, "I GET 54.")?;
    tap(&mut pad, 128)?; // A loads DOUBLE THAT
    line(&pad, 5, "DOUBLE THAT_")?;
    tap(&mut pad, 16)?; // Send DOUBLE THAT -> 108
    line(&pad, 5, "DOUBLE THAT")?;
    line(&pad, 10, "I GET 108.")?;
    tap(&mut pad, 8)?; // Up scrolls back to prior exchange (6X9 -> 54)
    line(&pad, 5, "6X9")?;
    line(&pad, 10, "I GET 54.")?;
    tap(&mut pad, 4)?; // Down returns to current turn (DOUBLE THAT -> 108)
    line(&pad, 5, "DOUBLE THAT")?;
    line(&pad, 10, "I GET 108.")?;
    tap(&mut pad, 32)?; // Switch to Mara: her thread has no prior exchange yet
    type_line(&mut pad, &mut c_mara, "HELLO")?;
    tap(&mut pad, 16)?;
    line(&pad, 10, "HEY THERE. I'M MARA.")?;
    tap(&mut pad, 8)?; // Up on Mara must NOT leak Nib's 6X9 exchange
    line(&pad, 5, "HELLO")?;
    line(&pad, 10, "HEY THERE. I'M MARA.")?;
    tap(&mut pad, 32)?; // Back to Nib: current turn and Up scrollback still intact
    line(&pad, 5, "DOUBLE THAT")?;
    line(&pad, 10, "I GET 108.")?;
    tap(&mut pad, 8)?;
    line(&pad, 5, "6X9")?;
    line(&pad, 10, "I GET 54.")?;

    // Cancellable live checking turn with real step progress & B-to-stop (#137/#129).
    let mut pad = PadSession::open(rom)?;
    pad.advance(0, 48)?;
    let mut c_live = 0usize;
    type_line(&mut pad, &mut c_live, "CHECK 6X9")?;
    tap(&mut pad, 16)?; // Start -> enters STEP 1/4
    line(&pad, 5, "CHECK 6X9")?;
    line(&pad, 10, "STEP 1/4  B TO STOP")?;
    tap(&mut pad, 64)?; // Press B mid-turn -> cancels cleanly, draft kept!
    line(&pad, 5, "CHECK 6X9")?;
    line(&pad, 10, "STOPPED. DRAFT KEPT.")?;
    tap(&mut pad, 64)?; // Press B -> back to editor with intact draft!
    line(&pad, 5, "CHECK 6X9_")?;
    tap(&mut pad, 16)?; // Re-send CHECK 6X9 and let all 4 steps complete
    line(&pad, 10, "STEP 1/4  B TO STOP")?;
    pad.advance(0, 50)?;
    line(&pad, 5, "CHECK 6X9")?;
    line(&pad, 10, "CHECKED: DRAFT READY.")?;

    // Battery SRAM persistence across cold power-off/reboot + damaged-SRAM recovery (#137/#129).
    let mut pad1 = PadSession::open(rom)?;
    pad1.advance(0, 48)?;
    let mut c_nib = 0usize;
    let mut c_mara = 0usize;
    send_and_clear(&mut pad1, &mut c_nib, "NOTE CAT IS PIPER", "NOTED PRIVATELY.")?;
    send_and_clear(&mut pad1, &mut c_nib, "6X9", "I GET 54.")?;
    tap(&mut pad1, 32)?; // Switch to Mara
    send_and_clear(&mut pad1, &mut c_mara, "NOTE PIER 3", "NOTED PRIVATELY.")?;
    let battery = pad1.0.prg_ram.clone();
    if &battery[0..4] != b"SC01" {
        return Err("Saga Chat did not write SC01 battery save".into());
    }

    // Cold reboot with saved battery SRAM: both speakers' notes and Nib's 54 survive!
    let mut pad2 = PadSession::open_with_sram(rom, battery.clone())?;
    pad2.advance(0, 48)?;
    let mut c_nib2 = 0usize;
    let mut c_mara2 = 0usize;
    send_and_clear(&mut pad2, &mut c_nib2, "MY NOTE", "CAT IS PIPER")?;
    send_and_clear(&mut pad2, &mut c_nib2, "DOUBLE THAT", "I GET 108.")?;
    tap(&mut pad2, 32)?; // Switch to Mara: her private note survived intact
    send_and_clear(&mut pad2, &mut c_mara2, "MY NOTE", "PIER 3")?;

    // Negative control: 1 flipped bit in battery SRAM cleanly falls back to empty defaults.
    let mut bad_battery = battery;
    bad_battery[10] ^= 0x01;
    let mut pad3 = PadSession::open_with_sram(rom, bad_battery)?;
    pad3.advance(0, 48)?;
    let mut c_nib3 = 0usize;
    send_and_clear(&mut pad3, &mut c_nib3, "MY NOTE", "NO NOTE SAVED YET.")?;

    // Sourced card lookups (CARD NIB/MARA/CAT + unknown refusal) & direct CALC help (#129).
    send_and_clear(&mut pad3, &mut c_nib3, "CARD NIB", "NIB: GENERAL ASSISTANT.")?;
    send_and_clear(&mut pad3, &mut c_nib3, "CARD MARA", "MARA: HARBOR SCRIBE.")?;
    send_and_clear(&mut pad3, &mut c_nib3, "CARD CAT", "CAT: WHISKERS SENSE AIR")?;
    send_and_clear(&mut pad3, &mut c_nib3, "CARD MOON", "NO CARD FOR THAT TOPIC.")?;
    send_and_clear(&mut pad3, &mut c_nib3, "CALC", "USE A+B, AXB, A MINUS B,")?;

    // 2A03 audio verification: distinct Nib vs Mara formant motifs, NTSC A440=253, 0 PCM writes.
    let mut apad = PadSession::open_with_config(
        rom,
        super::RunConfig {
            record_apu: true,
            ..Default::default()
        },
    )?;
    apad.advance(0, 48)?;
    tap(&mut apad, 16)?; // Load HELLO
    let before_nib = apad.0.apu_writes.len();
    tap(&mut apad, 16)?; // Send HELLO -> Nib formant voice motif
    apad.advance(0, 12)?;
    let nib_audio: Vec<(u16, u8)> = apad.0.apu_writes[before_nib..]
        .iter()
        .map(|&(_, a, v)| (a, v))
        .collect();
    tap(&mut apad, 128)?; // New message
    tap(&mut apad, 16)?;  // Load SIX TIMES NINE
    tap(&mut apad, 16)?;  // Send -> calc arpeggio (A440 = 253 = 0xFD on NTSC 2A03)
    apad.advance(0, 12)?;
    tap(&mut apad, 32)?;  // Switch to Mara
    tap(&mut apad, 16)?;  // Load HELLO
    let before_mara = apad.0.apu_writes.len();
    tap(&mut apad, 16)?;  // Send HELLO -> Mara formant voice motif
    apad.advance(0, 12)?;
    let mara_audio: Vec<(u16, u8)> = apad.0.apu_writes[before_mara..]
        .iter()
        .map(|&(_, a, v)| (a, v))
        .collect();
    if nib_audio.is_empty() || mara_audio.is_empty() || nib_audio == mara_audio {
        return Err("Saga Chat 2A03 Nib/Mara formant motifs missing or identical".into());
    }
    if apad.0.apu_writes.iter().any(|e| e.1 == 0x4011) {
        return Err("Saga Chat issued forbidden $4011 PCM write".into());
    }
    if !apad.0.apu_writes.iter().any(|e| e.1 == 0x4002 && e.2 == 253) {
        return Err("Saga Chat NTSC build did not emit 2A03 A440 timer 253".into());
    }

    // Verify on-cartridge 330-byte int8 tool-intent classifier (DIAG <text>, #138).
    let intent_model = crate::tool_routing::fit_model(138)?;
    let mut dpad = PadSession::open(rom)?;
    let mut dcur = 0usize;
    dpad.advance(0, 48)?;
    let diag_cases = [
        ("6X9", "INTENT: CALC"),
        ("DOUBLE THAT", "INTENT: DOUBLE"),
        ("LOOKUP FERRY", "INTENT: CARD"),
        ("READ NOTE", "INTENT: NOTE"),
        ("HELLO NIB", "INTENT: NO CALL"),
    ];
    for (phrase, expected_line) in diag_cases {
        let (expected_cls, _) = intent_model.predict(phrase);
        let cmd = format!("DIAG {phrase}");
        type_line(&mut dpad, &mut dcur, &cmd)?;
        dpad.advance(16, 2)?;
        dpad.advance(0, 12)?;
        if !dpad.0.nametable[8 * 32..9 * 32]
            .windows(6)
            .any(|w| w == b"[DIAG]")
        {
            return Err(format!("Saga Chat DIAG '{phrase}' missing [DIAG] badge"));
        }
        line(&dpad, 10, expected_line)?;
        line(&dpad, 12, "INT8 330B CRC OK")?;
        if dpad.0.ram[0x2C] != expected_cls as u8 || dpad.0.ram[0x2D] != 0x01 {
            return Err(format!(
                "Saga Chat DIAG '{phrase}' mismatch: class={} (expected {}), crc_ok={:#04x}",
                dpad.0.ram[0x2C], expected_cls as u8, dpad.0.ram[0x2D]
            ));
        }
        // Clear draft by pressing B to edit and erasing, or fresh session per case?
        // Actually Start->Send already left draft intact for B-edit; pressing B once
        // clears back to edit mode, so open a fresh PadSession per phrase for clean typing.
        dpad = PadSession::open(rom)?;
        dcur = 0;
        dpad.advance(0, 48)?;
    }

    println!(
        "Saga Chat controller checks passed through frame {} (model off, SC01 save + CARD/CALC + 2A03 audio + DIAG int8 verified)",
        pad.frame()
    );
    Ok(())
}

fn type_line(pad: &mut PadSession, cursor: &mut usize, text: &str) -> Result<(), String> {
    let keys = b"QWERTYUIOPASDFGHJKL ZXCVBNM?+!1234567890";
    for ch in text.bytes() {
        let target = keys.iter().position(|&b| b == ch).ok_or("missing key")?;
        while *cursor != target {
            let (delta, mask) = match (target + 40 - *cursor) % 40 {
                6..=20 => (10, 4),
                21..=34 => (30, 8),
                35..=39 => (39, 2),
                _ => (1, 1),
            };
            pad.advance(mask, 2)?;
            pad.advance(0, 8)?;
            *cursor = (*cursor + delta) % 40;
        }
        pad.advance(128, 2)?;
        pad.advance(0, 8)?;
    }
    Ok(())
}

fn stage(dir: &Path) -> Result<(), String> {
    let tables = dir.join("tables");
    fs::create_dir(&tables).map_err(|e| e.to_string())?;
    landscape(&tables)?;
    let intent_model = crate::tool_routing::fit_model(138)?;
    fs::write(
        tables.join("intent_weights.inc"),
        crate::tool_routing::emit_saga_intent_weights_inc(&intent_model),
    )
    .map_err(|e| e.to_string())?;
    let root = std::env::current_dir().map_err(|e| e.to_string())?;
    let info = crate::assemble_layout(
        &root,
        "saga",
        dir,
        dir,
        ("examples/saga_chat/rom.s", "cfg/sxrom.cfg", "Saga.nes"),
    )?;
    let rom = dir.join("Saga.nes");
    if !crate::preflight::run_preflight(&rom, Some(&dir.join("saga.map")), None)?.passed {
        return Err("Saga preview preflight failed".into());
    }
    let gallery = dir.join("frames");
    fs::create_dir(&gallery).map_err(|e| e.to_string())?;
    replay(&fs::read(&rom).map_err(|e| e.to_string())?, &gallery)?;

    // Also assemble and verify the PAL 2C07/2A07 build (Saga_PAL.nes, #79)!
    let pal_info = crate::assemble_layout(
        &root,
        "saga_pal",
        dir,
        dir,
        ("examples/saga_chat/rom_pal.s", "cfg/sxrom.cfg", "Saga_PAL.nes"),
    )?;
    let pal_bytes = fs::read(dir.join("Saga_PAL.nes")).map_err(|e| e.to_string())?;
    if PadSession::open(&pal_bytes).is_ok() {
        return Err("NTSC PadSession unexpectedly accepted Saga_PAL.nes".into());
    }
    let mut pal_pad = PadSession::open_with_config(
        &pal_bytes,
        super::RunConfig {
            pal: true,
            record_apu: true,
            ..Default::default()
        },
    )?;
    let tap = |p: &mut PadSession, key: u8| {
        p.advance(key, 2)?;
        p.advance(0, 8)
    };
    pal_pad.advance(0, 48)?;
    for key in [16, 16, 128, 16, 16] {
        tap(&mut pal_pad, key)?;
    }
    pal_pad.advance(0, 12)?;
    line(&pal_pad, 10, "I GET 54.")?;
    if !pal_pad.0.apu_writes.iter().any(|e| e.1 == 0x4002 && e.2 == 235) {
        return Err("Saga_PAL.nes did not emit 2A07 PAL A440 timer 235".into());
    }
    if pal_pad.0.apu_writes.iter().any(|e| e.1 == 0x4011) {
        return Err("Saga_PAL.nes issued forbidden $4011 PCM write".into());
    }

    println!(
        "Saga Chat SXROM NTSC {} | PAL 2C07/2A07 {} (A440 t=235, 0 PCM)",
        info.rom_sha256,
        &pal_info.rom_sha256[..16]
    );
    Ok(())
}

pub(crate) fn check() -> Result<(), String> {
    let work = RunDirectory::create(&std::env::temp_dir())?;
    stage(&work.0)?;
    crate::ci::same_tree(Path::new("docs/captures/saga"), &work.0.join("frames"))
}

pub(crate) fn build(dest: &Path) -> Result<(), String> {
    if dest.try_exists().map_err(|e| e.to_string())? {
        return Err("chat-preview needs a fresh output directory".into());
    }
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let work = RunDirectory::create(parent)?;
    stage(&work.0)?;
    let out = work.0.join("verified");
    fs::create_dir(&out).map_err(|e| e.to_string())?;
    for file in ["Saga.nes", "saga.map", "frames"] {
        fs::rename(work.0.join(file), out.join(file)).map_err(|e| e.to_string())?;
    }
    fs::rename(&out, dest).map_err(|e| format!("publish {}: {e}", dest.display()))?;
    println!("Open {}", dest.join("Saga.nes").display());
    Ok(())
}
