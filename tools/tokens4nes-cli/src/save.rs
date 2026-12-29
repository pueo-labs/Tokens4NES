//! Battery save gallery: the slot format written by `src/save/gallery.inc`, and the
//! `save export`, `save import` and `save check` verbs. Format: docs/save-format.md.
//!
//! A `.sav` is the cartridge's whole 32 KiB PRG-RAM, as emulators, flash carts and
//! cartridge dumpers store it. Each cartridge keeps its gallery at a fixed place
//! ([`GALLERIES`]); slot semantics here mirror the 6502 code exactly, so a slot the
//! host calls valid is one the cartridge will load.

use crate::nes_emu::NES_PAL_RGB;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde_json::{json, Value};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const SAV_BYTES: usize = 32 * 1024;
pub const COMMIT: u8 = 0xA5;
pub const VERSION: u8 = 1;
pub const HEADER: usize = 11;
pub const KIND_PICTURE: u8 = 1;
pub const KIND_SONG: u8 = 2;
pub const KIND_STORY: u8 = 3;
pub const KIND_CARD: u8 = 4;
pub const KIND_FACT: u8 = 5;

/// Where one cartridge keeps its gallery inside the 32 KiB image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gallery {
    pub cart: u8,
    pub name: &'static str,
    pub kind: u8,
    /// 8 KiB PRG-RAM bank (0..3).
    pub bank: usize,
    pub slots: usize,
    pub stride: usize,
    pub max_len: usize,
}

impl Gallery {
    pub fn offset(&self, slot: usize) -> usize {
        self.bank * 8192 + slot * self.stride
    }
}

/// Imagine pictures: PRG-RAM bank 1, unused by the decoder (`examples/imagine/gallery.inc`).
pub const IMAGINE: Gallery =
    Gallery { cart: 1, name: "imagine", kind: KIND_PICTURE, bank: 1, slots: 24, stride: 336, max_len: PICTURE_BASE + 24 };
/// Pulse Deck songs: PRG-RAM bank 3, KV positions 60-83 that the cartridge never reaches.
pub const PULSE_DECK: Gallery =
    Gallery { cart: 2, name: "pulse_deck", kind: KIND_SONG, bank: 3, slots: 64, stride: 128, max_len: SONG_BYTES };
/// Idea Forge cards: PRG-RAM bank 3 $6000-$6FFF, KV positions 60-83 that the
/// cartridge never reaches (`examples/idea_forge/screens.inc`).
pub const IDEA_FORGE: Gallery =
    Gallery { cart: 3, name: "idea_forge", kind: KIND_CARD, bank: 3, slots: 64, stride: 64, max_len: CARD_MAX };
/// Typed fact ledger: PRG-RAM bank 3 $6000-$6FFF (`src/save/ledger.inc`, kind 5).
pub const FACT_LEDGER: Gallery =
    Gallery { cart: 4, name: "fact_ledger", kind: KIND_FACT, bank: 3, slots: 64, stride: 64, max_len: FACT_MAX };
pub const GALLERIES: [Gallery; 4] = [IMAGINE, PULSE_DECK, IDEA_FORGE, FACT_LEDGER];

/// Typed fact ledger payload cap: 6-byte header + up to 26-byte value (`src/save/ledger.inc`).
pub const FACT_MAX: usize = 6 + 26;

/// Card payload: seed (2, little-endian), the 12-byte card record, typed length,
/// typed text (0-16 bytes). See docs/save-format.md.
pub const CARD_MAX: usize = 2 + 12 + 1 + 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedCard {
    pub seed: u16,
    pub card: [u8; 12],
    pub words: String,
}

impl SavedCard {
    pub fn decode(p: &[u8]) -> Result<Self, String> {
        if p.len() < 15 || p.len() != 15 + usize::from(p[14]) || p[14] > 16 {
            return Err("card payload length does not match its text".into());
        }
        let words = String::from_utf8(p[15..].to_vec()).map_err(|_| "card text is not ASCII".to_string())?;
        Ok(SavedCard { seed: u16::from_le_bytes([p[0], p[1]]), card: p[2..14].try_into().unwrap(), words })
    }
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        if self.words.len() > 16 || !self.words.bytes().all(|b| b == b' ' || b.is_ascii_uppercase()) {
            return Err("card words: up to 16 capital letters and spaces".into());
        }
        let mut p = self.seed.to_le_bytes().to_vec();
        p.extend(self.card);
        p.push(self.words.len() as u8);
        p.extend(self.words.bytes());
        Ok(p)
    }
}

pub fn gallery_named(name: &str) -> Option<Gallery> {
    let key = name.replace('-', "_");
    GALLERIES.iter().copied().find(|g| g.name == key)
}

