//! Experiment E2 for issue #77: time a native 6502 stroke-program rasterizer.
//!
//! Every held-out Quick Draw drawing from E1 is quantized to the strokes-5bit-cap64
//! program, packed into its byte format, and rasterized on the 6502 by
//! `test/raster/stroke_raster.inc` inside a harness linked with the real SXROM and
//! MMC5 linker configs. The harness runs in the Rust NES emulator with NMI and
//! rendering on, then uploads the tiles and nametable rows in vblank. The driver checks
//! the 6502 output pixel for pixel against the host reference rasterizer and reports
//! measured cycles, tiles, upload frames and seconds.
use crate::graphics_ceiling::{self as gc, Canvas, Drawing, SIDE};
use crate::nes2::sha256_hex;
use crate::nes_emu::{NTSC_CLOCK_HZ, RunConfig, RunResult, run_nes_image};
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::Path, path::PathBuf, process::Command};

pub(crate) mod controls;

const BITS: u32 = 5;
const CAP: usize = 64;
const INK: u8 = 3;
/// NMI duration the bench sizes its upload batch for: the repository's planning
/// figure, below the 2,273-cycle NTSC vblank (docs/math.md).
const NMI_PLAN: u64 = 2_200;
const VBLANK: u64 = 2_273;
const FRAME_CYCLES: f64 = 29_780.5;
/// Per-NMI cycles the emulator does not put in its phase counters: the interrupt
/// entry (7) and the OAM DMA stall (513). The harness does one DMA per NMI.
const NMI_UNCOUNTED: u64 = 7 + 513;
const FAST_BUDGET_S: f64 = 10.0;

// PRG-RAM layout, mirrored from test/raster/raster_body.inc and stroke_raster.inc.
const PROG: usize = 0x0000;
const TILES: usize = 0x0080;
const OVF: usize = 0x0081;
const DRAWN: usize = 0x0082;
const FRAMES: usize = 0x0083;
const K: usize = 0x0084;
const F_DRAW: usize = 0x0085;
const F_UPLOAD: usize = 0x0087;
const F_END: usize = 0x0088;
const MAP: usize = 0x0100;
const CHR: usize = 0x0C00;
const DONE: usize = 0x1FFF;
/// Drawing area in nametable 0: columns 8..23, rows 7..22.
const NT_COL: usize = 8;
const NT_ROW: usize = 7;

/// Pixel coordinate of a 5-bit coordinate: bin center 8q+4 scaled into the 104 px box.
pub(crate) fn scale5(q: u8) -> u8 {
    ((u32::from(q) * 8 + 4) * 104 / 256) as u8
}

/// Pack a quantized drawing (bin-center coordinates from `gc::quantize`) into the
/// E1 byte format: a point count, then pen, x, y (1 + 5 + 5 bits) per point, MSB first.
pub(crate) fn encode(drawing: &Drawing) -> Result<Vec<u8>, String> {
    let n: usize = drawing.iter().map(Vec::len).sum();
    if n == 0 || n > CAP {
        return Err(format!("program has {n} points, expected 1..={CAP}"));
    }
    let mut out = vec![n as u8];
    let (mut acc, mut used) = (0u32, 0u32);
    let mut push = |v: u32, bits: u32, out: &mut Vec<u8>| {
        acc = (acc << bits) | v;
        used += bits;
        while used >= 8 {
            used -= 8;
            out.push((acc >> used) as u8);
            acc &= (1 << used) - 1;
        }
    };
    for stroke in drawing {
        for (i, &(x, y)) in stroke.iter().enumerate() {
            let q = |v: u8| u32::from(v >> (8 - BITS));
            push(u32::from(i == 0), 1, &mut out);
            push(q(x), BITS, &mut out);
            push(q(y), BITS, &mut out);
        }
    }
    if used > 0 {
        out.push((acc << (8 - used)) as u8);
    }
    Ok(out)
}

