//! `cargo t4 run`: play a route in this kit's own emulator and in another one,
//! say what happened, and keep the pictures, the sound and the state.

mod core;
pub mod game;
mod names;
mod nes;
pub mod play;
pub mod session;
pub mod stale;
#[cfg(test)]
mod tests;

use super::Verb;
use super::shelf::host::Error;
use super::shelf::json::Value;
use super::shelf::png;
use super::shelf::report::{Exit, Finding, Level, Report};
use super::shelf::route::Fill;
use super::shelf::wav;
use game::Stop;
use session::{Outcome, RouteFile, Session, Who, fill_words, heard};

pub use self::core::installed;

pub const VERB: Verb = Verb {
    name: "run",
    about: "Play one route and keep its pictures, sound and state",
    run: Some(run),
};

const USE: &str = "write: cargo t4 run [ROUTE] [--until FRAME] [--accept] [--image FILE] [--core NAME] [--project FOLDER]. It plays one route, the first of the project if you name none. cargo t4 test plays them all";
/// Lines of the story on the screen. The rest is in the JSON answer.
const STORY: usize = 60;

fn run(args: &[String]) -> Report {
    let mut args = args.to_vec();
    try_run(&mut args).unwrap_or_else(|report| *report)
}

fn try_run(args: &mut Vec<String>) -> Result<Report, Stop> {
    let usage = |problem: String| game::stopped("run", Exit::Usage, problem);
    let accept = game::flag(args, "--accept");
    let route = game::option(args, "--route", "a file").map_err(usage)?;
    let until = game::option(args, "--until", "a frame").map_err(usage)?;
    let until = match until.map(|text| text.parse::<u32>().map_err(|_| text)) {
        None => None,
        Some(Ok(frame)) => Some(u64::from(frame)),
        Some(Err(text)) => {
            return Err(usage(format!("--until needs a frame number, not {text:?}")));
        }
    };
    if accept && until.is_some() {
        return Err(usage(
            "--accept stores pictures of a route that is right to its end, so leave out --until"
                .into(),
        ));
    }
    // Whatever looks like a word of ours and is not one is a mistake, before
    // any file is looked at.
    let mut rest = args.clone();
    for name in ["--core", "--image", "--project"] {
        game::option(&mut rest, name, "a value").map_err(usage)?;
    }
    if rest.iter().any(|word| word.starts_with('-')) || rest.len() > usize::from(route.is_none()) {
        return Err(usage(USE.into()));
    }
    let (session, core) = session::common("run", args)?;
    let named = route.or_else(|| args.first().cloned());

    let mut report = Report::new("run");
    let mut others = 0;
    let file = match named {
        Some(file) => Some(file),
        None => {
            let routes = session
                .routes()
                .map_err(|p| game::stopped("run", Exit::Broke, p))?;
            others = routes.len().saturating_sub(1);
            routes.first().cloned()
        }
    };
    let mut route = match &file {
        None => Session::no_route(until),
        Some(file) => session
            .read_route(file)
            .map_err(|finding| game::one_finding("run", *finding))?,
    };
    match &route.file {
        Some(file) if others == 0 => report.text.push(format!("Playing {file}")),
        Some(file) => report.text.push(format!(
            "Playing {file}, the first of {} routes. cargo t4 test plays them all.",
            others + 1
        )),
        None => report.text.push(
            "This project has no routes yet, so this only switches the game on and watches.".into(),
        ),
    }

    let level = if accept { Level::Error } else { Level::Warning };
    let mut build = session.old_build(level);
    report.findings.append(&mut build.findings);
    report.not_checked.append(&mut build.not_checked);
    report.findings.append(&mut route.remarks);
    if accept {
        // The stored ones are about to be replaced, so nothing is held to them.
        route.pictures.clear();
    }
    let keep = Keep {
        session: &session,
        route: &route,
        until,
        accept,
    };
    keep.everything(&mut report, core.as_deref());
    Ok(report)
}

