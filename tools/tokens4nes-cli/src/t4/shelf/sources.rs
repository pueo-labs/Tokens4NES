//! Which files in a kit are copies, where they came from, and whether they
//! still match.
//!
//! `shared/sources.tsv` has one line for each file, with tabs between:
//! path, repository, commit, source path, Git blob ID, and `same` or `changed`
//! with a reason. The blob ID is always that of the source. The repository
//! that owns a file lists it too, with `here` in place of the commit, so that
//! an edit to an original is as visible as an edit to a copy.
//!
//! [`check`] works offline and looks only at the kit. [`compare`] and [`take`]
//! read another checkout on the same computer, and only what it has committed.

use super::hash::git_blob_id;
use super::paths::Project;
use super::report::{Exit, Finding, Fix};
use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::Path;
use std::process::Command;

pub const LIST: &str = "shared/sources.tsv";

/// One line of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// Line number in the list.
    pub line: usize,
    pub path: String,
    pub repository: String,
    /// The commit it was copied from, or `None` for an original.
    pub commit: Option<String>,
    pub source: String,
    pub blob: String,
    /// Why this copy differs from its source, when it does.
    pub changed: Option<String>,
}

fn finding(rule: &str, title: String, file: &str, line: Option<usize>, fix: &str) -> Finding {
    Finding {
        rule: rule.into(),
        title,
        file: Some(file.into()),
        line,
        fixes: vec![Fix {
            text: fix.into(),
            evidence: None,
        }],
        ..Finding::default()
    }
}

/// Read the list. Lines that cannot be read come back as findings.
pub fn parse(text: &str) -> (Vec<Row>, Vec<Finding>) {
    let mut rows: Vec<Row> = Vec::new();
    let mut findings = Vec::new();
    for (index, text) in text.lines().enumerate() {
        if text.starts_with('#') || text.trim().is_empty() {
            continue;
        }
        match parse_row(index + 1, text) {
            Ok(row) if rows.iter().any(|other| other.path == row.path) => {
                let title = format!("{} is listed twice", row.path);
                let fix = "Keep one of the two lines.";
                findings.push(finding("shelf.list", title, LIST, Some(row.line), fix));
            }
            Ok(row) => rows.push(row),
            Err((rule, title, fix)) => {
                findings.push(finding(rule, title, LIST, Some(index + 1), fix));
            }
        }
    }
    (rows, findings)
}

type Trouble = (&'static str, String, &'static str);

fn parse_row(line: usize, text: &str) -> Result<Row, Trouble> {
    const FORM: &str = "Write: path, repository, commit, source path, blob ID, same or changed, and the reason for a change, with one tab between.";
    let broken = |title: &str| ("shelf.list", title.to_string(), FORM);
    let fields: Vec<&str> = text.split('\t').collect();
    let (&[path, repository, commit, source, blob, state], reason) =
        fields.split_first_chunk().ok_or(broken("too few fields"))?;
    let reason = match reason {
        [] => "",
        [reason] => reason.trim(),
        _ => return Err(broken("too many fields")),
    };
    let id = |text: &str| {
        text.len() == 40 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    };
    if !id(blob) {
        return Err(broken("the blob ID must be 40 lower-case hex digits"));
    }
    if commit != "here" && !id(commit) {
        return Err(broken(
            "the commit must be 40 lower-case hex digits, or the word here",
        ));
    }
    if path.is_empty() || source.is_empty() || repository.is_empty() {
        return Err(broken("a path or the repository is missing"));
    }
    let changed = match (state, reason) {
        ("same", "") => None,
        ("same", _) => return Err(broken("a file that is the same needs no reason")),
        ("changed", "") => {
            return Err((
                "shelf.no-reason",
                format!("{path} is marked changed without a reason"),
                "Say why this kit needs its own version, or take the original back.",
            ));
        }
        ("changed", reason) => Some(reason.to_string()),
        _ => return Err(broken("the state must be same or changed")),
    };
    if commit == "here" && (path != source || changed.is_some()) {
        return Err(broken("an original is its own source and is the same"));
    }
    Ok(Row {
        line,
        path: path.into(),
        repository: repository.into(),
        commit: (commit != "here").then(|| commit.into()),
        source: source.into(),
        blob: blob.into(),
        changed,
    })
}

