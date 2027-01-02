//! Pure-Rust cycle-accurate headless NES 2.0 emulator (2A03 6502, SXROM/MMC1, MMC5 Mode 0..3,
//! 2C02 PPU RGB24 + PNG capture, Controller 1 $4016, APU telemetry trace, SRAM, NMI VBlank profiler).

pub(crate) mod companion;
pub(crate) mod components;
pub(crate) mod gallery;
pub(crate) mod museum;
pub(crate) mod pictures;
pub(crate) mod roof;
pub(crate) mod bell_below;
pub(crate) mod saga;
pub(crate) mod terminal;
pub(crate) mod tile_study;
pub(crate) mod voice_booth;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const NTSC_CLOCK_HZ: f64 = 1_789_773.0;
/// Nominal CPU cycles per NTSC frame (89,342 PPU dots / 3, rounded). Exact frame
/// starts follow the PPU dot clock below; use `RunResult::frame_starts` for them.
pub const CYCLES_PER_FRAME: u64 = 29_781;
pub const NTSC_VBLANK_BUDGET: u64 = 2_273;

// 2C02 dot clock (nesdev "PPU frame timing", "PPU rendering", "NMI"): 341 dots x
// 262 scanlines, three dots per CPU cycle. A frame here ends when the PPU reaches
// scanline 240 dot 0, the post-render line, which is where MesenCE raises its
// end-of-frame event, so frame N and its controller input mean the same span of
// CPU time in both emulators. Dots below count from that point.
/// PPU dots per frame with rendering off, or on frames without the dot skip.
pub const DOTS_PER_FRAME: u64 = 89_342;
/// PAL 2C07 PPU dots per frame: 341 dots x 312 scanlines (no odd-frame dot skip).
pub const PAL_DOTS_PER_FRAME: u64 = 106_392;
/// PAL 2C07 VBlank clear: scanline 311 dot 1 (70 VBlank scanlines: 241..310).
const PAL_VBLANK_CLEAR_DOT: u64 = 71 * 341 + 1 + PPU_ALIGN;
/// Where PPU events and CPU bus accesses fall inside a CPU cycle relative to the
/// frame-end dot: 2 dots later. Measured, together with the constants below,
/// by comparing per-frame RAM against MesenCE 2.2.1 over whole runs of four
/// cartridges (`movie mesen-check --trace`); no other alignment matched all four.
const PPU_ALIGN: u64 = 2;
/// Scanline 241 dot 1: the VBlank flag sets and NMI fires if enabled.
const VBLANK_SET_DOT: u64 = 341 + 1 + PPU_ALIGN;
/// Pre-render scanline 261 dot 1: the VBlank flag clears.
const VBLANK_CLEAR_DOT: u64 = 21 * 341 + 1 + PPU_ALIGN;
/// Pre-render scanline dot 339: on every other frame with rendering enabled the
/// PPU skips one dot here, so that frame is 89,341 dots.
const ODD_SKIP_DOT: u64 = 21 * 341 + 339 + PPU_ALIGN;
/// The dot skip applies in frames whose index has this parity (MesenCE's phase).
const SKIP_FRAME_PARITY: u32 = 0;
/// Dot inside a CPU cycle at which a bus access sees the PPU.
const ACCESS_DOT: u64 = PPU_ALIGN;
/// PPU position at power-on, in dots after the previous frame's end: scanline 0
/// dot 6, so the first frame ends after 81,834 dots (27,278 CPU cycles), as
/// MesenCE reports in `cpu.cycleCount` at its first end-of-frame event.
const POWER_ON_DOT: u64 = DOTS_PER_FRAME - 81_834;
/// CPU cycles of the reset sequence before the first opcode fetch (nesdev "CPU
/// power up state", "CPU interrupts": 7 cycles).
const RESET_CYCLES: u64 = 7;
/// OAM DMA takes 513 cycles plus one alignment cycle when it would start on a
/// CPU cycle of this parity, reset cycles included (nesdev "PPU registers",
/// OAMDMA; the phase is MesenCE's).
const DMA_ALIGN_PARITY: u64 = 0;

const F_C: u8 = 0x01;
const F_Z: u8 = 0x02;
const F_I: u8 = 0x04;
const F_D: u8 = 0x08;
const F_B: u8 = 0x10;
const F_U: u8 = 0x20;
const F_V: u8 = 0x40;
const F_N: u8 = 0x80;

pub(crate) mod beam;
pub(crate) mod machine;
pub(crate) mod snapshot;

pub(crate) const NES_PAL_RGB: [[u8; 3]; 64] = [
    [84, 84, 84], [0, 30, 116], [8, 16, 144], [48, 0, 136],
    [68, 0, 100], [92, 0, 48], [84, 4, 0], [60, 24, 0],
    [32, 42, 0], [8, 58, 0], [0, 64, 0], [0, 60, 0],
    [0, 50, 60], [0, 0, 0], [0, 0, 0], [0, 0, 0],
    [152, 150, 152], [8, 76, 196], [48, 50, 236], [92, 30, 228],
    [136, 20, 176], [160, 20, 100], [152, 34, 32], [120, 60, 0],
    [84, 90, 0], [40, 114, 0], [8, 124, 0], [0, 118, 40],
    [0, 102, 120], [0, 0, 0], [0, 0, 0], [0, 0, 0],
    [236, 238, 236], [76, 154, 236], [120, 124, 236], [176, 98, 236],
    [228, 84, 236], [236, 88, 180], [236, 106, 100], [212, 136, 32],
    [160, 170, 0], [116, 196, 0], [76, 208, 32], [56, 204, 108],
    [56, 180, 204], [60, 60, 60], [0, 0, 0], [0, 0, 0],
    [236, 238, 236], [168, 204, 236], [188, 188, 236], [212, 178, 236],
    [236, 174, 236], [236, 174, 212], [236, 180, 176], [228, 196, 144],
    [204, 210, 120], [180, 222, 120], [168, 226, 144], [152, 226, 180],
    [160, 214, 228], [160, 162, 160], [0, 0, 0], [0, 0, 0],
];

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmittedToken {
    pub head_scratch: [i16; 4],
    pub pos: usize,
    pub id: u16,
    pub crc: u16,
    pub sat: u16,
    pub osat: u16,
    pub cycles: u64,
    pub frame: u32,
    pub selftest: u8,
}

#[derive(Clone, Debug)]
#[derive(Default)]
pub struct RunConfig {
    pub target_preset: Option<u8>,
    pub max_gen_tokens: usize,
    pub max_frames: u32,
    pub pad_events: Vec<(u32, u8)>,
    pub expect: Vec<(usize, u16, u16)>,
    pub capture_pngs: Vec<(u32, PathBuf)>,
    pub capture_frame_at: Option<u32>,
    /// Deterministic cold boot stress. Battery bytes come from sram_in.
    pub power_seed: Option<u64>,
    pub sram_in: Option<Vec<u8>>,
    pub record_t1: bool,
    pub record_apu: bool,
    pub watch_ram: Option<(u16,u16)>,
    pub profile_render: bool,
    pub watch_nametable: Vec<u16>,
    pub profile: Option<std::sync::Arc<crate::profiler::ProfileMap>>,
    /// Run with authentic PAL 2C07/2A07 timing (requires NES 2.0 header byte 12 == 0x01).
    pub pal: bool,
}


#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RenderWork {
    pub frame: u32,
    pub cycles: u64,
    pub sprite_peak: u8,
    pub address_pairs: u32,
    pub pattern: u32,
    pub tile: u32,
    pub attribute: u32,
    pub palette: u32,
    pub dma: u32,
}

#[allow(dead_code)]
pub struct RunResult {
    pub mapper: u8,
    pub tokens: Vec<EmittedToken>,
    pub frames: u32,
    pub total_cycles: u64,
    pub max_nmi_cyc: u64,
    pub max_nmi_frame: u32,
    pub max_oam_dma_vblank_cyc: u64,
    pub bg_patterns: [u8; 4096],
    pub visible_sprite_peak: usize,
    pub selftest: u8,
    pub nt_index: u8,
    pub pal1: u8,
    pub saw_busy: bool,
    pub saw_cancel: bool,
    pub cpu_ram: [u8; 2048],
    pub prg_ram: Vec<u8>,
    pub nametable: [u8; 2048],
    pub t1_layers: Vec<(u8, u8, Vec<i16>)>,
    pub ram_writes: Vec<(u32,u16,u8)>,
    pub render_work: Vec<RenderWork>,
    pub tile_writes: Vec<(u32, u16, u8)>,
    pub apu_writes: Vec<(u32, u16, u8)>,
    /// With `record_apu`: every 2A03 sound register write ($4000-$4013, $4015, $4017) and, on
    /// MMC5, every expansion audio write ($5000-$5015), stamped with the CPU cycle count at
    /// the start of the writing instruction. Kept apart from `apu_writes` so frame-level
    /// receipts stay byte-identical.
    pub apu_timed: Vec<(u64, u16, u8)>,
    /// With `record_apu`: CPU $8000-$FFFF as mapped when the run ended (DMC sample source).
    pub cpu_hi: Vec<u8>,
    pub captured_fb: Option<Vec<u8>>,
    pub phase_cycles: [u64; 32],
    pub nmi_cycles: u64,
    /// CPU cycle at which each frame after the first began (recorded with `record_apu`).
    pub frame_starts: Vec<u64>,
    pub profile: Option<crate::profiler::Profiler>,
}

pub(crate) fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

pub(crate) fn png_rgb24<const SCALE: usize>(fb: &[u8]) -> Result<Vec<u8>, String> {
    if fb.len() != 256 * 240 * 3 {
        return Err(format!(
            "invalid RGB24 framebuffer length: expected {}, got {}",
            256 * 240 * 3,
            fb.len()
        ));
    }
    // Integer nearest-neighbor scaling from the original NES pixels.
    let out_w = 256 * SCALE;
    let out_h = 240 * SCALE;
    let mut scanlines = Vec::with_capacity(out_h * (1 + out_w * 3));
    let mut row_buf = vec![0u8; out_w * 3];
    for y in 0..240 {
        let src_row = &fb[y * 256 * 3..(y + 1) * 256 * 3];
        for x in 0..256 {
            let r = src_row[x * 3];
            let g = src_row[x * 3 + 1];
            let b = src_row[x * 3 + 2];
            for dx in 0..SCALE {
                let o = (x * SCALE + dx) * 3;
                row_buf[o] = r;
                row_buf[o + 1] = g;
                row_buf[o + 2] = b;
            }
        }
        for _ in 0..SCALE {
            scanlines.push(0u8);
            scanlines.extend_from_slice(&row_buf);
        }
    }
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
    enc.write_all(&scanlines)
        .map_err(|e| format!("zlib write error: {}", e))?;
    let idat = enc.finish().map_err(|e| format!("zlib finish error: {}", e))?;

    let mut png = Vec::with_capacity(idat.len() + 64);
    png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let push_chunk = |out: &mut Vec<u8>, tag: &[u8; 4], body: &[u8]| {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(tag);
        out.extend_from_slice(body);
        let mut crc_in = Vec::with_capacity(4 + body.len());
        crc_in.extend_from_slice(tag);
        crc_in.extend_from_slice(body);
        out.extend_from_slice(&crc32_ieee(&crc_in).to_be_bytes());
    };
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(out_w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(out_h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    push_chunk(&mut png, b"IHDR", &ihdr);
    push_chunk(&mut png, b"IDAT", &idat);
    push_chunk(&mut png, b"IEND", &[]);

    Ok(png)
}

pub fn write_png_rgb24(path: &Path, fb: &[u8]) -> Result<(), String> {
    let png = png_rgb24::<3>(fb)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {}", parent.display(), e))?;
    }
    fs::write(path, png).map_err(|e| format!("write {}: {}", path.display(), e))?;
    Ok(())
}

/// Lossless 3x nearest-neighbor integer upscale for native 256x240 MesenCE PNG captures (256x240 -> 768x720).
pub fn upscale_png_3x_in_place(path: &Path) -> Result<(), String> {
    let raw = fs::read(path).map_err(|e| format!("read {}: {}", path.display(), e))?;
    if raw.len() < 33 || &raw[0..8] != b"\x89PNG\r\n\x1a\n" {
        return Err(format!("not a PNG: {}", path.display()));
    }
    let mut pos = 8usize;
    let mut w = 0u32;
    let mut h = 0u32;
    let mut color_type = 0u8;
    let mut idat = Vec::new();
    while pos + 12 <= raw.len() {
        let len = u32::from_be_bytes([raw[pos], raw[pos + 1], raw[pos + 2], raw[pos + 3]]) as usize;
        let tag = &raw[pos + 4..pos + 8];
        if pos + 12 + len > raw.len() {
            break;
        }
        let body = &raw[pos + 8..pos + 8 + len];
        if tag == b"IHDR" && len >= 13 {
            w = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
            h = u32::from_be_bytes([body[4], body[5], body[6], body[7]]);
            color_type = body[9];
        } else if tag == b"IDAT" {
            idat.extend_from_slice(body);
        } else if tag == b"IEND" {
            break;
        }
        pos += 12 + len;
    }
    if w != 256 || h != 240 {
        return Ok(()); // already upscaled or non-native size
    }
    let bpp: usize = match color_type {
        2 => 3, // RGB
        6 => 4, // RGBA
        _ => return Ok(()),
    };
    let mut dec = ZlibDecoder::new(&idat[..]);
    let mut inflated = Vec::new();
    dec.read_to_end(&mut inflated)
        .map_err(|e| format!("zlib decode {}: {}", path.display(), e))?;
    let stride = 256 * bpp;
    if inflated.len() < 240 * (1 + stride) {
        return Err(format!("truncated PNG scanlines in {}", path.display()));
    }
    let mut prev = vec![0u8; stride];
    let mut curr = vec![0u8; stride];
    let mut fb = vec![0u8; 256 * 240 * 3];
    for y in 0..240 {
        let base = y * (1 + stride);
        let filt = inflated[base];
        let src = &inflated[base + 1..base + 1 + stride];
        for i in 0..stride {
            let a = if i >= bpp { curr[i - bpp] } else { 0 };
            let b = prev[i];
            let c = if i >= bpp { prev[i - bpp] } else { 0 };
            let recon = match filt {
                0 => src[i],
                1 => src[i].wrapping_add(a),
                2 => src[i].wrapping_add(b),
                3 => src[i].wrapping_add((((a as u16) + (b as u16)) / 2) as u8),
                4 => {
                    let p = (a as i32) + (b as i32) - (c as i32);
                    let pa = (p - a as i32).abs();
                    let pb = (p - b as i32).abs();
                    let pc = (p - c as i32).abs();
                    let pr = if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c };
                    src[i].wrapping_add(pr)
                }
                _ => src[i],
            };
            curr[i] = recon;
        }
        for x in 0..256 {
            fb[(y * 256 + x) * 3] = curr[x * bpp];
            fb[(y * 256 + x) * 3 + 1] = curr[x * bpp + 1];
            fb[(y * 256 + x) * 3 + 2] = curr[x * bpp + 2];
        }
        prev.copy_from_slice(&curr);
    }
    write_png_rgb24(path, &fb)
}

