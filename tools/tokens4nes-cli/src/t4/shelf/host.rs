//! Plays an image in a full emulator core, with no window and no sound card.
//!
//! A core is a library that follows the libretro interface. Cores are never
//! shipped or downloaded, so a missing one is its own answer,
//! [`Error::Missing`], and must never be reported as a pass.
//!
//! The image is copied into a private folder first and the copy is played. A
//! core that writes to its disk changes only the copy, see [`Host::image`].
//!
//! Cores keep their state in globals, so one host exists at a time in a
//! process, and a second one waits for the first to be dropped. Some cores also
//! do not start cleanly twice. A core that was used before in this process, or
//! that is switched off and on, is therefore loaded again from a fresh copy of
//! its file. That costs the size of the core each time, so give a long series
//! of cold starts several processes.

use super::png::{Color, Image, Pixels};
use std::ffi::{CStr, CString, c_char, c_void};
use std::fmt;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::thread::{self, ThreadId};

/// The most sound kept between two calls of [`Host::take_sound`], in samples.
/// This is about five minutes of stereo.
const MAX_SOUND: usize = 1 << 25;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The core is not installed, or cores cannot be loaded on this system.
    Missing(String),
    /// The core is here and something went wrong.
    Failed(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Missing(text) | Error::Failed(text) => f.write_str(text),
        }
    }
}

impl std::error::Error for Error {}

fn failed(text: impl Into<String>) -> Error {
    Error::Failed(text.into())
}

/// The places a core may be installed, most wanted first. The variable
/// `T4_CORES` adds folders at the front, written like `PATH`.
pub fn core_folders() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if let Some(own) = std::env::var_os("T4_CORES") {
        folders.extend(std::env::split_paths(&own).filter(|p| !p.as_os_str().is_empty()));
    }
    let under = |variable: &str, rest: &str| {
        std::env::var_os(variable).map(|base| PathBuf::from(base).join(rest))
    };
    if cfg!(windows) {
        folders.extend(under("APPDATA", "RetroArch/cores"));
    } else if cfg!(target_os = "macos") {
        folders.extend(under("HOME", "Library/Application Support/RetroArch/cores"));
    } else {
        folders.extend(["/usr/lib/libretro", "/usr/local/lib/libretro"].map(PathBuf::from));
        let multiarch = format!("/usr/lib/{}-linux-gnu/libretro", std::env::consts::ARCH);
        folders.push(multiarch.into());
        folders.extend(under("HOME", ".config/retroarch/cores"));
    }
    folders
}

/// Find an installed core by its short name, the part before `_libretro`.
pub fn find_core(name: &str) -> Option<PathBuf> {
    let file = format!("{name}_libretro{}", std::env::consts::DLL_SUFFIX);
    core_folders()
        .into_iter()
        .map(|folder| folder.join(&file))
        .find(|path| path.is_file())
}

/// The pad button called `name`, as a bit for [`Host::pad`]. The names are
/// those of the libretro pad, which has more buttons than most machines.
pub fn pad_button(name: &str) -> Option<u16> {
    const NAMES: [&str; 16] = [
        "b", "y", "select", "start", "up", "down", "left", "right", "a", "x", "l", "r", "l2", "r2",
        "l3", "r3",
    ];
    NAMES.iter().position(|n| *n == name).map(|bit| 1 << bit)
}

/// The key called `name`, as a code for [`Host::key`]. A printable key is the
/// character it gives without shift, such as `a`, `7` or `;`.
pub fn key_code(name: &str) -> Option<u32> {
    if let [byte @ b'!'..=b'~'] = name.as_bytes() {
        return (!byte.is_ascii_uppercase()).then_some(u32::from(*byte));
    }
    if let Some(number) = name.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
        return (1..=15).contains(&number).then_some(281 + number);
    }
    Some(match name {
        "backspace" => 8,
        "tab" => 9,
        "return" => 13,
        "pause" => 19,
        "escape" => 27,
        "space" => 32,
        "delete" => 127,
        "up" => 273,
        "down" => 274,
        "right" => 275,
        "left" => 276,
        "insert" => 277,
        "home" => 278,
        "end" => 279,
        "pageup" => 280,
        "pagedown" => 281,
        "capslock" => 301,
        "rshift" => 303,
        "lshift" => 304,
        "rctrl" => 305,
        "lctrl" => 306,
        "ralt" => 307,
        "lalt" => 308,
        "rmeta" => 309,
        "lmeta" => 310,
        _ => return None,
    })
}

/// A device for [`Host::plug`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    None = 0,
    Pad = 1,
    Mouse = 2,
    Keyboard = 3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

/// Parts of the machine that a core may show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Memory {
    /// Battery memory: what survives when the power goes off.
    Save = 0,
    Clock = 1,
    System = 2,
    Video = 3,
}

