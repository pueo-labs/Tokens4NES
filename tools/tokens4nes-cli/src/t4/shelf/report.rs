//! What every verb answers: findings, as text or as one JSON object, and the
//! exit code that goes with them.

use super::json::{Value, object};
use std::fmt::Write;
use std::process::ExitCode;

/// How a command ended. The number is the exit code, and the worst one wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Exit {
    Passed = 0,
    /// The project broke a rule.
    Broke = 1,
    /// The command was written wrongly.
    Usage = 2,
    /// An outside tool or emulator is not installed. This is never a pass.
    Missing = 3,
    /// Our own fault.
    Fault = 4,
}

impl Exit {
    fn words(self) -> &'static str {
        match self {
            Exit::Passed => "passed",
            Exit::Broke => "broke a rule",
            Exit::Usage => "wrong use",
            Exit::Missing => "missing tool",
            Exit::Fault => "our fault",
        }
    }
}

impl From<Exit> for ExitCode {
    fn from(exit: Exit) -> Self {
        ExitCode::from(exit as u8)
    }
}

/// Only an error makes the command fail.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    #[default]
    Error,
    Warning,
    Note,
}

/// How we know a number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Evidence {
    /// Measured, with the name of what measured it.
    Measured(String),
    Calculated,
    Estimate,
}

impl Evidence {
    fn word(&self) -> &'static str {
        match self {
            Evidence::Measured(_) => "measured",
            Evidence::Calculated => "calculated",
            Evidence::Estimate => "estimate",
        }
    }

    fn sentence(&self) -> String {
        match self {
            Evidence::Measured(by) if !by.is_empty() => format!("measured in {by}"),
            _ => self.word().into(),
        }
    }
}

/// Something to try. Without evidence it makes no promise about the result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    pub text: String,
    pub evidence: Option<Evidence>,
}

/// One thing the maker should know. Fill in what is true and leave the rest
/// with `..Finding::default()`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Finding {
    /// A name in words, such as `c64.sprite-line`. Its meaning never changes.
    pub rule: String,
    pub level: Level,
    pub title: String,
    pub file: Option<String>,
    /// Line in `file`.
    pub line: Option<usize>,
    /// Where in the picture, map, memory or scene.
    pub area: Option<String>,
    pub frame: Option<u64>,
    pub found: Option<String>,
    pub limit: Option<String>,
    pub evidence: Option<Evidence>,
    /// What the player or the maker sees because of this.
    pub why: Option<String>,
    pub fixes: Vec<Fix>,
    /// The command that shows this again.
    pub again: Option<String>,
}

impl Finding {
    fn place(&self) -> String {
        let mut parts = Vec::new();
        if let Some(frame) = self.frame {
            parts.push(format!("frame {frame}"));
        }
        parts.extend(self.area.clone());
        match (&self.file, self.line) {
            (Some(file), Some(line)) => parts.push(format!("{file}:{line}")),
            (Some(file), None) => parts.push(file.clone()),
            _ => {}
        }
        parts.join(", ")
    }

    fn text(&self) -> String {
        let mark = match self.level {
            Level::Error => "",
            Level::Warning => "Warning: ",
            Level::Note => "Note: ",
        };
        let mut out = format!("{}  {mark}{}\n", self.rule, self.title);
        let mut row = |name: &str, text: &str| {
            if !text.is_empty() {
                let _ = writeln!(out, "  {name:<7} {text}");
            }
        };
        row("Where", &self.place());
        let limit = self.limit.as_ref().map(|limit| format!("Limit {limit}"));
        let evidence = self.evidence.as_ref().map(Evidence::sentence);
        let numbers = [self.found.clone(), limit, evidence];
        row(
            "Found",
            &numbers
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join("   "),
        );
        row("Shows", self.why.as_deref().unwrap_or_default());
        for (i, fix) in self.fixes.iter().enumerate() {
            let evidence = match &fix.evidence {
                Some(evidence) => evidence.sentence(),
                None if self.evidence.is_some() => "Try this, saving not worked out.".into(),
                // Nothing was measured, so there is no saving to speak of.
                None => String::new(),
            };
            row(
                &format!("Fix {}", i + 1),
                format!("{}  {evidence}", fix.text).trim_end(),
            );
        }
        row("Again", self.again.as_deref().unwrap_or_default());
        out
    }