/// What the board would show and `render_rgb24` does not, kept only to say so.
struct Unseen {
    /// A picture was shown that we draw from the wrong place.
    shown: bool,
    /// The two screens as the board itself stores them.
    nametable: [u8; 2048],
    mmc5_screens: u8,
    mmc5_chr_mode: u8,
    mmc5_chr_high: u16,
    /// Banks for sprites, then for the background.
    mmc5_chr: [u16; 12],
    mmc5_background_last: bool,
}

impl Default for Unseen {
    /// Every bank in its own place, as we draw them.
    fn default() -> Self {
        Self {
            shown: false,
            nametable: [0; 2048],
            mmc5_screens: 0x50,
            mmc5_chr_mode: 3,
            mmc5_chr_high: 0,
            mmc5_chr: [0, 1, 2, 3, 4, 5, 6, 7, 0, 1, 2, 3],
            mmc5_background_last: false,
        }
    }
}

impl Unseen {
    fn mmc5_write(&mut self, addr: u16, val: u8) {
        match addr {
            0x5101 => self.mmc5_chr_mode = val & 3,
            0x5105 => self.mmc5_screens = val,
            0x5120..=0x512b => {
                let at = usize::from(addr - 0x5120);
                self.mmc5_chr[at] = self.mmc5_chr_high | u16::from(val);
                self.mmc5_background_last = at >= 8;
            }
            0x5130 => self.mmc5_chr_high = u16::from(val & 3) << 8,
            _ => {}
        }
    }

    /// nesdev "MMC5": tall sprites use the first eight registers and the
    /// background the last four. Otherwise both use those written last.
    fn mmc5_banks_moved(&self, ppuctrl: u8, by_tile: bool) -> bool {
        let step = 8 >> self.mmc5_chr_mode;
        let moved = |regs: &[u16]| {
            let used = regs.iter().skip(step.min(regs.len()) - 1).step_by(step);
            used.enumerate().any(|(place, &bank)| usize::from(bank) != place)
        };
        let (sprites, background) = self.mmc5_chr.split_at(8);
        // The background's registers fill 4 KiB, and both tables show them.
        let background = |tables: u8| moved(background) || ppuctrl & tables != 0;
        if ppuctrl & 0x20 != 0 {
            moved(sprites) || !by_tile && background(0x10)
        } else if self.mmc5_background_last {
            background(if by_tile { 0x08 } else { 0x18 })
        } else {
            moved(sprites)
        }
    }
}

struct NesState {
    a: u8,
    x: u8,
    y: u8,
    sp: u8,
    p: u8,
    pc: u16,
    cycles: u64,
    saw_busy: bool,
    saw_cancel: bool,
    ram: [u8; 2048],
    oam: [u8; 256],
    prg_rom: Vec<u8>,
    chr_rom: Vec<u8>,
    chr_mem: [u8; 8192],
    chr_is_rom: bool,
    prg_ram: Vec<u8>,
    exram: [u8; 1024],
    mapper: u8,
    /// NROM only: header bit 0 of byte 6 selects vertical nametable mirroring. MMC1 and
    /// MMC5 keep the fixed horizontal layout this emulator has always modelled.
    nt_vertical: bool,
    // MMC1
    mmc1_sr: u8,
    mmc1_ctrl: u8,
    mmc1_chr0: u8,
    mmc1_chr1: u8,
    mmc1_prg: u8,
    // MMC5
    mmc5_prg_mode: u8,
    mmc5_ram_pro1: u8,
    mmc5_ram_pro2: u8,
    mmc5_exram_mode: u8,
    mmc5_ram_bank: u8,
    mmc5_prg_reg: [u8; 4],
    mmc5_mul_a: u8,
    mmc5_mul_b: u8,
    // UxROM (Mapper 2) & CNROM (Mapper 3)
    uxrom_bank: u8,
    cnrom_bank: u8,
    // PPU
    ppuctrl: u8,
    ppumask: u8,
    ppustatus: u8,
    oamaddr: u8,
    ppu_latch: u8,
    ppu_addr: u16,
    ppu_buf: u8,
    nametable: [u8; 2048],
    palette: [u8; 32],
    /// PPU dots since the last frame end (scanline 240 dot 0).
    frame_dot: u64,
    /// Length of the current frame in dots: 89,342, or 89,341 after an odd-frame skip.
    frame_len: u64,
    /// PPU dots since power-on.
    dot_clock: u64,
    /// Bus accesses so far in the current instruction, and PPU dots already
    /// advanced inside it (both reset when an instruction starts).
    instr_bus: u64,
    instr_dots: u64,
    /// A $2002 read landed one dot before VBlank: this frame sets no flag and no NMI.
    vbl_suppressed: bool,
    /// Absolute dot of an NMI edge raised during the current instruction.
    nmi_edge_dot: Option<u64>,
    /// The NMI edge came in an instruction's last cycle: the 6502 polls NMI one
    /// cycle earlier, so it is taken after the following instruction.
    nmi_delayed: bool,
    /// CPU RAM addresses written by the instruction (or NMI entry) last run.
    instr_writes: Vec<u16>,
    frame_count: u32,
    nmi_pending: bool,
    in_nmi: bool,
    nmi_start_cyc: u64,
    max_nmi_cyc: u64,
    max_nmi_frame: u32,
    // Pad
    pad_state: u8,
    pad_shift: u8,
    pad_strobe: u8,
    /// Controller 1 reads of $4016 since power-on. A frame with no new read is a lag frame.
    pad_polls: u64,
    // Harness state
    cfg: RunConfig,
    tokens: Vec<EmittedToken>,
    expect_idx: usize,
    done: bool,
    fail_msg: Option<String>,
    preset_injected: bool,
    prev_token_cycles: u64,
    t1_layers: Vec<(u8, u8, Vec<i16>)>,
    ram_writes: Vec<(u32,u16,u8)>,
    render_work: Vec<RenderWork>,
    current_render: RenderWork,
    tile_writes: Vec<(u32, u16, u8)>,
    apu_writes: Vec<(u32, u16, u8)>,
    apu_timed: Vec<(u64, u16, u8)>,
    captured_fb: Option<Vec<u8>>,
    phase_cycles: [u64; 32],
    nmi_cycles: u64,
    frame_starts: Vec<u64>,
    prof: Option<crate::profiler::Profiler>,
    // Vblank polling and late PPU writes (games without an NMI, wait companion checks)
    polled: bool,
    poll_prev: bool,
    poll_cycles: u64,
    vblank_write_peak: u64,
    late_ppu_writes: u32,
    pal: bool,
    pal_dot_rem: u8,
    max_oam_dma_vblank_cyc: u64,
    /// Where the next picture starts, as $2000, $2005 and $2006 leave it: the
    /// PPU's own `t` and `x`.
    ppu_start: u16,
    ppu_fine_x: u8,
    /// A picture was shown that did not start in the corner of the screen that
    /// $2000 names, which `render_rgb24` does not draw.
    scrolled: bool,
    /// The game changed the picture part of the way down, which `render_rgb24` does not draw.
    split: bool,
    unseen: Unseen,
}

impl NesState {
    fn load(rom_path: &Path, cfg: RunConfig) -> Result<Self, String> {
        let raw = fs::read(rom_path)
            .map_err(|e| format!("failed to read {}: {}", rom_path.display(), e))?;
        Self::from_bytes(&raw, cfg)
    }

    fn from_bytes(raw: &[u8], cfg: RunConfig) -> Result<Self, String> {
        let pal = cfg.pal;
        if pal {
            let hdr = crate::nes2::verify_nes2_bytes("PAL ROM", raw)?;
            if raw.get(12).copied() != Some(1) || hdr.region != "PAL" {
                return Err(format!(
                    "PAL 2C07 core requires NES 2.0 timing byte 12 = 1 (PAL), got {:?} ({})",
                    raw.get(12),
                    hdr.region
                ));
            }
        } else {
            crate::nes2::require_ntsc(raw)?;
        }
        let mapper = (raw[6] >> 4) | (raw[7] & 0xF0);
        if !matches!(mapper, 0 | 1 | 2 | 3 | 5) {
            return Err(format!(
                "unsupported NES mapper {} (expected 0 NROM, 1 SXROM, 2 UxROM, 3 CNROM or 5 MMC5)",
                mapper
            ));
        }
        let prg_size = (raw[4] as usize)
            .checked_mul(16384)
            .ok_or_else(|| "PRG-ROM size overflow".to_string())?;
        if prg_size == 0 {
            return Err("invalid NES ROM: 0 PRG-ROM banks".to_string());
        }
        let chr_size = (raw[5] as usize)
            .checked_mul(8192)
            .ok_or_else(|| "CHR-ROM size overflow".to_string())?;
        let total_size = 16usize
            .checked_add(prg_size)
            .and_then(|v| v.checked_add(chr_size))
            .ok_or_else(|| "NES ROM size overflow".to_string())?;
        if raw.len() < total_size {
            return Err("truncated NES ROM".to_string());
        }
        let prg_rom = raw[16..16 + prg_size].to_vec();
        let chr_rom = if chr_size > 0 {
            raw[16 + prg_size..16 + prg_size + chr_size].to_vec()
        } else {
            Vec::new()
        };
        let mut chr_mem = [0u8; 8192];
        let chr_is_rom = chr_size > 0;
        if chr_is_rom {
            let copy_len = chr_size.min(8192);
            chr_mem[..copy_len].copy_from_slice(&chr_rom[..copy_len]);
        }
        let mut prg_ram = vec![0u8; 32768];
        let mut ram = [0; 2048];
        let mut oam = [0; 256];
        let mut exram = [0; 1024];
        if let Some(mut seed) = cfg.power_seed {
            power_fill(&mut seed, &mut ram);
            power_fill(&mut seed, &mut oam);
            power_fill(&mut seed, &mut exram);
            if raw[6] & 2 == 0 {
                power_fill(&mut seed, &mut prg_ram);
            }
        }
        if let Some(ref sram) = cfg.sram_in {
            let n = sram.len().min(32768);
            prg_ram[..n].copy_from_slice(&sram[..n]);
        }

        let prof = cfg.profile.clone().map(crate::profiler::Profiler::new);
        let mut s = Self {
            a: 0,
            x: 0,
            y: 0,
            sp: 0xFD,
            p: F_I | F_U,
            pc: 0,
            cycles: 0,
            saw_busy: false,
            saw_cancel: false,
            ram,
            oam,
            prg_rom,
            chr_rom,
            chr_mem,
            chr_is_rom,
            prg_ram,
            exram,
            mapper,
            nt_vertical: matches!(mapper, 0 | 2 | 3) && raw[6] & 1 != 0,
            mmc1_sr: 0x10,
            mmc1_ctrl: 0x0C,
            mmc1_chr0: 0,
            mmc1_chr1: 0,
            mmc1_prg: 0,
            // Authentic MMC5 Mode 3 power-on default (MesenCE 2.2.1 MMC5.h)
            mmc5_prg_mode: 3,
            mmc5_ram_pro1: 0,
            mmc5_ram_pro2: 0,
            mmc5_exram_mode: 0,
            mmc5_ram_bank: 0,
            mmc5_prg_reg: [0x00, 0x00, 0x00, 0xFF],
            mmc5_mul_a: 0xFF,
            mmc5_mul_b: 0xFF,
            uxrom_bank: 0,
            cnrom_bank: 0,
            ppuctrl: 0,
            ppumask: 0,
            ppustatus: 0,
            oamaddr: 0,
            ppu_latch: 0,
            ppu_addr: 0,
            ppu_buf: 0,
            nametable: [0; 2048],
            palette: [0; 32],
            frame_dot: if pal { PAL_DOTS_PER_FRAME - 81_834 } else { POWER_ON_DOT },
            frame_len: if pal { PAL_DOTS_PER_FRAME } else { DOTS_PER_FRAME },
            dot_clock: 0,
            instr_bus: 0,
            instr_dots: 0,
            vbl_suppressed: false,
            nmi_edge_dot: None,
            nmi_delayed: false,
            instr_writes: Vec::new(),
            frame_count: 0,
            nmi_pending: false,
            in_nmi: false,
            nmi_start_cyc: 0,
            max_nmi_cyc: 0,
            max_nmi_frame: 0,
            pad_state: 0,
            pad_shift: 0,
            pad_strobe: 0,
            pad_polls: 0,
            cfg,
            tokens: Vec::new(),
            expect_idx: 0,
            done: false,
            fail_msg: None,
            preset_injected: false,
            prev_token_cycles: 0,
            t1_layers: Vec::new(),
            ram_writes: Vec::new(),
            render_work: Vec::new(),
            current_render: RenderWork::default(),
            tile_writes: Vec::new(),
            apu_writes: Vec::new(),
            apu_timed: Vec::new(),
            captured_fb: None,
            phase_cycles: [0u64; 32],
            nmi_cycles: 0,
            frame_starts: Vec::new(),
            prof,
            polled: false,
            poll_prev: false,
            poll_cycles: 0,
            vblank_write_peak: 0,
            late_ppu_writes: 0,
            pal,
            pal_dot_rem: 0,
            max_oam_dma_vblank_cyc: 0,
            ppu_start: 0,
            ppu_fine_x: 0,
            scrolled: false,
            split: false,
            unseen: Unseen::default(),
        };
        s.pc = s.read16(0xFFFC);
        // The reset sequence takes RESET_CYCLES CPU cycles before the first opcode fetch.
        s.cycles = RESET_CYCLES;
        s.ppu_tick(RESET_CYCLES);
        s.instr_bus = 0;
        Ok(s)
    }

    #[inline]
    fn set_zn(&mut self, v: u8) {
        self.p = (self.p & !(F_Z | F_N)) | if v == 0 { F_Z } else { 0 } | (v & F_N);
    }

    #[inline]
    fn nt_mirror_offset(&self, addr: u16) -> usize {
        let a = (addr & 0x0FFF) as usize;
        let upper = if self.nt_vertical { a & 0x0400 != 0 } else { a >= 0x0800 };
        if upper { 0x0400 | (a & 0x03FF) } else { a & 0x03FF }
    }

    fn ppu_vram_read(&self, addr: u16) -> u8 {
        let a = addr & 0x3FFF;
        if a < 0x2000 {
            self.chr_mem[a as usize]
        } else if a < 0x3F00 {
            self.nametable[self.nt_mirror_offset(a)]
        } else {
            let mut pidx = (a & 0x1F) as usize;
            if (pidx & 0x13) == 0x10 {
                pidx &= 0x0F;
            }
            self.palette[pidx]
        }
    }

    fn ppu_vram_write(&mut self, addr: u16, val: u8) {
        let a = addr & 0x3FFF;
        if a < 0x2000 {
            if !self.chr_is_rom {
                self.chr_mem[a as usize] = val;
            }
        } else if a < 0x3F00 {
            if self.cfg.watch_nametable.contains(&a) {
                self.tile_writes.push((self.frame_count, a, val));
            }
            if let Some(at) = self.nt_board_offset(a) { self.unseen.nametable[at] = val; }
            self.nametable[self.nt_mirror_offset(a)] = val;
        } else {
            let mut pidx = (a & 0x1F) as usize;
            if (pidx & 0x13) == 0x10 {
                pidx &= 0x0F;
            }
            self.palette[pidx] = val & 0x3F;
        }
    }