/// Unpack a program into (starts a stroke, qx, qy) per point.
pub(crate) fn decode(bytes: &[u8]) -> Result<Vec<(bool, u8, u8)>, String> {
    let n = usize::from(*bytes.first().ok_or("empty program")?);
    if bytes.len() != 1 + (n * 11).div_ceil(8) {
        return Err(format!("program of {n} points has {} bytes", bytes.len()));
    }
    let bit = |i: usize| (bytes[1 + i / 8] >> (7 - i % 8)) & 1;
    let field = |at: usize| (0..5).fold(0u8, |v, k| (v << 1) | bit(at + k));
    Ok((0..n)
        .map(|p| (bit(p * 11) == 1, field(p * 11 + 1), field(p * 11 + 6)))
        .collect())
}

/// The 6502 line loop in host form: major axis every step, minor axis when the
/// shifted error byte v is below T1. Returns the number of plot operations.
/// Panics if v would leave a byte, which the exhaustive test rules out.
pub(crate) fn line_model(canvas: &mut [u8], (x0, y0): (u8, u8), (x1, y1): (u8, u8)) -> usize {
    let (dx, dy) = (i32::from(x1) - i32::from(x0), i32::from(y1) - i32::from(y0));
    let (ax, ay) = (dx.unsigned_abs() as u8, dy.unsigned_abs() as u8);
    let (sx, sy) = (dx.signum(), dy.signum());
    let ymajor = ay > ax;
    let (major, minor) = if ymajor { (ay, ax) } else { (ax, ay) };
    let t1 = (major / 2).checked_add(minor).and_then(|t| t.checked_add(1)).unwrap();
    let mmm = major - minor;
    let (mut x, mut y, mut v) = (i32::from(x0), i32::from(y0), major);
    let mut plot = |x: i32, y: i32| canvas[y as usize * SIDE + x as usize] = INK;
    plot(x, y);
    for _ in 0..major {
        let step_minor = v < t1;
        v = if step_minor { v.checked_add(mmm).unwrap() } else { v.checked_sub(minor).unwrap() };
        if ymajor {
            y += sy;
            x += if step_minor { sx } else { 0 };
        } else {
            x += sx;
            y += if step_minor { sy } else { 0 };
        }
        plot(x, y);
    }
    usize::from(major) + 1
}

/// Host model of rs_draw: decode, scale, center, draw. Returns the canvas and plots.
pub(crate) fn raster_model(bytes: &[u8]) -> Result<(Canvas, usize), String> {
    let points = decode(bytes)?;
    if !points.first().is_some_and(|p| p.0) {
        return Err("first point must start a stroke".into());
    }
    let s: Vec<(bool, u8, u8)> = points.iter().map(|&(pen, x, y)| (pen, scale5(x), scale5(y))).collect();
    let mx = s.iter().map(|p| p.1).max().unwrap();
    let my = s.iter().map(|p| p.2).max().unwrap();
    let (ox, oy) = ((127 - mx) / 2, (127 - my) / 2);
    let mut canvas = vec![0; SIDE * SIDE];
    let mut plots = 0;
    let mut prev = (0, 0);
    for &(pen, x, y) in &s {
        let p = (x + ox, y + oy);
        plots += line_model(&mut canvas, if pen { p } else { prev }, p);
        prev = p;
    }
    Ok((canvas, plots))
}

/// One bit plane row byte of the 8x8 cell (cx, cy).
fn cell_rows(canvas: &[u8], cx: usize, cy: usize) -> [u8; 8] {
    std::array::from_fn(|r| {
        (0..8).fold(0u8, |b, c| (b << 1) | u8::from(canvas[(cy * 8 + r) * SIDE + cx * 8 + c] != 0))
    })
}

/// Distinct nonblank 8x8 tiles of a canvas.
pub(crate) fn unique_tiles(canvas: &[u8]) -> usize {
    let mut set = BTreeSet::new();
    for cy in 0..16 {
        for cx in 0..16 {
            let t = cell_rows(canvas, cx, cy);
            if t != [0; 8] {
                set.insert(t);
            }
        }
    }
    set.len()
}

