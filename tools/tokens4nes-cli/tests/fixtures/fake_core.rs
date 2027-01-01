//! An emulator core that emulates nothing. It shows what the host told it, so
//! the host can be tested everywhere without a real core.
//!
//! The first byte of the image picks the picture format: 0 for 1555, 1 for
//! 8888, 2 for 565, 3 to name none, 8 for no picture at all and 9 for one on
//! the graphics card. An image that starts with 255 is refused.

use std::ffi::{CStr, c_char, c_void};
use std::io::Write;
use std::sync::atomic::{AtomicU8, Ordering};

#[repr(C)]
struct Variable {
    key: *const c_char,
    value: *const c_char,
}
#[repr(C)]
struct Info {
    name: *const c_char,
    version: *const c_char,
    extensions: *const c_char,
    need_path: bool,
    block_extract: bool,
}
#[repr(C)]
struct AvInfo {
    size: [u32; 4],
    aspect: f32,
    fps: f64,
    sample_rate: f64,
}
#[repr(C)]
struct Game {
    path: *const c_char,
    data: *const u8,
    size: usize,
    meta: *const c_char,
}

type Environment = extern "C" fn(u32, *mut c_void) -> bool;
type Input = extern "C" fn(u32, u32, u32, u32) -> i16;

struct Core {
    environment: Option<Environment>,
    video: Option<extern "C" fn(*const c_void, u32, u32, usize)>,
    sample: Option<extern "C" fn(i16, i16)>,
    samples: Option<extern "C" fn(*const i16, usize) -> usize>,
    poll: Option<extern "C" fn()>,
    input: Option<Input>,
    mode: u8,
    path: String,
    ram: [u8; 32],
    save: [u8; 16],
}

static mut CORE: Core = Core {
    environment: None,
    video: None,
    sample: None,
    samples: None,
    poll: None,
    input: None,
    mode: 0,
    path: String::new(),
    ram: [0; 32],
    save: [0; 16],
};

/// Like a careless real core, this one never forgets that it ran before.
static STARTS: AtomicU8 = AtomicU8::new(0);
static KEY_EVENTS: AtomicU8 = AtomicU8::new(0);

fn core() -> &'static mut Core {
    // The host calls from one thread.
    unsafe { &mut *(&raw mut CORE) }
}

fn ask<T>(command: u32, value: &mut T) -> bool {
    core().environment.unwrap()(command, (&raw mut *value).cast())
}

extern "C" fn key_event(down: bool, code: u32, _: u32, _: u16) {
    KEY_EVENTS.fetch_add(1, Ordering::Relaxed);
    core().ram[9] = if down { code as u8 } else { 0 };
}

#[unsafe(no_mangle)]
extern "C" fn retro_api_version() -> u32 {
    1
}

#[unsafe(no_mangle)]
extern "C" fn retro_set_environment(environment: Environment) {
    core().environment = Some(environment);
    let mut variables = [
        Variable {
            key: c"fake_speed".as_ptr(),
            value: c"Speed; slow|fast".as_ptr(),
        },
        Variable {
            key: std::ptr::null(),
            value: std::ptr::null(),
        },
    ];
    ask(16, &mut variables);
}

#[unsafe(no_mangle)]
extern "C" fn retro_init() {
    core().ram = [0; 32];
    core().ram[0] = STARTS.fetch_add(1, Ordering::Relaxed) + 1;
}

#[unsafe(no_mangle)]
extern "C" fn retro_deinit() {}

#[unsafe(no_mangle)]
extern "C" fn retro_set_video_refresh(f: extern "C" fn(*const c_void, u32, u32, usize)) {
    core().video = Some(f);
}
#[unsafe(no_mangle)]
extern "C" fn retro_set_audio_sample(f: extern "C" fn(i16, i16)) {
    core().sample = Some(f);
}
#[unsafe(no_mangle)]
extern "C" fn retro_set_audio_sample_batch(f: extern "C" fn(*const i16, usize) -> usize) {
    core().samples = Some(f);
}
#[unsafe(no_mangle)]
extern "C" fn retro_set_input_poll(f: extern "C" fn()) {
    core().poll = Some(f);
}
#[unsafe(no_mangle)]
extern "C" fn retro_set_input_state(f: Input) {
    core().input = Some(f);
}
#[unsafe(no_mangle)]
extern "C" fn retro_set_controller_port_device(port: u32, device: u32) {
    core().ram[16 + port as usize] = device as u8;
}

