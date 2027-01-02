//! What an `art` line asks for, and the picture it names as NES colours.
//!
//! ```text
//! art dock art/dock.png as background
//!   backdrop $0f
//!   palette 0 $07 $17 $27
//!   color #c06030 $17
//!   reserve 32
//!   pin 48 32 at 40
//! art wick art/wick.png as sprite 16x16
//!   frame 0 ticks 8
//!   hit 2 4 12 12
//!   apart lamp
//! ```

use super::super::run::game::{ArtLine, check_art_name};
use super::super::shelf::lines::{self, Line, Problem};
use super::super::shelf::png::{self, Image, Pixels};
use super::color::{self, Nearest, Rgb, code_of, rgb_of};
use std::collections::BTreeMap;

/// Tiles one picture table holds.
pub const TABLE: usize = 256;
pub const SCREEN: (usize, usize) = (256, 240);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Background,
    Sprite {
        width: usize,
        height: usize,
        tall: bool,
    },
}

/// One art line, read and checked.
#[derive(Clone, Debug)]
pub struct Plan {
    pub name: String,
    /// Its line in the project file, if it has one.
    pub line: Option<usize>,
    /// What the picture and that line are, in a few letters.
    pub stamp: Option<String>,
    /// The words that name it in a command: its name, or its file and kind.
    pub call: String,
    pub file: String,
    pub kind: Kind,
    pub backdrop: Option<u8>,
    /// Colours 1 to 3 of palettes that must stay as they are.
    pub palettes: [Option<[u8; 3]>; 4],
    /// What the maker says a colour of the picture means.
    pub colors: BTreeMap<Rgb, u8>,
    /// Tile numbers at the start of the table that belong to something else.
    pub reserve: usize,
    /// The palettes of the last conversion, to tell old colours from new ones
    /// when something has to be said about them.
    pub before: [Option<u64>; 4],
    /// A place in the picture, in pixels, and the tile number it must have.
    pub pins: Vec<Pin>,
    /// The colour that stands for clear in a sprite picture without one.
    pub clear: Option<Rgb>,
    /// How long frames show, by frame.
    pub ticks: BTreeMap<usize, u8>,
    /// `reduce` in the project file: take the least visible change as it is.
    pub reduce: bool,
    /// Whether mixes of two colours may stand for one between. `None` leaves
    /// that to the picture.
    pub dither: Option<bool>,
    /// Left, top, width and height of the part that can be hit.
    pub hits: Vec<[u8; 4]>,
    /// Sprites that are never loaded at the same time.
    pub apart: Vec<String>,
    /// Tall sprites: 0 for the picture table at $0000, 1 for the one at $1000.
    pub table: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pin {
    pub x: usize,
    pub y: usize,
    pub slot: usize,
}

impl Plan {
    pub fn read(art: &ArtLine) -> Result<Self, Problem> {
        let words: Vec<&str> = art.line.values()[3..].iter().map(String::as_str).collect();
        let kind = kind(&words).map_err(|text| art.line.error(text))?;
        let mut plan = Self::new(&art.name, &art.file, kind);
        plan.line = Some(art.line.number);
        for line in &art.line.children {
            line.no_children()?;
            plan.option(line)?;
        }
        Ok(plan)
    }

    /// A plan for a picture that no project file mentions.
    pub fn bare(file: &str, words: &[&str]) -> Result<Self, String> {
        let kind = kind(words)?;
        let base = file.rsplit('/').next().unwrap_or(file);
        let name: String = base
            .split('.')
            .next()
            .unwrap_or_default()
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        check_art_name(&name)
            .map_err(|problem| format!("{file} needs a simpler name: {problem}"))?;
        let mut plan = Self::new(&name, file, kind);
        plan.call = lines::quoted(file);
        if kind != Kind::Background {
            plan.call += &format!(" --as {}", words.join(" "));
        }
        Ok(plan)
    }

    fn new(name: &str, file: &str, kind: Kind) -> Self {
        Self {
            name: name.into(),
            line: None,
            stamp: None,
            call: name.into(),
            file: file.into(),
            kind,
            backdrop: None,
            palettes: [None; 4],
            colors: BTreeMap::new(),
            reserve: 0,
            before: [None; 4],
            pins: Vec::new(),
            clear: None,
            ticks: BTreeMap::new(),
            reduce: false,
            dither: None,
            hits: Vec::new(),
            apart: Vec::new(),
            table: 1,
        }
    }

