//! `cargo t4` as a maker or a script sees it: exit codes and output.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn t4(words: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tokens4nes-cli"));
    command.arg("t4").args(words);
    command
}

fn run(command: &mut Command) -> (i32, Output) {
    let output = command.output().unwrap();
    (output.status.code().unwrap(), output)
}

/// The one object on standard output. Anything more or less is a failure.
fn only_object(output: &Output) -> Value {
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(value.is_object());
    assert!(output.stderr.is_empty(), "{output:?}");
    value
}

#[test]
fn doctor_without_the_assembler_exits_3_with_one_object() {
    let (code, output) = run(t4(&["doctor", "--json"]).env("PATH", ""));
    let report = only_object(&output);
    assert_eq!(code, 3);
    assert_eq!(report["exit"], 3);
    assert_eq!(report["command"], "doctor");
    assert!(report["message"].as_str().unwrap().contains("ca65"));
    assert_eq!(report["facts"]["tools"][0]["version"], Value::Null);

    let (code, output) = run(t4(&["doctor"]).env("PATH", ""));
    assert_eq!(code, 3);
    assert!(String::from_utf8_lossy(&output.stdout).contains("not installed"));
    assert!(String::from_utf8_lossy(&output.stderr).contains("Install cc65"));
}

#[test]
fn doctor_here_passes_when_the_assembler_is_installed() {
    let (code, output) = run(&mut t4(&["--json", "doctor"]));
    let report = only_object(&output);
    assert_eq!(report["facts"]["shared_files_match"], true, "{report}");
    let tools = report["facts"]["tools"].as_array().unwrap();
    let complete = tools
        .iter()
        .all(|tool| tool["needed"] == false || tool["version"].is_string());
    assert_eq!(code, if complete { 0 } else { 3 });
    assert!(!report["not_checked"].as_array().unwrap().is_empty());
}

#[test]
fn unbuilt_and_unknown_verbs_exit_2() {
    let (code, output) = run(&mut t4(&["help", "--json"]));
    assert_eq!(code, 0);
    let help = only_object(&output);
    let commands = help["facts"]["commands"].as_array().unwrap();
    assert_eq!(commands.len(), 14);
    for command in commands.iter().filter(|c| c["built"] == false) {
        let name = command["name"].as_str().unwrap();
        let (code, output) = run(&mut t4(&[name]));
        assert_eq!(code, 2, "{name}");
        assert!(output.stdout.is_empty(), "{name}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("not built yet"));
    }
    for words in [
        &["dance"][..],
        &["doctor", "--fast"],
        &["doctor", "--take"],
        &["doctor", "--shelf"],
        &["doctor", "--shelf", "--take"],
        &["doctor", "--shelf", "no/such/folder"],
    ] {
        let (code, output) = run(t4(words).arg("--json"));
        assert_eq!(code, 2, "{words:?}");
        assert_eq!(only_object(&output)["result"], "wrong use");
    }
}

/// A copy of this kit's shelf and list, in a folder of its own.
struct Kit(PathBuf);

impl Kit {
    fn new(name: &str) -> Self {
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let kit = std::env::temp_dir().join(format!("t4-test-{name}-{}", std::process::id()));
        let list = std::fs::read_to_string(here.join("shared/sources.tsv")).unwrap();
        let rows = list.lines().filter(|line| !line.starts_with('#'));
        let listed = rows.filter_map(|line| line.split('\t').next());
        for file in listed.chain(["shared/sources.tsv"]) {
            let to = kit.join(file);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::copy(here.join(file), to).unwrap();
        }
        Self(kit)
    }

    fn change(&self, file: &str, from: &str, to: &str) {
        let path = self.0.join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "{file} has no {from}");
        std::fs::write(path, text.replacen(from, to, 1)).unwrap();
    }

    fn rules(&self) -> Vec<String> {
        let cli = self.0.join("tools/tokens4nes-cli");
        let (code, output) = run(t4(&["doctor", "--json"]).env("CARGO_MANIFEST_DIR", cli));
        let report = only_object(&output);
        let findings = report["findings"].as_array().unwrap();
        // Exit 3 when the assembler is missing as well.
        assert_eq!(code == 0, findings.is_empty() && code != 3);
        let rule = |finding: &Value| finding["rule"].as_str().unwrap().to_string();
        findings.iter().map(rule).collect()
    }
}

impl Drop for Kit {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn doctor_finds_an_edited_shared_file_and_a_missing_reason() {
    const FILE: &str = "tools/tokens4nes-cli/src/t4/shelf/wav.rs";
    let kit = Kit::new("edited");
    assert!(kit.rules().is_empty());
    kit.change(FILE, "16-bit", "17-bit");
    assert_eq!(kit.rules(), ["shelf.edited"]);

    let kit = Kit::new("reason");
    kit.change(FILE, "16-bit", "17-bit");
    let commit = "0123456789abcdef0123456789abcdef01234567";
    let list = std::fs::read_to_string(kit.0.join("shared/sources.tsv")).unwrap();
    let row = list.lines().find(|line| line.starts_with(FILE)).unwrap();
    let copied = row.replace("\there\t", &format!("\t{commit}\t"));
    let changed = copied.replace("\tsame", "\tchanged");
    kit.change("shared/sources.tsv", row, &changed);
    assert_eq!(kit.rules(), ["shelf.no-reason"]);
    let explained = format!("{changed}\tour sound chip has 17 bits");
    kit.change("shared/sources.tsv", &changed, &explained);
    assert!(kit.rules().is_empty());
}
