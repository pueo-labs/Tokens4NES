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

/// How different two colours look: 0 is the same. Green counts most, and red
/// counts more in bright colours, as it does for the eye.
pub fn distance(a: Rgb, b: Rgb) -> u32 {
    let d = |i: usize| i32::from(a[i]) - i32::from(b[i]);
    let red = (i32::from(a[0]) + i32::from(b[0])) / 2;
    let (r, g, b) = (d(0), d(1), d(2));
    ((((512 + red) * r * r) >> 8) + 4 * g * g + (((767 - red) * b * b) >> 8)) as u32
}

/// Brightness, to put a palette in order from dark to light.
pub fn light(code: u8) -> u32 {
    let [r, g, b] = rgb(code).map(u32::from);
    r * 299 + g * 587 + b * 114
}

/// Below this, two colours are the same one, written by another program.
pub const SAME: u32 = 300;

/// The nearest code, and how far off it is.
pub fn nearest(rgb_wanted: Rgb) -> (u8, u32) {
    let exact = (0u8..0x3d).filter(|code| code & 0x0f <= 0x0d && *code != 0x0d && *code != 0x1d);
    let all = exact
        .chain([BLACK])
        .map(|code| (distance(rgb(code), rgb_wanted), code));
    // The greys come last among equals.
    let (off, code) = all
        .min_by_key(|&(off, code)| (off, code & 0x0f == 0x0d, code == 0x20, code))
        .unwrap_or((0, BLACK));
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
