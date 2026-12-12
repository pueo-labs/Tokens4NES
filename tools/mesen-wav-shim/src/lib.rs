//! Preload library for `tokens4nes-cli apu-reference` (Linux only).
//!
//! MesenCE exports its WAV recorder from `MesenCore.so` (`WaveRecord`, `WaveStop`)
//! but does not expose it to Lua. Loaded with `LD_PRELOAD`, this library starts a
//! thread that waits until MesenCE has loaded its core and reports a running game,
//! then starts the recorder. The handshake uses files next to the output path in
//! `TOKENS4NES_WAV`:
//!
//! - `<wav>.rec` is written once recording has started. The host waits for it
//!   before it lets the driver run any frame, so the file starts at frame 0.
//! - When the host deletes `<wav>.rec`, the recorder is stopped and `<wav>.done`
//!   is written. If the game stops first, the recorder is stopped as well.
//!
//! Nothing happens when `TOKENS4NES_WAV` is unset. The library calls only the
//! exported MesenCE functions and the C library.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[repr(C)]
struct DlPhdrInfo {
    addr: usize,
    name: *const c_char,
}

unsafe extern "C" {
    fn dlopen(file: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dl_iterate_phdr(
        callback: unsafe extern "C" fn(*mut DlPhdrInfo, usize, *mut c_void) -> c_int,
        data: *mut c_void,
    ) -> c_int;
}

const RTLD_NOW: c_int = 2;
const RTLD_NOLOAD: c_int = 4;

#[used]
#[unsafe(link_section = ".init_array")]
static START: extern "C" fn() = start;

extern "C" fn start() {
    let Some(wav) = std::env::var_os("TOKENS4NES_WAV") else { return };
    // Children of MesenCE must not record again.
    // SAFETY: runs in the loader's constructor, before the host starts threads.
    unsafe { std::env::remove_var("LD_PRELOAD") };
    let _ = std::thread::Builder::new()
        .name("tokens4nes-wav".into())
        .spawn(move || {
            if let Err(e) = record(PathBuf::from(wav)) {
                eprintln!("mesen-wav-shim: {e}");
            }
        });
}

unsafe extern "C" fn find_core(info: *mut DlPhdrInfo, _: usize, out: *mut c_void) -> c_int {
    // SAFETY: the loader passes a valid entry; `out` is the caller's Option<CString>.
    let name = unsafe { (*info).name };
    if name.is_null() {
        return 0;
    }
    let path = unsafe { CStr::from_ptr(name) };
    if path.to_bytes().ends_with(b"/MesenCore.so") || path.to_bytes() == b"MesenCore.so" {
        unsafe { *(out as *mut Option<CString>) = Some(path.to_owned()) };
        return 1;
    }
    0
}

fn core() -> Option<*mut c_void> {
    let mut found: Option<CString> = None;
    // SAFETY: `found` outlives the iteration and matches the callback's cast.
    unsafe { dl_iterate_phdr(find_core, &mut found as *mut _ as *mut c_void) };
    let path = found?;
    // SAFETY: RTLD_NOLOAD only returns a handle for a library already loaded.
    let handle = unsafe { dlopen(path.as_ptr(), RTLD_NOW | RTLD_NOLOAD) };
    (!handle.is_null()).then_some(handle)
}

fn symbol(handle: *mut c_void, name: &CStr) -> Result<*mut c_void, String> {
    // SAFETY: `handle` is a live library handle and `name` is NUL-terminated.
    let f = unsafe { dlsym(handle, name.as_ptr()) };
    if f.is_null() { Err(format!("MesenCore.so does not export {name:?}")) } else { Ok(f) }
}

fn record(wav: PathBuf) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(300);
    let handle = loop {
        if let Some(h) = core() {
            break h;
        }
        if Instant::now() > deadline {
            return Err("MesenCore.so never loaded".into());
        }
        std::thread::sleep(Duration::from_millis(2));
    };
    // SAFETY: signatures from MesenCE's InteropDLL exports:
    // bool IsRunning(), void WaveRecord(char*), void WaveStop(), bool WaveIsRecording().
    let is_running: extern "C" fn() -> bool = unsafe { std::mem::transmute(symbol(handle, c"IsRunning")?) };
    let wave_record: extern "C" fn(*const c_char) = unsafe { std::mem::transmute(symbol(handle, c"WaveRecord")?) };
    let wave_stop: extern "C" fn() = unsafe { std::mem::transmute(symbol(handle, c"WaveStop")?) };
    let is_recording: extern "C" fn() -> bool = unsafe { std::mem::transmute(symbol(handle, c"WaveIsRecording")?) };
    while !is_running() {
        if Instant::now() > deadline {
            return Err("no game started".into());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let path = CString::new(wav.as_os_str().as_encoded_bytes()).map_err(|e| e.to_string())?;
    wave_record(path.as_ptr());
    if !is_recording() {
        return Err("WaveRecord did not start".into());
    }
    let marker = |ext: &str| {
        let mut p = wav.clone().into_os_string();
        p.push(ext);
        PathBuf::from(p)
    };
    std::fs::write(marker(".rec"), b"recording\n").map_err(|e| e.to_string())?;
    while marker(".rec").exists() && is_running() {
        std::thread::sleep(Duration::from_millis(1));
    }
    wave_stop();
    std::fs::write(marker(".done"), b"stopped\n").map_err(|e| e.to_string())
}