#[unsafe(no_mangle)]
unsafe extern "C" fn retro_get_system_info(info: *mut Info) {
    unsafe {
        (*info).name = c"Fake".as_ptr();
        (*info).version = c"1".as_ptr();
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn retro_get_system_av_info(info: *mut AvInfo) {
    unsafe {
        (*info).fps = 50.0;
        (*info).sample_rate = 150.0;
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn retro_load_game(game: *const Game) -> bool {
    let core = core();
    let image = unsafe { std::slice::from_raw_parts((*game).data, (*game).size) };
    core.mode = image[0];
    core.path = unsafe { CStr::from_ptr((*game).path) }
        .to_str()
        .unwrap()
        .into();
    let mut format = u32::from(core.mode);
    if format < 3 {
        assert!(ask(10, &mut format));
    }
    format = 7;
    assert!(!ask(10, &mut format), "there is no format 7");
    let mut event: extern "C" fn(bool, u32, u32, u16) = key_event;
    assert!(ask(12, &mut event));
    let mut speed = Variable {
        key: c"fake_speed".as_ptr(),
        value: std::ptr::null(),
    };
    assert!(ask(15, &mut speed));
    core.ram[10] = unsafe { *speed.value } as u8;
    let mut folder: *const c_char = std::ptr::null();
    assert!(ask(9, &mut folder));
    let folder = unsafe { CStr::from_ptr(folder) }.to_str().unwrap();
    core.ram[11] =
        std::fs::read(std::path::Path::new(folder).join("system")).map_or(0, |bytes| bytes[0]);
    core.save = [0xff; 16];
    core.mode != 255
}

/// A disk machine writes to its disk.
#[unsafe(no_mangle)]
extern "C" fn retro_unload_game() {
    let file = std::fs::OpenOptions::new().append(true).open(&core().path);
    file.unwrap().write_all(b"!").unwrap();
}

#[unsafe(no_mangle)]
extern "C" fn retro_run() {
    let core = core();
    core.poll.unwrap()();
    let input = core.input.unwrap();
    core.ram[1] += 1;
    let all = input(0, 1, 0, 256) as u16;
    let one_by_one = (0..16).fold(0, |bits, id| bits | (input(0, 1, 0, id) as u16) << id);
    assert_eq!(all, one_by_one);
    core.ram[2..4].copy_from_slice(&all.to_le_bytes());
    core.ram[4] = input(1, 1, 0, 256) as u8;
    core.ram[5] = core.ram[5].wrapping_add(input(0, 2, 0, 0) as u8);
    core.ram[6] = core.ram[6].wrapping_add(input(0, 2, 0, 1) as u8);
    core.ram[7] = (0..3).fold(0, |bits, i| {
        bits | (input(0, 2, 0, [2, 3, 6][i]) as u8) << i
    });
    core.ram[8] = input(0, 3, 0, 97) as u8;
    core.ram[12] = KEY_EVENTS.load(Ordering::Relaxed);

    core.sample.unwrap()(1, -1);
    core.samples.unwrap()([2i16, -2, 3, -3].as_ptr(), 2);

    let video = core.video.unwrap();
    // Red, green, blue and white, then a second row of black, with a gap of
    // rubbish after each row.
    let small = |colors: [u16; 4]| {
        let mut rows = [0xaaaau16; 12];
        rows[..4].copy_from_slice(&colors);
        rows[6..10].fill(0);
        video(rows.as_ptr().cast(), 4, 2, 12);
    };
    match core.mode {
        1 => {
            let mut rows = [0xaaaa_aaaau32; 12];
            rows[..4].copy_from_slice(&[0xff0000, 0x00ff00, 0x0000ff, 0xffffff]);
            rows[6..10].fill(0);
            video(rows.as_ptr().cast(), 4, 2, 24);
        }
        2 => small([0xf800, 0x07e0, 0x001f, 0xffff]),
        8 => {}
        9 => video(usize::MAX as *const c_void, 4, 2, 0),
        _ => small([0x7c00, 0x03e0, 0x001f, 0x7fff]),
    }
    // The same picture again.
    video(std::ptr::null(), 4, 2, 0);
}

#[unsafe(no_mangle)]
extern "C" fn retro_get_memory_data(id: u32) -> *mut c_void {
    match id {
        0 => (&raw mut core().save).cast(),
        2 => (&raw mut core().ram).cast(),
        _ => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
extern "C" fn retro_get_memory_size(id: u32) -> usize {
    match id {
        0 => 16,
        2 => 32,
        _ => 0,
    }
}
