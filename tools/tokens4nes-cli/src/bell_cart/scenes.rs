//! The places of Venn. Every picture is 256x128 except the title, which
//! fills the screen.
use super::paint::{Canvas, Palettes, hash, mist, ridge, word};

pub const SCENE_H: usize = 128;
pub const LAMP: [u8; 4] = [0x0F, 0x07, 0x27, 0x37];
const NIGHT: [u8; 4] = [0x0F, 0x01, 0x11, 0x31];
const DROWNED: [u8; 4] = [0x0F, 0x0B, 0x1B, 0x3B];
const SLATE: [u8; 4] = [0x0F, 0x00, 0x10, 0x30];
const WOOD: [u8; 4] = [0x0F, 0x07, 0x17, 0x27];
const TEAL: [u8; 4] = [0x0F, 0x0C, 0x1C, 0x3C];

/// First raster line of the water, and how many lines it covers.
pub const TITLE_WATER: usize = 128;
pub const TITLE_LINES: usize = 64;
pub const SHORE_WATER: usize = 80;
pub const SHORE_LINES: usize = 48;

pub struct Scene {
    pub name: &'static str,
    pub pal: Palettes,
    pub top: Canvas,
    /// Second picture for the raster water, already stored upside down.
    pub under: Option<Canvas>,
}

fn sky(c: &mut Canvas, h: i32, moon: Option<(i32, i32)>) {
    c.fill(0, 0, 256, h, 0, |_, y| {
        let t = y as f32 / h as f32;
        0.06 + 0.42 * t * t
    });
    for i in 0..46 {
        let x = (hash(i, 1, 90) * 255.0) as i32;
        let y = (hash(i, 2, 90) * h as f32 * 0.62) as i32;
        c.glow(x, y, 0, if i % 5 == 0 { 1.0 } else { 0.67 });
    }
    if let Some((mx, my)) = moon {
        for y in -22..=22i32 {
            for x in -22..=22i32 {
                let d = ((x * x + y * y) as f32).sqrt();
                if d > 10.5 && d < 22.0 {
                    let v = c.get(mx + x, my + y) + 0.30 * (1.0 - (d - 10.0) / 12.0);
                    c.set(mx + x, my + y, 0, v);
                }
            }
        }
        for y in -10..=10i32 {
            for x in -10..=10i32 {
                if x * x + y * y <= 104 {
                    let sea = [(-3, -3, 7), (3, 2, 5), (-2, 5, 2), (4, -5, 2)].iter().any(|&(a, b, r)| (x - a).pow(2) + (y - b).pow(2) <= r);
                    let limb = (x + 3).pow(2) + (y + 3).pow(2) > 132;
                    c.glow(mx + x, my + y, 0, if sea || limb { 0.67 } else { 1.0 });
                }
            }
        }
    }
}

fn hills(c: &mut Canvas, base: i32, tall: f32, seed: u32, ramp: u8, v: f32, snow: bool) {
    for x in 0..256 {
        let top = base - (ridge(x, seed, 34.0) * tall) as i32;
        let slope = ridge(x + 3, seed, 34.0) - ridge(x, seed, 34.0);
        for y in top..base + 4 {
            let depth = (y - top) as f32;
            let lit = if slope < 0.0 { 1.35 } else { 0.75 };
            let cap = if snow && depth < 5.0 + 5.0 * hash(x / 2, 1, seed) { 0.28 } else { 0.0 };
            c.set(x, y, ramp, v * lit + cap * lit);
        }
    }
}