/// What to play, and how.
#[derive(Clone, Copy, Debug)]
pub struct Setup<'a> {
    pub core: &'a Path,
    /// The cartridge, disk or program. It is copied and never changed.
    pub image: &'a Path,
    /// A private folder for this run. The core keeps its files here and looks
    /// here for system files, so put those in before starting.
    pub folder: &'a Path,
    /// Core options that differ from the core's own choice. An option or a
    /// value that the core does not offer is an error.
    pub options: &'a [(&'a str, &'a str)],
    /// Battery memory left by an earlier run.
    pub save: Option<&'a [u8]>,
}

/// A running machine.
pub struct Host {
    api: Api,
    core: PathBuf,
    folder: PathBuf,
    image: PathBuf,
    image_text: CString,
    bytes: Vec<u8>,
    name: String,
    plugged: Vec<(u32, Device)>,
    frames: u64,
    started: bool,
    loaded: bool,
    _only: Turn,
    /// The core expects every call from the thread that started it.
    _same_thread: PhantomData<*const ()>,
}

impl Host {
    /// Switch the machine on. No frame has run when this returns.
    pub fn start(setup: &Setup) -> Result<Self, Error> {
        if !setup.core.is_file() {
            let core = setup.core.display();
            return Err(Error::Missing(format!("no emulator core at {core}")));
        }
        let turn = Turn::take()?;
        let full = |path: &Path| {
            std::path::absolute(path).map_err(|e| failed(format!("{}: {e}", path.display())))
        };
        let folder = full(setup.folder)?;
        let image = copy_image(setup.image, &folder)?;
        let bytes = std::fs::read(&image)
            .map_err(|e| failed(format!("cannot read {}: {e}", image.display())))?;
        *state() = Some(State {
            folder: keep(path_text(&folder)?),
            wanted: setup
                .options
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect(),
            ..State::default()
        });
        let core = full(setup.core)?;
        let mut host = Self {
            api: Api::load(&core, &folder)?,
            core,
            folder,
            image_text: CString::new(path_text(&image)?).map_err(|e| failed(e.to_string()))?,
            image,
            bytes,
            name: String::new(),
            plugged: vec![(0, Device::Pad)],
            frames: 0,
            started: false,
            loaded: false,
            _only: turn,
            _same_thread: PhantomData,
        };
        host.switch_on(setup.save)?;
        Ok(host)
    }

    fn switch_on(&mut self, save: Option<&[u8]>) -> Result<(), Error> {
        let api = &self.api;
        let mut info = SystemInfo::empty();
        // SAFETY: these are the calls, and the order, that libretro asks for.
        // Some cores keep the callbacks in an object that retro_init makes, so
        // all but the first are set after it.
        unsafe {
            (api.set_environment)(on_environment);
            (api.init)();
            self.started = true;
            (api.set_video_refresh)(on_video);
            (api.set_audio_sample)(on_sample);
            (api.set_audio_sample_batch)(on_samples);
            (api.set_input_poll)(on_poll);
            (api.set_input_state)(on_input);
            (api.get_system_info)(&mut info);
            self.name = format!("{} {}", text(info.name), text(info.version));
        }
        let game = Game {
            path: self.image_text.as_ptr(),
            data: if info.need_path {
                std::ptr::null()
            } else {
                self.bytes.as_ptr().cast()
            },
            size: if info.need_path { 0 } else { self.bytes.len() },
            meta: std::ptr::null(),
        };
        // SAFETY: `game` and what it points to outlive the call, and the image
        // bytes live as long as the host.
        if !unsafe { (api.load_game)(&game) } {
            let log = with(|s| s.log.join(" ")).unwrap_or_default();
            return Err(failed(format!(
                "{} refused the image. {log}",
                self.name.trim()
            )));
        }
        self.loaded = true;
        if let Some(problem) = with(State::option_problem).flatten() {
            return Err(failed(problem));
        }
        // SAFETY: a game is loaded. Some cores set up sound only when asked this.
        unsafe {
            let mut av = AvInfo::default();
            (api.get_system_av_info)(&mut av);
            with(|s| s.timing = (av.fps, av.sample_rate));
            for &(port, device) in &self.plugged {
                (api.set_controller_port_device)(port, device as u32);
            }
        }
        match save {
            Some(save) => self.write_memory(Memory::Save, 0, save),
            None => Ok(()),
        }
    }

    fn switch_off(&mut self) {
        // SAFETY: each call undoes one that `switch_on` made.
        unsafe {
            if std::mem::take(&mut self.loaded) {
                (self.api.unload_game)();
            }
            if std::mem::take(&mut self.started) {
                (self.api.deinit)();
            }
        }
    }