/// Rebuild a 128x128 canvas from a 16x16 tile map and 2 bpp CHR (tile i at 16 i).
/// Returns an error if a tile's planes differ or a pixel is not color 0 or 3.
pub(crate) fn compose(map: &[u8], chr: &[u8]) -> Result<Canvas, String> {
    let mut canvas = vec![0; SIDE * SIDE];
    for (cell, &tile) in map.iter().enumerate().take(256) {
        let t = usize::from(tile);
        let (cx, cy) = (cell % 16, cell / 16);
        for r in 0..8 {
            let (p0, p1) = (chr[t * 16 + r], chr[t * 16 + 8 + r]);
            if p0 != p1 {
                return Err(format!("tile {t} row {r} planes differ"));
            }
            for c in 0..8 {
                canvas[(cy * 8 + r) * SIDE + cx * 8 + c] = if p0 >> (7 - c) & 1 == 1 { INK } else { 0 };
            }
        }
    }
    Ok(canvas)
}

fn diff_count(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b).filter(|(x, y)| x != y).count()
}

struct Harness {
    label: &'static str,
    image: Vec<u8>,
    sha: String,
    chr_ram: bool,
}

fn link(repo: &Path, work: &Path, mapper: &str, label: &'static str, chr_ram: bool) -> Result<Harness, String> {
    fs::create_dir_all(work).map_err(|e| format!("mkdir {}: {e}", work.display()))?;
    let src = repo.join(format!("test/raster/raster_{mapper}.s"));
    let obj = work.join(format!("raster_{mapper}.o"));
    let rom = work.join(format!("raster_{mapper}.nes"));
    let run = |cmd: &mut Command, what: &str| -> Result<(), String> {
        let ok = cmd.current_dir(repo).status().map_err(|e| format!("{what} failed: {e}"))?;
        if ok.success() { Ok(()) } else { Err(format!("{what} failed on {}", src.display())) }
    };
    run(Command::new("ca65").args(["-g", "-t", "none", "-I"]).arg(repo).arg(&src).arg("-o").arg(&obj), "ca65")?;
    run(
        Command::new("ld65").arg("-C").arg(repo.join(format!("cfg/{mapper}.cfg"))).arg(&obj).arg("-o").arg(&rom),
        "ld65",
    )?;
    let image = fs::read(&rom).map_err(|e| e.to_string())?;
    Ok(Harness { label, sha: sha256_hex(&image), image, chr_ram })
}

/// Measured outcome of one drawing on one harness.
#[derive(Clone, Debug, Default)]
struct Sample {
    draw: u64,
    finish: u64,
    nmi_compute: u64,
    upload_wall: u64,
    upload_nmi: u64,
    frames: u64,
    tiles: usize,
    drawn: usize,
    max_nmi: u64,
}

impl Harness {
    fn run(&self, program: &[u8], k: u8) -> Result<(Sample, RunResult), String> {
        let mut sram = vec![0u8; 0x8000];
        sram[PROG..PROG + program.len()].copy_from_slice(program);
        sram[K] = k;
        let res = run_nes_image(&self.image, RunConfig { sram_in: Some(sram), max_frames: 1200, ..Default::default() })?;
        let ram = &res.prg_ram;
        if ram[DONE] != 0xA5 {
            return Err(format!("{}: harness did not finish within 1200 frames", self.label));
        }
        if ram[OVF] != 0 {
            return Err(format!("{}: tile overflow", self.label));
        }
        let ph = &res.phase_cycles;
        let nmis = |a: usize, b: usize| u64::from(ram[b].wrapping_sub(ram[a])) * NMI_UNCOUNTED;
        let s = Sample {
            draw: ph[1],
            finish: ph[2],
            nmi_compute: ph[9] + ph[10] + nmis(F_DRAW, F_UPLOAD),
            upload_nmi: ph[11] + nmis(F_UPLOAD, F_END),
            upload_wall: ph[3] + ph[11] + nmis(F_UPLOAD, F_END),
            frames: u64::from(ram[FRAMES]),
            tiles: usize::from(ram[TILES]),
            drawn: usize::from(ram[DRAWN]),
            max_nmi: res.max_nmi_cyc,
        };
        Ok((s, res))
    }

