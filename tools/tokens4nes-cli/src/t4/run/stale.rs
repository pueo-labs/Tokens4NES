//! Whether the game that is about to be played was built from the files that
//! are there now. A test that passes an old build says nothing about the new one.
//!
//! Pictures are compared by what is in them: `art` leaves a stamp in the file
//! the game includes. Every other file counts by the time it was last changed
//! when a build is first seen. Then its contents are noted in [`SEEN`], and from
//! there on only they count, whatever the date says.
//!
//! What goes into a game is what its sources name, and every other file that
//! is not known to be harmless. What could not be looked at is said.

use super::super::shelf::hash::sha256_hex;
use super::super::shelf::lines::Line;
use super::super::shelf::paths::Project;
use super::super::shelf::report::{Evidence, Finding, Level};
use super::game::{ArtLine, FILE, Game, advice};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::Metadata;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Files that say which other files they are made of.
const TEXT: [&str; 9] = ["s", "asm", "s65", "a65", "inc", "mac", "c", "h", "cfg"];
/// What never goes into a game unless a source names it: words, pictures as
/// they are drawn, routes, and what assemblers and emulators leave behind.
const HARMLESS: [&str; 46] = [
    "md", "txt", "rst", "pdf", "html", "t4", "route", "png", "px", "jpg", "jpeg", "gif", "bmp",
    "webp", "svg", "ase", "aseprite", "psd", "xcf", "kra", "wav", "mp3", "ogg", "flac", "mp4",
    "nes", "o", "obj", "a", "lib", "dbg", "map", "lst", "labels", "lbl", "sym", "nl", "mlb", "cdl",
    "sav", "srm", "state", "bak", "orig", "tmp", "log",
];
/// Files without an ending that are harmless.
const WORDS: [&str; 6] = [
    "LICENSE",
    "LICENCE",
    "COPYING",
    "README",
    "NOTICE",
    "CHANGELOG",
];
/// Files and folders looked at. A project that has more is not a game's.
const MOST: usize = 5_000;
const DEEP: usize = 8;
/// Bytes whose contents are compared. Files beyond that count by their date.
const BYTES: u64 = 64 << 20;
const STAMP: &str = "; Stamp ";
/// What the last build was made from, as far as we saw.
const SEEN: &str = "build/t4-inputs.txt";
const SEEN_HEAD: &str = "t4 inputs 1, written by cargo t4 to see whether a file has changed";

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

/// What was found, and what nobody looked at.
#[derive(Default)]
pub struct Verdict {
    pub findings: Vec<Finding>,
    pub not_checked: Vec<String>,
}

/// One finding for every picture that was changed and not converted, and one
/// for files that were changed and not built.
pub fn look(project: &Project, game: &Game, image: &str, suffix: &str, level: Level) -> Verdict {
    let mut inputs = Inputs::gather(project, game, image);
    let mut out = Verdict::default();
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
        let inc = &made(art)[0];
        let used = inputs.names_folder(&format!("build/art/{}/", art.name));
        let text = project.read_text(inc).ok();
        let (title, found) = match (&text, project.read(&art.file)) {
            (None, _) if used => (
                format!("{} has not been converted", art.file),
                format!("there is no {inc}, and the program includes it"),
            ),
            (None, _) => {
                let why = "It was never converted, and the program does not include it";
                inputs.skip(&art.file, why);
                continue;
            }
            (_, Err(problem)) => {
                inputs.skip(&art.file, &problem);
                continue;
            }
            (Some(text), Ok(picture)) => match stamp_in(text) {
                Some(old) if old == stamp(&picture, &art.line) => continue,
                Some(_) => (
                    format!("{} has changed since it was converted", art.file),
                    format!("{inc} is made from an older one"),
                ),
                None => (
                    format!("{} may have changed since it was converted", art.file),
                    format!("{inc} has no stamp that says what it was made from"),
                ),
            },
        };
        let mut finding = base(title, &art.file);
        finding.found = Some(found);
        finding.fixes = vec![advice(format!(
            "Convert it, then build the game again: cargo t4 art {}{suffix}. Its line in {FILE} counts as part of it.",
            art.name
        ))];
        out.findings.push(finding);
    }
    let built = project.path(image).ok().and_then(|path| date(&path));
    if let Some(built) = built {
        let again = advice(
            "Build the game again with ca65 and ld65, or with what you use for that, then repeat this.",
        );
        let changed = inputs.changed(project, game, image, built, out.findings.is_empty());
        if let Some((name, found, count)) = changed {
            let what = match count {
                1 => format!("{name} as it is"),
                n => format!("{name} and {} more as they are", n - 1),
            };
            let mut finding = base(format!("This game was not built from {what} now"), &name);
            finding.found = Some(found);
            finding.fixes = vec![again];
            out.findings.push(finding);
        }
    }
    out.not_checked = inputs.not_checked();
    out
}

