//! `tokens4nes-cli docs-links`: every relative link, anchor and image in the
//! project Markdown must resolve, without touching the network.
//!
//! Checked files: README.md, ROADMAP.md, PRINCIPLES.md, AGENTS.md,
//! CONTRIBUTING.md (when present) and every `docs/**/*.md`. Links come from
//! inline `[text](target)` and `![alt](target)`, reference definitions
//! `[label]: target`, and HTML `src`/`href` attributes, outside fenced code and
//! inline code. A relative target must name a tracked path (file or directory);
//! a `#fragment` on a Markdown target must match a heading slug of that file
//! under GitHub's rules, or an explicit `id`/`name` anchor. External targets are
//! not fetched but must be well-formed `https://` URLs.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

const ROOT_FILES: [&str; 5] = ["README.md", "ROADMAP.md", "PRINCIPLES.md", "AGENTS.md", "CONTRIBUTING.md"];

#[derive(Debug, PartialEq)]
pub struct Link {
    pub line: usize,
    pub target: String,
}

/// Lines outside fenced code blocks, as written.
fn prose_lines(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut fence: Option<String> = None;
    for (i, line) in text.lines().enumerate() {
        let t = line.trim_start();
        let marker: String = t.chars().take_while(|&c| c == '`' || c == '~').collect();
        if marker.len() >= 3 && marker.chars().all(|c| c == marker.chars().next().unwrap_or('`')) {
            match &fence {
                None => {
                    fence = Some(marker);
                    continue;
                }
                Some(open) if marker.starts_with(open.as_str()) && t[marker.len()..].trim().is_empty() => {
                    fence = None;
                    continue;
                }
                _ => {}
            }
        }
        if fence.is_some() {
            continue;
        }
        out.push((i + 1, line.to_string()));
    }
    out
}

fn strip_code_spans(line: &str) -> String {
    let b = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'`' {
            let run = b[i..].iter().take_while(|&&c| c == b'`').count();
            let ticks = &line[i..i + run];
            if let Some(end) = line[i + run..].find(ticks) {
                out.push_str(&" ".repeat(run * 2 + end));
                i += run * 2 + end;
                continue;
            }
            out.push_str(ticks);
            i += run;
            continue;
        }
        let ch = line[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// The destination of an inline link starting just after `](`, honouring
/// nested parentheses and `<...>` destinations.
fn destination(rest: &str) -> Option<String> {
    let rest = rest.trim_start();
    if let Some(r) = rest.strip_prefix('<') {
        return r.find('>').map(|e| r[..e].to_string());
    }
    let mut depth = 0usize;
    for (i, c) in rest.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return Some(rest[..i].split_whitespace().next().unwrap_or("").to_string()),
            ')' => depth -= 1,
            ' ' if depth == 0 => return Some(rest[..i].to_string()),
            _ => {}
        }
    }
    None
}

pub fn links(text: &str) -> Vec<Link> {
    let mut out = Vec::new();
    for (line, raw) in prose_lines(text) {
        let prose = strip_code_spans(&raw);
        let t = prose.trim_start();
        // Reference definition: [label]: target
        if t.starts_with('[')
            && !t.starts_with("[^")
            && let Some(end) = t.find("]:")
            && !t[..end].contains("](")
        {
            if let Some(target) = t[end + 2..].split_whitespace().next() {
                out.push(Link { line, target: target.trim_matches(['<', '>']).to_string() });
            }
            continue;
        }
        let mut rest = prose.as_str();
        while let Some(i) = rest.find("](") {
            let after = &rest[i + 2..];
            if let Some(target) = destination(after) {
                out.push(Link { line, target });
            }
            rest = after;
        }
        for attr in ["src=\"", "href=\""] {
            let mut rest = prose.as_str();
            while let Some(i) = rest.find(attr) {
                let v = &rest[i + attr.len()..];
                if let Some(end) = v.find('"') {
                    out.push(Link { line, target: v[..end].to_string() });
                }
                rest = v;
            }
        }
    }
    out
}

