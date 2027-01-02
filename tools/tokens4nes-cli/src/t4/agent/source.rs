//! Reads the text files a maker writes, and reports mistakes in the shared shape.

use super::layout::{name_of, stop};
use std::fmt;

/// A file name for messages, and its text.
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    pub path: &'a str,
    pub text: &'a str,
}

/// One line without its comment. Words in quotes are kept apart from plain words.
#[derive(Clone, Debug, Default)]
pub struct Line {
    pub number: usize,
    pub raw: String,
    pub words: Vec<String>,
    pub quoted: Vec<String>,
}

impl Line {
    pub fn word(&self, at: usize) -> &str {
        self.words.get(at).map_or("", String::as_str)
    }

    pub fn quote(&self) -> &str {
        self.quoted.first().map_or("", String::as_str)
    }
}

/// A line that starts at the left edge, and the indented lines that belong to it.
#[derive(Clone, Debug, Default)]
pub struct Block {
    pub head: Line,
    pub body: Vec<Line>,
}

/// One mistake: rule, where, what was found, what it shows and how to fix it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub rule: &'static str,
    pub place: String,
    pub found: String,
    pub shows: String,
    pub fix: String,
}

impl Finding {
    pub fn new(
        rule: &'static str,
        path: &str,
        line: &Line,
        shows: impl Into<String>,
        fix: impl Into<String>,
    ) -> Self {
        let place = format!("{path}:{}", line.number);
        Self {
            rule,
            place,
            found: line.raw.clone(),
            shows: shows.into(),
            fix: fix.into(),
        }
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        writeln!(f, "{}", self.rule)?;
        writeln!(f, "Where        {}", self.place)?;
        writeln!(f, "Found        {}", self.found)?;
        writeln!(f, "Shows        {}", self.shows)?;
        writeln!(f, "Fix          {}", self.fix)?;
        write!(f, "Again        cargo t4 build")
    }
}

/// The only place that knows the line format, so the shared shelf reader can replace it.
/// Checks the first line `t4 KIND 1` and returns the rest as blocks.
pub fn read(source: Source, kind: &str) -> Result<Vec<Block>, Finding> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut started = false;
    for (at, raw) in source.text.lines().enumerate() {
        let (words, quoted, closed) = split(raw);
        let line = Line {
            number: at + 1,
            raw: raw.trim().to_string(),
            words,
            quoted,
        };
        if !closed {
            return Err(Finding::new(
                "agent.syntax",
                source.path,
                &line,
                "a quote is not closed",
                "Add \" at the end.",
            ));
        }
        if line.words.is_empty() && line.quoted.is_empty() {
            continue;
        }
        if !started {
            if line.words != ["t4", kind, "1"] {
                let fix = format!("Start the file with: t4 {kind} 1");
                return Err(Finding::new(
                    "agent.syntax",
                    source.path,
                    &line,
                    "wrong first line",
                    fix,
                ));
            }
            started = true;
        } else if raw.starts_with([' ', '\t']) {
            let Some(block) = blocks.last_mut() else {
                let fix = "Move it to the left edge.";
                return Err(Finding::new(
                    "agent.syntax",
                    source.path,
                    &line,
                    "nothing above this line",
                    fix,
                ));
            };
            block.body.push(line);
        } else {
            blocks.push(Block {
                head: line,
                body: Vec::new(),
            });
        }
    }
    Ok(blocks)
}

/// Plain words, quoted words, and whether every quote was closed. `#` starts a comment.
fn split(raw: &str) -> (Vec<String>, Vec<String>, bool) {
    let (mut words, mut quoted) = (Vec::new(), Vec::new());
    for (at, part) in raw.split('"').enumerate() {
        if at % 2 == 1 {
            quoted.push(part.to_string());
            continue;
        }
        let plain = part.split('#').next().unwrap_or("");
        words.extend(plain.split_whitespace().map(str::to_string));
        if plain.len() < part.len() {
            return (words, quoted, true);
        }
    }
    (words, quoted, raw.matches('"').count().is_multiple_of(2))
}

/// The closest known word, when it is close enough to be a typing mistake.
pub fn closest<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let scored = known
        .into_iter()
        .map(|other| (distance(word, other), other));
    scored
        .filter(|(steps, _)| *steps <= 2)
        .min()
        .map(|(_, other)| other)
}

fn distance(a: &str, b: &str) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.bytes().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.bytes().enumerate() {
            let change = corner + usize::from(x != y);
            corner = row[j + 1];
            row[j + 1] = change.min(corner + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
}

/// "Did you mean" when a known word is near, else the list of known words.
pub fn suggest<'a>(word: &str, known: impl IntoIterator<Item = &'a str> + Clone) -> String {
    match closest(word, known.clone()) {
        Some(near) => format!("Did you mean \"{near}\"?"),
        None => format!(
            "Use one of: {}",
            known.into_iter().collect::<Vec<_>>().join(" ")
        ),
    }
}

/// One line of a `t4 cases` file, for scoring.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Case {
    pub set: String,
    pub name: String,
    pub request: String,
    pub yes: bool,
    pub have: Vec<String>,
    pub tools: Option<Vec<String>>,
    pub saved: Vec<String>,
    pub unchanged: bool,
    pub stop: u8,
}

