//! This kit's own NES emulator as a [`play::Machine`], and the things only it
//! can see: late frames, crowded lines and drawing at the wrong moment.

use super::super::shelf::png::Image;
use super::super::shelf::report::{Evidence, Finding, Level};
use super::super::shelf::route::Fill;
use super::super::shelf::wav::Sound;
use super::game::advice;
use super::names::Place;
use super::play::{self, seconds};
use crate::apu;
use crate::nes_emu::machine::Machine;

pub const NAME: &str = "our emulator";

/// The pad's buttons, with the bit each one has here.
pub const INPUTS: [&str; 8] = ["a", "b", "select", "start", "up", "down", "left", "right"];

const SPRITES_ON_A_LINE: usize = 8;

/// Refuse what a real pad cannot do.
pub fn check_inputs(inputs: &[String]) -> Result<(), String> {
    for (one, other) in [("left", "right"), ("up", "down")] {
        if [one, other]
            .iter()
            .all(|name| inputs.iter().any(|i| i == name))
        {
            return Err(format!("a real pad cannot hold {one} and {other} together"));
        }
    }
    Ok(())
}

/// Something odd that lasted or came back: first frame, worst frame, count.
#[derive(Clone, Copy, Debug, Default)]
struct Odd {
    first: u64,
    count: u64,
    worst: u64,
    worst_frame: u64,
    worst_line: usize,
}

impl Odd {
    fn add(&mut self, frame: u64, size: u64, line: usize) {
        if self.count == 0 {
            self.first = frame;
        }
        self.count += 1;
        if size > self.worst {
            (self.worst, self.worst_frame, self.worst_line) = (size, frame, line);
        }
    }
}

pub struct Ours {
    machine: Machine,
    image: Vec<u8>,
    frames: u64,
    /// The screen when [`play::Machine::changed`] was last asked.
    screen: (Vec<u8>, Vec<u8>),
    polled: bool,
    late: Odd,
    late_run: u64,
    crowded: Odd,
    draws: Odd,
}

/// Whether our emulator can show this image as it should look.
pub fn can_play(image: &[u8]) -> Result<(), String> {
    if image.len() < 16 || &image[..4] != b"NES\x1a" {
        return Err("this is not a NES image. It should start with the letters NES".into());
    }
    let mapper = (image[6] >> 4) | (image[7] & 0xf0);
    let board = |why: &str| Err(format!("our emulator does not know {why}"));
    if image[6] & 4 != 0 {
        return board("images with a trainer, 512 extra bytes before the program");
    }
    if image[7] & 0x0c == 8 && (image[8] != 0 || image[9] != 0) {
        return board("boards this large or unusual");
    }
    if !matches!(mapper, 0 | 1 | 2 | 3 | 5) {
        return board(&format!("the board with mapper number {mapper}"));
    }
    if mapper == 1 && image[5] > 1 {
        return board("MMC1 boards that switch picture ROM");
    }
    Ok(())
}

impl Ours {
    pub fn start(image: &[u8], fill: Fill) -> Result<Self, String> {
        can_play(image)?;
        let machine = Machine::open_for_play(image, &|count| fill.bytes(count))?;
        Ok(Self {
            machine,
            image: image.to_vec(),
            frames: 0,
            screen: Default::default(),
            polled: false,
            late: Odd::default(),
            late_run: 0,
            crowded: Odd::default(),
            draws: Odd::default(),
        })
    }

    /// The most sprites on one line of the picture just shown.
    fn crowd(&self) -> (usize, usize) {
        let Some((sprites, tall)) = self.machine.sprites() else {
            return (0, 0);
        };
        let height = if tall { 16 } else { 8 };
        let mut lines = [0usize; 240 + 32];
        for sprite in sprites.as_chunks::<4>().0 {
            // A sprite shows one line below the number in its first byte.
            let top = usize::from(sprite[0]) + 1;
            lines[top..top + height].iter_mut().for_each(|n| *n += 1);
        }
        let worst = (0..240).max_by_key(|&line| (lines[line], usize::MAX - line));
        worst.map_or((0, 0), |line| (lines[line], line))
    }

