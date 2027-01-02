//! `cargo t4 VERB`: the maker tools, with the same words in every Tokens4 kit.
//!
//! Each verb has its own file and its own [`Verb`]. A verb is built by filling
//! in `run` there, so this file does not change when one is added.

pub mod agent;
mod art;
mod budget;
mod build;
mod doctor;
mod explain;
pub mod link;
mod map;
mod new;
mod pack;
mod run;
mod save;
pub mod shelf;
mod sound;
mod test;
mod text;
mod watch;

#[cfg(test)]
mod emulator_check;
#[cfg(test)]
mod shelf_check;

use shelf::json::object;
use shelf::report::{Exit, Report};
use std::process::ExitCode;

/// One word of `cargo t4`.
pub struct Verb {
    pub name: &'static str,
    /// One line for the help.
    pub about: &'static str,
    /// Takes the words after the verb, without `--json`. `None` until built.
    pub run: Option<fn(&[String]) -> Report>,
}

/// Every verb, in the order a maker meets them.
const VERBS: [Verb; 14] = [
    doctor::VERB,
    new::VERB,
    art::VERB,
    map::VERB,
    text::VERB,
    sound::VERB,
    build::VERB,
    run::VERB,
    test::VERB,
    budget::VERB,
    explain::VERB,
    save::VERB,
    pack::VERB,
    watch::VERB,
];

/// Run `cargo t4` with the words after `t4`.
pub fn main(args: &[String]) -> ExitCode {
    let json = args.iter().any(|word| word == "--json");
    let args: Vec<String> = args
        .iter()
        .filter(|word| *word != "--json")
        .cloned()
        .collect();
    answer(&args).print(json)
}

fn answer(args: &[String]) -> Report {
    let (name, rest) = match args.split_first() {
        None => return help(),
        Some((name, _)) if ["help", "--help", "-h"].contains(&name.as_str()) => return help(),
        Some((name, rest)) => (name.as_str(), rest),
    };
    let Some(verb) = VERBS.iter().find(|verb| verb.name == name) else {
        let message = format!("there is no command {name:?}. See: cargo t4 help");
        return Report::stopped("t4", Exit::Usage, message);
    };
    let Some(run) = verb.run else {
        let message = "not built yet. See what works with: cargo t4 help";
        return Report::stopped(name, Exit::Usage, message);
    };
    std::panic::catch_unwind(|| run(rest)).unwrap_or_else(|_| {
        let message = "this tool broke. The fault is ours, not your project's";
        Report::stopped(name, Exit::Fault, message)
    })
}

fn help() -> Report {
    let mut report = Report::new("help");
    report.text.push("cargo t4 COMMAND [--json]\n".into());
    let mut verbs = Vec::new();
    for verb in VERBS {
        let later = if verb.run.is_none() {
            " (not built yet)"
        } else {
            ""
        };
        let line = format!("  {:<8} {}{later}", verb.name, verb.about);
        report.text.push(line);
        verbs.push(object([
            ("name", verb.name.into()),
            ("about", verb.about.into()),
            ("built", verb.run.is_some().into()),
        ]));
    }
    report.text.push(
        "\nExit codes: 0 passed, 1 a rule is broken, 2 wrong use, 3 a tool is missing, 4 our fault"
            .into(),
    );
    report.facts.push(("commands".into(), verbs.into()));
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fourteen_verbs_and_the_unbuilt_ones_say_so() {
        let names = VERBS.map(|verb| verb.name);
        assert_eq!(
            names,
            [
                "doctor", "new", "art", "map", "text", "sound", "build", "run", "test", "budget",
                "explain", "save", "pack", "watch"
            ]
        );
        for verb in VERBS.iter().filter(|verb| verb.run.is_none()) {
            let report = answer(&[verb.name.to_string()]);
            assert_eq!(report.exit(), Exit::Usage, "{}", verb.name);
            assert!(report.to_json().to_string().contains("not built yet"));
        }
        assert_eq!(answer(&["dance".into()]).exit(), Exit::Usage);
        assert_eq!(answer(&[]).exit(), Exit::Passed);
    }
}
