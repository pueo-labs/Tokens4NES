//! `game.t4`: what a project is made of. This reads the lines that `run`,
//! `test` and `art` need, and leaves the lines of other verbs to them.
//!
//! ```text
//! t4 game 1
//! name "Kite Hill"
//! machine nes
//! image build/game.nes
//! labels build/game.labels
//! value score $0020 word
//! route tests/first-minute.route
//! art hill art/hill.png as background
//! art kite art/kite.png as sprite 16x16
//! ```
//!
//! Every line may be left out. A folder without this file is a project too:
//! its image is `build/game.nes` and its routes are the files in `tests/`.

use super::super::shelf::lines::{self, Line, Problem};
use super::super::shelf::paths::Project;
use super::super::shelf::report::{Exit, Finding, Fix, Report};
use std::path::Path;

pub const FILE: &str = "game.t4";
const MACHINE: &str = "nes";
const IMAGE: &str = "build/game.nes";

/// Lines that belong to verbs with files of their own.
const OTHERS: [&str; 8] = [
    "board", "main", "text", "sound", "map", "save", "limit", "credit",
];

#[derive(Clone, Debug)]
pub struct Game {
    pub image: String,
    pub labels: Option<String>,
    pub values: Vec<Value>,
    pub routes: Vec<String>,
    pub art: Vec<ArtLine>,
}

/// A name for a place in memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Value {
    pub name: String,
    pub address: u16,
    pub bytes: u8,
}

/// One `art` line. What the words after `as` mean is up to `art`.
#[derive(Clone, Debug)]
pub struct ArtLine {
    pub name: String,
    pub file: String,
    pub line: Line,
}

/// The project a command works on, and how to write it in the next command.
pub struct Place {
    pub project: Project,
    /// ` --project FOLDER`, or nothing when the project is the current folder.
    pub suffix: String,
}

/// Take `--project FOLDER` out of `args` and open that folder, or this one.
pub fn place(args: &mut Vec<String>) -> Result<Place, String> {
    let folder = option(args, "--project", "a folder")?;
    let project = Project::open(Path::new(folder.as_deref().unwrap_or(".")))?;
    let suffix = folder.map_or(String::new(), |folder| {
        format!(" --project {}", lines::quoted(&folder))
    });
    Ok(Place { project, suffix })
}

/// Take `name VALUE` out of `args`.
pub fn option(args: &mut Vec<String>, name: &str, what: &str) -> Result<Option<String>, String> {
    let Some(at) = args.iter().position(|word| word == name) else {
        return Ok(None);
    };
    if at + 1 >= args.len() || args[at + 1].starts_with("--") {
        return Err(format!("{name} needs {what} after it"));
    }
    args.remove(at);
    let value = args.remove(at);
    if args.iter().any(|word| word == name) {
        return Err(format!("{name} is there twice"));
    }
    Ok(Some(value))
}

/// Take the word `name` out of `args`.
pub fn flag(args: &mut Vec<String>, name: &str) -> bool {
    let before = args.len();
    args.retain(|word| word != name);
    args.len() != before
}

/// A broken line of a project file, as a finding.
pub fn broken_line(problem: Problem) -> Finding {
    Finding {
        rule: "t4.line".into(),
        title: problem.text,
        file: Some(problem.file),
        line: Some(problem.line),
        ..Finding::default()
    }
}

/// A report that holds one finding.
pub fn one_finding(command: &str, finding: Finding) -> Stop {
    let mut report = Report::new(command);
    report.findings.push(finding);
    Box::new(report)
}

/// The answer of a command that cannot go on.
pub type Stop = Box<Report>;

pub fn stopped(command: &str, exit: Exit, message: impl Into<String>) -> Stop {
    Box::new(Report::stopped(command, exit, message))
}

/// A fix that makes no promise about a number.
pub fn advice(text: impl Into<String>) -> Fix {
    Fix {
        text: text.into(),
        evidence: None,
    }
}

impl Game {
    /// Read the project, or explain in a report why that is not possible.
    pub fn open(command: &str, project: &Project) -> Result<Self, Stop> {
        let exists = project
            .path(FILE)
            .map_err(|problem| stopped(command, Exit::Broke, problem))?
            .exists();
        if !exists {
            return Ok(Self::empty());
        }
        let text = project
            .read_text(FILE)
            .map_err(|problem| stopped(command, Exit::Broke, problem))?;
        Self::parse(&text).map_err(|problem| one_finding(command, broken_line(problem)))
    }

    fn empty() -> Self {
        Self {
            image: IMAGE.into(),
            labels: None,
            values: Vec::new(),
            routes: Vec::new(),
            art: Vec::new(),
        }
    }

