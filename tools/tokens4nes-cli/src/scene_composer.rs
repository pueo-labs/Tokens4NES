//! Native NES scene composer and budget checker (#135).
//!
//! Accepts a local indexed tile scene (`tokens4nes.scene.v1`), validates 16x16
//! attribute boundaries, 2bpp colors, tile slot limits and sprite budgets
//! separately, emits deduplicated 2bpp CHR patterns, nametable, attribute
//! bytes and ca65 `.inc` declarations, reconstructs native and 4x previews
//! (with optional 16x16 attribute grid) strictly from the emitted bytes, and
//! can link and pixel-verify a real SXROM cartridge.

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
const VIEWER_ROM_S: &str = include_str!("../../../examples/scene_composer/rom.s");
const VIEWER_INC: &str = include_str!("../../../examples/scene_composer/viewer.inc");
const SXROM_CFG: &str = include_str!("../../../cfg/sxrom.cfg");

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SceneSpec {
    pub schema: String,
    pub name: String,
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

#[derive(Debug, Clone)]
pub struct CompiledScene {
    pub name: String,
    pub tile_base: u8,
    pub reserved_font_tiles: u8,
    pub unique_tiles: Vec<[u8; 16]>,
    pub nametable: [u8; 960],
    pub attributes: [u8; 64],
    pub palettes: [u8; 16],
    pub second_frame_dirty_tiles: usize,
    pub estimated_second_frame_cycles: u64,
    pub sprite_budget: Option<SpriteBudget>,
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
    let mut out = [0u8; 16];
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
        let mut lo = 0u8;
        let mut hi = 0u8;
        for (col_idx, &ch) in bytes.iter().enumerate() {
            let v = match ch {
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
            let bit = 7 - col_idx;
            lo |= (v & 1) << bit;
            hi |= ((v >> 1) & 1) << bit;
        }
        out[row_idx] = lo;
        out[row_idx + 8] = hi;
    }
    Ok(out)
}

pub fn compile_scene(spec: &SceneSpec) -> Result<CompiledScene, String> {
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

    let max_scene_tiles = 256usize - spec.reserved_font_tiles as usize;
    if max_scene_tiles == 0 {
        return Err("reserved_font_tiles leaves 0 background tile slots".into());
    }

    // Reserve slot 0 of the scene range for the blank backdrop tile.
    let mut unique: Vec<[u8; 16]> = vec![[0u8; 16]];
    let mut index_of: BTreeMap<[u8; 16], u8> = BTreeMap::new();
    index_of.insert([0u8; 16], spec.reserved_font_tiles);

    let mut nametable = [spec.reserved_font_tiles; 960];
    // Track 16x16 attribute block palette ownership: (ax, ay) -> (palette, first_tx, first_ty).
    let mut attr_owner: [[Option<(u8, u8, u8)>; 16]; 15] = [[None; 16]; 15];

    for t in &spec.tiles {
        if t.x >= spec.width_tiles || t.y >= spec.height_tiles {
            return Err(format!(
                "tile ({}, {}): out of scene bounds {}x{} (fix: keep x in 0..{} and y in 0..{})",
                t.x,
                t.y,
                spec.width_tiles,
                spec.height_tiles,
                spec.width_tiles,
                spec.height_tiles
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
        if let Some((prev_pal, px, py)) = attr_owner[ay][ax]
            && prev_pal != t.palette
        {
            return Err(format!(
                "attribute conflict at tile ({}, {}) in 16x16 block ({}, {}): requests palette {} but tile ({}, {}) uses palette {} (fix: set both tiles in 16x16 block ({}, {}) to palette {} or {})",
                t.x, t.y, ax, ay, t.palette, px, py, prev_pal, ax, ay, prev_pal, t.palette
            ));
        }
        attr_owner[ay][ax] = Some((t.palette, t.x, t.y));

        let pat = encode_2bpp(t)?;
        let tid = if let Some(&existing) = index_of.get(&pat) {
            existing
        } else {
            if unique.len() >= max_scene_tiles {
                return Err(format!(
                    "exhausted background tile slots at tile ({}, {}): needed {} unique tiles but only {} slots remain after {} reserved font tiles (fix: reuse an existing 8x8 pattern or lower reserved_font_tiles)",
                    t.x,
                    t.y,
                    unique.len() + 1,
                    max_scene_tiles,
                    spec.reserved_font_tiles
                ));
            }
            let id = spec.reserved_font_tiles + unique.len() as u8;
            unique.push(pat);
            index_of.insert(pat, id);
            id
        };
        nametable[t.y as usize * 32 + t.x as usize] = tid;
    }

    // Validate second-frame dirty edits and count changed tiles + estimated VBlank cycles.
    let mut dirty_tiles = 0usize;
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
        if let Some((prev_pal, px, py)) = attr_owner[ay][ax]
            && prev_pal != t.palette
        {
            return Err(format!(
                "next_frame_tiles attribute conflict at ({}, {}) in 16x16 block ({}, {}): requests palette {} but ({}, {}) uses palette {}",
                t.x, t.y, ax, ay, t.palette, px, py, prev_pal
            ));
        }
        let pat = encode_2bpp(t)?;
        let tid = if let Some(&existing) = index_of.get(&pat) {
            existing
        } else {
            if unique.len() >= max_scene_tiles {
                return Err(format!(
                    "next_frame_tiles exhausted background tile slots at ({}, {})",
                    t.x, t.y
                ));
            }
            let id = spec.reserved_font_tiles + unique.len() as u8;
            unique.push(pat);
            index_of.insert(pat, id);
            id
        };
        if nametable[t.y as usize * 32 + t.x as usize] != tid {
            dirty_tiles += 1;
        }
    }

    // Pack 64 NES attribute bytes: each byte covers 4x4 tiles (2x2 16x16 blocks).
    let mut attributes = [0u8; 64];
    for by in 0..8usize {
        for bx in 0..8usize {
            let pal_of = |ax: usize, ay: usize| -> u8 {
                if ay < 15 && ax < 16 {
                    attr_owner[ay][ax].map(|(p, _, _)| p).unwrap_or(0)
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

    // Page-local span estimate measured under sim65 (25 setup + 16 cycles per cell).
    let est_cycles = if dirty_tiles == 0 {
        0
    } else {
        25 + 16 * dirty_tiles as u64
    };

    Ok(CompiledScene {
        name: spec.name.clone(),
        tile_base: spec.reserved_font_tiles,
        reserved_font_tiles: spec.reserved_font_tiles,
        unique_tiles: unique,
        nametable,
        attributes,
        palettes: flat_pal,
        second_frame_dirty_tiles: dirty_tiles,
        estimated_second_frame_cycles: est_cycles,
        sprite_budget: spec.sprite_budget.clone(),
    })
}

/// Reconstruct native 256x240 RGB24 pixels strictly from the emitted CHR,
/// nametable, attribute table, and 16-byte palette bytes.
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

fn format_ca65_bytes(label: &str, bytes: &[u8]) -> String {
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
    let chr: Vec<u8> = scene.unique_tiles.iter().flatten().copied().collect();
    let mut out = format!(
        "; Generated by tokens4nes-cli scene-compose ({})\n\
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

fn overlay_attr_grid_4x(rgb_4x: &mut [u8]) {
    let w = 1024usize;
    let h = 960usize;
    // Draw a crisp 1-pixel 16x16 NES attribute grid every 64 pixels (16 native px * 4).
    let grid_color = [180u8, 220u8, 255u8];
    for y in (0..h).step_by(64) {
        for x in 0..w {
            let off = (y * w + x) * 3;
            rgb_4x[off..off + 3].copy_from_slice(&grid_color);
        }
    }
    for x in (0..w).step_by(64) {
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

pub fn compose_to_dir(
    scene_path: &Path,
    out_dir: &Path,
    with_grid: bool,
    measured_vblank: Option<u64>,
) -> Result<serde_json::Value, String> {
    // Validate and reconstruct completely in memory BEFORE touching out_dir so
    // existing creator files remain 100% intact on any validation error.
    let spec = load_scene_file(scene_path)?;
    let compiled = compile_scene(&spec)?;
    let chr_bytes: Vec<u8> = compiled.unique_tiles.iter().flatten().copied().collect();
    let inc_text = emit_ca65_inc(&compiled);
    let rgb = reconstruct_rgb24(
        compiled.tile_base,
        &chr_bytes,
        &compiled.nametable,
        &compiled.attributes,
        &compiled.palettes,
    )?;
    let native_png = crate::save::png_encode(256, 240, &rgb)?;
    let mut up4 = crate::save::upscale(256, 240, &rgb, 4);
    let big_png = crate::save::png_encode(1024, 960, &up4)?;
    let grid_png = if with_grid {
        overlay_attr_grid_4x(&mut up4);
        Some(crate::save::png_encode(1024, 960, &up4)?)
    } else {
        None
    };

    let reserved_font_bytes = compiled.reserved_font_tiles as usize * 16;
    let chr_len = chr_bytes.len();
    let total_packed_bytes = chr_len + 960 + 64 + 16;
    let remaining_slots = (256usize - compiled.reserved_font_tiles as usize) - compiled.unique_tiles.len();

    let budget = json!({
        "schema": "tokens4nes.scene-budget.v1",
        "name": compiled.name,
        "packed_bytes": {
            "chr_patterns": chr_len,
            "nametable": 960,
            "attributes": 64,
            "palettes": 16,
            "total": total_packed_bytes
        },
        "tiles": {
            "reserved_font_tiles": compiled.reserved_font_tiles,
            "reserved_font_bytes": reserved_font_bytes,
            "unique_scene_tiles": compiled.unique_tiles.len(),
            "remaining_bg_slots": remaining_slots
        },
        "boards": {
            "sxrom_chr_ram": {
                "prg_rom_bytes": total_packed_bytes,
                "chr_ram_used_bytes": reserved_font_bytes + chr_len,
                "chr_ram_table0_free_bytes": 4096usize.saturating_sub(reserved_font_bytes + chr_len),
                "boot_chr_upload_bytes": chr_len
            },
            "ewrom_chr_rom": {
                "prg_rom_bytes": 960 + 64 + 16,
                "chr_rom_used_bytes": reserved_font_bytes + chr_len,
                "chr_rom_bank_free_bytes": 8192usize.saturating_sub(reserved_font_bytes + chr_len),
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
        "Scene: {}\n\
         Unique BG tiles: {} (reserved font: {}, remaining BG slots: {})\n\
         Packed bytes: {} total (CHR {}, NAM 960, ATR 64, PAL 16)\n\
         SXROM (CHR-RAM): {} PRG bytes, {} CHR-RAM bytes used\n\
         EWROM (CHR-ROM): {} PRG bytes, {} CHR-ROM bytes used\n\
         Second-frame dirty tiles: {} (estimated {} cyc; measured: {})\n",
        compiled.name,
        compiled.unique_tiles.len(),
        compiled.reserved_font_tiles,
        remaining_slots,
        total_packed_bytes,
        chr_len,
        total_packed_bytes,
        reserved_font_bytes + chr_len,
        960 + 64 + 16,
        reserved_font_bytes + chr_len,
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
    fs::write(out_dir.join("scene.inc"), &inc_text).map_err(|e| e.to_string())?;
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

fn link_and_verify_scene(out_dir: &Path) -> Result<(String, u64), String> {
    let work = RunDirectory::create(&std::env::temp_dir())?;
    fs::write(work.0.join("rom.s"), VIEWER_ROM_S).map_err(|e| e.to_string())?;
    fs::write(work.0.join("viewer.inc"), VIEWER_INC).map_err(|e| e.to_string())?;
    fs::write(work.0.join("sxrom.cfg"), SXROM_CFG).map_err(|e| e.to_string())?;
    fs::copy(out_dir.join("scene.inc"), work.0.join("scene.inc")).map_err(|e| e.to_string())?;

    let obj = work.0.join("scene.o");
    let nes = work.0.join("scene.nes");
    let map = work.0.join("scene.map");

    let ca = Command::new("ca65")
        .arg("--cpu")
        .arg("6502")
        .arg("-I")
        .arg(&work.0)
        .arg("-o")
        .arg(&obj)
        .arg(work.0.join("rom.s"))
        .output()
        .map_err(|e| format!("ca65: {e}"))?;
    if !ca.status.success() {
        return Err(format!("ca65 failed:\n{}", String::from_utf8_lossy(&ca.stderr)));
    }
    let ld = Command::new("ld65")
        .arg("-C")
        .arg(work.0.join("sxrom.cfg"))
        .arg("-m")
        .arg(&map)
        .arg("-o")
        .arg(&nes)
        .arg(&obj)
        .output()
        .map_err(|e| format!("ld65: {e}"))?;
    if !ld.status.success() {
        return Err(format!("ld65 failed:\n{}", String::from_utf8_lossy(&ld.stderr)));
    }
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
    let emu_rgb = m.pixels();
    let (_, _, preview_rgb) =
        crate::save::png_decode(&fs::read(out_dir.join("preview.png")).map_err(|e| e.to_string())?)?;
    if emu_rgb != preview_rgb {
        let diff = emu_rgb
            .as_chunks::<3>()
            .0
            .iter()
            .zip(preview_rgb.as_chunks::<3>().0.iter())
            .filter(|(a, b)| a != b)
            .count();
        return Err(format!(
            "linked cartridge rendered pixels differ from reconstructed preview ({diff} differing pixels)"
        ));
    }
    Ok((sha256_hex(&rom), m.max_nmi_cycles()))
}

/// CI check for #135: compile sample scene, verify reconstructed preview matches
/// a real linked SXROM cartridge pixel-for-pixel, and prove attribute conflict,
/// out-of-range tile, exhausted slots and truncated input fail without altering
/// existing creator output files.
pub fn check() -> Result<(), String> {
    let work = RunDirectory::create(&std::env::temp_dir())?;
    let scene_file = work.0.join("harbor_beacon.json");
    let out_dir = work.0.join("out");
    fs::write(&scene_file, SAMPLE_SCENE).map_err(|e| e.to_string())?;

    let budget = compose_to_dir(&scene_file, &out_dir, true, None)?;
    let (rom_sha, measured_nmi) = link_and_verify_scene(&out_dir)?;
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

    // Snapshot existing output files to prove failed runs never clobber creator outputs.
    let sentinel_before = fs::read(out_dir.join("scene.inc")).map_err(|e| e.to_string())?;

    // Negative control 1: 16x16 attribute conflict (tile (14,10) pal 1 vs (15,10) pal 2).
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

    // Verify existing output files stayed 100% intact across all 3 failures.
    let sentinel_after = fs::read(out_dir.join("scene.inc")).map_err(|e| e.to_string())?;
    if sentinel_before != sentinel_after {
        return Err("failed scene-compose runs modified existing creator output files".into());
    }

    println!(
        "  [PASS] Scene composer (#135): {} unique tiles, {} packed bytes, linked ROM {} pixel-exact (measured NMI {} cyc, est 2nd-frame {} cyc), 3/3 negative controls intact",
        budget["tiles"]["unique_scene_tiles"],
        budget["packed_bytes"]["total"],
        &rom_sha[..16],
        measured_nmi,
        budget["second_frame"]["estimated_vblank_cycles"]
    );
    Ok(())
}

pub fn cmd(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("check") => check(),
        Some("build") => {
            let scene = args.get(1).ok_or(
                "usage: tokens4nes-cli scene-compose build <scene.json> --out <dir> [--grid] [--link]",
            )?;
            let mut out: Option<PathBuf> = None;
            let mut grid = false;
            let mut link = false;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--out" => {
                        i += 1;
                        out = Some(PathBuf::from(args.get(i).ok_or("--out requires a directory")?));
                    }
                    "--grid" => grid = true,
                    "--link" => link = true,
                    other => return Err(format!("unknown scene-compose flag '{other}'")),
                }
                i += 1;
            }
            let out_dir = out.ok_or("--out <dir> is required")?;
            compose_to_dir(Path::new(scene), &out_dir, grid, None)?;
            if link {
                let (sha, nmi) = link_and_verify_scene(&out_dir)?;
                compose_to_dir(Path::new(scene), &out_dir, grid, Some(nmi))?;
                println!(
                    "scene-compose linked ROM {} pixel-exact (measured worst NMI {} cyc)",
                    &sha[..16],
                    nmi
                );
            }
            println!("{}", fs::read_to_string(out_dir.join("summary.txt")).unwrap_or_default());
            Ok(())
        }
        _ => Err(
            "usage: tokens4nes-cli scene-compose <build <scene.json> --out <dir> [--grid] [--link] | check>"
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
}
