//! The shelf on its own, outside the program, the way another kit takes it in.
//! This also runs the tests inside the shelf files.

#[path = "../src/t4/shelf/mod.rs"]
mod shelf;

use shelf::host::{Device, Error, Host, Memory, MouseButton, Setup, key_code, pad_button};
use shelf::paths::Scratch;
use shelf::png::{self, Image, Pixels};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::PathBuf;
use std::process::Command;

/// Counts the memory each thread holds, to prove that limits hold.
struct Counting;

thread_local! {
    static HELD: Cell<isize> = const { Cell::new(0) };
    static MOST: Cell<isize> = const { Cell::new(0) };
}

fn count(change: isize) {
    // A thread that is ending may have no counters any more.
    let _ = HELD.try_with(|held| {
        held.set(held.get() + change);
        let _ = MOST.try_with(|most| most.set(most.get().max(held.get())));
    });
}

// SAFETY: every call goes to the system allocator unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size() as isize);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, data: *mut u8, layout: Layout) {
        count(-(layout.size() as isize));
        unsafe { System.dealloc(data, layout) }
    }
}

#[global_allocator]
static MEMORY: Counting = Counting;

/// The most memory `work` held at once, beyond what was held before.
fn most_memory(work: impl FnOnce()) -> isize {
    let before = HELD.get();
    MOST.set(before);
    work();
    MOST.get() - before
}

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg())
        })
    })
}

/// A true PNG whose header then claims another size, with a valid checksum.
fn claiming(image: &Image, width: u32, height: u32) -> Vec<u8> {
    let mut bytes = png::write(image).unwrap();
    bytes[16..20].copy_from_slice(&width.to_be_bytes());
    bytes[20..24].copy_from_slice(&height.to_be_bytes());
    let crc = crc32(&bytes[12..29]);
    bytes[29..33].copy_from_slice(&crc.to_be_bytes());
    bytes
}

fn flat(width: usize, height: usize) -> Image {
    Image {
        width,
        height,
        pixels: Pixels::Indexed {
            palette: vec![[0, 0, 0, 255]],
            indexes: vec![0; width * height],
        },
    }
}

#[test]
fn bad_pictures_stop_without_large_memory_use() {
    const SMALL: isize = 64 << 10;
    let small = flat(8, 8);
    assert!(png::read(&claiming(&small, 8, 8)).is_ok(), "the tool works");

    // Claims far more than the limit, and claims as much as the limit allows
    // while holding almost nothing.
    for (width, height) in [(u32::MAX, u32::MAX), (1 << 20, 1 << 20), (4096, 2048)] {
        let bytes = claiming(&small, width, height);
        let used = most_memory(|| assert!(png::read(&bytes).is_err()));
        assert!(used < SMALL, "{width} by {height} used {used} bytes");
    }

    // Holds eight million pixels and claims one.
    let bytes = claiming(&flat(4096, 2048), 1, 1);
    let used = most_memory(|| assert!(png::read(&bytes).is_err()));
    assert!(used < 2 * bytes.len() as isize + SMALL, "{used} bytes");

    // Cut short at any point.
    let bytes = png::write(&flat(2048, 1024)).unwrap();
    for end in (0..bytes.len()).step_by(bytes.len() / 50 + 1) {
        let used = most_memory(|| assert!(png::read(&bytes[..end]).is_err()));
        // At most the packed data, however much it would unpack to.
        assert!(used < 2 * bytes.len() as isize + SMALL, "{used} bytes");
    }
}

/// Build the fake core with the compiler that built this test.
fn fake_core(scratch: &Scratch) -> PathBuf {
    let core = scratch
        .path()
        .join(format!("fake_libretro{}", std::env::consts::DLL_SUFFIX));
    let compiler = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let source = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/fake_core.rs");
    let built = Command::new(compiler)
        .args(["--edition", "2024", "--crate-type", "cdylib", "-o"])
        .arg(&core)
        .arg(source)
        .output()
        .unwrap();
    let problems = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{problems}");
    core
}

