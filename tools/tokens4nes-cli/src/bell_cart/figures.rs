//! Portraits, sprites and interface tiles. All drawn here.
use super::paint::{Canvas, Tile, cut, encode, hash};

pub const PORTRAITS: usize = 5;
/// Tiles that change when a portrait talks or blinks.
pub const PATCH: [usize; 6] = [14, 15, 20, 21, 26, 27];

/// A 48x48 portrait by lamplight. `talk` opens the mouth, `blink` shuts the eyes.
pub fn portrait(who: usize, talk: bool, blink: bool) -> Vec<Tile> {
    let mut c = Canvas::new(48);
    let skin = |x: f32, y: f32| -> f32 {
        let light = (1.0 - ((x + 0.45).powi(2) + (y + 0.25).powi(2)).sqrt() * 0.62).clamp(0.0, 1.0);
        0.30 + 0.72 * light
    };
    // Ground: a soft pool of light behind the head.
    c.fill(0, 0, 48, 48, 3, |x, y| {
        let d = (((x - 14).pow(2) + (y - 18).pow(2)) as f32).sqrt();
        (0.26 - d * 0.008).max(0.0)
    });
    let (cx, cy, rx, ry) = match who {
        0 => (24.0, 23.0, 9.5, 13.0),
        1 => (24.0, 22.0, 11.5, 13.0),
        2 => (24.0, 24.0, 10.0, 12.5),
        3 => (24.0, 25.0, 9.5, 12.5),
        _ => (24.0, 23.0, 9.0, 13.0),
    };
    // Shoulders and clothes.
    let coat = [0.34, 0.50, 0.28, 0.36, 0.62][who];
    c.poly(&[(4, 48), (9, 41), (18, 36), (30, 36), (39, 41), (44, 48)], 3, |x, y| {
        let fold = if (x + y / 3) % 7 == 0 { 0.5 } else { 1.0 };
        coat * fold * (1.25 - x as f32 / 60.0)
    });
    // Hair behind the head.
    match who {
        0 => {
            c.disc(24.0, 17.0, 11.5, 12.0, 3, |x, _| 0.30 - 0.14 * x);
            c.disc(24.0, 4.5, 5.0, 4.5, 3, |x, _| 0.42 - 0.2 * x);
        }
        1 => c.disc(24.0, 17.0, 13.0, 13.0, 3, |x, _| 0.30 - 0.12 * x),
        2 => c.disc(24.0, 22.0, 12.5, 14.0, 3, |x, _| 0.16 - 0.1 * x),
        3 => c.disc(24.0, 24.0, 15.0, 19.0, 3, |x, y| if y > 0.8 { 0.1 } else { 0.48 - 0.3 * x }),
        _ => {
            c.disc(24.0, 20.0, 12.5, 14.0, 3, |x, _| 0.36 - 0.2 * x);
            c.fill(12, 20, 24, 22, 3, |x, y| if (x + y / 9) % 3 == 0 { 0.1 } else { 0.34 - (x as f32 - 24.0) * 0.012 });
        }
    }
    c.rect(19, 32, 10, 7, 3, 0.34);
    if who == 1 {
        c.rect(17, 32, 14, 7, 3, 0.36);
    }
    c.disc(cx, cy, rx, ry, 3, skin);
    // Jaw shadow and cheek.
    for y in 0..48 {
        for x in 24..40 {
            let n = (x as f32 - cx) / rx;
            if n > 0.55 && n < 1.0 && ((y as f32 - cy) / ry).abs() < 0.85 && ((x as f32 - cx) / rx).powi(2) + ((y as f32 - cy) / ry).powi(2) < 1.0 {
                c.mul(x, y, 0.6);
            }
        }
    }
    let (ex, ey) = (cx as i32, cy as i32 - 1);
    // Brows, eyes, nose, mouth.
    let brow = [0.0, 0.0, 0.1, 0.34, 0.2][who];
    for side in [-1, 1] {
        let x = ex + side * 4;
        let tilt = match who {
            0 => 1,
            3 => -1,
            _ => 0,
        };
        for i in -2..=2 {
            let yy = ey - 4 + if i * side < 0 { tilt } else { 0 } + if who == 1 { 1 } else { 0 };
            c.set(x + i, yy, 3, brow);
            if who == 1 || who == 2 {
                c.set(x + i, yy - 1, 3, brow + 0.2);
            }
        }
        if blink {
            c.rect(x - 2, ey + 1, 5, 1, 3, 0.0);
        } else {
            c.rect(x - 2, ey - 1, 5, 1, 3, 0.05);
            c.rect(x - 2, ey, 5, 2, 3, 1.0);
            c.rect(x - 1 + i32::from(side < 0), ey, 2, 2, 3, 0.0);
            c.rect(x - 2, ey + 2, 5, 1, 3, 0.4);
        }
    }
    c.line((ex, ey + 1), (ex + 1, ey + 6), 3, 0.4);
    c.rect(ex - 1, ey + 7, 3, 1, 3, 0.22);
    c.set(ex - 1, ey + 5, 3, 1.0);
    let my = ey + 10;
    if talk {
        c.rect(ex - 3, my - 1, 7, 1, 3, 0.25);
        c.rect(ex - 2, my, 5, 2, 3, 0.0);
        c.rect(ex - 1, my + 2, 3, 1, 3, 0.45);
    } else {
        c.rect(ex - 3, my, 7, 1, 3, 0.12);
        c.rect(ex - 2, my + 1, 5, 1, 3, 0.55);
    }
    match who {
        0 => {
            // Spectacles, hairline and high collar.
            for side in [-1, 1] {
                let x = ex + side * 4;
                for i in -3..=3 {
                    c.set(x + i, ey - 2, 3, 0.67);
                    c.set(x + i, ey + 3, 3, 0.67);
                }
                for j in -1..3 {
                    c.set(x - 3, ey + j, 3, 0.67);
                    c.set(x + 3, ey + j, 3, 0.67);
                }
            }
            c.poly(&[(14, 16), (24, 9), (34, 16), (33, 9), (24, 4), (15, 9)], 3, |x, _| 0.38 - (x - 24) as f32 * 0.015);
            c.rect(17, 36, 14, 4, 3, 0.95);
            c.rect(23, 37, 2, 11, 3, 0.1);
            c.rect(23, 41, 2, 2, 3, 1.0);
        }
        1 => {
            // Beard, apron straps.
            for y in 28..42 {
                let half: i32 = [9, 11, 11, 11, 11, 10, 10, 9, 8, 7, 6, 5, 3, 1][(y - 28) as usize];
                for x in -half..=half {
                    let gap = (my - 1..my + 2).contains(&y) && x.abs() < 4;
                    if !gap && !(y < 30 && x.abs() < 8) {
                        c.set(24 + x, y, 3, if (x + y) % 3 == 0 { 0.1 } else { 0.36 - x as f32 * 0.018 });
                    }
                }
            }
            c.rect(20, my - 2, 9, 1, 3, 0.2);
            c.poly(&[(13, 14), (24, 12), (35, 14), (34, 7), (24, 4), (14, 7)], 3, |x, _| 0.34 - (x - 24) as f32 * 0.012);
            c.rect(12, 41, 4, 7, 3, 0.9);
            c.rect(32, 41, 4, 7, 3, 0.6);
        }
        2 => {
            // Oilskin hat and coat collar.
            c.poly(&[(4, 17), (14, 12), (34, 12), (44, 17), (40, 19), (8, 19)], 3, |x, y| if y > 17 { 0.1 } else { 0.72 - x as f32 * 0.010 });
            c.poly(&[(13, 13), (16, 3), (32, 3), (35, 13)], 3, |x, _| 0.70 - x as f32 * 0.012);
            c.rect(13, 11, 22, 2, 3, 0.15);
            c.poly(&[(12, 48), (14, 36), (20, 38), (24, 48)], 3, |_, _| 0.55);
            c.poly(&[(36, 48), (34, 36), (28, 38), (24, 48)], 3, |_, _| 0.34);
            c.rect(20, 33, 8, 1, 3, 0.2);
        }
        3 => {
            // Shawl and the lines of age.
            for y in 4..46 {
                for x in 6..42 {
                    let d = ((x as f32 - 24.0) / 15.5).powi(2) + ((y as f32 - 25.0) / 20.0).powi(2);
                    let f = ((x as f32 - 24.0) / 9.8).powi(2) + ((y as f32 - 26.0) / 13.0).powi(2);
                    if d < 1.0 && f > 1.0 {
                        let fold = (x * 2 + y) % 9 == 0;
                        c.set(x, y, 3, if fold { 0.2 } else { 0.62 - x as f32 * 0.011 });
                    }
                }
            }
            for &(a, b) in &[((16, 29), (18, 33)), ((32, 29), (30, 33)), ((17, 18), (21, 17)), ((27, 17), (31, 18)), ((15, 26), (17, 27))] {
                c.line(a, b, 3, 0.36);
            }
            c.poly(&[(15, 18), (24, 13), (33, 18), (24, 15)], 3, |_, _| 0.9);
        }
        _ => {
            // Ilsa: young, wet hair, a light in her eyes.
            c.poly(&[(14, 20), (24, 9), (34, 20), (33, 9), (24, 5), (15, 9)], 3, |x, y| if (x + y) % 4 == 0 { 0.12 } else { 0.40 });
            for i in 0..5 {
                c.glow(8 + i * 8, 6 + (hash(i, 1, 2) * 30.0) as i32, 3, 1.0);
            }
        }
    }
    let (px, _) = c.dither();
    let all = cut(&px, 6);
    (0..6).flat_map(|r| all[r * 32..r * 32 + 6].to_vec()).collect()
}