    fn parse(text: &str) -> Result<Self, Problem> {
        let document = lines::parse(FILE, text, "game", 1..=1)?;
        let mut game = Self::empty();
        for line in &document.lines {
            let first = || line.text(0, "a value").map(String::from);
            match line.word() {
                "art" => {
                    let art = art(line)?;
                    if game.art.iter().any(|a| a.name == art.name) {
                        return Err(line.error(format!("there are two arts called {}", art.name)));
                    }
                    game.art.push(art);
                    continue;
                }
                word if OTHERS.contains(&word) => continue,
                _ => line.no_children()?,
            }
            match line.word() {
                "name" => line.count(1..=1, "name \"The name of the game\"")?,
                "machine" => {
                    line.count(1..=1, "machine nes")?;
                    let machine = first()?;
                    if machine != MACHINE {
                        return Err(line.error(format!(
                            "this kit makes {MACHINE} games, and this one is for {machine:?}"
                        )));
                    }
                }
                "image" => {
                    line.count(1..=1, "image build/game.nes")?;
                    game.image = first()?;
                }
                "labels" => {
                    line.count(1..=1, "labels build/game.labels")?;
                    game.labels = Some(first()?);
                }
                "value" => game.values.push(value(line)?),
                "route" => {
                    line.count(1..=1, "route tests/NAME.route")?;
                    game.routes.push(first()?);
                }
                _ => {
                    let mine = [
                        "name", "machine", "image", "labels", "value", "route", "art",
                    ];
                    let known: Vec<&str> = mine.into_iter().chain(OTHERS).collect();
                    return Err(line.unknown(&known));
                }
            }
        }
        Ok(game)
    }
}

fn art(line: &Line) -> Result<ArtLine, Problem> {
    let form = "art NAME art/PICTURE.png as background, or as sprite 16x16";
    if line.values().len() < 4 || line.values()[2] != "as" {
        return Err(line.error(format!("write this line as: {form}")));
    }
    let name = line.values()[0].clone();
    check_art_name(&name).map_err(|text| line.error(text))?;
    Ok(ArtLine {
        name,
        file: line.values()[1].clone(),
        line: line.clone(),
    })
}

/// Art names become labels in assembly and folders on disk.
pub fn check_art_name(name: &str) -> Result<(), String> {
    let simple = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if name.len() <= 40
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.chars().all(simple)
    {
        return Ok(());
    }
    Err(format!(
        "art names start with a letter and use a to z, 0 to 9 and -, not {name:?}"
    ))
}

fn value(line: &Line) -> Result<Value, Problem> {
    let form = "value NAME $0012, or value NAME $0012 word";
    line.count(2..=3, form)?;
    let address = line.text(1, "an address")?;
    let Some(address) = address_of(address) else {
        return Err(line.error(format!("an address looks like $0012, not {address:?}")));
    };
    let bytes = match line.values().get(2).map(String::as_str) {
        None => 1,
        Some("word") => 2,
        Some(_) => return Err(line.error(format!("write this line as: {form}"))),
    };
    Ok(Value {
        name: line.text(0, "a name")?.into(),
        address,
        bytes,
    })
}

/// Read `$0012`.
pub fn address_of(text: &str) -> Option<u16> {
    let digits = text.strip_prefix('$')?;
    let plain = (1..=4).contains(&digits.len()) && digits.chars().all(|c| c.is_ascii_hexdigit());
    plain.then(|| u16::from_str_radix(digits, 16).ok())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(body: &str) -> Result<Game, Problem> {
        Game::parse(&format!("t4 game 1\n{body}"))
    }

    #[test]
    fn reads_its_own_lines_and_leaves_the_rest() {
        let game = read(
            "name \"Kite Hill\"
machine nes
board sxrom save 8K
image out/kite.nes
value score $0020 word
value kite-x $12
route tests/a.route
art kite art/kite.png as sprite 16x16
  ticks 8
limit frame 90%
",
        )
        .unwrap();
        assert_eq!(game.image, "out/kite.nes");
        assert_eq!(game.values[0].bytes, 2);
        assert_eq!(game.values[1].address, 0x12);
        assert_eq!(game.routes, ["tests/a.route"]);
        assert_eq!(game.art[0].line.children.len(), 1);
    }

    #[test]
    fn mistakes_name_the_line() {
        for (body, says) in [
            ("machine gb", "this kit makes nes games"),
            ("colour red", "unknown word"),
            ("value a 12", "looks like $0012"),
            ("value a $12345", "looks like $0012"),
            ("value a $+12", "looks like $0012"),
            ("value a $12 long", "word"),
            ("art Kite a.png as sprite 8x8", "art names"),
            ("art kite a.png sprite 8x8", "write this line as"),
            (
                "art a a.png as background\nart a b.png as background",
                "two arts",
            ),
            ("image a b", "write this line as"),
            ("image a\n  more", "takes no indented lines"),
        ] {
            let problem = read(body).unwrap_err();
            assert!(problem.text.contains(says), "{body}: {problem}");
        }
    }

    #[test]
    fn options_are_taken_out_of_the_words() {
        let mut args: Vec<String> = ["a", "--core", "mesen", "b", "--accept"]
            .map(String::from)
            .to_vec();
        assert_eq!(
            option(&mut args, "--core", "a name").unwrap().as_deref(),
            Some("mesen")
        );
        assert!(flag(&mut args, "--accept") && !flag(&mut args, "--accept"));
        assert_eq!(args, ["a", "b"]);
        for wrong in [&["--core"][..], &["--core", "--accept"]] {
            let mut args: Vec<String> = wrong.iter().map(|word| word.to_string()).collect();
            assert!(option(&mut args, "--core", "a name").is_err());
        }
    }
}