/// CRC-16/CCITT-FALSE: polynomial 0x1021, initial 0xFFFF, no reflection, no final XOR.
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0xFFFFu16;
    for &b in data {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slot {
    Empty,
    Valid { seq: u8, crc: u16, payload: Vec<u8> },
    Damaged(String),
}

/// Read one slot exactly as `sv_check` does.
pub fn read_slot(sav: &[u8], g: &Gallery, slot: usize) -> Slot {
    let o = g.offset(slot);
    let s = &sav[o..o + g.stride];
    if s[0] != COMMIT {
        return if s[1..3] == *b"T4" { Slot::Damaged("uncommitted write".into()) } else { Slot::Empty };
    }
    if s[1..6] != [b'T', b'4', VERSION, g.kind, g.cart] {
        return Slot::Damaged("wrong magic, version, kind or cartridge".into());
    }
    let len = usize::from(u16::from_le_bytes([s[7], s[8]]));
    if len > g.max_len {
        return Slot::Damaged(format!("length {len} above {}", g.max_len));
    }
    let mut covered = s[1..9].to_vec();
    covered.extend_from_slice(&s[HEADER..HEADER + len]);
    let crc = crc16(&covered);
    if crc != u16::from_le_bytes([s[9], s[10]]) {
        return Slot::Damaged("CRC mismatch".into());
    }
    Slot::Valid { seq: s[6], crc, payload: s[HEADER..HEADER + len].to_vec() }
}

/// Write one committed slot with a fresh CRC, in the cartridge's byte order.
pub fn write_slot(sav: &mut [u8], g: &Gallery, slot: usize, seq: u8, payload: &[u8]) -> Result<u16, String> {
    if slot >= g.slots || payload.len() > g.max_len || sav.len() != SAV_BYTES {
        return Err(format!("slot {slot} or payload length {} does not fit {}", payload.len(), g.name));
    }
    let o = g.offset(slot);
    let len = (payload.len() as u16).to_le_bytes();
    let mut covered = vec![b'T', b'4', VERSION, g.kind, g.cart, seq, len[0], len[1]];
    covered.extend_from_slice(payload);
    let crc = crc16(&covered);
    sav[o] = 0;
    sav[o + 1..o + 9].copy_from_slice(&covered[..8]);
    sav[o + 9..o + 11].copy_from_slice(&crc.to_le_bytes());
    sav[o + HEADER..o + HEADER + payload.len()].copy_from_slice(payload);
    sav[o] = COMMIT;
    Ok(crc)
}

/// Newest valid slot by serial-number order, as `sv_scan` picks it.
pub fn newest(sav: &[u8], g: &Gallery) -> Option<(usize, u8)> {
    let mut best: Option<(usize, u8)> = None;
    for slot in 0..g.slots {
        if let Slot::Valid { seq, .. } = read_slot(sav, g, slot) {
            match best {
                Some((_, b)) if !(1..128).contains(&seq.wrapping_sub(b)) => {}
                _ => best = Some((slot, seq)),
            }
        }
    }
    best
}

// ---------------------------------------------------------------------------
// Payloads
// ---------------------------------------------------------------------------

/// Bytes before the Imagine caption: geometry, palette, attributes, seed, length, pixels.
pub const PICTURE_BASE: usize = 3 + 16 + 16 + 1 + 1 + 256;
pub const PICTURE_SIDE: usize = 32;
pub const PICTURE_SCALE: usize = 4;
/// Native picture size in screen pixels.
pub const PICTURE_PX: usize = PICTURE_SIDE * PICTURE_SCALE;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// Background palette bytes as written to $3F00-$3F0F.
    pub palette: [u8; 16],
    /// Attribute bytes for the 4x4 grid of 32x32 blocks that covers the picture.
    pub attributes: [u8; 16],
    pub seed: u8,
    pub caption: String,
    /// 1,024 two-bit values, row-major.
    pub pixels: Vec<u8>,
}

impl Picture {
    pub fn decode(p: &[u8]) -> Result<Self, String> {
        if p.len() < PICTURE_BASE || p[..3] != [32, 32, 4] {
            return Err("not a 32x32 picture at scale 4".into());
        }
        let len = usize::from(p[36]);
        if len > 24 || p.len() != PICTURE_BASE + len || p[35] > 3 {
            return Err("caption length or seed out of range".into());
        }
        let caption = &p[PICTURE_BASE..];
        if !caption.iter().all(|c| c.is_ascii_graphic() || *c == b' ') {
            return Err("caption is not printable ASCII".into());
        }
        let pixels = p[37..PICTURE_BASE].iter().flat_map(|b| [b >> 6, (b >> 4) & 3, (b >> 2) & 3, b & 3]).collect();
        Ok(Self {
            palette: p[3..19].try_into().unwrap(),
            attributes: p[19..35].try_into().unwrap(),
            seed: p[35],
            caption: String::from_utf8_lossy(caption).into_owned(),
            pixels,
        })
    }

    pub fn encode(&self) -> Result<Vec<u8>, String> {
        if self.pixels.len() != 1024 || self.pixels.iter().any(|&v| v > 3) || self.seed > 3 {
            return Err("picture needs 1,024 two-bit pixels and a seed below 4".into());
        }
        if self.caption.len() > 24 || !self.caption.bytes().all(|c| c.is_ascii_graphic() || c == b' ') {
            return Err("caption must be up to 24 printable ASCII characters".into());
        }
        if self.palette.iter().any(|&c| c > 0x3F) {
            return Err("palette entries are six-bit NES colors".into());
        }
        let mut p = vec![32, 32, 4];
        p.extend_from_slice(&self.palette);
        p.extend_from_slice(&self.attributes);
        p.push(self.seed);
        p.push(self.caption.len() as u8);
        p.extend(self.pixels.chunks(4).map(|q| q[0] << 6 | q[1] << 4 | q[2] << 2 | q[3]));
        p.extend_from_slice(self.caption.as_bytes());
        Ok(p)
    }

    /// Background palette (0..3) of the 16x16 screen block holding picture pixel (x, y).
    pub fn block_palette(&self, x: usize, y: usize) -> usize {
        let a = self.attributes[(y / 32) * 4 + x / 32];
        usize::from((a >> (((y % 32) / 16) * 4 + ((x % 32) / 16) * 2)) & 3)
    }

    /// NES color of picture pixel (x, y). Pixel value 0 shows the backdrop, $3F00.
    pub fn color(&self, x: usize, y: usize) -> u8 {
        let v = usize::from(self.pixels[(y / PICTURE_SCALE) * PICTURE_SIDE + x / PICTURE_SCALE]);
        if v == 0 { self.palette[0] } else { self.palette[self.block_palette(x, y) * 4 + v] }
    }