    /// Switch off and on again. Battery memory and disks keep their contents,
    /// everything else starts over and nothing is held down.
    pub fn power_cycle(&mut self) -> Result<(), Error> {
        let save = self.save();
        self.switch_off();
        self.frames = 0;
        with(State::power_off);
        self.api = Api::load(&self.core, &self.folder)?;
        self.switch_on(save.as_deref())
    }

    /// Run `frames` pictures' worth of time.
    pub fn step(&mut self, frames: u32) {
        for _ in 0..frames {
            with(State::next_mouse_step);
            // SAFETY: a game is loaded, and no lock is held for the callbacks.
            unsafe { (self.api.run)() };
            self.frames += 1;
        }
    }

    /// Frames since the power came on.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// The core's name and version, for reports.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The copy of the image that is being played. Disk writes land here.
    pub fn image(&self) -> &Path {
        &self.image
    }

    /// Frames per second.
    pub fn frame_rate(&self) -> f64 {
        with(|s| s.timing.0).unwrap_or_default()
    }

    /// Stereo sample pairs per second.
    pub fn sample_rate(&self) -> f64 {
        with(|s| s.timing.1).unwrap_or_default()
    }

    /// Every option the core offers, its choices and the value in use.
    pub fn options(&self) -> Vec<CoreOption> {
        with(|s| s.options.clone()).unwrap_or_default()
    }

    /// Connect a device. A new machine has one pad, in port 0.
    pub fn plug(&mut self, port: u32, device: Device) {
        self.plugged.retain(|(p, _)| *p != port);
        self.plugged.push((port, device));
        // SAFETY: a game is loaded.
        unsafe { (self.api.set_controller_port_device)(port, device as u32) };
    }

    /// Hold exactly these buttons on the pad in `port`, 0 to 3, until the next
    /// call. See [`pad_button`].
    pub fn pad(&mut self, port: usize, buttons: u16) {
        with(|s| s.pads[port] = buttons);
    }

    /// Press or release a key. See [`key_code`].
    pub fn key(&mut self, code: u32, down: bool) {
        let event = with(|s| {
            s.keys.retain(|&key| key != code);
            if down {
                s.keys.push(code);
            }
            s.key_event
        });
        if let Some(event) = event.flatten() {
            // SAFETY: the core gave us this function for exactly this.
            unsafe { event(down, code, 0, 0) };
        }
    }

    /// Move the mouse. The core sees the movement during the next frame.
    pub fn move_mouse(&mut self, right: i32, down: i32) {
        with(|s| {
            s.mouse_ahead.0 = s.mouse_ahead.0.saturating_add(right);
            s.mouse_ahead.1 = s.mouse_ahead.1.saturating_add(down);
        });
    }

    pub fn mouse_button(&mut self, button: MouseButton, down: bool) {
        with(|s| s.mouse_buttons[button as usize] = down);
    }

    /// The newest picture.
    pub fn picture(&self) -> Result<Image, Error> {
        with(|s| {
            if s.needs_graphics_card {
                return Err(failed(
                    "this core draws with the graphics card. Choose its software mode",
                ));
            }
            if s.pixels.is_empty() {
                return Err(failed("the core has not shown a picture yet"));
            }
            Ok(Image {
                width: s.width,
                height: s.height,
                pixels: Pixels::Direct(colors(s.format, &s.pixels)),
            })
        })
        .unwrap_or_else(|| Err(failed("the machine is off")))
    }

    /// The sound since the last call, left and right alternating.
    pub fn take_sound(&mut self) -> Result<Vec<i16>, Error> {
        let (sound, lost) = with(|s| (std::mem::take(&mut s.sound), std::mem::take(&mut s.lost)))
            .unwrap_or_default();
        if lost {
            return Err(failed("too much sound has piled up. Take it more often"));
        }
        Ok(sound)
    }

    fn region(&self, memory: Memory) -> Option<(*mut u8, usize)> {
        // SAFETY: both calls only report a pointer and its length.
        let (data, size) = unsafe {
            (
                (self.api.get_memory_data)(memory as u32).cast::<u8>(),
                (self.api.get_memory_size)(memory as u32),
            )
        };
        (!data.is_null() && size > 0).then_some((data, size))
    }

    /// Look at the machine's memory. `None` means the core does not show this
    /// part. One core stops showing its memory when asked too early, so before
    /// the first frame the answer is always `None`, except for battery memory.
    pub fn memory(&self, memory: Memory) -> Option<&[u8]> {
        if self.frames == 0 && memory != Memory::Save {
            return None;
        }
        let (data, size) = self.region(memory)?;
        // SAFETY: the core keeps this memory while the game is loaded. It only
        // changes in calls that need `&mut self`.
        Some(unsafe { std::slice::from_raw_parts(data, size) })
    }

