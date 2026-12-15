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

/// Replay a known battery image without altering it between trials. Check
/// the picture as well as writes back to the game's reserved save area.
pub(crate) fn saved_boot(
    rom: &Path,
    save: &[u8],
    pad_events: Vec<(u32, u8)>,
    frames: u32,
) -> Result<RunResult, String> {
    let image = std::fs::read(rom).map_err(|e| e.to_string())?;
    if save.len() != crate::save::SAV_BYTES || image.get(6).is_none_or(|f| f & 2 == 0) {
        return Err(format!("{}: invalid battery fixture", rom.display()));
    }
    let replay = |power_seed| {
        let run = crate::nes_emu::run_nes_image(&image, RunConfig {
            max_frames: frames,
            capture_frame_at: Some(frames),
            pad_events: pad_events.clone(),
            sram_in: Some(save.to_vec()),
            power_seed,
            ..Default::default()
        })?;
        if run.captured_fb.is_none() || run.max_nmi_cyc > NTSC_VBLANK_BUDGET {
            return Err(format!("{} {power_seed:?}: incomplete saved route or NMI overrun", rom.display()));
        }
        Ok(run)
    };
    let clean = replay(None)?;
    for seed in [0, 42, 0xdeadbeef] {
        let trial = replay(Some(seed))?;
        if trial.captured_fb != clean.captured_fb
            || trial.prg_ram[0xf80..0x1000] != clean.prg_ram[0xf80..0x1000]
            || trial.tokens != clean.tokens
            || trial.saw_busy != clean.saw_busy || trial.saw_cancel != clean.saw_cancel
        {
            return Err(format!("{}: battery replay diverged on seed {seed}",rom.display()));
        }
    }
    Ok(clean)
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

pub fn check_desk_places(rom: &Path, model: &mut IntTransformer) -> Result<(), String> {
    // Save preferences, set Lily's Quay, then replace it with Tim's Hill.
    let mut taps = vec![
        (210, 16),
        (223, 4),
        (236, 128),
        (249, 64),
        (262, 16),
        (275, 1),
        (288, 4),
        (301, 128),
    ];
    let quay = play(rom, &taps, 330, None)?.prg_ram;
    taps.extend([(320, 16), (333, 1), (346, 4), (359, 128)]);
    let hill = play(rom, &taps, 390, None)?.prg_ram;
    taps.extend([(382, 16), (395, 1), (408, 4), (421, 128)]);
    let inn = play(rom, &taps, 450, None)?.prg_ram;
    let restored = saved_boot(rom, &inn, vec![], 240)?;
    if restored.cpu_ram[0x67] != 3 {
        return Err("Desk lost the inn on cold boot".into());
    }
    for (saved, place, suffix, line) in [
        (&quay, 1, 317, "LILY'S QUAY"),
        (&hill, 2, 326, "TIM'S HILL"),
        (&inn, 3, 405, "TIMMY'S INN"),
    ] {
        let live = play(rom, &[(215, 4), (230, 128)], 9100, Some(saved.clone()))?;
        let got: Vec<_> = live.tokens.iter().map(|t| (t.pos, t.id, t.crc)).collect();
        let authored = play(
            rom,
            &[(210, 32), (225, 4), (240, 128)],
            390,
            Some(saved.clone()),
        )?;
        let screen = &authored.nametable[0x220..0x260];
        if live.cpu_ram[0x67] != place
            || got != model.expected_tuples(&[1, 338, 336, suffix], 4)
            || !String::from_utf8_lossy(screen).contains(line)
            || !authored.tokens.is_empty()
            || live.max_nmi_cyc.max(authored.max_nmi_cyc) > NTSC_VBLANK_BUDGET
        {
            return Err(format!(
                "Desk lost corrected place {place}: {:?}",
                String::from_utf8_lossy(screen)
            ));
        }
        for (route, expected) in [
            (vec![(210, 16), (223, 1), (236, 4), (249, 64)], place), // Cancel a draft.
            (vec![(210, 64)], 0),                                    // New listener.
            (vec![(210, 16), (223, 8), (236, 128)], 0),              // Clear thread.
        ] {
            let r = play(rom, &route, 280, Some(saved.clone()))?;
            if r.cpu_ram[0x67] != expected || r.prg_ram[0xf85] >> 1 != expected {
                return Err(format!("Desk kept the wrong place after {route:?}"));
            }
        }
    }
    let forgotten = play(rom, &[(210, 16), (223, 4), (236, 128)], 280, Some(inn))?;
    if forgotten.prg_ram[0xf80..0xf8a] != [0; 10]
        || play(rom, &[], 240, Some(forgotten.prg_ram))?.cpu_ram[0x67] != 0
    {
        return Err("Desk Forget retained a saved listener or place".into());
    }
    let invalid = invalid_field(&hill, 0xf80, 8, 5, 8);
    if play(rom, &[], 230, Some(invalid))?.cpu_ram[0x67] != 0 {
        return Err("Desk accepted an unknown location encoding".into());
    }
    Ok(())
}

fn check_comparison(rom: &Path, japanese: bool) -> Result<(), String> {
    for trace in [false, true] {
        for muted in [false, true] {
            let mut route = vec![(210, 4), (230, 128)];
            if muted {
                route.push((245, 1));
            }
            if trace {
                route.push((260, 4));
            }
            route.extend([(280, 128), (315, 128)]);
            if trace {
                route.push((330, 4));
            }
            let single = play(rom, &route, 350, None)?;
            route.push((355, 64));
            let both = play(rom, &route, 400, None)?;
            let main = 0x102..0x11e;
            let extra = 0xc2..0xde;
            let text = String::from_utf8_lossy(&both.nametable[..960]);
            if both.cpu_ram[0xb0..=0xb2] != [3, trace as u8, trace as u8]
                || single.nametable[extra.clone()] != [32; 28]
                || both.nametable[main.clone()] != single.nametable[main.clone()]
                || both.nametable[extra.clone()] == [32; 28]
                || both.nametable[extra] == both.nametable[main]
                || both.nametable[0x2c2..0x2de] != [32; 28]
                || both.prg_ram != single.prg_ram
                || !both.tokens.is_empty()
                || (!japanese
                    && !(text.contains("1984. BEFORE THE WRECK.")
                        && text.contains("3 TAPS START A TAPE LOOP.")))
            {
                return Err(format!(
                    "{}: comparison changed evidence or history",
                    rom.display()
                ));
            }
            route.push((405, 64));
            let closed = play(rom, &route, 435, None)?;
            if closed.nametable[..960] != single.nametable[..960] {
                return Err("comparison left stale text or moved the cursor".into());
            }
            route.push((450, 128));
            let end = run_nes_rom(
                rom,
                RunConfig {
                    record_apu: true,
                    max_frames: 515,
                    pad_events: route
                        .into_iter()
                        .flat_map(|(f, k)| [(f, k), (f + 2, 0)])
                        .collect(),
                    ..Default::default()
                },
            )?;
            let notes: Vec<_> = end
                .apu_writes
                .iter()
                .filter(|&&(f, a, _)| f >= 355 && a == 0x4002)
                .map(|&(_, _, v)| v)
                .collect();
            let expected: &[u8] = if muted {
                &[]
            } else if trace {
                &[0x45; 3]
            } else {
                &[0x45, 0x45, 0x45, 0xc0, 0xc0]
            };
            let payoff = if trace {
                "HER LAMP LEADS THEM SOUTH."
            } else {
                "TWO LOW NOTES IN THE FOG."
            };
            if notes != expected
                || end.cpu_ram[0xb0] != 4
                || end.cpu_ram[0xb3] != trace as u8
                || end.cpu_ram[0x9c] != 1 + trace as u8
                || !end.tokens.is_empty()
                || end.max_nmi_cyc > NTSC_VBLANK_BUDGET
                || (!japanese && !String::from_utf8_lossy(&end.nametable[..960]).contains(payoff))
            {
                return Err(format!(
                    "{}: wrong outcome or sound, trace={trace} muted={muted} {notes:?}",
                    rom.display()
                ));
            }
        }
    }
    Ok(())
}

pub fn check_transmission(rom: &Path, japanese: bool) -> Result<(), String> {
    check_comparison(rom, japanese)?;
    let mut scenes = Vec::new();
    for trace in [false, true] {
        let mut taps = vec![(210, 4), (230, 128)];
        if trace {
            taps.push((250, 4));
        }
        taps.extend([(270, 128), (315, 128), (345, 128)]);
        let finished = run_nes_rom(
            rom,
            RunConfig {
                record_apu: true,
                max_frames: 398,
                pad_events: taps
                    .iter()
                    .flat_map(|&(f, k)| [(f, k), (f + 2, 0)])
                    .collect(),
                ..Default::default()
            },
        )?;
        if !trace {
            saved_boot(rom, &finished.prg_ram, vec![], 240)?;
            crate::nes_emu::gallery::midnight_resets(rom, &finished.prg_ram)?;
        }
        let note = if trace { 0xd5 } else { 0x45 };
        if !finished
            .apu_writes
            .iter()
            .any(|&(f, a, v)| (270..310).contains(&f) && a == 0x4002 && v == note)
        {
            return Err(format!("{}: missing authored receiver cue", rom.display()));
        }

        // Compare all prior/current pairs, a different channel and an old
        // CRC-valid save that recorded a clue but did not record its station.
        for current in [false, true] {
            for (changed, legacy) in [(false, false), (true, false), (false, true)] {
                let mut save = finished.prg_ram.clone();
                if legacy {
                    for slot in [0xf80, 0xfc0] {
                        let old = save[slot + 7] & 3;
                        save = invalid_field(&save, slot, 14, 7, old);
                    }
                }
                let mut route = Vec::new();
                if changed {
                    route.push((211, 1));
                }
                route.push((230, 128));
                if current {
                    route.push((250, 4));
                }
                route.extend([(270, 128), (315, 128)]);
                let pair = play(rom, &route, 360, Some(save))?;
                let row = &pair.nametable[0x2c2..0x2de];
                let known = current != trace && !changed && !legacy;
                let text: &[u8] = if japanese {
                    &[0x9f, 0xa6, 58, 32, 0x86, 0x8f]
                } else {
                    b"MIRA: 3 TAPS CUED MY TAPE."
                };
                if pair.cpu_ram[0xb0] != 3
                    || !pair.tokens.is_empty()
                    || (known && !row.starts_with(text))
                    || (!known && row.iter().any(|&v| v != 32))
                {
                    return Err(format!(
                        "incorrect witness at prior {trace} current {current} retune {changed} legacy {legacy}: {row:?}"
                    ));
                }
            }
        }
        let mut revisit = vec![(210, 4), (230, 128)];
        if !trace {
            revisit.push((250, 4));
        }
        revisit.push((270, 128));
        let live = play(rom, &revisit, 9200, Some(finished.prg_ram.clone()))?;
        let prompt = if trace { [1, 346, 338] } else { [1, 338, 346] };
        let root = rom
            .parent()
            .and_then(Path::parent)
            .ok_or("missing table directory")?;
        let expected = IntTransformer::load(&root.join("tables"))?.expected_tuples(&prompt, 4);
        let got: Vec<_> = live.tokens.iter().map(|t| (t.pos, t.id, t.crc)).collect();
        if got != expected || live.max_nmi_cyc > NTSC_VBLANK_BUDGET {
            return Err(format!(
                "paired station prompt {prompt:?} returned {got:?}, expected {expected:?}"
            ));
        }
        println!(
            "[T2] {} station pair {prompt:?}, four exact tokens and CRCs, final frame {}, peak NMI {}",
            rom.display(),
            live.tokens.last().unwrap().frame,
            live.max_nmi_cyc
        );
        if !trace {
            // On the commit frame, the CPU can publish before the NMI polls B.
            // Reject publication after the poll, even within that same frame.
            let first = live.tokens[0].frame;
            for pressed in [first - 1, first] {
                let mut route = revisit.clone();
                route.push((pressed, 64));
                let interrupted = run_nes_rom(rom, RunConfig {
                    max_frames: first + 400,
                    sram_in: Some(finished.prg_ram.clone()),
                    watch_ram: Some((0x4f, 0xa2)),
                    pad_events: route.into_iter().flat_map(|(f,k)| [(f,k),(f+2,0)]).collect(),
                    ..Default::default()
                })?;
                let cancel = interrupted.ram_writes.iter()
                    .position(|&(f,a,v)| f >= pressed && a == 0xa2 && v == 1)
                    .ok_or("Midnight never sampled cancel")?;
                if interrupted.ram_writes[cancel..].iter().any(|&(_,a,v)| a == 0x4f && v == 128)
                    || (pressed < first && !interrupted.tokens.is_empty())
                    || interrupted.cpu_ram[0xb9] != 1
                    || interrupted.cpu_ram[0xb0] != 2
                    || interrupted.max_nmi_cyc > NTSC_VBLANK_BUDGET
                {
                    return Err(format!("{}: stale token or lost log after B at {pressed}",rom.display()));
                }
            }
        }
        if !trace && !japanese {
            for channels in [1u32, 4] {
                let mut buttons: Vec<_> = (0..channels).map(|i| (210 + i * 20, 1)).collect();
                buttons.extend([(300, 4), (325, 128), (345, 4), (370, 128)]);
                let run = play(rom, &buttons, 9400, Some(finished.prg_ram.clone()))?;
                let ids: &[usize] = if channels == 1 {
                    &[1, 346]
                } else {
                    &[1, 338, 346]
                };
                let exact = IntTransformer::load(&root.join("tables"))?.expected_tuples(ids, 4);
                if !run.tokens.iter().map(|t| (t.pos, t.id, t.crc)).eq(exact) {
                    return Err("retuning admitted the wrong station context".into());
                }
            }
        }
        let read = play(rom, &[(230, 128), (270, 128)], 325, Some(finished.prg_ram))?;
        let expected: &[u8] = match (japanese, trace) {
            (false, false) => b"LAST CALL: A VOICE FROM 1984",
            (false, true) => b"LAST CALL: THREE OLD PULSES",
            (true, false) => &[0x9e, 0x83, 32, 49, 57, 56, 52, 32, 0x98, 32, 0x89, 0x83],
            (true, true) => &[
                0x9e, 0x83, 32, 51, 32, 0x85, 0x81, 32, 0x98, 32, 0x8b, 0xad, 0x89, 0xaf, 0x82,
            ],
        };
        let clue: &[u8] = if japanese {
            &[
                76, 79, 71, 58, 32, 0x84, 0x82, 0x93, 0x82, 32, 0x85, 0x81, 0x8b,
            ]
        } else {
            b"AUTH: VOICE STAMP SAYS 1984."
        };
        if !read.nametable[0xe2..0xfe].starts_with(clue) {
            return Err(format!("{}: missing current timestamp", rom.display()));
        }
        let mut scene = read.nametable[..960].to_vec();
        let optional = &mut scene[0x122..0x13e];
        if !optional.starts_with(expected) || !read.tokens.is_empty() {
            return Err(format!(
                "{}: wrong previous transmission {optional:?}",
                rom.display()
            ));
        }
        optional.fill(32);
        scenes.push(scene);
    }
    let fresh = play(rom, &[(210, 4), (230, 128), (270, 128)], 325, None)?;
    if fresh.nametable[0x122..0x13e].iter().any(|&c| c != 32)
        || fresh.nametable[..960] != scenes[0]
        || scenes[0] != scenes[1]
    {
        return Err(format!(
            "{}: a previous transmission changed the current clue",
            rom.display()
        ));
    }
    Ok(())
}

pub fn check_harbor_edit(rom: &Path) -> Result<(), String> {
    let canvas = |r: &RunResult| -> Vec<u8> {
        (0..10)
            .flat_map(|y| r.nametable[260 + y * 32..284 + y * 32].iter().copied())
            .collect()
    };
    let clean = [(210, 32), (224, 4), (240, 128)];
    let original = play(rom, &clean, 280, None)?;
    let base = canvas(&original);
    for (steps, edit) in [(1, 1), (2, 2)] {
        let mut taps = clean.to_vec();
        taps.push((290, 66));
        for i in 0..steps {
            taps.push((310 + 18 * i, 1));
        }
        let pending = play(rom, &taps, 360, None)?;
        let mut expected = base.clone();
        for (i, slot) in expected.iter_mut().enumerate().take(240) {
            if (edit == 1 && i / 24 == 8)
                || (edit == 2 && (6..=7).contains(&(i / 24)) && (1..=9).contains(&(i % 24)))
            {
                *slot = 0x80;
            }
        }
        if expected == base
            || canvas(&pending) != expected
            || pending.max_nmi_cyc > NTSC_VBLANK_BUDGET
            || original.nametable[960..1024] != pending.nametable[960..1024]
        {
            return Err(format!(
                "harbor preview {edit} spilled outside the requested shape"
            ));
        }
        let mut undo = taps.clone();
        undo.push((370, 64));
        if canvas(&play(rom, &undo, 400, None)?) != base {
            return Err("harbor undo changed its source".into());
        }
        taps.extend([(370, 128), (395, 160)]);
        let saved = play(rom, &taps, 420, None)?.prg_ram;
        if saved[0xf80] != 0xc2 || saved[0xf86] != edit {
            return Err("missing revised gallery recipe".into());
        }
        for (field, value) in [(1, 2), (6, 3), (5, 0)] {
            let mut bad = saved.clone();
            bad[0xf80 + field] = value;
            if field != 5 {
                bad[0xf85] = bad[0xf81..0xf85]
                    .iter()
                    .fold(0xa7 ^ bad[0xf86], |a, b| a ^ b);
            }
            let mut restore = clean.to_vec();
            restore.push((310, 96));
            let rejected = play(rom, &restore, 360, Some(bad))?;
            if canvas(&rejected) != base || rejected.cpu_ram[0xb0] != 1 {
                return Err(format!(
                    "bad edited card field {field} replaced current harbor"
                ));
            }
        }
        for (n, want) in [
            (0, expected.clone()),
            (
                1,
                base.iter()
                    .zip(&expected)
                    .map(|(a, b)| if a == b { *a } else { b'+' })
                    .collect(),
            ),
            (2, base.clone()),
        ] {
            let mut recall = vec![(220, 96)];
            for i in 0..n {
                recall.push((255 + 25 * i, 64));
            }
            let r = if n == 0 {
                saved_boot(rom, &saved, vec![(220, 96), (222, 0)], 335)?
            } else {
                play(rom, &recall, 335, Some(saved.clone()))?
            };
            if canvas(&r) != want || !r.tokens.is_empty() || r.max_nmi_cyc > NTSC_VBLANK_BUDGET {
                return Err(format!("harbor edit {edit}, cold view {n} diverged"));
            }
        }
        println!(
            "[T2] Harbor edit {edit}, {} changed tiles, {} peak NMI cycles",
            base.iter().zip(&expected).filter(|(a, b)| a != b).count(),
            pending.max_nmi_cyc
        );
    }
    let mut live = vec![(215, 4), (270, 128)];
    let raw = canvas(&play(rom, &live, 6700, None)?);
    let marks: Vec<_> = base
        .iter()
        .zip(&raw)
        .map(|(a, b)| if a == b { *b } else { b'+' })
        .collect();
    if !marks.contains(&b'+') {
        return Err("live harbor fixture has no stock-token changes".into());
    }
    live.extend([(6750, 66), (6780, 2), (6810, 128)]);
    for (view, last) in [(0, 6850), (1, 6900), (2, 6950)] {
        if view != 0 {
            live.push((last - 30, 64));
        }
        let result = play(rom, &live, last, None)?;
        let mut want = match view {
            0 => raw.clone(),
            1 => marks.clone(),
            _ => base.clone(),
        };
        if view != 2 {
            for y in [6, 7] {
                want[y * 24 + 1..y * 24 + 10].fill(if view == 0 { 0x80 } else { b'+' });
            }
        }
        if canvas(&result) != want || result.max_nmi_cyc > NTSC_VBLANK_BUDGET {
            return Err(format!(
                "editing a live harbor lost token differences in view {view}"
            ));
        }
    }
    for held in [2, 64] {
        let mut edges: Vec<_> = clean
            .iter()
            .flat_map(|&(f, b)| [(f, b), (f + 2, 0)])
            .collect();
        edges.extend([(290, held), (298, 66), (305, 0)]);
        let r = run_nes_rom(
            rom,
            RunConfig {
                max_frames: 350,
                pad_events: edges,
                ..Default::default()
            },
        )?;
        if !String::from_utf8_lossy(&r.nametable[..960]).contains("ORIGINAL    L/R") {
            return Err("staggered edit chord dropped".into());
        }
    }
    Ok(())
}

/// Check the teaching cue and every basket independently of radio text.
fn check_baskets(rom: &Path) -> Result<(), String> {
    let trace = run_nes_rom(
        rom,
        RunConfig {
            max_frames: 180,
            watch_ram: Some((0xb3, 0xb3)),
            ..Default::default()
        },
    )?;
    let crossing = |column| {
        trace
            .ram_writes
            .iter()
            .find(|&&(_, _, v)| v == column)
            .map(|&(f, _, _)| f)
            .ok_or("missing first approach")
    };
    let gate = crossing(14)?;
    let before = crossing(12)?;
    let cue = play(rom, &[], gate + 6, None)?;
    if !cue.nametable[0xf2..].starts_with(b">TAP A <") || cue.cpu_ram[0xb5] != 0 {
        return Err(format!("gate cue absent at frame {}", gate + 6));
    }
    for (label, presses, score) in [
        ("buffer", vec![(before + 1, 128)], 10),
        ("too early", vec![(before - 4, 128)], 0),
        ("withdraw", vec![(before + 1, 128), (before + 4, 4)], 0),
        ("wrong lane", vec![(before - 4, 4), (before + 1, 128)], 0),
    ] {
        let r = play(rom, &presses, gate + 7, None)?;
        if r.cpu_ram[0xb5] != score || r.cpu_ram[0x2c8] != 0 {
            return Err(format!(
                "Comet {label} scored {} at {gate}",
                r.cpu_ram[0xb5]
            ));
        }
    }
    for bits in 0..8u8 {
        let mut route = vec![(95, 32)];
        let mut next = gate;
        for lane in 0..3 {
            if bits & (1 << lane) != 0 {
                route.push((next + 7, 128));
                next += 49;
            } else {
                next += 66;
            }
            if lane < 2 {
                route.push((next - 32, 4));
            }
        }
        let r = play(rom, &route, 330, None)?;
        let score = bits.count_ones() as usize;
        let caption = [
            "ALL THREE STILL IN ORBIT.",
            "ONE PURR. TWO STILL ABOVE.",
            "TWO HOME. ONE STAR TO GO.",
            "ALL THREE ASLEEP BY DAWN.",
        ][score];
        if !r.tokens.is_empty()
            || r.cpu_ram[0xb5] as usize != score * 10
            || !String::from_utf8_lossy(&r.nametable[0x362..0x37e]).contains(caption)
            || r.max_nmi_cyc > 1700
        {
            return Err(format!(
                "Comet outcome {bits:03b} failed at {gate} with {route:?}, score {}, peak {}, {:?}",
                r.cpu_ram[0xb5],
                r.max_nmi_cyc,
                String::from_utf8_lossy(&r.nametable[0x362..0x37e])
            ));
        }
        for lane in 0..3 {
            let pos = 0x305 + 10 * lane;
            let tile = if bits & (1 << lane) != 0 { 0xd6 } else { 0xda };
            if r.nametable[pos..pos + 2] != [tile, tile + 1]
                || r.nametable[pos + 32..pos + 34] != [tile + 2, tile + 3]
            {
                return Err(format!("wrong bed for lane {lane}, outcome {bits:03b}"));
            }
        }
        route.push((340, 16));
        let fresh = play(rom, &route, 362, None)?;
        if fresh.cpu_ram[0xb5] != 0
            || fresh.cpu_ram[0x2c8] != 0
            || !(0..3).all(|i| fresh.nametable[0x305 + 10 * i] == 0xd2)
            || !String::from_utf8_lossy(&fresh.nametable[0x362..0x37e])
                .contains("BRING THE KITTENS HOME!")
        {
            return Err(format!("stale basket or score after {bits:03b}"));
        }
    }
    // B stops only the fragment. A pending radio toggle must not erase the rescue log.
    let canceled = play(rom, &[(132, 128), (140, 4), (182, 128), (190, 4), (232, 128), (378, 32), (413, 64)], 853, None)?;
    let screen = String::from_utf8_lossy(&canceled.nametable[..960]);
    if !canceled.saw_busy || !canceled.saw_cancel || !canceled.tokens.is_empty()
        || !["ALL HOME.", "SHIFT LOGGED.", "RADIO OFF", "ALL THREE ASLEEP BY DAWN."]
            .iter().all(|line| screen.contains(line))
    {
        return Err("lost rescue record after radio toggle and cancel".into());
    }
    println!("Comet gate cue, early input, withdrawal, eight outcomes and clean retries passed");
    Ok(())
}
pub fn check_comet_rescue(rom: &Path, reference: &mut IntTransformer) -> Result<(), String> {
    check_baskets(rom)?;
    // The launch frames come from the cartridge's own gate crossing.
    let fast = [(132, 128), (140, 4), (182, 128), (190, 4), (232, 128)];
    let mut near = fast[..4].to_vec();
    let trace = run_nes_rom(
        rom,
        RunConfig {
            max_frames: 310,
            pad_events: near
                .iter()
                .flat_map(|&(f, b)| [(f, b), (f + 2, 0)])
                .collect(),
            watch_ram: Some((0xb3, 0xb3)),
            ..Default::default()
        },
    )?;
    let last = trace
        .ram_writes
        .iter()
        .find(|&&(f, _, v)| f > 190 && v == 21)
        .ok_or("missing final gate column")?
        .0
        + 1;
    near.push((last, 128));
    for (route, suffix, close) in [(&fast[..], 403, false), (&near[..], 326, true)] {
        let r = play(rom, route, 6700, None)?;
        let receipts: Vec<_> = r.tokens.iter().map(|t| (t.pos, t.id, t.crc)).collect();
        let screen = String::from_utf8_lossy(&r.nametable[..960]);
        if receipts != reference.expected_tuples(&[1, suffix], 4)
            || r.cpu_ram[0xb5] != 30
            || !screen.contains("ALL HOME.")
            || screen.contains("LAST GATE!") != close
            || r.max_nmi_cyc > NTSC_VBLANK_BUDGET
        {
            return Err(format!(
                "Comet final approach on frame {}: close {close}, score {}, screen {screen}",
                route.last().unwrap().0,
                r.cpu_ram[0xb5]
            ));
        }
        let root = rom
            .parent()
            .and_then(Path::parent)
            .ok_or("missing cartridge build directory")?;
        let tok = crate::ref_model::Tokenizer::load(&root.join("models/tok512.bin"))?;
        let mut ids = vec![suffix];
        ids.extend(r.tokens.iter().map(|t| t.id as usize));
        let spoken = tok.decode_ids(&ids);
        let line = String::from_utf8_lossy(&r.nametable[0x283..0x29d]);
        if line.trim() != spoken.trim() {
            return Err(format!(
                "truncated Comet radio: expected {spoken:?}, saw {line:?}"
            ));
        }
        let mut authored = vec![(95, 32)];
        authored.extend_from_slice(route);
        let logged = play(rom, &authored, 340, None)?;
        if !logged.nametable[0x283..0x29d].starts_with(b"SHIFT LOGGED.")
            || !logged.tokens.is_empty()
        {
            return Err("truncated written Comet log".into());
        }
        println!(
            "[T2] Comet final approach frame {}, close {close}, 4/4 exact, {} peak NMI cycles",
            route.last().unwrap().0,
            r.max_nmi_cyc
        );
    }
    Ok(())
}

pub fn check_performance_cues(root: &Path) -> Result<(), String> {
    let radio = root.join("build/nowhere_am_sxrom.nes");
    for edition in 0..4 {
        // The octal editor advances by eight per Up. Only the topic bits
        // differ between editions 01, 17, 33 and 49.
        let mut buttons = vec![(205, 64)];
        buttons.extend((0..edition * 2).map(|i| (220 + i * 8, 8)));
        buttons.extend([(285, 128), (305, 144)]);
        let slot = play(&radio, &buttons, 1200, None)?;
        let lines = [
            "MAIL GOES BY FERRY.",
            "BELL FIXED BY NOON.",
            "BRIDGE STAYS GREEN.",
            "ROUTE 4 RUNS LATE.",
        ];
        let topic = edition as usize;
        let display = String::from_utf8_lossy(&slot.nametable[..960]);
        if slot.cpu_ram[0xb0] != 1 + 16 * edition as u8
            || slot.cpu_ram[0xb1..0xb3] != [1, 0]
            || slot.cpu_ram[0xb3] as usize != topic
            || !slot.saw_busy
            || !slot.saw_cancel
            || !slot.tokens.is_empty()
            || !display.contains(lines[topic])
            || display.contains(lines[(topic + 1) % 4])
            || slot.cpu_ram[0xb4] != 0
        {
            return Err(format!(
                "late radio edition {edition} lost its topic: {display}"
            ));
        }
    }
    for name in ["intermission_club_sxrom.nes", "intermission_club_mmc5.nes"] {
        let rom = root.join("build").join(name);
        for (taps, closer) in [
            (vec![(240, 136)], "THE TOAST BOWS."),
            (vec![(210, 32), (240, 136)], "BILL THE MIC."),
        ] {
            let show = play(&rom, &taps, 1300, None)?;
            if !show.saw_busy
                || !show.saw_cancel
                || !show.tokens.is_empty()
                || !String::from_utf8_lossy(&show.nametable[..960]).contains(closer)
                || show.max_nmi_cyc > NTSC_VBLANK_BUDGET
            {
                return Err(format!(
                    "{name} missed timed closer {closer}: {:?}, {:?}, cancelled {}",
                    String::from_utf8_lossy(&show.nametable[0x220..0x260]),
                    &show.cpu_ram[0x2c7..0x2c9],
                    show.saw_cancel
                ));
            }
        }
    }
    for (name, modifier, flag, expected) in [
        ("nowhere_am_sxrom", 16, 0xbf, 1),
        ("intermission_club_sxrom", 8, 0xb1, 0),
    ] {
        let r = run_nes_rom(
            &root.join(format!("build/{name}.nes")),
            RunConfig {
                max_frames: 1200,
                pad_events: vec![(220, modifier), (236, 128 | modifier), (240, 0)],
                ..Default::default()
            },
        )?;
        if !r.saw_busy || !r.saw_cancel || r.cpu_ram[flag] != expected || !r.tokens.is_empty() {
            return Err(format!(
                "{name} changed a setting before a held short-slot chord"
            ));
        }
    }
    for (name, modifier, addr, closer) in [
        ("nowhere_am_sxrom", 16, 0x2242, "[AUTH] MAIL GOES BY FERRY."),
        (
            "intermission_club_sxrom",
            8,
            0x2223,
            "[AUTH] THE TOAST BOWS.",
        ),
        (
            "intermission_club_mmc5",
            8,
            0x2223,
            "[AUTH] THE TOAST BOWS.",
        ),
    ] {
        let rom = root.join(format!("build/{name}.nes"));
        let late = run_nes_rom(
            &rom,
            RunConfig {
                max_frames: 1200,
                pad_events: vec![(240, 128 | modifier), (242, 0), (440, 64), (442, 0)],
                watch_nametable: vec![addr],
                ..Default::default()
            },
        )?;
        let first = late
            .tile_writes
            .iter()
            .find(|&&(_, a, v)| a == addr && v == b'[')
            .ok_or("deadline never printed its source")?
            .0;
        // The closer must hold its row until the player's B at frame 440. Each board has one
        // deterministic outcome: on SXROM the deadline cancel is still in flight, so B is
        // absorbed and the closer stays; the faster MMC5 cart is idle again, so B plays the
        // first house warm-up line as authored.
        let screen = String::from_utf8_lossy(&late.nametable[..960]).into_owned();
        let touched_early = late
            .tile_writes
            .iter()
            .any(|&(frame, a, _)| a == addr && frame > first && frame <= 440);
        let warm_up = name.starts_with("intermission_club") && screen.contains("[MIC] WHY DID 6502 BLUSH?");
        if !(419..=423).contains(&first) || touched_early || !(if name.contains("mmc5") { warm_up } else { screen.contains(closer) && !warm_up }) {
            let row = (usize::from(addr) - 0x2000) & !31;
            return Err(format!(
                "{name} changed or missed the booked closer on frame {first}; row now reads {:?}",
                String::from_utf8_lossy(&late.nametable[row..row + 32])
            ));
        }
        println!(
            "[T2] {name} confirmed at frame 240, authored closer visible on {first}, peak NMI {}",
            late.max_nmi_cyc
        );
    }
    let turtle = root.join("build/turtle_sxrom.nes");
    let r = run_nes_rom(
        &turtle,
        RunConfig {
            max_frames: 1200,
            record_apu: true,
            pad_events: vec![(215, 128), (217, 0), (400, 1), (402, 0)],
            ..Default::default()
        },
    )?;
    let tones: Vec<_> = r
        .apu_writes
        .iter()
        .filter(|e| e.0 > 420 && e.1 == 0x4006)
        .map(|e| e.2)
        .collect();
    if !tones.windows(2).any(|p| p == [0xd5, 0xfd])
        || !r.saw_busy
        || r.max_nmi_cyc > NTSC_VBLANK_BUDGET
    {
        return Err("pond lost its idle interval during inference".into());
    }
    Ok(())
}

pub fn check_radio(root: &Path) -> Result<(), String> {
    let rom = root.join("build/nowhere_am_sxrom.nes");
    let first = play(&rom, &[], 240, None)?;
    let second = saved_boot(&rom, &first.prg_ram, vec![], 240)?;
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
        (120, 128),
        (300, 1),
        (350, 1),
        (400, 8),
        (450, 2),
        (500, 8),
        (550, 4),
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
    let called = [(120, 128), (360, 32)];
    let visit = play(&rom, &called, 650, None)?;
    let drift = play(&rom, &[(120, 128)], 650, None)?;
    if visit.nametable[0x107..0x109]
        .iter()
        .any(|&id| !(0xd0..=0xd7).contains(&id))
        || visit.nametable[0x100..0x120] == drift.nametable[0x100..0x120]
        || visit.cpu_ram[0xb4] != 1
        || visit.cpu_ram[0xb5] != 1
    {
        return Err(format!(
            "called firefly did not visit the turtle: x {}, remaining {}, row {:?}",
            visit.cpu_ram[0x2c9],
            visit.cpu_ram[0x2cc],
            &visit.nametable[0x100..0x120]
        ));
    }
    let together = play(&rom,&[(120,128),(200,16),(285,128),(360,32)],650,None)?;
    let wings=&together.nametable[0x107..0x109];
    if !(wings==[0xd4,0xd5] || wings==[0xd6,0xd7]) ||
        &together.nametable[0x2c2..0x2ca]!=b"REED HOP" || together.cpu_ram[0xb5]!=1 {
        return Err("calling the firefly interrupted Reed Hop or its journal".into());
    }
    let finished = play(&rom, &called, 6500, None)?;
    if !finished
        .tokens
        .iter()
        .map(|t| (t.pos, t.id, t.crc))
        .eq(model.expected_tuples(&[1, 403], 4))
        || finished.max_nmi_cyc > NTSC_VBLANK_BUDGET
        || finished.cpu_ram[0x2cc] != 0
    {
        return Err("firefly visit interrupted the journal or never resumed drifting".into());
    }
    println!(
        "[T2] Called firefly, four exact journal tokens and CRCs, peak NMI {} cycles",
        finished.max_nmi_cyc
    );
    let begin = [(120, 128), (200, 16)];
    let jumping = [(120, 128), (200, 16), (285, 128)];
    let hit = play(&rom, &jumping, 310, None)?;
    let missed = play(&rom, &begin, 310, None)?;
    let label = 22 * 32 + 2;
    if hit.nametable[label..label + 8] != *b"REED HOP"
        || &hit.nametable[label + 25..label + 27] != b"01"
        || &missed.nametable[label + 25..label + 27] != b"00"
        || missed.cpu_ram[0x2c7] != 1
        || hit.cpu_ram[0x2c7] != 0
    {
        return Err(format!(
            "hop timing failed: {:?}/{:?}",
            &hit.cpu_ram[0x2c1..0x2c8],
            &missed.cpu_ram[0x2c1..0x2c8]
        ));
    }
    let mut noisy = jumping.to_vec();
    for frame in (206..305).step_by(3) {
        if (frame as i32 - 285).abs() > 3 {
            noisy.push((frame, if frame % 2 == 0 { 1 } else { 2 }));
        }
    }
    noisy.sort_by_key(|tap| tap.0);
    let crowded = play(&rom, &noisy, 310, None)?;
    let airborne = play(&rom, &jumping, 291, None)?;
    if crowded.nametable[label..label + 27] != hit.nametable[label..label + 27]
        || crowded.cpu_ram[0xb0] != hit.cpu_ram[0xb0]
        || airborne.nametable[0x2ad] != 0xa7
    {
        return Err("directional input displaced the hop or hid the airborne turtle".into());
    }
    for (name, actions, end, expected_emits) in [
        ("finish", jumping.to_vec(), 6500, 4),
        (
            "leave",
            vec![(120, 128), (200, 16), (285, 128), (296, 16)],
            360,
            0,
        ),
        (
            "cancel",
            vec![(120, 128), (200, 16), (285, 128), (296, 64)],
            1300,
            0,
        ),
    ] {
        let run = play(&rom, &actions, end, None)?;
        let ordinary = if name == "cancel" {
            vec![(120, 128), (296, 64)]
        } else {
            vec![(120, 128)]
        };
        let baseline = play(&rom, &ordinary, end, None)?;
        if run.prg_ram[0xf80..0xf8c] != baseline.prg_ram[0xf80..0xf8c] || run.nametable[0x2ad] != 32
        {
            return Err(format!(
                "reed hop {name} changed the save record or left an airborne turtle"
            ));
        }
        if name != "leave" {
            let transition = run_nes_rom(
                &rom,
                RunConfig {
                    max_frames: end,
                    watch_ram: Some((0xb5, 0xb5)),
                    pad_events: actions
                        .iter()
                        .flat_map(|&(f, k)| [(f, k), (f + 2, 0)])
                        .collect(),
                    ..Default::default()
                },
            )?;
            let closed = transition
                .ram_writes
                .iter()
                .rev()
                .find(|w| w.2 == 0)
                .ok_or("missing journal close")?
                .0;
            let mut late = actions.clone();
            late.push((closed + 1, 144)); // Start and A belong to the outgoing screen.
            let guarded = play(&rom, &late, end, None)?;
            if guarded.cpu_ram[0xb5] != 0
                || guarded.cpu_ram[0xb1] != baseline.cpu_ram[0xb1]
                || guarded.prg_ram[0xf80..0xf8c] != baseline.prg_ram[0xf80..0xf8c]
            {
                return Err(format!(
                    "old controls escaped the {name} handoff at {closed}"
                ));
            }
        }
        if run.cpu_ram[0x2c1] != 0
            || run.nametable[label..label + 28].iter().any(|&b| b != 32)
            || run.saw_cancel != (name == "cancel")
            || run.tokens.len() != expected_emits
            || run.max_nmi_cyc > NTSC_VBLANK_BUDGET
        {
            return Err(format!(
                "reed hop failed to {name}: busy {}, tokens {}, cancel {}, peak {}",
                run.cpu_ram[0xb5],
                run.tokens.len(),
                run.saw_cancel,
                run.max_nmi_cyc
            ));
        }
        if name == "finish"
            && !run
                .tokens
                .iter()
                .map(|t| (t.pos, t.id, t.crc))
                .eq(model.expected_tuples(&[1, 403], 4))
        {
            return Err("reed hop changed the narrator's tokens".into());
        }
        println!(
            "[T2] TURTLE reed hop {name}: {} tokens, peak NMI {} cycles",
            run.tokens.len(),
            run.max_nmi_cyc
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
    cancel.push((600, 64));
    let c = play(&rom, &cancel, 1300, None)?;
    if !c.saw_cancel || !c.tokens.is_empty() || c.prg_ram[0xf84..0xf89] != [1, 4, 2, 2, 1] {
        return Err("TURTLE cancellation lost live movement".into());
    }
    println!(
        "[T2] Six pond actions during inference, 4/4 exact journal tokens, worst NMI {} cycles",
        r.max_nmi_cyc
    );
    Ok(())
}

/// Build a valid checksummed TR01 battery-RAM image. On cold boot, `tr_sram_load`
/// increments `day` by 1 (wrapping 99 -> 1), so pass `day - 1` when targeting
/// `day >= 2` on the next boot.
fn make_turtle_sram(day: u8, x: u8, steps: u8, clover: u8, model_on: u8) -> Vec<u8> {
    let mut sram = vec![0u8; 32 * 1024];
    let base = 0x0f80;
    sram[base..base + 4].copy_from_slice(b"TR01");
    sram[base + 4] = day;
    sram[base + 5] = x;
    sram[base + 6] = steps;
    sram[base + 7] = clover;
    sram[base + 8] = model_on;
    sram[base + 9] = 1; // TOKENS4NES_ABI_VER
    let crc = crate::convert::crc16_ccitt(&sram[base..base + 10], 0xffff);
    sram[base + 10..base + 12].copy_from_slice(&crc.to_le_bytes());
    sram
}

/// Verify #131: Moss's thought is conditioned strictly on saved TR01 facts
/// (day, clovers, steps), shows the verified TR01 fact line under the thought,
/// matches the host integer reference at T2 on both SXROM and MMC5 across all
/// 8 fact combinations, and changes on all 12 single-fact minimal pairs.
pub fn check_turtle_grounded(root: &Path, model: &mut IntTransformer) -> Result<(), String> {
    const STARTERS: [usize; 8] = [403, 385, 291, 317, 326, 338, 342, 405];
    let roms = [
        ("SXROM", root.join("build/turtle_sxrom.nes")),
        ("MMC5", root.join("build/turtle_mmc5.nes")),
    ];
    let mut live_thoughts: [Vec<u16>; 8] = Default::default();
    let mut worst_nmi = 0u64;

    for (board, rom) in &roms {
        if !rom.exists() {
            return Err(format!("missing TURTLE {board} ROM at {}", rom.display()));
        }
        for idx in 0..8usize {
            let day_b = (idx >> 2) & 1;
            let clover_b = (idx >> 1) & 1;
            let steps_b = idx & 1;

            // Reach the exact saved TR01 state via cold boot (+ pad actions for day 1).
            let (sram_in, mut taps, exp_day, exp_steps, exp_clover) = if day_b == 0 {
                let mut t = Vec::new();
                let mut f = 120u32;
                let steps = if steps_b == 1 { 2u8 } else { 0u8 };
                let clover = if clover_b == 1 { 1u8 } else { 0u8 };
                for _ in 0..steps {
                    t.push((f, 0x01)); // Right
                    f += 15;
                }
                for _ in 0..clover {
                    t.push((f, 0x08)); // Up (nibble clover)
                    f += 15;
                }
                t.push((f + 10, 0x80)); // A (ponder)
                (None, t, 1u8, steps, clover)
            } else {
                let steps = if steps_b == 1 { 3u8 } else { 1u8 };
                let clover = if clover_b == 1 { 2u8 } else { 0u8 };
                // Stored day=1 advances to day=2 on cold boot.
                let sram = make_turtle_sram(1, 3, steps, clover, 1);
                (Some(sram), vec![(120, 0x80)], 2u8, steps, clover)
            };

            let expected = model.expected_tuples(&[1, STARTERS[idx]], 4);
            let run = play(rom, &taps, 6500, sram_in)?;
            let got: Vec<_> = run.tokens.iter().map(|t| (t.pos, t.id, t.crc)).collect();
            if got != expected {
                return Err(format!(
                    "TURTLE {board} fact idx {idx} (day={exp_day} st={exp_steps} cl={exp_clover}) T2 mismatch: got {got:?}, expected {expected:?}"
                ));
            }
            worst_nmi = worst_nmi.max(run.max_nmi_cyc);
            if run.max_nmi_cyc > NTSC_VBLANK_BUDGET {
                return Err(format!(
                    "TURTLE {board} fact idx {idx} exceeded VBlank budget: {} cyc",
                    run.max_nmi_cyc
                ));
            }
            let fact_row = String::from_utf8_lossy(&run.nametable[20 * 32 + 2..20 * 32 + 28]);
            let want_fact = format!(
                "MEM: DAY {:02}  ST {:02}  CL {:02} ",
                exp_day, exp_steps, exp_clover
            );
            if fact_row != want_fact {
                return Err(format!(
                    "TURTLE {board} fact idx {idx} row 20 mismatch: got '{fact_row}', want '{want_fact}'"
                ));
            }
            // Verify saved TR01 fields match what is displayed on the fact line.
            if &run.prg_ram[0x0f80..0x0f84] != b"TR01"
                || run.prg_ram[0x0f84] != exp_day
                || run.prg_ram[0x0f86] != exp_steps
                || run.prg_ram[0x0f87] != exp_clover
            {
                return Err(format!(
                    "TURTLE {board} fact idx {idx} TR01 SRAM diverged from displayed fact line"
                ));
            }
            if *board == "SXROM" {
                live_thoughts[idx] = run.tokens.iter().map(|t| t.id).collect();
            }

            // Cold-boot / volatile-state invariance check on idx=5 (Day 2, 0 clv, 3 stp):
            // tucking into the shell (DOWN, volatile RAM only) must not alter prompt, tokens, or fact line.
            if idx == 5 {
                let sram_tuck = make_turtle_sram(1, 3, 3, 0, 1);
                taps = vec![(120, 0x04), (140, 0x80)]; // DOWN (tuck) then A (ponder)
                let tucked = play(rom, &taps, 6500, Some(sram_tuck))?;
                let got_tuck: Vec<_> = tucked.tokens.iter().map(|t| (t.pos, t.id, t.crc)).collect();
                let fact_tuck =
                    String::from_utf8_lossy(&tucked.nametable[20 * 32 + 2..20 * 32 + 28]);
                if got_tuck != expected || fact_tuck != want_fact {
                    return Err(format!(
                        "TURTLE {board} volatile tuck state altered grounded thought or fact line"
                    ));
                }
            }
        }

        // Authored fallback + B-cancel check on MMC5 as well.
        if *board == "MMC5" {
            let sram_off = make_turtle_sram(1, 3, 2, 1, 0);
            let auth = play(rom, &[(120, 0x80)], 300, Some(sram_off))?;
            let row_t = String::from_utf8_lossy(&auth.nametable[19 * 32 + 2..19 * 32 + 28]);
            let row_f = String::from_utf8_lossy(&auth.nametable[20 * 32 + 2..20 * 32 + 28]);
            if !row_t.contains("POND LOOKS COZY") || row_f != "MEM: DAY 02  ST 02  CL 01 " {
                return Err(format!(
                    "TURTLE MMC5 authored fallback check failed: thought='{row_t}' fact='{row_f}'"
                ));
            }
            let cancel = play(rom, &[(120, 0x80), (165, 0x40)], 600, None)?;
            let row_c = String::from_utf8_lossy(&cancel.nametable[19 * 32 + 2..19 * 32 + 28]);
            if !row_c.contains("THOUGHT CANCELLED") || !cancel.tokens.is_empty() {
                return Err(format!(
                    "TURTLE MMC5 B-cancel check failed: row='{row_c}', tokens={}",
                    cancel.tokens.len()
                ));
            }
        }
    }

    // Minimal pairs: flip exactly one saved fact bit (12 undirected pairs across the 3-cube).
    let mut changed = 0usize;
    let mut total = 0usize;
    for a in 0..8usize {
        for bit in 0..3usize {
            let b = a ^ (1 << bit);
            if a < b {
                total += 1;
                if live_thoughts[a] != live_thoughts[b] {
                    changed += 1;
                }
            }
        }
    }
    if changed != total {
        return Err(format!(
            "TURTLE minimal pairs: only {changed}/{total} single-fact flips changed the thought"
        ));
    }
    println!(
        "[T2] TURTLE grounded TR01 facts: 8/8 SXROM + 8/8 MMC5 exact, {changed}/{total} minimal pairs distinct (vs 12/12 authored fact table), peak NMI {worst_nmi} cyc"
    );
    Ok(())
}

fn check_village_power_cut(rom: &Path, saved: &[u8]) -> Result<(), String> {
    let change = run_nes_rom(
        rom,
        RunConfig {
            max_frames: 250,
            pad_events: vec![(204, 1), (206, 0), (211, 1), (213, 0), (220, 64), (222, 0)],
            sram_in: Some(saved.to_vec()),
            watch_ram: Some((0x6f80, 0x6f99)),
            ..Default::default()
        },
    )?;
    let writes: Vec<_> = change
        .ram_writes
        .into_iter()
        .filter(|w| w.0 >= 220)
        .collect();
    let old = &saved[0xf80..0xf8a];
    let new = &change.prg_ram[0xf80..0xf8a];
    if old[4] == new[4] || writes.len() != 24 {
        return Err(format!(
            "missing Low Water transaction ({} writes)",
            writes.len()
        ));
    }
    let mut cut = saved.to_vec();
    let mut committed = false;
    for (i, (_, addr, byte)) in writes.into_iter().enumerate() {
        cut[usize::from(addr - 0x6000)] = byte;
        committed |= addr == 0x6f8a && byte == 0xa6;
        let recovered = play(rom, &[], 210, Some(cut.clone()))?;
        let expected = if committed { new } else { old };
        if &recovered.prg_ram[0xf80..0xf8a] != expected
            || recovered.cpu_ram[0xb1] != expected[4]
            || recovered.cpu_ram[0xbd] != expected[6]
        {
            return Err(format!(
                "Low Water lost its world after SRAM write {}",
                i + 1
            ));
        }
    }
    Ok(())
}

// Only neighbors heard before the gate can help on the other shore.
fn check_village_story(rom: &Path) -> Result<(), String> {
    for heard in 0..4 {
        let mut walk = Vec::new();
        let inspect = |pad: &[(u32, u8)], frame, save, first: &str, last: &str| {
            let run = play(rom, pad, frame, save)?;
            if !run.nametable[0x1e2..0x1fe].starts_with(first.as_bytes())
                || !run.nametable[0x222..0x23e].starts_with(last.as_bytes())
                || run.max_nmi_cyc > NTSC_VBLANK_BUDGET
            {
                return Err(format!(
                    "{}: neighbors {heard}, expected {first} / {last}, got {} / {}",
                    rom.display(),
                    String::from_utf8_lossy(&run.nametable[0x1e2..0x1fe]),
                    String::from_utf8_lossy(&run.nametable[0x222..0x23e])
                ));
            }
            Ok(run.prg_ram)
        };
        if heard & 1 != 0 {
            walk.push((210, 128));
        }
        walk.push((230, 1));
        if heard & 2 != 0 {
            walk.push((250, 128));
        }
        let (line, hint) = [
            ("KIDS WAIT", "A: HEAR BOTH"),
            ("FERRYMAN: BRING", "TALK TO THE KEEPER"),
            ("KEEPER: OUR WINTER FOOD", "TALK TO FERRYMAN"),
            ("ONE TIDE. TWO PROMISES.", "THEN LIGHT"),
        ][heard];
        inspect(&walk, 265, None, line, hint)?;
        walk.push((270, 1));
        for (gate, result, target) in [
            (128, "THE FERRY BRINGS", "BEDS"),
            (64, "THE SEEDS WILL", "DOCK"),
        ] {
            let mut route = walk.clone();
            route.push((290, gate));
            inspect(
                &route,
                310,
                None,
                result,
                &format!("SET LAMP WITH B AT THE {target}."),
            )?;
            route.push((315, 2));
            for site in [1, 0] {
                let mut taps = route.clone();
                if site == 0 {
                    taps.push((335, 2));
                }
                taps.extend([(355, 128), (375, 64)]);
                let (line, ending) = match (heard, gate, site) {
                    (3, 128, 1) => ("THE KIDS HELP DIG", "WE FIND ONE DRY SEED JAR!"),
                    (3, 64, 0) => ("KEEPER: I KNOW", "BY LAMP WE WALK THEM HOME."),
                    (_, 128, 0) => ("THE KIDS LAND BY", "SALT CLAIMS"),
                    (_, 128, 1) => ("THE KIDS LAND IN", "WE SEARCH"),
                    (_, 64, 0) => ("THE BOAT SITS", "A LIT PATH"),
                    _ => ("THE KIDS WAIT", "WE PLANT"),
                };
                let saved = inspect(&taps, 400, None, line, ending)?;
                inspect(&[], 240, Some(saved), line, ending)?;
            }
        }
    }
    Ok(())
}
fn check_night_run(rom: &Path) -> Result<(), String> {
    let mut tones = BTreeSet::new();
    let mut maps = BTreeSet::new();
    for (gate, choice, moves, flags, line, note) in [
        (128, 64, &[64, 128, 1][..], 0x47, "HALF A JAR", 0x7d),
        (128, 128, &[128, 1][..], 0xc7, "ROWED HOME BY EAR", 0x52),
        (64, 64, &[128, 1, 64][..], 0xc7, "WALKED UNTIL DAWN", 0xe1),
        (64, 128, &[1, 64][..], 0x47, "SOWED HALF A ROW", 0xbe),
    ] {
        let mut taps = vec![(210,32), (230,128), (250,1), (270,128), (290,1), (310,gate)];
        let before = play(rom, &taps, 330, None)?;
        taps.extend([(340,8), (360,choice), (380,2)]);
        let retry = play(rom, &taps, 440, None)?;
        let mut leave = taps.clone();
        leave.push((450,4));
        let back = play(rom, &leave, 480, None)?;
        if !String::from_utf8_lossy(&retry.nametable[..960]).contains("TRY THAT AGAIN")
            || retry.cpu_ram[0xbf] == 0 || back.cpu_ram[0xbf] != 0
            || before.nametable != back.nametable
            || before.prg_ram != back.prg_ram || retry.prg_ram != before.prg_ram
        {
            return Err(format!("{}: retry or retreat changed the village", rom.display()));
        }
        for (i, &key) in moves.iter().enumerate() {
            taps.push((460 + 20 * i as u32, key));
        }
        let end = run_nes_rom(rom, RunConfig {
            pad_events: taps.iter().flat_map(|&(f, k)| [(f, k), (f + 2, 0)]).collect(),
            max_frames: 550,
            record_apu: true,
            ..Default::default()
        })?;
        let cold = play(rom, &[], 220, Some(end.prg_ram.clone()))?;
        for result in [&end, &cold] {
            if result.cpu_ram[0xbd] != flags || result.cpu_ram[0xb2] != 0
                || result.cpu_ram[0xbf] != 0 || result.saw_busy || !result.tokens.is_empty()
                || result.max_nmi_cyc > NTSC_VBLANK_BUDGET
                || !String::from_utf8_lossy(&result.nametable[0x1e2..0x23e]).contains(line)
            {
                return Err(format!("{}: night run missing {line}, flags {:02x}",rom.display(),result.cpu_ram[0xbd]));
            }
        }
        let last = end.apu_writes.iter().rev().find(|w| w.1 == 0x4002).map(|w| w.2);
        if last != Some(note) || !tones.insert(note) || !maps.insert(cold.nametable[160..224].to_vec()) {
            return Err(format!("{}: night run {line} map or chime mismatch {last:?}",rom.display()));
        }
        let moved = play(rom, &[(210,64)], 240, Some(end.prg_ram))?;
        if moved.cpu_ram[0xbd] & 4 != 0 {
            return Err("old delivery survived changing the lamp".into());
        }
    }
    println!("{}: four night crossings, retry, retreat, maps, chimes and reloads passed",rom.display());
    Ok(())
}

pub fn check_village(root: &Path, model: &mut IntTransformer) -> Result<(), String> {
    for mapper in ["sxrom", "mmc5"] {
        check_night_run(&root.join(format!("build/low_water_{mapper}.nes")))?;
        check_village_story(&root.join(format!("build/low_water_{mapper}.nes")))?;
    }
    let rom = root.join("build/low_water_sxrom.nes");
    let mut maps = BTreeSet::new();
    for (gate, site, token, fact) in [
        (128, 0, 385, "FERRY BY LAMPLIGHT"),
        (64, 0, 326, "DOCK LIT, BEDS SAFE"),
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
        if gate == 128 && site == 0 {
            for board in [&rom, &root.join("build/low_water_mmc5.nes")] {
                let cold = saved_boot(board, &saved, vec![], 240)?;
                if cold.prg_ram[0xf80..0xf8a] != saved[0xf80..0xf8a] {
                    return Err(format!("{}: cold boot lost village history",board.display()));
                }
            }
            check_village_power_cut(&rom, &saved)?;
            // Verify on-cartridge LW_CARD_V1 look-back state card (DOWN = 4, #128) on both mappers.
            for board in [&rom, &root.join("build/low_water_mmc5.nes")] {
                let card_init = play(board, &[(220, 4)], 250, None)?;
                if !card_init.nametable[0x1a2..0x1be].starts_with(b"CARD V1 JAMMED LAMP:NONE")
                    || !card_init.nametable[0x1e2..0x1fe].starts_with(b"WIT:NONE  6502 FLAGS ONLY")
                    || card_init.max_nmi_cyc > NTSC_VBLANK_BUDGET
                {
                    return Err(format!(
                        "{}: initial LW_CARD_V1 state card mismatch",
                        board.display()
                    ));
                }
                let card_saved = play(board, &[(220, 4)], 250, Some(saved.clone()))?;
                if !card_saved.nametable[0x1a2..0x1be].starts_with(b"CARD V1 FERRY  LAMP:DOCK")
                    || !card_saved.nametable[0x1e2..0x1fe].starts_with(b"WIT:NONE  6502 FLAGS ONLY")
                    || card_saved.max_nmi_cyc > NTSC_VBLANK_BUDGET
                {
                    return Err(format!(
                        "{}: saved LW_CARD_V1 state card mismatch",
                        board.display()
                    ));
                }
            }
        }
        let worker = if gate == 128 { 0 } else { 1 };
        for location in 0..4 {
            let head = 0xe2 + location * 7 + 3;
            if (world.nametable[head] == 0xfc) != (location == worker)
                || (world.nametable[head + 32] == 0xfd) != (location == worker)
            {
                return Err(format!(
                    "gate worker posted to the wrong site in history {gate}/{site}"
                ));
            }
        }
        let witness = match (gate, site) {
            (128, 0) => ["A LAMP GUIDES THE FERRY.", "KEEPER: BY MOONLIGHT THEN."],
            (128, 1) => ["BOATMAN: ROW BY MOONLIGHT.", "A LAMP WARMS THE SEEDLINGS."],
            (64, 0) => ["I LIGHT AN EMPTY LANDING.", "WE SOW UNDER THE MOON."],
            _ => ["EMPTY QUAY. I WALK HOME.", "WE SOW ANOTHER LIT ROW."],
        };
        let walk = [(220, 1), (233, 2), (246, 1)];
        for visit in 0..4 {
            let seen = play(&rom, &walk[..visit], 270, Some(saved.clone()))?;
            if !seen.nametable[0x1a2..0x1be].starts_with(witness[visit % 2].as_bytes())
                || saved[0xf80..0xf8a] != seen.prg_ram[0xf80..0xf8a]
                || seen.max_nmi_cyc > NTSC_VBLANK_BUDGET
            {
                return Err(format!(
                    "Low Water {gate}/{site} wrong witness on visit {visit}"
                ));
            }
        }
        if gate == 128 && site == 0 {
            let mut witnessed = vec![(195, 128)];
            witnessed.extend_from_slice(&setup);
            let early = play(&rom, &witnessed, 345, None)?;
            let remembered = play(&rom, &[], 250, Some(early.prg_ram))?;
            let late = play(&rom, &[(220, 128)], 250, Some(saved.clone()))?;
            if !remembered.nametable[0x1a2..0x1be].starts_with(b"BACK! OUR FERRY HAS A LIGHT.")
                || late.prg_ram[0xf86] & 1 != 0
                || !late.nametable[0x1a2..0x1be].starts_with(witness[0].as_bytes())
            {
                return Err("village confused a pre-gate conversation with a later visit".into());
            }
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
            .ne(want)
        {
            return Err(format!("legacy village without lamp diverged for {cue}"));
        }
    }
    Ok(())
}
