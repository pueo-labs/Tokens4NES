//! A temporary command, until `cargo t4 build`, `run --agents`, `test` and `explain` take over.

use super::examples::{DESK_CASES, Setup};
use super::layout::{crc16, pad};
use super::machines::{C64, NES};
use super::replay::{Run, exact};
use super::source::{Source, read_cases};
use super::{machine, runs, score, view};
use std::io::{IsTerminal, stdin, stdout};
use std::path::{Path, PathBuf};

const USE: &str = "agent-kit show | build DIR | layout [--write] | runs [--write] | sums [--write] | score | view FILE

  show     play the three worked examples
  build    write the compiled tables of every example, as ca65 source
  layout   check the generated sizes and offsets, or write them
  runs     replay the recorded runs, or write them again
  sums     check that no shared file was changed by accident
  score    the written cases, with the rules and with doing nothing
  view     walk through one recorded run";

/// Runs one verb from the repository root.
pub fn run(args: &[String]) -> Result<(), String> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let root = Path::new(".");
    match words[..] {
        ["show"] => show(),
        ["build", folder] => build(Path::new(folder)),
        ["layout", ref rest @ ..] => layout(root, rest),
        ["runs", ref rest @ ..] => recorded(root, rest),
        ["sums", ref rest @ ..] => sums(root, rest),
        ["score"] => {
            let cases = read_cases(&[DESK_CASES]).map_err(|finding| finding.to_string())?;
            for set in ["guide", "held-out"] {
                score::both(&C64, &cases, set)?
                    .iter()
                    .for_each(|score| println!("{score}"));
            }
            Ok(())
        }
        ["view", file] => {
            let run = load(Path::new(file))?;
            if stdin().is_terminal() && stdout().is_terminal() {
                return view::browse(&run, stdin().lock(), stdout());
            }
            println!("{}", view::page(&exact(&run.setup, &run.trace)?.bench));
            Ok(())
        }
        _ => Err(format!("use: {USE}")),
    }
}

fn show() -> Result<(), String> {
    let mut desk = Setup {
        epoch: 40,
        ..Setup::new("desk", &C64)
    }
    .bench()?;
    println!("A three-step request\n\n> {}\n", runs::TRIP);
    desk.request(runs::TRIP, pad::YES);
    println!("{}", view::page(&desk));
    desk.app.shown().iter().for_each(|line| println!("{line}"));
    println!(
        "{}\n{} events\n",
        desk.app.answer(&desk.kit.s),
        desk.kit.trace.events.len()
    );

    let mut garden = Setup::new("garden", &NES).bench()?;
    println!("A gardener with a goal and a memory\n");
    runs::garden_round(&mut garden);
    for step in garden.kit.steps.iter().filter(|step| !step.tool.is_empty()) {
        println!("Pim: {} {}", step.tool, step.args.join(" "));
    }
    println!();
    garden
        .app
        .shown()
        .iter()
        .for_each(|line| println!("{line}"));

    let mut argue = Setup::new("argue", &C64).bench()?;
    println!("\nThree voices and one filter\n\nround | board | scores | ruling");
    argue.argue();
    argue.app.shown().iter().for_each(|line| println!("{line}"));
    println!("{} posts", argue.kit.s.board.posts.len());
    Ok(())
}

fn build(folder: &Path) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    for (example, machine) in [
        ("first", &NES),
        ("garden", &NES),
        ("desk", &C64),
        ("argue", &C64),
    ] {
        let program = Setup::new(example, machine).program()?;
        let path = folder.join(format!("{example}.inc"));
        std::fs::write(&path, machine::tables(&program))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let bytes: usize = program.tables().iter().map(|table| table.bytes.len()).sum();
        println!("{}   {bytes} bytes of tables", path.display());
    }
    Ok(())
}

/// Checks one generated file, or writes it.
fn keep(path: &Path, wanted: &str, write: bool) -> Result<(), String> {
    if write {
        let folder = path.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
        return std::fs::write(path, wanted)
            .map_err(|error| format!("{}: {error}", path.display()));
    }
    let found =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if found.replace("\r\n", "\n") == wanted {
        return Ok(());
    }
    Err(format!(
        "{} is out of date. Run this again with --write.",
        path.display()
    ))
}

fn wants_write(rest: &[&str]) -> Result<bool, String> {
    match rest {
        [] => Ok(false),
        ["--write"] => Ok(true),
        _ => Err(format!("use: {USE}")),
    }
}

pub fn layout(root: &Path, rest: &[&str]) -> Result<(), String> {
    let path = root.join(machine::INCLUDE);
    keep(&path, &machine::include(), wants_write(rest)?)?;
    println!("{} is current", path.display());
    Ok(())
}

/// Every file that is the same in all repositories, by name, without Windows line ends.
pub fn shared_files(root: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let top = root.join(machine::KIT);
    let mut files = Vec::new();
    for folder in ["", "examples/"] {
        for entry in std::fs::read_dir(top.join(folder)).map_err(|error| error.to_string())? {
            let path = entry.map_err(|error| error.to_string())?.path();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if path.is_file() && !["machine.rs", SUMS].contains(&&*name) {
                let mut bytes = std::fs::read(&path).map_err(|error| error.to_string())?;
                bytes.retain(|byte| *byte != b'\r');
                files.push((format!("{folder}{name}"), bytes));
            }
        }
    }
    files.sort();
    Ok(files)
}

const SUMS: &str = "shared.sums";

pub fn sum_list(files: &[(String, Vec<u8>)]) -> String {
    files
        .iter()
        .map(|(name, bytes)| format!("{:04x} {name}\n", crc16(bytes)))
        .collect()
}

pub fn sums(root: &Path, rest: &[&str]) -> Result<(), String> {
    let files = shared_files(root)?;
    keep(
        &root.join(machine::KIT).join(SUMS),
        &sum_list(&files),
        wants_write(rest)?,
    )?;
    println!("{} shared files are as recorded", files.len());
    Ok(())
}

fn load(path: &Path) -> Result<Run, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    Run::from_text(Source {
        path: &path.display().to_string(),
        text: &text,
    })
}

/// Every recorded run must still come out of the kit, and replay without a difference.
pub fn recorded(root: &Path, rest: &[&str]) -> Result<(), String> {
    let (folder, write) = (root.join(machine::RUNS), wants_write(rest)?);
    let fresh = runs::record();
    let file = |name: &str| -> PathBuf { folder.join(format!("{name}.txt")) };
    for run in &fresh {
        let path = file(&run.name);
        keep(&path, &run.to_text(), write)?;
        let run = load(&path)?;
        if let Some(difference) = exact(&run.setup, &run.trace)?.difference {
            return Err(format!("{}: {difference}", run.name));
        }
    }
    let kept = std::fs::read_dir(&folder)
        .map_err(|error| error.to_string())?
        .count();
    if kept != fresh.len() {
        return Err(format!(
            "{} holds {kept} files, and the kit makes {}",
            folder.display(),
            fresh.len()
        ));
    }
    println!("{kept} recorded runs replay without a difference");
    Ok(())
}