    /// Change the machine's memory, for example to give it a random start.
    pub fn write_memory(&mut self, memory: Memory, at: usize, bytes: &[u8]) -> Result<(), Error> {
        let Some((data, size)) = self.region(memory) else {
            let name = format!("{memory:?}").to_lowercase();
            return Err(failed(format!(
                "{} shows no {name} memory for this image",
                self.name
            )));
        };
        if at > size || bytes.len() > size - at {
            return Err(failed(format!(
                "{} bytes do not fit at {at} in {size} bytes of memory",
                bytes.len()
            )));
        }
        // SAFETY: the range was just checked, and `bytes` is our own memory.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), data.add(at), bytes.len()) };
        Ok(())
    }

    /// Battery memory as it would be if the power went off now.
    pub fn save(&self) -> Option<Vec<u8>> {
        self.memory(Memory::Save).map(<[u8]>::to_vec)
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.switch_off();
        *state() = None;
    }
}

fn path_text(path: &Path) -> Result<&str, Error> {
    path.to_str()
        .ok_or_else(|| failed(format!("{} is not plain text", path.display())))
}

/// Copy the image to where the core may change it.
fn copy_image(image: &Path, folder: &Path) -> Result<PathBuf, Error> {
    let problem = |e: std::io::Error| failed(format!("cannot copy {}: {e}", image.display()));
    let name = image
        .file_name()
        .ok_or_else(|| failed(format!("{} is not a file", image.display())))?;
    let home = folder.join("image");
    std::fs::create_dir_all(&home).map_err(problem)?;
    let copy = home.join(name);
    let same = match (image.canonicalize(), copy.canonicalize()) {
        (Ok(from), Ok(to)) => from == to,
        _ => false,
    };
    if !same {
        std::fs::copy(image, &copy).map_err(problem)?;
    }
    Ok(copy)
}

/// The file to load for a core that nothing in this process has used yet. The
/// system recognises a library it has already loaded, but not a copy of it.
fn unused_core(core: &Path, folder: &Path) -> Result<PathBuf, Error> {
    static USED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    let mut used = lock(&USED);
    if !used.iter().any(|path| path == core) {
        used.push(core.to_path_buf());
        return Ok(core.to_path_buf());
    }
    let problem = |e: std::io::Error| failed(format!("cannot copy {}: {e}", core.display()));
    let home = (0..)
        .map(|n| folder.join(format!("core-{n}")))
        .find(|home| !home.exists())
        .unwrap_or_default();
    std::fs::create_dir_all(&home).map_err(problem)?;
    let copy = home.join(core.file_name().unwrap_or_default());
    std::fs::copy(core, &copy).map_err(problem)?;
    Ok(copy)
}

/// The right to be the one host in this process.
struct Turn;

static OWNER: Mutex<Option<ThreadId>> = Mutex::new(None);
static FREE: Condvar = Condvar::new();

impl Turn {
    fn take() -> Result<Self, Error> {
        let me = thread::current().id();
        let mut owner = lock(&OWNER);
        while let Some(other) = *owner {
            if other == me {
                return Err(failed("drop the first machine before starting another"));
            }
            owner = FREE.wait(owner).unwrap_or_else(|e| e.into_inner());
        }
        *owner = Some(me);
        Ok(Self)
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        *lock(&OWNER) = None;
        FREE.notify_one();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// One setting of a core.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreOption {
    pub name: String,
    pub value: String,
    pub choices: Vec<String>,
}

/// What the callbacks share with the host. Some cores call back from their own
/// threads, so this is locked, and never while the core is being called.
#[derive(Default)]
struct State {
    folder: &'static CStr,
    format: u32,
    width: usize,
    height: usize,
    /// Rows without the gaps the core may leave between them.
    pixels: Vec<u8>,
    needs_graphics_card: bool,
    sound: Vec<i16>,
    lost: bool,
    timing: (f64, f64),
    wanted: Vec<(String, String)>,
    options: Vec<CoreOption>,
    pads: [u16; 4],
    keys: Vec<u32>,
    key_event: Option<KeyEvent>,
    mouse_ahead: (i32, i32),
    mouse: (i16, i16),
    mouse_buttons: [bool; 3],
    /// The last few complaints of the core, for error messages.
    log: Vec<String>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn state() -> MutexGuard<'static, Option<State>> {
    lock(&STATE)
}

fn with<T>(work: impl FnOnce(&mut State) -> T) -> Option<T> {
    state().as_mut().map(work)
}

impl State {
    fn power_off(&mut self) {
        *self = State {
            folder: self.folder,
            wanted: std::mem::take(&mut self.wanted),
            ..State::default()
        };
    }

