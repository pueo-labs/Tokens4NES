use super::{NesState, RunConfig, write_png_rgb24};
use std::{fs, path::Path};

fn step(nes: &mut NesState, mask: u8) -> Result<(), String> {
    let frame = nes.frame_count;
    nes.pad_state = mask;
    while nes.frame_count == frame && !nes.done {
        nes.step_cpu();
    }
    if let Some(error) = &nes.fail_msg {
        return Err(error.clone());
    }
    if nes.done {
        return Err("roof cart stopped".into());
    }
    Ok(())
}
fn frame(nes: &NesState, path: &Path) -> Result<(), String> {
    write_png_rgb24(path, &nes.render_rgb24())
}
fn matches(
    raw: &[u8],
    winning: bool,
    rules: bool,
    out: Option<&Path>,
) -> Result<(u32, usize), String> {
    let mut nes = NesState::from_bytes(raw, RunConfig::default())?;
    for _ in 0..30 {
        step(&mut nes, 0)?;
    }
    if !nes.nametable.windows(14).any(|w| w == b"TIN ROOF RALLY") {
        return Err("missing rooftop title".into());
    }
    if let Some(dir) = out {
        frame(&nes, &dir.join("roof-title.png"))?;
    }
    if rules {
        step(&mut nes, 32)?;
        step(&mut nes, 0)?;
    }
    step(&mut nes, 16)?;
    step(&mut nes, 0)?;
    let weights = crate::roof::train()?;
    let mut observed = std::collections::BTreeSet::new();
    let mut kept = false;
    let mut released = true;
    while nes.ram[0x10] != 2 && nes.frame_count < 2400 {
        let r = &nes.ram;
        let mut mask = 0;
        if r[0x18] >= 3 && r[0x10] == 1 {
            let launch = usize::from(r[0x13]);
            let wind = usize::from(r[0x14]);
            if launch >= 3 || wind >= 3 {
                return Err("invalid serve inputs".into());
            }
            let prediction = if rules {
                launch
            } else {
                crate::roof::decision(&weights, launch, wind)
            };
            if usize::from(r[0x15]) != (launch + wind).saturating_sub(1).min(2) {
                return Err("native serve differs from landing physics".into());
            }
            if usize::from(r[0x12]) != prediction {
                return Err("native partner differs from reference".into());
            }
            observed.insert((launch, wind));
            if winning && released {
                if r[0x11] != r[0x15] {
                    mask = if r[0x11] < r[0x15] { 1 } else { 2 };
                } else if r[0x16] == r[0x17] {
                    mask = 8;
                } else if r[0x18] == 52 || r[0x18] == 54 {
                    mask = 128;
                }
            }
            if let Some(dir) = out
                && !kept
                && r[0x18] == 48
            {
                frame(&nes, &dir.join("roof-court.png"))?;
                kept = true;
            }
        }
        released = mask == 0;
        step(&mut nes, mask)?;
    }
    for _ in 0..5 {
        step(&mut nes, 0)?;
    }
    let expected = if winning {
        &b"ROOF CHAMPIONS!"[..]
    } else {
        &b"VISITORS WIN"[..]
    };
    if !nes.nametable.windows(expected.len()).any(|w| w == expected)
        || observed.len() < 3
        || nes.ram[if winning { 0x1a } else { 0x1b }] != 5
    {
        return Err(format!(
            "match result differs: state {:?} types {observed:?}",
            &nes.ram[0x10..0x20]
        ));
    }
    if let Some(dir) = out {
        frame(&nes, &dir.join("roof-ending.png"))?;
    }
    let finish = nes.frame_count;
    step(&mut nes, 16)?;
    for _ in 0..8 {
        step(&mut nes, 0)?;
    }
    if nes.ram[0x10] != 1 || nes.ram[0x1a] != 0 || nes.ram[0x1b] != 0 {
        return Err("rooftop rematch failed".into());
    }
    if !rules && !winning && observed.len() != 9 {
        return Err("hands-off match did not reach all nine serves".into());
    }
    Ok((finish, observed.len()))
}

// Interrupt a real serve just after STA land. Change the answer, scores and
// history while keeping the inputs fixed, then run the cartridge through RTS.
fn counterfactuals(raw: &[u8], leak: bool) -> Result<usize, String> {
    let mut nes = NesState::from_bytes(raw, RunConfig::default())?;
    for _ in 0..30 {
        step(&mut nes, 0)?;
    }
    nes.pad_state = 16;
    while !nes.instr_writes.contains(&0x15) {
        if nes.frame_count >= 40 || nes.done || nes.fail_msg.is_some() {
            return Err("could not intercept first landing".into());
        }
        nes.step_cpu();
    }
    if leak {
        // An oracle that copies the hidden landing still wins every ordinary
        // prediction check. Plant it in memory only, before the real decision.
        let pos = nes.sxrom_prg_addr(nes.pc);
        nes.prg_rom[pos..pos + 5].copy_from_slice(&[0xa5, 0x15, 0x85, 0x12, 0x60]);
    }
    let base = nes.snapshot()?;
    let policy = crate::roof::train()?;
    let mut checked = 0;
    for lane in 0..3 {
        for wind in 0..3 {
            let expected = crate::roof::decision(&policy, lane, wind);
            for mut state in 0..(3 * 3 * 5 * 5 * 2 * 9) {
                nes.restore(&base)?;
                nes.ram[0x13] = lane as u8;
                nes.ram[0x14] = wind as u8;
                // Every combination of landing, guard, both scores, partner
                // cooldown and round index, including impossible histories.
                for (addr, radix) in [
                    (0x15, 3),
                    (0x17, 3),
                    (0x1a, 5),
                    (0x1b, 5),
                    (0x1c, 2),
                    (0x19, 9),
                ] {
                    nes.ram[addr] = (state % radix) as u8;
                    state /= radix;
                }
                nes.ram[0x12] = 0xff;
                let mut returned = false;
                for _ in 0..40 {
                    if nes.pc < 0xc000 || nes.done || nes.fail_msg.is_some() {
                        return Err("unexpected exit from roof decision".into());
                    }
                    if nes.prg_rom[nes.sxrom_prg_addr(nes.pc)] == 0x60 {
                        returned = true;
                        break;
                    }
                    nes.step_cpu();
                }
                if !returned {
                    return Err("roof decision did not reach RTS".into());
                }
                if usize::from(nes.ram[0x12]) != expected {
                    return Err(format!(
                        "hidden state changed cover for {lane}/{wind}: {:?}",
                        &nes.ram[0x12..0x1d]
                    ));
                }
                checked += 1;
            }
        }
    }
    Ok(checked)
}