/// Check every listed file of the kit against its blob ID. Offline.
pub fn check(kit: &Project) -> Result<Vec<Finding>, String> {
    Ok(read(kit)?.1)
}

/// The rows of a kit's list, and everything wrong with them or their files.
fn read(kit: &Project) -> Result<(Vec<Row>, Vec<Finding>), String> {
    let (rows, mut findings) = parse(&kit.read_text(LIST)?);
    findings.extend(rows.iter().filter_map(|row| check_file(kit, row)));
    Ok((rows, findings))
}

fn check_file(kit: &Project, row: &Row) -> Option<Finding> {
    let here = Some(row.line);
    let bytes = match kit.read(&row.path) {
        Ok(bytes) => bytes,
        Err(problem) => {
            let fix = "Put the file back, or remove its line.";
            return Some(finding("shelf.missing", problem, LIST, here, fix));
        }
    };
    let found = git_blob_id(&bytes);
    let path = &row.path;
    if row.changed.is_some() {
        return (found == row.blob).then(|| {
            let title = format!("{path} is marked changed, but it equals its source");
            let fix = "Mark it same and remove the reason.";
            finding("shelf.not-changed", title, LIST, here, fix)
        });
    }
    if found == row.blob {
        return None;
    }
    let (title, fix) = if only_line_endings_differ(&bytes, &row.blob) {
        (
            format!("{path} has Windows line endings"),
            "Put `* text=auto eol=lf` in .gitattributes and check the file out again.",
        )
    } else if row.commit.is_some() {
        (
            format!("{path} was edited, but it is marked as the same as its source"),
            "Undo the edit, or mark the line changed and give the reason.",
        )
    } else {
        (
            format!("{path} was edited, and its line still has the old blob ID"),
            "Every kit copies this file. If the edit is meant, put the found ID in the list.",
        )
    };
    Some(Finding {
        found: Some(found),
        limit: Some(row.blob.clone()),
        ..finding("shelf.edited", title, path, None, fix)
    })
}

fn only_line_endings_differ(bytes: &[u8], blob: &str) -> bool {
    let unix: Vec<u8> = (0..bytes.len())
        .filter(|&i| !bytes[i..].starts_with(b"\r\n"))
        .map(|i| bytes[i])
        .collect();
    git_blob_id(&unix) == blob
}

/// How one original in the other checkout relates to this kit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Current,
    /// The original has moved on. `take` brings the new version.
    Behind,
    /// The original has moved on, and this kit has its own version. A person
    /// has to bring the two together.
    BehindChanged(String),
    /// This kit does not have the file yet.
    New,
    /// This kit lists it, and the other checkout no longer offers it.
    Gone,
}

/// A file as [`compare`] found it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    /// Where the file is, or would go, in this kit.
    pub path: String,
    pub source: String,
    pub state: State,
}

/// Why comparing stopped, as an exit code and a message.
pub type Stop = (Exit, String);

fn wrong(text: impl Into<String>) -> Stop {
    (Exit::Usage, text.into())
}

/// The committed state of another checkout.
struct Other<'a> {
    folder: &'a Path,
    commit: String,
    repository: String,
    originals: Vec<Row>,
}

impl<'a> Other<'a> {
    fn open(folder: &'a Path) -> Result<Self, Stop> {
        let commit = git(folder, &["rev-parse", "--verify", "HEAD^{commit}"])?;
        let mut other = Self {
            folder,
            commit: String::from_utf8_lossy(&commit).trim().to_string(),
            repository: String::new(),
            originals: Vec::new(),
        };
        let list = String::from_utf8_lossy(&other.file(LIST)?).into_owned();
        other.originals = parse(&list).0;
        other.originals.retain(|row| row.commit.is_none());
        let Some(first) = other.originals.first() else {
            let folder = folder.display();
            return Err(wrong(format!("{folder} lists no originals to copy")));
        };
        other.repository = first.repository.clone();
        Ok(other)
    }

    fn file(&self, path: &str) -> Result<Vec<u8>, Stop> {
        git(
            self.folder,
            &["cat-file", "blob", &format!("{}:{path}", self.commit)],
        )
    }
}