/// A house with a gable facing us. `warm` windows are lit.
#[allow(clippy::too_many_arguments)]
fn house(c: &mut Canvas, x: i32, base: i32, w: i32, h: i32, ramp: u8, lamp: u8, v: f32, lit: u32) {
    let roof = w / 2 + 1;
    c.fill(x, base - h, w, h, ramp, |_, _| v);
    c.poly(&[(x - 2, base - h), (x + w / 2, base - h - roof), (x + w + 2, base - h)], ramp, |px, _| {
        if px > x + w / 2 { v * 0.4 } else { v * 1.7 }
    });
    let cols = (w - 3) / 6;
    for r in 0..(h - 3) / 8 {
        for k in 0..cols {
            let on = hash(x + k, r, lit) > 0.42;
            let (wx, wy) = (x + 3 + k * 6, base - h + 3 + r * 8);
            if on {
                c.lamp(wx, wy, 3, 4, lamp, 0.9);
                c.glow(wx + 1, wy, lamp, 0.67);
            } else {
                c.rect(wx, wy, 3, 4, ramp, 0.0);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn bell_tower(c: &mut Canvas, x: i32, base: i32, h: i32, ramp: u8, lamp: u8, v: f32, lit: bool) {
    let w = 18;
    c.fill(x, base - h, w, h, ramp, |px, _| if px < x + 6 { v * 1.5 } else { v * 0.8 });
    c.rect(x - 2, base - h, w + 4, 2, ramp, v * 1.9);
    c.rect(x - 2, base - h + 19, w + 4, 2, ramp, v * 1.9);
    c.poly(&[(x - 3, base - h), (x + w / 2, base - h - 24), (x + w + 3, base - h)], ramp, |px, _| {
        if px < x + w / 2 { v * 2.0 } else { v * 0.5 }
    });
    c.line((x + w / 2, base - h - 30), (x + w / 2, base - h - 24), ramp, v * 2.0);
    c.line((x + w / 2 - 2, base - h - 28), (x + w / 2 + 2, base - h - 28), ramp, v * 2.0);
    // Bell chamber.
    c.fill(x + 3, base - h + 4, w - 6, 15, ramp, |_, _| 0.0);
    if lit {
        c.lamp(x + 3, base - h + 4, w - 6, 15, lamp, 0.67);
    }
    let (bx, by) = (x + w / 2, base - h + 6);
    for j in 0..9 {
        let half = [1, 2, 3, 3, 3, 4, 4, 5, 0][j as usize];
        for i in -half..=half {
            c.glow(bx + i, by + j, lamp, if lit { 0.0 } else if i < 0 { 0.67 } else { 0.33 });
        }
    }
    c.rect(x + 7, base - 12, 5, 12, ramp, 0.0);
    c.rect(x + 7, base - h + 28, 4, 7, ramp, if lit { 1.0 } else { 0.0 });
}

fn town(c: &mut Canvas, base: i32, ramp: u8, lamp: u8, v: f32, seed: u32) {
    for &(x, w, h, up) in &[
        (4, 20, 15, 0), (28, 15, 20, 2), (46, 24, 17, 5), (74, 16, 26, 4), (93, 20, 19, 2),
        (142, 24, 23, 3), (169, 15, 18, 6), (187, 21, 27, 3), (211, 17, 16, 1), (231, 21, 21, 0),
    ] {
        house(c, x, base - up, w, h + up, ramp, lamp, v * (0.75 + 0.5 * hash(x, 1, seed)), seed + x as u32);
    }
    for &(x, h) in &[(0, 8), (26, 12), (71, 10), (114, 8), (139, 9), (185, 11), (209, 8), (229, 10), (253, 9)] {
        for y in 0..h {
            let half = y / 3 + 1;
            c.rect(x - half, base - h + y, half * 2 + 1, 1, ramp, 0.05);
        }
    }
}

pub fn title() -> Scene {
    let pal = [NIGHT, [0x0F, 0x03, 0x13, 0x35], DROWNED, LAMP];
    let mut c = Canvas::new(240);
    sky(&mut c, 128, None);
    c.fill(0, 64, 256, 64, 0, |_, y| 0.05 + 0.45 * ((y - 64) as f32 / 48.0).min(1.0));
    c.fill(0, 0, 256, 64, 0, |_, _| 0.0);
    for i in 0..40 {
        let (x, y) = ((hash(i, 1, 91) * 255.0) as i32, (hash(i, 2, 91) * 84.0) as i32);
        c.glow(x, y, 0, if i % 4 == 0 { 1.0 } else { 0.67 });
    }
    hills(&mut c, 112, 34.0, 11, 0, 0.30, true);
    hills(&mut c, 122, 26.0, 23, 1, 0.24, false);
    town(&mut c, 126, 1, 3, 0.30, 3);
    bell_tower(&mut c, 119, 126, 34, 1, 3, 0.36, false);
    word(&mut c, "THE", 101, 8, (14, 16), 5, 3, |_, y| if y < 13 { 1.0 } else { 0.67 }, false);
    word(&mut c, "BELL", 56, 30, (30, 30), 9, 3, |_, y| if y < 40 { 1.0 } else { 0.67 }, false);
    c.rect(0, 126, 256, 2, 1, 0.1);
    for x in 0..256 {
        c.glow(x, 127, 0, if hash(x / 3, 0, 1) > 0.45 { 0.67 } else { 0.33 });
    }
    c.rect(0, 128, 256, 112, 0, 0.0);
    let mut d = Canvas::new(128);
    drowned(&mut d, 104, 128, true);
    // Only what the water can reach is worth tiles.
    d.rect(0, TITLE_LINES as i32 + 8, 256, 128, 2, 0.0);
    let mut under = Canvas::new(240);
    under.flip_from(127, &d);
    Scene { name: "TITLE", pal, top: c, under: Some(under) }
}

/// The street under the tarn, as the water shows it: upright, green, lit.
fn drowned(d: &mut Canvas, base: i32, h: i32, lettering: bool) {
    d.fill(0, 0, 256, h, 2, |x, y| {
        let shaft = mist(x + y / 2, 40, 17.0);
        0.10 + 0.30 * (1.0 - y as f32 / h as f32) * shaft + if (x + y / 2) % 64 < 3 { 0.06 } else { 0.0 }
    });
    let k = if lettering { 1.0 } else { 0.72 };
    for &(x, w, hh) in &[(6, 22, 26), (34, 18, 18), (57, 26, 32), (88, 20, 22), (150, 22, 30), (177, 18, 20), (200, 26, 27), (232, 20, 18)] {
        house(d, x, base, w, (hh as f32 * k) as i32, 2, 2, 0.30, 70 + x as u32);
    }
    bell_tower(d, 120, base, if lettering { 30 } else { 26 }, 2, 3, 0.42, true);
    d.fill(0, base, 256, h - base, 2, |x, y| {
        let stone = (x + (y / 4 % 2) * 6) % 12 == 0 || y % 4 == 0;
        if stone { 0.0 } else { 0.30 - 0.20 * (y - base) as f32 / (h - base).max(1) as f32 }
    });
    for i in 0..26 {
        let x = (hash(i, 4, 31) * 255.0) as i32;
        let y = (hash(i, 5, 31) * base as f32) as i32;
        d.glow(x, y, 2, 1.0);
    }
    if lettering {
        d.rect(0, 8, 256, 40, 2, 0.0);
        word(d, "BELOW", 40, 14, (28, 28), 9, 2, |_, y| if y < 24 { 1.0 } else { 0.67 }, false);
    }
}

pub fn shore() -> Scene {
    let pal = [NIGHT, [0x0F, 0x03, 0x13, 0x35], DROWNED, LAMP];
    let mut c = Canvas::new(SCENE_H);
    sky(&mut c, 80, Some((206, 22)));
    hills(&mut c, 70, 42.0, 11, 0, 0.30, true);
    hills(&mut c, 76, 22.0, 23, 1, 0.24, false);
    town(&mut c, 78, 1, 3, 0.30, 3);
    bell_tower(&mut c, 119, 78, 38, 1, 3, 0.36, false);
    c.rect(0, 78, 256, 1, 1, 0.1);
    for x in 0..256 {
        c.glow(x, 79, 0, if hash(x / 3, 0, 1) > 0.45 { 0.67 } else { 0.33 });
    }
    c.rect(0, 80, 256, 48, 0, 0.0);
    let mut d = Canvas::new(80);
    drowned(&mut d, 46, 80, false);
    let mut under = Canvas::new(SCENE_H);
    under.flip_from(79, &d);
    Scene { name: "SHORE", pal, top: c, under: Some(under) }
}

fn cobbles(c: &mut Canvas, y0: i32, y1: i32, ramp: u8, v: f32) {
    c.fill(0, y0, 256, y1 - y0, ramp, |x, y| {
        let depth = (y - y0) as f32 / (y1 - y0) as f32;
        let row = (depth.sqrt() * 9.0) as i32;
        let width = 10 + row * 2;
        let sx = x - 128 + row * 5;
        let gap = sx.rem_euclid(width) == 0 || ((depth.sqrt() * 9.0).fract() < 0.16);
        if gap { v * 0.25 } else { v * (0.75 + 0.5 * hash(sx.div_euclid(width), row, 77)) }
    });
}

#[allow(clippy::too_many_arguments)]
fn bricks(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, ramp: u8, v: f32, size: (i32, i32)) {
    c.fill(x, y, w, h, ramp, |px, py| {
        let row = (py - y).div_euclid(size.1);
        let col = (px - x + row % 2 * size.0 / 2).div_euclid(size.0);
        let seam = (py - y).rem_euclid(size.1) == 0 || (px - x + row % 2 * size.0 / 2).rem_euclid(size.0) == 0;
        if seam { v * 0.45 } else { v * (0.85 + 0.3 * hash(col, row, 13)) }
    });
}

#[allow(clippy::too_many_arguments)]
fn planks(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, ramp: u8, v: f32, pitch: i32) {
    c.fill(x, y, w, h, ramp, |px, py| {
        let k = (px - x).rem_euclid(pitch);
        if k == 0 { v * 0.3 } else if k == 1 { v * 1.25 } else { v * (0.9 + 0.2 * hash(px, py / 9, 17)) }
    });
}

fn window(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, ramp: u8, v: f32) {
    c.rect(x - 2, y - 2, w + 4, h + 4, ramp, 0.12);
    c.lamp(x, y, w, h, ramp, v);
    c.fill(x, y + h / 2, w, 1, ramp, |_, _| 0.1);
    c.fill(x + w / 2, y, 1, h, ramp, |_, _| 0.1);
}

pub fn square() -> Scene {
    let pal = [NIGHT, [0x0F, 0x03, 0x13, 0x35], SLATE, LAMP];
    let mut c = Canvas::new(SCENE_H);
    sky(&mut c, 92, Some((154, 26)));
    hills(&mut c, 84, 30.0, 11, 0, 0.28, true);
    // Hall on the left, Stove on the right, tower behind.
    bell_tower(&mut c, 120, 92, 62, 1, 3, 0.55, false);
    bricks(&mut c, 0, 36, 92, 60, 1, 0.52, (10, 5));
    c.poly(&[(0, 14), (76, 14), (100, 38), (0, 38)], 1, |x, y| if (x + y * 2) % 9 == 0 || y % 5 == 0 { 0.1 } else { 0.34 });
    for i in 0..3 {
        window(&mut c, 8 + i * 28, 46, 13, 17, 3, 0.9);
    }
    c.rect(62, 72, 20, 24, 1, 0.1);
    planks(&mut c, 64, 74, 16, 22, 3, 0.4, 4);
    bricks(&mut c, 176, 46, 80, 50, 1, 0.45, (9, 5));
    c.poly(&[(164, 48), (190, 20), (256, 20), (256, 48)], 1, |x, y| if (x - y) % 8 == 0 || y % 5 == 0 { 0.05 } else { 0.28 });
    c.rect(226, 8, 12, 14, 1, 0.5);
    window(&mut c, 186, 56, 16, 14, 3, 1.0);
    window(&mut c, 232, 56, 16, 14, 3, 1.0);
    planks(&mut c, 208, 64, 17, 32, 3, 0.55, 4);
    cobbles(&mut c, 95, 136, 2, 0.55);
    // Public sign.
    c.rect(104, 84, 4, 32, 3, 0.5);
    c.rect(148, 84, 4, 32, 3, 0.5);
    c.rect(98, 76, 60, 24, 3, 0.25);
    c.fill(100, 78, 56, 20, 3, |_, y| if y % 7 == 0 { 0.5 } else { 0.66 });
    for r in 0..3 {
        for x in (106..148).step_by(2) {
            if hash(x, r, 3) > 0.25 && !(r == 1 && (120..140).contains(&x)) {
                c.set(x, 82 + r * 5, 3, 0.0);
                c.set(x + 1, 82 + r * 5, 3, 0.0);
                c.set(x, 83 + r * 5, 3, 0.2);
            }
        }
    }
    c.light(0.62, &[(194.0, 78.0, 54.0, 0.8, 3), (30.0, 74.0, 56.0, 0.6, 3), (128.0, 84.0, 40.0, 0.5, 3)]);
    Scene { name: "SQUARE", pal, top: c, under: None }
}

pub fn hall() -> Scene {
    let pal = [NIGHT, WOOD, SLATE, LAMP];
    let mut c = Canvas::new(SCENE_H);
    planks(&mut c, 0, 0, 256, 92, 1, 0.55, 16);
    c.rect(0, 62, 256, 3, 1, 0.8);
    c.rect(0, 65, 256, 1, 1, 0.1);
    for i in 0..5 {
        c.fill(i * 56 - 4, 0, 8, 92, 1, |x, _| 0.35 + 0.08 * ((x - i * 56) % 8) as f32);
    }
    // Tall window with the tower outside.
    c.rect(96, 8, 64, 54, 1, 0.15);
    for y in 10..60 {
        for x in 98..158 {
            let arch = y < 24 && ((x - 128) * (x - 128)) / 2 + (y - 24) * (y - 24) * 3 > 460;
            if !arch {
                c.glow(x, y, 0, 0.10 + 0.34 * (y - 10) as f32 / 50.0);
            }
        }
    }
    for i in 0..9 {
        c.glow(100 + (hash(i, 1, 6) * 56.0) as i32, 20 + (hash(i, 2, 6) * 20.0) as i32, 0, 1.0);
    }
    for y in 26..60 {
        for x in 121..135 {
            c.glow(x, y, 0, if y < 34 && (x - 128).abs() > (y - 26) / 2 + 1 { 0.3 } else if x < 126 { 0.33 } else { 0.05 });
        }
    }
    for &x in &[108, 128, 148] {
        c.fill(x, 10, 2, 50, 1, |_, _| 0.1);
    }
    c.rect(98, 36, 60, 2, 1, 0.1);
    // Shelves of ledgers.
    for &(sx, n) in &[(8, 74), (176, 74)] {
        c.rect(sx, 8, n, 84, 1, 0.12);
        for r in 0..4 {
            let y = 12 + r * 20;
            let mut x = sx + 3;
            while x < sx + n - 6 {
                let w = 3 + (hash(x, r, 21) * 4.0) as i32;
                let h = 11 + (hash(x, r, 22) * 5.0) as i32;
                let v = 0.35 + 0.5 * hash(x, r, 23);
                let ramp = if hash(x, r, 24) > 0.6 { 2 } else { 1 };
                c.rect(x, y + 16 - h, w, h, ramp, v);
                c.rect(x, y + 19 - h, w, 1, ramp, v * 0.4);
                x += w + 1;
            }
            c.rect(sx, y + 16, n, 3, 1, 0.75);
        }
    }
    planks(&mut c, 0, 92, 256, 44, 1, 0.40, 22);
    // Desk, register and lamp.
    c.poly(&[(64, 94), (192, 94), (206, 108), (50, 108)], 1, |x, y| 0.75 + 0.1 * ((x + y * 3) % 7 == 0) as i32 as f32);
    c.rect(50, 108, 156, 24, 1, 0.38);
    for i in 0..3 {
        c.rect(58 + i * 50, 112, 40, 16, 1, 0.52);
        c.rect(76 + i * 50, 119, 4, 2, 3, 1.0);
    }
    c.lamp(180, 78, 8, 11, 3, 1.0);
    c.rect(182, 72, 4, 6, 1, 0.5);
    c.rect(178, 89, 12, 5, 1, 0.9);
    c.light(0.42, &[(184.0, 84.0, 96.0, 1.25, 3), (128.0, 30.0, 60.0, 0.25, 0)]);
    // The register, open at page four. One line on the right page is bare.
    for y in 93..109i32 {
        let lean = (y - 93) / 3;
        for x in 94 - lean..162 + lean {
            let gutter = (x - 128).abs();
            let edge = y == 93 || y >= 107 || x == 94 - lean || x == 161 + lean;
            let text = (y - 93) % 3 == 2 && (4..30).contains(&gutter) && hash(x / 2, y, 77) > 0.25 && !(x > 128 && y == 101);
            c.glow(x, y, 3, if edge || gutter == 0 { 0.0 } else if text { 0.33 } else if gutter < 3 { 0.67 } else { 1.0 });
        }
    }
    Scene { name: "HALL", pal, top: c, under: None }
}

/// Tile rows and columns the swinging bell may touch.
pub const BELL_ROW: usize = 2;
pub const BELL_COL: usize = 10;
pub const BELL_ROWS: usize = 8;
pub const BELL_COLS: usize = 12;

pub fn belfry() -> Scene {
    belfry_leaning(0)
}

/// The belfry with the bell swung `lean` tenths about its headstock. Only the
/// tiles around the bell differ.
pub fn belfry_leaning(lean: i32) -> Scene {
    let pal = [NIGHT, WOOD, SLATE, LAMP];
    let mut c = Canvas::new(SCENE_H);
    bricks(&mut c, 0, 0, 256, 136, 2, 0.42, (16, 8));
    // Two open arches over the valley.
    for &(ax, aw) in &[(14i32, 54i32), (188, 54)] {
        for y in 14i32..98 {
            for x in ax..ax + aw {
                let mid = ax + aw / 2;
                let r = aw / 2;
                if y < 14 + r && (x - mid).pow(2) + (y - 14 - r).pow(2) > r * r {
                    continue;
                }
                let star = hash(x, y, 61) > 0.988 && y < 60;
                let ridge_top = 72 - (ridge(x, 11, 34.0) * 26.0) as i32;
                let v = if star { 1.0 } else if y > ridge_top { 0.12 } else { 0.06 + 0.4 * ((y - 14) as f32 / 84.0) };
                c.glow(x, y, 0, v);
            }
        }
        c.rect(ax - 3, 98, aw + 6, 5, 2, 0.8);
    }
    for i in 0..7 {
        c.lamp(20 + i * 7, 86 - (i % 3) * 3, 2, 2, 3, 0.9);
    }
    // Bell frame.
    planks(&mut c, 64, 8, 128, 9, 1, 0.8, 32);
    c.rect(70, 17, 7, 119, 1, 0.55);
    c.rect(179, 17, 7, 119, 1, 0.45);
    // Floor boards.
    c.poly(&[(0, 112), (256, 112), (256, 136), (0, 136)], 1, |x, y| {
        let k = (x - 128) * 20 / (y - 88);
        if k.rem_euclid(12) == 0 { 0.1 } else { 0.42 + 0.12 * hash(k.div_euclid(12), 1, 9) }
    });
    // The loft behind the bell is dark, so the bronze reads cleanly.
    c.rect(80, 17, 96, 79, 3, 0.0);
    bell(&mut c, 128, 20, lean);
    // Rope, knot and the wax.
    for y in 80..126 {
        c.set(128, y, 3, if y % 3 == 0 { 0.4 } else { 0.8 });
        c.set(129, y, 3, if y % 3 == 1 { 0.2 } else { 0.5 });
    }
    c.disc(128.5, 104.0, 4.5, 4.0, 3, |x, y| if (x + y).abs() < 0.3 { 0.3 } else { 0.85 });
    c.light(0.7, &[(128.0, 112.0, 60.0, 0.55, 3)]);
    Scene { name: "BELFRY", pal, top: c, under: None }
}

/// The great bell. `lean` swings it about its headstock, in tenths.
pub fn bell(c: &mut Canvas, cx: i32, top: i32, lean: i32) {
    let l = lean as f32 / 10.0;
    for y in 0..52 {
        let t = y as f32 / 51.0;
        let half = if y < 7 { 7.0 + (y as f32 * 13.0).sqrt() } else { 17.0 + 5.0 * t + if t > 0.62 { (t - 0.62).powi(2) * 58.0 } else { 0.0 } };
        let off = l * y as f32 * 0.5;
        for x in -(half as i32)..=(half as i32) {
            let n = x as f32 / half;
            let shine = (1.0 - (n + 0.35).abs() * 1.3).max(0.08);
            let band = (36..38).contains(&y) || (9..11).contains(&y);
            let v = if band { 0.2 } else if y > 48 { 0.9 - 0.3 * n } else { 0.3 + 0.7 * shine };
            c.glow(cx + x + off as i32, top + y, 3, v);
        }
    }
    c.rect(cx - 6, top - 4, 13, 4, 1, 0.7);
    let off = (l * 30.0) as i32;
    c.disc((cx + off) as f32, (top + 54) as f32, 4.0, 4.0, 3, |x, _| if x < 0.0 { 0.7 } else { 0.3 });
}

pub fn stove() -> Scene {
    let pal = [NIGHT, WOOD, [0x0F, 0x06, 0x16, 0x27], LAMP];
    let mut c = Canvas::new(SCENE_H);
    planks(&mut c, 0, 0, 256, 100, 1, 0.48, 20);
    for i in 0..5 {
        c.fill(0, 3 + i, 256, 1, 1, |_, _| 0.2);
        c.fill(i * 62 - 6, 0, 10, 14, 1, |_, _| 0.75);
    }
    c.rect(0, 14, 256, 4, 1, 0.8);
    c.rect(0, 18, 256, 2, 1, 0.08);
    // Chimney and the stove.
    bricks(&mut c, 92, 0, 72, 104, 2, 0.55, (12, 6));
    c.rect(84, 50, 88, 6, 1, 0.9);
    c.rect(84, 56, 88, 2, 1, 0.1);
    for y in 62i32..104 {
        for x in 102..154 {
            let r = 26;
            if y < 62 + r && (x - 128i32).pow(2) + (y - 62 - r).pow(2) > r * r {
                continue;
            }
            c.glow(x, y, 2, 0.0);
        }
    }
    for x in 106i32..150 {
        let d = (x - 128).abs() as f32 / 22.0;
        let tall = (28.0 * (1.0 - d * d) * (0.6 + 0.7 * hash(x / 3, 1, 44))) as i32;
        for k in 0..tall {
            let t = k as f32 / tall as f32;
            c.glow(x, 102 - k, 2, if t < 0.45 { 1.0 } else if t < 0.8 { 0.67 } else { 0.33 });
        }
    }
    for i in 0..3 {
        c.poly(&[(104 + i * 6, 104), (150 - i * 5, 98), (152 - i * 5, 101), (106 + i * 6, 107)], 1, |_, y| if y % 2 == 0 { 0.5 } else { 0.1 });
    }
    // Picture of the last cart.
    c.rect(18, 30, 46, 34, 3, 0.67);
    c.rect(21, 33, 40, 28, 3, 0.12);
    c.fill(21, 33, 40, 28, 2, |_, y| if y < 50 { 0.20 } else { 0.10 });
    c.rect(44, 38, 7, 20, 3, 0.5);
    c.lamp(46, 41, 3, 4, 3, 1.0);
    c.rect(25, 50, 14, 6, 3, 0.67);
    c.disc(28.0, 57.0, 2.5, 2.5, 3, |_, _| 0.5);
    c.disc(36.0, 57.0, 2.5, 2.5, 3, |_, _| 0.5);
    // Shelf of cups and a window.
    c.rect(184, 62, 60, 3, 1, 0.9);
    for i in 0..6 {
        c.rect(188 + i * 9, 55, 6, 7, 3, 0.45 + 0.1 * (i % 3) as f32);
        c.rect(194 + i * 9, 57, 1, 3, 3, 0.5);
    }
    c.rect(192, 24, 44, 28, 1, 0.1);
    for y in 26..50 {
        for x in 194..234 {
            c.glow(x, y, 0, if hash(x, y, 5) > 0.98 { 1.0 } else { 0.08 + 0.3 * (y - 26) as f32 / 24.0 });
        }
    }
    c.rect(213, 26, 2, 24, 1, 0.3);
    c.rect(194, 37, 40, 2, 1, 0.3);
    // Floor, bench and table.
    c.poly(&[(0, 104), (256, 104), (256, 136), (0, 136)], 1, |x, y| {
        let k = (x - 128) * 24 / (y - 76);
        if k.rem_euclid(14) == 0 { 0.1 } else { 0.45 }
    });
    c.rect(18, 98, 58, 5, 1, 0.9);
    c.rect(22, 103, 5, 22, 1, 0.4);
    c.rect(67, 103, 5, 22, 1, 0.4);
    c.rect(184, 92, 64, 5, 1, 0.95);
    c.rect(190, 97, 5, 30, 1, 0.4);
    c.rect(236, 97, 5, 30, 1, 0.4);
    c.rect(206, 84, 7, 8, 3, 0.8);
    c.lamp(222, 82, 4, 6, 3, 1.0);
    c.rect(222, 88, 4, 4, 3, 0.67);
    c.light(0.40, &[(128.0, 96.0, 110.0, 1.2, 3), (224.0, 84.0, 46.0, 0.6, 3)]);
    Scene { name: "STOVE", pal, top: c, under: None }
}

pub fn yard() -> Scene {
    let pal = [NIGHT, [0x0F, 0x09, 0x1A, 0x39], SLATE, LAMP];
    let mut c = Canvas::new(SCENE_H);
    sky(&mut c, 96, Some((66, 26)));
    hills(&mut c, 84, 34.0, 29, 0, 0.26, true);
    for &(x, h) in &[(6, 56), (22, 44), (236, 62), (252, 50), (216, 40)] {
        for y in 0..h {
            let half = 1 + y / 5 + (y % 7) / 2;
            c.fill(x - half, 90 - h + y, half * 2 + 1, 1, 1, |px, _| if px < x { 0.24 } else { 0.05 });
        }
    }
    // Chapel wall and gate.
    bricks(&mut c, 0, 78, 256, 16, 2, 0.4, (14, 5));
    c.rect(0, 76, 256, 2, 2, 0.7);
    c.fill(0, 94, 256, 42, 1, |x, y| {
        let g = hash(x, y / 2, 50);
        0.20 + 0.25 * g * (1.0 - (y - 94) as f32 / 70.0)
    });
    for &(x, y, w, h) in &[(30, 74, 20, 30), (70, 80, 16, 24), (172, 78, 18, 26), (206, 72, 22, 32)] {
        stone(&mut c, x, y, w, h, 0.5);
        for r in 0..3 {
            c.rect(x + 4, y + 9 + r * 4, w - 8, 1, 2, 0.1);
        }
    }
    stone(&mut c, 112, 66, 32, 50, 0.74);
    c.rect(112, 114, 32, 6, 2, 0.5);
    // The line cut for a name, empty.
    c.rect(118, 88, 20, 1, 2, 0.1);
    c.rect(118, 97, 20, 1, 2, 0.1);
    for x in 0..256 {
        if hash(x, 1, 51) > 0.6 {
            let h = 2 + (hash(x, 2, 51) * 5.0) as i32;
            c.rect(x, 136 - h - (hash(x, 3, 51) * 8.0) as i32, 1, h, 1, 0.5);
        }
    }
    // A lantern left on the grass.
    c.rect(149, 104, 7, 11, 3, 0.0);
    c.lamp(150, 106, 5, 7, 3, 1.0);
    c.lamp(151, 101, 3, 3, 3, 0.67);
    c.light(0.82, &[(152.0, 108.0, 44.0, 0.37, 3)]);
    Scene { name: "YARD", pal, top: c, under: None }
}

fn stone(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, v: f32) {
    let r = w / 2;
    for j in 0..h {
        for i in 0..w {
            if j < r && (i - r).pow(2) + (j - r).pow(2) > r * r {
                continue;
            }
            let edge = if i < 2 || j < 2 { 1.3 } else if i > w - 4 { 0.4 } else { 0.9 + 0.2 * hash(i / 2, j / 2, 88) };
            c.set(x + i, y + j, 2, v * edge);
        }
    }
}

pub fn sluice() -> Scene {
    let pal = [NIGHT, WOOD, TEAL, LAMP];
    let mut c = Canvas::new(SCENE_H);
    sky(&mut c, 70, None);
    hills(&mut c, 60, 34.0, 41, 0, 0.26, true);
    // Dam wall.
    bricks(&mut c, 0, 46, 256, 90, 0, 0.46, (20, 9));
    c.rect(0, 44, 256, 4, 0, 0.9);
    c.rect(0, 48, 256, 2, 0, 0.1);
    // Falling water through the gate slot.
    for y in 58..136 {
        for x in 92..164 {
            let s = hash(x / 2, (y + x % 5) / 14, 70);
            let v = 0.18 + 0.55 * s * (0.6 + 0.4 * (y - 58) as f32 / 78.0);
            c.glow(x, y, 2, v);
        }
    }
    for x in 84..172 {
        let h = 4 + (hash(x / 3, 1, 71) * 10.0) as i32;
        for y in 136 - h..136 {
            c.glow(x, y, 2, if hash(x, y, 72) > 0.4 { 1.0 } else { 0.67 });
        }
    }
    planks(&mut c, 92, 30, 72, 42, 1, 0.66, 12);
    c.rect(92, 40, 72, 3, 1, 0.2);
    c.rect(92, 58, 72, 3, 1, 0.2);
    c.rect(84, 14, 8, 122, 1, 0.62);
    c.rect(164, 14, 8, 122, 1, 0.45);
    c.rect(80, 10, 96, 7, 1, 0.9);
    // Wheel.
    for a in 0..360 {
        let t = (a as f32).to_radians();
        for r in 17..21 {
            c.set(128 + (t.cos() * r as f32) as i32, 44 + (t.sin() * r as f32) as i32, 3, if r == 20 { 0.2 } else if a > 180 { 0.9 } else { 0.55 });
        }
    }
    for k in 0..4 {
        let t = (k as f32 * 45.0 + 10.0).to_radians();
        let (dx, dy) = ((t.cos() * 17.0) as i32, (t.sin() * 17.0) as i32);
        c.line((128 - dx, 44 - dy), (128 + dx, 44 + dy), 3, 0.7);
        c.line((128 - dx, 45 - dy), (128 + dx, 45 + dy), 3, 0.25);
    }
    c.disc(128.0, 44.0, 4.0, 4.0, 3, |x, _| if x < 0.0 { 1.0 } else { 0.5 });
    // Keeper's hut with the gate book in the window.
    bricks(&mut c, 184, 52, 72, 84, 1, 0.55, (12, 6));
    c.poly(&[(176, 54), (196, 28), (256, 28), (256, 54)], 1, |x, y| if (x + y) % 9 == 0 || y % 6 == 0 { 0.1 } else { 0.4 });
    window(&mut c, 194, 64, 24, 20, 3, 0.95);
    c.rect(200, 76, 12, 6, 3, 0.67);
    planks(&mut c, 228, 70, 20, 54, 1, 0.8, 5);
    c.rect(184, 122, 72, 14, 0, 0.5);
    // Gauge board with the old high mark.
    c.rect(46, 52, 14, 84, 3, 0.67);
    for i in 0..9 {
        c.rect(46, 58 + i * 9, if i % 2 == 0 { 9 } else { 5 }, 1, 3, 0.0);
    }
    c.rect(40, 66, 24, 2, 3, 1.0);
    c.light(0.66, &[(206.0, 74.0, 62.0, 0.9, 3), (128.0, 30.0, 50.0, 0.25, 3)]);
    Scene { name: "SLUICE", pal, top: c, under: None }
}

/// Lower Venn after the water is drawn down. Only the true record opens it.
pub fn street() -> Scene {
    let pal = [[0x0F, 0x11, 0x21, 0x36], DROWNED, SLATE, LAMP];
    let mut c = Canvas::new(SCENE_H);
    c.fill(0, 0, 256, 74, 0, |_, y| 0.40 + 0.56 * (y as f32 / 74.0).powf(1.2));
    hills(&mut c, 78, 40.0, 11, 0, 0.2, false);
    for &(x, w, h) in &[(-6, 42, 48), (40, 30, 36), (190, 30, 38), (222, 42, 52)] {
        bricks(&mut c, x, 88 - h, w, h, 1, 0.5, (8, 5));
        c.poly(&[(x - 3, 88 - h), (x + w / 2, 88 - h - 16), (x + w + 3, 88 - h)], 1, |px, y| if (px + y) % 6 == 0 { 0.1 } else { 0.36 });
        for k in 0..w / 14 {
            c.rect(x + 5 + k * 14, 96 - h, 6, 9, 1, 0.0);
        }
        for i in 0..w / 3 {
            let l = (hash(i, x, 33) * 14.0) as i32;
            c.rect(x + i * 3, 88 - h, 1, l, 1, 0.9);
        }
    }
    c.poly(&[(108, 38), (128, 4), (148, 38)], 2, |x, y| if (y % 5 == 0) || x > 132 { 0.3 } else { 0.75 });
    c.rect(127, 0, 2, 6, 2, 0.9);
    c.fill(112, 40, 32, 52, 2, |x, y| if y % 6 == 0 || (x + y / 6 % 2 * 5) % 10 == 0 { 0.25 } else if x < 124 { 0.8 } else { 0.5 });
    c.lamp(117, 42, 22, 20, 3, 0.8);
    c.rect(120, 76, 16, 18, 2, 0.0);
    for y in 0..13 {
        let half = [1, 3, 4, 5, 5, 6, 6, 6, 7, 7, 8, 9, 2][y as usize];
        for x in -half..=half {
            c.glow(128 + x, 45 + y, 3, if x < -1 { 0.33 } else { 0.0 });
        }
    }
    c.rect(109, 38, 38, 3, 2, 0.95);
    cobbles(&mut c, 91, 136, 2, 0.6);
    for i in 0..10 {
        let (x, y) = ((hash(i, 1, 12) * 250.0) as i32, 104 + (hash(i, 2, 12) * 28.0) as i32);
        let w = 12 + (hash(i, 3, 12) * 24.0) as i32;
        c.fill(x, y, w, 2, 0, |_, j| if j == y { 0.9 } else { 0.5 });
    }
    c.light(0.85, &[(128.0, 54.0, 60.0, 0.5, 3)]);
    Scene { name: "STREET", pal, top: c, under: None }
}

/// The row of bare stone that takes the player's line, in tiles.
pub const STONE_ROW: usize = 6;
pub const STONE_COL: usize = 5;
pub const STONE_COLS: usize = 22;

/// The pale stone, close enough to read. `STONE_ROW` is left flat, because the
/// cartridge cuts letters there one tile at a time.
pub fn stone_face() -> Scene {
    let pal = [NIGHT, [0x0F, 0x09, 0x1A, 0x39], SLATE, LAMP];
    let mut c = Canvas::new(SCENE_H);
    c.fill(0, 0, 256, 136, 0, |x, y| if hash(x, y, 71) > 0.992 && y < 70 { 0.9 } else { 0.05 + 0.10 * (y as f32 / 128.0) });
    // The body, with its round shoulders and a worn edge.
    for y in 4..128i32 {
        let inset = if y < 32 { 14 - ((28 * 28 - (32 - y).pow(2)).max(0) as f32).sqrt() as i32 / 2 } else { 0 };
        for x in 16 + inset..240 - inset {
            let edge = (x - 16 - inset).min(239 - inset - x).min(y - 4);
            let v = match edge {
                0..=2 => 0.95,
                3..=5 if x > 128 => 0.35,
                _ => 2.0 / 3.0,
            };
            c.set(x, y, 2, v);
        }
    }
    // Two ruled lines hold the place for a name, and weather has been at the rest.
    for y in [41, 63] {
        c.rect(36, y, 184, 1, 2, 0.15);
        c.rect(36, y + 1, 184, 1, 2, 0.95);
    }
    for i in 0..26 {
        let (x, y) = (26 + (hash(i, 1, 72) * 200.0) as i32, 14 + (hash(i, 2, 72) * 100.0) as i32);
        if !(40..66).contains(&y) {
            c.rect(x, y, 2 + (hash(i, 3, 72) * 5.0) as i32, 1, 2, 0.35);
        }
    }
    // Low down, in a hurry: I V.
    for (k, v) in [(0, 0.05), (1, 1.0)] {
        c.rect(108 + k, 84 + k, 2, 15, 2, v);
        for j in 0..15 {
            c.rect(122 + j / 2 + k, 84 + j + k, 2, 1, 2, v);
            c.rect(137 - j / 2 + k, 84 + j + k, 2, 1, 2, v);
        }
    }
    // Moss from the grass up, parted where somebody has knelt.
    for x in 16..240i32 {
        let near = 1.0 - ((x - 124).abs() as f32 / 50.0).min(1.0);
        let top = 122 - ((mist(x, 73, 1.0) * 30.0 + 2.0) * (1.0 - near * 0.8)) as i32;
        for y in top..128 {
            // Colors come in squares of sixteen, so above the last row moss is dark.
            let (ramp, v) = if y < 112 { (2, 0.3) } else { (1, 0.25 + 0.45 * hash(x / 2, y / 2, 74)) };
            c.set(x, y, ramp, v);
        }
    }
    for x in 0..256 {
        let h = 4 + (hash(x, 1, 75) * 9.0) as i32;
        c.rect(x, 128 - h, 1, h, 1, if x % 3 == 0 { 0.6 } else { 0.3 });
    }
    Scene { name: "STONE", pal, top: c, under: None }
}

/// Pictures the endings show after dark has gone: name, picture, and the
/// colors of that hour.
pub fn by_day() -> [(&'static str, &'static str, [[u8; 4]; 4]); 2] {
    [
        ("DAWN", "SLUICE", [[0x0F, 0x15, 0x26, 0x37], WOOD, [0x0F, 0x1C, 0x2C, 0x36], LAMP]),
        ("DAY", "SQUARE", [[0x0F, 0x11, 0x21, 0x30], [0x0F, 0x07, 0x17, 0x37], SLATE, LAMP]),
    ]
}

pub fn all() -> Vec<Scene> {
    vec![title(), shore(), square(), hall(), belfry(), stove(), yard(), sluice(), street(), stone_face()]
}

/// Cells that must survive tile merging untouched: the title lettering, above
/// the water and below it. Second-picture cells follow the first picture's.
pub fn pinned(s: &Scene) -> Vec<usize> {
    if s.name != "TITLE" {
        return Vec::new();
    }
    (0..8 * 32).chain((30 + 9) * 32..(30 + 15) * 32).collect()
}

pub fn rows(s: &Scene) -> usize {
    s.top.h / 8
}