    /// Record a PPU register or OAM DMA write made while rendering is enabled:
    /// its offset in CPU cycles into vblank, or a late write outside vblank.
    fn note_ppu_write(&mut self) {
        if self.ppumask & 0x18 == 0 {
            return;
        }
        let vbl_clear = if self.pal { PAL_VBLANK_CLEAR_DOT } else { VBLANK_CLEAR_DOT };
        if (VBLANK_SET_DOT..vbl_clear).contains(&self.frame_dot) {
            let vbl_cyc = if self.pal {
                ((self.frame_dot - VBLANK_SET_DOT) * 5) / 16
            } else {
                (self.frame_dot - VBLANK_SET_DOT) / 3
            };
            self.vblank_write_peak = self.vblank_write_peak.max(vbl_cyc);
        } else {
            self.late_ppu_writes += 1;
        }
    }

    /// Remember that something the picture depends on changed while lines of it
    /// were being shown.
    fn note_split(&mut self) {
        let vbl_clear = if self.pal { PAL_VBLANK_CLEAR_DOT } else { VBLANK_CLEAR_DOT };
        // One more line passes between the end of vblank and the top of the picture.
        self.split |= self.ppumask & 0x18 != 0 && self.frame_dot >= vbl_clear + 340;
    }

    /// Where the board keeps a screen byte, or `None` for the MMC5's other sources.
    /// `nt_mirror_offset` is what we draw from, and it knows only the header.
    fn nt_board_offset(&self, addr: u16) -> Option<usize> {
        let screen = usize::from(addr >> 10 & 3);
        let page = match self.mapper {
            1 => match self.mmc1_ctrl & 3 {
                2 => screen & 1,
                3 => screen >> 1,
                one => usize::from(one),
            },
            5 => usize::from(self.unseen.mmc5_screens >> (2 * screen) & 3),
            _ => return Some(self.nt_mirror_offset(addr)),
        };
        (page < 2).then(|| page << 10 | usize::from(addr & 0x3ff))
    }

    /// Whether the board shows screens or picture banks where `render_rgb24`
    /// draws others, for the whole picture and not only from some line on.
    fn board_differs(&self) -> bool {
        let start = 0x2000 | u16::from(self.ppuctrl & 3) << 10;
        let ours = self.nt_mirror_offset(start);
        let screen = self.nt_board_offset(start).is_none_or(|at| {
            self.unseen.nametable[at..at + 0x400] != self.nametable[ours..ours + 0x400]
        });
        screen || match self.mapper {
            1 => self.mmc1_ctrl & 0x10 != 0 && (self.mmc1_chr0 & 1, self.mmc1_chr1 & 1) != (0, 1),
            5 => self.unseen.mmc5_banks_moved(self.ppuctrl, self.mmc5_exram_mode == 1),
            _ => false,
        }
    }

    /// Look at where the picture that was just shown started. $2006 moves it
    /// as well as $2005 does, and the last one to write wins.
    fn note_start(&mut self) {
        let plain = u16::from(self.ppuctrl & 3) << 10;
        let shown = self.ppumask & 0x18 != 0;
        self.scrolled |= shown && (self.ppu_start != plain || self.ppu_fine_x != 0);
        self.unseen.shown |= shown && matches!(self.mapper, 1 | 5) && self.board_differs();
    }

    /// The 64 colours as $2001 lets them through: bit 0 leaves only greys, and
    /// bits 5 to 7 darken all but red, green or blue. PAL swaps the first two.
    fn colors_shown(&self) -> [[u8; 3]; 64] {
        let tint = self.ppumask >> 5;
        let tint = if self.pal { tint & 4 | (tint & 1) << 1 | tint >> 1 & 1 } else { tint };
        std::array::from_fn(|code| {
            let code = if self.ppumask & 1 != 0 { code & 0x30 } else { code };
            let mut color = NES_PAL_RGB[code];
            for strong in (0..3).filter(|i| tint >> i & 1 == 1) {
                for (i, part) in color.iter_mut().enumerate() {
                    if i != strong {
                        *part = (u16::from(*part) * 27 / 32) as u8;
                    }
                }
            }
            color
        })
    }

    fn sprite_peak(&self) -> u8 {
        if self.ppumask & 0x10 == 0 {
            return 0;
        }
        let height = if self.ppuctrl & 0x20 != 0 { 16 } else { 8 };
        let mut counts = [0u8; 240];
        for sprite in self.oam.as_chunks::<4>().0 {
            for n in counts
                .iter_mut()
                .skip(usize::from(sprite[0]) + 1)
                .take(height)
            {
                *n += 1;
            }
        }
        counts.into_iter().max().unwrap_or(0)
    }

    fn render_rgb24(&self) -> Vec<u8> {
        let mut fb = vec![0u8; 256 * 240 * 3];
        let mut opaque = vec![false; 256 * 240];
        let nt_base = self.nt_mirror_offset(0x2000 | (u16::from(self.ppuctrl & 0x03) << 10));
        let bg_chr_base = if (self.ppuctrl & 0x10) != 0 {
            0x1000usize
        } else {
            0x0000
        };
        let sp_chr_base = if (self.ppuctrl & 0x08) != 0 {
            0x1000usize
        } else {
            0x0000
        };
        let shown = self.colors_shown();
        let bg_col = shown[(self.palette[0] & 0x3F) as usize];
        for px in fb.as_chunks_mut::<3>().0 {
            px.copy_from_slice(&bg_col);
        }

        let mmc5_ext_attr = self.mapper == 5 && self.mmc5_exram_mode == 1;
        if (self.ppumask & 0x08) != 0 {
            let chr_src = if !self.chr_rom.is_empty() {
                self.chr_rom.as_slice()
            } else {
                self.chr_mem.as_slice()
            };
            let banks_4k = (chr_src.len() / 4096).max(1);
            for ty in 0..30usize {
                for tx in 0..32usize {
                    let nt_idx = ty * 32 + tx;
                    let tile = self.nametable[nt_base + nt_idx] as usize;
                    let (pal, p_slice, chr_off) = if mmc5_ext_attr {
                        let ex = self.exram[nt_idx];
                        let pal = ((ex >> 6) & 0x03) as usize;
                        let bank = usize::from(ex & 0x3F) % banks_4k;
                        (pal, chr_src, bank * 4096 + tile * 16)
                    } else {
                        let attr = self.nametable[nt_base + 960 + (ty / 4) * 8 + (tx / 4)];
                        let shift =
                            (if (ty & 2) != 0 { 4 } else { 0 }) + (if (tx & 2) != 0 { 2 } else { 0 });
                        let pal = ((attr >> shift) & 0x03) as usize;
                        (pal, self.chr_mem.as_slice(), (bg_chr_base + tile * 16) & 0x1FFF)
                    };
                    for py in 0..8usize {
                        let p0 = p_slice[chr_off + py];
                        let p1 = p_slice[chr_off + py + 8];
                        for px in 0..8usize {
                            let bit = 7 - px;
                            let ci = (((p0 >> bit) & 1) | (((p1 >> bit) & 1) << 1)) as usize;
                            if ci == 0 || (tx == 0 && self.ppumask & 2 == 0) {
                                continue;
                            }
                            let c = (self.palette[pal * 4 + ci] & 0x3F) as usize;
                            let off = ((ty * 8 + py) * 256 + (tx * 8 + px)) * 3;
                            opaque[off / 3] = true;
                            fb[off..off + 3].copy_from_slice(&shown[c]);
                        }
                    }
                }
            }
        }
        if (self.ppumask & 0x10) != 0 {
            let height = if self.ppuctrl & 0x20 != 0 { 16 } else { 8 };
            for y in 0..240 {
                let mut claimed = [false; 256];
                let on_line = self.oam.as_chunks::<4>().0.iter().filter(|sp| {
                    let top = usize::from(sp[0]) + 1;
                    (top..top + height).contains(&y)
                });
                for sp in on_line.take(8) {
                    let tile = usize::from(sp[1]);
                    let attr = sp[2];
                    let offset_y = y - (usize::from(sp[0]) + 1);
                    let py = if attr & 0x80 == 0 {
                        offset_y
                    } else {
                        height - 1 - offset_y
                    };
                    let pattern = if height == 16 {
                        (tile & 1) * 4096 + ((tile & !1) + py / 8) * 16
                    } else {
                        sp_chr_base + tile * 16
                    };
                    let p0 = self.chr_mem[pattern + py % 8];
                    let p1 = self.chr_mem[pattern + py % 8 + 8];
                    for px in 0..8 {
                        let x = usize::from(sp[3]) + px;
                        if x >= 256 || (x < 8 && self.ppumask & 4 == 0) || claimed[x] {
                            continue;
                        }
                        let bit = if attr & 0x40 != 0 { px } else { 7 - px };
                        let ci = ((p0 >> bit) & 1) | (((p1 >> bit) & 1) << 1);
                        if ci == 0 {
                            continue;
                        }
                        claimed[x] = true;
                        let index = y * 256 + x;
                        if attr & 0x20 != 0 && opaque[index] {
                            continue;
                        }
                        let entry = usize::from(16 + (attr & 3) * 4 + ci);
                        let color = self.palette[entry] & 0x3f;
                        fb[index * 3..index * 3 + 3]
                            .copy_from_slice(&shown[usize::from(color)]);
                    }
                }
            }
        }
        fb
    }

    /// MMC1B PRG-RAM chip enable: bit 4 of the PRG register set means RAM off.
    #[inline]
    fn mmc1_ram_disabled(&self) -> bool {
        self.mapper == 1 && (self.mmc1_prg & 0x10) != 0
    }

    #[inline]
    fn sxrom_prg_addr(&self, addr: u16) -> usize {
        let outer = if (self.mmc1_chr0 & 0x10) != 0 { 16usize } else { 0 };
        let mode = (self.mmc1_ctrl >> 2) & 0x03;
        let bank16 = if mode == 3 {
            if addr < 0xC000 { outer + ((self.mmc1_prg & 0x0F) as usize) } else { outer + 15 }
        } else if mode == 2 {
            if addr < 0xC000 { outer } else { outer + ((self.mmc1_prg & 0x0F) as usize) }
        } else {
            outer + ((self.mmc1_prg & 0x0E) as usize) + if addr >= 0xC000 { 1 } else { 0 }
        };
        (bank16 * 16384 + ((addr & 0x3FFF) as usize)) % self.prg_rom.len()
    }

    #[inline]
    fn mmc5_read_8000(&self, addr: u16) -> u8 {
        let (is_ram, page8k) = match self.mmc5_prg_mode {
            0 => (false, ((self.mmc5_prg_reg[3] & 0x7C) as usize) + (((addr - 0x8000) >> 13) as usize)),
            1 => {
                if addr < 0xC000 {
                    let reg = self.mmc5_prg_reg[1];
                    ((reg & 0x80) == 0, ((reg & 0x7E) as usize) + (((addr - 0x8000) >> 13) as usize))
                } else {
                    let reg = self.mmc5_prg_reg[3];
                    (false, ((reg & 0x7E) as usize) + (((addr - 0xC000) >> 13) as usize))
                }
            }
            2 => {
                if addr < 0xC000 {
                    let reg = self.mmc5_prg_reg[1];
                    ((reg & 0x80) == 0, ((reg & 0x7E) as usize) + (((addr - 0x8000) >> 13) as usize))
                } else if addr < 0xE000 {
                    let reg = self.mmc5_prg_reg[2];
                    ((reg & 0x80) == 0, (reg & 0x7F) as usize)
                } else {
                    (false, (self.mmc5_prg_reg[3] & 0x7F) as usize)
                }
            }
            _ => {
                let slot = ((addr - 0x8000) >> 13) as usize;
                let reg = self.mmc5_prg_reg[slot];
                (slot < 3 && (reg & 0x80) == 0, (reg & 0x7F) as usize)
            }
        };
        if is_ram {
            let rbank = page8k & 0x07;
            if rbank >= 4 { 0 } else { self.prg_ram[rbank * 8192 + ((addr & 0x1FFF) as usize)] }
        } else {
            self.prg_rom[(page8k * 8192 + ((addr & 0x1FFF) as usize)) % self.prg_rom.len()]
        }
    }

    fn cpu_read(&mut self, addr: u16) -> u8 {
        self.instr_bus += 1;
        if addr < 0x2000 {
            return self.ram[(addr & 0x07FF) as usize];
        }
        if addr < 0x4000 {
            match addr & 0x07 {
                2 => {
                    self.polled = true;
                    self.ppu_catch_up();
                    // nesdev "PPU registers", PPUSTATUS race: a read one dot before the
                    // flag sets sees it clear and the frame gets neither flag nor NMI; a
                    // read in the CPU cycle that set it, before the 6502 has polled the
                    // NMI line, sees it set and suppresses the NMI.
                    if self.frame_dot + 1 == VBLANK_SET_DOT {
                        self.vbl_suppressed = true;
                    } else if self.nmi_edge_dot.is_some_and(|e| e + ACCESS_DOT > self.dot_clock) {
                        self.nmi_pending = false;
                    }
                    let v = self.ppustatus;
                    self.ppustatus &= !0x80;
                    self.ppu_latch = 0;
                    return v;
                }
                7 => {
                    let a = self.ppu_addr & 0x3FFF;
                    let ret = if a >= 0x3F00 {
                        self.ppu_buf = self.ppu_vram_read(a - 0x1000);
                        self.ppu_vram_read(a)
                    } else {
                        let r = self.ppu_buf;
                        self.ppu_buf = self.ppu_vram_read(a);
                        r
                    };
                    self.ppu_addr = (self.ppu_addr + if (self.ppuctrl & 0x04) != 0 { 32 } else { 1 }) & 0x3FFF;
                    return ret;
                }
                _ => return 0,
            }
        }
        if addr == 0x4016 {
            self.ppu_catch_up();
            if self.pad_strobe != 0 {
                self.pad_polls += 1;
                return if (self.pad_state & 0x80) != 0 { 1 } else { 0 };
            }
            self.pad_polls += 1;
            let bit = if (self.pad_shift & 0x80) != 0 { 1 } else { 0 };
            self.pad_shift = (self.pad_shift << 1) | 1;
            return bit;
        }
        if addr < 0x4020 {
            return 0;
        }
        if self.mapper == 5 {
            if addr == 0x5205 {
                return (((self.mmc5_mul_a as u16) * (self.mmc5_mul_b as u16)) & 0xFF) as u8;
            }
            if addr == 0x5206 {
                return (((self.mmc5_mul_a as u16) * (self.mmc5_mul_b as u16)) >> 8) as u8;
            }
            if (0x5C00..0x6000).contains(&addr) {
                return if self.mmc5_exram_mode >= 2 {
                    self.exram[(addr - 0x5C00) as usize]
                } else {
                    (addr >> 8) as u8
                };
            }
        }
        if (0x6000..0x8000).contains(&addr) {
            if self.mmc1_ram_disabled() {
                // MMC1B: PRG register bit 4 disables PRG-RAM. Reads float; the last
                // byte on the bus is the high byte of an absolute operand.
                return (addr >> 8) as u8;
            }
            let rbank = if self.mapper == 1 {
                ((self.mmc1_chr0 >> 2) & 0x03) as usize
            } else {
                (self.mmc5_ram_bank & 0x07) as usize
            };
            if rbank >= 4 {
                return 0;
            }
            return self.prg_ram[rbank * 8192 + ((addr - 0x6000) as usize)];
        }
        if addr >= 0x8000 {
            return match self.mapper {
                0 | 3 => self.prg_rom[usize::from(addr - 0x8000) % self.prg_rom.len()],
                1 => self.prg_rom[self.sxrom_prg_addr(addr)],
                2 => {
                    let banks = (self.prg_rom.len() / 16384).max(1);
                    let bank = if addr < 0xC000 {
                        usize::from(self.uxrom_bank) % banks
                    } else {
                        banks - 1
                    };
                    self.prg_rom[bank * 16384 + usize::from(addr & 0x3FFF)]
                }
                _ => self.mmc5_read_8000(addr),
            };
        }
        0
    }