struct Keep<'a> {
    session: &'a Session,
    route: &'a RouteFile,
    until: Option<u64>,
    accept: bool,
}

impl Keep<'_> {
    fn everything(&self, report: &mut Report, core: Option<&str>) {
        let mut plays = Vec::new();
        let fill = self.route.route.memory;
        let ours = match self.session.play(self.route, Who::Ours, fill, self.until) {
            Ok(outcome) => {
                let files = self.keep(report, &outcome, "");
                self.tell(report, &outcome, true);
                plays.push(outcome.json(&files));
                Some(outcome)
            }
            Err(Error::Missing(problem)) => {
                report
                    .text
                    .push(format!("\nIn our emulator: not played, {problem}."));
                None
            }
            Err(Error::Failed(problem)) => {
                report.stop(Exit::Broke, problem);
                return;
            }
        };
        let second = self.second(report, core, ours.as_ref());
        if let Some((json, _)) = &second {
            plays.push(json.clone());
        }
        report.facts.push(("plays".into(), Value::List(plays)));
        if ours.is_none() && second.is_none() {
            let problem = self.session.unplayable.as_deref().unwrap_or_default();
            report.stop(
                Exit::Missing,
                format!("nothing here can play this image: {problem}. Install the libretro core of mesen or nestopia"),
            );
        }
        let second = second.map(|(_, outcome)| outcome);
        let all: Vec<&Outcome> = ours.iter().chain(&second).collect();
        let skipped: Vec<String> = all
            .iter()
            .flat_map(|one| one.played.skipped.iter().cloned())
            .collect();
        let seen: Vec<String> = all
            .iter()
            .flat_map(|one| one.played.seen.iter().map(|(name, _)| name.clone()))
            .collect();
        if let Some(problem) = Session::nobody_saw(&skipped, &seen) {
            report.stop(Exit::Missing, problem);
        }
        // Pictures come from whoever can draw them.
        let whole = all.iter().all(|one| one.played.finished);
        let ours = ours.filter(|ours| ours.shows_all);
        let below = if ours.is_some() {
            String::new()
        } else {
            format!("/{}", core.or(installed()).unwrap_or_default())
        };
        let (first, other) = match ours {
            Some(ours) => (Some(ours), second),
            None => (second, None),
        };
        let Some(first) = first else { return };
        if self.accept {
            self.store(report, &first, other.as_ref(), whole);
        } else {
            self.not_stored(report, &first, &below);
        }
    }

    /// The same route in another emulator, when there is one.
    fn second(
        &self,
        report: &mut Report,
        core: Option<&str>,
        ours: Option<&Outcome>,
    ) -> Option<(Value, Outcome)> {
        let name = match core {
            Some("none") => {
                report
                    .not_checked
                    .push("a second emulator, as you asked".into());
                return None;
            }
            Some(name) => name,
            None => match installed() {
                Some(name) => name,
                None => {
                    report.not_checked.push(
                        "a second emulator. Neither mesen nor nestopia is installed, see cargo t4 doctor".into(),
                    );
                    return None;
                }
            },
        };
        let fill = self.route.route.memory;
        match self
            .session
            .play(self.route, Who::Core(name), fill, self.until)
        {
            Ok(outcome) => {
                let files = self.keep(report, &outcome, &format!("{name}/"));
                self.tell(report, &outcome, ours.is_none());
                if let Some(ours) = ours {
                    self.compare(report, ours, &outcome, name);
                }
                Some((outcome.json(&files), outcome))
            }
            Err(Error::Missing(problem)) => {
                report.stop(Exit::Missing, problem);
                None
            }
            Err(Error::Failed(problem)) => {
                report
                    .text
                    .push(format!("\nIn {name}: not played, {problem}"));
                report.stop(
                    Exit::Missing,
                    format!("{name} could not play this: {problem}"),
                );
                None
            }
        }
    }

    /// Put what happened into words.
    fn tell(&self, report: &mut Report, outcome: &Outcome, whole_story: bool) {
        let memory = fill_words(outcome.fill);
        report.text.push(format!(
            "\nIn {}: {}, {}",
            outcome.who,
            outcome.length(),
            outcome.checks()
        ));
        if whole_story {
            report.text.push(format!(
                "  {:>8}  frame 0      power on, memory holds {memory}",
                "0.0 s"
            ));
            let story = outcome.story();
            let more = story.len().saturating_sub(STORY);
            report.text.extend(story.into_iter().take(STORY));
            if more > 0 {
                report
                    .text
                    .push(format!("  and {more} more lines, see --json"));
            }
            if !outcome.values.is_empty() {
                let values: Vec<String> = outcome
                    .values
                    .iter()
                    .map(|(name, value)| format!("{name} {value}"))
                    .collect();
                report
                    .text
                    .push(format!("  At the end: {}", values.join(", ")));
            }
        }
        if let Some(sound) = &outcome.sound {
            report.text.push(match heard(sound) {
                Some((first, last)) => format!("  Sound from {first:.1} s to {last:.1} s"),
                None => "  No sound at all".into(),
            });
        }
        let found = outcome.played.findings.iter().chain(&outcome.warnings);
        for finding in found {
            // What both emulators see is one fault, not two.
            let same = |f: &&Finding| {
                (&f.rule, &f.title, f.line) == (&finding.rule, &finding.title, finding.line)
            };
            if !report.findings.iter().any(|f| same(&f)) {
                report.findings.push(finding.clone());
            }
        }
        report
            .not_checked
            .extend(outcome.not_checked.iter().cloned());
        for skipped in &outcome.played.skipped {
            report
                .not_checked
                .push(format!("{skipped}, which {} cannot tell", outcome.who));
        }
    }

    /// Two emulators that show different things are worth a remark, even when
    /// no check failed.
    fn compare(&self, report: &mut Report, ours: &Outcome, other: &Outcome, name: &str) {
        if !ours.shows_all {
            report.text.push(format!(
                "  Trust its pictures, in build/run/{}/{name}/. Ours leave something out, see the end.",
                self.route.name
            ));
            return;
        }
        let mut same = 0;
        let mut different = Vec::new();
        for (name, picture) in &ours.played.shots {
            let Some((_, theirs)) = other.played.shots.iter().find(|(n, _)| n == name) else {
                continue;
            };
            match play::difference(picture, theirs, false).pixels {
                0 => same += 1,
                pixels => different.push(format!("{name} ({pixels} pixels)")),
            }
        }
        if same > 0 {
            report
                .text
                .push(format!("  {same} of its pictures show the same as ours"));
        }
        if !different.is_empty() {
            report.text.push(format!(
                "  Different from ours: {}. Look at both. One frame of movement is no fault.",
                different.join(", ")
            ));
        }
    }

    /// Write everything one play left behind, whole or not at all.
    fn keep(&self, report: &mut Report, outcome: &Outcome, below: &str) -> Vec<String> {
        let folder = format!("build/run/{}/{below}", self.route.name);
        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        let mut problem = None;
        let played = &outcome.played;
        let last = played.last.iter().map(|image| ("last".to_string(), image));
        let named = played
            .shots
            .iter()
            .chain(&played.seen)
            .chain(&played.evidence);
        for (name, image) in named.map(|(name, image)| (name.clone(), image)).chain(last) {
            let file = format!("{folder}{name}.png");
            if files.iter().any(|(known, _)| *known == file) {
                continue;
            }
            match png::write(image) {
                Ok(bytes) => files.push((file, bytes)),
                Err(text) => problem = Some(text),
            }
        }
        if let Some(sound) = outcome.sound.as_ref().filter(|s| !s.samples.is_empty()) {
            match wav::write(sound) {
                Ok(bytes) => files.push((format!("{folder}sound.wav"), bytes)),
                Err(text) => problem = Some(text),
            }
        }
        if let Some(state) = &outcome.state {
            files.push((format!("{folder}end.state"), state.clone()));
        }
        if let Some(battery) = &outcome.battery {
            files.push((format!("{folder}battery.sav"), battery.clone()));
        }
        let project = &self.session.home.project;
        let whole: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
            .collect();
        let written = problem
            .map_or(Ok(()), Err)
            .and_then(|()| project.write_all(&whole));
        if let Err(problem) = written {
            report.stop(Exit::Broke, problem);
            return Vec::new();
        }
        let names: Vec<String> = files.into_iter().map(|(name, _)| name).collect();
        self.sweep(&folder, &names);
        if below.is_empty() {
            report.text.push(format!("Kept in {folder}"));
        }
        names
    }

    /// Take away pictures of an older play, so that the folder never mixes two.
    fn sweep(&self, folder: &str, kept: &[String]) {
        let project = &self.session.home.project;
        let Ok(path) = project.path(folder.trim_end_matches('/')) else {
            return;
        };
        for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
            let plain = entry.file_type().is_ok_and(|kind| kind.is_file());
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let ours = name.ends_with(".png") || name.ends_with(".wav") || name.ends_with(".sav");
            if plain && ours && !kept.contains(&format!("{folder}{name}")) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    /// Say which pictures the route expects and nobody stored.
    fn not_stored(&self, report: &mut Report, outcome: &Outcome, below: &str) {
        let folder = format!("build/run/{}{below}", self.route.name);
        for (line, name) in &self.route.missing {
            if outcome.played.seen.iter().any(|(seen, _)| seen == name) {
                let seen = format!("{folder}/{name}.png");
                let finding = self.session.missing_picture(self.route, *line, name, &seen);
                report.findings.push(finding);
            }
        }
    }

    /// Store the pictures the route expects. They become what is right from now
    /// on, so first everything else has to be.
    fn store(&self, report: &mut Report, outcome: &Outcome, other: Option<&Outcome>, whole: bool) {
        let seen = &outcome.played.seen;
        if seen.is_empty() {
            report.text.push(
                "Nothing to store. Write this in the route first: expect picture NAME".into(),
            );
            return;
        }
        for (name, image) in seen {
            let theirs = other.into_iter().flat_map(|other| &other.played.seen);
            let Some((_, theirs)) = theirs.into_iter().find(|(own, _)| own == name) else {
                continue;
            };
            let difference = play::difference(image, theirs, false);
            if difference.pixels > 0 {
                report.findings.push(Finding {
                    rule: "route.picture".into(),
                    title: format!("The two emulators show different pictures for {name}"),
                    file: self.route.file.clone(),
                    found: Some(difference.words),
                    area: difference.area,
                    fixes: vec![game::advice(
                        "Look at both. If only something that moves is one frame apart, take the picture where nothing moves.",
                    )],
                    ..Finding::default()
                });
            }
        }
        if report.exit() != Exit::Passed || !whole {
            report.text.push(
                "\nNothing was stored, because something else is wrong. Mend that first, then use --accept again."
                    .into(),
            );
            return;
        }
        let pictures: Result<Vec<(String, Vec<u8>)>, String> = seen
            .iter()
            .map(|(name, image)| Ok((Session::stored_name(name), png::write(image)?)))
            .collect();
        let stored = pictures.and_then(|files| {
            let whole: Vec<(&str, &[u8])> = files
                .iter()
                .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
                .collect();
            self.session.home.project.write_all(&whole)?;
            Ok(files.into_iter().map(|(name, _)| name).collect::<Vec<_>>())
        });
        match stored {
            Ok(names) => report.text.push(format!(
                "\nStored {}. Everything else in this route is right, so it passes now.",
                names.join(", ")
            )),
            Err(problem) => report.stop(Exit::Broke, problem),
        }
    }
}

/// Memory for the second way of playing a route: whatever it did not ask for.
pub fn other_fill(fill: Fill) -> Fill {
    match fill {
        Fill::Zeros => Fill::Random(4),
        _ => Fill::Zeros,
    }
}