/// GitHub's heading anchor: lowercase, drop everything but letters, digits,
/// spaces, `-` and `_`, then spaces become `-`. Rendered text only: link
/// destinations, code ticks, emphasis stars and HTML tags are removed first.
pub fn slug(heading: &str) -> String {
    let mut text = String::new();
    let mut rest = heading;
    while let Some(i) = rest.find("](") {
        text.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        let close = destination(after).map(|d| after.find(&d).unwrap_or(0) + d.len()).unwrap_or(0);
        rest = after[close..].strip_prefix(')').unwrap_or(&after[close..]);
    }
    text.push_str(rest);
    let mut plain = String::new();
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if in_tag => {}
            _ => plain.push(c),
        }
    }
    plain
        .trim()
        .to_lowercase()
        .chars()
        .filter(|&c| c.is_alphanumeric() || c == ' ' || c == '-' || c == '_')
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// Every anchor a Markdown file defines: heading slugs with GitHub's `-1`, `-2`
/// suffixes for repeats, plus HTML `id` and `name` attributes.
pub fn anchors(text: &str) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    for (_, raw) in prose_lines(text) {
        let line = strip_code_spans(&raw);
        let t = raw.trim_start();
        let hashes = t.chars().take_while(|&c| c == '#').count();
        if (1..=6).contains(&hashes) && t[hashes..].starts_with(' ') {
            let heading = t[hashes..].trim().trim_end_matches('#').trim();
            let base = slug(heading);
            let mut name = base.clone();
            let mut n = 0;
            while seen.contains(&name) {
                n += 1;
                name = format!("{base}-{n}");
            }
            seen.insert(name);
        }
        for attr in ["id=\"", "name=\""] {
            let mut rest = line.as_str();
            while let Some(i) = rest.find(attr) {
                let v = &rest[i + attr.len()..];
                if let Some(end) = v.find('"') {
                    seen.insert(v[..end].to_string());
                }
                rest = v;
            }
        }
    }
    seen
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(hex) = s.get(i + 1..i + 3)
            && let Ok(v) = u8::from_str_radix(hex, 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn https_ok(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty()
        && host.contains('.')
        && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == ':')
        && !url.chars().any(|c| c.is_whitespace() || c == '<' || c == '>' || c == '"')
}

