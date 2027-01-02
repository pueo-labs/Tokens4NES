//! `cargo t4 test`: play every route of the project and compare what it
//! expects. Memory is filled two ways, because a game that counts on zeros
//! works here and fails on a real console.

use super::Verb;
use super::run::game::{self, Stop, advice};
use super::run::session::{self, Outcome, RouteFile, Session, Who, fill_words};
use super::run::{installed, other_fill};
use super::shelf::host::Error;
use super::shelf::json::{Value, object};
use super::shelf::png;
use super::shelf::report::{Exit, Finding, Level, Report};
use super::shelf::route::Fill;
use std::collections::BTreeMap;

pub const VERB: Verb = Verb {
    name: "test",
    about: "Play every route and compare what it expects",
    run: Some(run),
};

const USE: &str = "write: cargo t4 test [--image FILE] [--core NAME] [--project FOLDER]";

fn run(args: &[String]) -> Report {
    try_run(&mut args.to_vec()).unwrap_or_else(|report| *report)
}

fn try_run(args: &mut Vec<String>) -> Result<Report, Stop> {
    let usage = |problem: String| game::stopped("test", Exit::Usage, problem);
    let mut rest = args.clone();
    for name in ["--core", "--image", "--project"] {
        game::option(&mut rest, name, "a value").map_err(usage)?;
    }
    if !rest.is_empty() {
        return Err(usage(USE.into()));
    }
    let (session, core) = session::common("test", args)?;
    let routes = session
        .routes()
        .map_err(|problem| game::stopped("test", Exit::Broke, problem))?;
    let mut report = Report::new("test");
    let mut build = session.old_build(Level::Error);
    report.findings.append(&mut build.findings);
    report.not_checked.append(&mut build.not_checked);
    let old = !report.findings.is_empty();
    if routes.is_empty() {
        report.findings.push(Finding {
            rule: "test.no-routes".into(),
            title: "This project has no routes, so nothing was tested".into(),
            fixes: vec![advice(
                "Write tests/first.route with these three lines: t4 route 1, wait 120, expect late = 0",
            )],
            ..Finding::default()
        });
        return Ok(report);
    }
    let second = match core.as_deref() {
        Some("none") => {
            report
                .not_checked
                .push("a second emulator, as you asked".into());
            None
        }
        Some(name) => Some(name),
        None => {
            let found = installed();
            if found.is_none() {
                report.not_checked.push(
                    "a second emulator. Neither mesen nor nestopia is installed, see cargo t4 doctor"
                        .into(),
                );
            }
            found
        }
    };
    let mut all = All {
        session: &session,
        second,
        report: &mut report,
        rows: Vec::new(),
        passed: 0,
        names: BTreeMap::new(),
        unstored: BTreeMap::new(),
    };
    for file in &routes {
        all.route(file);
    }
    let (rows, passed) = (all.rows, all.passed);
    report.facts.push(("routes".into(), Value::List(rows)));
    let count = routes.len();
    let word = if count == 1 { "route" } else { "routes" };
    report.text.push(format!(
        "\n{passed} of {count} {word} passed{}",
        if old {
            ", but this is an old build, see below"
        } else {
            ""
        }
    ));
    Ok(report)
}

struct All<'a> {
    session: &'a Session,
    second: Option<&'a str>,
    report: &'a mut Report,
    rows: Vec<Value>,
    passed: usize,
    /// Names of result folders, and the route that has each one.
    names: BTreeMap<String, String>,
    /// Pictures of this route that nobody stored, and the play that saw each.
    unstored: BTreeMap<String, String>,
}

