//! Another emulator as a [`play::Machine`]: a libretro core that is installed
//! on this computer, for a second opinion. This kit never ships one.

use super::super::shelf::host::{self, Error, Host, Memory, Setup, pad_button};
use super::super::shelf::png::Image;
use super::super::shelf::route::Fill;
use super::super::shelf::wav::Sound;
use super::names::Place;
use super::play;
use std::path::Path;

/// A core this kit has tried, and how to make it behave like a plain console.
struct Known {
    name: &'static str,
    options: &'static [(&'static str, &'static str)],
    /// The option that fills memory at power on, with its words for zeros and ones.
    memory: (&'static str, &'static str, &'static str),
}

const KNOWN: [Known; 2] = [
    Known {
        name: "mesen",
        options: &[],
        memory: ("mesen_ramstate", "All 0s (Default)", "All 1s"),
    },
    Known {
        name: "nestopia",
        options: &[
            ("nestopia_overscan_v_top", "0"),
            ("nestopia_overscan_v_bottom", "0"),
        ],
        memory: ("nestopia_ram_power_state", "0x00", "0xFF"),
    },
];

/// The names of the cores we know, most wanted first.
pub fn names() -> Vec<&'static str> {
    KNOWN.iter().map(|known| known.name).collect()
}

/// The first core that is installed.
pub fn installed() -> Option<&'static str> {
    names()
        .into_iter()
        .find(|name| host::find_core(name).is_some())
}

pub struct Core {
    host: Host,
    name: String,
    before: Option<Image>,
    sound: Vec<i16>,
    /// What could not be set up as the route asks.
    pub remark: Option<String>,
}

impl Core {
    /// Switch on `image` in the core called `name`. `folder` is private to
    /// this play.
    pub fn start(name: &str, image: &Path, folder: &Path, fill: Fill) -> Result<Self, Error> {
        let known = KNOWN.iter().find(|known| known.name == name);
        let Some(known) = known else {
            let all = names().join(" and ");
            let text = format!("this kit knows the emulators {all}, not {name:?}");
            return Err(Error::Failed(text));
        };
        let Some(core) = host::find_core(name) else {
            return Err(Error::Missing(format!(
                "the emulator {name} is not installed. See: cargo t4 doctor"
            )));
        };
        let (memory, zeros, ones) = known.memory;
        let (value, remark) = match fill {
            Fill::Zeros => (zeros, None),
            Fill::Ones => (ones, None),
            Fill::Random(_) => (
                ones,
                Some(format!(
                    "memory noise in {name}, which started with ones instead"
                )),
            ),
        };
        let mut options = known.options.to_vec();
        options.push((memory, value));
        let host = Host::start(&Setup {
            core: &core,
            image,
            folder,
            options: &options,
            save: None,
        })?;
        Ok(Self {
            host,
            name: name.into(),
            before: None,
            sound: Vec::new(),
            remark,
        })
    }

    /// The core's own name and version.
    pub fn version(&self) -> &str {
        self.host.name()
    }

    pub fn sound(&mut self) -> Sound {
        Sound {
            rate: self.host.sample_rate().round().max(1.0) as u32,
            channels: 2,
            samples: std::mem::take(&mut self.sound),
        }
    }

    /// Battery memory.
    pub fn save(&self) -> Option<Vec<u8>> {
        self.host.save()
    }
}

impl play::Machine for Core {
    fn name(&self) -> &str {
        &self.name
    }

    fn rate(&self) -> f64 {
        self.host.frame_rate()
    }

    fn step(&mut self, inputs: &[String]) -> Result<(), String> {
        let buttons = inputs.iter().filter_map(|name| pad_button(name));
        self.host.pad(0, buttons.fold(0, |all, one| all | one));
        self.host.step(1);
        let sound = self.host.take_sound().map_err(|e| e.to_string())?;
        self.sound.extend(sound);
        Ok(())
    }

    fn picture(&mut self) -> Result<Image, String> {
        self.host.picture().map_err(|e| e.to_string())
    }

    fn changed(&mut self) -> Result<bool, String> {
        let now = Some(self.picture()?);
        let changed = now != self.before;
        self.before = now;
        Ok(changed)
    }

    fn read(&self, place: Place) -> Option<i64> {
        let Place::Memory { address, bytes } = place else {
            return match place {
                Place::Frame => Some(self.host.frames() as i64),
                _ => None,
            };
        };
        let (memory, start) = if address >= 0x6000 {
            (Memory::Save, 0x6000)
        } else {
            (Memory::System, 0)
        };
        let bytes_there = self.host.memory(memory)?;
        let at = usize::from(address - start);
        let value = bytes_there.get(at..at + usize::from(bytes))?;
        Some(
            value
                .iter()
                .rev()
                .fold(0, |sum, &b| sum << 8 | i64::from(b)),
        )
    }

    fn exact_colors(&self) -> bool {
        false
    }

    fn twin(&self) -> Option<Box<dyn play::Machine>> {
        None
    }
}