/// Parse art drawn with `.123`, one string per pixel row, into 8x8 tiles in
/// row-major order.
fn art(rows: &[&str]) -> Vec<Tile> {
    let (w, h) = (rows.iter().map(|r| r.len()).max().unwrap_or(0).div_ceil(8), rows.len() / 8);
    let mut out = Vec::new();
    for ty in 0..h {
        for tx in 0..w {
            let mut t = [0u8; 64];
            for y in 0..8 {
                let row = rows[ty * 8 + y].as_bytes();
                for x in 0..8 {
                    t[y * 8 + x] = match row.get(tx * 8 + x) {
                        Some(b'1') => 1,
                        Some(b'2') => 2,
                        Some(b'3') => 3,
                        _ => 0,
                    };
                }
            }
            out.push(t);
        }
    }
    out
}

const MAREN: [&str; 24] = [
    "......1111......", ".....122221.....", ".....122221.....", "....12222221....", "....12333321....", "....13133131....",
    "....13333331....", ".....133331.....", "......1331......", "....11333311....", "...1222332221...", "..122222222221..",
    "..122222222221..", "..121222222121..", "..121222222121..", "..131222222131..", "...1122222211...", "...1222222221...",
    "...1222222221...", "...1222222221...", "..122222222221..", "..122222222221..", "..122222222221..", "...1111111111...",
];
const ORIN: [&str; 24] = [
    "................", ".....111111.....", "....12222221....", "....12333321....", "....13133131....", "....13333331....",
    "....12333321....", "....12222221....", "....12222221....", "...1122222211...", "..122222222221..", ".12213333331221.",
    ".12213333331221.", ".12213333331221.", ".12213333331221.", ".13313333331331.", "..111333333111..", "...1213333121...",
    "...1213333121...", "...1221331221...", "...1222112221...", "...1222112221...", "...1221..1221...", "...1111..1111...",
];
const SABLE: [&str; 24] = [
    "......1111......", ".....122221.....", ".....122221.....", "...1122222211...", "..122222222221..", "...1111111111...",
    "....13133131....", "....13333331....", ".....133331.....", "...1122332211...", "..122221122221..", "..122221122221..",
    ".12122221222121.", ".12122221222121.", ".12122221222121.", ".13122221222131.", "..112222122211..", "...1222212221...",
    "...1222212221...", "...1222212221...", "...1111111111...", "....122..221....", "....111..111....", "...1111..1111...",
];
const EDDA: [&str; 24] = [
    "................", "......1111......", ".....122221.....", "....12222221....", "....12333321....", "...1213331321...",
    "...1213333321...", "...1223333221...", "...1222332221...", "..122222222221..", "..122222222221..", ".12212222221221.",
    ".12212222221221.", ".12212222221221.", ".12212222221221.", "..131222222131..", "..111222222111..", "...1222222221...",
    "...1222222221...", "...1222222221...", "..122222222221..", "..122222222221..", "..122222222221..", "...1111111111...",
];
const BOAT: [&str; 16] = [
    "", "", "",
    "11....................................11",
    "1211................................1121",
    "122311............................113221",
    "1223331111111111111111111111111111333221",
    ".12223333333333333333333333333333322221",
    ".12222222222222222222222222222222222221",
    "..122111111111111111111111111111112221",
    "..122222222222222222222222222222222221",
    "...1221111111111111111111111111111221",
    "....12222222222222222222222222222221",
    ".....111111111111111111111111111111",
    "", "",
];
const SMALL: [(&str, [&str; 8]); 5] = [
    ("S_DOT", ["3", "", "", "", "", "", "", ""]),
    ("S_POINT", ["11", "1221", "123321", "12333321", "123321", "1221", "11", ""]),
    ("S_NEXT", ["", "", "2222222", ".23332", "..232", "...2", "", ""]),
    ("S_CANDLE", ["...3", "...3", "..323", "..323", "...2", "..333", "..332", "..332"]),
    ("S_FLAKE", ["33", "", "", "", "", "", "", ""]),
];