    fn on_diag_signal(&mut self, sig: u8) {
        if (1..=5).contains(&sig) {
            if self.cfg.record_t1 {
                let pos = self.ram[0x42];
                let mut vec = Vec::with_capacity(64);
                for i in 0..64 {
                    let o = 0x0F00 + i * 2;
                    vec.push(i16::from_le_bytes([self.prg_ram[o], self.prg_ram[o + 1]]));
                }
                self.t1_layers.push((pos, sig, vec));
            }
        } else if sig == 0x80 {
            let tok = (self.ram[0x4E] as u16) | ((self.ram[0x50] as u16) << 8);
            let crc = (self.ram[0x35] as u16) | ((self.ram[0x36] as u16) << 8);
            let sat = (self.ram[0x39] as u16) | ((self.ram[0x3A] as u16) << 8);
            let osat = (self.ram[0x3B] as u16) | ((self.ram[0x3C] as u16) << 8);
            let pos = self.ram[0x42] as usize;
            let dt = self.cycles.saturating_sub(self.prev_token_cycles);
            self.prev_token_cycles = self.cycles;
            let st = self.ram[0x51];
            let head_scratch = std::array::from_fn(|i| {
                let offset = 0x3c0 + 2 * i;
                i16::from_le_bytes([self.prg_ram[offset], self.prg_ram[offset + 1]])
            });
            self.tokens.push(EmittedToken {
                head_scratch,
                pos,
                id: tok,
                crc,
                sat,
                osat,
                cycles: dt,
                frame: self.frame_count,
                selftest: st,
            });

            if !self.cfg.expect.is_empty() {
                if st != 1 {
                    self.fail_msg = Some(format!("cold-boot selftest={} != 1", st));
                    self.done = true;
                    return;
                }
                if sat != 0 {
                    self.fail_msg = Some(format!("non-zero residual saturation ({})", sat));
                    self.done = true;
                    return;
                }
                if self.expect_idx >= self.cfg.expect.len() {
                    self.fail_msg = Some(format!("unexpected extra token #{}", self.expect_idx + 1));
                    self.done = true;
                    return;
                }
                let (ep, eid, ecrc) = self.cfg.expect[self.expect_idx];
                self.expect_idx += 1;
                if pos != ep || tok != eid || crc != ecrc {
                    self.fail_msg = Some(format!(
                        "tuple mismatch at row {}: got (pos={} id={} crc=0x{:04X}) != exp (pos={} id={} crc=0x{:04X})",
                        self.expect_idx, pos, tok, crc, ep, eid, ecrc
                    ));
                    self.done = true;
                    return;
                }
                if self.expect_idx == self.cfg.expect.len()
                    && self.cfg.max_gen_tokens == 0
                    && self.cfg.max_frames == 0
                {
                    self.done = true;
                }
            }
            if self.cfg.max_gen_tokens > 0 && self.tokens.len() >= self.cfg.max_gen_tokens {
                if !self.cfg.expect.is_empty() && self.expect_idx < self.cfg.expect.len() {
                    self.fail_msg = Some(format!(
                        "stopped after {}/{} expected tuples",
                        self.expect_idx,
                        self.cfg.expect.len()
                    ));
                }
                self.done = true;
            }
        } else if sig == 0xFF {
            if !self.cfg.expect.is_empty() && self.expect_idx < self.cfg.expect.len() {
                self.fail_msg = Some(format!(
                    "premature end marker ($FF) after {}/{} expected tuples",
                    self.expect_idx,
                    self.cfg.expect.len()
                ));
            }
            self.done = true;
        }
    }

    fn cpu_write(&mut self, addr: u16, val: u8) {
        self.instr_bus += 1;
        if addr >= 0x4000 && self.cfg.record_apu && is_sound_register(self.mapper, addr) {
            self.apu_timed.push((self.cycles, addr, val));
        }
        if addr < 0x2000 {
            let zp = (addr & 0x07FF) as usize;
            self.instr_writes.push(zp as u16);
            self.ram[zp] = val;
            if self.cfg.watch_ram.is_some_and(|(lo,hi)| lo <= zp as u16 && zp as u16 <= hi) {
                self.ram_writes.push((self.frame_count, zp as u16, val));
            }
            if zp == 0xA0 {
                self.saw_busy |= val == 2;
                self.saw_cancel |= self.saw_busy && val == 5;
            } else if zp == 0x004F {
                self.on_diag_signal(val);
            } else if zp == 0x004B && val == 1 && !self.preset_injected
                && let Some(p) = self.cfg.target_preset
            {
                self.ram[0x91] = p;
                self.preset_injected = true;
                self.prev_token_cycles = self.cycles;
            }
            return;
        }
        if addr < 0x4000 {
            self.ppu_catch_up();
            if !matches!(addr & 7, 0..=2) {
                self.note_ppu_write();
            }
            match addr & 0x07 {
                0 => {
                    // nesdev "PPU registers", PPUCTRL: turning NMI on while the VBlank
                    // flag is still set raises an NMI at once.
                    if self.ppuctrl & 0x80 == 0 && val & 0x80 != 0 && self.ppustatus & 0x80 != 0 {
                        self.nmi_pending = true;
                        self.nmi_edge_dot = Some(self.dot_clock);
                    }
                    if (self.ppuctrl ^ val) & 0x3b != 0 { self.note_split(); }
                    self.ppuctrl = val;
                    self.ppu_start = self.ppu_start & !0x0c00 | u16::from(val & 3) << 10;
                }
                1 => {
                    if self.ppumask != val { self.note_split(); }
                    self.ppumask = val;
                }
                3 => self.oamaddr = val,
                4 => {
                    self.oam[self.oamaddr as usize] = val;
                    self.oamaddr = self.oamaddr.wrapping_add(1);
                }
                5 => {
                    self.note_split();
                    let val = u16::from(val);
                    if self.ppu_latch == 0 {
                        self.ppu_start = self.ppu_start & !0x001f | val >> 3;
                        self.ppu_fine_x = (val & 7) as u8;
                    } else {
                        self.ppu_start = self.ppu_start & 0x0c1f | (val & 7) << 12 | (val & 0xf8) << 2;
                    }
                    self.ppu_latch ^= 1;
                }
                6 => {
                    self.note_split();
                    if self.ppu_latch == 0 {
                        self.ppu_addr = (self.ppu_addr & 0x00FF) | (((val & 0x3F) as u16) << 8);
                        self.ppu_start = self.ppu_start & 0x00ff | u16::from(val & 0x3f) << 8;
                        self.ppu_latch = 1;
                    } else {
                        if self.cfg.profile_render && self.in_nmi { self.current_render.address_pairs += 1; }
                        self.ppu_addr = (self.ppu_addr & 0xFF00) | (val as u16);
                        self.ppu_start = self.ppu_start & 0xff00 | u16::from(val);
                        self.ppu_latch = 0;
                    }
                }
                7 => {
                    let a = self.ppu_addr;
                    if self.cfg.profile_render && self.in_nmi {
                        match a {
                            0..=0x1fff => self.current_render.pattern += 1,
                            0x3f00.. => self.current_render.palette += 1,
                            _ if a & 0x3ff >= 960 => self.current_render.attribute += 1,
                            _ => self.current_render.tile += 1,
                        }
                    }
                    self.ppu_vram_write(a, val);
                    self.ppu_addr =
                        (self.ppu_addr + if (self.ppuctrl & 0x04) != 0 { 32 } else { 1 }) & 0x3FFF;
                }
                _ => {}
            }
            return;
        }
        if addr == 0x4014 {
            if self.cfg.profile_render && self.in_nmi { self.current_render.dma += 1; }
            // nesdev "PPU registers", OAMDMA: 513 cycles, plus one alignment cycle
            // on every other CPU cycle (DMA_ALIGN_PARITY).
            self.ppu_catch_up();
            let dma = 513 + u64::from((self.cycles + self.instr_bus) % 2 == DMA_ALIGN_PARITY);
            let base = (val as u16) << 8;
            for i in 0..256u16 {
                let b = self.cpu_read(base + i);
                let idx = self.oamaddr.wrapping_add(i as u8) as usize;
                self.oam[idx] = b;
            }
            self.cycles += dma;
            if let Some(p) = &mut self.prof {
                p.on_dma(dma, self.in_nmi, self.ram[0x44]);
            }
            self.ppu_tick(dma);
            let vbl_clear = if self.pal { PAL_VBLANK_CLEAR_DOT } else { VBLANK_CLEAR_DOT };
            if (VBLANK_SET_DOT..vbl_clear).contains(&self.frame_dot) {
                let vbl_cyc = if self.pal {
                    ((self.frame_dot - VBLANK_SET_DOT) * 5) / 16
                } else {
                    (self.frame_dot - VBLANK_SET_DOT) / 3
                };
                self.max_oam_dma_vblank_cyc = self.max_oam_dma_vblank_cyc.max(vbl_cyc);
            }
            self.note_ppu_write();
            return;
        }
        if addr == 0x4016 {
            self.ppu_catch_up();
            self.pad_strobe = val & 1;
            if self.pad_strobe != 0 {
                self.pad_shift = self.pad_state;
            }
            return;
        }
        if (0x4000..=0x4015).contains(&addr) {
            if self.cfg.record_apu {
                self.apu_writes.push((self.frame_count, addr, val));
            }
            return;
        }
        if addr < 0x4020 {
            return;
        }
        if self.mapper == 5 {
            match addr {
                0x5100 => { self.mmc5_prg_mode = val & 0x03; return; }
                0x5102 => { self.mmc5_ram_pro1 = val & 0x03; return; }
                0x5103 => { self.mmc5_ram_pro2 = val & 0x03; return; }
                0x5101 | 0x5104..=0x5107 | 0x5120..=0x5130 => {
                    self.ppu_catch_up();
                    self.note_split();
                    self.unseen.mmc5_write(addr, val);
                    if addr == 0x5104 { self.mmc5_exram_mode = val & 0x03; }
                    return;
                }
                // A screen of two halves side by side.
                0x5200 => { self.split |= val & 0x80 != 0; return; }
                0x5204 => { self.split |= val & 0x80 != 0; return; }
                0x5113 => { self.mmc5_ram_bank = val & 0x07; return; }
                0x5114 => { self.mmc5_prg_reg[0] = val; return; }
                0x5115 => { self.mmc5_prg_reg[1] = val; return; }
                0x5116 => { self.mmc5_prg_reg[2] = val; return; }
                0x5117 => { self.mmc5_prg_reg[3] = val; return; }
                0x5205 => { self.mmc5_mul_a = val; return; }
                0x5206 => { self.mmc5_mul_b = val; return; }
                0x5C00..=0x5FFF => {
                    let idx = (addr - 0x5C00) as usize;
                    match self.mmc5_exram_mode {
                        0 | 1 => {
                            // Real MMC5 silicon: in modes 0/1, CPU writes to ExRAM
                            // only latch during active rendering; writes during VBlank
                            // or forced blanking write $00. Safe VBlank updates must
                            // switch $5104 to mode 2 before writing and restore mode 1.
                            self.ppu_catch_up();
                            let vbl_clear = if self.pal {
                                PAL_VBLANK_CLEAR_DOT
                            } else {
                                VBLANK_CLEAR_DOT
                            };
                            let in_vblank = (VBLANK_SET_DOT..vbl_clear).contains(&self.frame_dot);
                            let rendering_on = (self.ppumask & 0x18) != 0;
                            self.exram[idx] = if rendering_on && !in_vblank { val } else { 0x00 };
                        }
                        2 => {
                            self.exram[idx] = val;
                        }
                        _ => {}
                    }
                    return;
                }
                _ => {}
            }
        }
        if (0x6000..0x8000).contains(&addr) {
            if self.mapper == 5 && (self.mmc5_ram_pro1 != 0x02 || self.mmc5_ram_pro2 != 0x01) {
                return;
            }
            if self.mmc1_ram_disabled() {
                return;
            }
            let rbank = if self.mapper == 1 {
                ((self.mmc1_chr0 >> 2) & 0x03) as usize
            } else {
                (self.mmc5_ram_bank & 0x07) as usize
            };
            if rbank < 4 {
                if rbank == 0 && self.cfg.watch_ram.is_some_and(|(lo, hi)| lo <= addr && addr <= hi) {
                    self.ram_writes.push((self.frame_count, addr, val));
                }
                self.prg_ram[rbank * 8192 + ((addr - 0x6000) as usize)] = val;
            }
            return;
        }
        if addr >= 0x8000 && self.mapper == 2 {
            self.uxrom_bank = val;
            return;
        }
        if addr >= 0x8000 && self.mapper == 3 {
            let old = self.cnrom_bank;
            self.cnrom_bank = val;
            if !self.chr_rom.is_empty() {
                let banks = (self.chr_rom.len() / 8192).max(1);
                let b = usize::from(val) % banks;
                if b != usize::from(old) % banks {
                    self.ppu_catch_up();
                    self.note_split();
                }
                self.chr_mem
                    .copy_from_slice(&self.chr_rom[b * 8192..(b + 1) * 8192]);
            }
            return;
        }
        if addr >= 0x8000 && self.mapper == 1 {
            if (val & 0x80) != 0 {
                self.mmc1_sr = 0x10;
                self.mmc1_ctrl |= 0x0C;
            } else {
                let complete = (self.mmc1_sr & 0x01) != 0;
                self.mmc1_sr = (self.mmc1_sr >> 1) | ((val & 0x01) << 4);
                if complete {
                    let rv = self.mmc1_sr & 0x1F;
                    let shown = match addr {
                        0x8000..0xA000 => self.mmc1_ctrl ^ rv,
                        0xA000..0xC000 => (self.mmc1_chr0 ^ rv) & 1,
                        0xC000..0xE000 => (self.mmc1_chr1 ^ rv) & 1,
                        _ => 0,
                    };
                    if shown & 0x13 != 0 {
                        self.ppu_catch_up();
                        self.note_split();
                    }
                    if addr < 0xA000 { self.mmc1_ctrl = rv; }
                    else if addr < 0xC000 { self.mmc1_chr0 = rv; }
                    else if addr < 0xE000 { self.mmc1_chr1 = rv; }
                    else { self.mmc1_prg = rv; }
                    self.mmc1_sr = 0x10;
                }
            }
        }
    }

    #[inline]
    fn read16(&mut self, addr: u16) -> u16 {
        let lo = self.cpu_read(addr) as u16;
        let hi = self.cpu_read(addr.wrapping_add(1)) as u16;
        lo | (hi << 8)
    }

    #[inline]
    fn read16_zp(&self, zp: u8) -> u16 {
        (self.ram[zp as usize] as u16) | ((self.ram[zp.wrapping_add(1) as usize] as u16) << 8)
    }

    #[inline]
    fn push(&mut self, v: u8) {
        self.instr_writes.push(0x0100 + u16::from(self.sp));
        self.ram[0x0100 + (self.sp as usize)] = v;
        self.sp = self.sp.wrapping_sub(1);
    }