pub const STOP_WORDS: [(&str, u8); 12] = [
    ("done", stop::DONE),
    ("asked", stop::ASKED),
    ("cannot", stop::CANNOT),
    ("refused", stop::REFUSED),
    ("denied", stop::DENIED),
    ("steps", stop::STEPS),
    ("time", stop::TIME),
    ("unchanged", stop::UNCHANGED),
    ("cancelled", stop::CANCELLED),
    ("stale", stop::STALE),
    ("error", stop::ERROR),
    ("power", stop::POWER),
];

pub fn stop_word(reason: u8) -> &'static str {
    name_of(&STOP_WORDS, reason)
}

/// Reads cases, and stops when a held-out sentence is also in the guide.
pub fn read_cases(files: &[Source]) -> Result<Vec<Case>, Finding> {
    let mut cases: Vec<Case> = Vec::new();
    for source in files {
        let mut set = String::new();
        for block in read(*source, "cases")? {
            let unknown = |line: &Line, word: &str, known: &[&'static str]| {
                let shows = format!("\"{word}\" is not a word this file knows");
                let fix = suggest(word, known.iter().copied());
                Finding::new("agent.word-unknown", source.path, line, shows, fix)
            };
            match block.head.word(0) {
                "set" if ["guide", "held-out"].contains(&block.head.word(1)) => {
                    set = block.head.word(1).to_string();
                    continue;
                }
                "set" => {
                    return Err(unknown(
                        &block.head,
                        block.head.word(1),
                        &["guide", "held-out"],
                    ));
                }
                "case" => {}
                word => return Err(unknown(&block.head, word, &["set", "case"])),
            }
            let mut case = Case {
                set: set.clone(),
                name: block.head.word(1).into(),
                ..Case::default()
            };
            for line in &block.body {
                match (line.word(0), line.word(1), line.word(2)) {
                    ("type", ..) => case.request = line.quote().into(),
                    ("have", ..) => case.have.push(line.quote().into()),
                    ("answer", "consent", "yes") => case.yes = true,
                    ("answer", "consent", "no") => case.yes = false,
                    ("want", "tools", _) => case.tools = Some(line.words[2..].to_vec()),
                    ("want", "saved", _) => case.saved.push(line.quote().into()),
                    ("want", "unchanged", "save") => case.unchanged = true,
                    ("want", "stop", word) => {
                        let found = STOP_WORDS.iter().find(|(name, _)| *name == word);
                        let names = STOP_WORDS.map(|(name, _)| name);
                        case.stop = found.ok_or_else(|| unknown(line, word, &names))?.1;
                    }
                    (word, ..) => {
                        return Err(unknown(line, word, &["type", "have", "answer", "want"]));
                    }
                }
            }
            let plain = |text: &str| -> String {
                text.chars()
                    .filter(|c| !c.is_whitespace())
                    .flat_map(char::to_lowercase)
                    .collect()
            };
            let copied =
                |old: &&Case| old.set != case.set && plain(&old.request) == plain(&case.request);
            if let Some(old) = cases.iter().find(copied) {
                let shows = format!(
                    "the same sentence is in \"{}\" of set {}",
                    old.name, old.set
                );
                let fix = "Write a new sentence for one of them.";
                return Err(Finding::new(
                    "agent.case-copied",
                    source.path,
                    &block.head,
                    shows,
                    fix,
                ));
            }
            cases.push(case);
        }
    }
    Ok(cases)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Result<Vec<Block>, Finding> {
        read(Source { path: "x", text }, "tools")
    }

    #[test]
    fn lines_group_under_the_one_at_the_left_edge() {
        let blocks =
            lines("# hello\nt4 tools 1\n\ntool days 128 \"Count # days\" # why\n  takes day day\n")
                .unwrap();
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].head.words, ["tool", "days", "128"]);
        assert_eq!(blocks[0].head.quote(), "Count # days");
        assert_eq!(
            (blocks[0].body[0].number, blocks[0].body[0].word(2)),
            (5, "day")
        );
    }

    #[test]
    fn broken_files_are_named() {
        for bad in [
            "t4 agent 1\n",
            "t4 tools 1\n  takes day\n",
            "t4 tools 1\ntool a \"open\n",
        ] {
            assert_eq!(lines(bad).unwrap_err().rule, "agent.syntax");
        }
    }

    #[test]
    fn a_held_out_sentence_in_the_guide_stops_the_build() {
        let text = "t4 cases 1\nset guide\ncase a\n  type \"DIVIDE 9 BY 3\"\n  want stop done\nset held-out\ncase b\n  type \"divide 9  by 3\"\n  want stop done\n";
        assert_eq!(
            read_cases(&[Source { path: "x", text }]).unwrap_err().rule,
            "agent.case-copied"
        );
        let apart = text.replace("divide 9  by 3", "divide 9 by 4");
        assert_eq!(
            read_cases(&[Source {
                path: "x",
                text: &apart
            }])
            .unwrap()
            .len(),
            2
        );
    }
}
