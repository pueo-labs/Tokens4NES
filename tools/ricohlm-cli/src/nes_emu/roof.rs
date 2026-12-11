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
            let prediction = if rules {
                launch
            } else {
                crate::roof::decision(&weights, launch, wind)
            };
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
            if let Some(dir) = out {
                if !kept && r[0x18] == 48 {
                    frame(&nes, &dir.join("roof-court.png"))?;
                    kept = true;
                }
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
    Ok((finish, observed.len()))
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
    Ok(())
}