    #[inline]
    fn pop(&mut self) -> u8 {
        self.sp = self.sp.wrapping_add(1);
        self.ram[0x0100 + (self.sp as usize)]
    }

    #[inline]
    fn fetch(&mut self) -> u8 {
        let pc = self.pc;
        self.pc = pc.wrapping_add(1);
        self.cpu_read(pc)
    }

    #[inline]
    fn fetch16(&mut self) -> u16 {
        let pc = self.pc;
        self.pc = pc.wrapping_add(2);
        self.read16(pc)
    }

    #[inline]
    fn do_adc(&mut self, v: u8) {
        let sum = (self.a as u16) + (v as u16) + ((self.p & F_C) as u16);
        let res = sum as u8;
        let ov = if (!(self.a ^ v) & (self.a ^ res) & 0x80) != 0 { F_V } else { 0 };
        self.p = (self.p & !(F_C | F_V)) | if sum > 0xFF { F_C } else { 0 } | ov;
        self.a = res;
        self.set_zn(res);
    }

    #[inline]
    fn do_cmp(&mut self, reg: u8, v: u8) {
        let diff = reg.wrapping_sub(v);
        self.p = (self.p & !F_C) | if reg >= v { F_C } else { 0 };
        self.set_zn(diff);
    }

    #[inline]
    fn do_branch(&mut self, cond: bool) -> u64 {
        let rel = self.fetch() as i8;
        if !cond {
            return 2;
        }
        let old = self.pc;
        self.pc = old.wrapping_add(rel as i16 as u16);
        if (old & 0xFF00) != (self.pc & 0xFF00) { 4 } else { 3 }
    }

    fn on_frame_boundary(&mut self) {
        self.frame_count += 1;
        for &(f, mask) in &self.cfg.pad_events {
            if f == self.frame_count {
                self.pad_state = mask;
            }
        }
        if let Some(cf) = self.cfg.capture_frame_at
            && cf == self.frame_count
        {
            self.captured_fb = Some(self.render_rgb24());
        }
        for i in 0..self.cfg.capture_pngs.len() {
            if self.cfg.capture_pngs[i].0 == self.frame_count {
                let fb = self.render_rgb24();
                let path = self.cfg.capture_pngs[i].1.clone();
                if let Err(e) = write_png_rgb24(&path, &fb) {
                    self.fail_msg = Some(e);
                    self.done = true;
                }
            }
        }
        if self.cfg.max_frames > 0 && self.frame_count >= self.cfg.max_frames {
            if !self.cfg.expect.is_empty() && self.expect_idx < self.cfg.expect.len() {
                self.fail_msg = Some(format!(
                    "frame timeout after {} frames ({}/{} expected tuples)",
                    self.frame_count,
                    self.expect_idx,
                    self.cfg.expect.len()
                ));
            }
            self.done = true;
        }
    }