#[test]
fn the_host_runs_a_core_through_the_whole_interface() {
    let scratch = Scratch::new().unwrap();
    let core = fake_core(&scratch);
    let image = scratch.path().join("game.bin");
    let folder = scratch.path().join("run");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("system"), "S").unwrap();
    let setup = Setup {
        core: &core,
        image: &image,
        folder: &folder,
        options: &[],
        save: None,
    };
    let start = |mode: u8, setup: Setup| {
        std::fs::write(&image, [mode, 7]).unwrap();
        Host::start(&setup)
    };

    // Every format gives the same true colours. A core that names none means
    // 1555, and the gaps between the rows never show.
    let black = [0, 0, 0, 255];
    let row = [
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
        [255; 4],
    ];
    let want = Image {
        width: 4,
        height: 2,
        pixels: Pixels::Direct([row, [black; 4]].concat()),
    };
    for mode in [0, 1, 2, 3] {
        let mut host = start(mode, setup).unwrap();
        host.step(1);
        assert_eq!(host.picture().unwrap(), want, "format {mode}");
    }

    let problem = |result: Result<Host, Error>| match result {
        Err(Error::Failed(text)) => text,
        Err(Error::Missing(text)) => panic!("missing: {text}"),
        Ok(_) => panic!("this should not start"),
    };
    assert!(problem(start(255, setup)).contains("refused"));
    let not_a_core = Setup {
        core: &image,
        ..setup
    };
    problem(start(0, not_a_core));
    for (options, says) in [
        ([("fake_speed", "warp")], "slow, fast"),
        ([("fake_sped", "fast")], "no option"),
    ] {
        let setup = Setup {
            options: &options,
            ..setup
        };
        assert!(problem(start(0, setup)).contains(says));
    }

    // A core that never shows a picture is not a black screen.
    for mode in [8, 9] {
        let mut host = start(mode, setup).unwrap();
        host.step(5);
        assert!(host.picture().is_err(), "mode {mode}");
    }

    let mut host = start(
        1,
        Setup {
            options: &[("fake_speed", "fast")],
            save: Some(b"saved"),
            ..setup
        },
    )
    .unwrap();
    assert!(
        problem(Host::start(&setup)).contains("drop the first"),
        "two at once"
    );
    assert_eq!(host.name(), "Fake 1");
    assert_eq!((host.frame_rate(), host.sample_rate()), (50.0, 150.0));
    assert_eq!(host.options()[0].choices, ["slow", "fast"]);

    // Pads, keys and the mouse.
    let a = pad_button("a").unwrap();
    host.pad(0, a | pad_button("up").unwrap());
    host.pad(1, 1);
    host.key(key_code("a").unwrap(), true);
    host.move_mouse(5, -3);
    host.mouse_button(MouseButton::Right, true);
    host.plug(1, Device::Mouse);
    host.step(2);
    let ram = host.memory(Memory::System).unwrap().to_vec();
    assert_eq!(ram[0], 1, "the first start of this core");
    assert_eq!(ram[1], 2, "frames");
    assert_eq!(u16::from_le_bytes([ram[2], ram[3]]), a | 1 << 4);
    assert_eq!(ram[4], 1, "the second pad");
    assert_eq!((ram[5], ram[6]), (5, 253), "the mouse moves once");
    assert_eq!(ram[7], 0b010, "the right mouse button");
    assert_eq!((ram[8], ram[9], ram[12]), (1, 97, 1), "the key is down");
    assert_eq!(ram[10], b'f', "the option");
    assert_eq!(ram[11], b'S', "the system file");
    assert_eq!(ram[16..18], [1, 2], "what is plugged in");
    host.key(97, false);
    host.step(1);
    let ram = host.memory(Memory::System).unwrap();
    assert_eq!((ram[8], ram[9], ram[12]), (0, 0, 2), "the key is up");

    // Three pairs for each of three frames, in the order they were made.
    let sound = host.take_sound().unwrap();
    assert_eq!(sound, [1, -1, 2, -2, 3, -3].repeat(3));
    assert!(host.take_sound().unwrap().is_empty());

    // Memory in and out.
    assert!(host.memory(Memory::Video).is_none());
    assert_eq!(&host.save().unwrap()[..6], b"saved\xff");
    host.write_memory(Memory::Save, 5, b" twice").unwrap();
    host.write_memory(Memory::System, 31, &[9]).unwrap();
    assert!(host.write_memory(Memory::System, 31, &[9, 9]).is_err());
    assert!(host.write_memory(Memory::Video, 0, &[1]).is_err());

    // Off and on: battery memory, disk, options and plugs stay. All else goes.
    host.power_cycle().unwrap();
    assert_eq!(host.frames(), 0);
    assert!(host.picture().is_err());
    host.step(1);
    assert_eq!(&host.save().unwrap()[..11], b"saved twice");
    let ram = host.memory(Memory::System).unwrap();
    assert_eq!(ram[0], 1, "the core does not remember that it ran before");
    assert_eq!(ram[1..9], [1, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!((ram[10], ram[31]), (b'f', 0));
    assert_eq!(ram[16..18], [1, 2]);

    // The core wrote to its disk once. The maker's file is as it was.
    assert_eq!(std::fs::read(host.image()).unwrap(), [1, 7, b'!']);
    drop(host);
    assert_eq!(std::fs::read(&image).unwrap(), [1, 7]);

    // Another thread waits for its turn and then gets it.
    let first = start(1, setup).unwrap();
    std::thread::scope(|scope| {
        let second = scope.spawn(|| Host::start(&setup).map(|host| host.frames()));
        drop(first);
        assert_eq!(second.join().unwrap(), Ok(0));
    });
}