    /// Native 128x128 RGB, drawn with the emulator's NES palette.
    pub fn rgb(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(PICTURE_PX * PICTURE_PX * 3);
        for y in 0..PICTURE_PX {
            for x in 0..PICTURE_PX {
                out.extend_from_slice(&NES_PAL_RGB[usize::from(self.color(x, y) & 0x3F)]);
            }
        }
        out
    }

    /// Rebuild the pixels from a native RGB image, given this picture's colors.
    pub fn set_pixels_from_rgb(&mut self, rgb: &[u8]) -> Result<(), String> {
        if rgb.len() != PICTURE_PX * PICTURE_PX * 3 {
            return Err(format!("picture PNG must be {PICTURE_PX}x{PICTURE_PX}"));
        }
        let at = |x: usize, y: usize| &rgb[(y * PICTURE_PX + x) * 3..(y * PICTURE_PX + x) * 3 + 3];
        let mut pixels = vec![0u8; 1024];
        for ly in 0..PICTURE_SIDE {
            for lx in 0..PICTURE_SIDE {
                let (x, y) = (lx * PICTURE_SCALE, ly * PICTURE_SCALE);
                let c = at(x, y);
                for dy in 0..PICTURE_SCALE {
                    for dx in 0..PICTURE_SCALE {
                        if at(x + dx, y + dy) != c {
                            return Err(format!("picture pixel {lx},{ly} is not one solid 4x4 block"));
                        }
                    }
                }
                let p = self.block_palette(x, y);
                let v = (0..4u8)
                    .find(|&v| {
                        let nes = if v == 0 { self.palette[0] } else { self.palette[p * 4 + usize::from(v)] };
                        NES_PAL_RGB[usize::from(nes & 0x3F)] == c
                    })
                    .ok_or_else(|| format!("picture pixel {lx},{ly} uses a color outside its 16x16 palette"))?;
                pixels[ly * PICTURE_SIDE + lx] = v;
            }
        }
        self.pixels = pixels;
        Ok(())
    }
}

/// Pulse Deck lanes: lead, harmony, bass, drums (16 steps each) and four chord roots.
pub const SONG_LANES: usize = 68;
pub const SONG_BYTES: usize = 2 + SONG_LANES;
pub const GENRES: [&str; 4] = ["HOUSE", "TRANCE", "CHILL", "TECHNO"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Song {
    pub genre: u8,
    /// Frames per sixteenth-note step (5..12).
    pub tempo: u8,
    pub lanes: [u8; SONG_LANES],
}

impl Song {
    pub fn decode(p: &[u8]) -> Result<Self, String> {
        if p.len() != SONG_BYTES || p[0] > 3 || !(5..=12).contains(&p[1]) {
            return Err("song needs 70 bytes, genre 0..3 and 5..12 frames per step".into());
        }
        Ok(Self { genre: p[0], tempo: p[1], lanes: p[2..].try_into().unwrap() })
    }
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        let mut p = vec![self.genre, self.tempo];
        p.extend_from_slice(&self.lanes);
        Self::decode(&p).map(|_| p)
    }
    /// Frames in one pass through the four-bar loop.
    pub fn loop_frames(&self) -> u32 {
        64 * u32::from(self.tempo)
    }
    pub fn to_json(&self) -> Value {
        let lane = |i: usize, n: usize| self.lanes[i..i + n].to_vec();
        json!({"genre": self.genre, "genre_name": GENRES[usize::from(self.genre)], "frames_per_step": self.tempo,
            "lead": lane(0, 16), "harmony": lane(16, 16), "bass": lane(32, 16), "drums": lane(48, 16), "chords": lane(64, 4)})
    }
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let byte = |k: &str| v[k].as_u64().filter(|&n| n < 256).map(|n| n as u8).ok_or(format!("song field {k}"));
        let list = |k: &str, n: usize| -> Result<Vec<u8>, String> {
            let a = v[k].as_array().filter(|a| a.len() == n).ok_or(format!("song lane {k} needs {n} values"))?;
            a.iter().map(|x| x.as_u64().filter(|&n| n < 256).map(|n| n as u8).ok_or(format!("song lane {k}"))).collect()
        };
        let mut lanes = Vec::new();
        for (k, n) in [("lead", 16), ("harmony", 16), ("bass", 16), ("drums", 16), ("chords", 4)] {
            lanes.extend(list(k, n)?);
        }
        let mut p = vec![byte("genre")?, byte("frames_per_step")?];
        p.extend(lanes);
        Self::decode(&p)
    }
}

/// Story payload: token count, then 9-bit token IDs packed least significant bit first.
pub fn pack_story(ids: &[u16]) -> Result<Vec<u8>, String> {
    if ids.len() > 255 || ids.iter().any(|&t| t >= 512) {
        return Err("a story holds up to 255 token IDs below 512".into());
    }
    let mut out = vec![ids.len() as u8];
    out.resize(1 + (ids.len() * 9).div_ceil(8), 0);
    for (i, &t) in ids.iter().enumerate() {
        for b in 0..9 {
            if t >> b & 1 != 0 {
                let bit = i * 9 + b;
                out[1 + bit / 8] |= 1 << (bit % 8);
            }
        }
    }
    Ok(out)
}

pub fn unpack_story(p: &[u8]) -> Result<Vec<u16>, String> {
    let n = usize::from(*p.first().ok_or("empty story")?);
    if p.len() != 1 + (n * 9).div_ceil(8) {
        return Err("story length does not match its token count".into());
    }
    Ok((0..n)
        .map(|i| (0..9).fold(0u16, |t, b| t | u16::from(p[1 + (i * 9 + b) / 8] >> ((i * 9 + b) % 8) & 1) << b))
        .collect())
}

// ---------------------------------------------------------------------------
// PNG (8-bit RGB, written and read without new dependencies)
// ---------------------------------------------------------------------------

