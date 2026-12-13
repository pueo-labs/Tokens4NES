use crate::nes_emu::{NTSC_VBLANK_BUDGET, RunConfig, RunResult, run_nes_rom};
use crate::nes2::sha256_hex;
use crate::ref_model::IntTransformer;
use std::{fmt::Write, fs, path::Path};

fn play(rom: &Path, frames: u32, taps: &[(u32, u8)]) -> Result<RunResult, String> {
    let r = run_nes_rom(
        rom,
        RunConfig {
            max_frames: frames,
            record_apu: true,
            watch_ram: Some((0x200, 0x279)),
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
    crate::nes_emu::gallery::second_shift_reset(rom, &first)?;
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

fn check_model_songs(
    rom: &Path,
    oracle: &mut IntTransformer,
    doc: &mut String,
) -> Result<(), String> {
    let rules = play(rom, 2300, &[])?;
    let downbeat = |result: &RunResult| result.ram_writes.iter()
        .find(|&&(_, address, value)| address == 0x264 && value == 1)
        .map(|event| event.0).ok_or("missing first downbeat");
    let rules_start = downbeat(&rules)?;
    let mut tracks = vec![rules.apu_writes.iter()
        .filter(|e| e.0 >= rules_start && e.0 <= rules_start + 1792)
        .map(|e| (e.0 - rules_start, e.1, e.2)).collect()];
    for (label, button, brief) in [("space", 2, 353), ("lift", 1, 350)] {
        let mut history = vec![1, 399, brief];
        let mut expected = Vec::new();
        let mut crc = 0xffff;
        oracle.reset_cache();
        for pos in 0..4 {
            let logits = oracle.forward(history[pos], pos, None);
            if pos < 2 {
                continue;
            }
            let mut best = 426;
            for id in [350, 353, 269] {
                if logits[id] > logits[best] {
                    best = id;
                }
            }
            crc = crate::ref_model::crc16_update_token(crc, best as u16);
            expected.push((pos, best as u16, crc, [426, 350, 353, 269].map(|id| logits[id])));
            history.push(best);
        }
        let take = play(rom, 7800, &[(230, button)])?;
        let got: Vec<_> = take.tokens.iter().map(|t| (t.pos, t.id, t.crc, t.head_scratch)).collect();
        let returns: Vec<_> = take
            .ram_writes
            .iter()
            .filter(|&&(_, a, v)| a == 0x279 && v == 1)
            .collect();
        let ends: Vec<_> = take
            .ram_writes
            .iter()
            .filter(|&&(_, a, v)| a == 0x265 && v == 1)
            .collect();
        if got != expected || ends.len() != 2 || returns.len() != 1 || take.cpu_ram[0x271] != 1 {
            return Err(format!(
                "{label} expected {expected:?}, got {got:?} ends={ends:?} returns={returns:?} state={:?}",
                &take.cpu_ram[0x26e..0x27a]
            ));
        }
        let start = take
            .ram_writes
            .iter()
            .find(|&&(f, a, v)| f > ends[0].0 && a == 0x264 && v == 1)
            .ok_or("model song never started")?
            .0;
        let end = ends[1].0;
        let audio: Vec<_> = take
            .apu_writes
            .iter()
            .filter(|e| e.0 >= start && e.0 <= end)
            .map(|&(f, a, v)| (f - start, a, v))
            .collect();
        if end - start != 1792 || take.apu_writes.iter().any(|e| e.0 > end) {
            return Err("model take did not finish sixteen bars in silence".into());
        }
        writeln!(doc,"The {label} draft scored {:?} against the stock full head at T2. A new take started at frame {start}, applied both operations at frame {} and finished at {end}. Peak NMI was {} cycles. Relative APU hash: `{}`.",history[3..].to_vec(),returns[0].0,take.max_nmi_cyc,digest(&audio)).unwrap();
        tracks.push(audio);
    }
    let locked = |events: &Vec<(u32, u16, u8)>| {
        events
            .iter()
            .copied()
            .filter(|e| !(0x4004..=0x4007).contains(&e.1))
            .collect::<Vec<_>>()
    };
    if tracks[1] == tracks[2] || tracks[1..].iter().any(|t| locked(t) != locked(&tracks[0])) {
        return Err("intent failed to change only the answer lane".into());
    }
    let changed = play(rom, 7500, &[(230, 1), (750, 2)])?;
    let changed_ids: Vec<_> = changed.tokens.iter().map(|t| t.id).collect();
    if changed_ids != [353, 353] || changed.cpu_ram[0x279] != 1 || !changed.saw_cancel {
        return Err(format!(
            "replacement brief leaked old work: {changed_ids:?}"
        ));
    }
    let pinned = play(rom, 7500, &[(230, 1), (750, 0x28), (950, 0x28)])?;
    if !pinned.saw_cancel || pinned.cpu_ram[0x279] != 0 || !pinned.tokens.is_empty() {
        return Err("unpin resurrected a revoked draft".into());
    }
    let baseline = play(rom, 7800, &[(230, 1)])?;
    let commit = baseline
        .ram_writes
        .iter()
        .find(|(_, a, v)| *a == 0x279 && *v == 1)
        .ok_or("missing accepted edit")?
        .0;
    let before = play(rom, commit - 1, &[(230, 1)])?;
    let undone = play(rom, commit + 114, &[(230, 1), (commit + 10, 64), (commit + 16, 64)])?;
    // The authored return restores 11 and 15 to notes 5 and 8 before the draft is applied.
    if undone.cpu_ram[0x279] != 0
        || undone.cpu_ram[0x219] != before.cpu_ram[0x219]
        || undone.cpu_ram[0x21b] != 5
        || undone.cpu_ram[0x21d] != before.cpu_ram[0x21d]
        || undone.cpu_ram[0x21f] != 8
    {
        return Err("revert failed to restore the four pre-edit offbeats".into());
    }
    let draft_ready = baseline.ram_writes.iter()
        .find(|&&(_, a, v)| a == 0x270 && v == 1)
        .ok_or("missing publication of draft")?.0;
    for button in [0x40, 0x28] {
        let denied = play(rom, 6400, &[(230, 1), (draft_ready, button)])?;
        let starts = denied.ram_writes.iter().filter(|&&(_, a, v)| a == 0x264 && v == 1).count();
        if starts != 1 || denied.cpu_ram[0x271] != 0 || denied.cpu_ram[0x279] != 0 {
            return Err(format!("control {button} at publication admitted an obsolete take"));
        }
    }
    let concurrent_replay = play(rom, 8500, &[(230, 1), (draft_ready + 1, 128)])?;
    if concurrent_replay.ram_writes.iter().filter(|&&(_, a, v)| a == 0x265 && v == 1).count() != 2 {
        return Err("replay at admission queued a third performance".into());
    }
    let mut wrap: Vec<_> = (0..255).map(|i| (230 + 4*i, 64)).collect();
    wrap.push((1250, 1));
    let wrapped = play(rom, 7800, &wrap)?;
    if wrapped.tokens.iter().map(|t| t.id).collect::<Vec<_>>() != [269, 353] || wrapped.cpu_ram[0x279] != 1 {
        return Err("idle cancellation wrap suppressed a new lift request".into());
    }
    let late_bar = commit + 5 * 112;
    let reference = play(rom, rules_start + 14 * 112 + 4, &[])?;
    let restored = play(rom, late_bar + 116, &[(230, 1), (late_bar + 5, 64)])?;
    if restored.cpu_ram[0x210..0x220] != reference.cpu_ram[0x210..0x220] {
        return Err(format!("late revert at {}: {:?} versus {:?}, bars {}, {}, accepted {}", late_bar, &restored.cpu_ram[0x210..0x220], &reference.cpu_ram[0x210..0x220], restored.cpu_ram[0x264],reference.cpu_ram[0x264],restored.cpu_ram[0x279]));
    }
    let cancel = play(rom, 7000, &[(230, 1), (800, 64)])?;
    if !cancel.saw_cancel || cancel.cpu_ram[0x279] != 0 || cancel.cpu_ram[0x271] != 0 {
        return Err("cancel kept an obsolete draft".into());
    }
    Ok(())
}

fn check_new_hooks(
    rom: &Path,
    oracle: &mut IntTransformer,
    doc: &mut String,
) -> Result<(), String> {
    // These two playable hooks were absent from the initial rise-only brief.
    for (name, select, first, answer, token) in
        [("descending", 4, 10, 4, 376), ("repeated", 8, 6, 6, 399)]
    {
        let rules = play(rom, 9000, &[(2400, select), (2450, 128)])?;
        if [rules.cpu_ram[0x200], rules.cpu_ram[0x202]] != [first, answer] {
            return Err("hook selection did not survive replay".into());
        }
        for (label, button, brief) in [("space", 2, 353), ("lift", 1, 350)] {
            let model = play(rom, 11000, &[(2400, select), (2450, button)])?;
            let mut ids = vec![1, token, brief];
            let mut expected = Vec::new();
            let mut crc = 0xffff;
            oracle.reset_cache();
            for pos in 0..4 {
                let logits = oracle.forward(ids[pos], pos, None);
                if pos < 2 {
                    continue;
                }
                let mut best = 426;
                for id in [350, 353, 269] {
                    if logits[id] > logits[best] {
                        best = id;
                    }
                }
                crc = crate::ref_model::crc16_update_token(crc, best as u16);
                expected.push((
                    pos,
                    best as u16,
                    crc,
                    [426, 350, 353, 269].map(|i| logits[i]),
                ));
                ids.push(best);
            }
            let song = |r: &RunResult| -> Result<(u32, Vec<_>), String> {
                let start = r
                    .ram_writes
                    .iter()
                    .find(|&&(f, a, v)| f > 2400 && a == 0x264 && v == 1)
                    .ok_or("no second performance")?
                    .0;
                let end = r
                    .ram_writes
                    .iter()
                    .find(|&&(f, a, v)| f > start && a == 0x265 && v == 1)
                    .ok_or("missing downbeat seventeen")?
                    .0;
                if end - start != 1792 {
                    return Err("extended hook changed the song clock".into());
                }
                Ok((
                    start,
                    r.apu_writes
                        .iter()
                        .filter(|e| e.0 >= start && e.0 <= end)
                        .map(|e| (e.0 - start, e.1, e.2))
                        .collect::<Vec<_>>(),
                ))
            };
            let (_, rule_track) = song(&rules)?;
            let (start, model_track) = song(&model)?;
            let locked = |track: &[(u32, u16, u8)]| {
                track
                    .iter()
                    .copied()
                    .filter(|e| !(0x4004..=0x4007).contains(&e.1))
                    .collect::<Vec<_>>()
            };
            let got: Vec<_> = model
                .tokens
                .iter()
                .map(|t| (t.pos, t.id, t.crc, t.head_scratch))
                .collect();
            let coda_slot = if ids[4] == 269 { 13 } else { 15 };
            if got != expected
                || locked(&model_track) != locked(&rule_track)
                || model.cpu_ram[0x279] != 1
                || (ids[4] != 426 && model.cpu_ram[0x210 + coda_slot] != first)
            {
                return Err(format!(
                    "{name} {label} lost its motif, timing or model receipt"
                ));
            }
            writeln!(doc,"The {name} hook ({first} to {answer}) with {label} returned {:?} at T2. Its sixteen-bar take began on frame {start}, peaked at {} NMI cycles and has APU hash `{}`. The other three voices matched their rules take.",&ids[3..],model.max_nmi_cyc,digest(&model_track)).unwrap();
        }
    }
    let switched = play(rom, 11000, &[(2400, 4), (2450, 1), (2700, 4), (2780, 2)])?;
    let switched_ids: Vec<_> = switched.tokens.iter().map(|t| t.id).collect();
    if !switched.saw_cancel
        || switched_ids != [353, 353]
        || switched.cpu_ram[0x279] != 1
        || switched.cpu_ram[0x200] != 6
        || switched.cpu_ram[0x21f] != 6
    {
        return Err(format!(
            "replacement hook retained an earlier producer edit: {switched_ids:?}, {:?}, {:?}",
            &switched.cpu_ram[0x200..0x204],
            &switched.cpu_ram[0x21d..0x220]
        ));
    }
    Ok(())
}

fn check_live_floor(rom: &Path, doc: &mut String) -> Result<(), String> {
    for (hook, select) in [("descending", 4), ("repeated", 8)] {
        let mut rules_tracks = Vec::new();
        for (brief, button) in [("space", 2), ("lift", 1)] {
            let rules = play(rom, 8000, &[(2400, select), (2450, 64 | button)])?;
            let live = play(rom, 11000, &[(2400, select), (2450, 32 | button)])?;
            let quiet = play(rom, 11000, &[(2400, select), (2450, button)])?;
            let decision = |r: &RunResult| {
                r.tokens
                    .iter()
                    .map(|t| (t.pos, t.id, t.crc, t.head_scratch))
                    .collect::<Vec<_>>()
            };
            if decision(&quiet) != decision(&live)
                || live.tokens.len() != 2
                || !rules.tokens.is_empty()
                || rules.saw_busy
            {
                return Err(format!(
                    "{hook} {brief}: live/rules model evidence mismatch"
                ));
            }
            let start = live
                .ram_writes
                .iter()
                .find(|&&(f, a, v)| f > 2400 && a == 0x264 && v == 1)
                .ok_or("live floor never started")?
                .0;
            let finish = live
                .ram_writes
                .iter()
                .find(|&&(f, a, v)| f > start && a == 0x265 && v == 1)
                .ok_or("live floor never finished")?
                .0;
            let accepted: Vec<_> = live
                .ram_writes
                .iter()
                .filter(|&&(f, a, v)| f > start && a == 0x279 && v == 1)
                .map(|w| w.0)
                .collect();
            if accepted.len() != 1
                || finish != accepted[0] + 896
                || accepted[0] <= start + 1792
                || (accepted[0] - start - 1792) % 448 != 0
                || live
                    .apu_writes
                    .iter()
                    .any(|&(f, a, v)| f >= start && f < finish && a == 0x4015 && v == 0)
            {
                return Err(format!(
                    "{hook} {brief}: discontinuous live set start {start}, accepted {accepted:?}, finish {finish}"
                ));
            }
            let bars: std::collections::BTreeSet<_> = live
                .ram_writes
                .iter()
                .filter(|&&(f, a, _)| f >= start && f <= finish && a == 0x264)
                .map(|w| w.0)
                .collect();
            if !bars.into_iter().eq((start..=finish).step_by(112)) {
                return Err("live rules floor lost a downbeat".into());
            }
            for window in (start + 1792..accepted[0]).step_by(448) {
                for register in [0x4003u16, 0x400b, 0x400f] {
                    if !live
                        .apu_writes
                        .iter()
                        .any(|&(f, a, _)| f >= window && f < window + 448 && a == register)
                    {
                        return Err(format!(
                            "{hook} {brief} silent voice {register:x} in extension at {window}"
                        ));
                    }
                }
            }
            let clock = |r: &RunResult| {
                r.ram_writes
                    .iter()
                    .find(|&&(f, a, v)| f > 2400 && a == 0x264 && v == 1)
                    .map(|w| w.0)
                    .ok_or("missing written downbeat")
            };
            let rules_start = clock(&rules)?;
            let prefix = |r: &RunResult, f: u32| {
                r.apu_writes
                    .iter()
                    .filter(|e| e.0 >= f && e.0 < f + 1792)
                    .map(|e| (e.0 - f, e.1, e.2))
                    .collect::<Vec<_>>()
            };
            let written = prefix(&rules, rules_start);
            if prefix(&live, start) != written || rules.cpu_ram[0x265] != 1 {
                return Err(format!(
                    "{hook} {brief} live floor changed its written take while drafting"
                ));
            }
            rules_tracks.push(written);
            writeln!(doc,"For {hook} {brief}, the continuous rules take began on frame {start}. The first possible handoff was frame {}. The second verified model decision arrived on frame {}. The sequencer admitted the pair on frame {} and finished on frame {finish}. All downbeats stayed 112 frames apart and peak NMI was {} cycles (T2 pass).",start+1792,live.tokens[1].frame,accepted[0],live.max_nmi_cyc).unwrap();
        }
        if rules_tracks[0] == rules_tracks[1] {
            return Err(format!("{hook}: rules ignored the brief"));
        }
    }
    for revoke in [64, 0x28] {
        let canceled = play(rom, 8500, &[(230, 0x21), (1350, revoke)])?;
        if !canceled.saw_cancel
            || !canceled.tokens.is_empty()
            || canceled.cpu_ram[0x279] != 0
            || canceled.cpu_ram[0x265] != 1
        {
            return Err("live floor admitted a canceled or pinned draft".into());
        }
    }
    for pin in [400, 2300] {
        for button in [0x41, 0x42] {
            let pinned = play(rom, 5000, &[(pin, 0x28), (pin + 30, button)])?;
            if pinned.cpu_ram[0x26b] != 1
                || pinned.cpu_ram[0x2d2] != 0
                || pinned.saw_busy
                || pinned
                    .ram_writes
                    .iter()
                    .filter(|&&(_, a, v)| a == 0x264 && v == 1)
                    .count()
                    != 1
            {
                return Err("written brief bypassed harmony pin".into());
            }
        }
    }
    let first = play(rom, 7100, &[(230, 0x21)])?;
    let first_commit = first
        .ram_writes
        .iter()
        .find(|&&(_, a, v)| a == 0x279 && v == 1)
        .ok_or("first continuous admission missing")?
        .0;
    let replaced = play(rom, 14000, &[(230, 0x21), (first_commit + 30, 0x22)])?;
    let commits: Vec<_> = replaced
        .ram_writes
        .iter()
        .filter(|&&(_, a, v)| a == 0x279 && v == 1)
        .map(|w| w.0)
        .collect();
    if commits.len() != 2 || replaced.cpu_ram[0x279] != 1 || replaced.tokens.len() != 4 {
        return Err(format!("stale second admission {commits:?}"));
    }
    let undo = play(
        rom,
        commits[1] + 220,
        &[
            (230, 0x21),
            (first_commit + 30, 0x22),
            (commits[1] + 10, 64),
        ],
    )?;
    if undo.cpu_ram[0x279] != 0
        || undo.cpu_ram[0x210 + 11] != 5
        || undo.cpu_ram[0x210 + 15] != 8
        || undo.cpu_ram[0x210 + 9] != undo.cpu_ram[0x2c9]
        || undo.cpu_ram[0x210 + 13] != undo.cpu_ram[0x2cb]
    {
        return Err("undo of second continuous admission kept an earlier model note".into());
    }

    // Reject publication in a disposable twin. The normal transport must
    // finish its twelve extensions, discard the brief and allow a clean replay.
    let mut twin = std::fs::read(rom).map_err(|e| e.to_string())?;
    let publish = [0xad, 0x73, 2, 0x8d, 0xce, 2, 0xa9, 1, 0x8d, 0x70, 2, 0x60];
    let hits: Vec<_> = twin
        .windows(publish.len())
        .enumerate()
        .filter_map(|(i, w)| (w == publish).then_some(i))
        .collect();
    if hits.len() != 2 {
        return Err(format!(
            "expected two fixed-bank publication sites, got {}",
            hits.len()
        ));
    }
    for i in hits {
        twin[i + 7] = 0;
    }
    let scratch =
        crate::run_directory::RunDirectory::create(rom.parent().ok_or("missing build directory")?)?;
    let path = scratch.0.join("unpublished.nes");
    std::fs::write(&path, twin).map_err(|e| e.to_string())?;
    let expired = play(&path, 11000, &[(230, 0x21), (7800, 128)])?;
    let stops: Vec<_> = expired
        .ram_writes
        .iter()
        .filter(|&&(_, a, v)| a == 0x265 && v == 1)
        .map(|w| w.0)
        .collect();
    let ordinary = play(rom, 11000, &[(7800, 128)])?;
    let original_stop = ordinary
        .ram_writes
        .iter()
        .find(|&&(_, a, v)| a == 0x265 && v == 1)
        .ok_or("no written ending")?
        .0;
    if stops.len() != 2
        || stops[0] != original_stop + 12 * 448
        || expired.cpu_ram[0x2d1..0x2d3] != [0, 0]
        || expired.cpu_ram[0x279] != 0
        || expired.cpu_ram[0x210..0x220] != ordinary.cpu_ram[0x210..0x220]
    {
        return Err(format!(
            "expired draft survived the written replay, stops {stops:?}, first {original_stop}"
        ));
    }
    Ok(())
}

pub fn verify(root: &Path, write: bool) -> Result<(), String> {
    let rom = root.join("build/pulse_deck_sxrom.nes");
    let mut reference = IntTransformer::load(&root.join("tables"))?;
    // The window covers exactly the first auto-jam phrase: its four tokens and their bar
    // commits, ending before the next phrase emits (frame 5358 on the current cart).
    let stock = play(&rom, 5000, &[])?;
    let repeat = play(&rom, 5000, &[])?;
    let pinned = play(&rom, 5000, &[(220, 0x28)])?;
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
    let mut doc = String::from(
        "# NES music replay\n\nT2 covers all four emitted token IDs and CRCs against the integer reference. The Rust NES emulator records the frame, register and value of every APU write. SHA-256 covers little-endian u32 frame, u16 address and u8 value in order. The trace includes boot.\n\n| Token ID | Emitted frame | Applied bar | Applied frame | Arp step (0-15) | Previous | Accepted |\n| ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n",
    );
    let mut state = [0u8; 0x7a];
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
    check_model_songs(
        &root.join("build/second_shift_sxrom.nes"),
        &mut reference,
        &mut doc,
    )?;
    check_new_hooks(&root.join("build/second_shift_sxrom.nes"), &mut reference, &mut doc)?;
    check_live_floor(&root.join("build/second_shift_sxrom.nes"), &mut doc)?;
    let path = root.join("docs/music-replay.md");
    if write {
        fs::write(path, &doc).map_err(|e| e.to_string())?;
    } else if fs::read_to_string(path).map_err(|e| e.to_string())? != doc {
        return Err("music replay diverged from the published score or trace".into());
    }
    println!("{doc}");
    Ok(())
}
