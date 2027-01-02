//! A small offline painter for The Bell Below. Scenes are painted as light
//! values over three or four NES palette ramps, dithered to two bits a pixel,
//! then reduced to one 4 KiB pattern page. All artwork is drawn by code here.

pub const W: usize = 256;

/// Every palette is a dark to light ramp, so a pixel that lands in a block with
/// another ramp keeps its brightness and only shifts in hue.
pub type Palettes = [[u8; 4]; 4];

#[derive(Clone, Copy)]
struct Px {
    v: f32,
    ramp: u8,
    glow: bool,
}

#[derive(Clone)]
pub struct Canvas {
    pub h: usize,
    px: Vec<Px>,
}

pub fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut n = (x as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((y as u32).wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(2_246_822_519));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) & 0xFFFF) as f32 / 65535.0
}

fn smooth(x: f32, seed: u32) -> f32 {
    let i = x.floor();
    let f = x - i;
    let u = f * f * (3.0 - 2.0 * f);
    hash(i as i32, 7, seed) * (1.0 - u) + hash(i as i32 + 1, 7, seed) * u
}

/// One-dimensional ridge line noise that repeats every `W` pixels, because the
/// raster water wraps around the screen edge.
pub fn ridge(x: i32, seed: u32, step: f32) -> f32 {
    let cells = (W as f32 / step).round();
    let t = x.rem_euclid(W as i32) as f32 / W as f32 * cells;
    let wrap = |t: f32, n: f32, s: u32| {
        let i = t.floor();
        let f = t - i;
        let u = f * f * (3.0 - 2.0 * f);
        hash((i.rem_euclid(n)) as i32, 3, s) * (1.0 - u)
            + hash(((i + 1.0).rem_euclid(n)) as i32, 3, s) * u
    };
    wrap(t, cells, seed) * 0.65
        + wrap(t * 2.0, cells * 2.0, seed + 1) * 0.25
        + wrap(t * 5.0, cells * 5.0, seed + 2) * 0.10
}