    /// Hand the core one frame of mouse movement. A longer way takes more.
    fn next_mouse_step(&mut self) {
        let step = |ahead: &mut i32| {
            let now = (*ahead).clamp(i16::MIN.into(), i16::MAX.into());
            *ahead -= now;
            now as i16
        };
        self.mouse = (step(&mut self.mouse_ahead.0), step(&mut self.mouse_ahead.1));
    }

    /// Note an option the core offers, written `Title; first|second|third`.
    /// The first choice is the core's own.
    fn offer(&mut self, name: String, text: &str) {
        let choices: Vec<String> = text
            .split_once("; ")
            .map_or("", |(_, choices)| choices)
            .split('|')
            .map(Into::into)
            .collect();
        let wanted = self.wanted.iter().find(|(n, _)| *n == name);
        let value = wanted.map_or(&choices[0], |(_, value)| value).clone();
        self.options.retain(|option| option.name != name);
        self.options.push(CoreOption {
            name,
            value,
            choices,
        });
    }

    /// An option that was asked for and that the core would quietly ignore.
    fn option_problem(&mut self) -> Option<String> {
        self.wanted.iter().find_map(|(name, value)| {
            let Some(option) = self.options.iter().find(|o| o.name == *name) else {
                return Some(format!("this core has no option {name}"));
            };
            let known = option.choices.contains(value);
            (!known).then(|| {
                let choices = option.choices.join(", ");
                format!("option {name} cannot be {value:?}. Choices: {choices}")
            })
        })
    }
}

/// Text that stays valid for ever. Cores hold on to what we give them, even
/// past their own shutdown. Each different text is kept once.
fn keep(text: &str) -> &'static CStr {
    static KEPT: Mutex<Vec<&'static CStr>> = Mutex::new(Vec::new());
    let mut kept = lock(&KEPT);
    if let Some(known) = kept.iter().find(|k| k.to_bytes() == text.as_bytes()) {
        return known;
    }
    let text = CString::new(text.replace('\0', "")).unwrap_or_default();
    let text: &'static CStr = Box::leak(text.into_boxed_c_str());
    kept.push(text);
    text
}

/// # Safety
/// `text` is null or a C string.
unsafe fn text(text: *const c_char) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: promised by the caller.
    unsafe { CStr::from_ptr(text) }
        .to_string_lossy()
        .into_owned()
}

const ROW_1555: u32 = 0;
const ROW_8888: u32 = 1;
const ROW_565: u32 = 2;

/// Turn a core's pixels into colours. A core that names no format uses 1555.
fn colors(format: u32, pixels: &[u8]) -> Vec<Color> {
    // Spread 5 or 6 bits over 8, so that full stays full and none stays none.
    let five = |v: u16| ((v & 31) << 3 | (v & 31) >> 2) as u8;
    let six = |v: u16| ((v & 63) << 2 | (v & 63) >> 4) as u8;
    let two = pixels
        .as_chunks()
        .0
        .iter()
        .map(|two| u16::from_ne_bytes(*two));
    match format {
        ROW_8888 => pixels
            .as_chunks()
            .0
            .iter()
            .map(|four| {
                let [_, r, g, b] = u32::from_ne_bytes(*four).to_be_bytes();
                [r, g, b, 255]
            })
            .collect(),
        ROW_565 => two
            .map(|v| [five(v >> 11), six(v >> 5), five(v), 255])
            .collect(),
        _ => two
            .map(|v| [five(v >> 10), five(v >> 5), five(v), 255])
            .collect(),
    }
}

// From here on: the libretro interface.

#[repr(C)]
struct Game {
    path: *const c_char,
    data: *const c_void,
    size: usize,
    meta: *const c_char,
}

#[repr(C)]
struct SystemInfo {
    name: *const c_char,
    version: *const c_char,
    extensions: *const c_char,
    need_path: bool,
    block_extract: bool,
}

impl SystemInfo {
    fn empty() -> Self {
        Self {
            name: std::ptr::null(),
            version: std::ptr::null(),
            extensions: std::ptr::null(),
            need_path: false,
            block_extract: false,
        }
    }
}

#[repr(C)]
#[derive(Default)]
struct AvInfo {
    size: [u32; 4],
    aspect: f32,
    fps: f64,
    sample_rate: f64,
}

#[repr(C)]
struct Variable {
    key: *const c_char,
    value: *const c_char,
}

type KeyEvent = unsafe extern "C" fn(bool, u32, u32, u16);
type OnEnvironment = unsafe extern "C" fn(u32, *mut c_void) -> bool;
type OnVideo = unsafe extern "C" fn(*const c_void, u32, u32, usize);
type OnSample = unsafe extern "C" fn(i16, i16);
type OnSamples = unsafe extern "C" fn(*const i16, usize) -> usize;
type OnPoll = unsafe extern "C" fn();
type OnInput = unsafe extern "C" fn(u32, u32, u32, u32) -> i16;
type OnLog = unsafe extern "C" fn(u32, *const c_char);