fn git(folder: &Path, arguments: &[&str]) -> Result<Vec<u8>, Stop> {
    let run = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(arguments)
        // Set inside a Git hook, and they would win over the folder.
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output();
    match run {
        Ok(output) if output.status.success() => Ok(output.stdout),
        Ok(output) => {
            let why = String::from_utf8_lossy(&output.stderr);
            let why = why.lines().next().unwrap_or("git failed").trim();
            Err(wrong(format!("cannot read {}: {why}", folder.display())))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Err((
            Exit::Missing,
            "this needs git, which is not installed".into(),
        )),
        Err(e) => Err((Exit::Fault, format!("cannot start git: {e}"))),
    }
}

/// Compare this kit's copies with the originals in another checkout.
pub fn compare(kit: &Project, other: &Path) -> Result<Vec<Status>, Stop> {
    let (rows, _) = read(kit).map_err(wrong)?;
    statuses(&rows, &Other::open(other)?)
}

fn statuses(rows: &[Row], other: &Other) -> Result<Vec<Status>, Stop> {
    let ours: Vec<&Row> = rows
        .iter()
        .filter(|row| row.repository == other.repository)
        .collect();
    if ours.iter().any(|row| row.commit.is_none()) {
        return Err(wrong(
            "this kit owns these originals. Run this in a kit that copies them",
        ));
    }
    let mut out = Vec::new();
    for original in &other.originals {
        let row = ours.iter().find(|row| row.source == original.source);
        let state = match row {
            None => State::New,
            Some(row) if row.blob == original.blob => State::Current,
            Some(row) => match &row.changed {
                None => State::Behind,
                Some(reason) => State::BehindChanged(reason.clone()),
            },
        };
        let path = match row {
            Some(row) => row.path.clone(),
            None => beside(&ours, &original.source).unwrap_or_default(),
        };
        out.push(Status {
            path,
            source: original.source.clone(),
            state,
        });
    }
    let offered: HashSet<&str> = other.originals.iter().map(|o| o.source.as_str()).collect();
    for row in ours {
        if !offered.contains(row.source.as_str()) {
            out.push(Status {
                path: row.path.clone(),
                source: row.source.clone(),
                state: State::Gone,
            });
        }
    }
    Ok(out)
}

/// A new file goes where its neighbours went.
fn beside(ours: &[&Row], source: &str) -> Option<String> {
    let (folder, name) = source.rsplit_once('/')?;
    ours.iter().find_map(|row| {
        let (theirs, _) = row.source.rsplit_once('/')?;
        let (here, _) = row.path.rsplit_once('/')?;
        (theirs == folder).then(|| format!("{here}/{name}"))
    })
}

/// Copy every file that is behind or new, and bring the list up to date.
/// Files marked `changed` are left alone. Nothing is copied while a file here
/// disagrees with its line, because that edit would be lost.
pub fn take(kit: &Project, other: &Path) -> Result<Vec<Status>, Stop> {
    let (rows, findings) = read(kit).map_err(wrong)?;
    if let Some(first) = findings.first() {
        let title = &first.title;
        return Err((
            Exit::Broke,
            format!("nothing was copied. First fix: {title}"),
        ));
    }
    let other = Other::open(other)?;
    let mut all = statuses(&rows, &other)?;
    all.retain(|status| matches!(status.state, State::Behind | State::New));

    let mut list: Vec<String> = kit
        .read_text(LIST)
        .map_err(wrong)?
        .lines()
        .map(Into::into)
        .collect();
    let mut files = Vec::new();
    for status in &all {
        let source = &status.source;
        if status.path.is_empty() {
            return Err(wrong(format!(
                "nothing was copied. {source} is new, and no listed file shows where it goes. Copy it by hand once"
            )));
        }
        let bytes = other.file(source)?;
        let blob = git_blob_id(&bytes);
        let original = other.originals.iter().find(|o| o.source == *source);
        if original.is_none_or(|original| original.blob != blob) {
            return Err(wrong(format!(
                "nothing was copied. {source} does not match its own line in {}",
                other.folder.display()
            )));
        }
        let (path, repository, commit) = (&status.path, &other.repository, &other.commit);
        let line = format!("{path}\t{repository}\t{commit}\t{source}\t{blob}\tsame");
        match rows.iter().find(|row| row.path == *path) {
            Some(row) => list[row.line - 1] = line,
            None if kit.path(path).is_ok_and(|path| path.exists()) => {
                return Err(wrong(format!(
                    "nothing was copied. {path} would be new, but a file is already there"
                )));
            }
            None => list.push(line),
        }
        files.push((path.as_str(), bytes));
    }
    if !files.is_empty() {
        files.push((LIST, (list.join("\n") + "\n").into_bytes()));
        let files: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
        kit.write_all(&files).map_err(|e| (Exit::Fault, e))?;
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::super::paths::Scratch;
    use super::*;

    const COMMIT: &str = "0123456789012345678901234567890123456789";

    /// A kit with one file, `a/one.rs`, and the list line that `state` ends.
    fn kit(contents: &str, state: &str) -> (Scratch, Project) {
        let scratch = Scratch::new().unwrap();
        let project = Project::open(scratch.path()).unwrap();
        project.write("a/one.rs", contents.as_bytes()).unwrap();
        let blob = git_blob_id(b"original\n");
        let row = format!("# a comment\na/one.rs\tus/kit\t{COMMIT}\tb/one.rs\t{blob}\t{state}\n");
        project.write(LIST, row.as_bytes()).unwrap();
        (scratch, project)
    }

    fn rules(kit: &Project) -> Vec<String> {
        check(kit).unwrap().into_iter().map(|f| f.rule).collect()
    }

    #[test]
    fn a_true_list_is_quiet() {
        assert!(rules(&kit("original\n", "same").1).is_empty());
        assert!(rules(&kit("ours\n", "changed\tour screen is taller").1).is_empty());
    }

    #[test]
    fn one_changed_byte_in_a_same_file_fails() {
        let (_scratch, project) = kit("originaL\n", "same");
        assert_eq!(rules(&project), ["shelf.edited"]);
        let (_scratch, project) = kit("original\r\n", "same");
        let findings = check(&project).unwrap();
        assert!(findings[0].title.contains("Windows line endings"));
    }

    #[test]
    fn a_change_without_a_reason_fails() {
        for state in ["changed", "changed\t", "changed\t  "] {
            assert_eq!(rules(&kit("ours\n", state).1), ["shelf.no-reason"]);
        }
        let (_scratch, project) = kit("original\n", "changed\tbecause");
        assert_eq!(rules(&project), ["shelf.not-changed"]);
    }

    #[test]
    fn a_missing_or_escaping_file_fails() {
        let (_scratch, project) = kit("original\n", "same");
        std::fs::remove_file(project.root().join("a/one.rs")).unwrap();
        assert_eq!(rules(&project), ["shelf.missing"]);
        let text = project.read_text(LIST).unwrap();
        let text = text.replace("a/one.rs", "../one.rs");
        project.write(LIST, text.as_bytes()).unwrap();
        assert_eq!(rules(&project), ["shelf.missing"]);
    }

    #[test]
    fn broken_lines_are_findings() {
        let blob = git_blob_id(b"x");
        let good = format!("a\tr\t{COMMIT}\tb\t{blob}\tsame");
        assert!(parse(&good).1.is_empty());
        for bad in [
            good.replace('\t', " "),
            good.replace("same", "maybe"),
            good.replace("same", "same\twhy"),
            good.replace("same", "changed\twhy\tmore"),
            good.replace(COMMIT, "main"),
            good.replace(COMMIT, "here"),
            good.replace(&blob, &blob.to_uppercase()),
            good.replace("a\t", "\t"),
            format!("{good}\n{good}"),
        ] {
            let (_, findings) = parse(&bad);
            assert_eq!(findings.len(), 1, "{bad}");
            assert_eq!(findings[0].rule, "shelf.list", "{bad}");
        }
    }

    /// A repository with originals in `b`, and a commit holding them.
    fn origin(files: &[(&str, &str)]) -> Option<(Scratch, Project)> {
        let scratch = Scratch::new().unwrap();
        let project = Project::open(scratch.path()).unwrap();
        git(scratch.path(), &["init", "-q"]).ok()?;
        commit(&project, files);
        Some((scratch, project))
    }

    fn commit(project: &Project, files: &[(&str, &str)]) -> String {
        let mut list = String::new();
        for (name, text) in files {
            project.write(name, text.as_bytes()).unwrap();
            let blob = git_blob_id(text.as_bytes());
            list += &format!("{name}\tus/kit\there\t{name}\t{blob}\tsame\n");
        }
        project.write(LIST, list.as_bytes()).unwrap();
        let folder = project.root();
        git(folder, &["add", "-A"]).unwrap();
        let config = [
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "-c",
            "commit.gpgsign=false",
        ];
        git(folder, &[&config[..], &["commit", "-qm", "x"]].concat()).unwrap();
        let id = git(folder, &["rev-parse", "HEAD"]).unwrap();
        String::from_utf8(id).unwrap().trim().into()
    }

    fn states(result: Result<Vec<Status>, Stop>) -> Vec<(String, State)> {
        result
            .unwrap()
            .into_iter()
            .map(|status| (status.path, status.state))
            .collect()
    }

    #[test]
    fn takes_what_is_behind_or_new_and_nothing_else() {
        let Some((_other_scratch, other)) = origin(&[("b/one.rs", "original\n")]) else {
            eprintln!("git is missing, so comparing checkouts was not tested");
            return;
        };
        let (_scratch, kit) = kit("original\n", "same");
        let current = [("a/one.rs".to_string(), State::Current)];
        assert_eq!(states(compare(&kit, other.root())), current);
        assert!(take(&kit, other.root()).unwrap().is_empty());

        // An edit that is not committed is not offered.
        other.write("b/one.rs", b"half done\n").unwrap();
        assert_eq!(states(compare(&kit, other.root())), current);

        let id = commit(&other, &[("b/one.rs", "better\n"), ("b/two.rs", "two\n")]);
        let behind = [
            ("a/one.rs".to_string(), State::Behind),
            ("a/two.rs".to_string(), State::New),
        ];
        assert_eq!(states(compare(&kit, other.root())), behind);
        assert_eq!(kit.read("a/one.rs").unwrap(), b"original\n");
        assert_eq!(states(take(&kit, other.root())), behind);
        assert_eq!(kit.read("a/one.rs").unwrap(), b"better\n");
        assert_eq!(kit.read("a/two.rs").unwrap(), b"two\n");
        let list = kit.read_text(LIST).unwrap();
        assert!(list.starts_with("# a comment\n"), "{list}");
        assert_eq!(list.matches(&id).count(), 2);
        assert!(rules(&kit).is_empty());

        commit(&other, &[("b/two.rs", "two\n")]);
        assert_eq!(
            states(compare(&kit, other.root())),
            [
                ("a/two.rs".to_string(), State::Current),
                ("a/one.rs".to_string(), State::Gone)
            ]
        );
        // The owner of the originals has nothing to take from itself.
        assert_eq!(compare(&other, other.root()).unwrap_err().0, Exit::Usage);
    }

    #[test]
    fn never_overwrites_work() {
        let Some((_other_scratch, other)) = origin(&[("b/one.rs", "better\n")]) else {
            return;
        };
        let (_scratch, edited) = kit("my edit\n", "same");
        assert_eq!(take(&edited, other.root()).unwrap_err().0, Exit::Broke);
        assert_eq!(edited.read("a/one.rs").unwrap(), b"my edit\n");

        let (_scratch, changed) = kit("ours\n", "changed\tour screen is taller");
        let status = states(compare(&changed, other.root()));
        assert!(matches!(&status[0].1, State::BehindChanged(why) if why.contains("taller")));
        assert!(take(&changed, other.root()).unwrap().is_empty());
        assert_eq!(changed.read("a/one.rs").unwrap(), b"ours\n");

        let (_scratch, kit) = kit("original\n", "same");
        commit(&other, &[("b/two.rs", "two\n")]);
        kit.write("a/two.rs", b"already mine\n").unwrap();
        assert_eq!(take(&kit, other.root()).unwrap_err().0, Exit::Usage);
        assert_eq!(kit.read("a/two.rs").unwrap(), b"already mine\n");
    }
}
