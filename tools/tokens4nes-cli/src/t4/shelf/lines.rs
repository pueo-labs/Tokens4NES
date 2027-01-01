//! The one text format: projects, maps, dialogue, scores, routes and saves.
//!
//! ```text
//! t4 route 1
//! # A comment starts in the first column.
//! wait 120
//! say "Two words"
//!   indented lines belong to the line above
//! ```
//!
//! The first line names the kind and its version. Every other line is words
//! with spaces between them. Quotes hold spaces, and inside them `\"`, `\\`
//! and `\n` mean a quote, a backslash and a new line. Only a `#` in the first
//! column starts a comment, so `#ff8800` is an ordinary word everywhere else.
//!
//! [`parse`] checks the layout. The caller checks the words, and uses
//! [`Line::error`] so that every message names the file and the line.

use std::fmt;
use std::ops::RangeInclusive;
use std::str::FromStr;
use std::sync::Arc;

/// Lines nested deeper than this are a mistake, not a design.
const MAX_DEPTH: usize = 16;

/// What is wrong, and where. Shown as `file:line: text`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub file: String,
    pub line: usize,
    pub text: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.file, self.line, self.text)
    }
}

impl std::error::Error for Problem {}

/// A whole file whose first line was right.
#[derive(Clone, Debug)]
pub struct Document {
    pub version: u32,
    pub lines: Vec<Line>,
}

/// One line: its words, and the indented lines below it.
#[derive(Clone, Debug)]
pub struct Line {
    pub file: Arc<str>,
    pub number: usize,
    pub words: Vec<String>,
    pub children: Vec<Line>,
}

impl Line {
    /// The first word, which says what the line is.
    pub fn word(&self) -> &str {
        &self.words[0]
    }

    /// The words after the first.
    pub fn values(&self) -> &[String] {
        &self.words[1..]
    }

    /// A problem on this line.
    pub fn error(&self, text: impl Into<String>) -> Problem {
        Problem {
            file: self.file.to_string(),
            line: self.number,
            text: text.into(),
        }
    }

    /// Value `index`, counted from 0. `what` names it in the message.
    pub fn text(&self, index: usize, what: &str) -> Result<&str, Problem> {
        match self.values().get(index) {
            Some(value) => Ok(value),
            None => Err(self.error(format!("{} needs {what}", self.word()))),
        }
    }

    /// Value `index` as a number of the type the caller asks for.
    pub fn number<T: FromStr>(&self, index: usize, what: &str) -> Result<T, Problem> {
        let text = self.text(index, what)?;
        text.parse()
            .map_err(|_| self.error(format!("{} needs {what}, not {text:?}", self.word())))
    }

    /// The value after the word `name`, as in `credit ART by "A. Maker"`.
    pub fn after(&self, name: &str) -> Option<&str> {
        let at = self.values().iter().position(|word| word == name)?;
        self.values().get(at + 1).map(String::as_str)
    }

    /// Refuse too few or too many values. `form` shows how to write the line.
    pub fn count(&self, allowed: RangeInclusive<usize>, form: &str) -> Result<(), Problem> {
        if allowed.contains(&self.values().len()) {
            return Ok(());
        }
        Err(self.error(format!("write this line as: {form}")))
    }

    /// Refuse indented lines below a line that takes none.
    pub fn no_children(&self) -> Result<(), Problem> {
        match self.children.first() {
            None => Ok(()),
            Some(child) => {
                Err(child.error(format!("{} takes no indented lines", quoted(self.word()))))
            }
        }
    }

    /// The problem for a first word nobody knows, with the words that work.
    pub fn unknown(&self, known: &[&str]) -> Problem {
        self.error(format!(
            "unknown word {}. Known here: {}",
            quoted(self.word()),
            known.join(", ")
        ))
    }
}