fn date(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// The files a game is made from, and those nobody could look at.
#[derive(Default)]
struct Inputs {
    files: BTreeSet<String>,
    /// Every name a source mentions, as a path from the top of the project.
    named: BTreeSet<String>,
    /// What was not looked at, and why.
    skipped: BTreeMap<String, String>,
    remarks: Vec<String>,
}

impl Inputs {
    fn gather(project: &Project, game: &Game, image: &str) -> Self {
        let mut out = Self::default();
        let all = walk(project, &mut out.skipped);
        let other = |name: &&String| {
            **name != game.image && **name != image && Some(*name) != game.labels.as_ref()
        };
        out.files.extend(
            all.iter()
                .filter(other)
                .filter(|name| counts(name))
                .cloned(),
        );
        let art = game.art.iter().flat_map(made);
        out.files.extend(art.filter(|name| is_file(project, name)));
        let text = |name: &String| ending(name).is_some_and(|end| TEXT.contains(&end.as_str()));
        let mut waiting: Vec<String> = out.files.iter().filter(|n| text(n)).cloned().collect();
        let mut read: BTreeSet<String> = waiting.iter().cloned().collect();
        while let Some(file) = waiting.pop() {
            let source = match project.read(&file) {
                Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                Err(problem) => {
                    out.skip(&file, &problem);
                    continue;
                }
            };
            for (number, line) in source.lines().enumerate() {
                let mention = mention(line);
                if mention.unclear {
                    let at = format!("{file}:{}", number + 1);
                    out.skip(
                        &format!("what {at} includes"),
                        "The name is not written out there",
                    );
                }
                for (i, name) in mention.names.iter().enumerate() {
                    let found = resolve(project, &all, &file, name);
                    if found.is_empty() && mention.include && i == 0 {
                        let why = format!("{file} includes it, and it is not in this project");
                        out.skip(name, &why);
                        out.named.extend(join("", name));
                    }
                    for name in found {
                        out.named.insert(name.clone());
                        if name == image
                            || name == game.image
                            || !(mention.include || counts(&name))
                        {
                            continue;
                        }
                        out.files.insert(name.clone());
                        if (text(&name) || mention.text) && read.insert(name.clone()) {
                            waiting.push(name);
                        }
                    }
                }
            }
        }
        let known = |folder: &str| game.art.iter().any(|art| art.name == folder);
        let folders: BTreeSet<String> = out
            .named
            .iter()
            .filter_map(|name| name.strip_prefix("build/art/")?.split_once('/'))
            .map(|(folder, _)| folder.to_string())
            .filter(|folder| !known(folder))
            .collect();
        for folder in folders {
            let why = format!("{FILE} has no art line for it");
            out.skip(&format!("the picture of build/art/{folder}"), &why);
        }
        out
    }

    fn skip(&mut self, name: &str, why: &str) {
        self.skipped
            .entry(name.into())
            .or_insert_with(|| why.into());
    }

    fn names_folder(&self, folder: &str) -> bool {
        self.named.iter().any(|name| name.starts_with(folder))
    }

    /// The first file that is not what the game was built from, what is known
    /// about that, and how many there are. If there is none, and `fine` says
    /// that the pictures are right too, remember what all of them hold.
    fn changed(
        &mut self,
        project: &Project,
        game: &Game,
        image: &str,
        built: SystemTime,
        fine: bool,
    ) -> Option<(String, String, usize)> {
        let mut left = BYTES;
        let mut now: BTreeMap<String, (SystemTime, String)> = BTreeMap::new();
        for name in &self.files {
            let (Ok(path), None) = (project.path(name), self.skipped.get(name)) else {
                continue;
            };
            let Some((size, time)) = std::fs::metadata(&path)
                .ok()
                .and_then(|m: Metadata| Some((m.len(), m.modified().ok()?)))
            else {
                self.skipped
                    .insert(name.clone(), "It cannot be opened".into());
                continue;
            };
            let holds = match left.checked_sub(size) {
                Some(rest) => {
                    left = rest;
                    project.read(name).map(|bytes| sha256_hex(&bytes))
                }
                None => Ok(String::new()),
            };
            match holds {
                Ok(holds) => {
                    if holds.is_empty() {
                        self.remarks.push(format!(
                            "what {name} holds, because the files of this project are very large. Its date was looked at"
                        ));
                    }
                    now.insert(name.clone(), (time, holds));
                }
                Err(problem) => {
                    self.skipped.insert(name.clone(), problem);
                }
            }
        }
        // Another image, asked for by name, has nothing to do with the notes.
        let own = image == game.image;
        let mark = project.read(image).map(|bytes| sha256_hex(&bytes));
        let since = built.duration_since(UNIX_EPOCH).unwrap_or_default();
        let mark = format!("{} {}", mark.unwrap_or_default(), since.as_nanos());
        let seen = own
            .then(|| project.read_text(SEEN).ok())
            .flatten()
            .and_then(|text| read_seen(&text));
        let newer = |name: &String, time: SystemTime| {
            let late = time.duration_since(built).unwrap_or_default();
            (
                name.clone(),
                format!("changed {} after {image} was built", ago(late)),
            )
        };
        if let Some((old_mark, old)) = &seen
            && *old_mark == mark
        {
            let mut found: Vec<(String, String)> = Vec::new();
            for (name, (time, holds)) in &now {
                match old.get(name) {
                    Some(was) if was == holds && !holds.is_empty() => {}
                    _ if *time > built => found.push(newer(name, *time)),
                    Some(was) if was == holds => {}
                    Some(_) => found.push((
                        name.clone(),
                        format!("it holds something else than when {image} was built"),
                    )),
                    None => found.push((
                        name.clone(),
                        format!("it was not there when {image} was built"),
                    )),
                }
            }
            let gone = old
                .keys()
                .filter(|name| !now.contains_key(*name) && !self.skipped.contains_key(*name));
            found.extend(gone.map(|name| {
                (
                    name.clone(),
                    format!("it was there when {image} was built, and is gone"),
                )
            }));
            let count = found.len();
            return found
                .into_iter()
                .next()
                .map(|(name, what)| (name, what, count));
        }
        let mut late: Vec<(&SystemTime, &String)> = now
            .iter()
            .filter(|(_, (time, _))| *time > built)
            .map(|(name, (time, _))| (time, name))
            .collect();
        late.sort();
        if let Some((time, name)) = late.last() {
            let (name, found) = newer(name, **time);
            return Some((name, found, late.len()));
        }
        // This build is new to us, so an old date is all there is to go by.
        match &seen {
            None => self.remarks.push(format!(
                "whether a file with an older date was put in after {image} was built. Only dates were looked at{}",
                if own && fine { ", and from now on the contents are" } else { "" }
            )),
            Some((old_mark, old)) => {
                let then = old_mark.split(' ').nth(1).and_then(|n| n.parse::<u128>().ok());
                let swapped = now.iter().filter(|(name, (time, holds))| {
                    let time = time.duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
                    old.get(*name) != Some(holds) && then.is_some_and(|then| time < then)
                });
                for (name, _) in swapped {
                    self.remarks.push(format!(
                        "whether {image} was built before or after {name} was put in, because its date is older"
                    ));
                }
            }
        }
        if own && fine {
            let mut text = format!("{SEEN_HEAD}\nimage {mark}\n");
            for (name, (_, holds)) in &now {
                let holds = if holds.is_empty() { "-" } else { holds };
                text += &format!("{holds} {name}\n");
            }
            if let Err(problem) = project.write(SEEN, text.as_bytes()) {
                self.remarks
                    .push(format!("later changes with an older date. {problem}"));
            }
        }
        None
    }

    fn not_checked(self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (name, why) in self.skipped.iter().take(SHOWN) {
            out.push(format!("whether {name} has changed. {why}"));
        }
        out.extend(self.remarks.iter().take(SHOWN).cloned());
        let more =
            self.skipped.len().saturating_sub(SHOWN) + self.remarks.len().saturating_sub(SHOWN);
        if more > 0 {
            out.push(format!("{more} more files of this project"));
        }
        out
    }
}

/// Files named under "Not checked" before the rest is only counted.
const SHOWN: usize = 6;

/// The image and the contents of every input, as noted before.
fn read_seen(text: &str) -> Option<(String, BTreeMap<String, String>)> {
    let mut lines = text.lines();
    if lines.next() != Some(SEEN_HEAD) {
        return None;
    }
    let mark = lines.next()?.strip_prefix("image ")?.to_string();
    let files = lines.map(|line| {
        let (holds, name) = line.split_once(' ')?;
        let holds = if holds == "-" { "" } else { holds };
        Some((name.to_string(), holds.to_string()))
    });
    Some((mark, files.collect::<Option<_>>()?))
}

/// The files one line of a source mentions.
#[derive(Default)]
struct Mention {
    /// Everything in quotes, without the quotes.
    names: Vec<String>,
    /// The first name is a file that goes in here, and maybe more source.
    include: bool,
    text: bool,
    /// Something goes in here, and this line does not say what.
    unclear: bool,
}

fn mention(line: &str) -> Mention {
    let mut out = Mention::default();
    let (mut code, mut quote, mut name) = (String::new(), None, String::new());
    for c in line.chars() {
        match quote {
            Some(end) if c == end => {
                out.names.push(std::mem::take(&mut name));
                quote = None;
            }
            Some(_) => name.push(c),
            None if c == ';' => break,
            None if c == '"' || c == '\'' => {
                // A mark where the name was.
                code.push_str(" \" ");
                quote = Some(c);
            }
            None => code.push(c.to_ascii_lowercase()),
        }
    }
    let words: Vec<&str> = code
        .split(|c: char| c.is_whitespace() || "(),:".contains(c))
        .filter(|word| !word.is_empty())
        .collect();
    let at = words.iter().position(|word| {
        let word = word.trim_start_matches(['.', '#', '!']);
        matches!(
            word,
            "include" | "incbin" | "incsrc" | "binary" | "bin" | "src"
        )
    });
    let Some(at) = at else { return out };
    let word = words[at];
    let next = words.get(at + 1);
    out.include = next == Some(&"\"") && !words[..at].contains(&"\"");
    out.text = out.include && !word.contains("bin");
    out.unclear =
        matches!(word, ".include" | ".incbin") && !out.include && !words[..at].contains(&"\"");
    out
}

/// A name seen from `folder`, as a path from the top of the project, or
/// nothing if it is outside.
fn join(folder: &str, name: &str) -> Option<String> {
    if name.starts_with('/') || name.contains(':') {
        return None;
    }
    let name = name.replace('\\', "/");
    let mut parts: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    for part in name.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn is_file(project: &Project, name: &str) -> bool {
    project.path(name).is_ok_and(|path| path.is_file())
}

/// The files a source may mean: beside itself, from the top of the project, or
/// else anywhere, because a build can name more folders to search.
fn resolve(project: &Project, all: &[String], from: &str, name: &str) -> Vec<String> {
    if !name.contains('.') || name.len() > 200 {
        return Vec::new();
    }
    let folder = from.rsplit_once('/').map_or("", |(folder, _)| folder);
    let near: BTreeSet<String> = [join(folder, name), join("", name)]
        .into_iter()
        .flatten()
        .filter(|name| is_file(project, name))
        .collect();
    if !near.is_empty() {
        return near.into_iter().collect();
    }
    let Some(name) = join("", name) else {
        return Vec::new();
    };
    let end = format!("/{name}");
    all.iter()
        .filter(|file| file.ends_with(&end))
        .cloned()
        .collect()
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

fn ending(name: &str) -> Option<String> {
    let file = name.rsplit('/').next()?;
    file.rsplit_once('.')
        .map(|(_, end)| end.to_ascii_lowercase())
}

/// Whether a file counts although no source names it.
fn counts(name: &str) -> bool {
    let file = name.rsplit('/').next().unwrap_or(name);
    match ending(name) {
        _ if file.ends_with('~') => false,
        Some(end) => !HARMLESS.contains(&end.as_str()),
        None => !WORDS.contains(&file),
    }
}

/// The names of all files that count, for a look into the program.
pub fn sources(project: &Project) -> Vec<String> {
    let mut all = walk(project, &mut BTreeMap::new());
    all.retain(|name| counts(name));
    all
}

/// Every file of the project but hidden ones and those in `build` and `target`.
/// A link counts as what it leads to, if that is in the project.
fn walk(project: &Project, skipped: &mut BTreeMap<String, String>) -> Vec<String> {
    let mut out = Vec::new();
    let mut folders = vec![(String::new(), 0)];
    let mut known = BTreeSet::new();
    let mut seen = 0;
    while let Some((folder, depth)) = folders.pop() {
        let path = match folder.as_str() {
            "" => Ok(project.root().to_path_buf()),
            folder => project.path(folder),
        };
        let real = path.and_then(|path| path.canonicalize().map_err(|e| e.to_string()));
        let entries = real.and_then(|real| {
            // A link can lead back up to a folder we have seen.
            let new = known.insert(real.clone());
            let entries = std::fs::read_dir(real).map_err(|e| e.to_string())?;
            Ok(entries.take(if new { usize::MAX } else { 0 }))
        });
        let entries = match entries {
            Ok(entries) => entries,
            Err(problem) => {
                skipped.insert(folder, problem);
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(problem) => {
                    skipped.insert(format!("{folder}/"), problem.to_string());
                    continue;
                }
            };
            seen += 1;
            if seen > MOST {
                let why = format!("This project has more than {MOST} files");
                skipped.insert("the rest".into(), why);
                out.sort();
                return out;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let full = match folder.as_str() {
                "" => name.clone(),
                folder => format!("{folder}/{name}"),
            };
            if name.starts_with('.') || (depth == 0 && (name == "build" || name == "target")) {
                continue;
            }
            // This follows links, and refuses those that lead out.
            let kind = project
                .path(&full)
                .and_then(|path| std::fs::metadata(path).map_err(|e| e.to_string()));
            match kind {
                Ok(kind) if kind.is_dir() && depth < DEEP => folders.push((full, depth + 1)),
                Ok(kind) if kind.is_dir() => {
                    let why = format!("It is more than {DEEP} folders down");
                    skipped.insert(full, why);
                }
                Ok(kind) if kind.is_file() => out.push(full),
                Ok(_) => {
                    skipped.insert(full, "It is not a file".into());
                }
                Err(problem) if counts(&full) => {
                    skipped.insert(full, problem);
                }
                Err(_) => {}
            }
        }
    }
    out.sort();
    out
}
