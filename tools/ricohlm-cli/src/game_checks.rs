use crate::nes_emu::{NTSC_VBLANK_BUDGET, RunConfig, RunResult, run_nes_rom};
use crate::ref_model::IntTransformer;
use std::collections::BTreeSet;
use std::path::Path;

fn play(
    rom: &Path,
    taps: &[(u32, u8)],
    end: u32,
    save: Option<Vec<u8>>,
) -> Result<RunResult, String> {
    run_nes_rom(
        rom,
        RunConfig {
            max_frames: end,
            sram_in: save,
            pad_events: taps
                .iter()
                .flat_map(|&(f, k)| [(f, k), (f + 2, 0)])
                .collect(),
            ..Default::default()
        },
    )
}

fn invalid_field(
    original: &[u8],
    base: usize,
    payload: usize,
    offset: usize,
    value: u8,
) -> Vec<u8> {
    let mut save = original.to_vec();
    save[base + offset] = value;
    let end = base + payload;
    let crc = crate::convert::crc16_ccitt(&save[base..end], 0xffff);
    save[end..end + 2].copy_from_slice(&crc.to_le_bytes());
    save
}

pub fn check_radio(root: &Path) -> Result<(), String> {
    let rom = root.join("build/nowhere_am_sxrom.nes");
    let first = play(&rom, &[], 240, None)?;
    let second = play(&rom, &[], 240, Some(first.prg_ram))?;
    let base = [0xf80, 0xfc0]
        .into_iter()
        .find(|&b| second.prg_ram[b + 6] == 18)
        .ok_or("missing edition 18 in newest radio slot")?;
    for (offset, value) in [(6, 64), (7, 255)] {
        let bad = invalid_field(&second.prg_ram, base, 8, offset, value);
        if play(&rom, &[], 240, Some(bad))?.cpu_ram[0xb0] != 18 {
            return Err(
                "radio failed to recover from invalid newest record using edition 01".into(),
            );
        }
    }
    Ok(())
}

pub fn check_pond(root: &Path, model: &mut IntTransformer) -> Result<(), String> {
    let rom = root.join("build/turtle_sxrom.nes");
    let taps = [
        (220, 128),
        (400, 1),
        (450, 1),
        (500, 8),
        (550, 2),
        (600, 8),
        (650, 4),
    ];
    let r = play(&rom, &taps, 6500, None)?;
    let got: Vec<_> = r.tokens.iter().map(|t| (t.pos, t.id, t.crc)).collect();
    if got != model.expected_tuples(&[1, 403], 4)
        || r.max_nmi_cyc > NTSC_VBLANK_BUDGET
        || r.prg_ram[0xf84..0xf89] != [1, 4, 2, 2, 1]
        || r.cpu_ram[0xb3] != 1
    {
        return Err(
            "TURTLE live movement changed the journal, lost an input or exceeded vblank".into(),
        );
    }
    for (offset, value) in [
        (4, 0),
        (4, 255),
        (5, 19),
        (6, 100),
        (7, 100),
        (8, 2),
        (9, 255),
    ] {
        let save = invalid_field(&r.prg_ram, 0xf80, 10, offset, value);
        if play(&rom, &[], 240, Some(save))?.prg_ram[0xf84..0xf89] != [1, 3, 0, 0, 1] {
            return Err(format!("TURTLE accepted invalid saved field {offset}"));
        }
    }
    let mut cancel = taps.to_vec();
    cancel.push((700, 64));
    let c = play(&rom, &cancel, 1400, None)?;
    if !c.saw_cancel || !c.tokens.is_empty() || c.prg_ram[0xf84..0xf89] != [1, 4, 2, 2, 1] {
        return Err("TURTLE cancellation lost live movement".into());
    }
    println!(
        "[T2] Six pond actions during inference, 4/4 exact journal tokens, worst NMI {} cycles",
        r.max_nmi_cyc
    );
    Ok(())
}

