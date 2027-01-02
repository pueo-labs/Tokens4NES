//! Names for places in memory: `value` lines in `game.t4`, the linker's own
//! labels, and a few things every game has, such as `late`.

use super::super::shelf::paths::Project;
use super::game::{Game, address_of};
use std::collections::BTreeMap;

/// What a name in a route means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// One byte, or two with the low one first.
    Memory { address: u16, bytes: u8 },
    /// Frames in which the game did not get round to reading the pad.
    Late,
    /// Writes to the picture chip while it was busy drawing.
    LateDraws,
    /// Frames since the power came on.
    Frame,
}

const ALWAYS: [(&str, Place); 3] = [
    ("late", Place::Late),
    ("late-draws", Place::LateDraws),
    ("frame", Place::Frame),
];

#[derive(Debug, Default)]
pub struct Names {
    known: BTreeMap<String, Place>,
    /// Places of the game whose names mean something else in a route.
    hidden: BTreeMap<String, u16>,
    /// The label file, when one was read.
    pub file: Option<String>,
}

impl Names {
    /// Collect the names of `game`. Labels are read from the file `game.t4`
    /// names, or from the one beside the image if it is there.
    pub fn load(project: &Project, game: &Game, image: &str) -> Result<Self, String> {
        let mut names = Self::default();
        let beside = image.strip_suffix(".nes").unwrap_or(image);
        let file = match &game.labels {
            Some(file) => Some(file.clone()),
            None => {
                let file = format!("{beside}.labels");
                project.path(&file)?.is_file().then_some(file)
            }
        };
        if let Some(file) = file {
            for (name, address) in labels(&file, &project.read_text(&file)?)? {
                names.add(name, address, 1);
            }
            names.file = Some(file);
        }
        // The maker's own names win over labels.
        for value in &game.values {
            names.add(value.name.clone(), value.address, value.bytes);
        }
        for (name, place) in ALWAYS {
            let own = names.known.insert(name.into(), place);
            if let Some(Place::Memory { address, .. }) = own {
                names.hidden.insert(name.into(), address);
            }
        }
        Ok(names)
    }

    fn add(&mut self, name: String, address: u16, bytes: u8) {
        self.known.insert(name, Place::Memory { address, bytes });
    }

    /// The place in the game that is also called `name`, when a route that says
    /// `name` means something else.
    pub fn hidden(&self, name: &str) -> Option<u16> {
        self.hidden.get(name).copied()
    }

    /// What `name` means, or how to give it a meaning.
    pub fn find(&self, name: &str) -> Result<Place, String> {
        let direct = address_of(name).map(|address| Place::Memory { address, bytes: 1 });
        let Some(place) = direct.or_else(|| self.known.get(name).copied()) else {
            let mut near: Vec<(usize, &String)> = self
                .known
                .keys()
                .map(|known| (steps(&known.to_lowercase(), &name.to_lowercase()), known))
                .filter(|(steps, _)| *steps <= 2)
                .collect();
            near.sort();
            return Err(match near.first() {
                Some((_, known)) => format!("nothing is called {name:?}. Did you mean {known:?}?"),
                None => format!(
                    "nothing is called {name:?}. Give it a place in game.t4, such as: value {name} $0012"
                ),
            });
        };
        if let Place::Memory { address, bytes } = place {
            let last = address.saturating_add(u16::from(bytes) - 1);
            let working = last < 0x0800;
            let battery = address >= 0x6000 && last < 0x8000;
            if !working && !battery {
                return Err(format!(
                    "{name} is at ${address:04X}. A route can look at $0000 to $07FF and $6000 to $7FFF"
                ));
            }
        }
        Ok(place)
    }
}

/// Read the label file of `ld65 -Ln`: lines such as `al 000012 .score`.
fn labels(file: &str, text: &str) -> Result<Vec<(String, u16)>, String> {
    let mut found = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let (address, name) = match words[..] {
            [] => continue,
            ["al", address, name] => (address, name),
            _ => {
                return Err(format!(
                    "{file}:{}: this is not a label file. Make one with: ld65 -Ln {file}",
                    i + 1
                ));
            }
        };
        let address = u32::from_str_radix(address, 16)
            .map_err(|_| format!("{file}:{}: {address:?} is not an address", i + 1))?;
        // Labels beyond the machine's own addresses are sizes and the like.
        if let Ok(address) = u16::try_from(address) {
            found.push((name.trim_start_matches('.').to_string(), address));
        }
    }
    Ok(found)
}

/// How many letters to change, add or remove to get from `a` to `b`.
fn steps(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().take(64).collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().take(64).enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let change = corner + usize::from(x != *y);
            corner = row[j + 1];
            row[j + 1] = change.min(row[j] + 1).min(corner + 1);
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Names {
        let mut names = Names::default();
        for (name, address) in labels("a", "al 000012 .score\nal 00C000 .reset\n").unwrap() {
            names.add(name, address, 1);
        }
        for (name, place) in ALWAYS {
            names.known.insert(name.into(), place);
        }
        names
    }

    #[test]
    fn finds_labels_addresses_and_what_every_game_has() {
        let names = names();
        let at = |address| Ok(Place::Memory { address, bytes: 1 });
        assert_eq!(names.find("score"), at(0x12));
        assert_eq!(names.find("$6f80"), at(0x6f80));
        assert_eq!(names.find("late"), Ok(Place::Late));
    }

    #[test]
    fn unknown_names_get_a_useful_answer() {
        let names = names();
        for (name, says) in [
            ("scor", "Did you mean \"score\""),
            ("SCORE", "Did you mean \"score\""),
            ("lives", "value lives $0012"),
            ("reset", "A route can look at"),
            ("$2002", "A route can look at"),
        ] {
            let problem = names.find(name).unwrap_err();
            assert!(problem.contains(says), "{name}: {problem}");
        }
        assert!(labels("a", "PK\u{3}").is_err());
        assert!(labels("a", "al zz .b").is_err());
        assert!(labels("a", "al 0112345 .size").unwrap().is_empty());
    }
}