    fn json(&self) -> Value {
        let level = match self.level {
            Level::Error => "error",
            Level::Warning => "warning",
            Level::Note => "note",
        };
        let evidence = |e: &Option<Evidence>| Value::from(e.as_ref().map(Evidence::word));
        let measured_in = match &self.evidence {
            Some(Evidence::Measured(by)) if !by.is_empty() => Some(by.clone()),
            _ => None,
        };
        let fixes: Vec<Value> = self
            .fixes
            .iter()
            .map(|fix| {
                object([
                    ("text", fix.text.clone().into()),
                    ("evidence", evidence(&fix.evidence)),
                ])
            })
            .collect();
        object([
            ("rule", self.rule.clone().into()),
            ("level", level.into()),
            ("title", self.title.clone().into()),
            ("file", self.file.clone().into()),
            ("line", self.line.into()),
            ("area", self.area.clone().into()),
            ("frame", self.frame.map(|frame| frame as f64).into()),
            ("found", self.found.clone().into()),
            ("limit", self.limit.clone().into()),
            ("evidence", evidence(&self.evidence)),
            ("measured_in", measured_in.into()),
            ("why", self.why.clone().into()),
            ("fixes", fixes.into()),
            ("again", self.again.clone().into()),
        ])
    }
}

/// The whole answer of one command.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub command: String,
    exit: Exit,
    /// Why the command stopped, when it did.
    message: Option<String>,
    /// Plain lines for a person. JSON readers get `facts` instead.
    pub text: Vec<String>,
    /// Named results for programs, in order.
    pub facts: Vec<(String, Value)>,
    pub findings: Vec<Finding>,
    /// What this command did not look at. Say it every time.
    pub not_checked: Vec<String>,
}

impl Report {
    pub fn new(command: &str) -> Self {
        Self {
            command: command.into(),
            exit: Exit::Passed,
            message: None,
            text: Vec::new(),
            facts: Vec::new(),
            findings: Vec::new(),
            not_checked: Vec::new(),
        }
    }

    /// A command that could not do its work, and the reason.
    pub fn stopped(command: &str, exit: Exit, message: impl Into<String>) -> Self {
        let mut report = Self::new(command);
        report.stop(exit, message);
        report
    }

    /// Note why the work failed. The first reason for the worst result is kept.
    pub fn stop(&mut self, exit: Exit, message: impl Into<String>) {
        if exit > self.exit || self.message.is_none() {
            self.message = Some(message.into());
        }
        self.exit = self.exit.max(exit);
    }

    /// The result so far. Any finding at [`Level::Error`] is a broken rule.
    pub fn exit(&self) -> Exit {
        let broke = self.findings.iter().any(|f| f.level == Level::Error);
        self.exit
            .max(if broke { Exit::Broke } else { Exit::Passed })
    }

    /// The text for a person: results, findings and what was not checked.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for line in &self.text {
            let _ = writeln!(out, "{line}");
        }
        for finding in &self.findings {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&finding.text());
        }
        if !self.not_checked.is_empty() {
            let _ = writeln!(out, "\nNot checked: {}", self.not_checked.join("; "));
        }
        out
    }

    /// The same answer as one object.
    pub fn to_json(&self) -> Value {
        let findings: Vec<Value> = self.findings.iter().map(Finding::json).collect();
        object([
            ("t4", 1u32.into()),
            ("command", self.command.clone().into()),
            ("exit", (self.exit() as u32).into()),
            ("result", self.exit().words().into()),
            ("message", self.message.clone().into()),
            ("facts", Value::Object(self.facts.clone())),
            ("findings", findings.into()),
            ("not_checked", self.not_checked.clone().into()),
        ])
    }

    /// Print the answer. With `json`, standard output gets one object and
    /// nothing else. Otherwise the reason for stopping goes to standard error.
    pub fn print(&self, json: bool) -> ExitCode {
        use std::io::Write;
        let answer = if json {
            format!("{}\n", self.to_json())
        } else {
            self.to_text()
        };
        // A reader that closes the pipe early is not a reason to crash.
        let _ = std::io::stdout().write_all(answer.as_bytes());
        if let (false, Some(message)) = (json, &self.message) {
            eprintln!("{}: {message}", self.command);
        }
        self.exit().into()
    }
}