    fn option(&mut self, line: &Line) -> Result<(), Problem> {
        let code = |index: usize| {
            let text = line.text(index, "a NES colour such as $17")?;
            match code_of(text) {
                Some(0x0d) => Err(line.error(
                    "$0D is darker than black and can make a television lose the picture. Write $0F, the usual black",
                )),
                Some(code) => Ok(code),
                None => Err(line.error(format!("a NES colour goes from $00 to $3F, not {text:?}"))),
            }
        };
        let rgb = |index: usize| {
            let text = line.text(index, "a colour such as #c06030")?;
            rgb_of(text)
                .ok_or_else(|| line.error(format!("a colour looks like #c06030, not {text:?}")))
        };
        let sprite = self.kind != Kind::Background;
        match line.word() {
            "backdrop" if !sprite => {
                line.count(1..=1, "backdrop $0f")?;
                self.backdrop = Some(code(0)?);
            }
            "palette" => {
                line.count(4..=4, "palette 0 $07 $17 $27")?;
                let number: usize = line.number(0, "a palette number from 0 to 3")?;
                let Some(palette) = self.palettes.get_mut(number) else {
                    return Err(line.error("palettes have the numbers 0 to 3"));
                };
                if palette.is_some() {
                    return Err(line.error(format!("palette {number} is there twice")));
                }
                let colors = [code(1)?, code(2)?, code(3)?];
                *palette = Some(colors);
            }
            "color" => {
                line.count(2..=2, "color #c06030 $17")?;
                self.colors.insert(rgb(0)?, code(1)?);
            }
            "reserve" => {
                line.count(1..=1, "reserve 32")?;
                self.reserve = line.number(0, "a number of tiles")?;
                if self.reserve >= TABLE {
                    return Err(line.error(format!("reserve at most {} tiles", TABLE - 1)));
                }
            }
            "reduce" => {
                line.count(0..=1, "reduce, reduce dither or reduce flat")?;
                self.reduce = true;
                self.dither = match line.values().first().map(String::as_str) {
                    None => None,
                    Some("dither") => Some(true),
                    Some("flat") => Some(false),
                    Some(_) => {
                        return Err(line.error("write reduce, reduce dither or reduce flat"));
                    }
                };
            }
            "pin" if !sprite => {
                let form = "pin 48 32 at 40";
                line.count(4..=4, form)?;
                let pin = Pin {
                    x: line.number(0, "pixels from the left")?,
                    y: line.number(1, "pixels from the top")?,
                    slot: line.number(3, "a tile number")?,
                };
                if line.values()[2] != "at" {
                    return Err(line.error(format!("write this line as: {form}")));
                }
                if pin.slot >= TABLE {
                    return Err(line.error("tile numbers go from 0 to 255"));
                }
                self.pins.push(pin);
            }
            "clear" if sprite => {
                line.count(1..=1, "clear #ff00ff")?;
                self.clear = Some(rgb(0)?);
            }
            "frame" if sprite => {
                let form = "frame 0 ticks 8";
                line.count(3..=3, form)?;
                let ticks: u8 = line.number(2, "1 to 255 ticks")?;
                if line.values()[1] != "ticks" || ticks == 0 {
                    return Err(line.error(format!("write this line as: {form}")));
                }
                self.ticks.insert(line.number(0, "a frame number")?, ticks);
            }
            "hit" if sprite => {
                line.count(4..=4, "hit LEFT TOP WIDTH HEIGHT")?;
                let mut part = [0; 4];
                for (i, value) in part.iter_mut().enumerate() {
                    *value = line.number(i, "a number of pixels")?;
                }
                self.hits.push(part);
            }
            "apart" if sprite => {
                line.count(1..=1, "apart NAME")?;
                self.apart
                    .push(line.text(0, "the name of other art")?.into());
            }
            "table" if sprite => {
                line.count(1..=1, "table $1000")?;
                if !matches!(self.kind, Kind::Sprite { tall: true, .. }) {
                    return Err(line.error(
                        "sprites of 8 by 8 all come from the table that bit 3 of $2000 names. Only tall ones choose",
                    ));
                }
                self.table = match line.text(0, "$0000 or $1000")? {
                    "$0000" => 0,
                    "$1000" => 1,
                    _ => return Err(line.error("the tables are at $0000 and $1000")),
                };
            }
            _ if sprite => {
                return Err(line.unknown(&[
                    "palette", "color", "reserve", "reduce", "clear", "frame", "hit", "apart",
                    "table",
                ]));
            }
            _ => {
                return Err(
                    line.unknown(&["backdrop", "palette", "color", "reserve", "reduce", "pin"])
                );
            }
        }
        Ok(())
    }
}

fn kind(words: &[&str]) -> Result<Kind, String> {
    let form = "after as comes background, sprite 16x16, or sprite 8x16 tall";
    let size = |text: &str| -> Option<(usize, usize)> {
        let (width, height) = text.split_once('x')?;
        Some((width.parse().ok()?, height.parse().ok()?))
    };
    let (text, tall) = match words {
        ["background"] => return Ok(Kind::Background),
        ["sprite", text] => (text, false),
        ["sprite", text, "tall"] => (text, true),
        _ => return Err(form.into()),
    };
    let (width, height) = size(text).ok_or(form)?;
    if !(1..=128).contains(&width) || !(1..=128).contains(&height) {
        return Err(format!(
            "a sprite is 1 to 128 pixels wide and high, not {text}"
        ));
    }
    Ok(Kind::Sprite {
        width,
        height,
        tall,
    })
}

/// The picture an artist drew.
pub struct Source {
    pub image: Image,
    pub width: usize,
    pub height: usize,
    /// A NES colour for every pixel, or `None` where the picture is clear.
    pub codes: Vec<Option<u8>>,
    pub rgb: Vec<Rgb>,
    /// Every colour of the picture with the code it got, how far off that is
    /// and its first place.
    pub used: BTreeMap<Rgb, Used>,
    /// Whether this came from a `.px` grid, which we cannot repaint.
    pub grid: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Used {
    pub code: u8,
    pub off: u32,
    pub at: (usize, usize),
}

impl Source {
    pub fn read(plan: &mut Plan, bytes: &[u8]) -> Result<Self, String> {
        let grid = plan.file.ends_with(".px");
        let image = if grid {
            self::grid(plan, bytes)?
        } else {
            png::read(bytes)?
        };
        Ok(Self::of(plan, image, grid))
    }

