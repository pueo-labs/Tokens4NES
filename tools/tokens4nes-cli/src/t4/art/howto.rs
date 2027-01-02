//! The lines a program needs to show a picture that it does not use yet, in
//! the way the program already does it.

use super::super::run::stale;
use super::super::shelf::paths::Project;
use super::emit::label;
use super::plan::Plan;
use super::sprite::Sprites;

/// The program of the project, as far as we need it.
#[derive(Default)]
pub struct Program {
    files: Vec<(String, String)>,
}

impl Program {
    pub fn read(project: &Project) -> Self {
        let assembly = |name: &String| name.ends_with(".s") || name.ends_with(".asm");
        let files = stale::sources(project).into_iter().filter(assembly);
        Self {
            files: files
                .filter_map(|name| Some((project.read_text(&name).ok()?, name)))
                .map(|(text, name)| (name, text))
                .collect(),
        }
    }

    /// The first file and line that holds all of `words`.
    fn line(&self, words: &[&str]) -> Option<(&str, &str)> {
        self.files.iter().find_map(|(name, text)| {
            let line = text.lines().find(|line| {
                let code = line.split(';').next().unwrap_or_default();
                words.iter().all(|word| code.contains(word))
            })?;
            Some((name.as_str(), line.trim()))
        })
    }

    /// What to add for this picture, or nothing if the program knows it.
    pub fn lines_for(&self, plan: &Plan, sprites: Option<&Sprites>, whole: bool) -> Vec<String> {
        let include = format!("{}.inc\"", plan.name);
        let others = self.line(&[".include", "build/art/"]);
        if self.files.is_empty() || self.line(&[".include", &include]).is_some() {
            return Vec::new();
        }
        let file = others.map_or(self.files[0].0.as_str(), |(file, _)| file);
        let name = label(&plan.name);
        let upper = name.to_uppercase();
        let mut out = vec![format!(
            "  {:<9} {file} does not use it yet. Add these lines.",
            "Next"
        )];
        let mut block = |place: String, lines: Vec<String>| {
            out.push(format!("            {place}"));
            out.extend(lines.into_iter().map(|line| {
                let end = if line.is_empty() {
                    ""
                } else {
                    "                "
                };
                format!("{end}{line}")
            }));
        };
        let near = |line: Option<(&str, &str)>, other: &str| {
            line.map_or(other.to_string(), |(_, line)| format!("Below {line}"))
        };
        block(
            near(others, "Where the data is"),
            vec![format!(".include \"build/art/{0}/{0}.inc\"", plan.name)],
        );
        let copies = self
            .line(&[".macro", "copy", "from", "to", "length"])
            .is_some();
        let Some(sprites) = sprites else {
            let mut parts = vec![(
                format!("{name}_tiles"),
                format!("{upper}_TILE_BASE * 16"),
                format!("{upper}_TILE_COUNT * 16"),
            )];
            // The map of a small picture has to be copied row by row.
            if whole {
                parts.push((format!("{name}_map"), "$2000".into(), "960".into()));
                parts.push((format!("{name}_colors"), "$23C0".into(), "64".into()));
            }
            parts.push((format!("{name}_palette"), "$3F00".into(), "16".into()));
            let parts = parts.into_iter().map(|(from, to, length)| match copies {
                true => format!("copy {from}, {to}, {length}"),
                false => format!("{length} bytes from {from} to {to}"),
            });
            block(
                "Where this screen begins, while the picture is off".into(),
                parts.collect(),
            );
            return out;
        };
        let used: Vec<usize> = (0..4).filter(|&i| sprites.used[i]).collect();
        // Small sprites all come from the table $2000 names, tall ones each
        // from their own.
        let table = if sprites.tall {
            format!("{upper}_TABLE + ")
        } else if self.line(&["_tiles", "$1000"]).is_some() || !copies {
            "$1000 + ".into()
        } else {
            String::new()
        };
        let from = |i: usize| match i {
            0 => format!("{name}_palette"),
            _ => format!("{name}_palette + {}", i * 4),
        };
        let to = |i: usize| format!("$3F{:02X}", 0x10 + i * 4);
        let tiles = format!("{table}{upper}_TILE_BASE * 16");
        if copies {
            let mut lines = vec![format!(
                "copy {name}_tiles, {tiles}, {upper}_TILE_COUNT * 16"
            )];
            lines.extend(
                used.iter()
                    .map(|&i| format!("copy {}, {}, 4", from(i), to(i))),
            );
            // The backdrop is written last, by the background's palette.
            let known = self.line(&["copy ", "_palette", "$3F1"]);
            block(
                near(
                    known,
                    "Above the line that copies the palette of the background",
                ),
                lines,
            );
        } else {
            let mut lines = vec![format!(
                "{upper}_TILE_COUNT * 16 bytes from {name}_tiles to {tiles}, or to $0000 on if $2000 says so"
            )];
            lines.extend(
                used.iter()
                    .map(|&i| format!("4 bytes from {} to {}", from(i), to(i))),
            );
            block(
                "Copy to the picture chip, before the background's palette".into(),
                lines,
            );
        }
        if let Some((_, hide)) = self
            .line(&["@hide:"])
            .filter(|_| self.line(&["add_sprites:"]).is_some())
        {
            let lines = [
                "lda #100                ; pixels from the left",
                "sta left",
                "lda #80                 ; pixels from the top",
                "sta top",
                &format!("lda {name}_frames_lo"),
                "sta ptr",
                &format!("lda {name}_frames_hi"),
                "sta ptr+1",
                "jsr add_sprites",
            ];
            block(format!("Below {hide}"), lines.map(String::from).to_vec());
        }
        out
    }
}
