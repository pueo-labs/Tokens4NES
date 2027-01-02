//! The score, in a small note language, and its compiler.
//!
//! Notes are `c d e f g a b` with `+` or `-`, then a length (4 is a quarter,
//! a dot adds half). `r` rests, `o4` sets the octave, `>` and `<` move it,
//! `l8` sets the default length, `@1` picks an instrument, `|` is ignored.
use std::fmt::Write as _;

pub struct Song {
    pub name: &'static str,
    /// Frames in a quarter note.
    pub beat: u32,
    pub tracks: [&'static str; 4],
}

pub const SONGS: [Song; 6] = [
    // The tune everyone in Venn half remembers. Three in a bar.
    Song {
        name: "THE TARN",
        beat: 28,
        tracks: [
            "@0 o4 a2>d4 | <a2. | b-2>f4 | d2. | d2<b-4 | g2. | a2>c+4 | <a2. |
             >f2e4 | e2c4 | d2<b-4 | a2. | b-4a4g4 | a2>c+4 | d2. | d2. |
             @3 o4 a2>d4 | f2e4 | d2<b-4 | >d2. | <b-2g4 | b-2. | a2e4 | a2. |
             @0 o5 a2g4 | g2e4 | f2d4 | c2<a4 | b-4>c4d4 | <a2>c+4 | d2. | r2. |",
            "@1 l8 o3 dafa>d<a | fafa>d<a | o3 b->fdfb-f | <b->fdfb-f | o3 g>dgd<b->d | o3 g>dgd<b->d | o3 a>ec+eae | <a>ec+eae |
             o3 dafa>d<a | o3 cgeg>c<g | <b->fdfb-f | o3 fcfa>c<a | <g>dgd<b->d | <a>ec+eae | dafa>d<a | fafa>d<a |
             o3 dafa>d<a | fafa>d<a | o3 <b->fdfb-f | <b->fdfb-f | o3 <g>dgd<b->d | <g>dgd<b->d | <a>ec+eae | <a>ec+eae |
             o3 dafa>d<a | o3 cgeg>c<g | <b->fdfb-f | o3 fcfa>c<a | <g>dgd<b->d | <a>ec+eae | dafa>d<a | d2. |",
            "@2 o2 d2. | d2a4 | <b-2. | >b-2f4 | g2. | <g2>d4 | <a2. | >a2e4 | d2. | c2. | <b-2. | >f2. | <g2. | a2. | >d2. | d2a4 |
             d2. | d2a4 | <b-2. | >b-2f4 | g2. | <g2>d4 | <a2. | >a2e4 | d2. | c2. | <b-2. | >f2. | <g2. | a2. | >d2. | d2r4 |",
            "r1",
        ],
    },
    // Out of doors: walking, collar up. Three strains over one ground.
    Song {
        name: "UPPER VENN",
        beat: 26,
        tracks: [
            "@0 o4 r1 | e4r8a8b4>c4 | <b2e2 | r1 | e4r8a8>c4d4 | e2<b2 | r1 | >c4r8<b8a4g4 | e1 |
             r1 | f4r8a8>c4d4 | c2<a2 | r1 | g+4r8b8>d4e4 | <b1 | a1 |
             @3 o4 e2a4b4 | >c2<a2 | g+2b2 | a1 | >c4<b4a4e4 | g2e2 | e4g4>c2 | <g1 | b4a4g4e4 | f2a2 | >c4<a4f2 | a1 | a4f4d2 | e4g+4b2 | >d4<b4g+2 | a1 |
             @0 o5 r2e4c4 | <a1 | r2b4g+4 | a1 | r2>c4e4 | <b1 | g4r4>c4r4 | e1 | <b4r4g2 | >c4r4<a2 | r1 | f4a4>c4f4 | d1 | e4r4<b4r4 | g+1 | a1 |",
            "@1 l8 o3 aea>c<aea>c | o3 aea>c<aea>c | o3 ebg+bebg+b | o3 aea>c<aea>c | o3 aea>c<aea>c | o3 egbgegbg | o3 cg>c<gcg>c<g | o3 cg>c<gcg>c<g | o3 egbgegbg |
             o3 fa>c<afa>c<a | o3 fa>c<afa>c<a | o3 fa>c<afa>c<a | o3 dafadafa | o3 ebg+bebg+b | o3 ebg+bebg+b | o3 aea>c<aea>c |",
            "@2 o2 a4r4e4r4 | a4r4e4r4 | e4r4b4r4 | a4r4e4r4 | a4r4e4r4 | e4r4b4r4 | c4r4g4r4 | c4r4g4r4 | e4r4b4r4 |
             f4r4>c4r4 | <f4r4>c4r4 | <f4r4>c4r4 | <d4r4a4r4 | e4r4b4r4 | e4r4b4r4 | a4r4e4r4 |",
            "@5 o2 l8 c8r8r8c8c8r8r4 |",
        ],
    },
    // By the fire. Three strains, so it comes round after a minute
    // and more.
    Song {
        name: "LAMPLIGHT",
        beat: 30,
        tracks: [
            "@3 o4 r2. | a4b-4>c4 | <a2. | r2. | f4g4a4 | d2. | r2. | b-4a4g4 | >c2. | <g2. | r2. | a4b-4a4 | f2. | r2. | r2. | r2. |
             @0 o5 d2. | o4 a2. | o5 f4e4d4 | o4 b-2. | b-4>c4d4 | <g2. | e4g4b-4 | >c2. | c4<b-4a4 | e2. | f4a4>d4 | d2. | <b-4a4g4 | e4f4g4 | f2. | r2. |
             @3 o4 r2. | c4f4a4 | b-2. | r2. | a4g4f4 | c2. | r2. | e4f4g4 | a2. | f2. | r2. | d4f4b-4 | g2. | e2. | f2. | r2. |",
            "@1 o3 f4>c4<a4 | f4>c4<a4 | f4>c4<a4 | d4a4f4 | d4a4f4 | <b-4>f4d4 | <b-4>f4d4 | <g4>d4<b-4 | o3 c4g4e4 | c4g4e4 | f4>c4<a4 | f4>c4<a4 | <b-4>f4d4 | c4g4e4 | f4>c4<a4 | f4r2 |
             o3 d4a4f4 | o3 d4a4f4 | o2 b-4>f4d4 | o2 b-4>f4d4 | o2 g4>d4<b-4 | o2 g4>d4<b-4 | o3 c4g4e4 | o3 c4g4e4 | o2 a4>e4c4 | o2 a4>e4c4 | o3 d4a4f4 | o3 d4a4f4 | o2 g4>d4<b-4 | o3 c4g4e4 | o3 f4>c4<a4 | o3 f4>c4<a4 |
             o3 f4>c4<a4 | o3 f4>c4<a4 | o2 b-4>f4d4 | o2 b-4>f4d4 | o3 f4>c4<a4 | o3 f4>c4<a4 | o3 c4g4e4 | o3 c4g4e4 | o3 d4a4f4 | o3 d4a4f4 | o2 b-4>f4d4 | o2 b-4>f4d4 | o3 c4g4e4 | o3 c4g4e4 | o3 f4>c4<a4 | o3 f4>c4<a4 |",
            "@2 o2 f2. | f2. | f2. | d2. | d2. | <b-2. | b-2. | g2. | >c2. | c2. | f2. | f2. | <b-2. | >c2. | f2. | f4r2 |
             o2 d2. | o2 d2. | o1 b-2. | o1 b-2. | o1 g2. | o1 g2. | o2 c2. | o2 c2. | o1 a2. | o1 a2. | o2 d2. | o2 d2. | o1 g2. | o2 c2. | o2 f2. | o2 f2. |
             o2 f2. | o2 f2. | o1 b-2. | o1 b-2. | o2 f2. | o2 f2. | o2 c2. | o2 c2. | o2 d2. | o2 d2. | o1 b-2. | o1 b-2. | o2 c2. | o2 c2. | o2 f2. | o2 f2. |",
            "@5 o2 r4c4c4 |",
        ],
    },
    // By the water, in the tower, among the stones. Slow, with an echo. Three
    // strains, so that a long stay does not hear the same half minute again.
    Song {
        name: "FORTY FEET",
        beat: 34,
        tracks: [
            "@0 o5 d1 | r2<a2 | >e1 | r1 | f2e2 | d2<a2 | b-1 | r1 | o5 d1 | r2<a2 | >c1 | r1 | <b-2a2 | g2f2 | e1 | r1 |
             o4 f1 | r2b-2 | a1 | r1 | b-2>d2 | <g1 | a1 | r1 | o4 f1 | r2b-2 | >c1 | r1 | <b-2g2 | e2a2 | d1 | r1 |
             o5 d2.e4 | f1 | e2.d4 | c1 | d2.c4 | <b-1 | a1 | r1 | >d2.e4 | f1 | a2.g4 | f1 | e2d2 | c+1 | d1 | r1 |",
            "@4 r2 o5 d1 | r2<a2 | >e1 | r1 | f2e2 | d2<a2 | b-1 | r1 | o5 d1 | r2<a2 | >c1 | r1 | <b-2a2 | g2f2 | e1 | r2 |
             r2 o4 f1 | r2b-2 | a1 | r1 | b-2>d2 | <g1 | a1 | r1 | o4 f1 | r2b-2 | >c1 | r1 | <b-2g2 | e2a2 | d1 | r2 |
             o4 r2a2 | r2a2 | r2g2 | r2g2 | r2f2 | r2f2 | r2e2 | r2c+2 | r2a2 | r2a2 | r2>c2 | r2c2 | r2<b-2 | r2a2 | r2a2 | r1 |",
            "@2 o2 d1 | d1 | <a1 | a1 | >d1 | d1 | <g1 | g1 | >d1 | d1 | <f1 | f1 | g1 | g1 | a1 | a1 |
             b-1 | b-1 | f1 | f1 | g1 | g1 | a1 | a1 | b-1 | b-1 | f1 | f1 | g1 | a1 | >d1 | d1 |
             d1 | d1 | c1 | c1 | <b-1 | b-1 | a1 | a1 | >d1 | d1 | <f1 | f1 | g1 | a1 | >d1 | d1 |",
            "r1",
        ],
    },
    // The same tune with the third raised. Kept for a true record.
    Song {
        name: "ALL OF THEM",
        beat: 28,
        tracks: [
            "@0 o4 a2>d4 | <a2. | b2>g4 | d2. | e2<b4 | g2. | a2>c+4 | <a2. | >f+2e4 | e2c+4 | d2<b4 | a2. | b4a4g4 | a2>c+4 | d2. | d2. |
             o5 a2f+4 | d2. | b2g4 | d2. | g2e4 | <b2. | >e2c+4 | <a2. | >f+2e4 | e2c+4 | d2<b4 | a2. | b4>c+4d4 | e2c+4 | d2. | d2. |",
            "@1 l8 o3 daf+a>d<a | f+af+a>d<a | o3 gbdgbg | gb>d<bgb | o3 egbgeg | egbgeg | o3 <a>ec+eae | <a>ec+eae |
             o3 <b>f+df+bf+ | <f+>c+<a>c+f+c+ | o3 gbdgbg | daf+a>d<a | o3 egbgeg | <a>ec+eae | daf+a>d<a | f+af+a>d<a |
             o3 daf+a>d<a | f+af+a>d<a | o3 gbdgbg | gb>d<bgb | o3 egbgeg | egbgeg | o3 <a>ec+eae | <a>ec+eae |
             o3 <b>f+df+bf+ | <f+>c+<a>c+f+c+ | o3 gbdgbg | daf+a>d<a | o3 egbgeg | <a>ec+eae | daf+a>d<a | d2. |",
            "@2 o2 d2. | d2a4 | <g2. | >g2d4 | e2. | e2b4 | <a2. | >a2e4 | <b2. | f+2. | g2. | >d2. | e2. | <a2. | >d2. | d2a4 |
             d2. | d2a4 | <g2. | >g2d4 | e2. | e2b4 | <a2. | >a2e4 | <b2. | f+2. | g2. | >d2. | e2. | <a2. | >d2. | d2r4 |",
            "r1",
        ],
    },
    // In the hall: four in a bar, minor, with a clock in it. Two strains.
    Song {
        name: "THE LEDGER",
        beat: 32,
        tracks: [
            "@3 o4 r1 | d2g2 | b-2a4g4 | e-1 | r1 | g4f4e-4d4 | c2d2 | d1 | r1 | c2f2 | g2b-2 | f1 | e-4d4c4e-4 | d2<a2 | b-2>d2 | g1 |
             @0 o5 d1 | r2c4<b-4 | >e-1 | r2d4c4 | c1 | <g2b-2 | a1 | f+2a2 | >d2<b-2 | a1 | g2e-2 | f1 | g4a4b-4>c4 | d2c2 | <b-2a2 | g1 |",
            "@1 l4 o3 gb->d<b- | o3 gb->d<b- | o3 e-gb-g | o3 e-gb-g | o3 ce-ge- | o3 ce-ge- | o3 df+af+ | o3 df+af+ |
             o3 gb->d<b- | o3 fa>c<a | o3 e-gb-g | o2 b->dfd | o3 ce-ge- | o3 df+af+ | o3 gb->d<b- | o3 gb->d<b- |",
            "@2 o2 g1 | g1 | e-1 | e-1 | c1 | c1 | d1 | d1 | g1 | f1 | e-1 | <b-1 | >c1 | d1 | g1 | g1 |",
            "@5 o2 c4r4c4r4 |",
        ],
    },
];

/// Frames a track lasts, and its bytes.
pub fn compile(mml: &str, beat: u32, triangle: bool, noise: bool) -> Result<(u32, Vec<u8>), String> {
    let c: Vec<char> = mml.chars().filter(|c| !c.is_whitespace() && *c != '|').collect();
    let (mut i, mut octave, mut default, mut last, mut total) = (0, 4i32, 4u32, 0u32, 0u32);
    let mut out = Vec::new();
    let number = |i: &mut usize| {
        let mut n = None;
        while let Some(d) = c.get(*i).and_then(|x| x.to_digit(10)) {
            n = Some(n.unwrap_or(0) * 10 + d);
            *i += 1;
        }
        n
    };
    while i < c.len() {
        let ch = c[i];
        i += 1;
        match ch {
            'o' => octave = number(&mut i).ok_or("octave")? as i32,
            '>' => octave += 1,
            '<' => octave -= 1,
            'l' => default = number(&mut i).ok_or("length")?,
            '@' => out.push(0xC0 | number(&mut i).ok_or("instrument")? as u8),
            'a'..='g' | 'r' => {
                let mut semi = match ch {
                    'c' => 0,
                    'd' => 2,
                    'e' => 4,
                    'f' => 5,
                    'g' => 7,
                    'a' => 9,
                    'b' => 11,
                    _ => -99,
                };
                while let Some(s) = c.get(i).filter(|s| **s == '+' || **s == '-') {
                    semi += if *s == '+' { 1 } else { -1 };
                    i += 1;
                }
                let mut frames = beat * 4 / number(&mut i).unwrap_or(default);
                if c.get(i) == Some(&'.') {
                    frames += frames / 2;
                    i += 1;
                }
                // Note 1 is A1. The triangle sounds an octave under its period.
                let note = if ch == 'r' {
                    0
                } else if noise {
                    6
                } else {
                    octave * 12 + semi - 20 + if triangle { 12 } else { 0 }
                };
                if !(0..0x40).contains(&note) || (ch != 'r' && note == 0) {
                    return Err(format!("note {note} out of range near {}", c[i.saturating_sub(4)..i].iter().collect::<String>()));
                }
                total += frames;
                let mut left = frames;
                let mut first = true;
                while left > 0 {
                    let n = left.min(64);
                    if n != last {
                        out.push(0x80 | (n - 1) as u8);
                        last = n;
                    }
                    out.push(if first { note as u8 } else { 0xF0 });
                    first = false;
                    left -= n;
                }
            }
            _ => return Err(format!("unknown mark {ch}")),
        }
    }
    out.push(0xFF);
    Ok((total, out))
}

pub fn period(note: usize) -> u16 {
    let hz = 55.0 * 2f64.powf((note as f64 - 1.0) / 12.0);
    (crate::nes_emu::NTSC_CLOCK_HZ / (16.0 * hz) - 1.0).round() as u16
}

pub fn emit() -> Result<(String, usize), String> {
    let mut inc = String::from("; Generated by tokens4nes-cli bell-cart\n");
    let mut size = 0;
    let mut heads = String::from("songs:\n");
    for (s, song) in SONGS.iter().enumerate() {
        let mut spans = Vec::new();
        for (t, mml) in song.tracks.iter().enumerate() {
            let (span, data) = compile(mml, song.beat, t == 2, t == 3).map_err(|e| format!("{} track {t}: {e}", song.name))?;
            size += data.len();
            spans.push(span);
            let list: Vec<String> = data.iter().map(|b| format!("${b:02X}")).collect();
            let _ = writeln!(inc, "song_{s}_{t}:");
            for row in list.chunks(24) {
                let _ = writeln!(inc, "    .byte {}", row.join(","));
            }
        }
        // Tracks loop on their own, so they must agree on the bar.
        let long = spans[0];
        if spans.iter().any(|&n| n == 0 || !long.is_multiple_of(n)) {
            return Err(format!("{}: tracks of {spans:?} frames drift apart", song.name));
        }
        let _ = writeln!(heads, "    .word song_{s}_0, song_{s}_1, song_{s}_2, song_{s}_3");
    }
    inc.push_str(&heads);
    for (part, shift) in [("lo", 0), ("hi", 8)] {
        let list: Vec<String> = (1..64).map(|n| format!("${:02X}", period(n) >> shift & 0xFF)).collect();
        let _ = writeln!(inc, "note_{part}: .byte {}", list.join(","));
    }
    Ok((inc, size))
}