macro_rules! api {
    ($($name:ident = $symbol:literal: $type:ty,)*) => {
        /// The functions of a loaded core.
        struct Api { $($name: $type,)* }

        impl Api {
            fn load(core: &Path, folder: &Path) -> Result<Self, Error> {
                let library = loader::open(&unused_core(core, folder)?)?;
                let find = |name: &CStr| {
                    let at = loader::symbol(library, name);
                    if at.is_null() {
                        let name = name.to_string_lossy();
                        return Err(failed(format!("{} has no {name}", core.display())));
                    }
                    Ok(at)
                };
                // SAFETY: libretro fixes the type behind each of these names.
                unsafe {
                    let version = std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> u32>(
                        find(c"retro_api_version")?,
                    )();
                    if version != 1 {
                        return Err(failed(format!(
                            "{} speaks version {version} of the core interface, not 1",
                            core.display()
                        )));
                    }
                    Ok(Self { $($name: std::mem::transmute::<*mut c_void, $type>(find($symbol)?),)* })
                }
            }
        }
    };
}

api! {
    init = c"retro_init": unsafe extern "C" fn(),
    deinit = c"retro_deinit": unsafe extern "C" fn(),
    set_environment = c"retro_set_environment": unsafe extern "C" fn(OnEnvironment),
    set_video_refresh = c"retro_set_video_refresh": unsafe extern "C" fn(OnVideo),
    set_audio_sample = c"retro_set_audio_sample": unsafe extern "C" fn(OnSample),
    set_audio_sample_batch = c"retro_set_audio_sample_batch": unsafe extern "C" fn(OnSamples),
    set_input_poll = c"retro_set_input_poll": unsafe extern "C" fn(OnPoll),
    set_input_state = c"retro_set_input_state": unsafe extern "C" fn(OnInput),
    set_controller_port_device = c"retro_set_controller_port_device": unsafe extern "C" fn(u32, u32),
    get_system_info = c"retro_get_system_info": unsafe extern "C" fn(*mut SystemInfo),
    get_system_av_info = c"retro_get_system_av_info": unsafe extern "C" fn(*mut AvInfo),
    load_game = c"retro_load_game": unsafe extern "C" fn(*const Game) -> bool,
    unload_game = c"retro_unload_game": unsafe extern "C" fn(),
    run = c"retro_run": unsafe extern "C" fn(),
    get_memory_data = c"retro_get_memory_data": unsafe extern "C" fn(u32) -> *mut c_void,
    get_memory_size = c"retro_get_memory_size": unsafe extern "C" fn(u32) -> usize,
}

/// The core asks for things and tells us things. We answer `false` to all we
/// do not know. Cores then use their older, simpler ways, and for options that
/// is the plain list read here.
unsafe extern "C" fn on_environment(command: u32, data: *mut c_void) -> bool {
    const EXPERIMENTAL: u32 = 0x10000;
    let command = command & !EXPERIMENTAL;
    if command == 51 {
        return true; // Yes, all pad buttons may be read at once.
    }
    if data.is_null() {
        return false;
    }
    // SAFETY: libretro fixes the type behind `data` for each command.
    unsafe {
        match command {
            // May a frame repeat the last picture? Yes.
            3 => *data.cast::<bool>() = true,
            // Folders for system files, core files and saves.
            9 | 30 | 31 => {
                let Some(folder) = with(|s| s.folder) else {
                    return false;
                };
                *data.cast::<*const c_char>() = folder.as_ptr();
            }
            10 => {
                let format = *data.cast::<u32>();
                if format > ROW_565 {
                    return false;
                }
                with(|s| s.format = format);
            }
            12 => {
                let event = *data.cast::<Option<KeyEvent>>();
                with(|s| s.key_event = event);
            }
            15 => {
                let variable = &mut *data.cast::<Variable>();
                let name = text(variable.key);
                let value = with(|s| {
                    let option = s.options.iter().find(|option| option.name == name)?;
                    Some(option.value.clone())
                });
                let value = value.flatten().map(|value| keep(&value));
                variable.value = value.map_or(std::ptr::null(), CStr::as_ptr);
                return value.is_some();
            }
            16 => {
                let mut entry = data.cast::<Variable>();
                while !(*entry).key.is_null() {
                    let (name, choices) = (text((*entry).key), text((*entry).value));
                    with(|s| s.offer(name, &choices));
                    entry = entry.add(1);
                }
            }
            // Did someone change an option? Never while running.
            17 => *data.cast::<bool>() = false,
            27 => *data.cast::<OnLog>() = on_log,
            32 => {
                let av = &*data.cast::<AvInfo>();
                with(|s| s.timing = (av.fps, av.sample_rate));
            }
            // The size of the next picture, which the picture brings along.
            37 => {}
            39 => *data.cast::<u32>() = 0, // English.
            _ => return false,
        }
    }
    true
}

