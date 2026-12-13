//! Experiment E1 for issue #77: the representation ceiling with oracle encoding.
//!
//! Every held-out Quick Draw drawing is rendered from its stroke data as a native
//! one-pixel line drawing on a 128x128 canvas. Each candidate cartridge format then
//! encodes that canvas with full knowledge of the target. The scores are automatic
//! proxies, not human judgments.
use crate::{imagine::learn, nes2::sha256_hex};
use flate2::{Compression, write::ZlibEncoder};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, io::Write, path::Path};

pub const INDEX: &str = include_str!("../../../test/graphics-ceiling/strokes.txt");
pub(crate) const SIDE: usize = 128;
const BOX: usize = 104;
const TRAIN: usize = crate::holdout::TRAIN_END;
pub(crate) const HELD: std::ops::Range<usize> = crate::holdout::TEST_START..64;
use crate::holdout::UNSEEN;
const INK: u8 = 3;
const RESAMPLES: usize = 2000;
const SEED: u64 = 0x7739_e1e1;
const ROUNDS: usize = 8;

pub(crate) type Stroke = Vec<(u8, u8)>;
pub(crate) type Drawing = Vec<Stroke>;
pub(crate) type Canvas = Vec<u8>;

pub(crate) fn rows() -> impl Iterator<Item = (&'static str, &'static str, usize, &'static str)> {
    INDEX.lines().map(|l| {
        let p: Vec<_> = l.split_whitespace().collect();
        (p[0], p[1], p[2].parse().unwrap(), p[3])
    })
}

