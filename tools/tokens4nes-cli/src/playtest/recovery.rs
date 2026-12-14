//! Probe the next action after a short route. Fork the identical machine
//! for each press so clocks, music and animation cannot count as feedback.
use super::{KitRoute, routes};
use crate::nes_emu::{NTSC_VBLANK_BUDGET, machine::Machine};
use std::{fs, path::Path};

fn action(case: &KitRoute<'_>) -> Result<u8, String> {
    Ok(match case.cart {
        "notice_board" | "signal_voice" | "prompt_painter" => 4,
        "museum" if case.route == "authored" => 64,
        "museum" => 4,
        "comet_dispatch" | "tin_roof" | "signal_chat" | "signal_chat_mmc5" => 16,
        "intermission_club"
        | "intermission_club_mmc5"
        | "low_water"
        | "low_water_mmc5"
        | "turtle"
        | "turtle_mmc5"
        | "nowhere_am"
        | "pi_harness" => 1,
        "pulse_deck" => 32,
        "second_shift" => 128,
        "idea_forge" | "idea_forge_mmc5" if case.route == "cancel" => 1,
        "idea_forge" | "idea_forge_mmc5" => 32,
        other => return Err(format!("no recovery input for {other}")),
    })
}

fn branch(m: &mut Machine, mask: u8, hold: u32) -> Result<Vec<Vec<u8>>, String> {
    let mut frames = Vec::new();
    let mut polled = false;
    for offset in 0..32 {
        let pressed = offset < hold;
        polled |= m.step(if pressed { mask } else { 0 })? && pressed;
        if matches!(offset, 7 | 15 | 23 | 31) {
            frames.push(m.pixels());
        }
    }
    if !polled || m.max_nmi_cycles() > NTSC_VBLANK_BUDGET || m.tokens_emitted() != 0 {
        return Err(format!(
            "poll={polled}, NMI={}, tokens={}",
            m.max_nmi_cycles(),
            m.tokens_emitted()
        ));
    }
    Ok(frames)
}

fn probe(m: &mut Machine, key: u8, case: &KitRoute<'_>) -> Result<[usize; 2], String> {
    let fork = m.save();
    let idle = branch(m, 0, 12)?;
    let mut peaks = [0; 2];
    let mut tap = None;
    for (peak, hold) in peaks.iter_mut().zip([1, 12]) {
        m.load(&fork)?;
        let response = branch(m, key, hold)?;
        *peak = response
            .iter()
            .zip(&idle)
            .map(|(a, b)| {
                a.as_chunks::<3>()
                    .0
                    .iter()
                    .zip(b.as_chunks::<3>().0)
                    .filter(|(x, y)| x != y)
                    .count()
            })
            .max()
            .unwrap_or(0);
        if *peak == 0 {
            return Err(format!(
                "no visible response to {key:02x} held {hold} frames"
            ));
        }
        // These are edge-triggered actions. A held key must not repeat.
        if tap.as_ref().is_some_and(|first| first != &response) {
            return Err(format!("held {key:02x} differs from a tap"));
        }
        tap = Some(response);
        let destination = match (case.cart, case.route) {
            ("idea_forge" | "idea_forge_mmc5", "authored") => "TYPE A FEW WORDS FIRST",
            ("tin_roof", _) => "MOVE L/R",
            ("comet_dispatch", _) => "A BETWEEN THE BARS",
            _ => continue,
        };
        if !m.screen_text().contains(destination) {
            return Err(format!("expected {destination} after {hold}-frame press"));
        }
    }
    Ok(peaks)
}

// Patch only the edge calculation in both fixed banks. The game keeps
// polling the controller, but (~current | old) becomes $ff before EOR.
fn locked_board(raw: &[u8]) -> Result<Vec<u8>, String> {
    let mut locked = raw.to_vec();
    let signature = [0x8a, 0x49, 0xff, 0x05, 0xbb, 0x49, 0xff, 0x86, 0xbb];
    for bank in [15, 31] {
        let start = 16 + bank * 16384;
        let fixed = locked
            .get_mut(start..start + 16384)
            .ok_or("missing fixed bank")?;
        let offsets: Vec<_> = fixed
            .windows(signature.len())
            .enumerate()
            .filter_map(|(i, b)| (b == signature).then_some(i))
            .collect();
        let [i] = offsets.as_slice() else {
            return Err("missing unique Notice Board edge calculation".into());
        };
        fixed[i + 3..i + 5].copy_from_slice(&[0xa9, 0xff]);
    }
    Ok(locked)
}

pub(super) fn verify(root: &Path, json: bool) -> Result<Vec<serde_json::Value>, String> {
    let mut receipts = Vec::new();
    let mut trapped = false;
    let mut errors = Vec::new();
    for row in routes() {
        let case = KitRoute::parse(row)?;
        if case.route == "live" {
            continue;
        }
        let key = action(&case)?;
        let path = root.join("build").join(crate::kit_rom_name(case.cart));
        let raw = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut m = Machine::open(&raw, None)?;
        for f in 0..case.frames {
            let mask = case
                .taps
                .iter()
                .find(|&&(start, _)| f >= start && f < start + 2)
                .map_or(0, |&(_, k)| k);
            m.step(mask)?;
        }
        let label = format!("{} {}", case.cart, case.route);
        if !m.screen_text().contains(case.screen) || m.saw_cancel() != (case.route == "cancel") {
            return Err(format!("{label}: wrong recovery start"));
        }
        if case.cart == "notice_board" && case.route == "cancel" {
            let mut locked = Machine::open(&locked_board(&raw)?, None)?;
            locked.load(&m.save())?;
            if !probe(&mut locked, key, &case).is_err_and(|s| s.starts_with("no visible response"))
            {
                return Err("planted Notice Board input lock escaped detection".into());
            }
            trapped = true;
        }
        let peaks = match probe(&mut m, key, &case) {
            Ok(peaks) => peaks,
            Err(e) => {
                errors.push(format!("{label}: {e}"));
                continue;
            }
        };
        if !json {
            println!("  [PASS] {label} recovery {key:02x}, peak changed pixels {peaks:?}");
        }
        receipts.push(
            serde_json::json!({"cart":case.cart,"route":case.route,"rom_sha256":m.rom_sha256(),
            "frame":case.frames,"mask":key,"holds":[1,12],"peak_changed_pixels":peaks}),
        );
    }
    if !trapped {
        return Err("missing Notice Board lock control".into());
    }
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    Ok(receipts)
}