impl Canvas {
    pub fn new(h: usize) -> Self {
        Self { h, px: vec![Px { v: 0.0, ramp: 0, glow: false }; W * h] }
    }
    pub fn set(&mut self, x: i32, y: i32, ramp: u8, v: f32) {
        if (0..W as i32).contains(&x) && (0..self.h as i32).contains(&y) {
            self.px[y as usize * W + x as usize] = Px { v, ramp, glow: false };
        }
    }
    pub fn glow(&mut self, x: i32, y: i32, ramp: u8, v: f32) {
        if (0..W as i32).contains(&x) && (0..self.h as i32).contains(&y) {
            self.px[y as usize * W + x as usize] = Px { v, ramp, glow: true };
        }
    }
    pub fn get(&self, x: i32, y: i32) -> f32 {
        if (0..W as i32).contains(&x) && (0..self.h as i32).contains(&y) {
            self.px[y as usize * W + x as usize].v
        } else {
            0.0
        }
    }
    /// Scale an existing pixel, keeping its ramp.
    pub fn mul(&mut self, x: i32, y: i32, k: f32) {
        if (0..W as i32).contains(&x) && (0..self.h as i32).contains(&y) {
            self.px[y as usize * W + x as usize].v *= k;
        }
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, ramp: u8, v: f32) {
        self.fill(x, y, w, h, ramp, |_, _| v);
    }
    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, ramp: u8, f: impl Fn(i32, i32) -> f32) {
        for j in y..y + h {
            for i in x..x + w {
                self.set(i, j, ramp, f(i, j));
            }
        }
    }
    pub fn lamp(&mut self, x: i32, y: i32, w: i32, h: i32, ramp: u8, v: f32) {
        for j in y..y + h {
            for i in x..x + w {
                self.glow(i, j, ramp, v);
            }
        }
    }
    pub fn poly(&mut self, pts: &[(i32, i32)], ramp: u8, f: impl Fn(i32, i32) -> f32) {
        let lo = pts.iter().map(|p| p.1).min().unwrap_or(0);
        let hi = pts.iter().map(|p| p.1).max().unwrap_or(0);
        for y in lo..=hi {
            let fy = y as f32 + 0.5;
            let mut xs: Vec<f32> = Vec::new();
            for i in 0..pts.len() {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                let (ay, by) = (a.1 as f32, b.1 as f32);
                if (ay <= fy) != (by <= fy) {
                    xs.push(a.0 as f32 + (fy - ay) / (by - ay) * (b.0 - a.0) as f32);
                }
            }
            xs.sort_by(f32::total_cmp);
            for pair in xs.as_chunks::<2>().0 {
                for x in pair[0].round() as i32..pair[1].round() as i32 {
                    self.set(x, y, ramp, f(x, y));
                }
            }
        }
    }
    pub fn disc(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, ramp: u8, f: impl Fn(f32, f32) -> f32) {
        for y in (cy - ry).floor() as i32..=(cy + ry).ceil() as i32 {
            for x in (cx - rx).floor() as i32..=(cx + rx).ceil() as i32 {
                let (dx, dy) = ((x as f32 + 0.5 - cx) / rx, (y as f32 + 0.5 - cy) / ry);
                if dx * dx + dy * dy <= 1.0 {
                    self.set(x, y, ramp, f(dx, dy));
                }
            }
        }
    }
    pub fn line(&mut self, a: (i32, i32), b: (i32, i32), ramp: u8, v: f32) {
        let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1);
        for i in 0..=n {
            let t = i as f32 / n as f32;
            let x = a.0 as f32 + (b.0 - a.0) as f32 * t;
            let y = a.1 as f32 + (b.1 - a.1) as f32 * t;
            self.set(x.round() as i32, y.round() as i32, ramp, v);
        }
    }
    /// Multiply painted surfaces by ambient light plus point lights.
    /// Each light is (x, y, radius, strength, ramp). Strong light also tints.
    pub fn light(&mut self, ambient: f32, lamps: &[(f32, f32, f32, f32, u8)]) {
        for y in 0..self.h {
            for x in 0..W {
                let p = &mut self.px[y * W + x];
                if p.glow {
                    continue;
                }
                let mut sum = ambient;
                let mut best = (0.0, p.ramp);
                for &(lx, ly, r, s, ramp) in lamps {
                    let d = ((x as f32 - lx).powi(2) + (y as f32 - ly).powi(2) * 1.15).sqrt() / r;
                    let a = s * (1.0 - d).max(0.0).powf(1.4);
                    sum += a;
                    if a > best.0 {
                        best = (a, ramp);
                    }
                }
                p.v *= sum;
                if best.0 > 0.38 {
                    p.ramp = best.1;
                }
            }
        }
    }
    /// Copy another canvas upside down: raster water reads picture lines from
    /// the waterline upward, so a picture for the water is stored flipped.
    pub fn flip_from(&mut self, top: usize, src: &Canvas) {
        for y in 0..src.h.min(top + 1) {
            for x in 0..W {
                self.px[(top - y) * W + x] = src.px[y * W + x];
            }
        }
    }
    /// Stamp a word from large letters drawn with strokes.
    pub fn dither(&self) -> (Vec<u8>, Vec<u8>) {
        const BAYER: [[f32; 4]; 4] = [
            [0.0, 8.0, 2.0, 10.0],
            [12.0, 4.0, 14.0, 6.0],
            [3.0, 11.0, 1.0, 9.0],
            [15.0, 7.0, 13.0, 5.0],
        ];
        let blocks = self.h.div_ceil(16);
        let mut attrs = vec![0u8; 16 * blocks];
        for by in 0..blocks {
            for bx in 0..16 {
                let mut score = [0.0f32; 4];
                for y in by * 16..((by + 1) * 16).min(self.h) {
                    for x in bx * 16..bx * 16 + 16 {
                        let p = self.px[y * W + x];
                        score[usize::from(p.ramp)] += p.v.clamp(0.0, 1.0) + if p.glow { 1.0 } else { 0.02 };
                    }
                }
                let best = (0..4).max_by(|&a, &b| score[a].total_cmp(&score[b])).unwrap_or(0);
                attrs[by * 16 + bx] = best as u8;
            }
        }
        let mut out = vec![0u8; W * self.h];
        for y in 0..self.h {
            for x in 0..W {
                let v = self.px[y * W + x].v.clamp(0.0, 1.0) * 3.0;
                let base = v.floor();
                // Quarter steps keep the number of distinct dither tiles small.
                let frac = ((v - base) * 4.0).round() / 4.0;
                let up = frac > (BAYER[y % 4][x % 4] + 0.5) / 16.0;
                out[y * W + x] = (base as u8 + u8::from(up)).min(3);
            }
        }
        (out, attrs)
    }
}