/// Download each pinned stroke prefix with an HTTP range and verify length and SHA-256.
pub fn fetch(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = crate::run_directory::RunDirectory::create(dir)?;
    for (word, generation, len, sha) in rows() {
        let name = format!("{word}.ndjson");
        let path = dir.join(&name);
        if path.exists() {
            if sha256_hex(&crate::imagine::bounded_file(&path, len)?) != sha {
                return Err(format!("existing {name} differs from pinned strokes"));
            }
            continue;
        }
        let staged = tmp.0.join(&name);
        let url = format!(
            "https://storage.googleapis.com/quickdraw_dataset/full/simplified/{word}.ndjson?generation={generation}"
        );
        let status = std::process::Command::new("curl")
            .args([
                "--fail",
                "--silent",
                "--show-error",
                "--location",
                "--retry",
                "2",
                "--max-time",
                "45",
                "--range",
                &format!("0-{}", len - 1),
                "--max-filesize",
                &len.to_string(),
                "--output",
            ])
            .arg(&staged)
            .arg(url)
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() || sha256_hex(&crate::imagine::bounded_file(&staged, len)?) != sha {
            return Err(format!("download disagrees with pinned {name}"));
        }
        match fs::hard_link(&staged, &path) {
            Ok(()) => (),
            Err(e)
                if e.kind() == std::io::ErrorKind::AlreadyExists
                    && sha256_hex(&crate::imagine::bounded_file(&path, len)?) == sha => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(())
}

fn parse(text: &str) -> Result<Vec<(String, Drawing)>, String> {
    let byte = |v: &Value| {
        v.as_u64()
            .filter(|&n| n <= 255)
            .map(|n| n as u8)
            .ok_or("stroke coordinate outside 0..=255")
    };
    text.lines()
        .map(|line| {
            let v: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
            let key = v["key_id"].as_str().ok_or("missing key_id")?.to_string();
            let mut drawing = Vec::new();
            for stroke in v["drawing"].as_array().ok_or("missing drawing")? {
                let (xs, ys) = (
                    stroke[0].as_array().ok_or("missing x")?,
                    stroke[1].as_array().ok_or("missing y")?,
                );
                if xs.len() != ys.len() || xs.is_empty() {
                    return Err("ragged stroke".into());
                }
                let mut s = Vec::with_capacity(xs.len());
                for (x, y) in xs.iter().zip(ys) {
                    s.push((byte(x)?, byte(y)?));
                }
                drawing.push(s);
            }
            Ok((key, drawing))
        })
        .collect()
}

pub(crate) fn load(dir: &Path, word: &str, len: usize, sha: &str) -> Result<Vec<(String, Drawing)>, String> {
    let raw = crate::imagine::bounded_file(&dir.join(format!("{word}.ndjson")), len)?;
    if sha256_hex(&raw) != sha {
        return Err(format!("invalid pinned stroke prefix {word}"));
    }
    let drawings = parse(std::str::from_utf8(&raw).map_err(|e| e.to_string())?)?;
    if drawings.len() != HELD.end {
        return Err(format!("expected {} whole drawings for {word}", HELD.end));
    }
    Ok(drawings)
}

pub(crate) fn line(canvas: &mut [u8], (x0, y0): (i32, i32), (x1, y1): (i32, i32)) {
    let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
    let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
    let (mut x, mut y, mut err) = (x0, y0, dx + dy);
    loop {
        if (0..SIDE as i32).contains(&x) && (0..SIDE as i32).contains(&y) {
            canvas[y as usize * SIDE + x as usize] = INK;
        }
        if x == x1 && y == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

/// Rasterize strokes on the 0..=255 grid into a centered 104 px box on the 128x128 canvas.
pub(crate) fn rasterize(drawing: &[Stroke]) -> Canvas {
    let mut canvas = vec![0; SIDE * SIDE];
    let scale = |v: u8| usize::from(v) * BOX / 256;
    let (mut w, mut h) = (0, 0);
    for &(x, y) in drawing.iter().flatten() {
        w = w.max(scale(x) + 1);
        h = h.max(scale(y) + 1);
    }
    let (ox, oy) = ((SIDE - w) / 2, (SIDE - h) / 2);
    let at = |(x, y): (u8, u8)| ((ox + scale(x)) as i32, (oy + scale(y)) as i32);
    for stroke in drawing {
        let mut prev = at(stroke[0]);
        line(&mut canvas, prev, prev);
        for &p in &stroke[1..] {
            let next = at(p);
            line(&mut canvas, prev, next);
            prev = next;
        }
    }
    canvas
}

fn rdp(points: &[(u8, u8)], epsilon: i64, keep: &mut Vec<(u8, u8)>) {
    let (a, b) = (points[0], points[points.len() - 1]);
    let (ax, ay, bx, by) = (
        i64::from(a.0),
        i64::from(a.1),
        i64::from(b.0),
        i64::from(b.1),
    );
    let norm2 = (bx - ax).pow(2) + (by - ay).pow(2);
    let mut best = (0i64, 0usize);
    for (i, p) in points.iter().enumerate().take(points.len() - 1).skip(1) {
        let (px, py) = (i64::from(p.0), i64::from(p.1));
        // Squared distance times norm2, compared against epsilon^2 * norm2.
        let d = if norm2 == 0 {
            (px - ax).pow(2) + (py - ay).pow(2)
        } else {
            ((bx - ax) * (ay - py) - (ax - px) * (by - ay)).pow(2)
        };
        if d > best.0 {
            best = (d, i);
        }
    }
    let limit = epsilon * epsilon * norm2.max(1);
    if best.0 > limit {
        rdp(&points[..=best.1], epsilon, keep);
        keep.pop();
        rdp(&points[best.1..], epsilon, keep);
    } else {
        keep.push(a);
        if points.len() > 1 {
            keep.push(b);
        }
    }
}

/// A quantized stroke program: coordinates kept to `bits` per axis and at most `cap` points.
pub(crate) struct Program {
    pub(crate) drawing: Drawing,
    pub(crate) points: usize,
    pub(crate) bytes: usize,
}

pub(crate) fn quantize(drawing: &[Stroke], bits: u32, cap: usize) -> Program {
    let shift = 8 - bits;
    let q: Vec<Stroke> = drawing
        .iter()
        .map(|s| {
            let mut out: Stroke = Vec::new();
            for &(x, y) in s {
                let p = (x >> shift, y >> shift);
                if out.last() != Some(&p) {
                    out.push(p);
                }
            }
            out
        })
        .collect();
    let count = |d: &[Stroke]| d.iter().map(Vec::len).sum::<usize>();
    let mut kept = q.clone();
    let mut epsilon = 1;
    while count(&kept) > cap && epsilon <= 1 << bits {
        kept = q
            .iter()
            .map(|s| {
                let mut out = Vec::new();
                rdp(s, epsilon, &mut out);
                out
            })
            .collect();
        epsilon += 1;
    }
    if count(&kept) > cap {
        // Keep the longest strokes whole when even endpoints alone exceed the cap.
        let mut order: Vec<usize> = (0..kept.len()).collect();
        let extent = |s: &Stroke| {
            s.windows(2)
                .map(|w| {
                    (i32::from(w[0].0) - i32::from(w[1].0)).abs()
                        + (i32::from(w[0].1) - i32::from(w[1].1)).abs()
                })
                .sum::<i32>()
        };
        order.sort_by_key(|&i| (std::cmp::Reverse(extent(&kept[i])), i));
        let mut total = 0;
        let mut chosen = Vec::new();
        for i in order {
            if total + kept[i].len() <= cap {
                total += kept[i].len();
                chosen.push(i);
            }
        }
        chosen.sort();
        kept = chosen.into_iter().map(|i| kept[i].clone()).collect();
    }
    let points = count(&kept);
    let centre = if shift == 0 { 0 } else { 1u16 << (shift - 1) };
    let drawing = kept
        .into_iter()
        .map(|s| {
            s.into_iter()
                .map(|(x, y)| {
                    let back = |v: u8| ((u16::from(v) << shift) + centre).min(255) as u8;
                    (back(x), back(y))
                })
                .collect()
        })
        .collect();
    // One count byte, then per point two coordinates and one pen-up bit.
    let bytes = 1 + (points * (2 * bits as usize + 1)).div_ceil(8);
    Program {
        drawing,
        points,
        bytes,
    }
}

/// The current Imagine display: a 32x32 grid of 4x4 blocks with four intensity levels.
fn grid32(reference: &[u8]) -> Canvas {
    let mut out = vec![0; SIDE * SIDE];
    for by in 0..32 {
        for bx in 0..32 {
            let mut n = 0;
            for y in 0..4 {
                for x in 0..4 {
                    n += usize::from(reference[(by * 4 + y) * SIDE + bx * 4 + x] > 0);
                }
            }
            let level = match n {
                0 => 0,
                1..=2 => 1,
                3..=4 => 2,
                _ => 3,
            };
            for y in 0..4 {
                for x in 0..4 {
                    out[(by * 4 + y) * SIDE + bx * 4 + x] = level;
                }
            }
        }
    }
    out
}

/// Binary 8x8 tile, bit y*8+x set for ink.
fn tile_at(canvas: &[u8], cx: usize, cy: usize) -> u64 {
    let mut t = 0u64;
    for y in 0..8 {
        for x in 0..8 {
            if canvas[(cy * 8 + y) * SIDE + cx * 8 + x] > 0 {
                t |= 1 << (y * 8 + x);
            }
        }
    }
    t
}

fn put_tile(canvas: &mut [u8], cx: usize, cy: usize, t: u64) {
    for y in 0..8 {
        for x in 0..8 {
            canvas[(cy * 8 + y) * SIDE + cx * 8 + x] =
                if t >> (y * 8 + x) & 1 == 1 { INK } else { 0 };
        }
    }
}

fn reflect(t: u64, horizontal: bool, vertical: bool) -> u64 {
    let mut out = 0;
    for y in 0..8 {
        for x in 0..8 {
            if t >> (y * 8 + x) & 1 == 1 {
                let (nx, ny) = (
                    if horizontal { 7 - x } else { x },
                    if vertical { 7 - y } else { y },
                );
                out |= 1 << (ny * 8 + nx);
            }
        }
    }
    out
}

fn distance<const W: usize>(a: &[u64; W], b: &[u64; W]) -> u32 {
    a.iter().zip(b).map(|(x, y)| (x ^ y).count_ones()).sum()
}

fn nearest<const W: usize>(target: &[u64; W], codebook: &[[u64; W]]) -> (u32, usize) {
    codebook
        .iter()
        .enumerate()
        .map(|(i, c)| (distance(target, c), i))
        .min()
        .unwrap()
}

/// The tile study's greedy learner, adapted to binary patterns of any width and seeded with blank.
fn greedy<const W: usize>(
    hist: &BTreeMap<[u64; W], usize>,
    seeds: &[[u64; W]],
    size: usize,
) -> Vec<[u64; W]> {
    let mut candidates: Vec<([u64; W], usize, u32)> = hist
        .iter()
        .map(|(t, &n)| (*t, n, nearest(t, seeds).0))
        .collect();
    let mut book = seeds.to_vec();
    while book.len() < size {
        let Some(&(t, _, _)) = candidates
            .iter()
            .filter(|c| c.2 > 0)
            .max_by_key(|(t, n, e)| {
                (
                    *e as usize * (1 + n.ilog2() as usize),
                    *n,
                    std::cmp::Reverse(*t),
                )
            })
        else {
            break;
        };
        book.push(t);
        for c in &mut candidates {
            c.2 = c.2.min(distance(&c.0, &t));
        }
    }
    book
}

/// Count-weighted k-means++ seeding: after the seeds, each entry is drawn with probability
/// proportional to count x squared distance to the nearest entry chosen so far.
fn kmeanspp<const W: usize>(
    hist: &BTreeMap<[u64; W], usize>,
    seeds: &[[u64; W]],
    size: usize,
    rng: &mut Rng,
) -> Vec<[u64; W]> {
    let mut candidates: Vec<([u64; W], u64, u64)> = hist
        .iter()
        .map(|(t, &n)| (*t, n as u64, u64::from(nearest(t, seeds).0)))
        .collect();
    let mut book = seeds.to_vec();
    while book.len() < size {
        let total: u64 = candidates.iter().map(|c| c.1 * c.2 * c.2).sum();
        if total == 0 {
            break;
        }
        let mut pick = rng.next() % total;
        let t = candidates
            .iter()
            .find(|c| {
                let w = c.1 * c.2 * c.2;
                if pick < w {
                    true
                } else {
                    pick -= w;
                    false
                }
            })
            .unwrap()
            .0;
        book.push(t);
        for c in &mut candidates {
            c.2 = c.2.min(u64::from(distance(&c.0, &t)));
        }
    }
    book
}

/// Weighted Lloyd refinement with a medoid-style update: each entry becomes the training
/// pattern in its cluster closest to the cluster's per-pixel majority (ties go to the more
/// frequent pattern), so entries stay real crisp patterns instead of blurred averages.
/// `snap` then projects the entry to a legal one. Entry 0 (blank) is held fixed.
fn refine<const W: usize>(
    hist: &BTreeMap<[u64; W], usize>,
    mut book: Vec<[u64; W]>,
    rounds: usize,
    snap: &dyn Fn([u64; W]) -> [u64; W],
) -> Vec<[u64; W]> {
    for _ in 0..rounds {
        let mut votes = vec![vec![0i64; W * 64]; book.len()];
        let mut weight = vec![0i64; book.len()];
        let mut members = vec![Vec::new(); book.len()];
        for (t, &n) in hist {
            let (_, id) = nearest(t, &book);
            weight[id] += n as i64;
            members[id].push((*t, n));
            for w in 0..W {
                for b in 0..64 {
                    if t[w] >> b & 1 == 1 {
                        votes[id][w * 64 + b] += n as i64;
                    }
                }
            }
        }
        for id in 1..book.len() {
            if weight[id] == 0 {
                continue;
            }
            let mut majority = [0u64; W];
            for w in 0..W {
                for b in 0..64 {
                    if 2 * votes[id][w * 64 + b] > weight[id] {
                        majority[w] |= 1 << b;
                    }
                }
            }
            let medoid = members[id]
                .iter()
                .min_by_key(|(t, n)| (distance(t, &majority), std::cmp::Reverse(*n), *t))
                .unwrap()
                .0;
            book[id] = snap(medoid);
        }
    }
    book
}

fn encode_tiles(reference: &[u8], book: &[[u64; 1]]) -> Canvas {
    let mut out = vec![0; SIDE * SIDE];
    for cy in 0..16 {
        for cx in 0..16 {
            let (_, id) = nearest(&[tile_at(reference, cx, cy)], book);
            put_tile(&mut out, cx, cy, book[id][0]);
        }
    }
    out
}

fn block_at(canvas: &[u8], mx: usize, my: usize) -> [u64; 4] {
    [
        tile_at(canvas, 2 * mx, 2 * my),
        tile_at(canvas, 2 * mx + 1, 2 * my),
        tile_at(canvas, 2 * mx, 2 * my + 1),
        tile_at(canvas, 2 * mx + 1, 2 * my + 1),
    ]
}

fn encode_blocks(reference: &[u8], book: &[[u64; 4]]) -> Canvas {
    let mut out = vec![0; SIDE * SIDE];
    for my in 0..8 {
        for mx in 0..8 {
            let (_, id) = nearest(&block_at(reference, mx, my), book);
            for (q, t) in book[id].iter().enumerate() {
                put_tile(&mut out, 2 * mx + q % 2, 2 * my + q / 2, *t);
            }
        }
    }
    out
}

const METRICS: [&str; 6] = [
    "ink_iou",
    "reference_ink_within_1px",
    "output_ink_within_1px",
    "tile_edge_breaks",
    "unique_nonblank_tiles",
    "nonblank_cells",
];

fn near(canvas: &[u8], x: usize, y: usize) -> bool {
    (y.saturating_sub(1)..=(y + 1).min(SIDE - 1)).any(|yy| {
        (x.saturating_sub(1)..=(x + 1).min(SIDE - 1)).any(|xx| canvas[yy * SIDE + xx] > 0)
    })
}

/// Fraction of stroke crossings of 8 px tile edges in the reference with no inked
/// crossing within one pixel along the same edge in the output.
fn breaks(reference: &[u8], output: &[u8]) -> (usize, usize) {
    let ink = |c: &[u8], x: usize, y: usize| c[y * SIDE + x] > 0;
    let crosses = |c: &[u8], along: usize, edge: usize, vertical: bool| {
        let (a, b) = (edge * 8 - 1, edge * 8);
        let lo = along.saturating_sub(1);
        let hi = (along + 1).min(SIDE - 1);
        (lo..=hi).any(|t| {
            if vertical {
                ink(c, a, along) && ink(c, b, t)
            } else {
                ink(c, along, a) && ink(c, t, b)
            }
        })
    };
    let (mut total, mut broken) = (0, 0);
    for vertical in [true, false] {
        for edge in 1..16 {
            for along in 0..SIDE {
                if crosses(reference, along, edge, vertical) {
                    total += 1;
                    let lo = along.saturating_sub(1);
                    let hi = (along + 1).min(SIDE - 1);
                    if !(lo..=hi).any(|t| crosses(output, t, edge, vertical)) {
                        broken += 1;
                    }
                }
            }
        }
    }
    (broken, total)
}

pub(crate) fn score(reference: &[u8], output: &[u8]) -> [f64; 6] {
    let (mut both, mut either, mut ref_ink, mut ref_hit, mut out_ink, mut out_hit) =
        (0, 0, 0, 0, 0, 0);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (r, o) = (reference[y * SIDE + x] > 0, output[y * SIDE + x] > 0);
            both += usize::from(r && o);
            either += usize::from(r || o);
            if r {
                ref_ink += 1;
                ref_hit += usize::from(near(output, x, y));
            }
            if o {
                out_ink += 1;
                out_hit += usize::from(near(reference, x, y));
            }
        }
    }
    let ratio = |a: usize, b: usize| if b == 0 { 0. } else { a as f64 / b as f64 };
    let (broken, crossings) = breaks(reference, output);
    let mut tiles = std::collections::BTreeSet::new();
    let mut nonblank = 0;
    for cy in 0..16 {
        for cx in 0..16 {
            let mut t = [0u8; 64];
            for y in 0..8 {
                for x in 0..8 {
                    t[y * 8 + x] = output[(cy * 8 + y) * SIDE + cx * 8 + x];
                }
            }
            if t.iter().any(|&v| v > 0) {
                nonblank += 1;
                tiles.insert(t);
            }
        }
    }
    [
        ratio(both, either),
        ratio(ref_hit, ref_ink),
        ratio(out_hit, out_ink),
        ratio(broken, crossings),
        tiles.len() as f64,
        nonblank as f64,
    ]
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // SplitMix64.
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            v.swap(i, self.below(i + 1));
        }
    }
}