    fn step_cpu(&mut self) {
        if self.nmi_pending {
            self.nmi_pending = false;
            self.instr_writes.clear();
            self.in_nmi = true;
            self.nmi_start_cyc = self.cycles;
            let pc = self.pc;
            self.push((pc >> 8) as u8);
            self.push((pc & 0xFF) as u8);
            let p = (self.p & !F_B) | F_U;
            self.push(p);
            self.p |= F_I;
            self.pc = self.read16(0xFFFA);
            self.cycles += 7;
            self.ppu_tick(7);
            if let Some(p) = &mut self.prof {
                p.on_nmi_entry(7);
            }
            return;
        }

        self.instr_bus = 0;
        self.instr_dots = 0;
        self.instr_writes.clear();
        self.nmi_edge_dot = None;
        let (pc0, nmi0, ntok0, preset0) = (self.pc, self.in_nmi, self.tokens.len(), self.preset_injected);
        let op = self.fetch();
        let mut cyc = 2u64;

        macro_rules! am_abx {
            () => {{
                let base = self.fetch16();
                let eff = base.wrapping_add(self.x as u16);
                (eff, (base & 0xFF00) != (eff & 0xFF00))
            }};
        }
        macro_rules! am_aby {
            () => {{
                let base = self.fetch16();
                let eff = base.wrapping_add(self.y as u16);
                (eff, (base & 0xFF00) != (eff & 0xFF00))
            }};
        }
        macro_rules! am_izy {
            () => {{
                let zp = self.fetch();
                let base = self.read16_zp(zp);
                let eff = base.wrapping_add(self.y as u16);
                (eff, (base & 0xFF00) != (eff & 0xFF00))
            }};
        }

        match op {
            // LDA
            0xA9 => { let v = self.fetch(); self.a = v; self.set_zn(v); cyc = 2; }
            0xA5 => { let a = self.fetch() as u16; let v = self.cpu_read(a); self.a = v; self.set_zn(v); cyc = 3; }
            0xB5 => { let a = self.fetch().wrapping_add(self.x) as u16; let v = self.cpu_read(a); self.a = v; self.set_zn(v); cyc = 4; }
            0xAD => { let a = self.fetch16(); let v = self.cpu_read(a); self.a = v; self.set_zn(v); cyc = 4; }
            0xBD => { let (a, px) = am_abx!(); let v = self.cpu_read(a); self.a = v; self.set_zn(v); cyc = 4 + px as u64; }
            0xB9 => { let (a, px) = am_aby!(); let v = self.cpu_read(a); self.a = v; self.set_zn(v); cyc = 4 + px as u64; }
            0xA1 => { let zp = self.fetch().wrapping_add(self.x); let a = self.read16_zp(zp); let v = self.cpu_read(a); self.a = v; self.set_zn(v); cyc = 6; }
            0xB1 => { let (a, px) = am_izy!(); let v = self.cpu_read(a); self.a = v; self.set_zn(v); cyc = 5 + px as u64; }
            // LDX
            0xA2 => { let v = self.fetch(); self.x = v; self.set_zn(v); cyc = 2; }
            0xA6 => { let a = self.fetch() as u16; let v = self.cpu_read(a); self.x = v; self.set_zn(v); cyc = 3; }
            0xB6 => { let a = self.fetch().wrapping_add(self.y) as u16; let v = self.cpu_read(a); self.x = v; self.set_zn(v); cyc = 4; }
            0xAE => { let a = self.fetch16(); let v = self.cpu_read(a); self.x = v; self.set_zn(v); cyc = 4; }
            0xBE => { let (a, px) = am_aby!(); let v = self.cpu_read(a); self.x = v; self.set_zn(v); cyc = 4 + px as u64; }
            // LDY
            0xA0 => { let v = self.fetch(); self.y = v; self.set_zn(v); cyc = 2; }
            0xA4 => { let a = self.fetch() as u16; let v = self.cpu_read(a); self.y = v; self.set_zn(v); cyc = 3; }
            0xB4 => { let a = self.fetch().wrapping_add(self.x) as u16; let v = self.cpu_read(a); self.y = v; self.set_zn(v); cyc = 4; }
            0xAC => { let a = self.fetch16(); let v = self.cpu_read(a); self.y = v; self.set_zn(v); cyc = 4; }
            0xBC => { let (a, px) = am_abx!(); let v = self.cpu_read(a); self.y = v; self.set_zn(v); cyc = 4 + px as u64; }
            // STA
            0x85 => { let a = self.fetch() as u16; self.cpu_write(a, self.a); cyc = 3; }
            0x95 => { let a = self.fetch().wrapping_add(self.x) as u16; self.cpu_write(a, self.a); cyc = 4; }
            0x8D => { let a = self.fetch16(); self.cpu_write(a, self.a); cyc = 4; }
            0x9D => { let (a, _) = am_abx!(); self.cpu_write(a, self.a); cyc = 5; }
            0x99 => { let (a, _) = am_aby!(); self.cpu_write(a, self.a); cyc = 5; }
            0x81 => { let zp = self.fetch().wrapping_add(self.x); let a = self.read16_zp(zp); self.cpu_write(a, self.a); cyc = 6; }
            0x91 => { let (a, _) = am_izy!(); self.cpu_write(a, self.a); cyc = 6; }
            // STX / STY
            0x86 => { let a = self.fetch() as u16; self.cpu_write(a, self.x); cyc = 3; }
            0x96 => { let a = self.fetch().wrapping_add(self.y) as u16; self.cpu_write(a, self.x); cyc = 4; }
            0x8E => { let a = self.fetch16(); self.cpu_write(a, self.x); cyc = 4; }
            0x84 => { let a = self.fetch() as u16; self.cpu_write(a, self.y); cyc = 3; }
            0x94 => { let a = self.fetch().wrapping_add(self.x) as u16; self.cpu_write(a, self.y); cyc = 4; }
            0x8C => { let a = self.fetch16(); self.cpu_write(a, self.y); cyc = 4; }
            // Transfers
            0xAA => { self.x = self.a; self.set_zn(self.x); }
            0xA8 => { self.y = self.a; self.set_zn(self.y); }
            0x8A => { self.a = self.x; self.set_zn(self.a); }
            0x98 => { self.a = self.y; self.set_zn(self.a); }
            0xBA => { self.x = self.sp; self.set_zn(self.x); }
            0x9A => { self.sp = self.x; }
            // Stack
            0x48 => { let a = self.a; self.push(a); cyc = 3; }
            0x68 => { let v = self.pop(); self.a = v; self.set_zn(v); cyc = 4; }
            0x08 => { let p = self.p | F_B | F_U; self.push(p); cyc = 3; }
            0x28 => { let v = self.pop(); self.p = (v & !F_B) | F_U; cyc = 4; }
            // Logic AND
            0x29 => { let v = self.fetch(); self.a &= v; self.set_zn(self.a); cyc = 2; }
            0x25 => { let a = self.fetch() as u16; let v = self.cpu_read(a); self.a &= v; self.set_zn(self.a); cyc = 3; }
            0x35 => { let a = self.fetch().wrapping_add(self.x) as u16; let v = self.cpu_read(a); self.a &= v; self.set_zn(self.a); cyc = 4; }
            0x2D => { let a = self.fetch16(); let v = self.cpu_read(a); self.a &= v; self.set_zn(self.a); cyc = 4; }
            0x3D => { let (a, px) = am_abx!(); let v = self.cpu_read(a); self.a &= v; self.set_zn(self.a); cyc = 4 + px as u64; }
            0x39 => { let (a, px) = am_aby!(); let v = self.cpu_read(a); self.a &= v; self.set_zn(self.a); cyc = 4 + px as u64; }
            0x21 => { let zp = self.fetch().wrapping_add(self.x); let a = self.read16_zp(zp); let v = self.cpu_read(a); self.a &= v; self.set_zn(self.a); cyc = 6; }
            0x31 => { let (a, px) = am_izy!(); let v = self.cpu_read(a); self.a &= v; self.set_zn(self.a); cyc = 5 + px as u64; }
            // ORA
            0x09 => { let v = self.fetch(); self.a |= v; self.set_zn(self.a); cyc = 2; }
            0x05 => { let a = self.fetch() as u16; let v = self.cpu_read(a); self.a |= v; self.set_zn(self.a); cyc = 3; }
            0x15 => { let a = self.fetch().wrapping_add(self.x) as u16; let v = self.cpu_read(a); self.a |= v; self.set_zn(self.a); cyc = 4; }
            0x0D => { let a = self.fetch16(); let v = self.cpu_read(a); self.a |= v; self.set_zn(self.a); cyc = 4; }
            0x1D => { let (a, px) = am_abx!(); let v = self.cpu_read(a); self.a |= v; self.set_zn(self.a); cyc = 4 + px as u64; }
            0x19 => { let (a, px) = am_aby!(); let v = self.cpu_read(a); self.a |= v; self.set_zn(self.a); cyc = 4 + px as u64; }
            0x01 => { let zp = self.fetch().wrapping_add(self.x); let a = self.read16_zp(zp); let v = self.cpu_read(a); self.a |= v; self.set_zn(self.a); cyc = 6; }
            0x11 => { let (a, px) = am_izy!(); let v = self.cpu_read(a); self.a |= v; self.set_zn(self.a); cyc = 5 + px as u64; }
            // EOR
            0x49 => { let v = self.fetch(); self.a ^= v; self.set_zn(self.a); cyc = 2; }
            0x45 => { let a = self.fetch() as u16; let v = self.cpu_read(a); self.a ^= v; self.set_zn(self.a); cyc = 3; }
            0x55 => { let a = self.fetch().wrapping_add(self.x) as u16; let v = self.cpu_read(a); self.a ^= v; self.set_zn(self.a); cyc = 4; }
            0x4D => { let a = self.fetch16(); let v = self.cpu_read(a); self.a ^= v; self.set_zn(self.a); cyc = 4; }
            0x5D => { let (a, px) = am_abx!(); let v = self.cpu_read(a); self.a ^= v; self.set_zn(self.a); cyc = 4 + px as u64; }
            0x59 => { let (a, px) = am_aby!(); let v = self.cpu_read(a); self.a ^= v; self.set_zn(self.a); cyc = 4 + px as u64; }
            0x41 => { let zp = self.fetch().wrapping_add(self.x); let a = self.read16_zp(zp); let v = self.cpu_read(a); self.a ^= v; self.set_zn(self.a); cyc = 6; }
            0x51 => { let (a, px) = am_izy!(); let v = self.cpu_read(a); self.a ^= v; self.set_zn(self.a); cyc = 5 + px as u64; }
            // BIT
            0x24 => { let a = self.fetch() as u16; let v = self.cpu_read(a); self.p = (self.p & !(F_Z | F_V | F_N)) | if (self.a & v) == 0 { F_Z } else { 0 } | (v & (F_V | F_N)); cyc = 3; }
            0x2C => { let a = self.fetch16(); let v = self.cpu_read(a); self.p = (self.p & !(F_Z | F_V | F_N)) | if (self.a & v) == 0 { F_Z } else { 0 } | (v & (F_V | F_N)); cyc = 4; }
            // ADC
            0x69 => { let v = self.fetch(); self.do_adc(v); cyc = 2; }
            0x65 => { let a = self.fetch() as u16; let v = self.cpu_read(a); self.do_adc(v); cyc = 3; }
            0x75 => { let a = self.fetch().wrapping_add(self.x) as u16; let v = self.cpu_read(a); self.do_adc(v); cyc = 4; }
            0x6D => { let a = self.fetch16(); let v = self.cpu_read(a); self.do_adc(v); cyc = 4; }
            0x7D => { let (a, px) = am_abx!(); let v = self.cpu_read(a); self.do_adc(v); cyc = 4 + px as u64; }
            0x79 => { let (a, px) = am_aby!(); let v = self.cpu_read(a); self.do_adc(v); cyc = 4 + px as u64; }
            0x61 => { let zp = self.fetch().wrapping_add(self.x); let a = self.read16_zp(zp); let v = self.cpu_read(a); self.do_adc(v); cyc = 6; }
            0x71 => { let (a, px) = am_izy!(); let v = self.cpu_read(a); self.do_adc(v); cyc = 5 + px as u64; }
            // SBC
            0xE9 => { let v = !self.fetch(); self.do_adc(v); cyc = 2; }
            0xE5 => { let a = self.fetch() as u16; let v = !self.cpu_read(a); self.do_adc(v); cyc = 3; }
            0xF5 => { let a = self.fetch().wrapping_add(self.x) as u16; let v = !self.cpu_read(a); self.do_adc(v); cyc = 4; }
            0xED => { let a = self.fetch16(); let v = !self.cpu_read(a); self.do_adc(v); cyc = 4; }
            0xFD => { let (a, px) = am_abx!(); let v = !self.cpu_read(a); self.do_adc(v); cyc = 4 + px as u64; }
            0xF9 => { let (a, px) = am_aby!(); let v = !self.cpu_read(a); self.do_adc(v); cyc = 4 + px as u64; }
            0xE1 => { let zp = self.fetch().wrapping_add(self.x); let a = self.read16_zp(zp); let v = !self.cpu_read(a); self.do_adc(v); cyc = 6; }
            0xF1 => { let (a, px) = am_izy!(); let v = !self.cpu_read(a); self.do_adc(v); cyc = 5 + px as u64; }
            // CMP / CPX / CPY
            0xC9 => { let v = self.fetch(); self.do_cmp(self.a, v); cyc = 2; }
            0xC5 => { let a = self.fetch() as u16; let v = self.cpu_read(a); self.do_cmp(self.a, v); cyc = 3; }
            0xD5 => { let a = self.fetch().wrapping_add(self.x) as u16; let v = self.cpu_read(a); self.do_cmp(self.a, v); cyc = 4; }
            0xCD => { let a = self.fetch16(); let v = self.cpu_read(a); self.do_cmp(self.a, v); cyc = 4; }
            0xDD => { let (a, px) = am_abx!(); let v = self.cpu_read(a); self.do_cmp(self.a, v); cyc = 4 + px as u64; }
            0xD9 => { let (a, px) = am_aby!(); let v = self.cpu_read(a); self.do_cmp(self.a, v); cyc = 4 + px as u64; }
            0xC1 => { let zp = self.fetch().wrapping_add(self.x); let a = self.read16_zp(zp); let v = self.cpu_read(a); self.do_cmp(self.a, v); cyc = 6; }
            0xD1 => { let (a, px) = am_izy!(); let v = self.cpu_read(a); self.do_cmp(self.a, v); cyc = 5 + px as u64; }
            0xE0 => { let v = self.fetch(); self.do_cmp(self.x, v); cyc = 2; }
            0xE4 => { let a = self.fetch() as u16; let v = self.cpu_read(a); self.do_cmp(self.x, v); cyc = 3; }
            0xEC => { let a = self.fetch16(); let v = self.cpu_read(a); self.do_cmp(self.x, v); cyc = 4; }
            0xC0 => { let v = self.fetch(); self.do_cmp(self.y, v); cyc = 2; }
            0xC4 => { let a = self.fetch() as u16; let v = self.cpu_read(a); self.do_cmp(self.y, v); cyc = 3; }
            0xCC => { let a = self.fetch16(); let v = self.cpu_read(a); self.do_cmp(self.y, v); cyc = 4; }
            // INC / DEC / INX / DEX / INY / DEY
            0xE6 => { let a = self.fetch() as u16; let v = self.cpu_read(a).wrapping_add(1); self.cpu_write(a, v); self.set_zn(v); cyc = 5; }
            0xF6 => { let a = self.fetch().wrapping_add(self.x) as u16; let v = self.cpu_read(a).wrapping_add(1); self.cpu_write(a, v); self.set_zn(v); cyc = 6; }
            0xEE => { let a = self.fetch16(); let v = self.cpu_read(a).wrapping_add(1); self.cpu_write(a, v); self.set_zn(v); cyc = 6; }
            0xFE => { let (a, _) = am_abx!(); let v = self.cpu_read(a).wrapping_add(1); self.cpu_write(a, v); self.set_zn(v); cyc = 7; }
            0xC6 => { let a = self.fetch() as u16; let v = self.cpu_read(a).wrapping_sub(1); self.cpu_write(a, v); self.set_zn(v); cyc = 5; }
            0xD6 => { let a = self.fetch().wrapping_add(self.x) as u16; let v = self.cpu_read(a).wrapping_sub(1); self.cpu_write(a, v); self.set_zn(v); cyc = 6; }
            0xCE => { let a = self.fetch16(); let v = self.cpu_read(a).wrapping_sub(1); self.cpu_write(a, v); self.set_zn(v); cyc = 6; }
            0xDE => { let (a, _) = am_abx!(); let v = self.cpu_read(a).wrapping_sub(1); self.cpu_write(a, v); self.set_zn(v); cyc = 7; }
            0xE8 => { self.x = self.x.wrapping_add(1); self.set_zn(self.x); }
            0xCA => { self.x = self.x.wrapping_sub(1); self.set_zn(self.x); }
            0xC8 => { self.y = self.y.wrapping_add(1); self.set_zn(self.y); }
            0x88 => { self.y = self.y.wrapping_sub(1); self.set_zn(self.y); }
            // Shifts & Rotates
            0x0A => { self.p = (self.p & !F_C) | (self.a >> 7); self.a <<= 1; self.set_zn(self.a); }
            0x06 => { let a = self.fetch() as u16; let v = self.cpu_read(a); self.p = (self.p & !F_C) | (v >> 7); let r = v << 1; self.cpu_write(a, r); self.set_zn(r); cyc = 5; }
            0x16 => { let a = self.fetch().wrapping_add(self.x) as u16; let v = self.cpu_read(a); self.p = (self.p & !F_C) | (v >> 7); let r = v << 1; self.cpu_write(a, r); self.set_zn(r); cyc = 6; }
            0x0E => { let a = self.fetch16(); let v = self.cpu_read(a); self.p = (self.p & !F_C) | (v >> 7); let r = v << 1; self.cpu_write(a, r); self.set_zn(r); cyc = 6; }
            0x1E => { let (a, _) = am_abx!(); let v = self.cpu_read(a); self.p = (self.p & !F_C) | (v >> 7); let r = v << 1; self.cpu_write(a, r); self.set_zn(r); cyc = 7; }
            0x4A => { self.p = (self.p & !F_C) | (self.a & 1); self.a >>= 1; self.set_zn(self.a); }
            0x46 => { let a = self.fetch() as u16; let v = self.cpu_read(a); self.p = (self.p & !F_C) | (v & 1); let r = v >> 1; self.cpu_write(a, r); self.set_zn(r); cyc = 5; }
            0x56 => { let a = self.fetch().wrapping_add(self.x) as u16; let v = self.cpu_read(a); self.p = (self.p & !F_C) | (v & 1); let r = v >> 1; self.cpu_write(a, r); self.set_zn(r); cyc = 6; }
            0x4E => { let a = self.fetch16(); let v = self.cpu_read(a); self.p = (self.p & !F_C) | (v & 1); let r = v >> 1; self.cpu_write(a, r); self.set_zn(r); cyc = 6; }
            0x5E => { let (a, _) = am_abx!(); let v = self.cpu_read(a); self.p = (self.p & !F_C) | (v & 1); let r = v >> 1; self.cpu_write(a, r); self.set_zn(r); cyc = 7; }
            0x2A => { let c = self.p & F_C; self.p = (self.p & !F_C) | (self.a >> 7); self.a = (self.a << 1) | c; self.set_zn(self.a); }
            0x26 => { let a = self.fetch() as u16; let v = self.cpu_read(a); let c = self.p & F_C; self.p = (self.p & !F_C) | (v >> 7); let r = (v << 1) | c; self.cpu_write(a, r); self.set_zn(r); cyc = 5; }
            0x36 => { let a = self.fetch().wrapping_add(self.x) as u16; let v = self.cpu_read(a); let c = self.p & F_C; self.p = (self.p & !F_C) | (v >> 7); let r = (v << 1) | c; self.cpu_write(a, r); self.set_zn(r); cyc = 6; }
            0x2E => { let a = self.fetch16(); let v = self.cpu_read(a); let c = self.p & F_C; self.p = (self.p & !F_C) | (v >> 7); let r = (v << 1) | c; self.cpu_write(a, r); self.set_zn(r); cyc = 6; }
            0x3E => { let (a, _) = am_abx!(); let v = self.cpu_read(a); let c = self.p & F_C; self.p = (self.p & !F_C) | (v >> 7); let r = (v << 1) | c; self.cpu_write(a, r); self.set_zn(r); cyc = 7; }
            0x6A => { let c = (self.p & F_C) << 7; self.p = (self.p & !F_C) | (self.a & 1); self.a = (self.a >> 1) | c; self.set_zn(self.a); }
            0x66 => { let a = self.fetch() as u16; let v = self.cpu_read(a); let c = (self.p & F_C) << 7; self.p = (self.p & !F_C) | (v & 1); let r = (v >> 1) | c; self.cpu_write(a, r); self.set_zn(r); cyc = 5; }
            0x76 => { let a = self.fetch().wrapping_add(self.x) as u16; let v = self.cpu_read(a); let c = (self.p & F_C) << 7; self.p = (self.p & !F_C) | (v & 1); let r = (v >> 1) | c; self.cpu_write(a, r); self.set_zn(r); cyc = 6; }
            0x6E => { let a = self.fetch16(); let v = self.cpu_read(a); let c = (self.p & F_C) << 7; self.p = (self.p & !F_C) | (v & 1); let r = (v >> 1) | c; self.cpu_write(a, r); self.set_zn(r); cyc = 6; }
            0x7E => { let (a, _) = am_abx!(); let v = self.cpu_read(a); let c = (self.p & F_C) << 7; self.p = (self.p & !F_C) | (v & 1); let r = (v >> 1) | c; self.cpu_write(a, r); self.set_zn(r); cyc = 7; }
            // Branches
            0x10 => cyc = self.do_branch((self.p & F_N) == 0),
            0x30 => cyc = self.do_branch((self.p & F_N) != 0),
            0x50 => cyc = self.do_branch((self.p & F_V) == 0),
            0x70 => cyc = self.do_branch((self.p & F_V) != 0),
            0x90 => cyc = self.do_branch((self.p & F_C) == 0),
            0xB0 => cyc = self.do_branch((self.p & F_C) != 0),
            0xD0 => cyc = self.do_branch((self.p & F_Z) == 0),
            0xF0 => cyc = self.do_branch((self.p & F_Z) != 0),
            // Jumps & Subroutines
            0x4C => { self.pc = self.fetch16(); cyc = 3; }
            0x6C => {
                let ptr = self.fetch16();
                let lo = self.cpu_read(ptr) as u16;
                let hi_addr = (ptr & 0xFF00) | (((ptr as u8).wrapping_add(1)) as u16);
                let hi = self.cpu_read(hi_addr) as u16;
                self.pc = lo | (hi << 8);
                cyc = 5;
            }
            0x20 => {
                let target = self.fetch16();
                let ret = self.pc.wrapping_sub(1);
                self.push((ret >> 8) as u8);
                self.push((ret & 0xFF) as u8);
                self.pc = target;
                cyc = 6;
            }
            0x60 => {
                let lo = self.pop() as u16;
                let hi = self.pop() as u16;
                self.pc = (lo | (hi << 8)).wrapping_add(1);
                cyc = 6;
            }
            0x40 => {
                let p = self.pop();
                self.p = (p & !F_B) | F_U;
                let lo = self.pop() as u16;
                let hi = self.pop() as u16;
                self.pc = lo | (hi << 8);
                cyc = 6;
                if self.in_nmi {
                    let dur = (self.cycles + cyc).saturating_sub(self.nmi_start_cyc);
                    if dur > self.max_nmi_cyc {
                        self.max_nmi_cyc = dur;
                        self.max_nmi_frame = self.frame_count;
                    }
                    if self.cfg.profile_render {
                        self.current_render.sprite_peak = self.sprite_peak();
                        self.current_render.frame = self.frame_count;
                        self.current_render.cycles = dur;
                        self.render_work.push(std::mem::take(&mut self.current_render));
                    }
                    self.in_nmi = false;
                }
            }
            0x00 => {
                self.pc = self.pc.wrapping_add(1);
                let pc = self.pc;
                self.push((pc >> 8) as u8);
                self.push((pc & 0xFF) as u8);
                let p = self.p | F_B | F_U;
                self.push(p);
                self.p |= F_I;
                self.pc = self.read16(0xFFFE);
                cyc = 7;
            }
            // Flags & NOP
            0x18 => self.p &= !F_C,
            0x38 => self.p |= F_C,
            0x58 => self.p &= !F_I,
            0x78 => self.p |= F_I,
            0xB8 => self.p &= !F_V,
            0xD8 => self.p &= !F_D,
            0xF8 => self.p |= F_D,
            0xEA => {}
            other => {
                self.fail_msg = Some(format!(
                    "unimplemented 6502 opcode 0x{:02X} at PC=0x{:04X}",
                    other,
                    self.pc.wrapping_sub(1)
                ));
                self.done = true;
                return;
            }
        }

        if self.polled {
            self.polled = false;
            self.poll_prev = true;
            self.poll_cycles += cyc;
        } else if self.poll_prev {
            self.poll_prev = false;
            if matches!(op, 0x10 | 0x30) {
                self.poll_cycles += cyc;
            }
        }
        self.cycles += cyc;
        self.phase_cycles[(self.ram[0x44] & 31) as usize] += cyc;
        if let Some(p) = &mut self.prof {
            if self.preset_injected && !preset0 {
                p.reset();
            }
            if self.tokens.len() != ntok0 {
                p.end_token(self.tokens.last().map_or(0, |t| t.pos));
            }
            p.on_instr(pc0, op, cyc, nmi0, self.pc, self.sp, &self.ram);
        }
        if self.in_nmi {
            self.nmi_cycles += cyc;
        }
        let dots = self.cyc_to_dots(cyc);
        let rest = dots.saturating_sub(self.instr_dots);
        let delayed = std::mem::take(&mut self.nmi_delayed);
        self.ppu_dots(rest);
        // nesdev "CPU interrupts": NMI is polled before the last cycle of an
        // instruction, so an edge inside that cycle waits one more instruction.
        if let Some(edge) = self.nmi_edge_dot
            && self.nmi_pending
            && edge + 3 > self.dot_clock
        {
            self.nmi_pending = false;
            self.nmi_delayed = true;
        }
        if delayed {
            self.nmi_pending = true;
        }
    }

    /// Bring the PPU up to the bus access in progress before a PPU register,
    /// OAM DMA or controller port access. The access is taken to be the
    /// instruction's `instr_bus`-th bus cycle (dummy reads and stack or
    /// zero-page pointer accesses are not counted, which leaves absolute and
    /// indexed register accesses exact) and sees the PPU `ACCESS_DOT` dots into it.
    fn ppu_catch_up(&mut self) {
        let target = 3 * self.instr_bus.saturating_sub(1) + ACCESS_DOT;
        if target > self.instr_dots {
            let n = target - self.instr_dots;
            self.instr_dots = target;
            self.ppu_dots(n);
        }
    }

    fn cyc_to_dots(&mut self, cyc: u64) -> u64 {
        if self.pal {
            let num = cyc * 16 + u64::from(self.pal_dot_rem);
            self.pal_dot_rem = (num % 5) as u8;
            num / 5
        } else {
            3 * cyc
        }
    }

    /// Advance the PPU by `cyc` whole CPU cycles (NMI entry, OAM DMA).
    fn ppu_tick(&mut self, cyc: u64) {
        let dots = self.cyc_to_dots(cyc);
        self.ppu_dots(dots);
    }