pub type Tile = [u8; 64];

pub fn cut(px: &[u8], rows: usize) -> Vec<Tile> {
    let mut out = Vec::with_capacity(rows * 32);
    for ty in 0..rows {
        for tx in 0..32 {
            let mut t = [0u8; 64];
            for y in 0..8 {
                for x in 0..8 {
                    t[y * 8 + x] = px[(ty * 8 + y) * W + tx * 8 + x];
                }
            }
            out.push(t);
        }
    }
    out
}

pub fn encode(t: &Tile) -> [u8; 16] {
    let mut b = [0u8; 16];
    for y in 0..8 {
        for x in 0..8 {
            let c = t[y * 8 + x];
            b[y] |= (c & 1) << (7 - x);
            b[y + 8] |= (c >> 1) << (7 - x);
        }
    }
    b
}

/// Visible difference between two tiles. Two dither phases of one tone are
/// close. An edge in another place is not.
fn distance(a: &Tile, b: &Tile) -> u32 {
    let mut d = 0u32;
    for y in 0..4 {
        for x in 0..4 {
            let at = |t: &Tile| {
                i32::from(t[y * 16 + x * 2])
                    + i32::from(t[y * 16 + x * 2 + 1])
                    + i32::from(t[y * 16 + 8 + x * 2])
                    + i32::from(t[y * 16 + 9 + x * 2])
            };
            d += ((at(a) - at(b)).pow(2) * 3) as u32;
        }
    }
    d + a.iter().zip(b).map(|(p, q)| (i32::from(*p) - i32::from(*q)).pow(2) as u32).sum::<u32>()
}

pub struct Reduced {
    pub tiles: Vec<Tile>,
    pub map: Vec<u8>,
    pub before: usize,
    pub worst: u32,
}

/// Merge the least visible tile pairs until the picture fits in `limit` tiles.
pub fn reduce(cells: &[Tile], limit: usize, keep: &[usize]) -> Reduced {
    let mut tiles: Vec<Tile> = vec![[0; 64]];
    let mut count: Vec<u32> = vec![1000];
    let mut pinned = vec![true];
    let mut owner = Vec::with_capacity(cells.len());
    for (i, c) in cells.iter().enumerate() {
        let id = tiles.iter().position(|t| t == c).unwrap_or_else(|| {
            tiles.push(*c);
            count.push(0);
            pinned.push(false);
            tiles.len() - 1
        });
        count[id] += 1;
        pinned[id] |= keep.contains(&i);
        owner.push(id);
    }
    let before = tiles.len();
    let n = tiles.len();
    let mut into: Vec<usize> = (0..n).collect();
    let mut live = n;
    let mut worst = 0;
    let dist: Vec<Vec<u32>> = tiles.iter().map(|a| tiles.iter().map(|b| distance(a, b)).collect()).collect();
    let mut alive = vec![true; n];
    while live > limit {
        let mut best = (u64::MAX, 0, 0);
        for a in 0..n {
            if !alive[a] || pinned[a] {
                continue;
            }
            for b in 0..n {
                if a == b || !alive[b] || (count[b] < count[a] && !pinned[b]) {
                    continue;
                }
                let cost = u64::from(dist[a][b]) * u64::from(count[a]);
                if cost < best.0 {
                    best = (cost, a, b);
                }
            }
        }
        let (_, a, b) = best;
        worst = worst.max(dist[a][b]);
        alive[a] = false;
        count[b] += count[a];
        for slot in &mut into {
            if *slot == a {
                *slot = b;
            }
        }
        live -= 1;
    }
    let mut ids = vec![0u8; n];
    let mut out = Vec::new();
    for i in 0..n {
        if alive[i] {
            ids[i] = out.len() as u8;
            out.push(tiles[i]);
        }
    }
    Reduced { map: owner.iter().map(|&o| ids[into[o]]).collect(), tiles: out, before, worst }
}

