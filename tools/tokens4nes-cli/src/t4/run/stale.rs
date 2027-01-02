//! Whether the game that is about to be played was built from the files that
//! are there now. A test that passes an old build says nothing about the new one.
//!
//! Pictures are compared by what is in them: `art` leaves a stamp in the file
//! the game includes. Everything else goes by the time it was last changed.

use super::super::shelf::hash::sha256_hex;
use super::super::shelf::lines::Line;
use super::super::shelf::paths::Project;
use super::super::shelf::report::{Evidence, Finding, Level};
use super::game::{ArtLine, FILE, Game, advice};
use std::path::Path;
use std::time::{Duration, SystemTime};

/// What a file that goes into a game ends in.
const SOURCES: [&str; 8] = ["s", "asm", "inc", "cfg", "c", "h", "chr", "nam"];
/// Files and folders looked at. A project that has more is not a game's.
const MOST: usize = 5_000;
const DEEP: usize = 8;
const STAMP: &str = "; Stamp ";

/// Stands for a picture and everything its `art` line says about it.
pub fn stamp(picture: &[u8], line: &Line) -> String {
    let mut all = Vec::new();
    for line in std::iter::once(line).chain(&line.children) {
        for word in std::iter::once(line.word()).chain(line.values().iter().map(String::as_str)) {
            all.extend_from_slice(word.as_bytes());
            all.push(0);
        }
        all.push(b'\n');
    }
    all.extend_from_slice(picture);
    sha256_hex(&all)[..16].to_string()
}

/// The line of an include file that holds the stamp.
pub fn stamp_line(stamp: &str) -> String {
    format!("{STAMP}{stamp}, for cargo t4 test to see whether the picture has changed since.\n")
}

fn stamp_in(text: &str) -> Option<&str> {
    let line = text.lines().take(8).find_map(|l| l.strip_prefix(STAMP))?;
    line.split(',').next()
}

/// What `art` makes of one picture, as far as a game can include it.
fn made(art: &ArtLine) -> [String; 4] {
    let inc = format!("{}.inc", art.name);
    [&inc, "tiles.chr", "screen.nam", "palette.pal"]
        .map(|file| format!("build/art/{}/{file}", art.name))
}

/// One finding for every picture that was changed and not converted, and one
/// for files that were changed and not built.
pub fn look(
    project: &Project,
    game: &Game,
    image: &str,
    suffix: &str,
    level: Level,
) -> Vec<Finding> {
    let mut found = Vec::new();
    let base = |title: String, file: &str| Finding {
        rule: "t4.old-build".into(),
        level,
        title,
        file: Some(file.into()),
        evidence: Some(Evidence::Measured("the files".into())),
        why: Some("What is played here is not what you see in your files.".into()),
        ..Finding::default()
    };
    for art in &game.art {
        let (Ok(text), Ok(picture)) = (project.read_text(&made(art)[0]), project.read(&art.file))
        else {
            // Never converted, so the game cannot include it.
            continue;
        };
        if stamp_in(&text).is_some_and(|old| old != stamp(&picture, &art.line)) {
            let mut finding = base(
                format!("{} has changed since it was converted", art.file),
                &art.file,
            );
            finding.found = Some(format!("{} is made from an older one", made(art)[0]));
            finding.fixes = vec![advice(format!(
                "Convert it, then build the game again: cargo t4 art {}{suffix}. Its line in {FILE} counts as part of it.",
                art.name
            ))];
            found.push(finding);
        }
    }
    let changed = |path: &Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let Some(built) = project.path(image).ok().and_then(|path| changed(&path)) else {
        return found;
    };
    let made = game.art.iter().flat_map(made);
    let mut newer: Vec<(SystemTime, String)> = sources(project)
        .into_iter()
        .chain(made)
        .filter_map(|name| Some((changed(&project.path(&name).ok()?)?, name)))
        .filter(|(time, _)| *time > built)
        .collect();
    newer.sort();
    if let Some((time, name)) = newer.last() {
        let more = match newer.len() {
            1 => String::new(),
            n => format!(" and {} more", n - 1),
        };
        let mut finding = base(format!("The game is older than {name}{more}"), name);
        let late = time.duration_since(built).unwrap_or_default();
        finding.found = Some(format!("changed {} after {image} was built", ago(late)));
        finding.fixes = vec![advice(
            "Build the game again with ca65 and ld65, or with what you use for that, then repeat this.",
        )];
        found.push(finding);
    }
    found
}

fn ago(time: Duration) -> String {
    let (number, one) = match time.as_secs() {
        0 => return "less than a second".into(),
        s @ 1..60 => (s, "second"),
        s @ 60..3600 => (s / 60, "minute"),
        s @ 3600..86400 => (s / 3600, "hour"),
        s => (s / 86400, "day"),
    };
    format!("{number} {one}{}", if number == 1 { "" } else { "s" })
}

/// Every file of the project that could be part of the game. Links, hidden
/// folders and what tools made are left out.
pub fn sources(project: &Project) -> Vec<String> {
    let mut out = Vec::new();
    let mut folders = vec![(String::new(), 0)];
    let mut seen = 0;
    while let Some((folder, depth)) = folders.pop() {
        // A name always has a last part, so the top folder is the one of a file.
        let path = match folder.as_str() {
            "" => project
                .path(FILE)
                .ok()
                .and_then(|path| path.parent().map(Path::to_path_buf)),
            folder => project.path(folder).ok(),
        };
        let Some(path) = path else { continue };
        for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
            seen += 1;
            if seen > MOST {
                return out;
            }
            let (Ok(kind), Ok(name)) = (entry.file_type(), entry.file_name().into_string()) else {
                continue;
            };
            let full = if folder.is_empty() {
                name.clone()
            } else {
                format!("{folder}/{name}")
            };
            let skip =
                name.starts_with('.') || (depth == 0 && (name == "build" || name == "target"));
            if skip {
                continue;
            }
            if kind.is_dir() && depth < DEEP {
                folders.push((full, depth + 1));
            } else if kind.is_file()
                && let Some((_, end)) = name.rsplit_once('.')
                && SOURCES.contains(&end)
            {
                out.push(full);
            }
        }
    }
    out.sort();
    out
}