pub fn verify(root: &Path, captures: Option<&Path>) -> Result<(), String> {
    let raw = fs::read(root.join("build/tin_roof_sxrom.nes")).map_err(|e| e.to_string())?;
    if let Some(dir) = captures {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    for rules in [false, true] {
        for win in [false, true] {
            let result = matches(
                &raw,
                win,
                rules,
                if win && !rules { captures } else { None },
            )?;
            println!(
                "Roof partner rules={rules}, win={win}, end frame {}, {} wind/launch combinations and clean restart",
                result.0, result.1
            );
        }
    }
    // Verify 3rd on-cartridge partner arm (Select twice -> IMPERFECT, 7/9 optimal, #86).
    let mut imp = NesState::from_bytes(&raw, RunConfig::default())?;
    for _ in 0..40 {
        step(&mut imp, 0)?;
    }
    step(&mut imp, 32)?; // 0 -> 1 (RULES)
    step(&mut imp, 32)?;
    for _ in 0..4 {
        step(&mut imp, 0)?;
    }
    step(&mut imp, 32)?; // 1 -> 2 (IMPERFECT)
    step(&mut imp, 32)?;
    for _ in 0..4 {
        step(&mut imp, 0)?;
    }
    if imp.ram[0x1E] != 2 {
        return Err(format!(
            "Tin Roof Select x2 did not select IMPERFECT arm: {}",
            imp.ram[0x1E]
        ));
    }
    let title_row = &imp.nametable[0x370..0x379];
    if title_row != b"IMPERFECT" {
        return Err(format!(
            "Tin Roof title did not display IMPERFECT: {:?}",
            String::from_utf8_lossy(title_row)
        ));
    }
    step(&mut imp, 16)?; // Start match with IMPERFECT partner
    let weights = crate::roof::train()?;
    let mut imp_checked = 0usize;
    for _ in 0..400 {
        step(&mut imp, 0)?;
        if imp.ram[0x10] == 1 && imp.ram[0x18] == 1 {
            let launch = usize::from(imp.ram[0x13]);
            let wind = usize::from(imp.ram[0x14]);
            let cover = usize::from(imp.ram[0x12]);
            let expected = crate::eval_rigor::imperfect_roof_partner(&weights, launch, wind);
            if cover != expected {
                return Err(format!(
                    "Tin Roof IMPERFECT arm mismatch at ({launch},{wind}): got {cover}, expected {expected}"
                ));
            }
            imp_checked += 1;
        }
    }
    if imp_checked == 0 {
        return Err("Tin Roof IMPERFECT arm observed 0 serves".into());
    }
    println!(
        "Roof partner arm=IMPERFECT (#86): verified {imp_checked} live serves bit-exact against eval_rigor::imperfect_roof_partner"
    );
    let mut held = NesState::from_bytes(&raw, RunConfig::default())?;
    for _ in 0..40 {
        step(&mut held, 0)?;
    }
    step(&mut held, 16)?;
    for _ in 0..8 {
        step(&mut held, 0)?;
    }
    for _ in 0..15 {
        step(&mut held, 2)?;
    }
    if held.ram[0x11] != 0 {
        return Err("held left did not stop at the court edge".into());
    }
    for _ in 0..4 {
        step(&mut held, 0)?;
    }
    for _ in 0..18 {
        step(&mut held, 1)?;
    }
    if held.ram[0x11] != 1 {
        return Err("one held right crossed two lanes".into());
    }
    let mut damaged = raw.clone();
    damaged[16..28].fill(0x80);
    if !matches(&damaged, true, false, None)
        .is_err_and(|s| s == "native partner differs from reference")
    {
        return Err("altered policy control did not detect wrong choice".into());
    }
    let checked = counterfactuals(&raw, false)?;
    if checked != 36_450 {
        return Err(format!("incomplete roof panel: {checked}"));
    }
    if !counterfactuals(&raw, true).is_err_and(|s| s.starts_with("hidden state changed cover")) {
        return Err("hidden landing oracle escaped detection".into());
    }
    println!(
        "{}",
        serde_json::json!({
            "rom_sha256": crate::nes2::sha256_hex(&raw), "native_counterfactuals":checked,
            "landing_leak_rejected":true, "host_panels":crate::roof::panel()?
        })
    );
    Ok(())
}