pub fn png_encode(w: usize, h: usize, rgb: &[u8]) -> Result<Vec<u8>, String> {
    if rgb.len() != w * h * 3 {
        return Err("RGB buffer does not match the image size".into());
    }
    let mut raw = Vec::with_capacity(h * (1 + 3 * w));
    for row in rgb.chunks(3 * w) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut z = ZlibEncoder::new(Vec::new(), Compression::best());
    z.write_all(&raw).map_err(|e| e.to_string())?;
    let idat = z.finish().map_err(|e| e.to_string())?;
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |tag: &[u8; 4], body: &[u8]| {
        png.extend_from_slice(&(body.len() as u32).to_be_bytes());
        let mut c = tag.to_vec();
        c.extend_from_slice(body);
        png.extend_from_slice(&c);
        png.extend_from_slice(&crate::nes_emu::crc32_ieee(&c).to_be_bytes());
    };
    let mut ihdr = (w as u32).to_be_bytes().to_vec();
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &idat);
    chunk(b"IEND", &[]);
    Ok(png)
}

/// Decode a non-interlaced 8-bit RGB or RGBA PNG to RGB (alpha dropped).
pub fn png_decode(png: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
    if png.len() < 8 || &png[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("not a PNG".into());
    }
    let (mut pos, mut w, mut h, mut channels, mut idat) = (8, 0, 0, 0, Vec::new());
    let mut ended = false;
    while png.len() - pos >= 12 {
        let len = u32::from_be_bytes(png[pos..pos + 4].try_into().unwrap()) as usize;
        let tag = &png[pos + 4..pos + 8];
        if len > png.len() - pos - 12 {
            return Err("truncated PNG chunk".into());
        }
        let end = pos + 8 + len;
        let body = &png[pos + 8..end];
        if crate::nes_emu::crc32_ieee(&png[pos + 4..end]).to_be_bytes() != png[end..end + 4] {
            return Err("PNG chunk checksum mismatch".into());
        }
        if pos == 8 && tag != b"IHDR" {
            return Err("PNG must start with IHDR".into());
        }
        match tag {
            b"IHDR" => {
                if pos != 8 { return Err("duplicate PNG header".into()); }
                if body.len() != 13 || body[8] != 8 || body[10] != 0 || body[11] != 0 || body[12] != 0 {
                    return Err("only non-interlaced 8-bit PNGs are supported".into());
                }
                w = u32::from_be_bytes(body[0..4].try_into().unwrap()) as usize;
                h = u32::from_be_bytes(body[4..8].try_into().unwrap()) as usize;
                channels = match body[9] {
                    2 => 3,
                    6 => 4,
                    _ => return Err("only RGB and RGBA PNGs are supported".into()),
                };
                if w == 0 || h == 0 || w > 4096 || h > 4096 {
                    return Err("PNG size out of range".into());
                }
            }
            b"IDAT" => idat.extend_from_slice(body),
            b"IEND" => {
                if len != 0 || end + 4 != png.len() {
                    return Err("invalid PNG end or trailing data".into());
                }
                ended = true;
                break;
            }
            b"PLTE" => (),
            _ if tag[0].is_ascii_uppercase() => return Err("unsupported critical PNG chunk".into()),
            _ => {}
        }
        pos += 12 + len;
    }
    if !ended {
        return Err("PNG has no IEND".into());
    }
    let stride = w * channels;
    let mut raw = Vec::new();
    ZlibDecoder::new(&idat[..]).take((h * (stride + 1)) as u64 + 1).read_to_end(&mut raw).map_err(|e| e.to_string())?;
    if raw.len() != h * (stride + 1) {
        return Err("PNG image data has the wrong length".into());
    }
    let mut img = vec![0u8; h * stride];
    for y in 0..h {
        let filter = raw[y * (stride + 1)];
        for x in 0..stride {
            let v = raw[y * (stride + 1) + 1 + x];
            let a = if x >= channels { img[y * stride + x - channels] } else { 0 };
            let b = if y > 0 { img[(y - 1) * stride + x] } else { 0 };
            let c = if x >= channels && y > 0 { img[(y - 1) * stride + x - channels] } else { 0 };
            img[y * stride + x] = v.wrapping_add(match filter {
                0 => 0,
                1 => a,
                2 => b,
                3 => ((u16::from(a) + u16::from(b)) / 2) as u8,
                4 => {
                    let p = i16::from(a) + i16::from(b) - i16::from(c);
                    let (pa, pb, pc) = ((p - i16::from(a)).abs(), (p - i16::from(b)).abs(), (p - i16::from(c)).abs());
                    if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
                }
                f => return Err(format!("unknown PNG filter {f}")),
            });
        }
    }
    let rgb = img.chunks(channels).flat_map(|p| [p[0], p[1], p[2]]).collect();
    Ok((w, h, rgb))
}

