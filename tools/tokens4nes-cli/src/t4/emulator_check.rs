//! The shelf's host on a real emulator core, with a cartridge this kit builds.
//! Our own emulator plays the same buttons, and the two must agree. Without
//! the core or the assembler this says "missing" and checks nothing.

use super::shelf::host::{Error, Host, Memory, Setup, find_core, pad_button};
use super::shelf::paths::Scratch;
use crate::nes_emu::PadSession;
use std::path::PathBuf;
use std::process::Command;

// Places in the Field Tally starter, from `app.inc`.
const COUNT: usize = 0x12;
const STATUS: usize = 0x14;
const LOADED: u8 = 1;
const SAVED: u8 = 2;
const SAVE_RECORD: std::ops::Range<usize> = 0x6f80 - 0x6000..0x6fa0 - 0x6000;

/// Build the starter, or `None` when the assembler is not installed.
fn field_tally(scratch: &Scratch) -> Option<PathBuf> {
    let game = scratch.path().join("game");
    crate::utility_starter::scaffold(&game).unwrap();
    for arguments in [
        "ca65 --cpu 6502 -o game.o rom.s",
        "ld65 -C sxrom.cfg -o game.nes game.o",
    ] {
        let mut words = arguments.split(' ');
        let status = Command::new(words.next()?)
            .args(words)
            .current_dir(&game)
            .status();
        assert!(status.ok()?.success(), "{arguments}");
    }
    Some(game.join("game.nes"))
}

/// Press one button on both machines: two frames down, twenty up.
fn press(host: &mut Host, ours: &mut PadSession, button: &str, mask: u8) {
    host.pad(0, pad_button(button).unwrap());
    host.step(2);
    host.pad(0, 0);
    host.step(20);
    ours.advance(mask, 2).unwrap();
    ours.advance(0, 20).unwrap();
}

#[test]
fn a_real_core_plays_saves_and_restarts() {
    let Some(core) = find_core("mesen") else {
        eprintln!("missing: no mesen core, so the host was not tried on a real one");
        return;
    };
    let scratch = Scratch::new().unwrap();
    let Some(image) = field_tally(&scratch) else {
        eprintln!("missing: no ca65, so the host was not tried on a real core");
        return;
    };
    let setup = Setup {
        core: &core,
        image: &image,
        folder: scratch.path(),
        options: &[("mesen_ramstate", "All 1s")],
        save: None,
    };
    let mut host = Host::start(&setup).unwrap();
    assert!(
        host.picture().is_err(),
        "nothing is on screen before frame 1"
    );
    assert!(host.memory(Memory::System).is_none());
    let mut ours = PadSession::open(&std::fs::read(&image).unwrap()).unwrap();
    host.step(60);
    ours.advance(0, 60).unwrap();
    let before = host.picture().unwrap();
    assert_eq!((before.width, before.height), (256, 240));

    // One, five more, and save.
    press(&mut host, &mut ours, "a", 0x80);
    press(&mut host, &mut ours, "up", 0x08);
    press(&mut host, &mut ours, "start", 0x10);
    let ram = host.memory(Memory::System).unwrap();
    assert_eq!((ram[COUNT], ram[STATUS]), (6, SAVED));
    assert_eq!(ram[COUNT], ours.cpu_ram()[COUNT]);
    assert_eq!(ram[STATUS], ours.cpu_ram()[STATUS]);
    let save = host.save().unwrap();
    assert!(save[SAVE_RECORD].iter().any(|&byte| byte != 0));
    assert_eq!(save[SAVE_RECORD], ours.prg_ram()[SAVE_RECORD]);
    assert_ne!(host.picture().unwrap(), before);

    // Sixty frames a second, and sound that fits the time that passed.
    assert!((host.frame_rate() - 60.1).abs() < 0.1);
    let seconds = host.frames() as f64 / host.frame_rate();
    let heard = host.take_sound().unwrap().len() as f64 / 2.0 / host.sample_rate();
    assert!(
        (heard - seconds).abs() < 0.1,
        "{heard} of {seconds} seconds"
    );

    // Off and on: the save survives and the rest starts over.
    host.power_cycle().unwrap();
    assert_eq!(host.frames(), 0);
    host.step(60);
    let ram = host.memory(Memory::System).unwrap();
    assert_eq!((ram[COUNT], ram[STATUS]), (6, LOADED));
    drop(host);

    // The same save in a new machine, and none at all.
    for (save, count) in [(Some(save.as_slice()), 6), (None, 0)] {
        let mut host = Host::start(&Setup { save, ..setup }).unwrap();
        host.step(60);
        assert_eq!(host.memory(Memory::System).unwrap()[COUNT], count);
    }

    // Mistakes are answers, not silence.
    let too_long = vec![0; save.len() + 1];
    for (wrong, says) in [
        (
            Setup {
                options: &[("mesen_ramstate", "All 2s")],
                ..setup
            },
            "Choices:",
        ),
        (
            Setup {
                options: &[("mesen_speed", "1")],
                ..setup
            },
            "no option",
        ),
        (
            Setup {
                save: Some(&too_long),
                ..setup
            },
            "do not fit",
        ),
    ] {
        match Host::start(&wrong) {
            Err(Error::Failed(text)) => assert!(text.contains(says), "{text}"),
            Err(other) => panic!("{other:?}"),
            Ok(_) => panic!("accepted {wrong:?}"),
        }
    }
}