/// Mean with a seeded percentile bootstrap 95% interval, resampling drawings.
fn bootstrap(values: &[f64], seed: u64) -> (f64, f64, f64) {
    let n = values.len();
    let mean = values.iter().sum::<f64>() / n as f64;
    let mut rng = Rng(seed);
    let mut means: Vec<f64> = (0..RESAMPLES)
        .map(|_| (0..n).map(|_| values[rng.below(n)]).sum::<f64>() / n as f64)
        .collect();
    means.sort_by(f64::total_cmp);
    (
        mean,
        means[RESAMPLES * 25 / 1000],
        means[RESAMPLES * 975 / 1000 - 1],
    )
}

fn round(v: f64) -> f64 {
    (v * 10000.).round() / 10000.
}

/// Indexed 2-bit PNG with a fixed NES grey ramp ($30, $10, $00, $0F).
fn png(width: usize, height: usize, pixels: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity(height * (1 + width / 4));
    for y in 0..height {
        raw.push(0);
        for x in (0..width).step_by(4) {
            let mut b = 0u8;
            for i in 0..4 {
                let v = if x + i < width {
                    pixels[y * width + x + i] & 3
                } else {
                    0
                };
                b |= v << (6 - 2 * i);
            }
            raw.push(b);
        }
    }
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
    enc.write_all(&raw).unwrap();
    let idat = enc.finish().unwrap();
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |tag: &[u8; 4], body: &[u8]| {
        out.extend((body.len() as u32).to_be_bytes());
        let mut c = tag.to_vec();
        c.extend(body);
        out.extend(&c);
        out.extend(crate::nes_emu::crc32_ieee(&c).to_be_bytes());
    };
    let mut ihdr = (width as u32).to_be_bytes().to_vec();
    ihdr.extend((height as u32).to_be_bytes());
    ihdr.extend([2, 3, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(
        b"PLTE",
        &[255, 254, 255, 173, 173, 173, 102, 102, 102, 0, 0, 0],
    );
    chunk(b"IDAT", &idat);
    chunk(b"IEND", &[]);
    out
}

struct Sheet {
    width: usize,
    pixels: Vec<u8>,
}
impl Sheet {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            pixels: vec![0; width * height],
        }
    }
    fn paste(&mut self, canvas: &[u8], x0: usize, y0: usize, scale: usize) {
        for y in 0..SIDE * scale {
            for x in 0..SIDE * scale {
                self.pixels[(y0 + y) * self.width + x0 + x] =
                    canvas[(y / scale) * SIDE + x / scale];
            }
        }
    }
    fn frame(&mut self, x0: usize, y0: usize, w: usize, h: usize) {
        for x in x0..x0 + w {
            self.pixels[y0 * self.width + x] = 1;
            self.pixels[(y0 + h - 1) * self.width + x] = 1;
        }
        for y in y0..y0 + h {
            self.pixels[y * self.width + x0] = 1;
            self.pixels[y * self.width + x0 + w - 1] = 1;
        }
    }
    fn number(&mut self, n: usize, x0: usize, y0: usize, scale: usize) {
        const DIGITS: [u16; 10] = [
            0o75557, 0o26222, 0o71747, 0o71717, 0o55711, 0o74717, 0o74757, 0o71111, 0o75757,
            0o75717,
        ];
        for (i, c) in n.to_string().bytes().enumerate() {
            let glyph = DIGITS[usize::from(c - b'0')];
            for row in 0..5 {
                let bits = glyph >> (3 * (4 - row)) & 7;
                for col in 0..3 {
                    if bits >> (2 - col) & 1 == 1 {
                        for dy in 0..scale {
                            for dx in 0..scale {
                                let (x, y) =
                                    (x0 + (i * 4 + col) * scale + dx, y0 + row * scale + dy);
                                self.pixels[y * self.width + x] = INK;
                            }
                        }
                    }
                }
            }
        }
    }
    fn png(&self) -> Vec<u8> {
        png(self.width, self.pixels.len() / self.width, &self.pixels)
    }
}

