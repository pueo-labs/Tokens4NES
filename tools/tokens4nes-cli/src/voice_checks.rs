use crate::nes2::sha256_hex;
use crate::nes_emu::{run_nes_rom, RunConfig, RunResult};
use std::fmt::Write;
use std::path::Path;

fn trace(play: &RunResult) -> Result<Vec<u8>, String> {
    let last = play.tokens.last().ok_or("missing final voice token")?.frame;
    let mut bytes = Vec::new();
    for &(frame, addr, value) in &play.apu_writes {
        if frame >= last && (0x4000..=0x400f).contains(&addr) {
            bytes.extend((frame - last).to_le_bytes());
            bytes.extend(addr.to_le_bytes());
            bytes.push(value);
        }
    }
    Ok(bytes)
}

pub fn verify(root: &Path, generate: bool) -> Result<(), String> {
    let rom = root.join("build/signal_voice_sxrom.nes");
    let image = std::fs::read(&rom).map_err(|e| e.to_string())?;
    let copies: Vec<_> = image
        .windows(4)
        .enumerate()
        .filter_map(|(i, m)| (m == b"SVP1").then_some(i + 4))
        .collect();
    if copies.len() != 2 {
        return Err("missing mirrored voice table signatures".into());
    }
    let tables = image
        .get(copies[0]..copies[0] + 104)
        .ok_or("truncated voice tables")?;
    if image.get(copies[1]..copies[1] + 104) != Some(tables) {
        return Err("voice mirrors differ".into());
    }
    let mut doc=String::from("# Signal Voice coverage\n\nThe cartridge normalizes ASCII letters to uppercase. Each letter selects one sound. All 676 letter pairs compose their two sounds in order. Spaces, punctuation and unsupported bytes use a four-frame silent interval. Captions retain the original text.\n\n| Letter | Sound | Pulse timer | Triangle low | Noise period | Frames |\n| --- | --- | --- | --- | --- | ---: |\n");
    for i in 0..26 {
        let letter = (b'A' + i as u8) as char;
        if tables[i] == 255 {
            writeln!(
                doc,
                "| {letter} | Voiced | {:03X} | {:02X} | | 6 |",
                u16::from(tables[26 + i]) + 256 * u16::from(tables[52 + i]),
                tables[78 + i]
            )
            .unwrap();
        } else {
            writeln!(doc, "| {letter} | Noise | | | {:02X} | 4 |", tables[i]).unwrap();
        }
    }
    doc.push_str("\nAll speech writes from the frame of the last token through silence are serialized as relative frame (u32 LE), register address (u16 LE) and value. The reference uses all three selectable caption prompts.\n\n| Caption | APU writes | SHA-256 |\n| --- | ---: | --- |\n");
    for (line, confirm) in [(0, 220), (1, 225), (2,225)] {
        let play = |mute: bool, repeat: bool| {
            let mut pads = Vec::new();
            if mute {
                pads.extend([(205, 32), (207, 0)]);
            }
            if line != 0 {
                pads.extend([(215, if line==1 {4} else {8}), (217, 0)]);
            }
            pads.extend([(confirm, 128), (confirm + 2, 0)]);
            if repeat {
                pads.extend([(6200, 1), (6202, 0)]);
            }
            run_nes_rom(
                &rom,
                RunConfig {
                    max_frames: 6500,
                    pad_events: pads,
                    record_apu: true,
                    watch_ram: Some((0xb5,0xb5)),
                    ..Default::default()
                },
            )
        };
        let audible = play(false, false)?;
        let muted = play(true, false)?;
        let repeated = play(false, true)?;
        let used = usize::from(audible.cpu_ram[0xb4]);
        if used > 40
            || muted.cpu_ram[0xb4] as usize != used
            || audible.tokens.len() != 4
            || repeated.tokens.len() != 4
            || muted.tokens.len() != 4
            || audible.cpu_ram[0x280..0x280 + used] != muted.cpu_ram[0x280..0x280 + used]
            || audible.nametable[0x1e3..0x1fd] != muted.nametable[0x1e3..0x1fd]
            || !trace(&muted)?.is_empty()
        {
            return Err(format!("Voice {line} mute or caption mismatch"));
        }
        let caption = std::str::from_utf8(&audible.cpu_ram[0x280..0x280 + used])
            .map_err(|e| e.to_string())?;
        if audible.apu_writes.iter().any(|e|e.1==0x4011) {
            return Err("Signal Voice issued an unexpected DAC write".into());
        }
        if line==2 {
            let punctuation=caption.find(',').ok_or("third voice fixture lost its comma")? as u8;
            let at=audible.ram_writes.iter().find(|&&(f,a,v)|f>=audible.tokens[3].frame && a==0xb5 && v==punctuation+1)
                .ok_or("missing caption-only comma")?.0;
            let silence:Vec<_>=audible.apu_writes.iter().filter(|&&(f,a,_)| f==at && (0x4000..=0x400f).contains(&a)).map(|e|(e.1,e.2)).collect();
            if silence!=[(0x4000,0x30),(0x4008,0),(0x400c,0x30)] {
                return Err("unsupported punctuation sounded a letter".into());
            }
            let interrupted=run_nes_rom(&rom,RunConfig{
                max_frames:7000,record_apu:true,
                pad_events: [(215,8),(225,128),(6200,1),(6208,32),(6216,1),(6226,32),(6240,1),(6252,64),(6260,64)]
                    .into_iter().flat_map(|(f,b)|[(f,b),(f+2,0)]).collect(),..Default::default()
            })?;
            if interrupted.cpu_ram[0xb7]!=0 || interrupted.cpu_ram[0x2b0]!=1 ||
                interrupted.nametable[0x1e3..0x1fd]!=audible.nametable[0x1e3..0x1fd] ||
                interrupted.apu_writes.iter().any(|&(f,a,v)|f>6263 && (0x4000..=0x4011).contains(&a) && v!=0) {
                return Err("double cut left active speech or discarded the caption".into());
            }
        }
        let bytes = trace(&audible)?;
        if bytes.is_empty() {
            return Err("empty voice trace".into());
        }
        let normalized = |play: &RunResult, start: u32| {
            let mut origin = None;
            play.apu_writes
                .iter()
                .filter(|(f, a, _)| *f >= start && (0x4000..=0x400f).contains(a))
                .map(|&(f, a, v)| (f - *origin.get_or_insert(f), a, v))
                .collect::<Vec<_>>()
        };
        if repeated.cpu_ram[0xb7] != 0
            || audible.cpu_ram[0xb7] != 0
            || normalized(&repeated, 6201) != normalized(&audible, audible.tokens[3].frame)
        {
            return Err(format!(
                "Voice {line}: replay cadence, registers or completion changed"
            ));
        }
        writeln!(
            doc,
            "| {caption} | {} | `{}` |",
            bytes.len() / 7,
            sha256_hex(&bytes)
        )
        .unwrap();
    }
    doc.push_str("\n[Voice Booth](voice-booth.md) adds a separate learned word-context cartridge and synchronized portrait. The measurements above describe Signal Voice.\n");
    let path = root.join("docs/voice-coverage.md");
    if generate {
        std::fs::write(path, doc).map_err(|e| e.to_string())?;
    } else if std::fs::read_to_string(&path).map_err(|e| e.to_string())? != doc {
        return Err("Voice coverage or golden APU trace changed; inspect the source and regenerate with voice-check --write".into());
    }
    println!(
        "Signal Voice: 26 letter classes, three caption traces, silent and repeat controls passed."
    );
    Ok(())
}