/// Cores call this with extra values for the `%` marks in `message`. We cannot
/// read those, and every system here lets us ignore them.
unsafe extern "C" fn on_log(level: u32, message: *const c_char) {
    const ERROR: u32 = 3;
    if level < ERROR {
        return;
    }
    // SAFETY: the core passes a C string or null.
    let message = unsafe { text(message) };
    with(|s| {
        if s.log.len() == 8 {
            s.log.remove(0);
        }
        s.log.push(message.trim().to_string());
    });
}

unsafe extern "C" fn on_video(data: *const c_void, width: u32, height: u32, pitch: usize) {
    const MAX_SIDE: u32 = 8192;
    if data.is_null() || width == 0 || height == 0 || width.max(height) > MAX_SIDE {
        return; // Null repeats the last picture.
    }
    with(|s| {
        // All bits set means the picture is on the graphics card.
        s.needs_graphics_card = data.addr() == usize::MAX;
        let row = width as usize * if s.format == ROW_8888 { 4 } else { 2 };
        if s.needs_graphics_card || pitch < row {
            return;
        }
        (s.width, s.height) = (width as usize, height as usize);
        s.pixels.clear();
        for y in 0..s.height {
            // SAFETY: the core passes `height` rows, `pitch` bytes apart.
            let line = unsafe {
                std::slice::from_raw_parts(data.cast::<u8>().wrapping_add(y * pitch), row)
            };
            s.pixels.extend_from_slice(line);
        }
    });
}

unsafe extern "C" fn on_sample(left: i16, right: i16) {
    hear(&[left, right]);
}

unsafe extern "C" fn on_samples(data: *const i16, frames: usize) -> usize {
    if !data.is_null() {
        // SAFETY: the core passes `frames` pairs.
        hear(unsafe { std::slice::from_raw_parts(data, frames * 2) });
    }
    frames
}

fn hear(samples: &[i16]) {
    with(|s| {
        if s.sound.len() + samples.len() > MAX_SOUND {
            s.lost = true;
        } else {
            s.sound.extend_from_slice(samples);
        }
    });
}

unsafe extern "C" fn on_poll() {}

unsafe extern "C" fn on_input(port: u32, device: u32, _index: u32, id: u32) -> i16 {
    const ALL_BUTTONS: u32 = 256;
    with(|s| match device & 0xff {
        1 => {
            let pad = s.pads.get(port as usize).copied().unwrap_or(0);
            match id {
                0..16 => (pad >> id & 1) as i16,
                ALL_BUTTONS => pad as i16,
                _ => 0,
            }
        }
        2 => match id {
            0 => s.mouse.0,
            1 => s.mouse.1,
            2 => s.mouse_buttons[MouseButton::Left as usize].into(),
            3 => s.mouse_buttons[MouseButton::Right as usize].into(),
            6 => s.mouse_buttons[MouseButton::Middle as usize].into(),
            _ => 0,
        },
        3 => s.keys.contains(&id).into(),
        _ => 0,
    })
    .unwrap_or(0)
}

/// Opening libraries. A core is never closed again, because its threads may
/// still be on their way out after it says it has finished.
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod loader {
    use super::{CStr, CString, Error, Path, c_char, c_void, failed, path_text, text};

    unsafe extern "C" {
        fn dlopen(file: *const c_char, flags: i32) -> *mut c_void;
        fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
        fn dlerror() -> *const c_char;
    }

    /// Find every symbol at once, and keep them to this library.
    const PRIVATE: i32 = if cfg!(target_os = "macos") { 2 | 4 } else { 2 };

    pub fn open(core: &Path) -> Result<*mut c_void, Error> {
        let file = CString::new(path_text(core)?).map_err(|e| failed(e.to_string()))?;
        // SAFETY: plain calls with C strings. Loading runs the core's own
        // start-up code, which is what the caller asked for.
        unsafe {
            let mut library = dlopen(file.as_ptr(), PRIVATE);
            if library.is_null() && cfg!(target_os = "linux") {
                // Some cores use the maths library without saying so. Offer it
                // to everyone and try once more.
                const SHARED: i32 = 0x102;
                let first = text(dlerror());
                if first.contains("undefined symbol") {
                    dlopen(c"libm.so.6".as_ptr(), SHARED);
                    library = dlopen(file.as_ptr(), PRIVATE);
                } else {
                    return Err(failed(first));
                }
            }
            if library.is_null() {
                return Err(failed(text(dlerror())));
            }
            Ok(library)
        }
    }

    pub fn symbol(library: *mut c_void, name: &CStr) -> *mut c_void {
        // SAFETY: the library is open and stays open.
        unsafe { dlsym(library, name.as_ptr()) }
    }
}