pub fn upscale(w: usize, h: usize, rgb: &[u8], k: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(w * h * k * k * 3);
    for y in 0..h * k {
        for x in 0..w * k {
            let i = ((y / k) * w + x / k) * 3;
            out.extend_from_slice(&rgb[i..i + 3]);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Export and import
// ---------------------------------------------------------------------------

pub struct ExportOptions {
    pub cart: Option<Gallery>,
    pub rom: Option<PathBuf>,
    pub tokenizer: Option<PathBuf>,
    /// Loop passes rendered to each song's WAV.
    pub loops: u32,
}

fn slot_name(slot: usize) -> String {
    format!("slot-{:02}", slot + 1)
}

fn write_file(dir: &Path, name: &str, bytes: &[u8]) -> Result<String, String> {
    fs::write(dir.join(name), bytes).map_err(|e| format!("write {name}: {e}"))?;
    Ok(name.to_string())
}

/// Galleries holding at least one valid slot, or the one asked for.
fn galleries_in(sav: &[u8], forced: Option<Gallery>) -> Result<Vec<Gallery>, String> {
    if let Some(g) = forced {
        return Ok(vec![g]);
    }
    let found: Vec<_> = GALLERIES
        .iter()
        .copied()
        .filter(|g| (0..g.slots).any(|s| matches!(read_slot(sav, g, s), Slot::Valid { .. })))
        .collect();
    if found.is_empty() {
        return Err("no valid gallery slot found; pass --cart imagine, --cart pulse-deck, --cart idea-forge or --cart fact-ledger to list damaged slots".into());
    }
    Ok(found)
}

/// Write every non-empty slot as ordinary files plus manifest.json. Returns the manifest.
pub fn export(sav: &[u8], out: &Path, opts: &ExportOptions) -> Result<Value, String> {
    if sav.len() != SAV_BYTES {
        return Err(format!("a .sav holds {SAV_BYTES} bytes, this one {}", sav.len()));
    }
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let rom = opts.rom.as_ref().map(|p| fs::read(p).map_err(|e| format!("{}: {e}", p.display()))).transpose()?;
    let tokenizer = opts.tokenizer.as_ref().map(|p| crate::ref_model::Tokenizer::load(p)).transpose()?;
    let mut slots = Vec::new();
    let mut carts = Vec::new();
    for g in galleries_in(sav, opts.cart)? {
        carts.push(g.name);
        for slot in 0..g.slots {
            let base = json!({"cart": g.name, "slot": slot + 1, "bank": g.bank, "offset": g.offset(slot)});
            let mut entry = base.as_object().unwrap().clone();
            match read_slot(sav, &g, slot) {
                Slot::Empty => continue,
                Slot::Damaged(why) => {
                    entry.insert("status".into(), json!("damaged"));
                    entry.insert("reason".into(), json!(why));
                }
                Slot::Valid { seq, crc, payload } => {
                    entry.insert("status".into(), json!("valid"));
                    entry.insert("kind".into(), json!(["", "picture", "song", "story", "card", "fact"][usize::from(g.kind)]));
                    entry.insert("seq".into(), json!(seq));
                    entry.insert("length".into(), json!(payload.len()));
                    entry.insert("crc16".into(), json!(format!("{crc:04X}")));
                    let stem = slot_name(slot);
                    match g.kind {
                        KIND_PICTURE => {
                            let pic = Picture::decode(&payload)?;
                            let rgb = pic.rgb();
                            let native = write_file(out, &format!("{stem}.png"), &png_encode(PICTURE_PX, PICTURE_PX, &rgb)?)?;
                            let big = upscale(PICTURE_PX, PICTURE_PX, &rgb, 4);
                            let large = write_file(out, &format!("{stem}-4x.png"), &png_encode(PICTURE_PX * 4, PICTURE_PX * 4, &big)?)?;
                            entry.insert("png".into(), json!(native));
                            entry.insert("png_4x".into(), json!(large));
                            entry.insert("caption".into(), json!(pic.caption));
                            entry.insert("seed".into(), json!(pic.seed));
                            entry.insert("palette".into(), json!(pic.palette));
                            entry.insert("attributes".into(), json!(pic.attributes));
                        }
                        KIND_SONG => {
                            let song = Song::decode(&payload)?;
                            entry.insert("song".into(), song.to_json());
                            if let Some(rom) = &rom {
                                let run = crate::nes_emu::gallery::song_playback(rom, sav, slot, opts.loops)?;
                                let wav = run.wav()?;
                                entry.insert("wav".into(), json!(write_file(out, &format!("{stem}.wav"), &wav)?));
                                entry.insert("wav_sha256".into(), json!(crate::nes2::sha256_hex(&wav)));
                                entry.insert("apu_stream_sha256".into(), json!(run.stream_digest()));
                                entry.insert("apu_writes".into(), json!(run.frames.len()));
                                entry.insert("frames".into(), json!(run.frame_count));
                            } else {
                                entry.insert("wav".into(), Value::Null);
                                entry.insert("wav_note".into(), json!("pass --rom with the Pulse Deck ROM to render WAV"));
                            }
                        }
                        KIND_STORY => {
                            let ids = unpack_story(&payload)?;
                            entry.insert("tokens".into(), json!(ids));
                            if let Some(t) = &tokenizer {
                                let text = t.decode_ids(&ids.iter().map(|&i| usize::from(i)).collect::<Vec<_>>());
                                entry.insert("text".into(), json!(write_file(out, &format!("{stem}.txt"), text.as_bytes())?));
                            }
                        }
                        KIND_CARD => {
                            let c = SavedCard::decode(&payload)?;
                            entry.insert("seed".into(), json!(format!("{:04X}", c.seed)));
                            entry.insert("words".into(), json!(c.words));
                            entry.insert("card".into(), json!(c.card));
                            if let Some(t) = &tokenizer {
                                let lex = crate::idea_forge::Lexicon::new(t)?;
                                let card = crate::idea_forge::Card::from_bytes(&c.card);
                                let header = format!("SAVED CARD    SLOT {:02}", slot + 1);
                                let rows = crate::idea_forge::card_rows(&lex, &card, &header, c.seed, &c.words);
                                let text: String = rows.values().map(|r| format!("{}\n", r.trim_end())).collect();
                                entry.insert("text".into(), json!(write_file(out, &format!("{stem}.txt"), text.as_bytes())?));
                            }
                        }
                        KIND_FACT => {
                            let fact = crate::fact_ledger::FactRecord::decode(&payload)
                                .map_err(|e| format!("fact slot {}: {e}", slot + 1))?;
                            entry.insert("fact".into(), fact.to_json());
                            let summary = format!("{}\n", fact.format_line());
                            entry.insert("text".into(), json!(write_file(out, &format!("{stem}.txt"), summary.as_bytes())?));
                        }
                        k => return Err(format!("unknown payload kind {k}")),
                    }
                }
            }
            slots.push(Value::Object(entry));
        }
    }
    let manifest = json!({
        "schema": 1,
        "format_version": VERSION,
        "sav_sha256": crate::nes2::sha256_hex(sav),
        "carts": carts,
        "source_rom": opts.rom.as_ref().zip(rom.as_ref()).map(|(p, r)| json!({"file": p.file_name().map(|n| n.to_string_lossy().into_owned()), "sha256": crate::nes2::sha256_hex(r)})),
        "slots": slots,
    });
    let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())? + "\n";
    write_file(out, "manifest.json", text.as_bytes())?;
    Ok(manifest)
}

/// Build a .sav from an export directory. Valid slots are rebuilt from their files
/// with fresh CRCs; every other byte comes from `base` (or zero).
pub fn import(dir: &Path, base: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let text = fs::read_to_string(dir.join("manifest.json")).map_err(|e| format!("manifest.json: {e}"))?;
    let manifest: Value = serde_json::from_str(&text).map_err(|e| format!("manifest.json: {e}"))?;
    let mut sav = base.map(<[u8]>::to_vec).unwrap_or_else(|| vec![0; SAV_BYTES]);
    if sav.len() != SAV_BYTES {
        return Err("base .sav must hold 32 KiB".into());
    }
    for s in manifest["slots"].as_array().ok_or("manifest has no slots")? {
        if s["status"] != "valid" {
            continue;
        }
        let g = gallery_named(s["cart"].as_str().unwrap_or("")).ok_or("unknown cartridge in manifest")?;
        let slot = s["slot"].as_u64().filter(|&n| n >= 1 && n as usize <= g.slots).ok_or("bad slot number")? as usize - 1;
        let seq = s["seq"].as_u64().filter(|&n| n < 256).ok_or("bad sequence number")? as u8;
        let payload = match g.kind {
            KIND_PICTURE => {
                let bytes = |k: &str| -> Result<[u8; 16], String> {
                    let a = s[k].as_array().filter(|a| a.len() == 16).ok_or(format!("{k} needs 16 values"))?;
                    let v: Result<Vec<u8>, String> =
                        a.iter().map(|x| x.as_u64().filter(|&n| n < 256).map(|n| n as u8).ok_or(format!("{k} value"))).collect();
                    Ok(v?.try_into().unwrap())
                };
                let mut pic = Picture {
                    palette: bytes("palette")?,
                    attributes: bytes("attributes")?,
                    seed: s["seed"].as_u64().filter(|&n| n < 4).ok_or("bad seed")? as u8,
                    caption: s["caption"].as_str().ok_or("missing caption")?.to_string(),
                    pixels: Vec::new(),
                };
                let png = fs::read(dir.join(s["png"].as_str().ok_or("missing png")?)).map_err(|e| e.to_string())?;
                let (w, h, rgb) = png_decode(&png)?;
                if (w, h) != (PICTURE_PX, PICTURE_PX) {
                    return Err(format!("{} must be {PICTURE_PX}x{PICTURE_PX}", s["png"]));
                }
                pic.set_pixels_from_rgb(&rgb)?;
                pic.encode()?
            }
            KIND_SONG => Song::from_json(&s["song"])?.encode()?,
            KIND_CARD => {
                let card: Vec<u8> = s["card"].as_array().filter(|a| a.len() == 12).ok_or("card needs 12 values")?
                    .iter().map(|x| x.as_u64().filter(|&n| n < 256).map(|n| n as u8).ok_or("card value")).collect::<Result<_, _>>()?;
                let seed = u16::from_str_radix(s["seed"].as_str().ok_or("missing seed")?, 16).map_err(|_| "bad seed")?;
                let words = s["words"].as_str().unwrap_or("").to_string();
                SavedCard { seed, card: card.try_into().unwrap(), words }.encode()?
            }
            KIND_FACT => crate::fact_ledger::FactRecord::from_json(&s["fact"])
                .and_then(|f| f.encode().map_err(|e| e.to_string()))?,
            _ => {
                let ids = s["tokens"].as_array().ok_or("missing tokens")?;
                pack_story(&ids.iter().map(|t| t.as_u64().unwrap_or(512) as u16).collect::<Vec<_>>())?
            }
        };
        write_slot(&mut sav, &g, slot, seq, &payload)?;
    }
    Ok(sav)
}

fn read_sav(path: &str) -> Result<Vec<u8>, String> {
    let bytes = fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    if bytes.len() != SAV_BYTES {
        return Err(format!("{path}: a .sav holds {SAV_BYTES} bytes, not {}", bytes.len()));
    }
    Ok(bytes)
}

pub fn cmd(args: &[String]) -> Result<(), String> {
    let usage = "usage:\n  tokens4nes-cli save export <file.sav> <out-dir> [--rom <rom.nes>] [--cart imagine|pulse-deck|idea-forge|fact-ledger] [--tokenizer tok512.bin] [--loops N]\n  tokens4nes-cli save import <export-dir> <out.sav> [--base <file.sav>]\n  tokens4nes-cli save check imagine|pulse-deck [--shots <dir>]";
    let mut pos = Vec::new();
    let (mut rom, mut cart, mut tokenizer, mut base, mut loops, mut shots) = (None, None, None, None, 2u32, None::<PathBuf>);
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().ok_or(format!("{a} needs a value\n{usage}"));
        match a.as_str() {
            "--rom" => rom = Some(PathBuf::from(value()?)),
            "--cart" => cart = Some(gallery_named(&value()?).ok_or(format!("unknown --cart\n{usage}"))?),
            "--tokenizer" => tokenizer = Some(PathBuf::from(value()?)),
            "--base" => base = Some(value()?),
            "--shots" => shots = Some(PathBuf::from(value()?)),
            "--loops" => loops = value()?.parse().ok().filter(|n| (1..=8).contains(n)).ok_or("--loops takes 1..8")?,
            f if f.starts_with("--") => return Err(format!("unknown flag {f}\n{usage}")),
            p => pos.push(p.to_string()),
        }
    }
    match (args.first().map(String::as_str), pos.as_slice()) {
        (Some("export"), [sav, out]) => {
            let m = export(&read_sav(sav)?, Path::new(out), &ExportOptions { cart, rom, tokenizer, loops })?;
            for s in m["slots"].as_array().unwrap() {
                println!("{} slot {:02}: {} {}", s["cart"].as_str().unwrap(), s["slot"], s["status"].as_str().unwrap(),
                    s.get("kind").and_then(Value::as_str).unwrap_or(""));
            }
            println!("wrote {}", Path::new(out).join("manifest.json").display());
            Ok(())
        }
        (Some("import"), [dir, out]) => {
            let base = base.map(|b| read_sav(&b)).transpose()?;
            let sav = import(Path::new(dir), base.as_deref())?;
            fs::write(out, &sav).map_err(|e| format!("{out}: {e}"))?;
            println!("wrote {out} ({} bytes, SHA-256 {})", sav.len(), crate::nes2::sha256_hex(&sav));
            Ok(())
        }
        (Some("check"), [what]) => match what.as_str() {
            "imagine" => crate::nes_emu::gallery::check_imagine(Path::new("."), shots.as_deref()),
            "pulse-deck" | "pulse_deck" => crate::nes_emu::gallery::check_pulse_deck(Path::new("."), shots.as_deref()),
            _ => Err(usage.into()),
        },
        _ => Err(usage.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(seed: u8) -> Picture {
        Picture {
            palette: [0x0F, 0x06, 0x16, 0x36, 0x0F, 0x07, 0x17, 0x27, 0x0F, 0x09, 0x19, 0x29, 0x0F, 0x01, 0x11, 0x21],
            attributes: core::array::from_fn(|i| (i as u8).wrapping_mul(37)),
            seed,
            caption: "A GREEN FOX UNDER A MOON".into(),
            pixels: (0..1024).map(|i| ((i * 7 + i / 32) % 4) as u8).collect(),
        }
    }

    fn song() -> Song {
        Song { genre: 1, tempo: 6, lanes: core::array::from_fn(|i| if i % 5 == 0 { 0xFF } else { (i % 16) as u8 }) }
    }

    #[test]
    fn crc_matches_the_ccitt_false_check_value() {
        assert_eq!(crc16(b"123456789"), 0x29B1);
        // The 6502 byte-wise form: x = hi ^ b; x ^= x >> 4; crc = crc << 8 ^ x << 12 ^ x << 5 ^ x.
        let mut c = 0xFFFFu16;
        for &b in b"Tokens4NES save" {
            let mut x = (c >> 8) as u8 ^ b;
            x ^= x >> 4;
            let x = u16::from(x);
            c = (c << 8) ^ (x << 12) ^ (x << 5) ^ x;
        }
        assert_eq!(c, crc16(b"Tokens4NES save"));
    }

    #[test]
    fn slot_round_trip_and_damage_states() {
        let mut sav = vec![0u8; SAV_BYTES];
        let payload = song().encode().unwrap();
        assert_eq!(read_slot(&sav, &PULSE_DECK, 5), Slot::Empty);
        write_slot(&mut sav, &PULSE_DECK, 5, 9, &payload).unwrap();
        assert!(matches!(read_slot(&sav, &PULSE_DECK, 5), Slot::Valid { seq: 9, ref payload, .. } if Song::decode(payload).unwrap() == song()));
        let o = PULSE_DECK.offset(5);
        let mut flipped = sav.clone();
        flipped[o + HEADER + 3] ^= 0x10;
        assert_eq!(read_slot(&flipped, &PULSE_DECK, 5), Slot::Damaged("CRC mismatch".into()));
        let mut torn = sav.clone();
        torn[o] = 0;
        assert_eq!(read_slot(&torn, &PULSE_DECK, 5), Slot::Damaged("uncommitted write".into()));
        let mut foreign = sav.clone();
        foreign[o + 5] = IMAGINE.cart;
        assert!(matches!(read_slot(&foreign, &PULSE_DECK, 5), Slot::Damaged(_)));
        let mut long = sav.clone();
        long[o + 7] = 71;
        assert!(matches!(read_slot(&long, &PULSE_DECK, 5), Slot::Damaged(_)));
    }

    #[test]
    fn newest_uses_serial_number_order() {
        let mut sav = vec![0u8; SAV_BYTES];
        let p = song().encode().unwrap();
        for (slot, seq) in [(0, 250u8), (1, 251), (2, 255), (3, 1), (4, 2)] {
            write_slot(&mut sav, &PULSE_DECK, slot, seq, &p).unwrap();
        }
        assert_eq!(newest(&sav, &PULSE_DECK), Some((4, 2)));
        sav[PULSE_DECK.offset(4) + 20] ^= 1;
        assert_eq!(newest(&sav, &PULSE_DECK), Some((3, 1)));
    }

    #[test]
    fn picture_payload_and_png_round_trip() {
        let pic = picture(2);
        let bytes = pic.encode().unwrap();
        assert_eq!(bytes.len(), IMAGINE.max_len);
        assert_eq!(Picture::decode(&bytes).unwrap(), pic);
        let png = png_encode(PICTURE_PX, PICTURE_PX, &pic.rgb()).unwrap();
        let (w, h, rgb) = png_decode(&png).unwrap();
        assert_eq!((w, h), (128, 128));
        let mut back = Picture { pixels: Vec::new(), ..pic.clone() };
        back.set_pixels_from_rgb(&rgb).unwrap();
        assert_eq!(back, pic);
        let mut smudged = rgb.clone();
        smudged[3] ^= 0x40;
        assert!(back.set_pixels_from_rgb(&smudged).is_err());
    }

    #[test]
    fn png_requires_checked_chunks_and_an_exact_end() {
        let png = png_encode(1, 1, &[7, 8, 9]).unwrap();
        for index in [16, 29, 41, png.len() - 1] {
            let mut damaged = png.clone();
            damaged[index] ^= 1;
            assert!(png_decode(&damaged).is_err());
        }
        for end in 0..png.len() {
            assert!(png_decode(&png[..end]).is_err());
        }
        let mut duplicate = png.clone();
        duplicate.splice(33..33, png[8..33].iter().copied());
        assert!(png_decode(&duplicate).is_err());
        let mut extra = png;
        extra.push(0);
        assert!(png_decode(&extra).is_err());
    }

    #[test]
    fn png_decoder_reverses_every_filter() {
        // Rows filtered with Sub, Up, Average and Paeth must decode to the source.
        let (w, h) = (5usize, 4usize);
        let img: Vec<u8> = (0..w * h * 3).map(|i| (i * 29 % 251) as u8).collect();
        let mut raw = Vec::new();
        for y in 0..h {
            let f = (y % 4 + 1) as u8;
            raw.push(f);
            for x in 0..w * 3 {
                let a = if x >= 3 { img[y * w * 3 + x - 3] } else { 0 };
                let b = if y > 0 { img[(y - 1) * w * 3 + x] } else { 0 };
                let c = if x >= 3 && y > 0 { img[(y - 1) * w * 3 + x - 3] } else { 0 };
                let pred = match f {
                    1 => a,
                    2 => b,
                    3 => ((u16::from(a) + u16::from(b)) / 2) as u8,
                    _ => {
                        let p = i16::from(a) + i16::from(b) - i16::from(c);
                        let (pa, pb, pc) = ((p - i16::from(a)).abs(), (p - i16::from(b)).abs(), (p - i16::from(c)).abs());
                        if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
                    }
                };
                raw.push(img[y * w * 3 + x].wrapping_sub(pred));
            }
        }
        let mut png = png_encode(w, h, &img).unwrap();
        let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
        z.write_all(&raw).unwrap();
        let idat = z.finish().unwrap();
        let start = 8 + 25;
        let old_len = u32::from_be_bytes(png[start..start + 4].try_into().unwrap()) as usize;
        let mut c = b"IDAT".to_vec();
        c.extend_from_slice(&idat);
        let mut chunk = (idat.len() as u32).to_be_bytes().to_vec();
        chunk.extend_from_slice(&c);
        chunk.extend_from_slice(&crate::nes_emu::crc32_ieee(&c).to_be_bytes());
        png.splice(start..start + 12 + old_len, chunk);
        assert_eq!(png_decode(&png).unwrap(), (w, h, img));
    }

    #[test]
    fn story_packs_nine_bit_ids() {
        let ids: Vec<u16> = vec![1, 403, 511, 0, 256, 77, 300, 2];
        let p = pack_story(&ids).unwrap();
        assert_eq!(p.len(), 1 + 9);
        assert_eq!(unpack_story(&p).unwrap(), ids);
        let full: Vec<u16> = (0..84).map(|i| (i * 97 % 512) as u16).collect();
        assert_eq!(pack_story(&full).unwrap().len(), 96);
        assert!(pack_story(&[512]).is_err());
        assert!(unpack_story(&[3, 0]).is_err());
    }

    #[test]
    fn export_then_import_rebuilds_the_same_image() {
        let mut sav = vec![0u8; SAV_BYTES];
        write_slot(&mut sav, &IMAGINE, 0, 1, &picture(0).encode().unwrap()).unwrap();
        let mut short = picture(3);
        short.caption = "CAT".into();
        write_slot(&mut sav, &IMAGINE, 7, 2, &short.encode().unwrap()).unwrap();
        write_slot(&mut sav, &PULSE_DECK, 63, 200, &song().encode().unwrap()).unwrap();
        // A damaged slot is reported, kept from the base image, and not rebuilt.
        write_slot(&mut sav, &IMAGINE, 3, 9, &picture(1).encode().unwrap()).unwrap();
        sav[IMAGINE.offset(3) + 100] ^= 4;
        let dir = crate::run_directory::RunDirectory::create(&std::env::temp_dir()).unwrap();
        let opts = ExportOptions { cart: None, rom: None, tokenizer: None, loops: 1 };
        let m = export(&sav, &dir.0, &opts).unwrap();
        let slots = m["slots"].as_array().unwrap();
        assert_eq!(slots.len(), 4);
        assert_eq!(slots.iter().filter(|s| s["status"] == "damaged").count(), 1);
        let (w, h, _) = png_decode(&fs::read(dir.0.join("slot-08-4x.png")).unwrap()).unwrap();
        assert_eq!((w, h), (512, 512));
        assert_eq!(import(&dir.0, Some(&sav)).unwrap(), sav);
        let fresh = import(&dir.0, None).unwrap();
        for (g, slot) in [(IMAGINE, 0), (IMAGINE, 7), (PULSE_DECK, 63)] {
            assert_eq!(read_slot(&fresh, &g, slot), read_slot(&sav, &g, slot));
        }
        assert_eq!(read_slot(&fresh, &IMAGINE, 3), Slot::Empty);
    }
}