/// Check whether ndjson line i matches numpy bitmap row i, using held-out rows only.
fn alignment(
    dir: &Path,
    word: &str,
    sha: &str,
    drawings: &[(String, Drawing)],
) -> Result<usize, String> {
    let bitmaps = learn::drawings(dir, word, sha)?;
    let dilate = |ink: &[bool]| -> Vec<bool> {
        (0..784)
            .map(|i| {
                let (x, y) = (i % 28, i / 28);
                (-1..=1).any(|dy| {
                    (-1..=1).any(|dx| {
                        let (xx, yy) = (x + dx, y + dy);
                        (0..28).contains(&xx)
                            && (0..28).contains(&yy)
                            && ink[(yy * 28 + xx) as usize]
                    })
                })
            })
            .collect()
    };
    let npy: Vec<Vec<bool>> = bitmaps
        .iter()
        .map(|b| dilate(&b.iter().map(|&v| v >= 64).collect::<Vec<_>>()))
        .collect();
    let mut matched = 0;
    for i in HELD {
        let mut ink = vec![false; 784];
        let mx = drawings[i]
            .1
            .iter()
            .flatten()
            .map(|p| i32::from(p.0))
            .max()
            .unwrap();
        let my = drawings[i]
            .1
            .iter()
            .flatten()
            .map(|p| i32::from(p.1))
            .max()
            .unwrap();
        for stroke in &drawings[i].1 {
            for w in stroke.windows(2).chain(std::iter::once(&stroke[..1])) {
                let (a, b) = (w[0], w[w.len() - 1]);
                for t in 0..=16 {
                    let x = ((i32::from(a.0) * (16 - t) + i32::from(b.0) * t) / 16
                        + (255 - mx) / 2)
                        * 28
                        / 256;
                    let y = ((i32::from(a.1) * (16 - t) + i32::from(b.1) * t) / 16
                        + (255 - my) / 2)
                        * 28
                        / 256;
                    ink[(y * 28 + x) as usize] = true;
                }
            }
        }
        let ours = dilate(&ink);
        let iou = |o: &[bool]| {
            let both = ours.iter().zip(o).filter(|(a, b)| **a && **b).count();
            let any = ours.iter().zip(o).filter(|(a, b)| **a || **b).count();
            (1_000_000 * both / any.max(1), 0)
        };
        let best = (0..npy.len())
            .max_by_key(|&j| (iou(&npy[j]), std::cmp::Reverse(j)))
            .unwrap();
        matched += usize::from(best == i);
    }
    Ok(matched)
}

