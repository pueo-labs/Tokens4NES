//! Headless libretro frontend, std only. One core per process: the libretro API
//! keeps its state in globals, and so does this file. Linux only, because the
//! cores come from the system package. Callers must report a missing core as
//! skipped and never as passed.
#![cfg(target_os = "linux")]

use std::ffi::{CStr, CString, c_char, c_void};
use std::path::Path;
use std::sync::Mutex;

unsafe extern "C" {
    fn dlopen(f: *const c_char, n: i32) -> *mut c_void;
    fn dlsym(h: *mut c_void, s: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
}

#[repr(C)]
struct Game {
    path: *const c_char,
    data: *const c_void,
    size: usize,
    meta: *const c_char,
}
#[repr(C)]
struct Info {
    name: *const c_char,
    version: *const c_char,
    ext: *const c_char,
    need_full: bool,
    block: bool,
}
#[repr(C)]
struct Var {
    key: *const c_char,
    value: *const c_char,
}

struct Shared {
    format: u32,
    width: usize,
    height: usize,
    frame: Vec<u8>,
    audio: Vec<i16>,
    pad: u16,
    options: Vec<(CString, CString)>,
}
static SHARED: Mutex<Shared> =
    Mutex::new(Shared { format: 0, width: 0, height: 0, frame: Vec::new(), audio: Vec::new(), pad: 0, options: Vec::new() });
static DIR: Mutex<Option<CString>> = Mutex::new(None);

fn shared() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(|e| e.into_inner())
}

extern "C" fn on_log(level: u32, fmt: *const c_char) {
    if level >= 3 && !fmt.is_null() {
        // SAFETY: the core passes a NUL-terminated format string.
        eprint!("core: {}", unsafe { CStr::from_ptr(fmt) }.to_string_lossy());
    }
}

extern "C" fn on_env(cmd: u32, d: *mut c_void) -> bool {
    // SAFETY: for each command id the libretro API fixes the type behind `d`.
    unsafe {
        match cmd & 0xFFFF {
            10 => {
                shared().format = *d.cast::<u32>();
                true
            }
            9 | 30 | 31 => {
                let dir = DIR.lock().unwrap_or_else(|e| e.into_inner());
                *d.cast::<*const c_char>() = dir.as_ref().map_or(std::ptr::null(), |s| s.as_ptr());
                true
            }
            3 => {
                *d.cast::<bool>() = true;
                true
            }
            27 => {
                *d.cast::<extern "C" fn(u32, *const c_char)>() = on_log;
                true
            }
            16 => {
                let mut p = d.cast::<Var>();
                let mut s = shared();
                while !(*p).key.is_null() {
                    let text = CStr::from_ptr((*p).value).to_string_lossy();
                    let value = text.split_once("; ").map_or("", |x| x.1).split('|').next().unwrap_or("");
                    // Plain square pixels: no television filter, no cropping.
                    let all: Vec<&str> = text.split_once("; ").map_or("", |x| x.1).split('|').collect();
                    let key = CStr::from_ptr((*p).key).to_string_lossy();
                    let want = if key.contains("overscan") { "disabled" } else if key == "nestopia_blargg_ntsc_filter" { "disabled" } else { value };
                    let value = if all.contains(&want) { want } else { value };
                    let value = CString::new(value).unwrap_or_default();
                    s.options.push((CStr::from_ptr((*p).key).to_owned(), value));
                    p = p.add(1);
                }
                true
            }
            15 => {
                let v = &mut *d.cast::<Var>();
                if v.key.is_null() {
                    return false;
                }
                let key = CStr::from_ptr(v.key);
                let s = shared();
                match s.options.iter().rev().find(|o| o.0.as_c_str() == key) {
                    Some(o) => {
                        v.value = o.1.as_ptr();
                        true
                    }
                    None => {
                        v.value = std::ptr::null();
                        false
                    }
                }
            }
            17 => {
                *d.cast::<bool>() = false;
                true
            }
            _ => false,
        }
    }
}