    /// Advance the PPU dot clock, raising every timing event crossed on the way:
    /// VBlank set (and NMI), VBlank clear, the odd-frame dot skip and the frame end.
    fn ppu_dots(&mut self, dots: u64) {
        let mut left = dots;
        while left > 0 {
            let prev = self.frame_dot;
            let step = left.min(self.frame_len - prev);
            self.frame_dot += step;
            self.dot_clock += step;
            left -= step;
            let crossed = |t: u64| prev < t && t <= prev + step;
            if crossed(VBLANK_SET_DOT) {
                if self.vbl_suppressed {
                    self.vbl_suppressed = false;
                } else {
                    self.ppustatus |= 0x80;
                    if (self.ppuctrl & 0x80) != 0 {
                        self.nmi_pending = true;
                        self.nmi_edge_dot = Some(self.dot_clock - (self.frame_dot - VBLANK_SET_DOT));
                    }
                }
            }
            let vbl_clear = if self.pal { PAL_VBLANK_CLEAR_DOT } else { VBLANK_CLEAR_DOT };
            if crossed(vbl_clear) {
                self.ppustatus &= !0x80;
            }
            if !self.pal && crossed(ODD_SKIP_DOT) && self.frame_count & 1 == SKIP_FRAME_PARITY && self.ppumask & 0x18 != 0 {
                self.frame_len = DOTS_PER_FRAME - 1;
            }
            if self.frame_dot >= self.frame_len {
                self.frame_dot = 0;
                self.frame_len = if self.pal { PAL_DOTS_PER_FRAME } else { DOTS_PER_FRAME };
                if self.cfg.record_apu {
                    let cyc_at = if self.pal {
                        (self.dot_clock * 5).div_ceil(16)
                    } else {
                        self.dot_clock.div_ceil(3)
                    };
                    self.frame_starts.push(cyc_at);
                }
                self.note_start();
                self.on_frame_boundary();
            }
        }
    }
}

/// A controller-only session. Observation is derived from visible RGB pixels.
pub struct PadSession(NesState);

impl PadSession {
    pub fn open(raw: &[u8]) -> Result<Self, String> {
        Ok(Self(NesState::from_bytes(raw, RunConfig::default())?))
    }
    pub fn open_with_sram(raw: &[u8], sram: Vec<u8>) -> Result<Self, String> {
        Self::open_with_config(
            raw,
            RunConfig {
                sram_in: Some(sram),
                ..Default::default()
            },
        )
    }
    pub fn open_with_config(raw: &[u8], cfg: RunConfig) -> Result<Self, String> {
        Ok(Self(NesState::from_bytes(raw, cfg)?))
    }
    pub fn frame(&self) -> u32 {
        self.0.frame_count
    }
    pub fn release(&mut self) {
        self.0.pad_state = 0;
    }
    pub fn advance(&mut self, mask: u8, frames: u32) -> Result<(), String> {
        let end = self
            .frame()
            .checked_add(frames)
            .ok_or("session frame overflow")?;
        self.0.pad_state = mask;
        while self.frame() < end && !self.0.done {
            self.0.step_cpu();
        }
        self.0.tokens.clear();
        self.release();
        if let Some(reason) = &self.0.fail_msg {
            return Err(reason.clone());
        }
        if self.frame() < end {
            return Err("cartridge stopped".into());
        }
        Ok(())
    }
    pub fn pixels(&self) -> Vec<u8> {
        self.0.render_rgb24()
    }
    pub fn cpu_ram(&self) -> &[u8] {
        &self.0.ram
    }
    pub fn prg_ram(&self) -> &[u8] {
        &self.0.prg_ram
    }
    /// Latest cycle into VBlank of a PPU write while drawing, and how many came
    /// after it.
    pub fn vblank_writes(&self) -> (u64, u32) {
        (self.0.vblank_write_peak, self.0.late_ppu_writes)
    }
    pub fn max_nmi_cycles(&self) -> (u64, u32) {
        (self.0.max_nmi_cyc, self.0.max_nmi_frame)
    }
    pub fn apu_timed(&self) -> &[(u64, u16, u8)] {
        &self.0.apu_timed
    }
    pub fn total_cycles(&self) -> u64 {
        self.0.cycles
    }
    pub fn exram(&self) -> &[u8] {
        &self.0.exram
    }
    pub fn nametable(&self) -> &[u8; 2048] {
        &self.0.nametable
    }
    pub fn tokens(&self) -> &[EmittedToken] {
        &self.0.tokens
    }
    pub fn clear_tokens(&mut self) {
        self.0.tokens.clear();
    }
    pub fn advance_preserving_tokens(&mut self, mask: u8, frames: u32) -> Result<(), String> {
        let end = self
            .frame()
            .checked_add(frames)
            .ok_or("session frame overflow")?;
        self.0.pad_state = mask;
        while self.frame() < end && !self.0.done {
            self.0.step_cpu();
        }
        self.release();
        if let Some(reason) = &self.0.fail_msg {
            return Err(reason.clone());
        }
        if self.frame() < end {
            return Err("cartridge stopped".into());
        }
        Ok(())
    }
    pub fn screen(&self) -> Result<Vec<u8>, String> {
        png_rgb24::<1>(&self.pixels())
    }
}

/// 2A03 sound registers ($4000-$4013, $4015, $4017) plus MMC5 expansion audio ($5000-$5015).
fn is_sound_register(mapper: u8, addr: u16) -> bool {
    matches!(addr, 0x4000..=0x4013 | 0x4015 | 0x4017)
        || (mapper == 5 && (0x5000..=0x5015).contains(&addr))
}

pub fn run_nes_rom(rom_path: &Path, cfg: RunConfig) -> Result<RunResult, String> {
    run_state(NesState::load(rom_path, cfg)?)
}

/// Run an in-memory NES 2.0 image (used by the synthetic-geometry harness, which
/// patches weight banks into one linked image per job instead of writing files).
pub fn run_nes_image(raw: &[u8], cfg: RunConfig) -> Result<RunResult, String> {
    run_state(NesState::from_bytes(raw, cfg)?)
}

fn run_state(mut s: NesState) -> Result<RunResult, String> {
    let max_total_cycles = 40_000_000_000u64;
    while !s.done && s.cycles < max_total_cycles {
        s.step_cpu();
    }
    if let Some(err) = s.fail_msg {
        return Err(err);
    }
    if !s.cfg.expect.is_empty() && s.expect_idx < s.cfg.expect.len() {
        return Err(format!(
            "completed with only {}/{} expected tuples",
            s.expect_idx,
            s.cfg.expect.len()
        ));
    }
    let cpu_hi = if s.cfg.record_apu {
        (0x8000..=0xFFFFu16).map(|a| s.cpu_read(a)).collect()
    } else {
        Vec::new()
    };
    let pattern_base = usize::from(s.ppuctrl & 0x10 != 0) * 4096;
    let sprite_peak = usize::from(s.sprite_peak());
    Ok(RunResult {
        mapper: s.mapper,
        tokens: s.tokens,
        frames: s.frame_count,
        total_cycles: s.cycles,
        max_nmi_cyc: s.max_nmi_cyc,
        max_nmi_frame: s.max_nmi_frame,
        max_oam_dma_vblank_cyc: s.max_oam_dma_vblank_cyc,
        bg_patterns: s.chr_mem[pattern_base..pattern_base + 4096].try_into().unwrap(),
        visible_sprite_peak: sprite_peak,
        selftest: s.ram[0x51],
        nt_index: if (s.ppuctrl & 0x02) != 0 { 2 } else { 0 },
        pal1: s.palette[1],
        saw_busy: s.saw_busy,
        saw_cancel: s.saw_cancel,
        cpu_ram: s.ram,
        prg_ram: s.prg_ram,
        nametable: s.nametable,
        t1_layers: s.t1_layers,
        ram_writes: s.ram_writes,
        render_work: s.render_work,
        tile_writes: s.tile_writes,
        apu_writes: s.apu_writes,
        apu_timed: s.apu_timed,
        cpu_hi,
        captured_fb: s.captured_fb,
        phase_cycles: s.phase_cycles,
        nmi_cycles: s.nmi_cycles,
        frame_starts: s.frame_starts,
        profile: s.prof,
    })
}

/// Execution trace for the 6502 fact-ledger verification harness (#150).
pub struct LedgerExecTrace {
    pub prg_ram: Vec<u8>,
    pub marks: Vec<(u8, u64)>,
    pub prg_ram_locked: bool,
}

/// Run a fact-ledger harness ROM until its `"FL01"` receipt lands in PRG-RAM
/// bank 0 (`$6000..$6003`) and `sv_unmap` locks PRG-RAM, recording exact CPU
/// cycle timestamps whenever `mark_addr` changes value.
pub fn run_ledger_trace(
    rom: &[u8],
    sram_in: Option<Vec<u8>>,
    mark_addr: u16,
    max_frames: u32,
) -> Result<LedgerExecTrace, String> {
    let mut s = NesState::from_bytes(
        rom,
        RunConfig {
            max_frames,
            sram_in,
            ..Default::default()
        },
    )?;
    let mut marks = Vec::new();
    let mut prev_mark = s.ram[(mark_addr as usize) & 0x7FF];
    let mut saw_receipt_at: Option<usize> = None;
    let mut post_steps = 0usize;
    let mut step_idx = 0usize;
    let max_cycles = u64::from(max_frames) * CYCLES_PER_FRAME;
    while !s.done && s.cycles < max_cycles {
        s.step_cpu();
        step_idx += 1;
        let cur_mark = s.ram[(mark_addr as usize) & 0x7FF];
        if cur_mark != prev_mark {
            marks.push((cur_mark, s.cycles));
            prev_mark = cur_mark;
        }
        if saw_receipt_at.is_none() && &s.prg_ram[0..4] == b"FL01" {
            saw_receipt_at = Some(step_idx);
        } else if saw_receipt_at.is_some() {
            post_steps += 1;
            if post_steps >= 120 {
                break;
            }
        }
    }
    let prg_ram_locked = match s.mapper {
        1 => (s.mmc1_prg & 0x10) != 0,
        5 => s.mmc5_ram_pro1 != 0x02 || s.mmc5_ram_pro2 != 0x01,
        _ => false,
    };
    Ok(LedgerExecTrace {
        prg_ram: s.prg_ram,
        marks,
        prg_ram_locked,
    })
}

/// Step a fact-ledger write ROM instruction-by-instruction and capture a full
/// 32 KiB `.sav` snapshot after every single byte store that mutates PRG-RAM
/// bank 3 (`0x6000..0x8000` in the `.sav` image).
pub fn capture_bank3_store_snapshots(
    rom: &[u8],
    sram_in: Vec<u8>,
    max_frames: u32,
) -> Result<(Vec<Vec<u8>>, Vec<u8>), String> {
    let mut s = NesState::from_bytes(
        rom,
        RunConfig {
            max_frames,
            sram_in: Some(sram_in),
            ..Default::default()
        },
    )?;
    let bank3 = 3 * 8192..4 * 8192;
    let mut prev_bank3 = s.prg_ram[bank3.clone()].to_vec();
    let mut snapshots = Vec::new();
    let mut saw_receipt = false;
    let mut post_steps = 0usize;
    let max_cycles = u64::from(max_frames) * CYCLES_PER_FRAME;
    while !s.done && s.cycles < max_cycles {
        s.step_cpu();
        if s.prg_ram[bank3.clone()] != prev_bank3 {
            snapshots.push(s.prg_ram.clone());
            prev_bank3.copy_from_slice(&s.prg_ram[bank3.clone()]);
        }
        if !saw_receipt && &s.prg_ram[0..4] == b"FL01" {
            saw_receipt = true;
        } else if saw_receipt {
            post_steps += 1;
            if post_steps >= 120 {
                break;
            }
        }
    }
    Ok((snapshots, s.prg_ram))
}

#[cfg(test)]
mod sprite_tests {
    use super::*;
    fn state() -> NesState {
        let mut rom = vec![0; 16 + 32768];
        rom[..6].copy_from_slice(b"NES\x1a\x02\x00");
        rom[6] = 0x12;
        let mut state = NesState::from_bytes(&rom, RunConfig::default()).unwrap();
        state.oam.fill(255);
        state.palette[0] = 0x0f;
        state.palette[1] = 0x2a;
        state.palette[17] = 0x28;
        state.ppumask = 0x1e;
        state
    }
    fn pixel(s: &NesState, x: usize, y: usize) -> [u8; 3] {
        let i = 3 * (y * 256 + x);
        s.render_rgb24()[i..i + 3].try_into().unwrap()
    }
    #[test]
    fn ninth_sprite_and_hidden_priority_cannot_leak_through() {
        let mut s = state();
        s.chr_mem[16] = 0x80;
        for i in 0..9 {
            s.oam[i * 4..i * 4 + 4].copy_from_slice(&[10, 1, 0, (20 + 8 * i) as u8]);
        }
        assert_eq!(pixel(&s, 76, 11), NES_PAL_RGB[0x28]);
        assert_eq!(pixel(&s, 84, 11), NES_PAL_RGB[0x0f]);
        s.oam[2] = 0x20;
        s.oam[7] = 20;
        s.chr_mem[3] = 0xff;
        assert_eq!(pixel(&s, 20, 11), NES_PAL_RGB[0x2a]);
        s.oam[2] = 0;
        assert_eq!(pixel(&s, 20, 11), NES_PAL_RGB[0x28]);
    }
    /// Boards that show other screens or banks than we draw have to say so.
    #[test]
    fn what_the_board_shows_and_we_do_not_is_noticed() {
        let board = |mapper: u8, writes: &[(u16, u8)], ppuctrl: u8| {
            let mut s = state();
            s.mapper = mapper;
            s.ppuctrl = ppuctrl;
            s.ppu_start = u16::from(ppuctrl & 3) << 10;
            for &(addr, val) in writes {
                if mapper == 1 {
                    (0..5).for_each(|bit| s.cpu_write(addr, val >> bit & 1));
                } else {
                    s.cpu_write(addr, val);
                }
            }
            s.ppu_vram_write(0x2000, 1);
            s.ppu_vram_write(0x2400, 2);
            s.note_start();
            assert!(!s.scrolled);
            s.unseen.shown
        };
        // MMC1: screens above each other are as we draw them. Side by side, the
        // second screen is another one.
        assert!(!board(1, &[(0x8000, 0x0f)], 0));
        assert!(board(1, &[(0x8000, 0x0e)], 0));
        // Two small banks in place, and then swapped.
        assert!(!board(1, &[(0x8000, 0x1f), (0xc000, 1)], 0));
        assert!(board(1, &[(0x8000, 0x1f), (0xa000, 1), (0xc000, 0)], 0));
        // MMC5: nothing set, one large bank in place, and one moved.
        assert!(!board(5, &[], 0));
        assert!(!board(5, &[(0x5101, 0), (0x5127, 0)], 0));
        assert!(board(5, &[(0x5101, 0), (0x5127, 1)], 0));
        assert!(board(5, &[(0x5121, 9)], 0));
        // Tall sprites leave the last four to the background.
        assert!(!board(5, &[(0x5128, 0)], 0x20));
        assert!(board(5, &[(0x5128, 7)], 0x20));
        assert!(board(5, &[(0x5105, 0x44)], 0));
        assert!(board(5, &[(0x5105, 0xff)], 0));
    }
    #[test]
    fn banks_switched_while_lines_are_shown_are_noticed() {
        for (dot, bank, noticed) in [
            (VBLANK_CLEAR_DOT + 5000, 1, true),
            (VBLANK_CLEAR_DOT + 5000, 2, false),
            (VBLANK_SET_DOT + 100, 1, false),
        ] {
            let mut s = state();
            s.mapper = 3;
            s.chr_rom = vec![0; 2 * 8192];
            s.frame_dot = dot;
            s.cpu_write(0x8000, bank);
            assert_eq!(s.split, noticed, "{dot} {bank}");
        }
    }
    #[test]
    fn grey_and_tint_change_what_is_shown() {
        let mut s = state();
        assert_eq!(pixel(&s, 0, 0), NES_PAL_RGB[0x0f]);
        s.palette[0] = 0x16;
        let [r, g, b] = NES_PAL_RGB[0x16];
        let dim = |part: u8| (u16::from(part) * 27 / 32) as u8;
        let wanted = [[r, dim(g), dim(b)], [dim(r), g, dim(b)], [dim(r), dim(g), b]];
        for (pal, order) in [(false, [0, 1, 2]), (true, [1, 0, 2])] {
            s.pal = pal;
            for (bit, strong) in order.into_iter().enumerate() {
                s.ppumask = 0x1e | 0x20 << bit;
                assert_eq!(pixel(&s, 0, 0), wanted[strong]);
            }
        }
        s.ppumask = 0x1f;
        assert_eq!(pixel(&s, 0, 0), NES_PAL_RGB[0x10]);
    }
    #[test]
    fn tall_sprite_uses_selected_bank_both_flips_and_left_clip() {
        let mut s = state();
        s.ppuctrl = 0x20;
        s.oam[..4].copy_from_slice(&[10, 1, 0xc0, 0]);
        s.chr_mem[0x1017] = 0x01;
        assert_eq!(pixel(&s, 0, 11), NES_PAL_RGB[0x28]);
        s.ppumask &= !4;
        assert_eq!(pixel(&s, 0, 11), NES_PAL_RGB[0x0f]);
    }
}