    pub fn of(plan: &Plan, image: Image, grid: bool) -> Self {
        let mut nearest = Nearest {
            said: plan.colors.clone(),
            ..Nearest::default()
        };
        let sprite = plan.kind != Kind::Background;
        let colors = image.colors();
        let mut used = BTreeMap::new();
        let mut codes = Vec::with_capacity(colors.len());
        let mut rgb = Vec::with_capacity(colors.len());
        for (at, &[r, g, b, alpha]) in colors.iter().enumerate() {
            let color = [r, g, b];
            rgb.push(color);
            if alpha < 128 || (sprite && plan.clear == Some(color)) {
                codes.push(None);
                continue;
            }
            let entry = used.entry(color).or_insert_with(|| {
                let (code, off) = nearest.find(color);
                let at = (at % image.width, at / image.width);
                Used { code, off, at }
            });
            codes.push(Some(entry.code));
        }
        Self {
            width: image.width,
            height: image.height,
            image,
            codes,
            rgb,
            used,
            grid,
        }
    }

    pub fn has_clear(&self) -> bool {
        self.codes.iter().any(Option::is_none)
    }

    /// Put other NES colours at some places of the picture. The new colour is
    /// written the way the picture already writes it, if it does.
    pub fn repaint(&self, changes: &[Change]) -> Result<Image, String> {
        if self.grid {
            return Err("a .px grid has to be changed by hand".into());
        }
        let mut image = self.image.clone();
        for change in changes {
            let known = self.codes.iter().position(|code| *code == Some(change.to));
            for &at in &change.pixels {
                match &mut image.pixels {
                    Pixels::Direct(colors) => {
                        colors[at] = known.map_or(color::color(change.to), |known| colors[known]);
                    }
                    Pixels::Indexed { palette, indexes } => {
                        let wanted = color::color(change.to);
                        let index = known
                            .map(|known| usize::from(indexes[known]))
                            .or_else(|| palette.iter().position(|c| *c == wanted));
                        let index = index.unwrap_or_else(|| {
                            palette.push(wanted);
                            palette.len() - 1
                        });
                        indexes[at] =
                            u8::try_from(index).map_err(|_| "the picture's own palette is full")?;
                    }
                }
            }
        }
        Ok(image)
    }
}

/// Pixels that get another colour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub pixels: Vec<usize>,
    pub to: u8,
}

/// Read a grid of digits: `.` or `0` is clear, `1` to `3` are the colours of
/// the first palette of the plan.
fn grid(plan: &mut Plan, bytes: &[u8]) -> Result<Image, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "a .px grid is plain text")?;
    let rows: Vec<&str> = text
        .lines()
        .filter(|row| !row.starts_with('#') && !row.trim().is_empty())
        .collect();
    let rows: Vec<&str> = rows.into_iter().map(str::trim_end).collect();
    let width = rows.first().map_or(0, |row| row.len());
    if width == 0 || width > SCREEN.0 || rows.len() > 1024 {
        return Err("a .px grid has 1 to 256 letters in a row, and at most 1024 rows".into());
    }
    let codes = *plan.palettes[0].get_or_insert([0x00, 0x10, 0x30]);
    let mut palette = vec![[0, 0, 0, 0]];
    palette.extend(codes.map(color::color));
    let mut indexes = Vec::with_capacity(width * rows.len());
    for (y, row) in rows.iter().enumerate() {
        if row.len() != width {
            return Err(format!(
                "row {} has {} letters and the first has {width}",
                y + 1,
                row.len()
            ));
        }
        for (x, letter) in row.chars().enumerate() {
            indexes.push(match letter {
                '.' | '0' => 0,
                '1' => 1,
                '2' => 2,
                '3' => 3,
                _ => {
                    return Err(format!("{letter:?} at {x},{y} is not one of . 0 1 2 3"));
                }
            });
        }
    }
    Ok(Image {
        width,
        height: rows.len(),
        pixels: Pixels::Indexed { palette, indexes },
    })
}