#[cfg(test)]
mod tests {
    use super::super::json::parse;
    use super::*;

    fn crowded() -> Finding {
        Finding {
            rule: "kit.sprite-line".into(),
            title: "Too many sprites on one line".into(),
            file: Some("art/wick.png".into()),
            area: Some("line 120, scene shelter".into()),
            frame: Some(430),
            found: Some("11 sprites".into()),
            limit: Some("10".into()),
            evidence: Some(Evidence::Measured("the emulator".into())),
            why: Some("The eleventh sprite is not drawn on that line.".into()),
            fixes: vec![
                Fix {
                    text: "Move the spark up 2 pixels. Line 120 drops to 10.".into(),
                    evidence: Some(Evidence::Calculated),
                },
                Fix {
                    text: "Draw the lamp post as background.".into(),
                    evidence: None,
                },
            ],
            again: Some("cargo t4 run --until 430".into()),
            ..Finding::default()
        }
    }

    #[test]
    fn a_finding_reads_like_the_plan() {
        let want = "\
kit.sprite-line  Too many sprites on one line
  Where   frame 430, line 120, scene shelter, art/wick.png
  Found   11 sprites   Limit 10   measured in the emulator
  Shows   The eleventh sprite is not drawn on that line.
  Fix 1   Move the spark up 2 pixels. Line 120 drops to 10.  calculated
  Fix 2   Draw the lamp post as background.  Try this, saving not worked out.
  Again   cargo t4 run --until 430
";
        assert_eq!(crowded().text(), want);
    }

    #[test]
    fn json_has_every_field_even_when_empty() {
        let mut report = Report::new("run");
        report.findings.push(crowded());
        report.not_checked.push("real hardware".into());
        let json = parse(&report.to_json().to_string()).unwrap();
        assert_eq!(json.get("exit").unwrap().as_i64(), Some(1));
        let finding = &json.get("findings").unwrap().as_list().unwrap()[0];
        for name in [
            "rule", "level", "file", "line", "area", "frame", "found", "limit", "evidence", "why",
            "fixes", "again",
        ] {
            assert!(finding.get(name).is_some(), "{name}");
        }
        assert_eq!(finding.get("line"), Some(&Value::Null));
        assert_eq!(finding.get("evidence").unwrap().as_str(), Some("measured"));
    }

    #[test]
    fn the_worst_result_wins() {
        let mut report = Report::new("test");
        assert_eq!(report.exit(), Exit::Passed);
        report.findings.push(Finding {
            level: Level::Warning,
            ..crowded()
        });
        assert_eq!(report.exit(), Exit::Passed);
        report.findings.push(crowded());
        assert_eq!(report.exit(), Exit::Broke);
        report.stop(Exit::Missing, "no emulator");
        report.stop(Exit::Broke, "a later, smaller problem");
        assert_eq!(report.exit(), Exit::Missing);
        assert_eq!(
            report.to_json().get("message").unwrap().as_str(),
            Some("no emulator")
        );
        assert_eq!(
            [
                Exit::Passed,
                Exit::Broke,
                Exit::Usage,
                Exit::Missing,
                Exit::Fault
            ]
            .map(|e| e as u8),
            [0, 1, 2, 3, 4]
        );
    }
}