/// Two hands on a rope, one above the other.
const HANDS: [&str; 16] = [
    ".....1111.......", "...11222211.....", "..1222222221....", "..1211333321....", "..1233333331....", "..1231111331....", "..1333333331....", "...11333311.....",
    "....111111......", "...13333331.....", "..1333111321....", "..1333333321....", "..1231111321....", "...12222221.....", "....112221......", "......111.......",
];

pub struct Sprites {
    pub names: Vec<(&'static str, u8)>,
}

/// Letters cut into the stone: A to Z, an apostrophe, and bare stone. They sit
/// in the picture page, in the stone's own gray.
pub const CARVED: usize = 28;
pub fn carved(font: &[u8]) -> Vec<Tile> {
    (0..CARVED)
        .map(|i| {
            let ch = match i {
                0..26 => 0x41 + i,
                26 => 0x27,
                _ => 0x20,
            };
            let on = |x: i32, y: i32| (0..8).contains(&x) && (0..8).contains(&y) && font[ch * 16 + y as usize] >> (7 - x) & 1 != 0;
            let mut t = [2u8; 64];
            for y in 0..8 {
                for x in 0..8 {
                    // Dark where it is cut, and light on the lower lip of the cut.
                    t[(y * 8 + x) as usize] = if on(x, y) { 0 } else if on(x - 1, y - 1) { 3 } else { 2 };
                }
            }
            t
        })
        .collect()
}

/// The second pattern page: text, interface, portrait slots and sprites.
pub fn page(font: &[u8]) -> (Vec<u8>, Sprites) {
    let mut page = vec![0u8; 4096];
    let mut names = Vec::new();
    let put = |page: &mut Vec<u8>, id: usize, t: &Tile| page[id * 16..id * 16 + 16].copy_from_slice(&encode(t));
    // Letters: cream with a brown shadow. Capitals again in amber at $C0.
    for ch in 0x20..0x80usize {
        let glyph = &font[ch * 16..ch * 16 + 8];
        let on = |x: i32, y: i32| (0..8).contains(&x) && (0..8).contains(&y) && glyph[y as usize] >> (7 - x) & 1 != 0;
        let draw = |ink: u8| {
            let mut t = [0u8; 64];
            for y in 0..8 {
                for x in 0..8 {
                    t[(y * 8 + x) as usize] = if on(x, y) { ink } else { u8::from(on(x - 1, y - 1)) };
                }
            }
            t
        };
        put(&mut page, ch, &draw(3));
        if (0x41..0x5B).contains(&ch) {
            put(&mut page, ch + 0x7F, &draw(2));
        }
    }
    let solid = |f: &dyn Fn(usize, usize) -> u8| {
        let mut t = [0u8; 64];
        for y in 0..8 {
            for x in 0..8 {
                t[y * 8 + x] = f(x, y);
            }
        }
        t
    };
    // Frame pieces. 1 rule, 2 left end, 3 right end, 4 thin rule, 5 prompt,
    // 6 filled pip, 7 empty pip, 8 space key left, 9 middle, 10 right, 11 amber dot.
    put(&mut page, 1, &solid(&|_, y| match y { 3 => 2, 5 => 1, _ => 0 }));
    put(&mut page, 2, &solid(&|x, y| if x.abs_diff(4) + y.abs_diff(4) < 3 || (x > 4 && y == 3) { 2 } else if x > 4 && y == 5 { 1 } else { 0 }));
    put(&mut page, 3, &solid(&|x, y| if x.abs_diff(3) + y.abs_diff(4) < 3 || (x < 3 && y == 3) { 2 } else if x < 3 && y == 5 { 1 } else { 0 }));
    put(&mut page, 4, &solid(&|x, y| u8::from(y == 4 && x % 4 < 2)));
    put(&mut page, 5, &solid(&|x, y| if x >= 2 && x - 2 <= 3usize.saturating_sub(y.abs_diff(3)) && y < 7 { 2 } else { 0 }));
    put(&mut page, 6, &solid(&|x, y| if x.abs_diff(3) + y.abs_diff(3) < 4 { 3 } else { 0 }));
    put(&mut page, 7, &solid(&|x, y| u8::from(x.abs_diff(3) + y.abs_diff(3) == 3)));
    put(&mut page, 8, &solid(&|x, y| if y == 6 && x > 0 || x == 1 && (2..6).contains(&y) { 2 } else { 0 }));
    put(&mut page, 9, &solid(&|_, y| if y == 6 { 2 } else { 0 }));
    put(&mut page, 10, &solid(&|x, y| if y == 6 && x < 7 || x == 6 && (2..6).contains(&y) { 2 } else { 0 }));
    put(&mut page, 11, &solid(&|x, y| if (3..5).contains(&x) && (3..5).contains(&y) { 2 } else { 0 }));
    let mut next = 0xA4usize;
    let mut add = |page: &mut Vec<u8>, name: &'static str, tiles: &[Tile]| {
        // Skip the amber capitals.
        if next < 0xDA && next + tiles.len() > 0xC0 {
            next = 0xDA;
        }
        names.push((name, next as u8));
        for t in tiles {
            put(page, next, t);
            next += 1;
        }
        assert!(next <= 256, "sprite page is full at {name}");
    };
    for (name, rows) in &SMALL {
        add(&mut page, name, &art(rows));
    }
    add(&mut page, "S_BOAT", &art(&BOAT));
    add(&mut page, "S_HANDS", &art(&HANDS));
    // One block: the cartridge finds a person's six tiles by number.
    let people: Vec<Tile> = [MAREN, ORIN, SABLE, EDDA].iter().flat_map(|a| art(a)).collect();
    add(&mut page, "S_PEOPLE", &people);
    (page, Sprites { names })
}
