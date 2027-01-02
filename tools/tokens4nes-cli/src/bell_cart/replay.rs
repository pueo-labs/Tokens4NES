//! A player with a controller. It plays the shipped image from cold boot and
//! presses only buttons. It reads work RAM the way a person reads the screen:
//! to see whether the cartridge is waiting, where the pointer is, and what the
//! town remembers. It never writes memory.
use super::sim::{Act, name};
use super::story::{self, verb};
use crate::nes_emu::PadSession;
use std::collections::HashMap;

pub const A: u8 = 0x80;
pub const B: u8 = 0x40;
pub const SELECT: u8 = 0x20;
pub const START: u8 = 0x10;
pub const UP: u8 = 0x08;
pub const DOWN: u8 = 0x04;
pub const LEFT: u8 = 0x02;
pub const RIGHT: u8 = 0x01;

pub trait Console {
    fn step(&mut self, pad: u8) -> Result<(), String>;
    fn ram(&self) -> Result<Vec<u8>, String>;
    fn sram(&self) -> Result<Vec<u8>, String>;
}

impl Console for PadSession {
    fn step(&mut self, pad: u8) -> Result<(), String> {
        self.advance(pad, 1)
    }
    fn ram(&self) -> Result<Vec<u8>, String> {
        Ok(self.cpu_ram().to_vec())
    }
    fn sram(&self) -> Result<Vec<u8>, String> {
        Ok(self.prg_ram().to_vec())
    }
}

#[cfg(target_os = "linux")]
impl Console for super::libretro::Core {
    fn step(&mut self, pad: u8) -> Result<(), String> {
        Self::step(self, pad)
    }
    fn ram(&self) -> Result<Vec<u8>, String> {
        Self::ram(self)
    }
    fn sram(&self) -> Result<Vec<u8>, String> {
        Self::sram(self)
    }
}

/// Names and addresses from the cartridge's own definitions.
pub fn symbols() -> Result<HashMap<String, usize>, String> {
    let text = std::fs::read_to_string("examples/bell_below_cart/defs.inc").map_err(|e| e.to_string())?;
    let mut map: HashMap<String, usize> = HashMap::new();
    for line in text.lines() {
        let code = line.split(';').next().unwrap_or("");
        let Some((name, value)) = code.split_once('=') else { continue };
        let mut sum = 0;
        for part in value.split('+') {
            let part = part.trim();
            sum += if let Some(h) = part.strip_prefix('$') {
                usize::from_str_radix(h, 16).map_err(|e| format!("{line}: {e}"))?
            } else if let Ok(n) = part.parse() {
                n
            } else {
                *map.get(part).ok_or_else(|| format!("{line}: unknown {part}"))?
            };
        }
        map.insert(name.trim().into(), sum);
    }
    Ok(map)
}

/// Called with the console and the frame number after every frame.
pub type Watch<C> = Box<dyn FnMut(&C, usize)>;

pub struct Player<C: Console> {
    pub c: C,
    sym: HashMap<String, usize>,
    pub log: Vec<u8>,
    pub watch: Option<Watch<C>>,
}

pub const TITLE: u8 = 0;
pub const BAR: u8 = 1;
pub const PICK: u8 = 2;
pub const BOARD: u8 = 3;
pub const PAGE: u8 = 4;
pub const CARD: u8 = 6;
pub const ROPE: u8 = 7;