/// Read `text`, whose first line must be `t4 KIND VERSION`.
pub fn parse(
    file: &str,
    text: &str,
    kind: &str,
    versions: RangeInclusive<u32>,
) -> Result<Document, Problem> {
    let file: Arc<str> = file.into();
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows = text.lines().enumerate().map(|(i, row)| (i + 1, row));
    let first = Line {
        file: file.clone(),
        number: 1,
        words: match rows.next() {
            Some((_, row)) => split(row).unwrap_or_default(),
            None => Vec::new(),
        },
        children: Vec::new(),
    };
    let version = match first.words.as_slice() {
        [t4, k, version] if t4 == "t4" && k == kind => version.parse().ok(),
        _ => None,
    };
    let Some(version) = version else {
        return Err(first.error(format!(
            "the first line must be: t4 {kind} {}",
            versions.end()
        )));
    };
    if !versions.contains(&version) {
        return Err(first.error(format!(
            "this is {kind} version {version}, and this tool reads {} to {}",
            versions.start(),
            versions.end()
        )));
    }

    // Lines whose children may still be coming, outermost first.
    let mut open: Vec<(usize, Line)> = Vec::new();
    let mut lines = Vec::new();
    for (number, row) in rows {
        if row.starts_with('#') || row.trim().is_empty() {
            continue;
        }
        let mut line = Line {
            file: file.clone(),
            number,
            words: Vec::new(),
            children: Vec::new(),
        };
        let body = row.trim_start_matches(' ');
        let indent = row.len() - body.len();
        if body.starts_with(char::is_whitespace) {
            return Err(line.error("indent with spaces"));
        }
        line.words = split(body).map_err(|text| line.error(text))?;
        if line.word() == "#" {
            return Err(line.error("a comment must start in the first column"));
        }
        let mut closed = None;
        while open.last().is_some_and(|(at, _)| *at >= indent) {
            closed = close(&mut open, &mut lines);
        }
        match closed {
            Some(at) if at != indent => {
                return Err(line.error("this indent matches no line above"));
            }
            None if open.is_empty() && indent > 0 => {
                return Err(line.error("nothing above for this indented line to belong to"));
            }
            _ => {}
        }
        if open.len() == MAX_DEPTH {
            return Err(line.error(format!("lines may be nested {MAX_DEPTH} deep")));
        }
        open.push((indent, line));
    }
    while close(&mut open, &mut lines).is_some() {}
    Ok(Document { version, lines })
}

/// Finish the innermost open line and hand it to its parent.
fn close(open: &mut Vec<(usize, Line)>, lines: &mut Vec<Line>) -> Option<usize> {
    let (indent, line) = open.pop()?;
    match open.last_mut() {
        Some((_, parent)) => parent.children.push(line),
        None => lines.push(line),
    }
    Some(indent)
}

/// Write one word so that [`parse`] reads it back unchanged. Control
/// characters other than a new line have no written form, and `parse` refuses them.
pub fn quoted(word: &str) -> String {
    let plain = !word.is_empty()
        && !word.starts_with('#')
        && !word.contains(|c: char| c.is_whitespace() || c.is_control() || c == '"');
    if plain {
        return word.to_string();
    }
    let mut out = String::from("\"");
    for c in word.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn split(row: &str) -> Result<Vec<String>, String> {
    if let Some(c) = row.chars().find(|c| c.is_control() && *c != '\t') {
        return Err(format!("a control character ({c:?}) is not allowed"));
    }
    let mut words = Vec::new();
    let mut rest = row.trim_start();
    while !rest.is_empty() {
        let word;
        if let Some(inside) = rest.strip_prefix('"') {
            (word, rest) = until_quote(inside)?;
            if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
                return Err("leave a space after the closing quote".into());
            }
        } else {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            word = rest[..end].to_string();
            if word.contains('"') {
                return Err(format!("put the quote at the start of the word in {word}"));
            }
            rest = &rest[end..];
        }
        words.push(word);
        rest = rest.trim_start();
    }
    Ok(words)
}