    /// Check the run's output against the reference: PRG-RAM tile map and CHR, and
    /// on CHR-RAM boards the PPU pattern table and nametable after the upload.
    fn check(&self, res: &RunResult, reference: &[u8], s: &Sample) -> Result<(), String> {
        let ram = &res.prg_ram;
        let map = &ram[MAP..MAP + 256];
        let chr = &ram[CHR..CHR + 4096];
        if map.iter().any(|&t| usize::from(t) > s.tiles) {
            return Err(format!("{}: map names a tile above {}", self.label, s.tiles));
        }
        let mut tiles = BTreeSet::new();
        for t in 1..=s.tiles {
            let rows: [u8; 16] = chr[t * 16..t * 16 + 16].try_into().unwrap();
            if rows == [0; 16] || !tiles.insert(rows) {
                return Err(format!("{}: final tile {t} is blank or duplicated", self.label));
            }
        }
        let mut padded = chr.to_vec();
        padded[..16].fill(0);
        let got = compose(map, &padded)?;
        let d = diff_count(&got, reference);
        if d != 0 {
            return Err(format!("{}: PRG-RAM output differs from reference in {d} pixels", self.label));
        }
        let want = unique_tiles(reference);
        if s.tiles != want {
            return Err(format!("{}: {} tiles, reference has {want} distinct nonblank", self.label, s.tiles));
        }
        let nt: Vec<u8> = (0..256)
            .map(|c| res.nametable[(NT_ROW + c / 16) * 32 + NT_COL + c % 16])
            .collect();
        if nt != map {
            return Err(format!("{}: PPU nametable differs from the tile map", self.label));
        }
        if self.chr_ram {
            let ppu = compose(&nt, &res.bg_patterns)?;
            let d = diff_count(&ppu, reference);
            if d != 0 {
                return Err(format!("{}: PPU image differs from reference in {d} pixels", self.label));
            }
        }
        Ok(())
    }
}