struct Format {
    name: &'static str,
    per_picture: String,
    shared: String,
}

pub fn run(dir: &Path, out: &Path) -> Result<(), String> {
    crate::holdout::check()?;
    fetch(dir)?;
    learn::fetch(dir)?;
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let npy_shas: BTreeMap<_, _> = learn::rows().map(|(w, _, s)| (w, s)).collect();
    // Load strokes; training uses the first 48 drawings of the 55 training classes.
    let mut classes = Vec::new();
    let mut aligned = 0;
    let mut raw_points = Vec::new();
    for (word, _, len, sha) in rows() {
        let drawings = load(dir, word, len, sha)?;
        aligned += alignment(dir, word, npy_shas[word], &drawings)?;
        raw_points.extend(
            drawings[HELD]
                .iter()
                .map(|(_, d)| d.iter().map(Vec::len).sum::<usize>()),
        );
        classes.push((word, drawings));
    }
    let mut tile_hist = BTreeMap::<[u64; 1], usize>::new();
    let mut block_hist = BTreeMap::<[u64; 4], usize>::new();
    let mut training = 0;
    for (word, drawings) in &classes {
        if UNSEEN.contains(word) {
            continue;
        }
        for (_, d) in &drawings[..TRAIN] {
            let c = rasterize(d);
            training += 1;
            for cy in 0..16 {
                for cx in 0..16 {
                    let t = tile_at(&c, cx, cy);
                    for (h, v) in [(false, false), (true, false), (false, true), (true, true)] {
                        *tile_hist.entry([reflect(t, h, v)]).or_default() += 1;
                    }
                }
            }
            for my in 0..8 {
                for mx in 0..8 {
                    *block_hist.entry(block_at(&c, mx, my)).or_default() += 1;
                }
            }
        }
    }
    let seeds = [[0u64], [u64::MAX]];
    let greedy192 = greedy(&tile_hist, &seeds, 192);
    let sizes = [64, 128, 192];
    let identity = |t: [u64; 1]| t;
    let mut learn_rng = Rng(SEED ^ 0x5eed);
    let refined: Vec<Vec<[u64; 1]>> = sizes
        .iter()
        .map(|&k| {
            let init = kmeanspp(&tile_hist, &[[0]], k, &mut learn_rng);
            refine(&tile_hist, init, ROUNDS, &identity)
        })
        .collect();
    let vocab = refined[2].clone();
    let snap = |b: [u64; 4]| b.map(|t| vocab[nearest(&[t], &vocab).1][0]);
    let block_sizes = [64, 256];
    let blocks: Vec<Vec<[u64; 4]>> = block_sizes
        .iter()
        .map(|&k| {
            let init = kmeanspp(&block_hist, &[[0; 4]], k, &mut learn_rng);
            refine(
                &block_hist,
                init.into_iter().map(snap).collect(),
                ROUNDS,
                &snap,
            )
        })
        .collect();
    let strokes = [(5u32, 64usize), (4, 32)];

    let mut formats = vec![
        Format {
            name: "native-128",
            per_picture: "4096 B of 2 bpp pattern data plus 256 B nametable".into(),
            shared: "none".into(),
        },
        Format {
            name: "grid32",
            per_picture: "256 B (1,024 cells x 2 bits)".into(),
            shared: "4096 B fixed pattern table of all 256 2x2 level tiles".into(),
        },
    ];
    for (kind, label) in [
        ("greedy", "tile-study greedy"),
        (
            "kmeans",
            "count-weighted k-means++ seeding plus 8 medoid Lloyd rounds",
        ),
    ] {
        for &k in &sizes {
            formats.push(Format {
                name: Box::leak(format!("tiles-{kind}-{k}").into_boxed_str()),
                per_picture: format!(
                    "256 B nametable ({} B if packed at {} bits per cell)",
                    256 * k.next_power_of_two().ilog2() as usize / 8,
                    k.next_power_of_two().ilog2()
                ),
                shared: format!("{} B CHR ({k} tiles x 16 B), {label}", 16 * k),
            });
        }
    }
    for &k in &block_sizes {
        formats.push(Format {
            name: Box::leak(format!("metatiles-{k}").into_boxed_str()),
            per_picture: "64 B (8x8 metatile IDs)".into(),
            shared: format!(
                "{} B metatile table ({k} x 4 tile IDs) plus 3072 B CHR (the 192 k-means tiles)",
                4 * k
            ),
        });
    }
    for &(bits, cap) in &strokes {
        formats.push(Format {
            name: Box::leak(format!("strokes-{bits}bit-cap{cap}").into_boxed_str()),
            per_picture: format!(
                "1 + ceil(points x {} / 8) B, mean in stroke_programs",
                2 * bits + 1
            ),
            shared: "none in data; needs a line rasterizer and 4096 B CHR-RAM upload per canvas"
                .into(),
        });
    }

    // Encode every held-out drawing in every format.
    let mut results: Vec<[Vec<[f64; 6]>; 2]> = (0..formats.len())
        .map(|_| [Vec::new(), Vec::new()])
        .collect();
    let mut program_stats = vec![[Vec::new(), Vec::new()]; strokes.len() + 1];
    let mut images = BTreeMap::new();
    for (word, drawings) in &classes {
        let group = usize::from(UNSEEN.contains(word));
        for i in HELD {
            let reference = rasterize(&drawings[i].1);
            let mut outputs = vec![reference.clone(), grid32(&reference)];
            for k in sizes {
                outputs.push(encode_tiles(&reference, &greedy192[..k]));
            }
            for book in &refined {
                outputs.push(encode_tiles(&reference, book));
            }
            for book in &blocks {
                outputs.push(encode_blocks(&reference, book));
            }
            let full = quantize(&drawings[i].1, 8, usize::MAX);
            program_stats[0][0].push(full.points as f64);
            program_stats[0][1].push(full.bytes as f64);
            for (s, &(bits, cap)) in strokes.iter().enumerate() {
                let p = quantize(&drawings[i].1, bits, cap);
                program_stats[s + 1][0].push(p.points as f64);
                program_stats[s + 1][1].push(p.bytes as f64);
                outputs.push(rasterize(&p.drawing));
            }
            for (f, o) in outputs.iter().enumerate() {
                results[f][group].push(score(&reference, o));
            }
            images.insert((*word, i), outputs);
        }
    }

    let groups = ["seen_classes", "unseen_classes"];
    let mut table = Vec::new();
    for (f, format) in formats.iter().enumerate() {
        let mut entry = serde_json::Map::new();
        entry.insert("format".into(), json!(format.name));
        entry.insert(
            "bytes_per_picture_computed".into(),
            json!(format.per_picture),
        );
        entry.insert("shared_bytes_computed".into(), json!(format.shared));
        for (g, group) in groups.iter().enumerate() {
            let mut m = serde_json::Map::new();
            m.insert("drawings".into(), json!(results[f][g].len()));
            for (k, metric) in METRICS.iter().enumerate() {
                let values: Vec<f64> = results[f][g].iter().map(|r| r[k]).collect();
                let (mean, lo, hi) = bootstrap(&values, SEED ^ ((f * 16 + g * 8 + k) as u64));
                m.insert((*metric).into(), json!([round(mean), round(lo), round(hi)]));
            }
            entry.insert((*group).into(), Value::Object(m));
        }
        table.push(Value::Object(entry));
    }
    let program_names = ["strokes-8bit-uncapped".to_string()].into_iter().chain(
        strokes
            .iter()
            .map(|(b, c)| format!("strokes-{b}bit-cap{c}")),
    );
    let programs: Vec<Value> = program_names
        .zip(&program_stats)
        .map(|(name, [points, bytes])| {
            let mean = |v: &Vec<f64>| round(v.iter().sum::<f64>() / v.len() as f64);
            let max = |v: &Vec<f64>| v.iter().cloned().fold(0., f64::max);
            json!({"setting":name,"mean_points":mean(points),"max_points":max(points),
                "mean_bytes":mean(bytes),"max_bytes":max(bytes),"drawings":points.len()})
        })
        .collect();
    let mut sorted_points = raw_points.clone();
    sorted_points.sort();

    // Comparison sheet: five seen and the three unseen classes, one seeded held-out drawing each.
    let mut rng = Rng(SEED);
    let mut seen: Vec<&str> = classes
        .iter()
        .map(|c| c.0)
        .filter(|w| !UNSEEN.contains(w))
        .collect();
    rng.shuffle(&mut seen);
    let compare_cols = [0usize, 1, 4, 5, 7, 9, 10, 11];
    let compare_rows: Vec<(&str, usize)> = seen[..5]
        .iter()
        .chain(UNSEEN.iter())
        .map(|w| (*w, HELD.start + rng.below(HELD.len())))
        .collect();
    let cell = SIDE + 8;
    let mut sheet = Sheet::new(cell * compare_cols.len() + 8, cell * compare_rows.len() + 8);
    for (r, key) in compare_rows.iter().enumerate() {
        for (c, &f) in compare_cols.iter().enumerate() {
            sheet.frame(4 + c * cell + 2, 4 + r * cell + 2, SIDE + 4, SIDE + 4);
            sheet.paste(&images[key][f], 4 + c * cell + 4, 4 + r * cell + 4, 1);
        }
    }
    let mut files = vec![("comparison.png".to_string(), sheet.png())];

    // Blinded naming forms: 12 classes x 4 drawings, five formats rotated by a Latin square.
    let naming_formats = [1usize, 4, 9, 10, 0];
    let mut pool: Vec<&str> = seen[5..].to_vec();
    rng.shuffle(&mut pool);
    let mut sample_classes: Vec<&str> = pool[..9].to_vec();
    sample_classes.extend(UNSEEN);
    let mut sample = Vec::new();
    for w in &sample_classes {
        let mut idx: Vec<usize> = HELD.collect();
        rng.shuffle(&mut idx);
        for &i in &idx[..4] {
            sample.push((*w, i));
        }
    }
    let mut key = Vec::new();
    let mut forms = String::from(
        "# Caption sheets for the blinded naming forms\n\nPart 1, free naming: the rater sees only the picture pages for one form and writes a name for each numbered item on a blank numbered list. Collect that list first. Part 2: hand out the caption table for the same form and circle one caption per item. Answers are never changed after they are written.\n",
    );
    let per_page = 16;
    let big = 2 * SIDE;
    let pitch = big + 48;
    for form in 0..naming_formats.len() {
        let letter = (b'a' + form as u8) as char;
        let mut order: Vec<usize> = (0..sample.len()).collect();
        rng.shuffle(&mut order);
        forms.push_str(&format!(
            "\n## Form {}\n\n| Item | Captions (circle one) |\n| ---: | --- |\n",
            letter.to_ascii_uppercase()
        ));
        for (page, chunk) in order.chunks(per_page).enumerate() {
            let mut sheet = Sheet::new(4 * pitch + 16, 4 * pitch + 16);
            for (slot, &d) in chunk.iter().enumerate() {
                let item = page * per_page + slot + 1;
                let (word, i) = sample[d];
                let f = naming_formats[(d + form) % naming_formats.len()];
                let (x0, y0) = (16 + (slot % 4) * pitch, 16 + (slot / 4) * pitch);
                sheet.number(item, x0, y0, 4);
                sheet.frame(x0, y0 + 26, big + 4, big + 4);
                sheet.paste(&images[&(word, i)][f], x0 + 2, y0 + 28, 2);
                let mut options: Vec<&str> = sample_classes
                    .iter()
                    .copied()
                    .filter(|w| *w != word)
                    .collect();
                rng.shuffle(&mut options);
                options.truncate(3);
                options.push(word);
                rng.shuffle(&mut options);
                forms.push_str(&format!("| {item} | {} |\n", options.join(", ")));
                key.push(json!({"form":letter.to_string(),"page":page+1,"item":item,"answer":word,
                    "drawing_index":i,"key_id":classes.iter().find(|c|c.0==word).unwrap().1[i].0,
                    "format":formats[f].name,"unseen_class":UNSEEN.contains(&word),"captions":options}));
            }
            files.push((format!("form-{letter}-page-{}.png", page + 1), sheet.png()));
        }
    }
    files.push(("forms.md".into(), forms.into_bytes()));
    let key = json!({"schema":1,"note":"Answer key. Keep away from raters until all forms are collected.",
        "formats":naming_formats.iter().map(|&f| formats[f].name).collect::<Vec<_>>(),
        "classes":sample_classes,"items":key});
    files.push((
        "key.json".into(),
        format!("{}\n", serde_json::to_string_pretty(&key).unwrap()).into_bytes(),
    ));

    let book_hash = |b: &[[u64; 1]]| {
        sha256_hex(
            &b.iter()
                .flat_map(|t| t[0].to_le_bytes())
                .collect::<Vec<_>>(),
        )
    };
    let report = json!({
        "schema": 1,
        "experiment": "E1 representation ceiling with oracle encoding (issue #77)",
        "proxies_only": "Automatic proxies against the stroke-rendered reference. No human has judged these pictures.",
        "source": {"dataset":"Quick Draw simplified strokes, CC BY 4.0, https://github.com/googlecreativelab/quickdraw-dataset",
            "pins":crate::holdout::STROKES.path,"pins_sha256":crate::holdout::STROKES.sha256,"drawings_per_class":HELD.end,
            "training":"first 48 drawings of the 55 training classes","training_drawings":training,
            "held_out":"drawings 56 to 63 of every class; cactus, tent and whale never train",
            "held_out_line_matches_numpy_bitmap_row":[aligned, classes.len() * HELD.len()]},
        "canvas": "128x128, strokes scaled by 104/256 and centered, one-pixel Bresenham lines",
        "interval": format!("mean with seeded percentile bootstrap 95% interval over drawings, {RESAMPLES} resamples"),
        "metrics": METRICS,
        "held_out_raw_points": {"mean": round(raw_points.iter().sum::<usize>() as f64 / raw_points.len() as f64),
            "median": sorted_points[sorted_points.len() / 2], "max": sorted_points[sorted_points.len() - 1]},
        "stroke_programs": programs,
        "codebooks": {"training_tile_patterns_with_reflections": tile_hist.len(),
            "training_block_patterns": block_hist.len(),
            "greedy_192_sha256": book_hash(&greedy192), "kmeans_192_sha256": book_hash(&refined[2])},
        "formats": table,
        "comparison_sheet": {"columns": compare_cols.iter().map(|&f| formats[f].name).collect::<Vec<_>>(),
            "rows": compare_rows.iter().map(|(w, i)| format!("{w} {i}")).collect::<Vec<_>>()},
    });
    files.push((
        "report.json".into(),
        format!("{}\n", serde_json::to_string_pretty(&report).unwrap()).into_bytes(),
    ));
    for (name, bytes) in files {
        fs::write(out.join(name), bytes).map_err(|e| e.to_string())?;
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&report["formats"]).unwrap()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horizontal_stroke_rasterizes_to_one_centered_row() {
        let canvas = rasterize(&[vec![(0, 0), (255, 0)]]);
        let ink: Vec<usize> = (0..SIDE * SIDE).filter(|&i| canvas[i] > 0).collect();
        assert_eq!(ink.len(), 104);
        assert!(ink.iter().all(|&i| i / SIDE == 63));
        assert_eq!((ink[0] % SIDE, ink[103] % SIDE), (12, 115));
    }

    #[test]
    fn bresenham_diagonal_and_single_point() {
        let mut c = vec![0; SIDE * SIDE];
        line(&mut c, (2, 3), (5, 6));
        let ink: Vec<_> = (0..SIDE * SIDE)
            .filter(|&i| c[i] > 0)
            .map(|i| (i % SIDE, i / SIDE))
            .collect();
        assert_eq!(ink, vec![(2, 3), (3, 4), (4, 5), (5, 6)]);
        let dot = rasterize(&[vec![(10, 10)]]);
        assert_eq!(dot.iter().filter(|&&v| v > 0).count(), 1);
    }

    #[test]
    fn oracle_tile_and_metatile_encoding_of_codebook_entries_is_exact() {
        let book = vec![
            [0u64],
            [0x8142_2418_1824_4281],
            [0xff00_ff00_ff00_ff00],
            [0x0102_0408_1020_4080],
        ];
        let mut canvas = vec![0; SIDE * SIDE];
        for cy in 0..16 {
            for cx in 0..16 {
                put_tile(&mut canvas, cx, cy, book[(cx * 3 + cy) % 4][0]);
            }
        }
        assert_eq!(encode_tiles(&canvas, &book), canvas);
        let blocks: Vec<[u64; 4]> = (0..8).map(|my| block_at(&canvas, 0, my)).collect();
        let mut tiled = vec![0; SIDE * SIDE];
        for my in 0..8 {
            for mx in 0..8 {
                for (q, t) in blocks[(mx + my) % 8].iter().enumerate() {
                    put_tile(&mut tiled, 2 * mx + q % 2, 2 * my + q / 2, *t);
                }
            }
        }
        assert_eq!(encode_blocks(&tiled, &blocks), tiled);
        let s = score(&canvas, &canvas);
        assert_eq!(&s[..4], &[1., 1., 1., 0.]);
    }

    #[test]
    fn quantized_programs_respect_cap_and_cost() {
        let stroke: Stroke = (0..=200u8)
            .map(|i| (i, ((i as u32 * 7) % 256) as u8))
            .collect();
        let full = quantize(std::slice::from_ref(&stroke), 8, usize::MAX);
        assert_eq!(full.points, 201);
        assert_eq!(full.bytes, 1 + (201 * 17usize).div_ceil(8));
        assert_eq!(rasterize(&full.drawing), rasterize(std::slice::from_ref(&stroke)));
        let p = quantize(&[stroke.clone(), vec![(9, 9), (250, 250)]], 4, 8);
        assert!(p.points <= 8 && p.points > 0);
        assert_eq!(p.bytes, 1 + (p.points * 9).div_ceil(8));
        assert!(
            p.drawing
                .iter()
                .flatten()
                .all(|&(x, y)| x % 16 == 8 && y % 16 == 8)
        );
    }

    #[test]
    fn broken_edge_crossing_is_counted() {
        let reference = rasterize(&[vec![(0, 128), (255, 128)]]);
        let mut cut = reference.clone();
        for y in 0..SIDE {
            cut[y * SIDE + 64] = 0;
        }
        let (broken, total) = breaks(&reference, &cut);
        // The 104 px line from x = 12 to 115 crosses the 13 vertical tile edges at x = 16 to 112.
        assert_eq!(total, 13);
        assert_eq!(broken, 1);
    }

    #[test]
    fn bootstrap_is_seeded_and_brackets_the_mean() {
        let v: Vec<f64> = (0..50).map(|i| f64::from(i % 7)).collect();
        let a = bootstrap(&v, 3);
        assert_eq!(a, bootstrap(&v, 3));
        assert!(a.1 <= a.0 && a.0 <= a.2 && a.1 < a.2);
    }

    #[test]
    fn indexed_png_has_two_bit_header() {
        let p = png(5, 2, &[0, 1, 2, 3, 3, 0, 0, 0, 0, 0]);
        assert_eq!(&p[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&p[24..26], &[2, 3]);
    }

    #[test]
    fn pinned_stroke_index_covers_every_imagine_class() {
        let words: Vec<_> = rows().map(|r| r.0).collect();
        assert_eq!(words, learn::rows().map(|r| r.0).collect::<Vec<_>>());
        assert!(rows().all(|r| r.3.len() == 64 && r.2 > 0));
    }
}
