use crate::nes2::sha256_hex;
use crate::nes_emu::{run_nes_rom, RunConfig, RunResult, NTSC_VBLANK_BUDGET};
use crate::ref_model::IntTransformer;
use std::{fmt::Write, fs, path::Path};

fn play(rom: &Path, frames: u32, taps: &[(u32, u8)]) -> Result<RunResult, String> {
    let r = run_nes_rom(
        rom,
        RunConfig {
            max_frames: frames,
            record_apu: true,
            watch_ram: Some((0x200, 0x26b)),
            pad_events: taps
                .iter()
                .flat_map(|&(f, b)| [(f, b), (f + 2, 0)])
                .collect(),
            ..Default::default()
        },
    )?;
    if r.max_nmi_cyc > NTSC_VBLANK_BUDGET {
        return Err(format!("music exceeded vblank: {} cycles", r.max_nmi_cyc));
    }
    Ok(r)
}

fn digest(events: &[(u32, u16, u8)]) -> String {
    let mut data = Vec::with_capacity(events.len() * 7);
    for &(f, a, v) in events {
        data.extend(f.to_le_bytes());
        data.extend(a.to_le_bytes());
        data.push(v);
    }
    sha256_hex(&data)
}

fn check_song(rom: &Path, doc: &mut String) -> Result<(), String> {
    let first = play(rom, 2400, &[])?;
    let repeat = play(rom, 2400, &[])?;
    let restarted = play(rom, 4800, &[(410, 16), (470, 40), (2500, 128)])?;
    let bars: Vec<_> = first
        .ram_writes
        .iter()
        .filter(|(_, a, b)| *a == 0x264 && *b > 0)
        .collect();
    let stop = bars.last().ok_or("missing arranged bars")?.0;
    if bars.len() != 17
        || !bars.windows(2).all(|x| x[1].0 - x[0].0 == 112)
        || !first.tokens.is_empty()
        || first.saw_busy
        || first.cpu_ram[0x265] != 1
        || !String::from_utf8_lossy(&first.nametable[..960]).contains("TAKE FINISHED / A REPLAY")
        || !first
            .apu_writes
            .iter()
            .any(|&(f, a, v)| f == stop && a == 0x4015 && v == 0)
        || first.apu_writes.iter().any(|&(f, _, _)| f > stop)
        || first.apu_writes != repeat.apu_writes
        || restarted
            .ram_writes
            .iter()
            .filter(|&&(_, a, b)| a == 0x265 && b == 1)
            .count()
            != 2
    {
        return Err(format!(
            "Second Shift finish, clock, silence or replay failed at {stop}"
        ));
    }
    let second_bars: Vec<_> = restarted
        .ram_writes
        .iter()
        .filter(|&&(frame, a, b)| frame > 2500 && a == 0x264 && b > 0)
        .collect();
    if second_bars.len() != bars.len()
        || !second_bars
            .iter()
            .zip(&bars)
            .all(|(b, a)| b.2 == a.2 && b.0 - second_bars[0].0 == a.0 - bars[0].0)
    {
        return Err("replay lost a section or a downbeat".into());
    }
    let take = |r: &RunResult, start: u32, end: u32| {
        r.apu_writes
            .iter()
            .filter(|&&(f, _, _)| f >= start && f <= end)
            .map(|&(f, a, v)| (f - start, a, v))
            .collect::<Vec<_>>()
    };
    if take(&first, bars[0].0, stop) != take(&restarted, second_bars[0].0, second_bars[16].0)
        || restarted.apu_writes.iter().any(|e| e.0 > second_bars[16].0)
    {
        return Err("replay after mute and pin changed the registered performance".into());
    }
    writeln!(doc,"The rules-only Second Shift take completed sixteen bars with 112 frames per bar. Its final downbeat muted the APU at frame {stop}. Pressing A after the ending completed a second take. The first take used {} register writes, SHA-256 `{}`, and peaked at {} NMI cycles.",first.apu_writes.len(),digest(&first.apu_writes),first.max_nmi_cyc).unwrap();
    Ok(())
}