/// Lexically resolve `target` against `dir` inside `root`; `None` if it leaves the repository.
fn resolve(root: &Path, dir: &Path, target: &str) -> Option<PathBuf> {
    let start = if let Some(abs) = target.strip_prefix('/') { root.join(abs) } else { dir.join(target) };
    let mut out = PathBuf::new();
    for c in start.components() {
        match c {
            Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out.starts_with(root).then_some(out)
}

fn markdown_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out: Vec<PathBuf> = ROOT_FILES.iter().map(|f| root.join(f)).filter(|p| p.is_file()).collect();
    let mut stack = vec![root.join("docs")];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|x| x == "md") {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Problems with one file's links; `read` loads another Markdown file's text.
pub fn check_file(root: &Path, file: &Path, text: &str) -> Vec<String> {
    let rel = file.strip_prefix(root).unwrap_or(file).display().to_string();
    let dir = file.parent().unwrap_or(root);
    let own = anchors(text);
    let mut problems = Vec::new();
    for Link { line, target } in links(text) {
        let at = format!("{rel}:{line}: {target}");
        if target.is_empty() {
            problems.push(format!("{at}: empty link target"));
            continue;
        }
        if target.contains("://") || target.starts_with("mailto:") || target.starts_with("//") {
            if !https_ok(&target) {
                problems.push(format!("{at}: external links must be well-formed https:// URLs"));
            }
            continue;
        }
        let (path_part, fragment) = match target.split_once('#') {
            Some((p, f)) => (p, Some(percent_decode(f))),
            None => (target.as_str(), None),
        };
        let path_part = path_part.split('?').next().unwrap_or("");
        if path_part.is_empty() {
            if let Some(f) = fragment
                && !own.contains(&f)
            {
                problems.push(format!("{at}: no heading or anchor #{f} in this file"));
            }
            continue;
        }
        let Some(path) = resolve(root, dir, &percent_decode(path_part)) else {
            problems.push(format!("{at}: leaves the repository"));
            continue;
        };
        if !path.exists() {
            problems.push(format!("{at}: {} does not exist", path.strip_prefix(root).unwrap_or(&path).display()));
            continue;
        }
        let Some(f) = fragment else { continue };
        if path.extension().is_some_and(|x| x == "md") {
            match fs::read_to_string(&path) {
                Ok(other) if anchors(&other).contains(&f) => {}
                Ok(_) => problems.push(format!("{at}: no heading or anchor #{f} in {}", path.strip_prefix(root).unwrap_or(&path).display())),
                Err(e) => problems.push(format!("{at}: {e}")),
            }
        } else {
            let line_anchor = f.strip_prefix('L').is_some_and(|n| {
                n.split("-L").all(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()))
            });
            if !line_anchor {
                problems.push(format!("{at}: only Markdown files have heading anchors (use #L<n> for source lines)"));
            }
        }
    }
    problems
}

pub fn run(root: &Path) -> Result<(), String> {
    let files = markdown_files(root)?;
    let mut problems = Vec::new();
    let mut count = 0;
    for file in &files {
        let text = fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        count += links(&text).len();
        problems.extend(check_file(root, file, &text));
    }
    if problems.is_empty() {
        println!("docs-links: {count} links and images in {} Markdown files resolve (external links checked for form only)", files.len());
        return Ok(());
    }
    Err(format!("{} broken links:\n{}", problems.len(), problems.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_follow_github() {
        assert_eq!(slug("Wave 46: Postcards and Studio guide"), "wave-46-postcards-and-studio-guide");
        assert_eq!(slug("1. Independent MesenCE 2.2.1 Captures (Stock Terminals & Midnight Signal)"), "1-independent-mesence-221-captures-stock-terminals--midnight-signal");
        assert_eq!(slug("`MS02` power-loss cuts"), "ms02-power-loss-cuts");
        assert_eq!(slug("See [the guide](docs/a.md) now"), "see-the-guide-now");
        assert_eq!(slug("Pip’s Radio Booth"), "pips-radio-booth");
        assert_eq!(slug("snake_case and **bold**"), "snake_case-and-bold");
    }

    #[test]
    fn repeated_headings_get_suffixes() {
        let a = anchors("# Intro\n## Intro\n## Intro\n<a id=\"custom\"></a>\n```\n# not a heading\n```\n");
        assert!(a.contains("intro") && a.contains("intro-1") && a.contains("intro-2") && a.contains("custom"));
        assert!(!a.contains("not-a-heading"));
        assert!(anchors("## 6. Maker (`cli game-maker` + Skill)\n").contains("6-maker-cli-game-maker--skill"));
    }

    #[test]
    fn extracts_links_outside_code() {
        let text = "See [a](x.md#y) and ![i](img.png \"t\") `[no](code.md)`\n[ref]: https://example.org/a\n```\n[no](fenced.md)\n```\n<img src=\"p.png\"> [p](a_(b).md)\n";
        let targets: Vec<String> = links(text).into_iter().map(|l| l.target).collect();
        assert_eq!(targets, ["x.md#y", "img.png", "https://example.org/a", "a_(b).md", "p.png"]);
    }

    #[test]
    fn https_form() {
        assert!(https_ok("https://github.com/pueo-labs/Tokens4NES/issues/3"));
        assert!(!https_ok("http://example.org"));
        assert!(!https_ok("https://"));
        assert!(!https_ok("https://localhost/x"));
    }

    #[test]
    fn reports_missing_files_and_anchors() {
        let run = crate::run_directory::RunDirectory::create(&std::env::temp_dir()).unwrap();
        let root = &run.0;
        fs::create_dir_all(root.join("docs")).unwrap();
        fs::write(root.join("docs/b.md"), "# Real heading\n").unwrap();
        fs::write(root.join("docs/c.rs"), "fn main() {}\n").unwrap();
        let text = "[ok](b.md#real-heading) [bad](b.md#nope) [gone](missing.md) [self](#top) [line](c.rs#L1) [out](../../x)\n# Top\n";
        let p = check_file(root, &root.join("docs/a.md"), text);
        assert_eq!(p.len(), 3, "{p:?}");
        assert!(p[0].contains("#nope") && p[1].contains("missing.md") && p[2].contains("leaves"), "{p:?}");
    }
}
