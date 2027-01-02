//! Native NES scene composer, budget checker (#135), and opt-in MMC5 ExRAM
//! mode 1 profile (#145).
//!
//! Accepts a local indexed tile scene (`tokens4nes.scene.v1`), validates
//! attribute rules, 2bpp colors, tile slot limits and sprite budgets
//! separately, emits deduplicated 2bpp CHR patterns, nametable, attribute
//! bytes (plus 960-byte ExRAM extended attributes under `mmc5-exram-8x8`) and
//! ca65 `.inc` declarations, reconstructs native and 4x previews strictly from
//! the emitted bytes, and links and pixel-verifies real SXROM or MMC5 EWROM
//! cartridges (`render-parity`).
//!
//! Scope rule (#145): `sxrom-16x16` remains the unchanged `#77` baseline.
//! `mmc5-exram-8x8` is an explicit opt-in MMC5 EWROM profile (`$5104 = $01`)
//! that never claims SXROM parity for scenes with 16x16 conflicts.

use crate::nes2::{sha256_hex, verify_nes2_file};
use crate::nes_emu::{machine::Machine, NES_PAL_RGB, NTSC_VBLANK_BUDGET};
use crate::run_directory::RunDirectory;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const SCHEMA_V1: &str = "tokens4nes.scene.v1";
const MAX_SCENE_BYTES: u64 = 256 * 1024;
const SAMPLE_SCENE: &str = include_str!("../../../test/scene_composer/harbor_beacon.json");
const SAMPLE_EXRAM_SCENE: &str = include_str!("../../../test/scene_composer/harbor_beacon_exram.json");
const VIEWER_ROM_S: &str = include_str!("../../../examples/scene_composer/rom.s");
const VIEWER_INC: &str = include_str!("../../../examples/scene_composer/viewer.inc");
const VIEWER_MMC5_ROM_S: &str = include_str!("../../../examples/scene_composer/rom_mmc5.s");
const VIEWER_MMC5_INC: &str = include_str!("../../../examples/scene_composer/viewer_mmc5.inc");
const SXROM_CFG: &str = include_str!("../../../cfg/sxrom.cfg");
const MMC5_CFG: &str = include_str!("../../../cfg/mmc5.cfg");

const ZP_MMC5_EXRAM_OK: usize = 0x20;
const ZP_MMC5_DIRTY_APPLIED: usize = 0x23;
const ZP_MMC5_EXSCRATCH_OK: usize = 0x25;
const PAD_START: u8 = 0x10;
const PAD_SELECT: u8 = 0x20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
pub enum AttributeProfile {
    #[default]
    #[serde(rename = "sxrom-16x16")]
    Sxrom16x16,
    #[serde(rename = "mmc5-exram-8x8")]
    Mmc5Exram8x8,
}