#[cfg(windows)]
mod loader {
    use super::{CStr, Error, Path, c_char, c_void, failed};
    use std::os::windows::ffi::OsStrExt;

    unsafe extern "system" {
        fn LoadLibraryExW(file: *const u16, none: *mut c_void, flags: u32) -> *mut c_void;
        fn GetProcAddress(library: *mut c_void, name: *const c_char) -> *mut c_void;
    }

    pub fn open(core: &Path) -> Result<*mut c_void, Error> {
        /// Look for the core's own libraries beside the core.
        const ALTERED_SEARCH_PATH: u32 = 8;
        let file: Vec<u16> = core.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: a plain call with a string that ends in zero.
        let library =
            unsafe { LoadLibraryExW(file.as_ptr(), std::ptr::null_mut(), ALTERED_SEARCH_PATH) };
        if library.is_null() {
            let why = std::io::Error::last_os_error();
            return Err(failed(format!("cannot load {}: {why}", core.display())));
        }
        Ok(library)
    }

    pub fn symbol(library: *mut c_void, name: &CStr) -> *mut c_void {
        // SAFETY: the library is open and stays open.
        unsafe { GetProcAddress(library, name.as_ptr()) }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod loader {
    use super::{CStr, Error, Path, c_void};

    pub fn open(_: &Path) -> Result<*mut c_void, Error> {
        Err(Error::Missing(
            "emulator cores cannot be loaded on this system".into(),
        ))
    }

    pub fn symbol(_: *mut c_void, _: &CStr) -> *mut c_void {
        std::ptr::null_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_core_is_its_own_answer() {
        let setup = Setup {
            core: Path::new("no/such_libretro.so"),
            image: Path::new("none"),
            folder: Path::new("none"),
            options: &[],
            save: None,
        };
        assert!(matches!(Host::start(&setup), Err(Error::Missing(_))));
        assert_eq!(find_core("no-such-core"), None);
    }

    #[test]
    fn each_pixel_format_gives_the_right_colours() {
        let want = [
            [255, 0, 0, 255],
            [0, 255, 0, 255],
            [0, 0, 255, 255],
            [255, 255, 255, 255],
            [0, 0, 0, 255],
        ];
        let two = |v: [u16; 5]| v.map(u16::to_ne_bytes).concat();
        // The unused top bit is set here and there, and must not matter.
        let p1555 = two([0x7c00, 0x83e0, 0x001f, 0x7fff, 0x8000]);
        let p565 = two([0xf800, 0x07e0, 0x001f, 0xffff, 0x0000]);
        let p8888 = [0xff0000u32, 0xff00ff00, 0x0000ff, 0xffffff, 0xff000000]
            .map(u32::to_ne_bytes)
            .concat();
        assert_eq!(colors(ROW_1555, &p1555), want);
        assert_eq!(colors(ROW_565, &p565), want);
        assert_eq!(colors(ROW_8888, &p8888), want);
        // The same bytes read as the wrong format are wrong.
        assert_ne!(colors(ROW_565, &p1555), want);
    }

    #[test]
    fn inputs_have_names() {
        assert_eq!(pad_button("b"), Some(1));
        assert_eq!(pad_button("a"), Some(1 << 8));
        assert_eq!(pad_button("fire"), None);
        assert_eq!(key_code("a"), Some(97));
        assert_eq!(key_code("A"), None);
        assert_eq!(key_code("f1"), Some(282));
        assert_eq!(key_code("f"), Some(102));
        assert_eq!(key_code("f16"), None);
        assert_eq!(key_code("lshift"), Some(304));
        assert_eq!(key_code("any"), None);
    }

    #[test]
    fn options_take_the_first_choice_unless_told() {
        let mut state = State {
            wanted: vec![("speed".into(), "fast".into())],
            ..State::default()
        };
        assert!(state.option_problem().unwrap().contains("no option speed"));
        state.offer("speed".into(), "Speed; slow|fast");
        state.offer("colour".into(), "Colour; on|off");
        assert_eq!(state.options[0].value, "fast");
        assert_eq!(state.options[1].value, "on");
        assert_eq!(state.option_problem(), None);
        state.wanted[0].1 = "warp".into();
        assert!(state.option_problem().unwrap().contains("slow, fast"));
    }

    #[test]
    fn long_mouse_moves_take_several_frames() {
        let mut state = State {
            mouse_ahead: (40_000, -5),
            ..State::default()
        };
        state.next_mouse_step();
        assert_eq!(state.mouse, (32_767, -5));
        state.next_mouse_step();
        assert_eq!(state.mouse, (7_233, 0));
        state.next_mouse_step();
        assert_eq!(state.mouse, (0, 0));
    }
}