    /// What was odd over the whole play, as warnings. Each names the first or
    /// worst frame and its time.
    pub fn oddities(&self, file: Option<&str>, again: &str) -> Vec<Finding> {
        let rate = play::Machine::rate(self);
        let when = |frame: u64| format!("{} in", seconds(frame, rate));
        let base = |rule: &str, title: String, frame: u64| Finding {
            rule: rule.into(),
            level: Level::Warning,
            title,
            file: file.map(Into::into),
            frame: Some(frame),
            area: Some(when(frame)),
            evidence: Some(Evidence::Measured(NAME.into())),
            again: Some(format!("{again} --until {frame}")),
            ..Finding::default()
        };
        let times = |count: u64| match count {
            1 => "once".to_string(),
            _ => format!("in {count} frames"),
        };
        let mut found = Vec::new();
        if self.late.count > 0 {
            let odd = self.late;
            let mut finding = base(
                "nes.late-frame",
                format!("The game was late {}", times(odd.count)),
                odd.first,
            );
            finding.found = Some(format!("longest stretch {} in a row", odd.worst));
            finding.limit = Some("0".into());
            finding.why =
                Some("It did not read the pad in time. Movement stutters and slows down.".into());
            finding.fixes = vec![
                advice("Do less in that frame, or spread the work over two."),
                advice("If this is a pause on purpose, such as loading a room, leave it."),
            ];
            found.push(finding);
        }
        if self.crowded.count > 0 {
            let odd = self.crowded;
            let mut finding = base(
                "nes.sprite-line",
                "Too many sprites on one line".into(),
                odd.worst_frame,
            );
            finding.area = Some(format!(
                "line {}, {}",
                odd.worst_line,
                when(odd.worst_frame)
            ));
            finding.found = Some(format!("{} sprites, {}", odd.worst, times(odd.count)));
            finding.limit = Some(SPRITES_ON_A_LINE.to_string());
            finding.why = Some("The ninth and later sprites are not drawn on that line.".into());
            finding.fixes = vec![
                advice(
                    "Move one of them up or down, or draw something that stands still as background.",
                ),
                advice(
                    "Change the order of the sprites every frame. They flicker, and none is lost for good.",
                ),
            ];
            found.push(finding);
        }
        if self.draws.count > 0 {
            let odd = self.draws;
            let mut finding = base(
                "nes.draw-late",
                format!(
                    "The game wrote to the picture chip while it was drawing, {}",
                    times(odd.count)
                ),
                odd.first,
            );
            finding.found = Some(format!("{} writes in frame {}", odd.worst, odd.worst_frame));
            finding.why = Some("On a real console this can put wrong tiles on the screen.".into());
            finding.fixes = vec![
                advice(
                    "Write to $2003 to $2007 and $4014 only at the start of the NMI, and do less there.",
                ),
                advice("If the game changes the picture half way down on purpose, this is fine."),
            ];
            found.push(finding);
        }
        found
    }

    /// What our pictures leave out, for games where it matters.
    pub fn not_drawn(&self) -> Option<String> {
        let what: Vec<&str> = [
            (self.machine.scrolled(), "scrolls"),
            (
                self.machine.split(),
                "changes the picture part of the way down the screen",
            ),
            (
                self.machine.unseen(),
                "switches screens or picture banks on its board",
            ),
        ]
        .into_iter()
        .filter_map(|(does, what)| does.then_some(what))
        .collect();
        (!what.is_empty()).then(|| {
            let what = what.join(" and ");
            format!("this game {what}, and {NAME} does not draw that")
        })
    }

