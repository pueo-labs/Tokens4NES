//! The colours a NES can show, and how far apart two colours look. Whole
//! numbers only, so that every computer picks the same colours.

use super::super::shelf::png::Color;
use crate::nes_emu::NES_PAL_RGB;
use std::collections::BTreeMap;

pub type Rgb = [u8; 3];

/// The usual black. The console has several, and $0D can upset a television.
pub const BLACK: u8 = 0x0f;

/// Every code worth choosing, each look once. `$2D` and `$3D` are greys that
/// some consoles show as black, so they are read but never chosen.
pub fn choices() -> impl Iterator<Item = u8> {
    let bright = |code: &u8| code & 0x0f <= 0x0c && *code != 0x20;
    (0..0x40).filter(bright).chain([BLACK])
}

pub fn rgb(code: u8) -> Rgb {
    NES_PAL_RGB[usize::from(code & 0x3f)]
}

pub fn color(code: u8) -> Color {
    let [r, g, b] = rgb(code);
    [r, g, b, 255]
}

/// Brightness, and the two ways a colour can differ from grey: towards blue
/// and towards red. Each in sixteenths.
pub type Parts = [i32; 3];

pub fn parts([r, g, b]: Rgb) -> Parts {
    let [r, g, b] = [r, g, b].map(i32::from);
    let light = (77 * r + 150 * g + 29 * b) / 16;
    [
        light,
        (b * 16 - light) * 126 / 256,
        (r * 16 - light) * 225 / 256,
    ]
}

/// A colour that something has to come close to.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    parts: Parts,
    strength: i32,
    gain: i32,
}

impl Target {
    pub fn new(wanted: Rgb) -> Self {
        let parts = parts(wanted);
        let strength = (parts[1] * parts[1] + parts[2] * parts[2]).isqrt();
        // The console has no dull red that is dark, only one like paint. Brick
        // in the dark looks better grey than in that.
        let red = parts[2] > 2 * parts[1].abs();
        let dark = (BRIGHT - parts[0]).clamp(0, DUSK);
        let much = if red {
            MUCH + BRICK * dark / DUSK
        } else {
            MUCH
        };
        Self {
            parts,
            strength,
            // Any tint shows on a grey. On a colour, more of the same hardly does.
            gain: 10 - 9 * strength.min(much) / much,
        }
    }

    pub fn parts(&self) -> Parts {
        self.parts
    }

    /// How wrong something looks here. The eye forgives a green that is too
    /// strong, and not one that is grey or blue.
    pub fn off(&self, [light2, blue2, red2]: Parts) -> u32 {
        let [light, blue, red] = self.parts;
        // Split the other colour into how strong it is in the wanted hue, and
        // how far it is beside it.
        let (more, beside) = match self.strength {
            0 => ((blue2 * blue2 + red2 * red2).isqrt(), 0),
            strength => (
                (blue2 * blue + red2 * red) / strength - strength,
                (blue2 * red - red2 * blue) / strength,
            ),
        };
        let along = if more > 0 { self.gain } else { 10 };
        let light = light2 - light;
        let sum = 6 * i64::from(light * light)
            + i64::from(along) * i64::from(more * more)
            + 20 * i64::from(beside * beside);
        (sum / 256) as u32
    }
}

/// How wrong `shown` looks where `wanted` should be: 0 is the same.
pub fn distance(wanted: Rgb, shown: Rgb) -> u32 {
    if wanted == shown {
        return 0;
    }
    Target::new(wanted).off(parts(shown))
}

/// From this strength on, a colour is a colour and not a tinted grey.
const MUCH: i32 = 20 * 16;
/// How much more that takes for a red, in full where it is darker than
/// `BRIGHT` by `DUSK`.
const BRICK: i32 = 60 * 16;
const BRIGHT: i32 = 125 * 16;
const DUSK: i32 = 30 * 16;

/// Brightness, to put a palette in order from dark to light.
pub fn light(code: u8) -> u32 {
    let [r, g, b] = rgb(code).map(u32::from);
    r * 299 + g * 587 + b * 114
}

/// Below this, two colours are the same one, written by another program.
pub const SAME: u32 = 300;

/// The nearest code among the [`choices`], and how far off it is.
pub fn nearest(rgb_wanted: Rgb) -> (u8, u32) {
    let all = choices().map(|code| (distance(rgb_wanted, rgb(code)), code));
    let (off, code) = all.min().unwrap_or((0, BLACK));
    (code, off)
}

/// `$17`, as in the assembly.
pub fn code_text(code: u8) -> String {
    format!("${code:02X}")
}

pub fn codes_text(codes: &[u8]) -> String {
    let codes: Vec<String> = codes.iter().map(|&code| code_text(code)).collect();
    codes.join(" ")
}

pub fn rgb_text([r, g, b]: Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Read `$17`.
pub fn code_of(text: &str) -> Option<u8> {
    let code = super::super::run::game::address_of(text)?;
    u8::try_from(code).ok().filter(|code| *code < 0x40)
}

/// Read `#c06030`.
pub fn rgb_of(text: &str) -> Option<Rgb> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    Some([(value >> 16) as u8, (value >> 8) as u8, value as u8])
}

/// Remembers the nearest code of each colour it has seen.
#[derive(Default)]
pub struct Nearest {
    /// What the maker said a colour means.
    pub said: BTreeMap<Rgb, u8>,
    pub known: BTreeMap<Rgb, (u8, u32)>,
}

impl Nearest {
    pub fn find(&mut self, color: Rgb) -> (u8, u32) {
        if let Some(&code) = self.said.get(&color) {
            return (code, 0);
        }
        *self.known.entry(color).or_insert_with(|| nearest(color))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_finds_itself() {
        for code in choices() {
            assert_eq!(nearest(rgb(code)), (code, 0), "{}", code_text(code));
        }
        assert_eq!(choices().count(), 52);
        assert_eq!(nearest([0, 0, 0]).0, BLACK);
        assert_eq!(nearest([1, 1, 1]).0, BLACK);
        // $0D, and the two greys that some consoles show as black, are never
        // chosen, however near they are.
        for level in 0..=255 {
            assert!(nearest([level; 3]).0 & 0x0f != 0x0d, "{level}");
        }
    }

    #[test]
    fn reads_and_writes_codes() {
        assert_eq!(code_of("$0f"), Some(15));
        assert_eq!(code_of("$40"), None);
        assert_eq!(code_of("17"), None);
        assert_eq!(rgb_of("#c06030"), Some([0xc0, 0x60, 0x30]));
        for wrong in ["c06030", "#c0603", "#c0603g", "#+06030"] {
            assert_eq!(rgb_of(wrong), None, "{wrong}");
        }
        assert_eq!(codes_text(&[15, 0x17]), "$0F $17");
    }
}