pub fn check_village(root: &Path, model: &mut IntTransformer) -> Result<(), String> {
    let rom = root.join("build/low_water_sxrom.nes");
    let mut maps = BTreeSet::new();
    for (gate, site, token, fact) in [
        (128, 0, 385, "FERRY BY LAMPLIGHT"),
        (64, 0, 326, "DOCK LIT. BEDS SAFE"),
        (128, 1, 403, "FERRY UP. BEDS LIT"),
        (64, 1, 291, "GREEN BEDS GLOW"),
    ] {
        let mut setup = vec![(210, 1), (224, 1), (240, gate), (260, 2)];
        if site == 0 {
            setup.extend([(278, 2), (295, 64), (312, 2)]);
        } else {
            setup.extend([(278, 64), (295, 1), (312, 1)]);
        }
        let world = play(&rom, &setup, 335, None)?;
        let saved = world.prg_ram;
        let mut map = world.nametable[160..192].to_vec();
        map.extend(&world.nametable[192..224]);
        if !maps.insert(map) {
            return Err("Low Water histories alias on the village map".into());
        }
        let live = play(&rom, &[(220, 2), (240, 128)], 6800, Some(saved.clone()))?;
        let authored = play(
            &rom,
            &[(210, 32), (220, 2), (240, 128)],
            380,
            Some(saved.clone()),
        )?;
        let got: Vec<_> = live.tokens.iter().map(|t| (t.pos, t.id, t.crc)).collect();
        if got != model.expected_tuples(&[1, token], 4)
            || !authored.tokens.is_empty()
            || !String::from_utf8_lossy(&authored.nametable[..960]).contains(fact)
            || live.max_nmi_cyc.max(authored.max_nmi_cyc) > NTSC_VBLANK_BUDGET
        {
            return Err(format!(
                "Low Water history {gate}/{site} diverged from its saved facts"
            ));
        }
        for (field, value) in [(4, 3), (5, 2), (6, 0x80), (6, 0x3c), (7, 255)] {
            let damaged = invalid_field(&saved, 0xf80, 8, field, value);
            let recovered = play(&rom, &[], 240, Some(damaged))?;
            if recovered.prg_ram[0xf84..0xf87] != [0, 1, 0] {
                return Err(format!("Low Water accepted invalid saved field {field}"));
            }
        }
        let mut bad = saved;
        bad[0xf86] ^= 0x40;
        let clean = play(&rom, &[], 240, Some(bad))?;
        if clean.cpu_ram[0xb1] != 0 || clean.cpu_ram[0xbd] != 0 {
            return Err("Low Water accepted damaged history".into());
        }
    }
    println!(
        "[T2] Four distinct map histories, four exact conditioned routes, authored rumors and cold reloads passed"
    );
    Ok(())
}

pub fn check_club(root: &Path, model: &mut IntTransformer) -> Result<(), String> {
    let expected = [
        "CALLBACK: WHAT A DAY.",
        "CALLBACK: RIGHT ON TIME.",
        "CALLBACK: TAKE A BOW, LILY.",
    ];
    for name in ["intermission_club_sxrom.nes", "intermission_club_mmc5.nes"] {
        let rom = root.join("build").join(name);
        for (p, &prompt) in [385, 403, 326].iter().enumerate() {
            let mut waits = Vec::new();
            for grievance in 0..3 {
                let mut taps = Vec::new();
                for i in 0..p as u32 {
                    taps.push((205 + i * 8, 1));
                }
                for i in 0..grievance {
                    taps.push((235 + i * 8, 4));
                }
                taps.push((280, 128));
                let gripe =
                    ["NOISE COMPLAINT", "OVERDUE LATE FEE", "STUCK ON REPEAT"][grievance as usize];
                if p == 0 {
                    let mut authored = taps.clone();
                    authored.insert(0, (200, 16));
                    let act = play(&rom, &authored, 440, None)?;
                    let line =
                        ["STILL TOO LOUD", "FINE STILL DUE", "CLICK FOREVER!"][grievance as usize];
                    if !act.tokens.is_empty()
                        || !String::from_utf8_lossy(&act.nametable[674..702]).contains(line)
                    {
                        return Err(format!("{name} authored callback failed for {gripe}"));
                    }
                }
                let prefix_len = [10, 11, 10][p];
                let first_generated = 0x2223 + prefix_len;
                let r = run_nes_rom(
                    &rom,
                    RunConfig {
                        max_frames: 7500,
                        pad_events: taps
                            .iter()
                            .flat_map(|&(f, k)| [(f, k), (f + 2, 0)])
                            .collect(),
                        watch_nametable: vec![0x21a2, first_generated, first_generated + 1],
                        ..Default::default()
                    },
                )?;
                let got: Vec<_> = r.tokens.iter().map(|t| (t.pos, t.id, t.crc)).collect();
                if r.cpu_ram[0xb0] != p as u8
                    || r.cpu_ram[0xb1] != grievance as u8
                    || !String::from_utf8_lossy(&r.nametable[..960]).contains(gripe)
                    || got != model.expected_tuples(&[1, prompt], 4)
                    || r.max_nmi_cyc > NTSC_VBLANK_BUDGET
                    || !String::from_utf8_lossy(&r.nametable[674..702]).contains(expected[p])
                {
                    return Err(format!(
                        "{name}: prop {p} and grievance {grievance} callback or token mismatch"
                    ));
                }
                let start = r
                    .tile_writes
                    .iter()
                    .find(|&&(frame, addr, ch)| frame >= 280 && addr == 0x21a2 && ch == b'E')
                    .ok_or("missing visible emcee setup")?
                    .0;
                let tag = r
                    .tile_writes
                    .iter()
                    .find(|&&(frame, addr, ch)| {
                        frame >= start && addr >= first_generated && ch > b' '
                    })
                    .ok_or("missing first visible generated character")?
                    .0;
                waits.push(tag - start);
            }
            println!(
                "[T2] {name} prop {p} visible setup to first visible live character in frames: {waits:?}"
            );
        }
    }
    Ok(())
}

