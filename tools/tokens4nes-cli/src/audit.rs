//! Pure-Rust driver for the 6502 language-rule auditor (tools/audit/auditor.s under sim65)
//! and repository hygiene checker.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn walk_files(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("failed to read {}: {}", dir.display(), e))?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            walk_files(root, &p, out)?;
        } else if p.is_file() {
            let rel = p
                .strip_prefix(root)
                .map_err(|e| format!("strip_prefix error: {}", e))?
                .to_string_lossy()
                .replace('\\', "/");
            out.push(rel);
        }
    }
    Ok(())
}

/// A starter is a whole project to copy, so it also holds pictures, routes and
/// settings. Everything else in it is judged like `src/`, which lets in
/// assembly and nothing more. What a maker built there is not ours to judge.
fn is_starter_source(file: &str) -> bool {
    const DATA: [&str; 6] = [".png", ".px", ".t4", ".route", ".cfg", "/.gitignore"];
    !file.contains("/build/") && !DATA.iter().any(|end| file.ends_with(end))
}

fn git_ls_files(repo_root: &Path) -> Result<Vec<String>, String> {
    let out = Command::new("git")
        .current_dir(repo_root)
        .args(["ls-files"])
        .output()
        .map_err(|e| format!("failed to run git ls-files: {}", e))?;
    if !out.status.success() {
        return Err("git ls-files failed".to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect())
}

pub fn run_6502_audit(repo_root: &Path) -> Result<(), String> {
    let build_dir = repo_root.join("build");
    fs::create_dir_all(&build_dir).map_err(|e| format!("mkdir build failed: {}", e))?;
    let auditor_s = repo_root.join("tools/audit/auditor.s");
    let auditor_cfg = repo_root.join("cfg/sim65_raw.cfg");
    let auditor_o = build_dir.join("auditor.o");
    let auditor_sim = build_dir.join("auditor.sim");

    let st = Command::new("ca65")
        .current_dir(repo_root)
        .args(["-t", "none"])
        .arg(&auditor_s)
        .arg("-o")
        .arg(&auditor_o)
        .status()
        .map_err(|e| format!("failed to invoke ca65: {}", e))?;
    if !st.success() {
        return Err("ca65 failed on auditor.s".to_string());
    }
    let st = Command::new("ld65")
        .current_dir(repo_root)
        .arg("-C")
        .arg(&auditor_cfg)
        .arg(&auditor_o)
        .arg("-o")
        .arg(&auditor_sim)
        .status()
        .map_err(|e| format!("failed to invoke ld65: {}", e))?;
    if !st.success() {
        return Err("ld65 failed on auditor.s".to_string());
    }

    let mut src_files = Vec::new();
    walk_files(repo_root, &repo_root.join("src"), &mut src_files)?;
    walk_files(repo_root, &repo_root.join("examples"), &mut src_files)?;
    let mut starters = Vec::new();
    walk_files(repo_root, &repo_root.join("starters"), &mut starters)?;
    src_files.extend(starters.into_iter().filter(|file| is_starter_source(file)));
    let git_files = git_ls_files(repo_root)?;

    let mut manifest = String::new();
    for p in &src_files {
        manifest.push_str(&format!("SRC {}\n", p));
    }
    for p in &git_files {
        manifest.push_str(&format!("GIT {}\n", p));
    }
    let manifest_path = build_dir.join("audit_repo.manifest");
    fs::write(&manifest_path, &manifest).map_err(|e| format!("write manifest failed: {}", e))?;

    let res = Command::new("sim65")
        .current_dir(repo_root)
        .args(["-c"])
        .arg(&auditor_sim)
        .arg(&manifest_path)
        .output()
        .map_err(|e| format!("failed to invoke sim65: {}", e))?;
    let stdout = String::from_utf8_lossy(&res.stdout);
    let stderr = String::from_utf8_lossy(&res.stderr);
    print!("{}", stdout);
    if !res.status.success() {
        return Err(format!("6502 auditor FAILED:\n{}{}", stdout, stderr));
    }
    println!(
        "Repository audit PASSED (scanned {} src/examples/starters files, {} git files).",
        src_files.len(),
        git_files.len()
    );

    // 6 planted-violation self-tests
    println!("Running 6 planted-violation self-tests under sim65...");
    let tmp_dir = build_dir.join("audit_selftest");
    if tmp_dir.exists() {
        let _ = fs::remove_dir_all(&tmp_dir);
    }
    fs::create_dir_all(&tmp_dir).map_err(|e| format!("mkdir audit_selftest failed: {}", e))?;

    let cases: [(&str, &str, &str, &str, &str); 6] = [
        ("R1_non_asm", "evil.c", "int main() { return 0; }\n", "SRC {path}\n", "[R1]"),
        ("R2_cc65_runtime", "bad_rt.s", ".import pushax\nlda #0\nrts\n", "SRC {path}\n", "[R2]"),
        ("R3_bad_incbin", "bad_inc.s", ".incbin \"thirdparty/stolen_kernel.bin\"\n", "SRC {path}\n", "[R3]"),
        ("R4_fpga_reg", "bad_hw.s", "; comment mentioning $5500 is fine\nlda $5500\nrts\n", "SRC {path}\n", "[R4]"),
        ("R4_reserved_mmc5", "reserved.s", "sta $5016\nrts\n", "SRC {path}\n", "[R4]"),
        ("R5_tracked_bin", "dummy.s", "lda #0\n", "GIT models/stories260K.bin\n", "[R5]"),
    ];

    let mut selftest_err: Option<String> = None;
    for (name, fname, content, tpl, tag) in cases {
        let fpath = tmp_dir.join(fname);
        fs::write(&fpath, content).map_err(|e| format!("write {}: {}", fname, e))?;
        let rel = fpath
            .strip_prefix(repo_root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let mpath = tmp_dir.join(format!("{}.manifest", name));
        fs::write(&mpath, tpl.replace("{path}", &rel))
            .map_err(|e| format!("write {}: {}", mpath.display(), e))?;
        let r = Command::new("sim65")
            .current_dir(repo_root)
            .args(["-c"])
            .arg(&auditor_sim)
            .arg(&mpath)
            .output()
            .map_err(|e| format!("sim65 selftest failed: {}", e))?;
        let combined = format!(
            "{}{}",
            String::from_utf8_lossy(&r.stdout),
            String::from_utf8_lossy(&r.stderr)
        );
        if r.status.success() || !combined.contains(tag) {
            selftest_err = Some(format!(
                "planted self-test {} failed to catch {}:\n{}",
                name, tag, combined
            ));
            break;
        }
        println!("  [OK] planted violation caught: {} -> {}", name, tag);
    }
    let _ = fs::remove_dir_all(&tmp_dir);
    if let Some(e) = selftest_err {
        return Err(e);
    }
    println!("All 6 planted-violation self-tests PASSED.");
    Ok(())
}

fn has_emoji(s: &str) -> bool {
    s.chars().any(|ch| {
        let cp = ch as u32;
        (0x1F300..=0x1FAFF).contains(&cp)
            || (0x2600..=0x27BF).contains(&cp)
            || (0xFE00..=0xFE0F).contains(&cp)
    })
}

// Match repository-root tool paths in prose, code samples and Markdown links.
// A slash inside a URL remains part of the token, so remote paths stay remote.
fn missing_tool_paths(tracked: &[String], markdown: &str) -> Vec<String> {
    let mut missing = Vec::new();
    let mut history_level = None;
    for (i, line) in markdown.lines().enumerate() {
        let level = line.bytes().take_while(|&b| b == b'#').count();
        if level > 0 && line[level..].starts_with(' ') {
            if history_level.is_some_and(|parent| level <= parent) {
                history_level = None;
            }
            if line[level..]
                .trim()
                .to_ascii_lowercase()
                .starts_with("historical ")
            {
                history_level = Some(level);
            }
        }
        if history_level.is_some() {
            continue;
        }
        for token in line.split(|c: char| !(c.is_ascii_alphanumeric() || "/._-".contains(c))) {
            let path = token.trim_end_matches('.');
            if !(path.starts_with("tools/") || path.starts_with("test/")) {
                continue;
            }
            let directory = format!("{}/", path.trim_end_matches('/'));
            if !tracked.iter().any(|file| file == path || file.starts_with(&directory)) {
                missing.push(format!("line {} references missing {}", i + 1, path));
            }
        }
    }
    missing
}

pub fn run_hygiene_check(repo_root: &Path) -> Result<(), String> {
    let forbidden_exts = [
        "bin",
        "pt",
        "gguf",
        "safetensors",
        "nes",
        "fds",
        "rom",
        "unf",
        "dsk",
        "sav",
        "ppm",
        "py",
    ];
    let text_exts = [
        "md", "s", "inc", "cfg", "c", "h", "lua", "yml", "yaml", "txt", "rs", "toml",
    ];
    let tracked = git_ls_files(repo_root)?;
    let mut errors = Vec::new();

    for rel in &tracked {
        let p = Path::new(rel);
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        if forbidden_exts.contains(&ext.as_str()) {
            errors.push(format!("Forbidden binary tracked in git: {}", rel));
            continue;
        }
        // Host code is Rust only. The one exception is the generic MesenCE driver,
        // because MesenCE can only be scripted in Lua.
        let script_exts = [
            "sh", "bash", "zsh", "fish", "ps1", "bat", "cmd", "js", "mjs", "cjs", "ts", "pl", "rb",
            "awk", "sed", "lua", "mk",
        ];
        let make_file = p.file_name().is_some_and(|n| n == "Makefile" || n == "makefile");
        if (script_exts.contains(&ext.as_str()) || make_file) && rel != "test/emu/mesen_driver.lua" {
            errors.push(format!("Non-Rust host script tracked in git: {}", rel));
            continue;
        }
        if !text_exts.contains(&ext.as_str()) {
            continue;
        }
        let full = repo_root.join(p);
        if !full.exists() {
            continue;
        }
        let content = fs::read_to_string(&full).map_err(|e| format!("{}: {}", rel, e))?;
        if ext == "md" {
            errors.extend(
                missing_tool_paths(&tracked, &content)
                    .into_iter()
                    .map(|msg| format!("{}: {}", rel, msg)),
            );
        }
        if content.contains('\u{2014}') {
            errors.push(format!("Em dash found in {}", rel));
        }
        if content.contains('\u{2013}') {
            errors.push(format!("En dash found in {}", rel));
        }
        if has_emoji(&content) {
            errors.push(format!("Emoji character found in {}", rel));
        }
        if rel.starts_with(".github/workflows/") && content.contains("cancel-in-progress: true") {
            errors.push(format!("Forbidden cancel-in-progress: true in {}", rel));
        }
    }
    errors.extend(ci_policy_errors(repo_root, &tracked));
    errors.extend(shared_file_errors(repo_root));

    if !errors.is_empty() {
        return Err(format!("HYGIENE FAIL:\n  {}", errors.join("\n  ")));
    }
    println!(
        "Repository hygiene PASSED ({} tracked files checked, pure Rust).",
        tracked.len()
    );
    Ok(())
}

/// Files shared with the other Tokens4 kits match `shared/sources.tsv` (#179).
fn shared_file_errors(repo_root: &Path) -> Vec<String> {
    use crate::t4::shelf::{paths::Project, sources};
    match Project::open(repo_root).and_then(|kit| sources::check(&kit)) {
        Ok(findings) => findings.into_iter().map(|f| format!("{}: {}", f.rule, f.title)).collect(),
        Err(problem) => vec![problem],
    }
}

/// CI hardening rules (#110): every workflow action is pinned to a full commit
/// SHA with its release in a comment, every job has a timeout, Dependabot keeps
/// both lockfiles and the actions current, and every cargo command in ci.rs and
/// the `cargo t4n` alias runs with `--locked`.
fn ci_policy_errors(repo_root: &Path, tracked: &[String]) -> Vec<String> {
    let read = |rel: &str| fs::read_to_string(repo_root.join(rel)).unwrap_or_default();
    let mut errors = Vec::new();
    for rel in tracked.iter().filter(|r| r.starts_with(".github/workflows/")) {
        errors.extend(workflow_policy_errors(&read(rel)).into_iter().map(|e| format!("{rel}: {e}")));
    }
    let dependabot = ".github/dependabot.yml";
    if !tracked.iter().any(|r| r == dependabot) {
        errors.push(format!("{dependabot} is missing"));
    }
    let text = read(dependabot);
    for want in ["directory: /tools/tokens4nes-cli", "directory: /tools/mesen-wav-shim", "package-ecosystem: github-actions"] {
        if !text.contains(want) {
            errors.push(format!("{dependabot} does not cover {want}"));
        }
    }
    let alias = read(".cargo/config.toml");
    for name in ["t4n", "t4"] {
        if !alias.lines().any(|l| l.starts_with(&format!("{name} = \"run --locked "))) {
            errors.push(format!(".cargo/config.toml: the {name} alias must be a string starting with run --locked"));
        }
    }
    for (n, line) in read("tools/tokens4nes-cli/src/ci.rs").lines().enumerate() {
        if line.contains("tool(&cargo(), &[\"") && !line.contains("\"--version\"") && !line.contains("\"--locked\"") {
            errors.push(format!("tools/tokens4nes-cli/src/ci.rs:{}: cargo command without --locked", n + 1));
        }
    }
    errors
}

fn workflow_policy_errors(text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let Some(rest) = line.trim_start().trim_start_matches("- ").strip_prefix("uses: ") else { continue };
        let (action, comment) = rest.split_once(" # ").unwrap_or((rest, ""));
        let sha = action.rsplit_once('@').map_or("", |(_, s)| s);
        let pinned = sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase());
        if !pinned || !comment.starts_with('v') {
            errors.push(format!("line {}: pin {action} to a full commit SHA with its release as # vX.Y.Z", n + 1));
        }
    }
    let jobs = text.lines().filter(|l| l.trim_start().starts_with("runs-on:")).count();
    let timeouts = text.lines().filter(|l| l.trim_start().starts_with("timeout-minutes:")).count();
    if timeouts < jobs {
        errors.push(format!("{jobs} jobs but only {timeouts} timeout-minutes"));
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_in_a_starter_is_audited_and_its_art_is_not() {
        for file in ["main.s", "art/evil.c", "lib/fast.o", "font.inc", "run.sh", "data.bin"] {
            assert!(super::is_starter_source(&format!("starters/kite_hill/{file}")), "{file}");
        }
        for file in ["art/hill.png", "game.t4", "tests/a.route", "game.cfg", ".gitignore", "build/main.o"] {
            assert!(!super::is_starter_source(&format!("starters/kite_hill/{file}")), "{file}");
        }
    }

    #[test]
    fn workflow_actions_need_sha_pins_and_jobs_need_timeouts() {
        let good = "jobs:\n  a:\n    runs-on: x\n    timeout-minutes: 5\n    steps:\n      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1\n";
        assert!(workflow_policy_errors(good).is_empty());
        let tag = good.replace("3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1", "v7");
        assert_eq!(workflow_policy_errors(&tag).len(), 1);
        let no_comment = good.replace(" # v7.0.1", "");
        assert_eq!(workflow_policy_errors(&no_comment).len(), 1);
        let no_timeout = good.replace("    timeout-minutes: 5\n", "");
        assert!(workflow_policy_errors(&no_timeout)[0].contains("timeout-minutes"));
    }

    #[test]
    fn reports_missing_current_tool_paths() {
        let tracked = vec!["tools/tokens4nes-cli/Cargo.toml".to_string()];
        let doc = "Use `tools/tokens4nes-cli/Cargo.toml`.\n## Historical tooling\n`tools/old/tool`\n## Commands\nrun tools/missing.py.";
        assert_eq!(
            missing_tool_paths(&tracked, doc),
            ["line 5 references missing tools/missing.py"]
        );
        assert!(missing_tool_paths(&tracked, "Use `tools/tokens4nes-cli/`.").is_empty());
        assert_eq!(
            missing_tool_paths(&tracked, "tools/../README.md tools/tokens4nes-cli/target/local"),
            [
                "line 1 references missing tools/../README.md",
                "line 1 references missing tools/tokens4nes-cli/target/local"
            ]
        );
    }
}