impl AttributeProfile {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sxrom16x16 => "sxrom-16x16",
            Self::Mmc5Exram8x8 => "mmc5-exram-8x8",
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "sxrom-16x16" | "sxrom" | "16x16" => Ok(Self::Sxrom16x16),
            "mmc5-exram-8x8" | "mmc5" | "exram" | "8x8" => Ok(Self::Mmc5Exram8x8),
            other => Err(format!(
                "unknown scene-compose profile '{other}' (expected 'sxrom-16x16' or 'mmc5-exram-8x8')"
            )),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SceneSpec {
    pub schema: String,
    pub name: String,
    #[serde(default)]
    pub profile: Option<AttributeProfile>,
    pub width_tiles: u8,
    pub height_tiles: u8,
    #[serde(default)]
    pub reserved_font_tiles: u8,
    pub bg_palettes: [[u8; 4]; 4],
    #[serde(default)]
    pub sprite_budget: Option<SpriteBudget>,
    #[serde(default)]
    pub tiles: Vec<TilePlacement>,
    #[serde(default)]
    pub next_frame_tiles: Vec<TilePlacement>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SpriteBudget {
    pub max_sprites: u8,
    pub max_per_scanline: u8,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TilePlacement {
    pub x: u8,
    pub y: u8,
    pub palette: u8,
    pub pixels: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirtyTileUpdate {
    pub x: u8,
    pub y: u8,
    pub tile_id: u8,
    pub palette: u8,
    pub chr_bank: u8,
    pub exram_byte: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ConflictAnalysis {
    pub conflicting_16x16_blocks: usize,
    pub conflicting_tiles: usize,
    pub miscolored_pixels: usize,
}

#[derive(Debug, Clone)]
pub struct CompiledScene {
    pub name: String,
    pub profile: AttributeProfile,
    pub tile_base: u8,
    pub reserved_font_tiles: u8,
    pub unique_tiles: Vec<[u8; 16]>,
    pub bank0_tiles: usize,
    pub bank1_tiles: usize,
    pub nametable: [u8; 960],
    pub attributes: [u8; 64],
    pub exram: Option<[u8; 960]>,
    pub palettes: [u8; 16],
    pub second_frame_dirty_tiles: usize,
    pub dirty_updates: Vec<DirtyTileUpdate>,
    pub estimated_second_frame_cycles: u64,
    pub sprite_budget: Option<SpriteBudget>,
    pub conflict_analysis: ConflictAnalysis,
}

#[derive(Debug, Clone)]
pub struct Mmc5LinkReport {
    pub rom_sha256: String,
    pub idle_nmi_cycles: u64,
    pub max_nmi_cycles: u64,
    pub vblank_write_peak: u64,
    pub late_ppu_writes: u32,
    pub exram_ok: bool,
    pub exram_scratch_ok: bool,
    pub frame1_exact: bool,
    pub frame2_exact: bool,
    pub mode_toggle_exact: bool,
    pub mode2_diff_pixels: usize,
}

fn encode_2bpp(tile: &TilePlacement) -> Result<[u8; 16], String> {
    if tile.pixels.len() != 8 {
        return Err(format!(
            "tile ({}, {}): expected 8 pixel rows, found {} (fix: provide 8 strings of 8 chars '0'..'3')",
            tile.x,
            tile.y,
            tile.pixels.len()
        ));
    }
    let mut pixels = [0u8; 64];
    for (row_idx, row) in tile.pixels.iter().enumerate() {
        let bytes = row.as_bytes();
        if bytes.len() != 8 {
            return Err(format!(
                "tile ({}, {}) row {}: expected 8 pixels, found {} (fix: pad or trim row to 8 chars '0'..'3')",
                tile.x,
                tile.y,
                row_idx,
                bytes.len()
            ));
        }
        for (col_idx, &ch) in bytes.iter().enumerate() {
            pixels[row_idx * 8 + col_idx] = match ch {
                b'0' => 0u8,
                b'1' => 1u8,
                b'2' => 2u8,
                b'3' => 3u8,
                other => {
                    return Err(format!(
                        "tile ({}, {}) pixel ({}, {}): invalid 2bpp color '{}' (NES background tiles hold at most 4 palette entries '0'..'3'; fix: map pixel to '0', '1', '2' or '3')",
                        tile.x, tile.y, col_idx, row_idx, other as char
                    ));
                }
            };
        }
    }
    Ok(encode_pixels(&pixels))
}

/// The one encoder: 64 colour numbers from 0 to 3, row by row, to the 16
/// bytes the picture chip reads.
pub(crate) fn encode_pixels(pixels: &[u8; 64]) -> [u8; 16] {
    let mut out = [0u8; 16];
    for (at, &v) in pixels.iter().enumerate() {
        let (row, bit) = (at / 8, 7 - at % 8);
        out[row] |= (v & 1) << bit;
        out[row + 8] |= ((v >> 1) & 1) << bit;
    }
    out
}

fn count_opaque_pixels(pat: &[u8; 16]) -> usize {
    let mut count = 0usize;
    for row in 0..8usize {
        let nonzero = pat[row] | pat[row + 8];
        count += nonzero.count_ones() as usize;
    }
    count
}

fn validate_scene_header(spec: &SceneSpec) -> Result<[u8; 16], String> {
    if spec.schema != SCHEMA_V1 {
        return Err(format!(
            "unsupported scene schema '{}', expected '{SCHEMA_V1}'",
            spec.schema
        ));
    }
    if spec.width_tiles == 0 || spec.width_tiles > 32 || spec.height_tiles == 0 || spec.height_tiles > 30 {
        return Err(format!(
            "scene dimensions {}x{} out of NES nametable bounds (1..=32 by 1..=30)",
            spec.width_tiles, spec.height_tiles
        ));
    }
    if let Some(sb) = &spec.sprite_budget {
        if sb.max_sprites > 64 {
            return Err(format!(
                "sprite_budget.max_sprites {} exceeds NES OAM cap of 64 sprites",
                sb.max_sprites
            ));
        }
        if sb.max_per_scanline > 8 {
            return Err(format!(
                "sprite_budget.max_per_scanline {} exceeds NES 8-sprite-per-scanline hardware limit",
                sb.max_per_scanline
            ));
        }
    }

    let backdrop = spec.bg_palettes[0][0];
    let mut flat_pal = [0u8; 16];
    for (p, sub) in spec.bg_palettes.iter().enumerate() {
        for (c, &val) in sub.iter().enumerate() {
            if val > 63 {
                return Err(format!(
                    "bg_palettes[{p}][{c}] = {val} out of 2C02 range 0..=63 (fix: choose a valid NES color 0..=63)"
                ));
            }
            if c == 0 && val != backdrop {
                return Err(format!(
                    "bg_palettes[{p}][0] = {val} disagrees with universal backdrop {backdrop} (fix: set bg_palettes[{p}][0] to {backdrop})"
                ));
            }
            flat_pal[p * 4 + c] = val;
        }
    }
    Ok(flat_pal)
}

/// Analyze how many 16x16 blocks, 8x8 tiles, and non-backdrop pixels would suffer
/// palette clashes under standard 16x16 attribute blocks, and return the majority
/// palette chosen for each 16x16 block (ties broken by lowest palette index).
fn analyze_16x16_blocks(
    spec: &SceneSpec,
) -> Result<([[u8; 16]; 15], ConflictAnalysis), String> {
    let mut votes: [[[usize; 4]; 16]; 15] = [[[0; 4]; 16]; 15];
    let mut tile_info: Vec<(u8, u8, u8, usize)> = Vec::with_capacity(spec.tiles.len());
    for t in &spec.tiles {
        if t.x >= spec.width_tiles || t.y >= spec.height_tiles {
            return Err(format!(
                "tile ({}, {}): out of scene bounds {}x{} (fix: keep x in 0..{} and y in 0..{})",
                t.x, t.y, spec.width_tiles, spec.height_tiles, spec.width_tiles, spec.height_tiles
            ));
        }
        if t.palette > 3 {
            return Err(format!(
                "tile ({}, {}): palette {} out of range 0..=3 (fix: use palette 0, 1, 2 or 3)",
                t.x, t.y, t.palette
            ));
        }
        let pat = encode_2bpp(t)?;
        let ax = (t.x / 2) as usize;
        let ay = (t.y / 2) as usize;
        votes[ay][ax][t.palette as usize] += 1;
        tile_info.push((t.x, t.y, t.palette, count_opaque_pixels(&pat)));
    }

    let mut block_pal = [[0u8; 16]; 15];
    let mut conflicting_16x16_blocks = 0usize;
    for ay in 0..15usize {
        for ax in 0..16usize {
            let distinct = votes[ay][ax].iter().filter(|&&c| c > 0).count();
            if distinct > 1 {
                conflicting_16x16_blocks += 1;
            }
            let mut best_pal = 0u8;
            let mut best_cnt = 0usize;
            for (p, &cnt) in votes[ay][ax].iter().enumerate() {
                if cnt > best_cnt {
                    best_cnt = cnt;
                    best_pal = p as u8;
                }
            }
            block_pal[ay][ax] = best_pal;
        }
    }

    let mut conflicting_tiles = 0usize;
    let mut miscolored_pixels = 0usize;
    for (x, y, pal, opaque_px) in tile_info {
        let winner = block_pal[(y / 2) as usize][(x / 2) as usize];
        if pal != winner {
            conflicting_tiles += 1;
            miscolored_pixels += opaque_px;
        }
    }

    Ok((
        block_pal,
        ConflictAnalysis {
            conflicting_16x16_blocks,
            conflicting_tiles,
            miscolored_pixels,
        },
    ))
}

/// Quantize a scene's tile palettes to the winning 16x16 majority palette per
/// 2x2 block so it can be compiled and linked on baseline `sxrom-16x16` for
/// side-by-side comparison against `mmc5-exram-8x8`.
pub fn quantize_spec_to_16x16(spec: &SceneSpec) -> Result<(SceneSpec, ConflictAnalysis), String> {
    let _ = validate_scene_header(spec)?;
    let (block_pal, analysis) = analyze_16x16_blocks(spec)?;
    let mut out = spec.clone();
    out.profile = Some(AttributeProfile::Sxrom16x16);
    for t in &mut out.tiles {
        t.palette = block_pal[(t.y / 2) as usize][(t.x / 2) as usize];
    }
    for t in &mut out.next_frame_tiles {
        if t.x < spec.width_tiles && t.y < spec.height_tiles {
            t.palette = block_pal[(t.y / 2) as usize][(t.x / 2) as usize];
        }
    }
    Ok((out, analysis))
}

pub(crate) fn pack_attributes_from_grid(grid: &[[u8; 16]; 15]) -> [u8; 64] {
    let mut attributes = [0u8; 64];
    for by in 0..8usize {
        for bx in 0..8usize {
            let pal_of = |ax: usize, ay: usize| -> u8 {
                if ay < 15 && ax < 16 {
                    grid[ay][ax]
                } else {
                    0
                }
            };
            let tl = pal_of(bx * 2, by * 2);
            let tr = pal_of(bx * 2 + 1, by * 2);
            let bl = pal_of(bx * 2, by * 2 + 1);
            let br = pal_of(bx * 2 + 1, by * 2 + 1);
            attributes[by * 8 + bx] = tl | (tr << 2) | (bl << 4) | (br << 6);
        }
    }
    attributes
}

pub fn compile_scene(spec: &SceneSpec) -> Result<CompiledScene, String> {
    compile_scene_with_profile(spec, spec.profile.unwrap_or_default())
}

pub fn compile_scene_with_profile(
    spec: &SceneSpec,
    profile: AttributeProfile,
) -> Result<CompiledScene, String> {
    let flat_pal = validate_scene_header(spec)?;

    let bank0_cap = 256usize - spec.reserved_font_tiles as usize;
    if bank0_cap == 0 {
        return Err("reserved_font_tiles leaves 0 background tile slots".into());
    }
    // Standard 8 KiB EWROM CHR-ROM provides two 4 KiB banks (512 tiles total,
    // minus reserved_font_tiles in bank 0). Baseline SXROM provides one 4 KiB BG table.
    let max_scene_tiles = match profile {
        AttributeProfile::Sxrom16x16 => bank0_cap,
        AttributeProfile::Mmc5Exram8x8 => bank0_cap + 256,
    };

    // Reserve slot 0 of the scene range (in bank 0) for the blank backdrop tile.
    let mut unique: Vec<[u8; 16]> = vec![[0u8; 16]];
    let mut index_of: BTreeMap<[u8; 16], (u8, u8)> = BTreeMap::new();
    index_of.insert([0u8; 16], (0, spec.reserved_font_tiles));

    let mut nametable = [spec.reserved_font_tiles; 960];
    let mut exram = [0u8; 960];
    // Track 16x16 attribute block palette ownership for strict SXROM validation.
    let mut attr_owner: [[Option<(u8, u8, u8)>; 16]; 15] = [[None; 16]; 15];

    let alloc_tile = |pat: [u8; 16],
                      tx: u8,
                      ty: u8,
                      ctx: &str,
                      unique: &mut Vec<[u8; 16]>,
                      index_of: &mut BTreeMap<[u8; 16], (u8, u8)>|
     -> Result<(u8, u8), String> {
        if let Some(&existing) = index_of.get(&pat) {
            return Ok(existing);
        }
        if unique.len() >= max_scene_tiles {
            return Err(format!(
                "{ctx}exhausted background tile slots at tile ({tx}, {ty}): needed {} unique tiles but only {max_scene_tiles} slots remain for profile {} after {} reserved font tiles (fix: reuse an existing 8x8 pattern or lower reserved_font_tiles)",
                unique.len() + 1,
                profile.as_str(),
                spec.reserved_font_tiles
            ));
        }
        let slot = unique.len();
        let (bank, tid) = if slot < bank0_cap {
            (0u8, spec.reserved_font_tiles + slot as u8)
        } else {
            (1u8, (slot - bank0_cap) as u8)
        };
        unique.push(pat);
        index_of.insert(pat, (bank, tid));
        Ok((bank, tid))
    };

    for t in &spec.tiles {
        if t.x >= spec.width_tiles || t.y >= spec.height_tiles {
            return Err(format!(
                "tile ({}, {}): out of scene bounds {}x{} (fix: keep x in 0..{} and y in 0..{})",
                t.x, t.y, spec.width_tiles, spec.height_tiles, spec.width_tiles, spec.height_tiles
            ));
        }
        if t.palette > 3 {
            return Err(format!(
                "tile ({}, {}): palette {} out of range 0..=3 (fix: use palette 0, 1, 2 or 3)",
                t.x, t.y, t.palette
            ));
        }
        let ax = (t.x / 2) as usize;
        let ay = (t.y / 2) as usize;
        if profile == AttributeProfile::Sxrom16x16
            && let Some((prev_pal, px, py)) = attr_owner[ay][ax]
            && prev_pal != t.palette
        {
            return Err(format!(
                "attribute conflict at tile ({}, {}) in 16x16 block ({}, {}): requests palette {} but tile ({}, {}) uses palette {} (fix: set both tiles in 16x16 block ({}, {}) to palette {} or {}, or opt in to --profile mmc5-exram-8x8)",
                t.x, t.y, ax, ay, t.palette, px, py, prev_pal, ax, ay, prev_pal, t.palette
            ));
        }
        attr_owner[ay][ax] = Some((t.palette, t.x, t.y));

        let pat = encode_2bpp(t)?;
        let (bank, tid) = alloc_tile(pat, t.x, t.y, "", &mut unique, &mut index_of)?;
        let nt_idx = t.y as usize * 32 + t.x as usize;
        nametable[nt_idx] = tid;
        exram[nt_idx] = ((t.palette & 0x03) << 6) | (bank & 0x3F);
    }

    // Compute 16x16 conflict analysis (and majority fallback attributes for MMC5 Mode 2).
    let (majority_grid, conflict_analysis) = analyze_16x16_blocks(spec)?;

    // Validate second-frame dirty edits and record changed nametable / ExRAM cells.
    let mut dirty_updates = Vec::new();
    let mut dirty_nt_tiles = 0usize;
    let mut dirty_exram_tiles = 0usize;
    for t in &spec.next_frame_tiles {
        if t.x >= spec.width_tiles || t.y >= spec.height_tiles {
            return Err(format!(
                "next_frame_tiles ({}, {}): out of scene bounds {}x{}",
                t.x, t.y, spec.width_tiles, spec.height_tiles
            ));
        }
        if t.palette > 3 {
            return Err(format!(
                "next_frame_tiles ({}, {}): palette {} out of range 0..=3",
                t.x, t.y, t.palette
            ));
        }
        let ax = (t.x / 2) as usize;
        let ay = (t.y / 2) as usize;
        if profile == AttributeProfile::Sxrom16x16
            && let Some((prev_pal, px, py)) = attr_owner[ay][ax]
            && prev_pal != t.palette
        {
            return Err(format!(
                "next_frame_tiles attribute conflict at ({}, {}) in 16x16 block ({}, {}): requests palette {} but ({}, {}) uses palette {}",
                t.x, t.y, ax, ay, t.palette, px, py, prev_pal
            ));
        }
        let pat = encode_2bpp(t)?;
        let (bank, tid) = alloc_tile(pat, t.x, t.y, "next_frame_tiles ", &mut unique, &mut index_of)?;
        let nt_idx = t.y as usize * 32 + t.x as usize;
        let new_ex = ((t.palette & 0x03) << 6) | (bank & 0x3F);
        let nt_changed = nametable[nt_idx] != tid;
        let ex_changed = profile == AttributeProfile::Mmc5Exram8x8 && exram[nt_idx] != new_ex;
        if nt_changed {
            dirty_nt_tiles += 1;
        }
        if ex_changed {
            dirty_exram_tiles += 1;
        }
        if nt_changed || ex_changed {
            dirty_updates.push(DirtyTileUpdate {
                x: t.x,
                y: t.y,
                tile_id: tid,
                palette: t.palette,
                chr_bank: bank,
                exram_byte: new_ex,
            });
        }
    }

    let attributes = match profile {
        AttributeProfile::Sxrom16x16 => {
            let mut sx_grid = [[0u8; 16]; 15];
            for ay in 0..15usize {
                for ax in 0..16usize {
                    sx_grid[ay][ax] = attr_owner[ay][ax].map(|(p, _, _)| p).unwrap_or(0);
                }
            }
            pack_attributes_from_grid(&sx_grid)
        }
        AttributeProfile::Mmc5Exram8x8 => pack_attributes_from_grid(&majority_grid),
    };

    let dirty_tiles = dirty_updates.len();
    let est_cycles = match profile {
        AttributeProfile::Sxrom16x16 => {
            if dirty_nt_tiles == 0 {
                0
            } else {
                // Page-local span estimate measured under sim65 (25 setup + 16 cycles per cell).
                25 + 16 * dirty_nt_tiles as u64
            }
        }
        AttributeProfile::Mmc5Exram8x8 => {
            if dirty_tiles == 0 {
                0
            } else {
                // Non-contiguous nametable write loop (31 cyc/tile) + safe $5104 mode 2->1 switch
                // (17 cyc) + indirect ExRAM $5C00+ write loop (31 cyc/tile) + PPUSTATUS latch (4).
                let _ = dirty_exram_tiles;
                21 + 62 * dirty_tiles as u64
            }
        }
    };

    let bank0_tiles = unique.len().min(bank0_cap);
    let bank1_tiles = unique.len().saturating_sub(bank0_cap);

    Ok(CompiledScene {
        name: spec.name.clone(),
        profile,
        tile_base: spec.reserved_font_tiles,
        reserved_font_tiles: spec.reserved_font_tiles,
        unique_tiles: unique,
        bank0_tiles,
        bank1_tiles,
        nametable,
        attributes,
        exram: (profile == AttributeProfile::Mmc5Exram8x8).then_some(exram),
        palettes: flat_pal,
        second_frame_dirty_tiles: dirty_tiles,
        dirty_updates,
        estimated_second_frame_cycles: est_cycles,
        sprite_budget: spec.sprite_budget.clone(),
        conflict_analysis,
    })
}

/// Apply `compiled.dirty_updates` onto a copy of `(nametable, exram)` for
/// second-frame pixel verification.
pub fn apply_dirty_updates(compiled: &CompiledScene) -> ([u8; 960], Option<[u8; 960]>) {
    let mut nam = compiled.nametable;
    let mut ex = compiled.exram;
    for u in &compiled.dirty_updates {
        let idx = u.y as usize * 32 + u.x as usize;
        nam[idx] = u.tile_id;
        if let Some(ex_buf) = &mut ex {
            ex_buf[idx] = u.exram_byte;
        }
    }
    (nam, ex)
}

/// Reconstruct native 256x240 RGB24 pixels strictly from the emitted CHR,
/// nametable, 16x16 attribute table, and 16-byte palette bytes.
pub fn reconstruct_rgb24(
    tile_base: u8,
    chr: &[u8],
    nam: &[u8; 960],
    atr: &[u8; 64],
    pal: &[u8; 16],
) -> Result<Vec<u8>, String> {
    let mut rgb = vec![0u8; 256 * 240 * 3];
    let tile_count = chr.len() / 16;
    for ty in 0..30usize {
        for tx in 0..32usize {
            let tid = nam[ty * 32 + tx];
            if tid < tile_base {
                return Err(format!(
                    "reconstruct: tile ({tx}, {ty}) references reserved font slot {tid} < {tile_base}"
                ));
            }
            let rel = (tid - tile_base) as usize;
            if rel >= tile_count {
                return Err(format!(
                    "reconstruct: tile ({tx}, {ty}) index {tid} exceeds emitted CHR count {tile_count}"
                ));
            }
            let pat = &chr[rel * 16..(rel + 1) * 16];
            let attr_byte = atr[(ty / 4) * 8 + (tx / 4)];
            let shift = ((ty & 2) << 1) | (tx & 2);
            let subpal = ((attr_byte >> shift) & 0x03) as usize;
            for py in 0..8usize {
                let lo = pat[py];
                let hi = pat[py + 8];
                for px in 0..8usize {
                    let bit = 7 - px;
                    let ci = (((lo >> bit) & 1) | (((hi >> bit) & 1) << 1)) as usize;
                    let nes_c = if ci == 0 {
                        pal[0]
                    } else {
                        pal[subpal * 4 + ci]
                    } as usize;
                    let color = NES_PAL_RGB[nes_c & 63];
                    let off = ((ty * 8 + py) * 256 + (tx * 8 + px)) * 3;
                    rgb[off..off + 3].copy_from_slice(&color);
                }
            }
        }
    }
    Ok(rgb)
}

/// Reconstruct native 256x240 RGB24 pixels strictly from emitted MMC5 ExRAM
/// mode 1 bytes: two 4 KiB CHR banks (bank 0 starting at `tile_base`, bank 1
/// starting at tile 0), 960-byte nametable, 960-byte ExRAM (`(pal << 6) | bank`),
/// and 16-byte palette.
pub fn reconstruct_rgb24_exram(
    tile_base: u8,
    bank0_chr: &[u8],
    bank1_chr: &[u8],
    nam: &[u8; 960],
    exram: &[u8; 960],
    pal: &[u8; 16],
) -> Result<Vec<u8>, String> {
    let mut rgb = vec![0u8; 256 * 240 * 3];
    let bank0_count = bank0_chr.len() / 16;
    let bank1_count = bank1_chr.len() / 16;
    for ty in 0..30usize {
        for tx in 0..32usize {
            let idx = ty * 32 + tx;
            let tid = nam[idx];
            let ex = exram[idx];
            let subpal = ((ex >> 6) & 0x03) as usize;
            let bank = (ex & 0x3F) & 0x01; // 8 KiB CHR-ROM has two 4 KiB banks (0 and 1)
            let pat = if bank == 0 {
                if tid < tile_base {
                    return Err(format!(
                        "reconstruct_exram: bank 0 tile ({tx}, {ty}) references reserved font slot {tid} < {tile_base}"
                    ));
                }
                let rel = (tid - tile_base) as usize;
                if rel >= bank0_count {
                    return Err(format!(
                        "reconstruct_exram: bank 0 tile ({tx}, {ty}) index {tid} exceeds emitted bank 0 count {bank0_count}"
                    ));
                }
                &bank0_chr[rel * 16..(rel + 1) * 16]
            } else {
                let rel = tid as usize;
                if rel >= bank1_count {
                    return Err(format!(
                        "reconstruct_exram: bank 1 tile ({tx}, {ty}) index {tid} exceeds emitted bank 1 count {bank1_count}"
                    ));
                }
                &bank1_chr[rel * 16..(rel + 1) * 16]
            };
            for py in 0..8usize {
                let lo = pat[py];
                let hi = pat[py + 8];
                for px in 0..8usize {
                    let bit = 7 - px;
                    let ci = (((lo >> bit) & 1) | (((hi >> bit) & 1) << 1)) as usize;
                    let nes_c = if ci == 0 {
                        pal[0]
                    } else {
                        pal[subpal * 4 + ci]
                    } as usize;
                    let color = NES_PAL_RGB[nes_c & 63];
                    let off = ((ty * 8 + py) * 256 + (tx * 8 + px)) * 3;
                    rgb[off..off + 3].copy_from_slice(&color);
                }
            }
        }
    }
    Ok(rgb)
}

pub(crate) fn format_ca65_bytes(label: &str, bytes: &[u8]) -> String {
    let mut s = format!("{label}:\n");
    for chunk in bytes.chunks(16) {
        s.push_str("    .byte ");
        for (i, b) in chunk.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&format!("${b:02X}"));
        }
        s.push('\n');
    }
    s
}

pub fn emit_ca65_inc(scene: &CompiledScene) -> String {
    match scene.profile {
        AttributeProfile::Sxrom16x16 => {
            let chr: Vec<u8> = scene.unique_tiles.iter().flatten().copied().collect();
            let mut out = format!(
                "; Generated by tokens4nes-cli scene-compose ({}, profile=sxrom-16x16)\n\
                 SCENE_TILE_BASE  = {}\n\
                 SCENE_TILE_COUNT = {}\n\n",
                scene.name,
                scene.tile_base,
                scene.unique_tiles.len()
            );
            out.push_str(&format_ca65_bytes("scene_pal", &scene.palettes));
            out.push('\n');
            out.push_str(&format_ca65_bytes("scene_chr", &chr));
            out.push('\n');
            out.push_str(&format_ca65_bytes("scene_nam", &scene.nametable));
            out.push('\n');
            out.push_str(&format_ca65_bytes("scene_atr", &scene.attributes));
            out
        }
        AttributeProfile::Mmc5Exram8x8 => {
            let mut out = format!(
                "; Generated by tokens4nes-cli scene-compose ({}, profile=mmc5-exram-8x8)\n\
                 SCENE_PROFILE_MMC5_EXRAM = 1\n\
                 SCENE_TILE_BASE          = {}\n\
                 SCENE_TILE_COUNT         = {}\n\
                 SCENE_BANK0_TILES        = {}\n\
                 SCENE_BANK1_TILES        = {}\n\
                 SCENE_DIRTY_COUNT        = {}\n\n",
                scene.name,
                scene.tile_base,
                scene.unique_tiles.len(),
                scene.bank0_tiles,
                scene.bank1_tiles,
                scene.dirty_updates.len()
            );
            out.push_str(&format_ca65_bytes("scene_pal", &scene.palettes));
            out.push('\n');
            out.push_str(&format_ca65_bytes("scene_nam", &scene.nametable));
            out.push('\n');
            out.push_str(&format_ca65_bytes("scene_atr", &scene.attributes));
            out.push('\n');
            if let Some(exram) = &scene.exram {
                out.push_str(&format_ca65_bytes("scene_exram", exram));
                out.push('\n');
            }
            if !scene.dirty_updates.is_empty() {
                let mut nt_hi = Vec::with_capacity(scene.dirty_updates.len());
                let mut nt_lo = Vec::with_capacity(scene.dirty_updates.len());
                let mut tile = Vec::with_capacity(scene.dirty_updates.len());
                let mut ex_hi = Vec::with_capacity(scene.dirty_updates.len());
                let mut ex_lo = Vec::with_capacity(scene.dirty_updates.len());
                let mut ex_val = Vec::with_capacity(scene.dirty_updates.len());
                for u in &scene.dirty_updates {
                    let off = u.y as u16 * 32 + u.x as u16;
                    let nt_addr = 0x2000u16 + off;
                    let ex_addr = 0x5C00u16 + off;
                    nt_hi.push((nt_addr >> 8) as u8);
                    nt_lo.push((nt_addr & 0xFF) as u8);
                    tile.push(u.tile_id);
                    ex_hi.push((ex_addr >> 8) as u8);
                    ex_lo.push((ex_addr & 0xFF) as u8);
                    ex_val.push(u.exram_byte);
                }
                out.push_str(&format_ca65_bytes("scene_dirty_nt_hi", &nt_hi));
                out.push_str(&format_ca65_bytes("scene_dirty_nt_lo", &nt_lo));
                out.push_str(&format_ca65_bytes("scene_dirty_tile", &tile));
                out.push_str(&format_ca65_bytes("scene_dirty_ex_hi", &ex_hi));
                out.push_str(&format_ca65_bytes("scene_dirty_ex_lo", &ex_lo));
                out.push_str(&format_ca65_bytes("scene_dirty_ex_val", &ex_val));
            }
            out
        }
    }
}

/// Emit the 8 KiB CHR-ROM segment include (`scene_chr.inc`) for the MMC5 EWROM
/// profile: Bank 0 ($0000-$0FFF, padded to 4,096 B) + Bank 1 ($1000-$1FFF).
pub fn emit_ca65_chr_inc(scene: &CompiledScene) -> String {
    let bank0_bytes: Vec<u8> = scene.unique_tiles[..scene.bank0_tiles]
        .iter()
        .flatten()
        .copied()
        .collect();
    let bank1_bytes: Vec<u8> = scene.unique_tiles[scene.bank0_tiles..]
        .iter()
        .flatten()
        .copied()
        .collect();
    let pad_before = scene.tile_base as usize * 16;
    let pad_after_bank0 = 4096usize.saturating_sub(pad_before + bank0_bytes.len());

    let mut out = format!(
        "; Generated 8 KiB EWROM CHR-ROM layout ({}, bank0={} tiles, bank1={} tiles)\n",
        scene.name, scene.bank0_tiles, scene.bank1_tiles
    );
    if pad_before > 0 {
        out.push_str(&format!("    .res {pad_before}, $00\n"));
    }
    out.push_str(&format_ca65_bytes("scene_chr_bank0", &bank0_bytes));
    if pad_after_bank0 > 0 {
        out.push_str(&format!("    .res {pad_after_bank0}, $00\n"));
    }
    if !bank1_bytes.is_empty() {
        out.push_str(&format_ca65_bytes("scene_chr_bank1", &bank1_bytes));
    }
    out
}

fn overlay_attr_grid_4x(rgb_4x: &mut [u8], profile: AttributeProfile) {
    let w = 1024usize;
    let h = 960usize;
    let step = match profile {
        AttributeProfile::Sxrom16x16 => 64, // 16 native px * 4
        AttributeProfile::Mmc5Exram8x8 => 32, // 8 native px * 4
    };
    let grid_color = match profile {
        AttributeProfile::Sxrom16x16 => [180u8, 220u8, 255u8],
        AttributeProfile::Mmc5Exram8x8 => [140u8, 240u8, 190u8],
    };
    for y in (0..h).step_by(step) {
        for x in 0..w {
            let off = (y * w + x) * 3;
            rgb_4x[off..off + 3].copy_from_slice(&grid_color);
        }
    }
    for x in (0..w).step_by(step) {
        for y in 0..h {
            let off = (y * w + x) * 3;
            rgb_4x[off..off + 3].copy_from_slice(&grid_color);
        }
    }
}

pub fn load_scene_file(path: &Path) -> Result<SceneSpec, String> {
    let meta = fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if meta.len() > MAX_SCENE_BYTES {
        return Err(format!(
            "{}: exceeds maximum scene file size ({MAX_SCENE_BYTES} bytes)",
            path.display()
        ));
    }
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text)
        .map_err(|e| format!("{}: truncated or invalid scene JSON: {e}", path.display()))
}

fn reconstruct_compiled_rgb24(compiled: &CompiledScene) -> Result<Vec<u8>, String> {
    let bank0_chr: Vec<u8> = compiled.unique_tiles[..compiled.bank0_tiles]
        .iter()
        .flatten()
        .copied()
        .collect();
    let bank1_chr: Vec<u8> = compiled.unique_tiles[compiled.bank0_tiles..]
        .iter()
        .flatten()
        .copied()
        .collect();
    match compiled.profile {
        AttributeProfile::Sxrom16x16 => reconstruct_rgb24(
            compiled.tile_base,
            &bank0_chr,
            &compiled.nametable,
            &compiled.attributes,
            &compiled.palettes,
        ),
        AttributeProfile::Mmc5Exram8x8 => {
            let exram = compiled
                .exram
                .as_ref()
                .ok_or("mmc5-exram-8x8 compiled scene missing ExRAM table")?;
            reconstruct_rgb24_exram(
                compiled.tile_base,
                &bank0_chr,
                &bank1_chr,
                &compiled.nametable,
                exram,
                &compiled.palettes,
            )
        }
    }
}

pub fn compose_to_dir(
    scene_path: &Path,
    out_dir: &Path,
    with_grid: bool,
    measured_vblank: Option<u64>,
) -> Result<serde_json::Value, String> {
    compose_to_dir_with_profile(scene_path, out_dir, None, with_grid, measured_vblank)
}

pub fn compose_to_dir_with_profile(
    scene_path: &Path,
    out_dir: &Path,
    profile_override: Option<AttributeProfile>,
    with_grid: bool,
    measured_vblank: Option<u64>,
) -> Result<serde_json::Value, String> {
    // Validate and reconstruct completely in memory BEFORE touching out_dir so
    // existing creator files remain 100% intact on any validation error.
    let spec = load_scene_file(scene_path)?;
    let compiled = match profile_override {
        Some(p) => compile_scene_with_profile(&spec, p)?,
        None => compile_scene(&spec)?,
    };
    write_compiled_to_dir(&compiled, out_dir, with_grid, measured_vblank)
}

fn write_compiled_to_dir(
    compiled: &CompiledScene,
    out_dir: &Path,
    with_grid: bool,
    measured_vblank: Option<u64>,
) -> Result<serde_json::Value, String> {
    let chr_bytes: Vec<u8> = compiled.unique_tiles.iter().flatten().copied().collect();
    let inc_text = emit_ca65_inc(compiled);
    let chr_inc_text = (compiled.profile == AttributeProfile::Mmc5Exram8x8)
        .then(|| emit_ca65_chr_inc(compiled));
    let rgb = reconstruct_compiled_rgb24(compiled)?;
    let native_png = crate::save::png_encode(256, 240, &rgb)?;
    let mut up4 = crate::save::upscale(256, 240, &rgb, 4);
    let big_png = crate::save::png_encode(1024, 960, &up4)?;
    let grid_png = if with_grid {
        overlay_attr_grid_4x(&mut up4, compiled.profile);
        Some(crate::save::png_encode(1024, 960, &up4)?)
    } else {
        None
    };

    let reserved_font_bytes = compiled.reserved_font_tiles as usize * 16;
    let chr_len = chr_bytes.len();
    let exram_bytes = if compiled.exram.is_some() { 960usize } else { 0 };
    let total_packed_bytes = chr_len + 960 + 64 + 16 + exram_bytes;
    let max_slots = match compiled.profile {
        AttributeProfile::Sxrom16x16 => 256usize - compiled.reserved_font_tiles as usize,
        AttributeProfile::Mmc5Exram8x8 => 512usize - compiled.reserved_font_tiles as usize,
    };
    let remaining_slots = max_slots.saturating_sub(compiled.unique_tiles.len());
    let ewrom_prg_bytes = 960 + 64 + 16 + exram_bytes + compiled.dirty_updates.len() * 6;

    let budget = json!({
        "schema": "tokens4nes.scene-budget.v1",
        "name": compiled.name,
        "profile": compiled.profile.as_str(),
        "attribute_granularity": match compiled.profile {
            AttributeProfile::Sxrom16x16 => "16x16",
            AttributeProfile::Mmc5Exram8x8 => "8x8",
        },
        "packed_bytes": {
            "chr_patterns": chr_len,
            "nametable": 960,
            "attributes": 64,
            "exram": exram_bytes,
            "palettes": 16,
            "total": total_packed_bytes
        },
        "tiles": {
            "reserved_font_tiles": compiled.reserved_font_tiles,
            "reserved_font_bytes": reserved_font_bytes,
            "unique_scene_tiles": compiled.unique_tiles.len(),
            "bank0_scene_tiles": compiled.bank0_tiles,
            "bank1_scene_tiles": compiled.bank1_tiles,
            "remaining_bg_slots": remaining_slots
        },
        "attribute_conflicts": {
            "profile_violations": 0,
            "baseline_16x16_conflicting_blocks": compiled.conflict_analysis.conflicting_16x16_blocks,
            "baseline_16x16_conflicting_tiles": compiled.conflict_analysis.conflicting_tiles,
            "baseline_16x16_miscolored_pixels": compiled.conflict_analysis.miscolored_pixels
        },
        "boards": {
            "sxrom_chr_ram": {
                "supported": compiled.profile == AttributeProfile::Sxrom16x16,
                "prg_rom_bytes": total_packed_bytes,
                "chr_ram_used_bytes": reserved_font_bytes + chr_len,
                "chr_ram_table0_free_bytes": 4096usize.saturating_sub(reserved_font_bytes + chr_len),
                "boot_chr_upload_bytes": chr_len
            },
            "ewrom_chr_rom": {
                "supported": true,
                "prg_rom_bytes": ewrom_prg_bytes,
                "chr_rom_used_bytes": reserved_font_bytes + chr_len,
                "chr_rom_bank_free_bytes": 8192usize.saturating_sub(reserved_font_bytes + chr_len),
                "exram_used_bytes": exram_bytes,
                "exram_free_scratch_bytes": 1024usize.saturating_sub(exram_bytes),
                "boot_chr_upload_bytes": 0
            }
        },
        "second_frame": {
            "dirty_tiles": compiled.second_frame_dirty_tiles,
            "estimated_vblank_cycles": compiled.estimated_second_frame_cycles,
            "measured_vblank_cycles": measured_vblank,
            "ntsc_vblank_budget": NTSC_VBLANK_BUDGET
        },
        "sprite_budget": compiled.sprite_budget
    });

    let summary = format!(
        "Scene: {} (profile: {})\n\
         Unique BG tiles: {} (bank0: {}, bank1: {}, reserved font: {}, remaining BG slots: {})\n\
         Packed bytes: {} total (CHR {}, NAM 960, ATR 64, EXRAM {}, PAL 16)\n\
         Baseline 16x16 conflicts avoided: {} blocks, {} tiles, {} opaque pixels\n\
         SXROM (CHR-RAM): {} (PRG {} B, CHR-RAM {} B)\n\
         EWROM (CHR-ROM): PRG {} B, CHR-ROM {} / 8192 B, ExRAM {} / 1024 B\n\
         Second-frame dirty tiles: {} (estimated {} cyc; measured: {})\n",
        compiled.name,
        compiled.profile.as_str(),
        compiled.unique_tiles.len(),
        compiled.bank0_tiles,
        compiled.bank1_tiles,
        compiled.reserved_font_tiles,
        remaining_slots,
        total_packed_bytes,
        chr_len,
        exram_bytes,
        compiled.conflict_analysis.conflicting_16x16_blocks,
        compiled.conflict_analysis.conflicting_tiles,
        compiled.conflict_analysis.miscolored_pixels,
        if compiled.profile == AttributeProfile::Sxrom16x16 {
            "supported"
        } else {
            "opt-in MMC5 only"
        },
        total_packed_bytes,
        reserved_font_bytes + chr_len,
        ewrom_prg_bytes,
        reserved_font_bytes + chr_len,
        exram_bytes,
        compiled.second_frame_dirty_tiles,
        compiled.estimated_second_frame_cycles,
        measured_vblank
            .map(|c| format!("{c} cyc"))
            .unwrap_or_else(|| "not linked".to_string())
    );

    fs::create_dir_all(out_dir).map_err(|e| format!("create {}: {e}", out_dir.display()))?;
    fs::write(out_dir.join("scene.chr"), &chr_bytes).map_err(|e| e.to_string())?;
    fs::write(out_dir.join("scene.nam"), compiled.nametable).map_err(|e| e.to_string())?;
    fs::write(out_dir.join("scene.atr"), compiled.attributes).map_err(|e| e.to_string())?;
    if let Some(exram) = &compiled.exram {
        fs::write(out_dir.join("scene.exram"), exram).map_err(|e| e.to_string())?;
    }
    fs::write(out_dir.join("scene.inc"), &inc_text).map_err(|e| e.to_string())?;
    if let Some(chr_inc) = &chr_inc_text {
        fs::write(out_dir.join("scene_chr.inc"), chr_inc).map_err(|e| e.to_string())?;
    }
    fs::write(out_dir.join("preview.png"), &native_png).map_err(|e| e.to_string())?;
    fs::write(out_dir.join("preview-4x.png"), &big_png).map_err(|e| e.to_string())?;
    if let Some(gp) = grid_png {
        fs::write(out_dir.join("preview-grid-4x.png"), gp).map_err(|e| e.to_string())?;
    }
    fs::write(
        out_dir.join("budget.json"),
        serde_json::to_string_pretty(&budget).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())?;
    fs::write(out_dir.join("summary.txt"), summary).map_err(|e| e.to_string())?;
    Ok(budget)
}

fn assemble_and_link(
    work: &Path,
    rom_s: &str,
    cfg_name: &str,
    out_nes: &Path,
    out_map: &Path,
) -> Result<(), String> {
    let obj = work.join("scene.o");
    let ca = Command::new("ca65")
        .arg("--cpu")
        .arg("6502")
        .arg("-I")
        .arg(work)
        .arg("-o")
        .arg(&obj)
        .arg(work.join(rom_s))
        .output()
        .map_err(|e| format!("ca65: {e}"))?;
    if !ca.status.success() {
        return Err(format!("ca65 failed:\n{}", String::from_utf8_lossy(&ca.stderr)));
    }
    let ld = Command::new("ld65")
        .arg("-C")
        .arg(work.join(cfg_name))
        .arg("-m")
        .arg(out_map)
        .arg("-o")
        .arg(out_nes)
        .arg(&obj)
        .output()
        .map_err(|e| format!("ld65: {e}"))?;
    if !ld.status.success() {
        return Err(format!("ld65 failed:\n{}", String::from_utf8_lossy(&ld.stderr)));
    }
    Ok(())
}

fn diff_rgb_pixels(a: &[u8], b: &[u8]) -> usize {
    a.as_chunks::<3>()
        .0
        .iter()
        .zip(b.as_chunks::<3>().0.iter())
        .filter(|(pa, pb)| pa != pb)
        .count()
}

fn link_and_verify_scene(out_dir: &Path) -> Result<(String, u64, Vec<u8>), String> {
    let work = RunDirectory::create(&std::env::temp_dir())?;
    fs::write(work.0.join("rom.s"), VIEWER_ROM_S).map_err(|e| e.to_string())?;
    fs::write(work.0.join("viewer.inc"), VIEWER_INC).map_err(|e| e.to_string())?;
    fs::write(work.0.join("sxrom.cfg"), SXROM_CFG).map_err(|e| e.to_string())?;
    fs::copy(out_dir.join("scene.inc"), work.0.join("scene.inc")).map_err(|e| e.to_string())?;

    let nes = work.0.join("scene.nes");
    let map = work.0.join("scene.map");
    assemble_and_link(&work.0, "rom.s", "sxrom.cfg", &nes, &map)?;

    verify_nes2_file(&nes)?;
    let pre = crate::preflight::run_preflight(&nes, Some(&map), None)?;
    if !pre.passed {
        return Err(format!("linked scene preflight failed: {:?}", pre.findings));
    }

    let rom = fs::read(&nes).map_err(|e| e.to_string())?;
    let mut m = Machine::open(&rom, None)?;
    for _ in 0..30 {
        m.step(0)?;
    }
    if m.late_ppu_writes() != 0 {
        return Err(format!(
            "linked SXROM scene had {} late PPU writes outside VBlank",
            m.late_ppu_writes()
        ));
    }
    let emu_rgb = m.pixels();
    let (_, _, preview_rgb) =
        crate::save::png_decode(&fs::read(out_dir.join("preview.png")).map_err(|e| e.to_string())?)?;
    if emu_rgb != preview_rgb {
        let diff = diff_rgb_pixels(&emu_rgb, &preview_rgb);
        return Err(format!(
            "linked SXROM cartridge rendered pixels differ from reconstructed preview ({diff} differing pixels)"
        ));
    }
    Ok((sha256_hex(&rom), m.max_nmi_cycles(), emu_rgb))
}

fn link_and_verify_mmc5_scene_with_source(
    out_dir: &Path,
    compiled: &CompiledScene,
    viewer_inc_src: &str,
) -> Result<(Mmc5LinkReport, Vec<u8>), String> {
    let expected_exram = compiled
        .exram
        .as_ref()
        .ok_or("link_and_verify_mmc5_scene requires mmc5-exram-8x8 profile")?;
    let work = RunDirectory::create(&std::env::temp_dir())?;
    fs::write(work.0.join("rom_mmc5.s"), VIEWER_MMC5_ROM_S).map_err(|e| e.to_string())?;
    fs::write(work.0.join("viewer_mmc5.inc"), viewer_inc_src).map_err(|e| e.to_string())?;
    fs::write(work.0.join("mmc5.cfg"), MMC5_CFG).map_err(|e| e.to_string())?;
    fs::copy(out_dir.join("scene.inc"), work.0.join("scene.inc")).map_err(|e| e.to_string())?;
    fs::copy(out_dir.join("scene_chr.inc"), work.0.join("scene_chr.inc"))
        .map_err(|e| e.to_string())?;

    let nes = work.0.join("scene_mmc5.nes");
    let map = work.0.join("scene_mmc5.map");
    assemble_and_link(&work.0, "rom_mmc5.s", "mmc5.cfg", &nes, &map)?;

    verify_nes2_file(&nes)?;
    let pre = crate::preflight::run_preflight(&nes, Some(&map), None)?;
    if !pre.passed {
        return Err(format!("linked MMC5 scene preflight failed: {:?}", pre.findings));
    }

    let rom = fs::read(&nes).map_err(|e| e.to_string())?;
    let mut m = Machine::open(&rom, None)?;
    for _ in 0..30 {
        m.step(0)?;
    }

    let exram_ok = m.ram()[ZP_MMC5_EXRAM_OK] == 0x01;
    let exram_scratch_ok = m.ram()[ZP_MMC5_EXSCRATCH_OK] == 0x01;
    if !exram_ok {
        return Err("MMC5 scene viewer failed ExRAM mode 2 upload/readback check ($20 != 1)".into());
    }
    if !exram_scratch_ok {
        return Err("MMC5 scene viewer failed ExRAM $5FC0-$5FFF scratch check ($25 != 1)".into());
    }
    if m.mmc5_exram_mode() != 1 {
        return Err(format!(
            "MMC5 scene viewer left $5104 in mode {} instead of mode 1 (8x8 extended attributes)",
            m.mmc5_exram_mode()
        ));
    }
    if &m.exram()[..960] != expected_exram.as_slice() {
        return Err("MMC5 ExRAM $5C00-$5FBF diverged from emitted scene.exram".into());
    }

    let frame1_rgb = m.pixels();
    let (_, _, preview_rgb) =
        crate::save::png_decode(&fs::read(out_dir.join("preview.png")).map_err(|e| e.to_string())?)?;
    if frame1_rgb != preview_rgb {
        let diff = diff_rgb_pixels(&frame1_rgb, &preview_rgb);
        return Err(format!(
            "linked MMC5 ExRAM mode 1 rendered pixels differ from reconstructed preview ({diff} differing pixels)"
        ));
    }
    let idle_nmi_cycles = m.max_nmi_cycles();

    // Test live SELECT toggle to Mode 2 ($5104 = $02, 16x16 fallback) and back to Mode 1.
    m.step(PAD_SELECT)?;
    for _ in 0..3 {
        m.step(0)?;
    }
    if m.mmc5_exram_mode() != 2 {
        return Err(format!(
            "SELECT failed to toggle MMC5 $5104 to mode 2 (got {})",
            m.mmc5_exram_mode()
        ));
    }
    let mode2_rgb = m.pixels();
    let mode2_diff_pixels = diff_rgb_pixels(&frame1_rgb, &mode2_rgb);
    if compiled.bank1_tiles == 0 {
        let bank0_chr: Vec<u8> = compiled.unique_tiles[..compiled.bank0_tiles]
            .iter()
            .flatten()
            .copied()
            .collect();
        let fallback_rgb = reconstruct_rgb24(
            compiled.tile_base,
            &bank0_chr,
            &compiled.nametable,
            &compiled.attributes,
            &compiled.palettes,
        )?;
        if mode2_rgb != fallback_rgb {
            let diff = diff_rgb_pixels(&mode2_rgb, &fallback_rgb);
            return Err(format!(
                "MMC5 mode 2 fallback rendering differed from 16x16 fallback preview ({diff} differing pixels)"
            ));
        }
    }
    m.step(PAD_SELECT)?;
    for _ in 0..3 {
        m.step(0)?;
    }
    if m.mmc5_exram_mode() != 1 || m.pixels() != frame1_rgb {
        return Err("second SELECT failed to restore MMC5 mode 1 pixel-exact".into());
    }

    // Test live START second-frame VBlank dirty update ($5104 = $02 -> write -> $5104 = $01).
    let mut frame2_exact = true;
    if !compiled.dirty_updates.is_empty() {
        m.step(PAD_START)?;
        for _ in 0..3 {
            m.step(0)?;
        }
        if m.ram()[ZP_MMC5_DIRTY_APPLIED] != 1 {
            return Err(format!(
                "START did not apply second-frame dirty update in VBlank (count={})",
                m.ram()[ZP_MMC5_DIRTY_APPLIED]
            ));
        }
        if m.mmc5_exram_mode() != 1 {
            return Err(format!(
                "VBlank dirty update left $5104 in mode {} instead of restoring mode 1",
                m.mmc5_exram_mode()
            ));
        }
        let (post_nam, post_exram) = apply_dirty_updates(compiled);
        let post_exram = post_exram.unwrap();
        if &m.exram()[..960] != post_exram.as_slice() {
            return Err("post-update MMC5 ExRAM $5C00-$5FBF diverged from expected dirty edits".into());
        }
        let bank0_chr: Vec<u8> = compiled.unique_tiles[..compiled.bank0_tiles]
            .iter()
            .flatten()
            .copied()
            .collect();
        let bank1_chr: Vec<u8> = compiled.unique_tiles[compiled.bank0_tiles..]
            .iter()
            .flatten()
            .copied()
            .collect();
        let expected_f2 = reconstruct_rgb24_exram(
            compiled.tile_base,
            &bank0_chr,
            &bank1_chr,
            &post_nam,
            &post_exram,
            &compiled.palettes,
        )?;
        let actual_f2 = m.pixels();
        if actual_f2 != expected_f2 {
            let diff = diff_rgb_pixels(&actual_f2, &expected_f2);
            return Err(format!(
                "MMC5 second-frame VBlank dirty update differed from reconstructed frame 2 ({diff} differing pixels)"
            ));
        }
        frame2_exact = true;
    }

    if m.late_ppu_writes() != 0 {
        return Err(format!(
            "linked MMC5 scene had {} late PPU writes outside VBlank",
            m.late_ppu_writes()
        ));
    }
    if m.max_nmi_cycles() >= NTSC_VBLANK_BUDGET {
        return Err(format!(
            "linked MMC5 scene exceeded NTSC VBlank budget ({} >= {NTSC_VBLANK_BUDGET} cyc)",
            m.max_nmi_cycles()
        ));
    }

    Ok((
        Mmc5LinkReport {
            rom_sha256: sha256_hex(&rom),
            idle_nmi_cycles,
            max_nmi_cycles: m.max_nmi_cycles(),
            vblank_write_peak: m.vblank_write_peak(),
            late_ppu_writes: m.late_ppu_writes(),
            exram_ok,
            exram_scratch_ok,
            frame1_exact: true,
            frame2_exact,
            mode_toggle_exact: true,
            mode2_diff_pixels,
        },
        frame1_rgb,
    ))
}

pub fn link_and_verify_mmc5_scene(
    out_dir: &Path,
    compiled: &CompiledScene,
) -> Result<(Mmc5LinkReport, Vec<u8>), String> {
    link_and_verify_mmc5_scene_with_source(out_dir, compiled, VIEWER_MMC5_INC)
}

/// Side-by-side comparison of the exact same composed scene on baseline 16x16
/// attributes (`sxrom-16x16`) vs. opt-in MMC5 ExRAM mode 1 (`mmc5-exram-8x8`),
/// reporting attribute-boundary violations, RAM/ROM/ExRAM/VBlank cost, and
/// `render-parity` emulator results.
pub fn compare_scene(
    scene_path: &Path,
    out_dir: Option<&Path>,
) -> Result<serde_json::Value, String> {
    let spec = load_scene_file(scene_path)?;
    let work = RunDirectory::create(&std::env::temp_dir())?;
    let sx_dir = out_dir
        .map(|d| d.join("sxrom-16x16"))
        .unwrap_or_else(|| work.0.join("sxrom-16x16"));
    let m5_dir = out_dir
        .map(|d| d.join("mmc5-exram-8x8"))
        .unwrap_or_else(|| work.0.join("mmc5-exram-8x8"));

    // 1. Check raw SXROM baseline enforcement, then quantize conflicts to legal 16x16.
    let raw_sxrom_rejected = compile_scene_with_profile(&spec, AttributeProfile::Sxrom16x16).is_err();
    let (sx_spec, conflicts) = quantize_spec_to_16x16(&spec)?;
    let sx_compiled = compile_scene_with_profile(&sx_spec, AttributeProfile::Sxrom16x16)?;
    let sx_budget = write_compiled_to_dir(&sx_compiled, &sx_dir, true, None)?;
    let (sx_rom_sha, sx_nmi, sx_pixels) = link_and_verify_scene(&sx_dir)?;
    let _ = write_compiled_to_dir(&sx_compiled, &sx_dir, true, Some(sx_nmi))?;

    // 2. Compile and link opt-in MMC5 ExRAM mode 1 profile on the unmodified scene.
    let m5_compiled = compile_scene_with_profile(&spec, AttributeProfile::Mmc5Exram8x8)?;
    let m5_budget = write_compiled_to_dir(&m5_compiled, &m5_dir, true, None)?;
    let (m5_report, m5_pixels) = link_and_verify_mmc5_scene(&m5_dir, &m5_compiled)?;
    let _ = write_compiled_to_dir(&m5_compiled, &m5_dir, true, Some(m5_report.max_nmi_cycles))?;

    let cross_profile_diff_pixels = diff_rgb_pixels(&sx_pixels, &m5_pixels);

    let report = json!({
        "schema": "tokens4nes.scene-compare.v1",
        "parity_tier": "render-parity",
        "scene_name": spec.name,
        "scene_path": scene_path.display().to_string(),
        "baseline_16x16": {
            "profile": "sxrom-16x16",
            "raw_scene_rejected_for_conflicts": raw_sxrom_rejected,
            "attribute_boundary_violations": {
                "conflicting_16x16_blocks": conflicts.conflicting_16x16_blocks,
                "conflicting_tiles": conflicts.conflicting_tiles,
                "miscolored_opaque_pixels": conflicts.miscolored_pixels
            },
            "unique_tiles": sx_compiled.unique_tiles.len(),
            "prg_rom_bytes": sx_budget["boards"]["sxrom_chr_ram"]["prg_rom_bytes"],
            "chr_ram_used_bytes": sx_budget["boards"]["sxrom_chr_ram"]["chr_ram_used_bytes"],
            "exram_used_bytes": 0,
            "rom_sha256": sx_rom_sha,
            "measured_max_nmi_cycles": sx_nmi,
            "ntsc_vblank_budget": NTSC_VBLANK_BUDGET,
            "emulator_pixel_exact": true
        },
        "mmc5_exram_8x8": {
            "profile": "mmc5-exram-8x8",
            "exram_mode_register": "$5104=$01 (safe VBlank switch via $02)",
            "attribute_boundary_violations": {
                "conflicting_16x16_blocks": 0,
                "conflicting_tiles": 0,
                "miscolored_opaque_pixels": 0
            },
            "unique_tiles": m5_compiled.unique_tiles.len(),
            "bank0_tiles": m5_compiled.bank0_tiles,
            "bank1_tiles": m5_compiled.bank1_tiles,
            "prg_rom_bytes": m5_budget["boards"]["ewrom_chr_rom"]["prg_rom_bytes"],
            "chr_rom_used_bytes": m5_budget["boards"]["ewrom_chr_rom"]["chr_rom_used_bytes"],
            "chr_rom_capacity_bytes": 8192,
            "exram_used_bytes": 960,
            "exram_free_scratch_bytes": 64,
            "rom_sha256": m5_report.rom_sha256,
            "idle_nmi_cycles": m5_report.idle_nmi_cycles,
            "second_frame_dirty_tiles": m5_compiled.second_frame_dirty_tiles,
            "estimated_second_frame_cycles": m5_compiled.estimated_second_frame_cycles,
            "measured_max_nmi_cycles": m5_report.max_nmi_cycles,
            "vblank_write_peak_cycles": m5_report.vblank_write_peak,
            "late_ppu_writes": m5_report.late_ppu_writes,
            "ntsc_vblank_budget": NTSC_VBLANK_BUDGET,
            "exram_readback_ok": m5_report.exram_ok,
            "exram_scratch_ok": m5_report.exram_scratch_ok,
            "frame1_pixel_exact": m5_report.frame1_exact,
            "frame2_vblank_pixel_exact": m5_report.frame2_exact,
            "mode2_fallback_toggle_exact": m5_report.mode_toggle_exact,
            "mode2_fallback_diff_pixels": m5_report.mode2_diff_pixels
        },
        "comparison": {
            "violations_eliminated_blocks": conflicts.conflicting_16x16_blocks,
            "violations_eliminated_tiles": conflicts.conflicting_tiles,
            "miscolored_pixels_eliminated": conflicts.miscolored_pixels,
            "rendered_pixel_diff_sxrom_vs_mmc5": cross_profile_diff_pixels,
            "scope_note": "Opt-in MMC5 EWROM profile only; SXROM remains the #77 baseline. Emulator parity verified in Rust nes_emu; MesenCE and physical MMC5 hardware qualified separately."
        }
    });

    if let Some(dir) = out_dir {
        fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
        fs::write(
            dir.join("comparison.json"),
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())? + "\n",
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(report)
}

/// Build a synthetic 2-bank (>256 unique tiles) MMC5 ExRAM scene to verify
/// 8 KiB CHR-ROM bank 0 + bank 1 selection (512-tile capacity) on real 6502 code.
fn build_two_bank_exram_scene() -> SceneSpec {
    // reserved_font_tiles = 240 leaves 16 slots in Bank 0 (1 blank + 15 patterns),
    // so placing 20 distinct non-blank patterns forces 5 patterns into Bank 1 ($1000).
    let mut tiles = Vec::new();
    for i in 0u8..20 {
        let mut pixels = vec!["00000000".to_string(); 8];
        // Unique deterministic 8x8 pattern per tile index.
        let r0 = format!(
            "{}{}{}{}{}{}{}{}",
            if i & 1 != 0 { '3' } else { '1' },
            if i & 2 != 0 { '3' } else { '2' },
            if i & 4 != 0 { '2' } else { '1' },
            if i & 8 != 0 { '3' } else { '0' },
            if i & 16 != 0 { '2' } else { '3' },
            '1',
            '2',
            '0'
        );
        pixels[0] = r0;
        pixels[1] = "11223311".to_string();
        tiles.push(TilePlacement {
            x: 2 + (i % 10),
            y: 2 + (i / 10),
            palette: i % 4,
            pixels,
        });
    }
    SceneSpec {
        schema: SCHEMA_V1.to_string(),
        name: "Two-Bank ExRAM Probe".to_string(),
        profile: Some(AttributeProfile::Mmc5Exram8x8),
        width_tiles: 32,
        height_tiles: 30,
        reserved_font_tiles: 240,
        bg_palettes: [
            [15, 17, 33, 48],
            [15, 8, 39, 56],
            [15, 12, 28, 44],
            [15, 10, 41, 55],
        ],
        sprite_budget: None,
        tiles,
        next_frame_tiles: Vec::new(),
    }
}

/// CI check for #135 + #145:
/// - Compile `harbor_beacon.json` on SXROM 16x16 and MMC5 ExRAM mode 1, proving
///   pixel-exact parity across both boards on a conflict-free scene.
/// - Run side-by-side comparison on `harbor_beacon_exram.json` (with cross-16x16
///   8x8 palette boundaries and second-frame VBlank palette+tile updates), proving
///   0 attribute violations on MMC5 ExRAM mode 1, safe `$5104 = $02 -> write -> $01`
///   VBlank updates, and live Mode 2 fallback toggle.
/// - Verify 2-bank (Bank 0 + Bank 1) 8 KiB CHR-ROM tile addressing in MMC5 mode 1.
/// - Verify planted negative controls fail closed without touching creator outputs.
pub fn check() -> Result<(), String> {
    let work = RunDirectory::create(&std::env::temp_dir())?;
    let scene_file = work.0.join("harbor_beacon.json");
    let out_dir = work.0.join("out");
    fs::write(&scene_file, SAMPLE_SCENE).map_err(|e| e.to_string())?;

    let budget = compose_to_dir(&scene_file, &out_dir, true, None)?;
    let (rom_sha, measured_nmi, sx_anchor_rgb) = link_and_verify_scene(&out_dir)?;
    // Rewrite budget with measured VBlank cycles recorded distinctly from the estimate.
    compose_to_dir(&scene_file, &out_dir, true, Some(measured_nmi))?;

    let (w1, h1, _) =
        crate::save::png_decode(&fs::read(out_dir.join("preview.png")).map_err(|e| e.to_string())?)?;
    let (w4, h4, _) = crate::save::png_decode(
        &fs::read(out_dir.join("preview-grid-4x.png")).map_err(|e| e.to_string())?,
    )?;
    if (w1, h1) != (256, 240) || (w4, h4) != (1024, 960) {
        return Err(format!("scene previews wrong dimensions: {w1}x{h1}, {w4}x{h4}"));
    }

    // Conflict-free cross-mapper parity anchor: harbor_beacon.json must render
    // identically (0 differing pixels) on SXROM 16x16 and MMC5 ExRAM mode 1.
    let anchor_m5_dir = work.0.join("anchor_mmc5");
    let anchor_spec: SceneSpec = serde_json::from_str(SAMPLE_SCENE).map_err(|e| e.to_string())?;
    let anchor_m5 = compile_scene_with_profile(&anchor_spec, AttributeProfile::Mmc5Exram8x8)?;
    write_compiled_to_dir(&anchor_m5, &anchor_m5_dir, true, None)?;
    let (_anchor_m5_rep, m5_anchor_rgb) = link_and_verify_mmc5_scene(&anchor_m5_dir, &anchor_m5)?;
    if sx_anchor_rgb != m5_anchor_rgb {
        let diff = diff_rgb_pixels(&sx_anchor_rgb, &m5_anchor_rgb);
        return Err(format!(
            "conflict-free harbor_beacon differed between SXROM and MMC5 ExRAM mode 1 ({diff} px)"
        ));
    }

    // Side-by-side #145 comparison on harbor_beacon_exram.json.
    let exram_file = work.0.join("harbor_beacon_exram.json");
    fs::write(&exram_file, SAMPLE_EXRAM_SCENE).map_err(|e| e.to_string())?;
    let cmp_dir = work.0.join("compare");
    let cmp = compare_scene(&exram_file, Some(&cmp_dir))?;
    if cmp["baseline_16x16"]["raw_scene_rejected_for_conflicts"] != json!(true) {
        return Err("NC1 failed: sxrom-16x16 accepted a scene with 16x16 attribute conflicts".into());
    }
    let blocks = cmp["baseline_16x16"]["attribute_boundary_violations"]["conflicting_16x16_blocks"]
        .as_u64()
        .unwrap_or(0);
    let miscolored = cmp["baseline_16x16"]["attribute_boundary_violations"]["miscolored_opaque_pixels"]
        .as_u64()
        .unwrap_or(0);
    let rendered_diff = cmp["comparison"]["rendered_pixel_diff_sxrom_vs_mmc5"]
        .as_u64()
        .unwrap_or(0);
    if blocks == 0 || miscolored == 0 || rendered_diff != miscolored {
        return Err(format!(
            "unexpected #145 comparison metrics: blocks={blocks}, miscolored={miscolored}, rendered_diff={rendered_diff}"
        ));
    }

    // Verify 2-bank (Bank 0 + Bank 1) 8 KiB CHR-ROM tile selection on real MMC5 ROM.
    let two_bank_spec = build_two_bank_exram_scene();
    let two_bank_compiled =
        compile_scene_with_profile(&two_bank_spec, AttributeProfile::Mmc5Exram8x8)?;
    if two_bank_compiled.bank0_tiles != 16 || two_bank_compiled.bank1_tiles != 5 {
        return Err(format!(
            "two-bank probe split unexpected: bank0={}, bank1={}",
            two_bank_compiled.bank0_tiles, two_bank_compiled.bank1_tiles
        ));
    }
    let two_bank_dir = work.0.join("two_bank_mmc5");
    write_compiled_to_dir(&two_bank_compiled, &two_bank_dir, false, None)?;
    let (two_bank_rep, _) = link_and_verify_mmc5_scene(&two_bank_dir, &two_bank_compiled)?;
    if !two_bank_rep.frame1_exact {
        return Err("two-bank MMC5 ExRAM probe failed pixel parity".into());
    }

    // Snapshot existing output files to prove failed runs never clobber creator outputs.
    let sentinel_before = fs::read(out_dir.join("scene.inc")).map_err(|e| e.to_string())?;

    // Negative control 1 (SXROM): 16x16 attribute conflict (tile (14,10) pal 1 vs (15,10) pal 2).
    let mut bad_attr: SceneSpec = serde_json::from_str(SAMPLE_SCENE).map_err(|e| e.to_string())?;
    bad_attr.tiles[3].palette = 2;
    let bad_attr_path = work.0.join("bad_attr.json");
    fs::write(&bad_attr_path, serde_json::to_string(&bad_attr).unwrap()).unwrap();
    let err1 = compose_to_dir(&bad_attr_path, &out_dir, false, None)
        .expect_err("attribute conflict should fail");
    if !err1.contains("attribute conflict") || !err1.contains("(15, 10)") {
        return Err(format!("attribute conflict diagnostic missing detail: {err1}"));
    }

    // Negative control 2: out-of-range tile coordinate.
    let mut bad_coord: SceneSpec = serde_json::from_str(SAMPLE_SCENE).map_err(|e| e.to_string())?;
    bad_coord.tiles[0].x = 32;
    let bad_coord_path = work.0.join("bad_coord.json");
    fs::write(&bad_coord_path, serde_json::to_string(&bad_coord).unwrap()).unwrap();
    let err2 = compose_to_dir(&bad_coord_path, &out_dir, false, None)
        .expect_err("out-of-range tile should fail");
    if !err2.contains("(32, 4)") {
        return Err(format!("out-of-range diagnostic missing coordinate: {err2}"));
    }

    // Negative control 3: truncated input.
    let trunc_path = work.0.join("truncated.json");
    fs::write(&trunc_path, &SAMPLE_SCENE[..120]).unwrap();
    let err3 = compose_to_dir(&trunc_path, &out_dir, false, None)
        .expect_err("truncated JSON should fail");
    if !err3.contains("truncated or invalid") {
        return Err(format!("truncated diagnostic unexpected: {err3}"));
    }

    // Negative control 4 (MMC5): planted unsafe VBlank/blanking ExRAM write (forgets $5104 = $02).
    let exram_spec: SceneSpec =
        serde_json::from_str(SAMPLE_EXRAM_SCENE).map_err(|e| e.to_string())?;
    let exram_compiled = compile_scene_with_profile(&exram_spec, AttributeProfile::Mmc5Exram8x8)?;
    let unsafe_viewer = VIEWER_MMC5_INC.replacen(
        "    lda #$02\n    sta MMC5_EXRAM_MD",
        "    lda #$01\n    sta MMC5_EXRAM_MD",
        1,
    );
    if unsafe_viewer == VIEWER_MMC5_INC {
        return Err("failed to plant unsafe $5104=$01 ExRAM boot mutation".into());
    }
    let err4 = link_and_verify_mmc5_scene_with_source(
        &cmp_dir.join("mmc5-exram-8x8"),
        &exram_compiled,
        &unsafe_viewer,
    )
    .expect_err("NC4 failed: writing ExRAM in mode 1 during forced blanking must fail closed");
    if !err4.contains("ExRAM mode 2 upload/readback") {
        return Err(format!("NC4 diagnostic unexpected: {err4}"));
    }

    // Negative control 5 (MMC5): planted stuck-in-Mode-2 viewer (never restores $5104 = $01).
    let stuck_mode2_viewer = VIEWER_MMC5_INC.replacen(
        "    lda #$01\n    sta ZP_RENDER_EXMODE\n    sta MMC5_EXRAM_MD",
        "    lda #$02\n    sta ZP_RENDER_EXMODE\n    sta MMC5_EXRAM_MD",
        1,
    );
    if stuck_mode2_viewer == VIEWER_MMC5_INC {
        return Err("failed to plant stuck-in-mode-2 mutation".into());
    }
    let err5 = link_and_verify_mmc5_scene_with_source(
        &cmp_dir.join("mmc5-exram-8x8"),
        &exram_compiled,
        &stuck_mode2_viewer,
    )
    .expect_err("NC5 failed: leaving $5104 in mode 2 during rendering must fail closed");
    if !err5.contains("mode 2 instead of mode 1") {
        return Err(format!("NC5 diagnostic unexpected: {err5}"));
    }

    // Verify existing output files stayed 100% intact across all failures.
    let sentinel_after = fs::read(out_dir.join("scene.inc")).map_err(|e| e.to_string())?;
    if sentinel_before != sentinel_after {
        return Err("failed scene-compose runs modified existing creator output files".into());
    }

    println!(
        "  [PASS] Scene composer (#135/#145, render-parity): SXROM {} ({} tiles, NMI {} cyc), MMC5 ExRAM mode 1 {} (eliminated {} blocks/{} px, idle NMI {} cyc, 2nd-frame VBlank {} cyc, 2-bank {}+{} tiles), 5/5 negative controls intact",
        &rom_sha[..16],
        budget["tiles"]["unique_scene_tiles"],
        measured_nmi,
        &cmp["mmc5_exram_8x8"]["rom_sha256"].as_str().unwrap_or("")[..16],
        blocks,
        miscolored,
        cmp["mmc5_exram_8x8"]["idle_nmi_cycles"],
        cmp["mmc5_exram_8x8"]["measured_max_nmi_cycles"],
        two_bank_compiled.bank0_tiles,
        two_bank_compiled.bank1_tiles,
    );
    Ok(())
}

pub fn cmd(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("check") => check(),
        Some("compare") => {
            let scene = args.get(1).ok_or(
                "usage: tokens4nes-cli scene-compose compare <scene.json> [--out <dir>] [--json]",
            )?;
            let mut out: Option<PathBuf> = None;
            let mut as_json = false;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--out" => {
                        i += 1;
                        out = Some(PathBuf::from(args.get(i).ok_or("--out requires a directory")?));
                    }
                    "--json" => as_json = true,
                    other => return Err(format!("unknown scene-compose compare flag '{other}'")),
                }
                i += 1;
            }
            let report = compare_scene(Path::new(scene), out.as_deref())?;
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
                );
            } else {
                let b16 = &report["baseline_16x16"];
                let m5 = &report["mmc5_exram_8x8"];
                println!("Scene comparison ({}, render-parity):", report["scene_name"].as_str().unwrap_or(""));
                println!(
                    "  Baseline 16x16 (SXROM {}): {} conflicting blocks, {} tiles, {} miscolored px | PRG {} B, CHR-RAM {} B, ExRAM 0 B | max NMI {} cyc",
                    &b16["rom_sha256"].as_str().unwrap_or("")[..16],
                    b16["attribute_boundary_violations"]["conflicting_16x16_blocks"],
                    b16["attribute_boundary_violations"]["conflicting_tiles"],
                    b16["attribute_boundary_violations"]["miscolored_opaque_pixels"],
                    b16["prg_rom_bytes"],
                    b16["chr_ram_used_bytes"],
                    b16["measured_max_nmi_cycles"],
                );
                println!(
                    "  MMC5 ExRAM 8x8 (EWROM {}): 0 conflicts, 0 miscolored px | PRG {} B, CHR-ROM {}/8192 B, ExRAM {}/1024 B | idle NMI {} cyc, 2nd-frame VBlank {} cyc (late writes: {})",
                    &m5["rom_sha256"].as_str().unwrap_or("")[..16],
                    m5["prg_rom_bytes"],
                    m5["chr_rom_used_bytes"],
                    m5["exram_used_bytes"],
                    m5["idle_nmi_cycles"],
                    m5["measured_max_nmi_cycles"],
                    m5["late_ppu_writes"],
                );
            }
            Ok(())
        }
        Some("build") => {
            let scene = args.get(1).ok_or(
                "usage: tokens4nes-cli scene-compose build <scene.json> --out <dir> [--profile sxrom-16x16|mmc5-exram-8x8] [--grid] [--link]",
            )?;
            let mut out: Option<PathBuf> = None;
            let mut profile_override: Option<AttributeProfile> = None;
            let mut grid = false;
            let mut link = false;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--out" => {
                        i += 1;
                        out = Some(PathBuf::from(args.get(i).ok_or("--out requires a directory")?));
                    }
                    "--profile" => {
                        i += 1;
                        let p = args.get(i).ok_or("--profile requires sxrom-16x16 or mmc5-exram-8x8")?;
                        profile_override = Some(AttributeProfile::parse(p)?);
                    }
                    "--grid" => grid = true,
                    "--link" => link = true,
                    other => return Err(format!("unknown scene-compose flag '{other}'")),
                }
                i += 1;
            }
            let out_dir = out.ok_or("--out <dir> is required")?;
            let spec = load_scene_file(Path::new(scene))?;
            let profile = profile_override.unwrap_or_else(|| spec.profile.unwrap_or_default());
            let compiled = compile_scene_with_profile(&spec, profile)?;
            write_compiled_to_dir(&compiled, &out_dir, grid, None)?;
            if link {
                match profile {
                    AttributeProfile::Sxrom16x16 => {
                        let (sha, nmi, _) = link_and_verify_scene(&out_dir)?;
                        write_compiled_to_dir(&compiled, &out_dir, grid, Some(nmi))?;
                        println!(
                            "scene-compose linked SXROM ROM {} pixel-exact (measured worst NMI {} cyc)",
                            &sha[..16],
                            nmi
                        );
                    }
                    AttributeProfile::Mmc5Exram8x8 => {
                        let (rep, _) = link_and_verify_mmc5_scene(&out_dir, &compiled)?;
                        write_compiled_to_dir(&compiled, &out_dir, grid, Some(rep.max_nmi_cycles))?;
                        println!(
                            "scene-compose linked MMC5 EWROM ROM {} pixel-exact (idle NMI {} cyc, worst NMI {} cyc, late PPU writes: {})",
                            &rep.rom_sha256[..16],
                            rep.idle_nmi_cycles,
                            rep.max_nmi_cycles,
                            rep.late_ppu_writes
                        );
                    }
                }
            }
            println!("{}", fs::read_to_string(out_dir.join("summary.txt")).unwrap_or_default());
            Ok(())
        }
        _ => Err(
            "usage: tokens4nes-cli scene-compose <build <scene.json> --out <dir> [--profile sxrom-16x16|mmc5-exram-8x8] [--grid] [--link] | compare <scene.json> [--out <dir>] [--json] | check>"
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catches_exhausted_tile_slots_and_excess_colors() {
        let mut spec: SceneSpec = serde_json::from_str(SAMPLE_SCENE).unwrap();
        spec.reserved_font_tiles = 254; // leaves only 2 slots, sample needs >2
        let err = compile_scene(&spec).unwrap_err();
        assert!(err.contains("exhausted background tile slots"), "{err}");

        let mut bad_col: SceneSpec = serde_json::from_str(SAMPLE_SCENE).unwrap();
        bad_col.tiles[0].pixels[0] = "00040000".to_string();
        let err = compile_scene(&bad_col).unwrap_err();
        assert!(err.contains("invalid 2bpp color '4'"), "{err}");
    }

    #[test]
    fn mmc5_exram_allows_per_8x8_palettes_while_sxrom_rejects_16x16_conflicts() {
        let spec: SceneSpec = serde_json::from_str(SAMPLE_EXRAM_SCENE).unwrap();
        let sx_err = compile_scene_with_profile(&spec, AttributeProfile::Sxrom16x16).unwrap_err();
        assert!(sx_err.contains("attribute conflict"), "{sx_err}");

        let m5 = compile_scene_with_profile(&spec, AttributeProfile::Mmc5Exram8x8).unwrap();
        assert_eq!(m5.profile, AttributeProfile::Mmc5Exram8x8);
        assert!(m5.exram.is_some());
        assert!(m5.conflict_analysis.conflicting_16x16_blocks >= 4);
        assert!(m5.conflict_analysis.conflicting_tiles >= 5);
        assert!(m5.conflict_analysis.miscolored_pixels > 0);
        // Verify adjacent tiles (14,10) pal 1 and (15,10) pal 0 in the same 16x16 block keep distinct ExRAM palettes.
        let exram = m5.exram.unwrap();
        assert_eq!(exram[10 * 32 + 14] >> 6, 1);
        assert_eq!(exram[10 * 32 + 15] >> 6, 0);
        assert_eq!(exram[11 * 32 + 14] >> 6, 3);
        assert_eq!(exram[11 * 32 + 15] >> 6, 1);
        // Verify second-frame dirty updates capture palette+tile changes.
        assert_eq!(m5.dirty_updates.len(), 2);
        assert_eq!(m5.dirty_updates[0].palette, 1);
        assert_eq!(m5.dirty_updates[1].palette, 0);
    }

    #[test]
    fn mmc5_exram_enforces_8kib_two_bank_512_tile_limit() {
        // reserved_font_tiles = 255 -> 1 bank0 slot (blank) + 256 bank1 slots = 257 max unique tiles.
        let mut spec = build_two_bank_exram_scene();
        spec.reserved_font_tiles = 255;
        spec.tiles.clear();
        for idx in 0usize..257 {
            let v = idx + 1;
            let row0 = format!(
                "{}{}{}{}{}{}{}{}",
                (v & 1),
                ((v >> 1) & 1),
                ((v >> 2) & 1),
                ((v >> 3) & 1),
                ((v >> 4) & 1),
                ((v >> 5) & 1),
                ((v >> 6) & 1),
                ((v >> 7) & 1)
            );
            let row1 = format!("{}0000000", (v >> 8) & 1);
            spec.tiles.push(TilePlacement {
                x: (idx % 32) as u8,
                y: (idx / 32) as u8,
                palette: (idx % 4) as u8,
                pixels: vec![
                    row0,
                    row1,
                    "00000000".into(),
                    "00000000".into(),
                    "00000000".into(),
                    "00000000".into(),
                    "00000000".into(),
                    "00000000".into(),
                ],
            });
        }
        // 257 non-blank tiles + 1 blank tile = 258 > 257 max slots -> must fail closed!
        let err = compile_scene_with_profile(&spec, AttributeProfile::Mmc5Exram8x8).unwrap_err();
        assert!(err.contains("exhausted background tile slots"), "{err}");

        // Pop 1 tile -> 256 non-blank + 1 blank = 257 slots -> compiles cleanly across Bank 0 + Bank 1!
        spec.tiles.pop();
        let ok = compile_scene_with_profile(&spec, AttributeProfile::Mmc5Exram8x8).unwrap();
        assert_eq!(ok.bank0_tiles, 1);
        assert_eq!(ok.bank1_tiles, 256);
    }

    #[test]
    fn mmc5_exram_bank_bit_flip_changes_reconstructed_pixels() {
        let spec = build_two_bank_exram_scene();
        let compiled = compile_scene_with_profile(&spec, AttributeProfile::Mmc5Exram8x8).unwrap();
        let bank0_chr: Vec<u8> = compiled.unique_tiles[..compiled.bank0_tiles]
            .iter()
            .flatten()
            .copied()
            .collect();
        let bank1_chr: Vec<u8> = compiled.unique_tiles[compiled.bank0_tiles..]
            .iter()
            .flatten()
            .copied()
            .collect();
        let exram = compiled.exram.unwrap();
        let baseline = reconstruct_rgb24_exram(
            compiled.tile_base,
            &bank0_chr,
            &bank1_chr,
            &compiled.nametable,
            &exram,
            &compiled.palettes,
        )
        .unwrap();
        // Flip palette bits on tile (2, 2) in ExRAM and confirm reconstruction changes.
        let mut flipped = exram;
        flipped[2 * 32 + 2] ^= 0xC0;
        let altered = reconstruct_rgb24_exram(
            compiled.tile_base,
            &bank0_chr,
            &bank1_chr,
            &compiled.nametable,
            &flipped,
            &compiled.palettes,
        )
        .unwrap();
        assert!(diff_rgb_pixels(&baseline, &altered) > 0);
    }
}
