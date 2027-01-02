//! `cargo t4 doctor`: what is installed, what it is for, and whether the files
//! this kit shares with the other kits are as they should be.

use super::Verb;
use super::shelf::host;
use super::shelf::json::{Value, object};
use super::shelf::paths::Project;
use super::shelf::report::{Exit, Finding, Fix, Level, Report};
use super::shelf::sources::{self, State, Status, Stop};
use std::path::{Path, PathBuf};

pub const VERB: Verb = Verb {
    name: "doctor",
    about: "See what is installed and what it is for",
    run: Some(run),
};

const USE: &str = "write: cargo t4 doctor, or cargo t4 doctor --shelf OTHER_KIT [--take]";

struct Tool {
    name: &'static str,
    needed: bool,
    purpose: &'static str,
}

const TOOLS: [Tool; 4] = [
    Tool {
        name: "ca65",
        needed: true,
        purpose: "turns assembly into machine code",
    },
    Tool {
        name: "ld65",
        needed: true,
        purpose: "puts a cartridge image together",
    },
    Tool {
        name: "sim65",
        needed: false,
        purpose: "tests this kit's own routines, not your game",
    },
    Tool {
        name: "git",
        needed: false,
        purpose: "compares shared files with another kit",
    },
];

/// Emulator cores that play this machine's cartridges.
const CORES: [&str; 2] = ["mesen", "nestopia"];

fn run(args: &[String]) -> Report {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let kit = match Project::open(&kit_folder()) {
        Ok(kit) => kit,
        Err(problem) => return Report::stopped("doctor", Exit::Fault, problem),
    };
    match words[..] {
        [] => examine(&kit),
        ["--shelf", other] if !other.starts_with('-') => shelf(&kit, Path::new(other), false),
        ["--shelf", other, "--take"] | ["--take", "--shelf", other] => {
            shelf(&kit, Path::new(other), true)
        }
        _ => Report::stopped("doctor", Exit::Usage, USE),
    }
}

/// The checkout this program belongs to. Cargo names its crate when it starts
/// the program. Started any other way, the crate it was built from is used.
fn kit_folder() -> PathBuf {
    let here = std::env::var_os("CARGO_MANIFEST_DIR");
    here.map_or_else(|| env!("CARGO_MANIFEST_DIR").into(), PathBuf::from)
        .join("../..")
}

fn examine(kit: &Project) -> Report {
    let mut report = Report::new("doctor");
    report.text.push("Tools".into());
    let mut tools = Vec::new();
    let mut missing = Vec::new();
    for tool in TOOLS {
        let version = crate::tool_version(tool.name);
        let shown = version.as_deref().unwrap_or("not installed");
        let Tool {
            name,
            needed,
            purpose,
        } = tool;
        report
            .text
            .push(format!("  {name:<9} {shown}\n            {purpose}"));
        if needed && version.is_none() {
            missing.push(name);
        }
        tools.push(object([
            ("name", name.into()),
            ("version", version.into()),
            ("needed", needed.into()),
            ("purpose", purpose.into()),
        ]));
    }
    report.facts.push(("tools".into(), tools.into()));

    report
        .text
        .push("\nOther emulators, for a second opinion. You can build without them.".into());
    let mut cores = Vec::new();
    for name in CORES {
        let path = host::find_core(name).map(|path| path.display().to_string());
        let shown = path.as_deref().unwrap_or("not installed");
        report.text.push(format!("  {name:<9} {shown}"));
        cores.push(object([("name", name.into()), ("path", path.into())]));
    }
    report.facts.push(("emulators".into(), cores.into()));

    match sources::check(kit) {
        Ok(findings) => {
            let good = findings.is_empty();
            report
                .facts
                .push(("shared_files_match".into(), good.into()));
            if good {
                let line = "\nThe files shared between the kits match their list.";
                report.text.push(line.into());
            }
            report.findings = findings;
        }
        Err(problem) => report.stop(Exit::Broke, problem),
    }
    if !missing.is_empty() {
        let missing = missing.join(" and ");
        let message = format!("{missing} not found. Install cc65 with: cargo t4n ci cc65");
        report.stop(Exit::Missing, message);
    }
    report
        .not_checked
        .push("whether the emulators start".into());
    report
}

/// Compare the shared files with another kit, and copy newer ones if asked.
fn shelf(kit: &Project, other: &Path, take: bool) -> Report {
    let mut report = Report::new("doctor");
    if let Err((exit, message)) = fill_shelf(&mut report, kit, other, take) {
        report.stop(exit, message);
    }
    report
}

fn fill_shelf(report: &mut Report, kit: &Project, other: &Path, take: bool) -> Result<(), Stop> {
    let broke = |problem| (Exit::Broke, problem);
    if take {
        let taken = sources::take(kit, other)?;
        for status in &taken {
            report.text.push(format!("took {}", status.path));
        }
        let paths: Vec<String> = taken.into_iter().map(|status| status.path).collect();
        report.facts.push(("taken".into(), paths.into()));
    }
    report.findings = sources::check(kit).map_err(broke)?;
    let all = sources::compare(kit, other)?;
    let current = all.iter().filter(|s| s.state == State::Current).count();
    let line = format!("{current} of {} shared files are up to date", all.len());
    report.text.push(line);
    report.findings.extend(all.iter().filter_map(finding));
    let files = all.iter().map(|status| {
        object([
            ("path", status.path.clone().into()),
            ("source", status.source.clone().into()),
            ("state", state_word(&status.state).into()),
        ])
    });
    report
        .facts
        .push(("files".into(), Value::List(files.collect())));
    Ok(())
}

fn state_word(state: &State) -> &'static str {
    match state {
        State::Current => "current",
        State::Behind => "behind",
        State::BehindChanged(_) => "behind and changed",
        State::New => "new",
        State::Gone => "gone",
    }
}

fn finding(status: &Status) -> Option<Finding> {
    let Status {
        path,
        source,
        state,
    } = status;
    let (level, title, fix) = match state {
        State::Current => return None,
        State::Behind => (
            Level::Error,
            format!("{path} is behind {source}"),
            "Add --take to copy the newer one.".to_string(),
        ),
        State::BehindChanged(reason) => (
            Level::Error,
            format!("{path} is behind {source}, and this kit changed it"),
            format!("Bring the two together by hand. The reason given here: {reason}"),
        ),
        State::New => (
            Level::Error,
            format!("{source} is new and not in this kit"),
            "Add --take to copy it.".to_string(),
        ),
        State::Gone => (
            Level::Warning,
            format!("{source} is no longer offered"),
            format!("Remove {path} and its line, or keep it as this kit's own."),
        ),
    };
    Some(Finding {
        rule: "shelf.behind".into(),
        level,
        title,
        file: (!path.is_empty()).then(|| path.clone()),
        fixes: vec![Fix {
            text: fix,
            evidence: None,
        }],
        ..Finding::default()
    })
}