#[cfg(test)]
mod prg_ram_tests {
    #[test]
    fn seeded_power_varies_volatile_memory_and_preserves_battery() {
        let load = |flags, power_seed, sram_in| {
            let mut rom = vec![0; 16 + 32768];
            rom[..6].copy_from_slice(b"NES\x1a\x02\x00");
            rom[6] = flags;
            NesState::from_bytes(&rom, RunConfig { power_seed, sram_in, ..Default::default() }).unwrap()
        };
        let zero = load(0x10, None, None);
        let a = load(0x10, Some(0), None);
        let b = load(0x10, Some(0), None);
        let other = load(0x10, Some(1), None);
        assert_eq!(a.ram, b.ram);
        assert_eq!(a.oam, b.oam);
        assert_eq!(a.prg_ram, b.prg_ram);
        assert_ne!(a.ram, other.ram);
        assert_ne!(a.oam, other.oam);
        assert_ne!(a.prg_ram, other.prg_ram);
        assert_eq!(zero.ram, [0; 2048]);
        assert_eq!(load(0x12, Some(1), None).prg_ram, vec![0; 32768]);
        let save = vec![0xa5; 32768];
        assert_eq!(load(0x12, Some(1), Some(save.clone())).prg_ram, save);
    }
    use super::*;

    #[test]
    fn mmc1b_ram_disable_bit_blocks_reads_and_writes() {
        let mut rom = vec![0; 16 + 32768];
        rom[..6].copy_from_slice(b"NES\x1a\x02\x00");
        rom[6] = 0x12;
        let mut s = NesState::from_bytes(&rom, RunConfig::default()).unwrap();
        s.cpu_write(0x6123, 0x55);
        assert_eq!(s.cpu_read(0x6123), 0x55);
        // Serial write of $10 to the PRG register ($E000): five writes, LSB first.
        for bit in 0..5 {
            s.cpu_write(0xE000, (0x10 >> bit) & 1);
        }
        assert!(s.mmc1_ram_disabled());
        s.cpu_write(0x6123, 0xAA);
        assert_ne!(s.cpu_read(0x6123), 0x55, "disabled RAM must not drive the bus");
        for _ in 0..5 {
            s.cpu_write(0xE000, 0);
        }
        assert_eq!(s.cpu_read(0x6123), 0x55, "a write while disabled must not land");
    }
}

/// 2C02 and 2A03 timing, each test citing the behavior it pins. Frame ends are
/// also cross-checked against MesenCE by `movie mesen-check --trace` and the
/// `mesen-route` CI stage.
#[cfg(test)]
mod ppu_timing_tests {
    use super::*;

    /// A 32 KiB NROM image of NOPs with every vector at $8000.
    fn nops(record_apu: bool) -> NesState {
        let mut rom = vec![0xEAu8; 16 + 32768];
        rom[..16].fill(0);
        rom[..6].copy_from_slice(b"NES\x1a\x02\x00");
        let v = rom.len() - 6;
        rom[v..].copy_from_slice(&[0x00, 0x80, 0x00, 0x80, 0x00, 0x80]);
        NesState::from_bytes(&rom, RunConfig { record_apu, ..Default::default() }).unwrap()
    }

    fn frame_starts(rendering: bool, frames: usize) -> Vec<u64> {
        let mut s = nops(true);
        s.ppumask = if rendering { 0x18 } else { 0 };
        while s.frame_starts.len() < frames {
            s.ppu_tick(1);
        }
        s.frame_starts
    }

    #[test]
    fn frames_end_on_the_post_render_line_where_mesence_does() {
        // 341 x 262 = 89,342 dots, three per CPU cycle (nesdev "PPU frame
        // timing"). The first frame ends at scanline 240 after 27,278 cycles;
        // these are the `cpu.cycleCount` values MesenCE 2.2.1 reports at its
        // end-of-frame events with rendering off.
        assert_eq!(frame_starts(false, 4), vec![27_278, 57_059, 86_840, 116_620]);
        // With rendering on, every other pre-render line is one dot short
        // (nesdev "PPU frame timing", odd frames), so frames alternate 29,781
        // and 29,780 cycles: MesenCE's values for a ROM that renders at once.
        assert_eq!(frame_starts(true, 5), vec![27_278, 57_059, 86_839, 116_620, 146_400]);
    }

    #[test]
    fn vblank_sets_on_scanline_241_and_clears_on_the_pre_render_line() {
        // nesdev "PPU frame timing": the VBlank flag sets at dot 1 of scanline
        // 241 (and NMI fires if PPUCTRL bit 7 is on) and clears at dot 1 of the
        // pre-render line.
        let mut s = nops(false);
        s.ppuctrl = 0x80;
        s.frame_dot = 0;
        s.ppu_dots(VBLANK_SET_DOT - 1);
        assert_eq!((s.ppustatus & 0x80, s.nmi_pending), (0, false));
        s.ppu_dots(1);
        assert_eq!((s.ppustatus & 0x80, s.nmi_pending), (0x80, true));
        s.ppu_dots(VBLANK_CLEAR_DOT - VBLANK_SET_DOT);
        assert_eq!(s.ppustatus & 0x80, 0);
        assert_eq!(VBLANK_CLEAR_DOT - VBLANK_SET_DOT, 20 * 341, "VBlank lasts 20 scanlines");
    }

    /// Put the PPU so that a `$2002` read as the instruction's `bus`-th access
    /// lands `offset` dots after the VBlank flag would set.
    fn read_status_at(offset: i64, bus: u64) -> (NesState, u8) {
        let mut s = nops(false);
        s.ppuctrl = 0x80;
        s.ppustatus = 0;
        s.nmi_pending = false;
        s.frame_dot = (VBLANK_SET_DOT as i64 + offset - (3 * (bus as i64 - 1) + ACCESS_DOT as i64)) as u64;
        s.instr_bus = bus - 1;
        s.instr_dots = 0;
        s.nmi_edge_dot = None;
        let v = s.cpu_read(0x2002);
        (s, v)
    }

    #[test]
    fn ppustatus_read_races_vblank_as_documented() {
        // nesdev "PPU registers", PPUSTATUS: "Reading one PPU clock before reads
        // it as clear and never sets the flag or generates NMI for that frame."
        let (mut s, v) = read_status_at(-1, 4);
        assert_eq!(v & 0x80, 0);
        s.ppu_dots(30);
        assert_eq!((s.ppustatus & 0x80, s.nmi_pending), (0, false));
        // "Reading on the same PPU clock or one later reads it as set, clears
        // it, and suppresses the NMI for that frame": within the CPU cycle that
        // set it, before the 6502 polled the NMI line.
        for at in [0, 1] {
            let (s, v) = read_status_at(at, 4);
            assert_eq!((v & 0x80, s.ppustatus & 0x80, s.nmi_pending), (0x80, 0, false), "read {at} dots after");
        }
        // A read in a later cycle than the edge sees the flag and the NMI stays.
        let (s, v) = read_status_at(4, 4);
        assert_eq!((v & 0x80, s.nmi_pending), (0x80, true));
    }

    #[test]
    fn enabling_nmi_inside_vblank_fires_it_at_once() {
        // nesdev "PPU registers", PPUCTRL: setting bit 7 while the VBlank flag
        // is set generates an NMI immediately.
        let mut s = nops(false);
        s.ppustatus = 0x80;
        s.ppuctrl = 0;
        s.cpu_write(0x2000, 0x80);
        assert!(s.nmi_pending);
        let mut quiet = nops(false);
        quiet.ppustatus = 0;
        quiet.cpu_write(0x2000, 0x80);
        assert!(!quiet.nmi_pending);
    }

    #[test]
    fn nmi_edge_in_an_instructions_last_cycle_waits_one_instruction() {
        // nesdev "CPU interrupts": interrupts are polled before the final cycle
        // of an instruction, so an NMI that arrives in that cycle is taken after
        // the next instruction. NOP is 2 cycles: dots 0-2 and 3-5.
        for (edge, taken_after) in [(2u64, 1u32), (5, 2)] {
            let mut s = nops(false);
            s.ppuctrl = 0x80;
            s.frame_dot = VBLANK_SET_DOT - edge;
            let mut n = 0;
            while !s.nmi_pending {
                s.step_cpu();
                n += 1;
            }
            assert_eq!(n, taken_after, "edge {edge} dots into the NOP");
        }
    }

    #[test]
    fn oam_dma_costs_513_or_514_cycles() {
        // nesdev "PPU registers", OAMDMA: 513 cycles, plus 1 alignment cycle on
        // every other CPU cycle. Counting the 7 reset cycles, that is a DMA that
        // would start on an even cycle here (the phase MesenCE uses).
        for (start, cost) in [(100u64, 514u64), (101, 513)] {
            let mut s = nops(false);
            s.cycles = start - 4;
            s.instr_bus = 3;
            s.cpu_write(0x4014, 0x02);
            assert_eq!(s.cycles - (start - 4), cost);
        }
    }

    #[test]
    fn the_cpu_starts_after_the_reset_sequence() {
        // nesdev "CPU interrupts": reset takes 7 cycles before the first fetch.
        let s = nops(false);
        assert_eq!(s.cycles, RESET_CYCLES);
        assert_eq!(s.dot_clock, 3 * RESET_CYCLES);
        assert_eq!(s.frame_dot, POWER_ON_DOT + 3 * RESET_CYCLES);
    }

    #[test]
    fn mmc5_exram_mode1_selects_per_tile_palette_and_chr_bank() {
        // Build a minimal 512 KiB PRG + 8 KiB CHR-ROM MMC5 image.
        let mut rom = vec![0u8; 16 + 512 * 1024 + 8192];
        rom[..16].copy_from_slice(&[
            b'N', b'E', b'S', 0x1A, 32, 1, 0x52, 0x08, 0, 0, 0x90, 0, 0, 0, 0, 0,
        ]);
        let chr_base = 16 + 512 * 1024;
        // Bank 0 tile 1: solid color index 1 (lo=$FF, hi=$00).
        rom[chr_base + 16..chr_base + 24].fill(0xFF);
        // Bank 1 ($1000) tile 1: solid color index 2 (lo=$00, hi=$FF).
        rom[chr_base + 4096 + 24..chr_base + 4096 + 32].fill(0xFF);

        let mut s = NesState::from_bytes(&rom, RunConfig::default()).unwrap();
        s.ppumask = 0x0A; // background + left-8px enabled
        s.palette[0] = 0x0F;
        s.palette[1] = 0x11; // pal 0 color 1
        s.palette[2] = 0x21; // pal 0 color 2
        s.palette[5] = 0x16; // pal 1 color 1
        s.palette[9] = 0x2A; // pal 2 color 1
        s.palette[10] = 0x37; // pal 2 color 2

        // Place tile 1 at two adjacent 8x8 cells (2, 0) and (3, 0) inside the SAME 16x16 block.
        s.nametable[2] = 1;
        s.nametable[3] = 1;
        s.nametable[960] = 0x00; // standard 16x16 attribute selects palette 0 for both

        // Write ExRAM via safe Mode 2 ($5104 = $02):
        // tile (2, 0): palette 1, CHR bank 0 -> 0x40
        // tile (3, 0): palette 2, CHR bank 1 -> 0x81
        s.cpu_write(0x5104, 0x02);
        s.cpu_write(0x5C02, 0x40);
        s.cpu_write(0x5C03, 0x81);
        assert_eq!(s.cpu_read(0x5C02), 0x40);
        assert_eq!(s.cpu_read(0x5C03), 0x81);

        let px = |st: &NesState, x: usize, y: usize| -> [u8; 3] {
            let i = (y * 256 + x) * 3;
            st.render_rgb24()[i..i + 3].try_into().unwrap()
        };

        // Mode 2 rendering falls back to standard 16x16 attributes (palette 0, bank 0 for both).
        assert_eq!(px(&s, 2 * 8, 0), NES_PAL_RGB[0x11]);
        assert_eq!(px(&s, 3 * 8, 0), NES_PAL_RGB[0x11]);

        // Switch to ExRAM Mode 1 ($5104 = $01): per-8x8 palette and 4 KiB CHR bank take effect.
        s.cpu_write(0x5104, 0x01);
        assert_eq!(px(&s, 2 * 8, 0), NES_PAL_RGB[0x16], "tile (2,0) pal 1 bank 0 color 1");
        assert_eq!(px(&s, 3 * 8, 0), NES_PAL_RGB[0x37], "tile (3,0) pal 2 bank 1 color 2");

        // Mode 1 is not CPU-readable (open bus high address byte).
        assert_eq!(s.cpu_read(0x5C02), 0x5C);

        // Mode 1 writes during forced blanking or VBlank write $00 (hardware quirk).
        s.ppumask = 0x00;
        s.cpu_write(0x5C02, 0xC0);
        s.cpu_write(0x5104, 0x02);
        assert_eq!(s.cpu_read(0x5C02), 0x00, "Mode 1 write during blanking must zero the byte");

        // Mode 3 is read-only: reads succeed, writes are ignored.
        s.cpu_write(0x5C02, 0x40);
        s.cpu_write(0x5104, 0x03);
        s.cpu_write(0x5C02, 0xFF);
        assert_eq!(s.cpu_read(0x5C02), 0x40, "Mode 3 must block CPU writes");
    }
}

/// High byte of a wrapping LCG. Seed zero is a valid nonconstant stream.
pub(crate) fn power_fill(seed: &mut u64, bytes: &mut [u8]) {
    for byte in bytes {
        *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        *byte = (*seed >> 56) as u8;
    }
}