impl All<'_> {
    fn route(&mut self, file: &str) {
        let route = match self.session.read_route(file) {
            Ok(mut route) => {
                self.report.findings.append(&mut route.remarks);
                route
            }
            Err(finding) => {
                self.row(file, "broken", "the file cannot be read as a route".into());
                self.report.findings.push(*finding);
                return;
            }
        };
        if let Some(other) = self.names.insert(route.name.clone(), file.into()) {
            self.row(
                file,
                "broken",
                format!("{other} writes its results to the same folder"),
            );
            self.report.findings.push(Finding {
                rule: "test.same-name".into(),
                title: format!("{file} and {other} would share a folder for results"),
                file: Some(file.into()),
                fixes: vec![advice("Give one of them another name.")],
                ..Finding::default()
            });
            return;
        }
        self.unstored.clear();
        let before = self.errors();
        let mut told = Vec::new();
        let mut checks = 0;
        let (mut skipped, mut saw) = (Vec::new(), Vec::new());
        let mut whole = true;
        let first = route.route.memory;
        let mut ways = vec![(Who::Ours, first), (Who::Ours, other_fill(first))];
        ways.extend(self.second.map(|name| (Who::Core(name), first)));
        for (who, fill) in ways {
            match self.session.play(&route, who, fill, None) {
                Ok(outcome) => {
                    checks = checks.max(outcome.played.checks);
                    skipped.extend(outcome.played.skipped.iter().cloned());
                    saw.extend(outcome.played.seen.iter().map(|(name, _)| name.clone()));
                    let short = match who {
                        Who::Ours => format!("ours with {}", fill_words(fill)),
                        Who::Core(name) => name.to_string(),
                    };
                    let word = if outcome.passed() {
                        "passed"
                    } else if outcome.played.findings.is_empty() {
                        // It stopped at something this emulator cannot tell.
                        "could not follow"
                    } else {
                        "FAILED"
                    };
                    if word == "could not follow" {
                        whole = false;
                        let problem =
                            format!("{file}: {short} cannot tell what the route waits for");
                        self.report.stop(Exit::Missing, problem);
                    }
                    told.push(format!("{short} {word}"));
                    self.take(&route, who, fill, outcome);
                }
                Err(Error::Missing(problem)) => {
                    whole = false;
                    let problem = format!("{file} was not played: {problem}");
                    told.push("not played".into());
                    // The second way of our own emulator would say it again.
                    if who != Who::Ours || fill == first {
                        self.report.stop(Exit::Missing, problem);
                    }
                }
                Err(Error::Failed(problem)) => {
                    whole = false;
                    told.push("could not start".into());
                    let exit = match who {
                        Who::Ours => Exit::Broke,
                        Who::Core(_) => Exit::Missing,
                    };
                    self.report.stop(exit, format!("{file}: {problem}"));
                }
            }
        }
        if let Some(problem) = Session::nobody_saw(&skipped, &saw) {
            whole = false;
            self.report
                .stop(Exit::Missing, format!("{file}: {problem}"));
        }
        for (line, name) in &route.missing {
            // A play that failed earlier never came to this picture.
            let Some(way) = self.unstored.get(name) else {
                continue;
            };
            let seen = format!("build/test/{}{way}/{name}.png", route.name);
            let finding = self.session.missing_picture(&route, *line, name, &seen);
            self.report.findings.push(finding);
        }
        let good = self.errors() == before && whole;
        self.passed += usize::from(good);
        if good && checks == 0 {
            self.report.findings.push(Finding {
                rule: "test.no-checks".into(),
                level: Level::Warning,
                title: "This route expects nothing, so it can hardly fail".into(),
                file: Some(file.into()),
                fixes: vec![advice("Add a line such as: expect late = 0")],
                ..Finding::default()
            });
        }
        let word = if good { "passed" } else { "FAILED" };
        let count = if checks == 1 { "check" } else { "checks" };
        self.row(file, word, format!("{checks} {count}: {}", told.join(", ")));
    }

    fn errors(&self) -> usize {
        let errors = self
            .report
            .findings
            .iter()
            .filter(|f| f.level == Level::Error);
        errors.count()
    }

    fn row(&mut self, file: &str, word: &str, more: String) {
        self.report
            .text
            .push(format!("{word:<7} {file}\n        {more}"));
        self.rows.push(object([
            ("route", file.into()),
            ("result", word.to_lowercase().into()),
            ("detail", more.into()),
        ]));
    }

    /// Findings of one play, once each, and the pictures that show them.
    fn take(&mut self, route: &RouteFile, who: Who, fill: Fill, outcome: Outcome) {
        let mut pictures: Vec<&(String, png::Image)> = outcome.played.evidence.iter().collect();
        let way = match who {
            Who::Ours if fill == route.route.memory => String::new(),
            Who::Ours => "-noise".into(),
            Who::Core(name) => format!("-{name}"),
        };
        for picture in &outcome.played.seen {
            let wanted = route.missing.iter().any(|(_, name)| *name == picture.0);
            if wanted && !self.unstored.contains_key(&picture.0) {
                self.unstored.insert(picture.0.clone(), way.clone());
                pictures.push(picture);
            }
        }
        let files: Result<Vec<(String, Vec<u8>)>, String> = pictures
            .into_iter()
            .map(|(name, image)| {
                let file = format!("build/test/{}{way}/{name}.png", route.name);
                Ok((file, png::write(image)?))
            })
            .collect();
        let project = &self.session.home.project;
        let folder = files
            .as_ref()
            .ok()
            .and_then(|f| f.first())
            .map(|(name, _)| {
                name.rsplit_once('/')
                    .map_or("", |(folder, _)| folder)
                    .to_string()
            });
        let written = files.and_then(|files| {
            let whole: Vec<(&str, &[u8])> = files
                .iter()
                .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
                .collect();
            project.write_all(&whole)
        });
        if let Err(problem) = written {
            self.report.stop(Exit::Broke, problem);
        }
        for mut finding in outcome.played.findings.into_iter().chain(outcome.warnings) {
            // The same fault in a second play is the same news.
            let known = self.report.findings.iter().any(|f| {
                (&f.rule, &f.file, f.line, &f.title)
                    == (&finding.rule, &finding.file, finding.line, &finding.title)
            });
            if known {
                continue;
            }
            if who == Who::Ours && fill != route.route.memory {
                let why = finding.why.take().unwrap_or_default();
                finding.why = Some(format!(
                    "This only happens when memory holds {} at power on, as on a real console. {why}",
                    fill_words(fill)
                ));
                finding.fixes.insert(
                    0,
                    advice("Set every byte the game uses before it reads it."),
                );
                finding.again = finding.again.map(|again| {
                    format!(
                        "{again}, with this line first in the route: boot memory {}",
                        boot(fill)
                    )
                });
            }
            if let (Level::Error, Some(folder)) = (finding.level, &folder) {
                let why = finding.why.take().unwrap_or_default();
                finding.why = Some(format!("{why} Pictures are in {folder}").trim().into());
            }
            self.report.findings.push(finding);
        }
        for text in outcome.not_checked {
            if !self.report.not_checked.contains(&text) {
                self.report.not_checked.push(text);
            }
        }
        for skipped in &outcome.played.skipped {
            let text = format!("{skipped}, which {} cannot tell", outcome.who);
            if !self.report.not_checked.contains(&text) {
                self.report.not_checked.push(text);
            }
        }
    }
}

fn boot(fill: Fill) -> String {
    match fill {
        Fill::Zeros => "zeros".into(),
        Fill::Ones => "ones".into(),
        Fill::Random(seed) => format!("random {seed}"),
    }
}
