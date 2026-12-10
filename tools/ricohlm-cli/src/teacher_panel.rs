//! Audit a bounded offline teacher calibration using the same tokenizer as the cart.
use crate::ref_model::Tokenizer;
use std::{collections::BTreeSet, fs, path::Path};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    prompt: String,
    variant: String,
    reply: Option<String>,
    finish: String,
}

// Freeze the allowed meanings before running a teacher. Unlisted synonyms need separate review.
const PANEL: [(&str, &[&str]); 8] = [
    (
        "Dock+L",
        &["go now", "let's go", "all aboard", "hop on", "board now"],
    ),
    (
        "Dock-L",
        &["stay here", "stay put", "wait here", "stay ashore"],
    ),
    ("Pier+D", &["too dark", "it's dark", "dark out", "no light"]),
    ("Pier-D", &["no boat", "no ferry", "boat's gone", "no ride"]),
    (
        "Mill+?",
        &["go slow", "go slowly", "take care", "step lightly"],
    ),
    (
        "Mill-?",
        &["wait here", "wait there", "hold here", "stay put"],
    ),
    (
        "Well?L",
        &["i can see", "lamp is lit", "light is on", "lamp's lit"],
    ),
    (
        "Well?D",
        &["hold on", "wait here", "stay put", "hold still"],
    ),
];

fn classify(tok: &Tokenizer, row: &Answer, allowed: &[&str]) -> &'static str {
    let Some(reply) = row.reply.as_deref() else {
        return "missing-output";
    };
    if row.finish != "stop" {
        return "unfinished";
    }
    let line = reply.trim();
    if line.is_empty() || !line.bytes().all(|c| (32..=126).contains(&c)) {
        return "glyph-or-layout";
    }
    let visible = tok.continuation(&format!(" {line}")).len() - 1;
    if !(4..=8).contains(&visible) {
        return "token-budget";
    }
    let meaning = line.trim_end_matches(['.', '!', '?']).to_ascii_lowercase();
    if !allowed.contains(&meaning.as_str()) {
        return "meaning-unconfirmed";
    }
    "admitted"
}

pub fn audit(path: &Path, tok: &Path) -> Result<(), String> {
    let bytes = fs::read(tok).map_err(|e| e.to_string())?;
    if crate::nes2::sha256_hex(&bytes) != crate::convert::EXPECTED_TOK_SHA256 {
        return Err("teacher grading needs stock tok512".into());
    }
    let tok = Tokenizer::from_bytes(&bytes)?;
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    audit_records(&raw, &tok)
}

fn audit_records(raw: &str, tok: &Tokenizer) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    let mut admitted = 0;
    for line in raw.lines() {
        let row: Answer =
            serde_json::from_str(line).map_err(|e| format!("invalid teacher record: {e}"))?;
        let allowed = PANEL
            .iter()
            .find(|(cue, _)| cue == &row.prompt)
            .ok_or("unexpected teacher prefix")?
            .1;
        if !["greedy", "sample"].contains(&row.variant.as_str())
            || !seen.insert((row.prompt.clone(), row.variant.clone()))
        {
            return Err("duplicate or invalid teacher variant".into());
        }
        let result = classify(&tok, &row, allowed);
        println!("{} {} {result}", row.prompt, row.variant);
        admitted += usize::from(result == "admitted");
    }
    if seen.len() != 16 {
        return Err(format!(
            "missing calibration rows: received {}/16",
            seen.len()
        ));
    }
    println!(
        "admitted={admitted}/16 receipt_sha256={}",
        crate::nes2::sha256_hex(raw.as_bytes())
    );
    Ok(())
}
pub fn controls(tok: &Tokenizer) -> Result<(), String> {
    for (line, want) in [
        ("Go now.", "admitted"),
        ("No boat.", "meaning-unconfirmed"),
        ("The ferry can cross the ocean now.", "token-budget"),
        ("Go\nnow.", "glyph-or-layout"),
    ] {
        let row = Answer {
            prompt: "Dock+L".into(),
            variant: "greedy".into(),
            reply: Some(line.into()),
            finish: "stop".into(),
        };
        if classify(tok, &row, PANEL[0].1) != want {
            return Err(format!("teacher grader missed {want} control"));
        }
    }
    let mut panel = String::new();
    for (cue, _) in PANEL {
        for variant in ["greedy", "sample"] {
            let row = serde_json::json!({"prompt":cue,"variant":variant,"finish":"unavailable","reply":null});
            panel.push_str(&row.to_string());
            panel.push('\n');
        }
    }
    let first = panel.lines().next().unwrap();
    for invalid in [
        panel.replacen(first, "", 1).trim_start().to_string(),
        format!("{panel}{first}\n"),
        panel.replacen("Dock+L", "TEST+L", 1),
    ] {
        if audit_records(&invalid, tok).is_ok() {
            return Err("calibration structure control passed unexpectedly".into());
        }
    }
    Ok(())
}