    /// Everything the game played, as sound.
    pub fn sound(&mut self) -> Sound {
        let (writes, cycles, high) = self.machine.sound_log();
        let memory = |at: u16| high[usize::from(at.max(0x8000) - 0x8000)];
        let wave = apu::render_with(&writes, 0, cycles, &memory, apu::Filter::Nes);
        Sound {
            rate: apu::SAMPLE_RATE,
            channels: 1,
            samples: apu::to_pcm16(&wave, 1.0).0,
        }
    }

    /// The whole machine as bytes, and the battery memory.
    pub fn state(&self) -> (Vec<u8>, Vec<u8>) {
        let battery = self.machine.prg_ram()[..0x2000].to_vec();
        (self.machine.save_playing().encode(), battery)
    }
}

impl play::Machine for Ours {
    fn name(&self) -> &str {
        NAME
    }

    fn rate(&self) -> f64 {
        if self.machine.is_pal() {
            crate::region::PAL_CPU_HZ / crate::region::PAL_FRAME_CYCLES
        } else {
            crate::region::NTSC_CPU_HZ / crate::region::NTSC_FRAME_CYCLES
        }
    }

    fn step(&mut self, inputs: &[String]) -> Result<(), String> {
        let held = |name: &&str| inputs.iter().any(|input| input == name);
        let mask = INPUTS
            .iter()
            .fold(0u8, |mask, name| mask << 1 | u8::from(held(name)));
        let writes = self.machine.late_ppu_writes();
        let polled = self.machine.step(mask).map_err(plain)?;
        self.frames += 1;
        self.polled |= polled;
        // A dark screen means the game is loading, which is not being late.
        if self.polled && !polled && self.machine.display_on() {
            self.late_run += 1;
            self.late.add(self.frames, self.late_run, 0);
        } else {
            self.late_run = 0;
        }
        let writes = self.machine.late_ppu_writes() - writes;
        if writes > 0 {
            self.draws.add(self.frames, writes.into(), 0);
        }
        let (crowd, line) = self.crowd();
        if crowd > SPRITES_ON_A_LINE {
            self.crowded.add(self.frames, crowd as u64, line);
        }
        Ok(())
    }

    fn picture(&mut self) -> Result<Image, String> {
        Image::from_rgb(256, 240, &self.machine.pixels())
    }

    fn changed(&mut self) -> Result<bool, String> {
        let state = self.machine.screen_state();
        if state == self.screen.0 {
            return Ok(false);
        }
        let pixels = self.machine.pixels();
        let changed = pixels != self.screen.1;
        self.screen = (state, pixels);
        Ok(changed)
    }

    fn read(&self, place: Place) -> Option<i64> {
        Some(match place {
            Place::Late => self.late.count as i64,
            Place::LateDraws => self.draws.count as i64,
            Place::Frame => self.frames as i64,
            Place::Memory { address, bytes } => (0..u16::from(bytes)).rev().fold(0, |sum, i| {
                let at = usize::from(address + i);
                let byte = match at {
                    0x6000.. => self.machine.prg_ram()[at - 0x6000],
                    _ => self.machine.ram()[at],
                };
                sum << 8 | i64::from(byte)
            }),
        })
    }

    fn exact_colors(&self) -> bool {
        true
    }

    fn shows_all(&self) -> bool {
        self.not_drawn().is_none()
    }

    fn twin(&self) -> Option<Box<dyn play::Machine>> {
        let mut machine = Machine::open(&self.image, None).ok()?;
        machine.load(&self.machine.save_playing()).ok()?;
        Some(Box::new(Self {
            machine,
            image: Vec::new(),
            frames: self.frames,
            screen: Default::default(),
            ..*self
        }))
    }
}

/// The emulator's own words for a crash, for people.
fn plain(problem: String) -> String {
    let parts = problem
        .split_once("opcode 0x")
        .and_then(|(_, rest)| rest.split_once(" at PC=0x"));
    match parts {
        Some((byte, at)) => {
            format!("the processor met ${byte} at ${at}, which is not an instruction")
        }
        None => problem,
    }
}
