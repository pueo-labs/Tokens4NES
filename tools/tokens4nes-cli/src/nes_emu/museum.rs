//! Exercise the cartridge's own MM01 writer, including instruction-boundary resets.
use super::gallery::soft_reset;
use super::pictures::{step, tap};
use super::{NTSC_VBLANK_BUDGET, NesState, RunConfig, power_fill};
use std::path::Path;

const SLOT: usize = 0xf80;
const ANSWERS: [u8; 6] = [1, 2, 0, 2, 0, 1];

fn record(mask: u8) -> [u8; 6] {
    [b'M', b'M', b'0', b'1', mask, mask ^ 0x5a]
}

fn boot(rom: &[u8], save: &[u8], seed: u64) -> Result<NesState, String> {
    let mut n = NesState::from_bytes(
        rom,
        RunConfig {
            power_seed: Some(seed),
            sram_in: Some(save.to_owned()),
            watch_ram: Some((0x6f80, 0x6fff)),
            ..Default::default()
        },
    )?;
    step(&mut n, 0, 220)?;
    if n.prg_ram[SLOT..SLOT + 128] != save[SLOT..SLOT + 128] {
        return Err("Museum changed the journal before a solve".into());
    }
    Ok(n)
}

fn check_night(n: &NesState, mask: u8) -> Result<(), String> {
    let case = (mask.count_ones() % 6) as u8;
    let row = String::from_utf8_lossy(&n.nametable[0x302..0x31e]);
    if n.ram[0xb0] != case
        || n.ram[0x203] != mask
        || n.ram[0x200] != 0
        || n.ram[0xb3] != 0
        || n.ram[0xb6] != 0
        || !row.starts_with(&format!("NIGHT {}/6", case + 1))
        || !row.ends_with("0/3")
        || n.max_nmi_cyc > NTSC_VBLANK_BUDGET
    {
        return Err(format!(
            "Museum expected mask {mask:#x}, got {:#x}, row {row:?}",
            n.ram[0x203]
        ));
    }
    Ok(())
}

fn point(n: &mut NesState, exhibit: u8) -> Result<(), String> {
    for _ in 0..3 {
        if n.ram[0xb1] == exhibit {
            return Ok(());
        }
        tap(n, 4)?;
    }
    Err("Museum cursor did not reach the selected stand".into())
}

fn solve(n: &mut NesState, night: usize, inspect_all: bool) -> Result<(), String> {
    if inspect_all {
        for exhibit in 0..3 {
            point(n, exhibit)?;
            tap(n, 128)?;
            step(n, 0, 6)?;
            if n.nametable[0x31b] != b'1' + exhibit {
                return Err(format!("Museum wrong evidence count after stand {exhibit}"));
            }
        }
    }
    point(n, ANSWERS[night])?;
    tap(n, 128)?;
    tap(n, 1)?;
    step(n, 0, 12)?;
    let mask = (2 << night) - 1;
    if n.prg_ram[SLOT..SLOT + 6] != record(mask)
        || n.ram[0xb3] != 1
        || n.max_nmi_cyc > NTSC_VBLANK_BUDGET
    {
        return Err(format!(
            "Museum night {} failed to commit mask {mask:#x}",
            night + 1
        ));
    }
    Ok(())
}

fn cuts(rom: &[u8], save: &[u8]) -> Result<(), String> {
    // Invalidate, copy five bytes, commit. First shadow, then primary.
    let writes = [
        0x90, 0x95, 0x94, 0x93, 0x92, 0x91, 0x90, 0x80, 0x81, 0x82, 0x83, 0x84, 0x85, 0x80,
    ];
    for cut in 1..=writes.len() {
        let mut n = boot(rom, save, 42)?;
        point(&mut n, ANSWERS[1])?;
        tap(&mut n, 128)?;
        n.pad_state = 1;
        let end = n.frame_count + 12;
        while n.ram_writes.len() < cut && n.frame_count < end && !n.done {
            n.step_cpu();
        }
        if n.ram_writes.len() != cut || n.ram_writes[cut - 1].1 != 0x6f00 + writes[cut - 1] {
            return Err(format!("Museum missing journal write {cut}"));
        }
        soft_reset(&mut n);
        step(&mut n, 0, 220)?;
        check_night(&n, if cut == writes.len() { 3 } else { 1 })
            .map_err(|e| format!("after journal write {cut}: {e}"))?;
        if cut == writes.len() - 1 {
            solve(&mut n, 1, true)?;
            if n.prg_ram[SLOT + 16..SLOT + 22] != record(1) {
                return Err("Museum retry overwrote the last good shadow".into());
            }
        }
    }
    Ok(())
}

pub(crate) fn check(path: &Path) -> Result<(), String> {
    let rom = std::fs::read(path).map_err(|e| e.to_string())?;
    let mut save = vec![0; 32768];
    power_fill(&mut 42, &mut save);
    for broken in [*b"NO0100", record(2), record(0xff), *b"MM01\x01\x00"] {
        save[SLOT..SLOT + 6].copy_from_slice(&broken);
        let mut n = boot(&rom, &save, 42)?;
        check_night(&n, 0)?;
        solve(&mut n, 0, false)?;
    }
    save[SLOT..SLOT + 6].fill(0xff);
    let mut empty = boot(&rom, &save, 42)?;
    tap(&mut empty, 16)?;
    step(&mut empty, 0, 25)?;
    if !empty.nametable[0x223..].starts_with(b"LOOK WITH A, THEN START.") || empty.saw_busy {
        return Err("Museum curator did not explain how to inspect the first exhibit".into());
    }
    for night in 0..6 {
        for seed in [0, 42, 0xdeadbeef] {
            let mut n = boot(&rom, &save, seed)?;
            check_night(&n, (1 << night) - 1)?;
            if night == 5 && seed == 0 {
                solve(&mut n, night, false)?;
                if !n.nametable[0x302..].starts_with(b"TWO GLASS OWLS FLY FREE.") {
                    return Err("Museum missing short ending".into());
                }
            }
        }
        let mut n = boot(&rom, &save, 42)?;
        solve(&mut n, night, true)?;
        if night == 5 && !n.nametable[0x302..].starts_with(b"MAMA OWL AND CHICK FLY HOME.") {
            return Err("Museum missing full inspection ending".into());
        }
        save = n.prg_ram;
        if night == 0 {
            cuts(&rom, &save)?;
            let mut live = boot(&rom, &save, 42)?;
            tap(&mut live, 128)?;
            tap(&mut live, 16)?;
            step(&mut live, 0, 30)?;
            if live.ram[0xb6] == 0 || live.ram[0x4b] == 0 {
                return Err("Museum did not start the curator".into());
            }
            soft_reset(&mut live);
            step(&mut live, 0, 220)?;
            check_night(&live, 1)?;
        }
    }
    check_night(&boot(&rom, &save, 42)?, 63)?;
    println!(
        "  [PASS] Museum: six nights, three seeds, two endings, live reset and 14 journal cuts"
    );
    Ok(())
}