/// Read up to the closing quote. Returns the word and what follows it.
fn until_quote(text: &str) -> Result<(String, &str), String> {
    let mut word = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Ok((word, chars.as_str())),
            '\\' => match chars.next() {
                Some('"') => word.push('"'),
                Some('\\') => word.push('\\'),
                Some('n') => word.push('\n'),
                _ => return Err("inside quotes, a backslash goes before \", \\ or n".into()),
            },
            c => word.push(c),
        }
    }
    Err("the closing quote is missing".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(body: &str) -> Result<Document, Problem> {
        parse("a.t4", &format!("t4 game 1\n{body}"), "game", 1..=1)
    }

    fn fails(body: &str, line: usize, says: &str) {
        let problem = read(body).unwrap_err();
        assert_eq!(problem.line, line, "{problem}");
        assert!(problem.text.contains(says), "{problem}");
    }

    #[test]
    fn reads_words_quotes_colours_and_comments() {
        let doc = read(
            "# a comment\n\nname \"Puddle Hop\"\r\ncolor #ff8800\ncredit art/a.png by \"A. \\\"M\\\" \\\\ B\\nC\"\n",
        )
        .unwrap();
        assert_eq!(doc.version, 1);
        assert_eq!(doc.lines.len(), 3);
        assert_eq!(doc.lines[0].number, 4);
        assert_eq!(doc.lines[0].text(0, "a name").unwrap(), "Puddle Hop");
        assert_eq!(doc.lines[1].values(), ["#ff8800"]);
        assert_eq!(doc.lines[2].after("by"), Some("A. \"M\" \\ B\nC"));
        assert_eq!(doc.lines[2].after("terms"), None);
    }

    #[test]
    fn indented_lines_belong_to_the_line_above() {
        let doc = read("a\n  b\n    #112233 c\n  d\ne\n").unwrap();
        assert_eq!(doc.lines.len(), 2);
        let a = &doc.lines[0];
        assert_eq!(a.children.len(), 2);
        assert_eq!(a.children[0].children[0].words, ["#112233", "c"]);
        assert_eq!(a.children[1].word(), "d");
        assert_eq!(a.no_children().unwrap_err().line, 3);
        assert!(doc.lines[1].no_children().is_ok());
    }

    #[test]
    fn says_which_line_is_wrong() {
        fails("  a\n", 2, "nothing above");
        fails("a\n    b\n  c\n", 4, "matches no line");
        fails("a\n\tb\n", 3, "indent with spaces");
        fails("a\n  # note\n", 3, "first column");
        fails("a \"b\n", 2, "closing quote");
        fails("a \"b\"c\n", 2, "space after");
        fails("a b\"c\"\n", 2, "start of the word");
        fails("a \"\\t\"\n", 2, "backslash");
        fails("a \u{1}\n", 2, "control character");
        let deep: String = (0..=MAX_DEPTH)
            .map(|n| format!("{}a\n", " ".repeat(n)))
            .collect();
        fails(&deep, MAX_DEPTH + 2, "nested");
    }

    #[test]
    fn checks_the_first_line() {
        for text in [
            "",
            "game 1\n",
            "t4 route 1\n",
            "t4 game\n",
            "t4 game x\n",
            "\nt4 game 1",
        ] {
            let problem = parse("a.t4", text, "game", 1..=1).unwrap_err();
            assert_eq!(
                problem.to_string(),
                "a.t4:1: the first line must be: t4 game 1"
            );
        }
        let problem = parse("a.t4", "t4 game 3\n", "game", 1..=2).unwrap_err();
        assert!(problem.text.contains("version 3"), "{problem}");
        assert!(parse("a.t4", "\u{feff}t4 game 1\r\n", "game", 1..=1).is_ok());
    }

    #[test]
    fn helpers_explain_what_is_missing() {
        let doc = read("wait soon\ntap\n").unwrap();
        let wait = &doc.lines[0];
        assert_eq!(
            wait.number::<u32>(0, "a number of frames")
                .unwrap_err()
                .to_string(),
            "a.t4:2: wait needs a number of frames, not \"soon\""
        );
        assert_eq!(
            doc.lines[1].text(0, "an input").unwrap_err().text,
            "tap needs an input"
        );
        assert!(wait.count(1..=1, "wait FRAMES").is_ok());
        assert!(
            wait.count(2..=3, "wait FRAMES")
                .unwrap_err()
                .text
                .ends_with("wait FRAMES")
        );
        assert!(
            wait.unknown(&["tap", "hold"])
                .text
                .ends_with("Known here: tap, hold")
        );
    }

    #[test]
    fn quoted_words_come_back_unchanged() {
        for word in ["a", "", "two words", "#fff", "say \"hi\"\\\n", "a\\b", "="] {
            let doc = read(&format!("x {}\n", quoted(word))).unwrap();
            assert_eq!(doc.lines[0].values(), [word]);
        }
    }
}