#[cfg(test)]
pub fn plan_of(body: &str) -> Result<Plan, Problem> {
    let document = lines::parse("game.t4", &format!("t4 game 1\n{body}"), "game", 1..=1)?;
    let line = document.lines[0].clone();
    Plan::read(&ArtLine {
        name: line.values()[0].clone(),
        file: line.values()[1].clone(),
        line,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_option() {
        let plan = plan_of(
            "art dock art/dock.png as background
  backdrop $0f
  palette 2 $07 $17 $27
  color #c06030 $17
  reserve 32
  pin 48 32 at 40",
        )
        .unwrap();
        assert_eq!(plan.palettes[2], Some([7, 0x17, 0x27]));
        assert_eq!(
            plan.pins,
            [Pin {
                x: 48,
                y: 32,
                slot: 40
            }]
        );
        let plan = plan_of(
            "art wick art/wick.png as sprite 8x16 tall
  clear #ff00ff
  frame 1 ticks 8
  hit 1 2 3 4",
        )
        .unwrap();
        assert_eq!(
            plan.kind,
            Kind::Sprite {
                width: 8,
                height: 16,
                tall: true
            }
        );
        assert_eq!((plan.ticks[&1], plan.hits[0]), (8, [1, 2, 3, 4]));
    }

    #[test]
    fn mistakes_say_what_to_write() {
        for (body, says) in [
            ("art a a.png as wallpaper", "after as comes"),
            ("art a a.png as sprite 0x8", "1 to 128"),
            ("art a a.png as sprite big", "after as comes"),
            (
                "art a a.png as background\n  palette 4 $01 $02 $03",
                "0 to 3",
            ),
            (
                "art a a.png as background\n  palette 0 $01 $02",
                "write this line as",
            ),
            ("art a a.png as background\n  backdrop $40", "$00 to $3F"),
            ("art a a.png as background\n  backdrop $0d", "Write $0F"),
            (
                "art a a.png as background\n  palette 1 $0D $38 $30",
                "Write $0F",
            ),
            (
                "art a a.png as sprite 8x8\n  color #000000 $0D",
                "Write $0F",
            ),
            ("art a a.png as background\n  clear #ff00ff", "Known here"),
            (
                "art a a.png as background\n  pin 0 0 on 3",
                "write this line as",
            ),
            ("art a a.png as background\n  pin 0 0 at 256", "0 to 255"),
            ("art a a.png as background\n  reserve 256", "at most 255"),
            (
                "art a a.png as sprite 8x8\n  frame 0 ticks 0",
                "write this line as",
            ),
        ] {
            let problem = plan_of(body).unwrap_err();
            assert!(problem.text.contains(says), "{body}: {problem}");
        }
        assert!(Plan::bare("art/1.png", &["background"]).is_err());
        assert_eq!(
            Plan::bare("art/My Dock.png", &["background"]).unwrap().name,
            "my-dock"
        );
    }

    #[test]
    fn a_grid_of_digits_is_a_picture() {
        let mut plan = plan_of("art a a.px as sprite 2x2").unwrap();
        let source = Source::read(&mut plan, b"# eye\n.1\n23\n").unwrap();
        assert_eq!(source.codes, [None, Some(0x00), Some(0x10), Some(0x30)]);
        for wrong in [&b""[..], b".1\n2", b"14", b"\xff"] {
            assert!(Source::read(&mut plan, wrong).is_err());
        }
    }
}