pub fn verify(root: &Path, write: bool) -> Result<(), String> {
    let rom = root.join("build/pulse_deck_sxrom.nes");
    let mut reference = IntTransformer::load(&root.join("tables"))?;
    let stock = play(&rom, 6250, &[])?;
    let repeat = play(&rom, 6250, &[])?;
    let pinned = play(&rom, 6250, &[(220, 0x28)])?;
    if stock
        .tokens
        .iter()
        .map(|t| (t.pos, t.id, t.crc))
        .collect::<Vec<_>>()
        != reference.expected_tuples(&[1, 403], 4)
        || pinned
            .tokens
            .iter()
            .map(|t| (t.pos, t.id, t.crc))
            .collect::<Vec<_>>()
            != reference.expected_tuples(&[1, 403], 4)
        || stock.apu_writes != repeat.apu_writes
        || stock.cpu_ram[0x200..0x210] != pinned.cpu_ram[0x200..0x210]
        || stock.cpu_ram[0x220..0x244] != pinned.cpu_ram[0x220..0x244]
        || pinned.cpu_ram[0x263] != 0
        || pinned.cpu_ram[0x26b] != 1
        || stock.cpu_ram[0x210..0x220] == pinned.cpu_ram[0x210..0x220]
    {
        return Err("Pulse seed replay, T2 token parity or locked score failed".into());
    }
    let locked = |r: &RunResult| {
        r.apu_writes
            .iter()
            .copied()
            .filter(|&(_, a, _)| !(0x4004..=0x4007).contains(&a))
            .collect::<Vec<_>>()
    };
    if locked(&stock) != locked(&pinned) {
        return Err("harmony proposal changed a locked channel event".into());
    }
    let mut doc=String::from("# NES music replay\n\nT2 covers all four emitted token IDs and CRCs against the integer reference. The Rust NES emulator records the frame, register and value of every APU write. SHA-256 covers little-endian u32 frame, u16 address and u8 value in order. The trace includes boot.\n\n| Token ID | Emitted frame | Applied bar | Applied frame | Arp step (0-15) | Previous | Accepted |\n| ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n");
    let mut state = [0u8; 0x6c];
    let mut bar_frame = 0;
    let mut index = 0;
    for &(frame, addr, value) in &stock.ram_writes {
        state[usize::from(addr - 0x200)] = value;
        if addr == 0x264 {
            bar_frame = frame;
        }
        if addr != 0x263 || value == 0 {
            continue;
        }
        let t = stock.tokens.get(index).ok_or("edit without a live token")?;
        let id = u16::from(state[0x5f]) | u16::from(state[0x60]) << 8;
        let step = state[0x5a];
        if frame != bar_frame
            || frame < t.frame
            || frame - t.frame > 112
            || id != t.id
            || ![9, 11, 13, 15].contains(&step)
            || state[0x5b] > 15
            || state[0x5b] == state[0x5d]
            || state[0x10 + usize::from(step)] != state[0x5b]
        {
            return Err(format!("invalid score commit {value} at frame {frame}"));
        }
        writeln!(
            doc,
            "| {id} | {} | {} | {frame} | {step} | {} | {} |",
            t.frame, state[0x64], state[0x5d], state[0x5b]
        )
        .unwrap();
        index += 1;
    }
    if index != 4 {
        return Err(format!("only {index} of four proposals committed"));
    }
    let seed = play(&rom, 3100, &[(350, 64), (440, 33), (510, 64)])?;
    let expected = reference.expected_tuples(&[1, 385], 1);
    if !seed.saw_cancel
        || seed.cpu_ram[0x266] != 1
        || seed.tokens.first().map(|t| (t.pos, t.id, t.crc)) != Some(expected[0])
    {
        return Err("seed selection or restart failed T2".into());
    }
    let clock = |r: &RunResult| {
        r.ram_writes
            .iter()
            .filter(|&&(_, a, b)| a == 0x264 && b > 0)
            .map(|e| e.0)
            .collect::<Vec<_>>()
    };
    if clock(&seed).len() != 27 || !clock(&seed).windows(2).all(|x| x[1] - x[0] == 112) {
        return Err("cancel/restart dropped a bar".into());
    }
    let undo = play(&rom, 3100, &[(2150, 64), (2350, 160)])?;
    if undo.cpu_ram[0x263] != 2 || undo.cpu_ram[0x210..0x220] != pinned.cpu_ram[0x210..0x220] {
        return Err("bar-boundary undo failed to restore the original harmony".into());
    }
    let pending_frame = stock.tokens[0].frame + 2;
    let veto = play(&rom, 2200, &[(pending_frame, 0x28)])?;
    if veto.cpu_ram[0x263] != 0
        || veto.cpu_ram[0x26b] != 1
        || !String::from_utf8_lossy(&veto.nametable[..960]).contains(" P000")
    {
        return Err("late pin failed to veto the pending note or display pin".into());
    }
    let rules = play(&rom, 3600, &[(pending_frame, 0x24), (2400, 64)])?;
    if rules.tokens.len() != 1
        || rules.cpu_ram[0x267] != 1
        || rules.cpu_ram[0x250] != 0
        || rules.cpu_ram[0x261..0x263] != [255, 255]
    {
        return Err("rules arranger admitted model work or inherited a stale proposal".into());
    }
    let separate = play(&rom, 2300, &[(360, 32), (390, 8)])?;
    if separate.cpu_ram[0x26b] != 0 {
        return Err("separate button edges became a pin chord".into());
    }
    writeln!(doc,"\nThe default run used {} register writes, SHA-256 `{}`, and peaked at {} NMI cycles. Pinning the harmony preserved all lead, triangle and noise events with identical frame numbers. Cancel and seed restart preserved the bar clock. Undo restored the original harmony.\n",stock.apu_writes.len(),digest(&stock.apu_writes),stock.max_nmi_cyc).unwrap();
    check_song(&root.join("build/second_shift_sxrom.nes"), &mut doc)?;
    let path = root.join("docs/music-replay.md");
    if write {
        fs::write(path, &doc).map_err(|e| e.to_string())?;
    } else if fs::read_to_string(path).map_err(|e| e.to_string())? != doc {
        return Err("music replay diverged from the published score or trace".into());
    }
    println!("{doc}");
    Ok(())
}