/// Drive an ordinary new village through the gate and lamp decisions and into the inn.
pub fn student_village(
    rom: &Path,
    tok: &crate::ref_model::Tokenizer,
    oracle: &mut IntTransformer,
) -> Result<(), String> {
    let unknown = play(rom, &[(215, 2), (235, 128)], 400, None)?;
    if unknown.saw_busy
        || !unknown.tokens.is_empty()
        || !String::from_utf8_lossy(&unknown.nametable[..960]).contains("TIDE STILL RISING")
    {
        return Err("unknown village history must immediately use its authored fact".into());
    }
    for (button, dock_lit, cue) in [
        (128, true, "Hut+L"),
        (64, true, "Hut-L"),
        (128, false, "Hut+D"),
        (64, false, "Hut-D"),
    ] {
        let mut taps = vec![(210, 1), (224, 1), (240, button), (260, 2)];
        if dock_lit {
            taps.extend([(278, 2), (295, 64), (312, 2)]);
        } else {
            taps.extend([(278, 64), (295, 1), (312, 1)]);
        }
        taps.push((330, 128));
        let mut expected = oracle.expected_tuples(&tok.encode(cue, true, false), 9);
        if let Some(eos) = expected.iter().position(|row| row.1 == 2) {
            expected.truncate(eos + 1);
        }
        let res = run_nes_rom(
            rom,
            RunConfig {
                max_frames: 16000,
                pad_events: taps
                    .iter()
                    .flat_map(|&(frame, button)| [(frame, button), (frame + 2, 0)])
                    .collect(),
                watch_nametable: (0x226d..0x227c).collect(),
                ..Default::default()
            },
        )?;
        let got: Vec<_> = res.tokens.iter().map(|t| (t.pos, t.id, t.crc)).collect();
        if got != expected
            || res.max_nmi_cyc > NTSC_VBLANK_BUDGET
            || !String::from_utf8_lossy(&res.nametable[..960]).contains("AT THE INN:")
        {
            return Err(format!(
                "student {cue} {} expected {expected:?}, got {got:?}, NMI {}, screen {}",
                rom.display(),
                res.max_nmi_cyc,
                String::from_utf8_lossy(&res.nametable[..960])
            ));
        }
        let visible: Vec<_> = res
            .tokens
            .iter()
            .take_while(|t| t.id != 2)
            .map(|t| t.id as usize)
            .collect();
        let line = tok.decode_ids(&visible);
        let target = match cue {
            "Hut+L" => "Go now.",
            "Hut-L" => "Stay here.",
            "Hut+D" => "Too dark.",
            _ => "No boat.",
        };
        let accepted = line == target && got.last().unwrap().1 == 2;
        let displayed = if accepted { target } else { "[NO WORD]" };
        if !String::from_utf8_lossy(&res.nametable[0x262..0x27c]).contains(displayed) {
            return Err(format!(
                "student {cue} expected visible {displayed:?}, saw {:?}",
                String::from_utf8_lossy(&res.nametable[0x262..0x27c])
            ));
        }
        let first_visible = res
            .tile_writes
            .iter()
            .find(|(f, _, byte)| *f > 330 && *byte > 32)
            .ok_or("student never published an answer")?
            .0;
        if cue == "Hut+L" {
            let mut cancel = taps.clone();
            cancel.push((res.tokens.last().unwrap().frame, 64));
            let after = play(rom, &cancel, first_visible + 20, None)?;
            let visible = String::from_utf8_lossy(&after.nametable[0x262..0x27c]);
            if !visible.contains("QUIET NIGHT") || visible.contains(target) {
                return Err(format!("late cancel leaked a draft: {visible}"));
            }
        }
        println!(
            "[T2] Mapper {} {cue} {}/{} exact, {:04X}, first result {} frames after talk, peak NMI {}, raw {:?}, visible {displayed:?} after {} frames",
            res.mapper,
            got.len(),
            expected.len(),
            got.last().unwrap().2,
            res.tokens[0].frame - 330,
            res.max_nmi_cyc,
            line,
            first_visible - 330
        );
    }
    for (gate, cue) in [(128, "Hut+?"), (64, "Hut-?")] {
        let taps = [(210, 1), (224, 1), (240, gate), (260, 1), (280, 128)];
        let r = play(rom, &taps, 16000, None)?;
        let mut want = oracle.expected_tuples(&tok.encode(cue, true, false), 9);
        if let Some(pos) = want.iter().position(|t| t.1 == 2) {
            want.truncate(pos + 1);
        }
        if r.tokens
            .iter()
            .map(|t| (t.pos, t.id, t.crc))
            .ne(want.into_iter())
        {
            return Err(format!("legacy village without lamp diverged for {cue}"));
        }
    }
    Ok(())
}