fn summary(v: &[f64]) -> Value {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let n = s.len();
    let median = if n % 2 == 1 { s[n / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2.0 };
    let r = |x: f64| (x * 1000.0).round() / 1000.0;
    json!({
        "mean": r(s.iter().sum::<f64>() / n as f64),
        "median": r(median),
        "p95": r(s[((n as f64 * 0.95).ceil() as usize).saturating_sub(1).min(n - 1)]),
        "max": r(s[n - 1]),
    })
}

struct Item {
    word: &'static str,
    index: usize,
    program: Vec<u8>,
    reference: Canvas,
    points: usize,
    plots: usize,
    ink: usize,
}

fn items(dir: &Path, limit: Option<usize>) -> Result<Vec<Item>, String> {
    gc::fetch(dir)?;
    let mut out = Vec::new();
    for (word, _, len, sha) in gc::rows() {
        let drawings = gc::load(dir, word, len, sha)?;
        for i in gc::HELD {
            let p = gc::quantize(&drawings[i].1, BITS, CAP);
            let program = encode(&p.drawing)?;
            if program.len() != p.bytes {
                return Err(format!("{word} {i}: {} bytes packed, E1 counts {}", program.len(), p.bytes));
            }
            let reference = gc::rasterize(&p.drawing);
            let (model, plots) = raster_model(&program)?;
            if model != reference {
                return Err(format!("{word} {i}: host 6502 model differs from reference"));
            }
            let ink = reference.iter().filter(|&&v| v != 0).count();
            out.push(Item { word, index: i, program, reference, points: p.points, plots, ink });
        }
    }
    if let Some(n) = limit {
        out.truncate(n);
    }
    Ok(out)
}

pub fn run(args: &[String]) -> Result<(), String> {
    crate::holdout::check()?;
    let repo = std::env::current_dir().map_err(|e| e.to_string())?;
    let (mut dir, mut out, mut work, mut limit) = (None, None, None, None);
    let mut i = 0;
    while i < args.len() {
        let next = || args.get(i + 1).cloned().ok_or(format!("{} needs a value", args[i]));
        match args[i].as_str() {
            "--out" => out = Some(PathBuf::from(next()?)),
            "--work-dir" => work = Some(PathBuf::from(next()?)),
            "--limit" => limit = Some(next()?.parse::<usize>().map_err(|e| format!("--limit: {e}"))?),
            d if dir.is_none() && !d.starts_with("--") => {
                dir = Some(PathBuf::from(d));
                i += 1;
                continue;
            }
            other => return Err(format!("unknown argument for raster-bench: {other}")),
        }
        i += 2;
    }
    let dir = dir.ok_or("raster-bench <drawing-directory> [--out report.json] [--work-dir dir] [--limit n]")?;
    if limit == Some(0) {
        return Err("--limit must be positive".into());
    }
    let out = out.unwrap_or_else(|| repo.join("build/raster-bench/report.json"));
    let work = work.unwrap_or_else(|| repo.join("build/raster-bench"));
    let items = items(&dir, limit)?;
    fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let scratch = crate::run_directory::RunDirectory::create(&work)?;
    let harnesses = [link(&repo, &scratch.0, "sxrom", "SXROM", true)?, link(&repo, &scratch.0, "mmc5", "MMC5", false)?];

    // Calibrate the upload batch on the first drawing: NMI cost with 1 and 2 units.
    let (one, _) = harnesses[0].run(&items[0].program, 1)?;
    let (two, _) = harnesses[0].run(&items[0].program, 2)?;
    let unit = two.max_nmi.checked_sub(one.max_nmi).filter(|&v| v > 0).ok_or("invalid upload calibration")?;
    let fixed = one.max_nmi.checked_sub(unit).ok_or("invalid fixed NMI cost")?;
    let k = (NMI_PLAN.saturating_sub(fixed) / unit).min(255) as u8;
    if k == 0 { return Err("no room for a single upload unit".into()); }
    println!("raster-bench: NMI fixed {fixed} cycles, {unit} cycles per 16-byte unit, batch {k} units ({} B) per vblank", 16 * u64::from(k));

    let mut mappers = Vec::new();
    for h in &harnesses {
        let mut samples = Vec::new();
        for it in &items {
            let (s, res) = h.run(&it.program, k)?;
            h.check(&res, &it.reference, &s).map_err(|e| format!("{} {}: {e}", it.word, it.index))?;
            samples.push(s);
        }
        let worst_nmi = samples.iter().map(|s| s.max_nmi).max().unwrap();
        if worst_nmi > VBLANK {
            return Err(format!("{}: NMI peaked at {worst_nmi} cycles, above the {VBLANK}-cycle vblank", h.label));
        }
        let f = |g: &dyn Fn(&Sample, &Item) -> f64| -> Vec<f64> { samples.iter().zip(&items).map(|(s, it)| g(s, it)).collect() };
        let secs = |c: f64| c / NTSC_CLOCK_HZ;
        let compute_wall = f(&|s, _| (s.draw + s.finish + s.nmi_compute) as f64);
        let total_wall = f(&|s, _| (s.draw + s.finish + s.nmi_compute + s.upload_wall) as f64);
        let units = f(&|s, _| (s.tiles + 16) as f64);
        let forced_blank = f(&|s, _| ((s.tiles + 16) as u64 * unit + fixed) as f64);
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        let total_s: Vec<f64> = total_wall.iter().map(|&c| secs(c)).collect();
        mappers.push(json!({
            "mapper": h.label,
            "harness_sha256": h.sha,
            "chr": if h.chr_ram { "8 KiB CHR-RAM: tiles uploaded through $2007 and checked in PPU memory" } else { "8 KiB CHR-ROM in this repository's EWROM config: pattern writes do not land; PRG-RAM tiles and the nametable are checked" },
            "drawings": items.len(),
            "parity": "kernel-level pixel parity on every drawing listed (PRG-RAM tile map and CHR, nametable, and on CHR-RAM the PPU pattern table)",
            "cycles_measured": {
                "draw": summary(&f(&|s, _| s.draw as f64)),
                "finish_dedup": summary(&f(&|s, _| s.finish as f64)),
                "draw_plus_finish": summary(&f(&|s, _| (s.draw + s.finish) as f64)),
                "nmi_during_draw_and_finish": summary(&f(&|s, _| s.nmi_compute as f64)),
                "draw_finish_wall_with_nmi": summary(&compute_wall),
                "draw_per_point": summary(&f(&|s, it| s.draw as f64 / it.points as f64)),
                "draw_per_plot": summary(&f(&|s, it| s.draw as f64 / it.plots as f64)),
                "draw_per_ink_pixel": summary(&f(&|s, it| s.draw as f64 / it.ink as f64)),
                "upload_wall": summary(&f(&|s, _| s.upload_wall as f64)),
                "upload_nmi_only": summary(&f(&|s, _| s.upload_nmi as f64)),
                "total_wall": summary(&total_wall),
            },
            "seconds_measured": {
                "draw_finish_wall": summary(&compute_wall.iter().map(|&c| secs(c)).collect::<Vec<_>>()),
                "upload_wall": summary(&f(&|s, _| secs(s.upload_wall as f64))),
                "total_wall": summary(&total_s),
                "fraction_of_10s_fast_budget": summary(&total_s.iter().map(|t| t / FAST_BUDGET_S).collect::<Vec<_>>()),
            },
            "upload": {
                "frames_measured": summary(&f(&|s, _| s.frames as f64)),
                "units_of_16_bytes": summary(&units),
                "bytes": summary(&units.iter().map(|u| u * 16.0).collect::<Vec<_>>()),
                "max_nmi_cycles_measured": worst_nmi,
                "forced_blank_cycles_computed": summary(&forced_blank),
                "forced_blank_frames_computed": summary(&forced_blank.iter().map(|c| (c / FRAME_CYCLES).ceil()).collect::<Vec<_>>()),
            },
            "tiles": {
                "final_unique_nonblank": summary(&f(&|s, _| s.tiles as f64)),
                "allocated_before_dedup": summary(&f(&|s, _| s.drawn as f64)),
                "max_final": samples.iter().map(|s| s.tiles).max().unwrap(),
            },
            "mean_total_seconds": (mean(&total_s) * 1000.0).round() / 1000.0,
        }));
        println!("raster-bench: {} {} drawings at kernel-level pixel parity, mean total {:.3} s", h.label, items.len(), mean(&total_s));
    }
    let report = json!({
        "experiment": "E2 for #77: native 6502 stroke-program rasterizer",
        "format": "strokes-5bit-cap64: count byte, then pen/x/y = 1+5+5 bits per point, MSB first",
        "drawings": items.len(),
        "source":crate::holdout::STROKES,
        "held_out": "drawings 56..63 of each of the 58 Imagine classes, as in E1",
        "points": summary(&items.iter().map(|it| it.points as f64).collect::<Vec<_>>()),
        "program_bytes": summary(&items.iter().map(|it| it.program.len() as f64).collect::<Vec<_>>()),
        "plots": summary(&items.iter().map(|it| it.plots as f64).collect::<Vec<_>>()),
        "ink_pixels": summary(&items.iter().map(|it| it.ink as f64).collect::<Vec<_>>()),
        "clock_hz": NTSC_CLOCK_HZ,
        "fast_budget_seconds": FAST_BUDGET_S,
        "upload_calibration_measured": {
            "nmi_fixed_cycles": fixed,
            "cycles_per_16_byte_unit": unit,
            "nmi_plan_cycles": NMI_PLAN,
            "vblank_cycles": VBLANK,
            "units_per_vblank": k,
            "bytes_per_vblank": 16 * u64::from(k),
            "nmi_includes": "register saves, OAM DMA (513 cycles), upload batch, scroll restore, interrupt entry and RTI",
        },
        "mappers": mappers,
    });
    let staged = scratch.0.join("report.json");
    fs::write(&staged, serde_json::to_string_pretty(&report).map_err(|e| e.to_string())? + "\n").map_err(|e| e.to_string())?;
    crate::run_directory::publish(&[(&staged, &out)], true, Some(&dir))?;
    println!("raster-bench: wrote {}", out.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_limit_is_rejected_before_fetching_or_calibrating() {
        assert_eq!(run(&["unused".into(), "--limit".into(), "0".into()]).unwrap_err(), "--limit must be positive");
    }

    #[test]
    fn line_model_matches_reference_for_every_delta() {
        for dx in -127i32..=127 {
            for dy in -127i32..=127 {
                let (x0, y0) = (if dx < 0 { 127 } else { 0 }, if dy < 0 { 127 } else { 0 });
                let (x1, y1) = (x0 + dx, y0 + dy);
                let mut want = vec![0; SIDE * SIDE];
                gc::line(&mut want, (x0, y0), (x1, y1));
                let mut got = vec![0; SIDE * SIDE];
                let plots = line_model(&mut got, (x0 as u8, y0 as u8), (x1 as u8, y1 as u8));
                assert_eq!(got, want, "dx {dx} dy {dy}");
                assert_eq!(plots, dx.unsigned_abs().max(dy.unsigned_abs()) as usize + 1);
            }
        }
    }

    #[test]
    fn scale_table_matches_dequantized_reference_scale() {
        for q in 0..32u8 {
            let v = (u16::from(q) << 3) + 4;
            assert_eq!(usize::from(scale5(q)), usize::from(v) * 104 / 256);
        }
        assert_eq!(scale5(31), 102);
    }

    #[test]
    fn encode_decode_round_trip_and_size() {
        let back = |q: u8| (q << 3) + 4;
        let drawing: Drawing = vec![
            vec![(back(0), back(31)), (back(5), back(7)), (back(31), back(0))],
            vec![(back(9), back(9))],
        ];
        let bytes = encode(&drawing).unwrap();
        assert_eq!(bytes.len(), 1 + (4 * 11usize).div_ceil(8));
        assert_eq!(
            decode(&bytes).unwrap(),
            vec![(true, 0, 31), (false, 5, 7), (false, 31, 0), (true, 9, 9)]
        );
        assert!(encode(&vec![vec![(0, 0); 65]]).is_err());
        assert!(decode(&bytes[..bytes.len() - 1]).is_err());
    }

    #[test]
    fn raster_model_matches_reference_on_a_quantized_drawing() {
        let raw: Drawing = vec![
            vec![(0, 0), (255, 40), (128, 255), (0, 0)],
            vec![(60, 200)],
            vec![(200, 10), (190, 250), (191, 251)],
        ];
        let p = gc::quantize(&raw, BITS, CAP);
        let bytes = encode(&p.drawing).unwrap();
        assert_eq!(bytes.len(), p.bytes);
        let (canvas, plots) = raster_model(&bytes).unwrap();
        assert_eq!(canvas, gc::rasterize(&p.drawing));
        assert!(plots >= canvas.iter().filter(|&&v| v != 0).count());
    }

    #[test]
    fn compose_and_unique_tiles_round_trip() {
        let mut canvas = vec![0; SIDE * SIDE];
        gc::line(&mut canvas, (0, 0), (127, 127));
        gc::line(&mut canvas, (0, 64), (127, 64));
        // Diagonal tiles are identical, so one tile covers 16 cells; plus the row tile
        // and the one cell where both cross.
        assert_eq!(unique_tiles(&canvas), 3);
        let mut map = [0u8; 256];
        let mut chr = vec![0u8; 16 * 4];
        let mut seen: Vec<[u8; 8]> = Vec::new();
        for (cell, slot) in map.iter_mut().enumerate() {
            let t = cell_rows(&canvas, cell % 16, cell / 16);
            if t == [0; 8] {
                continue;
            }
            let id = seen.iter().position(|s| *s == t).unwrap_or_else(|| {
                seen.push(t);
                seen.len() - 1
            }) + 1;
            *slot = id as u8;
            chr[id * 16..id * 16 + 8].copy_from_slice(&t);
            chr[id * 16 + 8..id * 16 + 16].copy_from_slice(&t);
        }
        assert_eq!(compose(&map, &chr).unwrap(), canvas);
        chr[16 + 8] ^= 1;
        assert!(compose(&map, &chr).is_err());
    }
}
