//! `cargo t4n link`: see the letters work, run the official vectors, check the recorded runs.

use super::bytes::{Quiet, Refusal, crc16, hex};
use super::friend::SLOT;
use super::letter::{self, Kind};
use super::packet::Kind as Parcel;
use super::random::Pool;
use super::wire::{Faults, Link, SPEEDS, by_name};
use super::{distance, meet, mlkem, renew, runs, vectors, xwing};
use std::path::{Path, PathBuf};

const USE: &str = "link show | vectors [FOLDER] | runs [--write] | sums [--write]

  show     two test friends meet and write over a bad wire
  vectors  run the official test vectors that are kept here, or the full files in FOLDER
  runs     check the recorded exchanges, or write them again
  sums     check that no shared file was changed by accident";

/// The recorded runs, from the repository root.
pub const RUNS: &str = "test/link/runs";
const SUMS: &str = "shared.sums";

/// Runs one verb from the repository root.
pub fn run(args: &[String]) -> Result<(), String> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words[..] {
        ["show"] => show().map_err(|refusal| refusal.to_string()),
        ["vectors"] => kept_vectors(),
        ["vectors", folder] => full_vectors(Path::new(folder)),
        ["runs", ref rest @ ..] => recorded(Path::new("."), rest),
        ["sums", ref rest @ ..] => sums(Path::new("."), rest),
        _ => Err(format!("use: {USE}")),
    }
}

fn say(who: &str, what: &str, bytes: usize, link: &Link) {
    println!(
        "{:>7.1} s  {who} {what}, {bytes} bytes",
        link.now as f64 / 1000.0
    );
}

fn show() -> Result<(), Refusal> {
    println!("EXPERIMENTAL AND UNREVIEWED. NOT FOR REAL SECRETS.\n");
    let (one, two) = by_name("nes").zip(by_name("gb")).ok_or(Refusal::Shape)?;
    let [mut bea, mut ada] = runs::met("show", &mut Quiet)?;
    println!(
        "Ada and Bea meet, and a cable carries {} bytes.",
        meet::ASK + meet::GIVE
    );
    println!("Both screens show {}\n", bea.code()?);
    let mut link = Link::new(1, Faults::all(80), one, two);
    let mut pools = [Pool::for_tests("show, one"), Pool::for_tests("show, two")];
    let mut vaults = [runs::vault(&bea)?, runs::vault(&ada)?];
    let texts: [&[u8]; 2] = [
        b"The key is under the blue pot.",
        b"Found it. Bring the cat.",
    ];
    for (from, text) in texts.into_iter().enumerate() {
        let friends = [&mut bea, &mut ada];
        let [sender, receiver] = if from == 0 {
            friends
        } else {
            let [a, b] = friends;
            [b, a]
        };
        let letter = letter::write(
            sender,
            &mut vaults[from],
            &mut pools[from],
            Kind::Text,
            text,
        )?;
        let who = ["Bea", "Ada"][from];
        say(who, "sends a letter", letter.len(), &link);
        println!("           {}...", &hex(&letter)[..64]);
        let got = link.carry(from, Parcel::Letter, &letter, &mut Quiet);
        for letter in got.ok_or(Refusal::Shape)? {
            let opened = letter::open(receiver, &letter)?;
            say("The other", "opens it", opened.text.len(), &link);
            println!("           {}", String::from_utf8_lossy(&opened.text));
        }
    }
    let sent = link.wires[0].sent + link.wires[1].sent;
    println!(
        "\nThe wire lost, repeated, moved, delayed, damaged and cut packets. {sent} bytes were sent.\n"
    );
    println!("Bytes of each message");
    for (name, bytes) in [
        ("added to every letter", letter::OVERHEAD),
        ("longest text", letter::LONGEST),
        ("meeting, ASK and GIVE", meet::ASK + meet::GIVE),
        (
            "renewal, public key letter",
            letter::OVERHEAD + xwing::PUBLIC,
        ),
        ("renewal, ANSWER", renew::ANSWER),
        ("at a distance, INVITE", distance::INVITE),
        ("at a distance, WELCOME", distance::WELCOME),
        ("ML-KEM-512 ciphertext", mlkem::ML_KEM_512.ciphertext()),
        ("one friend in the save", 2 * SLOT),
    ] {
        println!("{bytes:>6}  {name}");
    }
    println!("\nGuessed speeds, not measured. One letter of 100 characters on a good wire:");
    for speed in &SPEEDS {
        let mut link = Link::new(1, Faults::NONE, speed, speed);
        link.carry(0, Parcel::Letter, &[7; 100 + letter::OVERHEAD], &mut Quiet);
        println!("{:>6}  {:.1} s", speed.name, link.now as f64 / 1000.0);
    }
    Ok(())
}