extern "C" fn on_video(p: *const c_void, w: u32, h: u32, pitch: usize) {
    if p.is_null() || p as usize == usize::MAX {
        return;
    }
    let mut s = shared();
    (s.width, s.height) = (w as usize, h as usize);
    let format = s.format;
    s.frame.clear();
    for y in 0..h as usize {
        // SAFETY: the core owns `h` rows of `pitch` bytes for this call.
        let row = unsafe { p.cast::<u8>().add(y * pitch) };
        for x in 0..w as usize {
            let rgb = if format == 1 {
                // SAFETY: XRGB8888 rows hold `w` four-byte pixels.
                let v = unsafe { row.add(x * 4).cast::<u32>().read_unaligned() };
                [(v >> 16) as u8, (v >> 8) as u8, v as u8]
            } else {
                // SAFETY: the other two formats hold `w` two-byte pixels.
                let v = u32::from(unsafe { row.add(x * 2).cast::<u16>().read_unaligned() });
                if format == 2 {
                    [((v >> 11) << 3) as u8, (((v >> 5) & 63) << 2) as u8, ((v & 31) << 3) as u8]
                } else {
                    [(((v >> 10) & 31) << 3) as u8, (((v >> 5) & 31) << 3) as u8, ((v & 31) << 3) as u8]
                }
            };
            s.frame.extend(rgb);
        }
    }
}
extern "C" fn on_sample(l: i16, r: i16) {
    shared().audio.push(((i32::from(l) + i32::from(r)) / 2) as i16);
}
extern "C" fn on_batch(p: *const i16, n: usize) -> usize {
    let mut s = shared();
    for i in 0..n {
        // SAFETY: the core passes `n` stereo pairs.
        let (l, r) = unsafe { (*p.add(i * 2), *p.add(i * 2 + 1)) };
        s.audio.push(((i32::from(l) + i32::from(r)) / 2) as i16);
    }
    n
}
extern "C" fn on_poll() {}
extern "C" fn on_input(port: u32, device: u32, _index: u32, id: u32) -> i16 {
    if port != 0 || device != 1 {
        return 0;
    }
    let pad = shared().pad;
    if id == 256 { pad as i16 } else { i16::from(id < 16 && pad >> id & 1 != 0) }
}

/// NES controller byte (A B Select Start Up Down Left Right, high bit first)
/// to libretro joypad ids.
fn joypad(mask: u8) -> u16 {
    const ID: [u16; 8] = [7, 6, 5, 4, 3, 2, 0, 8];
    (0..8).filter(|b| mask >> b & 1 != 0).fold(0, |m, b| m | 1 << ID[b])
}

pub struct Core {
    lib: *mut c_void,
    pub name: String,
    pub rate: f64,
    content: Vec<u8>,
    path: CString,
    _scratch: crate::run_directory::RunDirectory,
}

macro_rules! sym {
    ($lib:expr, $name:literal, $t:ty) => {{
        let p = dlsym($lib, $name.as_ptr());
        if p.is_null() {
            return Err(format!("core has no {}", $name.to_string_lossy()));
        }
        std::mem::transmute::<*mut c_void, $t>(p)
    }};
}

impl Core {
    pub fn open(core: &Path, rom: &Path, sram: Option<&[u8]>) -> Result<Self, String> {
        let scratch = crate::run_directory::RunDirectory::create(&std::env::temp_dir())?;
        let text = |p: &Path| CString::new(p.to_string_lossy().as_bytes()).map_err(|e| e.to_string());
        *DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(text(&scratch.0)?);
        let content = std::fs::read(rom).map_err(|e| format!("{}: {e}", rom.display()))?;
        // SAFETY: symbols are looked up by their libretro API names and used with
        // the signatures that API fixes. `self` keeps the content alive.
        unsafe {
            let lib = dlopen(text(core)?.as_ptr(), 2);
            if lib.is_null() {
                return Err(CStr::from_ptr(dlerror()).to_string_lossy().into_owned());
            }
            sym!(lib, c"retro_set_environment", extern "C" fn(extern "C" fn(u32, *mut c_void) -> bool))(on_env);
            sym!(lib, c"retro_init", extern "C" fn())();
            sym!(lib, c"retro_set_video_refresh", extern "C" fn(extern "C" fn(*const c_void, u32, u32, usize)))(on_video);
            sym!(lib, c"retro_set_audio_sample", extern "C" fn(extern "C" fn(i16, i16)))(on_sample);
            sym!(lib, c"retro_set_audio_sample_batch", extern "C" fn(extern "C" fn(*const i16, usize) -> usize))(on_batch);
            sym!(lib, c"retro_set_input_poll", extern "C" fn(extern "C" fn()))(on_poll);
            sym!(lib, c"retro_set_input_state", extern "C" fn(extern "C" fn(u32, u32, u32, u32) -> i16))(on_input);
            let mut info: Info = std::mem::zeroed();
            sym!(lib, c"retro_get_system_info", extern "C" fn(*mut Info))(&mut info);
            let name = format!(
                "{} {}",
                CStr::from_ptr(info.name).to_string_lossy(),
                CStr::from_ptr(info.version).to_string_lossy()
            );
            let mut core = Self { lib, name, rate: 44100.0, content, path: text(rom)?, _scratch: scratch };
            core.insert(sram)?;
            Ok(core)
        }
    }