/// Large capital letters for the title, drawn as thick strokes on a 5x7 cell.
#[allow(clippy::too_many_arguments)]
pub fn letter(c: &mut Canvas, ch: char, x: i32, y: i32, size: (i32, i32), ramp: u8, v: impl Fn(i32, i32) -> f32, flip: bool) {
    let (w, h) = size;
    let t = (w / 4).max(3);
    let thin = (t / 2).max(2);
    let mut put = |px: i32, py: i32| {
        let yy = if flip { y + h - 1 - py } else { y + py };
        c.glow(x + px, yy, ramp, v(x + px, yy));
    };
    let mut bar = |bx: i32, by: i32, bw: i32, bh: i32| {
        for j in by..by + bh {
            for i in bx..bx + bw {
                put(i, j);
            }
        }
    };
    let mid = h / 2 - thin / 2;
    match ch {
        'T' => {
            bar(0, 0, w, thin);
            bar(0, 0, thin, thin + 2);
            bar(w - thin, 0, thin, thin + 2);
            bar(w / 2 - t / 2, 0, t, h);
            bar(w / 2 - t / 2 - 2, h - thin, t + 4, thin);
        }
        'H' => {
            bar(0, 0, t, h);
            bar(w - t, 0, t, h);
            bar(0, mid, w, thin);
            bar(-1, 0, t + 2, thin);
            bar(w - t - 1, 0, t + 2, thin);
            bar(-1, h - thin, t + 2, thin);
            bar(w - t - 1, h - thin, t + 2, thin);
        }
        'E' | 'L' => {
            bar(1, 0, t, h);
            bar(0, 0, t + 2, thin);
            bar(0, h - thin, w, thin);
            bar(w - thin, h - thin - 3, thin, 3);
            if ch == 'E' {
                bar(0, 0, w, thin);
                bar(w - thin, 0, thin, thin + 3);
                bar(0, mid, w - t, thin);
                bar(w - t - thin, mid - 2, thin, thin + 4);
            }
        }
        'B' => {
            bar(1, 0, t, h);
            bar(0, 0, w - 2, thin);
            bar(0, mid, w - 2, thin);
            bar(0, h - thin, w - 2, thin);
            bar(w - t - 1, 1, t, mid);
            bar(w - t, mid + 1, t, h - mid - 2);
        }
        'O' => {
            bar(0, 2, t, h - 4);
            bar(w - t, 2, t, h - 4);
            bar(2, 0, w - 4, thin);
            bar(2, h - thin, w - 4, thin);
            bar(1, 1, w - 2, thin);
            bar(1, h - thin - 1, w - 2, thin);
        }
        'W' => {
            for j in 0..h {
                let s = j * (w / 4) / h;
                bar(s, j, t, 1);
                bar(w / 2 - s, j, thin + 1, 1);
                bar(w / 2 + s - 1, j, t, 1);
                bar(w - thin - s, j, thin, 1);
            }
            bar(-1, 0, t + 2, thin);
            bar(w - t, 0, t + 1, thin);
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
pub fn word(c: &mut Canvas, text: &str, x: i32, y: i32, size: (i32, i32), gap: i32, ramp: u8, v: impl Fn(i32, i32) -> f32 + Copy, flip: bool) {
    let mut at = x;
    for ch in text.chars() {
        if ch != ' ' {
            letter(c, ch, at, y, size, ramp, v, flip);
        }
        at += size.0 + gap;
    }
}

pub fn mist(x: i32, seed: u32, scale: f32) -> f32 {
    smooth(x as f32 / scale, seed)
}