impl<C: Console> Player<C> {
    pub fn new(c: C) -> Result<Self, String> {
        Ok(Self { c, sym: symbols()?, log: Vec::new(), watch: None })
    }
    pub fn at(&self, name: &str) -> usize {
        *self.sym.get(name).unwrap_or_else(|| panic!("no symbol {name}"))
    }
    pub fn get(&self, name: &str) -> Result<u8, String> {
        Ok(self.c.ram()?[self.at(name)])
    }
    pub fn bytes(&self, name: &str, n: usize) -> Result<Vec<u8>, String> {
        let a = self.at(name);
        Ok(self.c.ram()?[a..a + n].to_vec())
    }
    pub fn flag(&self, name: &str) -> Result<bool, String> {
        let id = usize::from(super::story::flag(name));
        Ok(self.bytes("st_flags", story::FLAG_BYTES)?[id / 8] >> (id % 8) & 1 != 0)
    }
    pub fn frames(&mut self, pad: u8, n: usize) -> Result<(), String> {
        for _ in 0..n {
            self.c.step(pad)?;
            self.log.push(pad);
            if let Some(w) = &mut self.watch {
                w(&self.c, self.log.len());
            }
        }
        Ok(())
    }
    pub fn tap(&mut self, pad: u8) -> Result<(), String> {
        self.frames(pad, 3)?;
        self.frames(0, 4)
    }
    fn screen(&self) -> Result<u8, String> {
        self.get("ui_mode")
    }
    /// Wait until the cartridge shows one of these screens.
    pub fn until(&mut self, want: &[u8], limit: usize) -> Result<u8, String> {
        for _ in 0..limit {
            let m = self.screen()?;
            if want.contains(&m) && self.get("fade")? == 0 {
                return Ok(m);
            }
            self.frames(0, 1)?;
        }
        Err(format!(
            "frame {}: waited {limit} frames for screen {want:?}, still on {} at place {} turn {}",
            self.log.len(),
            self.screen()?,
            self.get("st_place")?,
            self.get("st_turn")?
        ))
    }
    /// Read pages, hurrying the text, until the verb bar or an ending card.
    pub fn read(&mut self) -> Result<u8, String> {
        for _ in 0..60 {
            // Hold A through the typing, then a fresh press turns the page.
            let mut n = 0;
            while ![BAR, PAGE, CARD, PICK, BOARD, ROPE].contains(&self.screen()?) {
                self.frames(if n % 40 < 34 { A } else { 0 }, 1)?;
                n += 1;
                if n > 2400 {
                    return Err(format!("frame {}: the cartridge stopped talking and never asked", self.log.len()));
                }
            }
            self.frames(0, 3)?;
            match self.screen()? {
                PAGE => self.tap(A)?,
                // Only the best ending asks for a peal by itself.
                ROPE if self.get("ending")? != 0 => self.pull(story::PEALS[3].groups)?,
                m if m == TITLE => {}
                m => return Ok(m),
            }
        }
        Err("sixty pages without a prompt".into())
    }
    /// To the title, past any word about a damaged save.
    pub fn wake(&mut self) -> Result<(), String> {
        self.frames(0, 60)?;
        for _ in 0..8 {
            if self.until(&[TITLE, PAGE], 900)? == PAGE {
                self.tap(A)?;
            } else if self.get("raster")? == 2 && self.get("busy")? == 0 {
                break;
            }
            self.frames(0, 10)?;
        }
        self.frames(0, 20)
    }
    pub fn begin(&mut self) -> Result<(), String> {
        self.wake()?;
        self.tap(START)?;
        let m = self.read()?;
        if m == BAR { Ok(()) } else { Err(format!("a new night opened on screen {m}")) }
    }
    /// Type a line on the letter board with the pad, then START.
    pub fn say(&mut self, text: &str) -> Result<u8, String> {
        self.until(&[BAR], 400)?;
        self.tap(SELECT)?;
        self.until(&[BOARD], 200)?;
        self.keys(text)?;
        self.enter()?;
        self.read()
    }
    /// START on the board, and wait while the line is looked through.
    pub fn enter(&mut self) -> Result<(), String> {
        self.tap(START)?;
        for _ in 0..60 {
            if self.get("ui_mode")? != BOARD {
                break;
            }
            self.frames(0, 1)?;
        }
        Ok(())
    }
    pub fn keys(&mut self, text: &str) -> Result<(), String> {
        // The board is drawn over a few frames, and takes presses after that.
        self.frames(0, 8)?;
        for ch in text.bytes() {
            let want = match ch {
                b' ' => 27,
                b'\'' => 26,
                _ => ch - b'A',
            };
            for _ in 0..40 {
                let at = self.get("kb_cur")?;
                if at == want {
                    break;
                }
                let row = |k: u8| if k >= 27 { 3 } else { k / 9 };
                let pad = if row(at) < row(want) {
                    DOWN
                } else if row(at) > row(want) {
                    UP
                } else if at < want {
                    RIGHT
                } else {
                    LEFT
                };
                self.tap(pad)?;
            }
            let before = self.get("line_len")?;
            self.tap(A)?;
            // The board redraws a few rows after each letter.
            let mut n = 0;
            while self.get("line_len")? == before {
                self.frames(0, 1)?;
                n += 1;
                if n > 60 {
                    return Err(format!("letter {} did not arrive in {text}, on screen {}, {before} letters, key {}", ch as char, self.get("ui_mode")?, self.get("kb_cur")?));
                }
            }
            self.frames(0, 4)?;
        }
        Ok(())
    }
    fn point(&mut self, name: &str, want: u8, across: u8) -> Result<(), String> {
        for _ in 0..60 {
            let at = self.get(name)?;
            if at == want {
                return Ok(());
            }
            let pad = if name == "bar_cur" {
                if at < want { RIGHT } else { LEFT }
            } else if at / across < want / across {
                DOWN
            } else if at / across > want / across {
                UP
            } else if at < want {
                RIGHT
            } else {
                LEFT
            };
            self.tap(pad)?;
            self.frames(0, 6)?;
        }
        Err(format!("pointer {name} never reached {want}"))
    }
    /// Choose a command from the verb bar and word lists. Words are noun names,
    /// "-" for the plain choice. Two words use SELECT on the first.
    pub fn choose(&mut self, verb: &str, words: &[&str]) -> Result<u8, String> {
        self.until(&[BAR], 400)?;
        self.on_bar(verb)?;
        self.tap(A)?;
        for (i, w) in words.iter().enumerate() {
            self.until(&[PICK], 300)?;
            self.frames(0, 6)?;
            let id = if *w == "-" { 0 } else { super::story::noun(w) };
            let n = usize::from(self.get("pick_n")?);
            let list = self.bytes("picks", n)?;
            let k = list.iter().position(|&x| x == id).ok_or_else(|| {
                let names: Vec<&str> = list.iter().map(|&x| if x == 0 { "-" } else { super::story::NOUNS[usize::from(x) - 1] }).collect();
                format!("{verb}: {w} is not offered among {names:?}")
            })?;
            self.point("pick_cur", k as u8, 3)?;
            let more = verb == "ASK" && i + 2 == words.len() && i + 1 < words.len() && self.get("cmd_who")? != 0;
            self.tap(if more { SELECT } else { A })?;
            self.frames(0, 4)?;
        }
        self.read()
    }
    /// Choose WRITE and a word, read the warning, then answer it with `pad`.
    pub fn write_and_answer(&mut self, word: &str, pad: u8) -> Result<u8, String> {
        self.choose_only("WRITE", word)?;
        self.warned(word, pad)
    }
    /// Choose a verb and one word, and leave what comes next unread.
    pub fn choose_only(&mut self, verb: &str, word: &str) -> Result<(), String> {
        self.until(&[BAR], 400)?;
        self.on_bar(verb)?;
        self.tap(A)?;
        self.until(&[PICK], 300)?;
        self.frames(0, 6)?;
        let n = usize::from(self.get("pick_n")?);
        let offered = self.bytes("picks", n)?;
        let k = offered.iter().position(|&x| x == super::story::noun(word)).ok_or_else(|| format!("not offered among {offered:?}"))?;
        self.point("pick_cur", k as u8, 3)?;
        self.tap(A)
    }
    /// Read what the record still lacks, then answer the last warning.
    fn warned(&mut self, word: &str, pad: u8) -> Result<u8, String> {
        let mut night = super::sim::Night::new(false);
        night.st.copy_from_slice(&self.bytes("st", super::sim::SIZE)?);
        let shown = night.act(&super::sim::Case::new(), Act::Write(story::noun(word)));
        let turns: usize = shown.iter().map(|s| super::cart::pages(s.text)).sum();
        for left in (0..turns).rev() {
            self.until(&[PAGE], 900)?;
            self.tap(if left == 0 { pad } else { A })?;
        }
        self.read()
    }
    pub fn on_bar(&mut self, verb: &str) -> Result<(), String> {
        let v = story::BAR.iter().position(|v| *v == verb).ok_or_else(|| format!("{verb} is not on the bar"))?;
        self.point("bar_cur", v as u8, 6)
    }
    /// Pull the rope: quick inside a group, slow between groups, then listen.
    pub fn pull(&mut self, groups: &[u8]) -> Result<(), String> {
        self.pull_slowly(groups, 30)
    }
    pub fn pull_slowly(&mut self, groups: &[u8], pause: usize) -> Result<(), String> {
        self.until(&[ROPE], 400)?;
        self.frames(0, 4)?;
        for (i, n) in groups.iter().enumerate() {
            self.frames(0, if i > 0 { pause } else { 0 })?;
            for _ in 0..*n {
                self.frames(A, 4)?;
                self.frames(0, 12)?;
            }
        }
        for _ in 0..260 {
            if self.screen()? != ROPE {
                return Ok(());
            }
            self.frames(0, 1)?;
        }
        Err("the rope never let go".into())
    }
    /// RING from the bar, with one of the peals or any other pattern.
    pub fn ring(&mut self, groups: &[u8]) -> Result<u8, String> {
        self.until(&[BAR], 400)?;
        self.on_bar("RING")?;
        self.tap(A)?;
        self.pull(groups)?;
        self.read()
    }
    /// Do one act of the rules by pad: lists for what they offer.
    pub fn play(&mut self, act: Act) -> Result<u8, String> {
        let words = name(act);
        let w: Vec<&str> = words.split(' ').collect();
        match act {
            Act::Ring(k) => self.ring(if usize::from(k) == story::ODD { &[2, 1] } else { story::PEALS[usize::from(k)].groups }),
            Act::Say(v, who, ..) if who != 0 && ["ACCUSE", "STOP"].iter().any(|x| verb(x) == v) => self.say(&format!("{} {}", w[0], w[1])),
            Act::Say(_, who, ..) if who != 0 => {
                let crowd = self.bytes("np_place", 4)?.iter().filter(|p| Ok(**p) == self.get("st_place")).count() > 1;
                self.choose(w[0], &w[if crowd { 1 } else { 2 }..])
            }
            Act::Write(_) => self.write_and_answer(w[1], A),
            _ => self.choose(w[0], &w[1..]),
        }
        .map_err(|e| format!("{words}: {e}"))
    }
    /// One line of a route: "say ..." types it, RING and a peal pulls the rope,
    /// and anything else picks it.
    pub fn act(&mut self, line: &str) -> Result<u8, String> {
        let r = if let Some(text) = line.strip_prefix("say ") {
            self.say(text)
        } else if let Some(p) = line.strip_prefix("RING ") {
            let groups: Vec<u8> = p.bytes().filter(u8::is_ascii_digit).map(|d| d - b'0').collect();
            self.ring(&groups)
        } else if let Some(w) = line.strip_prefix("WRITE ") {
            self.write_and_answer(w, A)
        } else {
            let w: Vec<&str> = line.split(' ').collect();
            self.choose(w[0], &w[1..])
        };
        r.map_err(|e| format!("{line}: {e}"))
    }
    pub fn route(&mut self, lines: &[&str]) -> Result<(), String> {
        for l in lines {
            self.act(l)?;
        }
        Ok(())
    }
    /// From the last page of an ending to its card, carving `stone` if asked.
    pub fn close(&mut self, stone: &str) -> Result<u8, String> {
        for _ in 0..8 {
            match self.read()? {
                BOARD => {
                    self.keys(stone)?;
                    self.enter()?;
                }
                CARD => return self.get("ending"),
                m => return Err(format!("the ending stopped on screen {m}")),
            }
        }
        Err("no ending card".into())
    }
}

/// The whole truth, by word lists, typing and one peal, in about fifteen turns.
pub const WHOLE: &[&str] = &[
    "LOOK SIGN", "GO HALL", "LOOK REGISTER", "GO YARD", "LOOK STONE", "say THINK STONE AND REGISTER", "GO BELFRY", "RING 2 2", "GO SLUICE", "say READ THE LOG",
    "GO HALL", "LOOK MINUTES", "LOOK LIGHT", "GO SHORE", "say WHO LIT THE LAMP", "ASK NAME", "GO BELFRY", "RING 2 2", "GO STOVE", "say ASK MAREN ABOUT ILSA", "GO HALL",
    "WRITE ILSA",
];