    fn insert(&mut self, sram: Option<&[u8]>) -> Result<(), String> {
        // SAFETY: as in `open`. The save memory pointer is valid while a game is loaded.
        unsafe {
            let game = Game {
                path: self.path.as_ptr(),
                data: self.content.as_ptr().cast(),
                size: self.content.len(),
                meta: std::ptr::null(),
            };
            if !sym!(self.lib, c"retro_load_game", extern "C" fn(*const Game) -> bool)(&game) {
                return Err(format!("{} refused the cartridge", self.name));
            }
            let mut av = [0u64; 16];
            sym!(self.lib, c"retro_get_system_av_info", extern "C" fn(*mut c_void))(av.as_mut_ptr().cast());
            let bytes: Vec<u8> = av.iter().flat_map(|v| v.to_ne_bytes()).collect();
            let rate = f64::from_ne_bytes(bytes[32..40].try_into().map_err(|_| "av info")?);
            if rate > 1000.0 {
                self.rate = rate;
            }
            if let Some(saved) = sram {
                let (p, n) = self.memory(0)?;
                std::ptr::copy_nonoverlapping(saved.as_ptr(), p, n.min(saved.len()));
            }
        }
        Ok(())
    }

    /// Pull the cartridge and put it back with only its battery memory kept.
    pub fn power_cycle(&mut self, sram: Option<&[u8]>) -> Result<(), String> {
        // SAFETY: the API allows loading again after an unload.
        unsafe { sym!(self.lib, c"retro_unload_game", extern "C" fn())() };
        self.insert(sram)
    }

    fn memory(&self, id: u32) -> Result<(*mut u8, usize), String> {
        // SAFETY: both calls only return a pointer and its length.
        let (p, n) = unsafe {
            (
                sym!(self.lib, c"retro_get_memory_data", extern "C" fn(u32) -> *mut c_void)(id).cast::<u8>(),
                sym!(self.lib, c"retro_get_memory_size", extern "C" fn(u32) -> usize)(id),
            )
        };
        if p.is_null() || n == 0 { Err(format!("{} does not expose memory {id}", self.name)) } else { Ok((p, n)) }
    }

    pub fn step(&mut self, pad: u8) -> Result<(), String> {
        shared().pad = joypad(pad);
        // SAFETY: a game is loaded. No lock is held while the core calls back.
        unsafe { sym!(self.lib, c"retro_run", extern "C" fn())() };
        Ok(())
    }

    pub fn ram(&self) -> Result<Vec<u8>, String> {
        let (p, n) = self.memory(2)?;
        // SAFETY: the core owns `n` bytes here until the next call into it.
        Ok(unsafe { std::slice::from_raw_parts(p, n) }.to_vec())
    }
    pub fn sram(&self) -> Result<Vec<u8>, String> {
        let (p, n) = self.memory(0)?;
        // SAFETY: as in `ram`.
        Ok(unsafe { std::slice::from_raw_parts(p, n) }.to_vec())
    }
    /// Width, height and RGB bytes of the last frame.
    pub fn frame(&self) -> (usize, usize, Vec<u8>) {
        let s = shared();
        (s.width, s.height, s.frame.clone())
    }
    pub fn take_audio(&mut self) -> Vec<i16> {
        std::mem::take(&mut shared().audio)
    }
}