fn kept_vectors() -> Result<(), String> {
    for (name, text) in vectors::KEPT {
        let (mut passed, mut long) = (0, 0);
        for case in vectors::read(text)? {
            if case.is_long() {
                long += 1;
                continue;
            }
            vectors::check(&case).map_err(|problem| format!("{name}: {problem}"))?;
            passed += 1;
        }
        let note = if long > 0 {
            ", 1 left out because it takes minutes"
        } else {
            ""
        };
        println!("{name:<18} {passed} passed{note}");
    }
    Ok(())
}

fn full_vectors(folder: &Path) -> Result<(), String> {
    for (origin, name) in vectors::FULL {
        if !folder.join(format!("{name}.json")).is_file() {
            return Err(format!(
                "{name}.json is not in {}. It is in {origin}",
                folder.display()
            ));
        }
        let count = vectors::full(folder, name)?;
        println!(
            "{name:<32} {:>5} passed, {:>4} not for this code",
            count.passed, count.left_out
        );
    }
    Ok(())
}

/// Checks one generated file, or writes it.
fn keep(path: &Path, wanted: &str, write: bool) -> Result<(), String> {
    let wrong = |error: std::io::Error| format!("{}: {error}", path.display());
    if write {
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).map_err(wrong)?;
        return std::fs::write(path, wanted).map_err(wrong);
    }
    let found = std::fs::read_to_string(path).map_err(wrong)?;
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

/// Every recorded run must still come out the same.
pub fn recorded(root: &Path, rest: &[&str]) -> Result<(), String> {
    let (folder, write) = (root.join(RUNS), wants_write(rest)?);
    let fresh = runs::record().map_err(|refusal| refusal.to_string())?;
    for run in &fresh {
        keep(
            &folder.join(format!("{}.txt", run.name)),
            &run.to_text(),
            write,
        )?;
    }
    let kept = std::fs::read_dir(&folder)
        .map_err(|error| error.to_string())?
        .count();
    if kept != fresh.len() {
        return Err(format!(
            "{} holds {kept} files, and there are {} runs",
            folder.display(),
            fresh.len()
        ));
    }
    println!("{kept} recorded runs are the same");
    Ok(())
}

/// This folder. The crate has another name in every repository.
fn kit(root: &Path) -> Result<PathBuf, String> {
    let tools = std::fs::read_dir(root.join("tools")).map_err(|error| error.to_string())?;
    let mut folders = tools
        .flatten()
        .map(|entry| entry.path().join("src/t4/link"));
    folders
        .find(|folder| folder.is_dir())
        .ok_or("there is no src/t4/link here".into())
}

/// A line for every file here, without Windows line ends.
fn sum_list(kit: &Path) -> Result<String, String> {
    let mut lines = Vec::new();
    for folder in ["", "vectors/"] {
        for entry in std::fs::read_dir(kit.join(folder)).map_err(|error| error.to_string())? {
            let path = entry.map_err(|error| error.to_string())?.path();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if path.is_file() && name != SUMS {
                let mut bytes = std::fs::read(&path).map_err(|error| error.to_string())?;
                bytes.retain(|byte| *byte != b'\r');
                lines.push(format!("{folder}{name} {:04x}\n", crc16(&bytes)));
            }
        }
    }
    lines.sort();
    Ok(lines.concat())
}

pub fn sums(root: &Path, rest: &[&str]) -> Result<(), String> {
    let kit = kit(root)?;
    let list = sum_list(&kit)?;
    keep(&kit.join(SUMS), &list, wants_write(rest)?)?;
    println!("{} shared files are as recorded", list.lines().count());
    Ok(())
}
