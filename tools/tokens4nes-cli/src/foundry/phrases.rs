//! Short natural-language continuation examples for the cartridge trainer.
use super::{explicit_splits, parse_corpus_jsonl, student_identity};
use crate::nes2::sha256_hex;
use crate::ref_model::{IntTransformer, Tokenizer};
use crate::run_directory::RunDirectory;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::{fs, path::Path};

fn split(family: &str) -> &'static str {
    match Sha256::digest(family.as_bytes())[0] % 10 {
        0 => "dev",
        1 => "test",
        _ => "train",
    }
}

#[derive(serde::Deserialize)]
struct ViewerPage {
    rows: Vec<ViewerRow>,
}
#[derive(serde::Deserialize)]
struct ViewerRow {
    row: Activities,
    truncated_cells: Vec<String>,
}
#[derive(serde::Deserialize)]
struct Activities {
    hobbies_and_interests_list: String,
}

fn project_page(data: &str) -> Result<String, String> {
    let page: ViewerPage =
        serde_json::from_str(data).map_err(|e| format!("invalid viewer page: {e}"))?;
    let mut text = String::new();
    for row in page.rows {
        if row
            .truncated_cells
            .iter()
            .any(|name| name == "hobbies_and_interests_list")
        {
            return Err("truncated activity field".into());
        }
        let value = row.row.hobbies_and_interests_list;
        // The source represents this field as quoted text, not a JSON array.
        // Only unambiguous, plain ASCII word groups enter the exercise.
        let Some(list) = value.strip_prefix("['").and_then(|v| v.strip_suffix("']")) else {
            continue;
        };
        for entry in list.split("', '") {
            let entry = entry.to_ascii_lowercase();
            if (2..=7).contains(&entry.split(' ').count())
                && entry
                    .split(' ')
                    .all(|word| !word.is_empty() && word.bytes().all(|b| b.is_ascii_lowercase()))
            {
                text.push_str(&entry);
                text.push('\n');
            }
        }
    }
    Ok(text)
}

pub fn corpus(input: &Path, output: &Path, tok: &Tokenizer, nvidia: bool) -> Result<(), String> {
    write_corpus(input, output, tok, nvidia, None)
}

pub fn write_corpus(
    input: &Path,
    output: &Path,
    tok: &Tokenizer,
    nvidia: bool,
    previous: Option<&Path>,
) -> Result<(), String> {
    let old = match previous {
        Some(path) => parse_corpus_jsonl(&fs::read_to_string(path).map_err(|e| e.to_string())?)?,
        None => Vec::new(),
    };
    let previous_families: BTreeSet<_> = old.iter().map(|row| row.family.as_str()).collect();
    let mut seen_grams: Vec<_> = old
        .iter()
        .map(|row| super::trigrams(&format!("{}{}", row.prompt, row.completion)))
        .collect();
    let mut excluded_overlap = 0usize;
    let source = fs::read_to_string(input).map_err(|e| e.to_string())?;
    crate::holdout::reject_text(&source)?;
    let raw = if nvidia {
        project_page(&source)?
    } else {
        source
    };
    let phrases: BTreeSet<_> = raw.lines().map(|l| l.trim().to_ascii_lowercase()).collect();
    let mut records = String::new();
    let mut counts = BTreeMap::new();
    for phrase in &phrases {
        if phrase.is_empty()
            || !phrase
                .split(' ')
                .all(|w| !w.is_empty() && w.bytes().all(|b| b.is_ascii_lowercase()))
        {
            continue;
        }
        let family = phrase.split_whitespace().next().unwrap();
        if previous_families.contains(family) {
            excluded_overlap += 1;
            continue;
        }
        for (i, _) in phrase.match_indices(' ') {
            let (prefix, completion) = phrase.split_at(i);
            let mut prompt = prefix.to_owned();
            // The cartridge keyboard capitalizes the first letter in a draft.
            prompt[..1].make_ascii_uppercase();
            if prompt.len() > 15 {
                continue;
            }
            if tok.encode(&prompt, true, false).len() > 8
                || !(4..=8).contains(&(tok.continuation(completion).len() - 1))
            {
                continue;
            }
            if previous.is_some() {
                let grams = super::trigrams(phrase);
                if seen_grams
                    .iter()
                    .any(|known| super::jaccard(&grams, known) >= 0.80)
                {
                    excluded_overlap += 1;
                    break;
                }
                seen_grams.push(grams);
            }
            let part = split(family);
            *counts.entry(part).or_insert(0usize) += 1;
            records.push_str(
                &json!({"family":family,"prompt":prompt,"completion":completion,"split":part})
                    .to_string(),
            );
            records.push('\n');
            break;
        }
    }
    if counts.len() != 3 {
        return Err("need cartridge-fit phrase families in train, dev and test".into());
    }
    // Enforce all of the trainer's overlap checks before publishing the corpus.
    let parsed = parse_corpus_jsonl(&records)?;
    super::prepare_records(
        &parsed,
        tok,
        super::Provenance {
            corpus_sha: &sha256_hex(records.as_bytes()),
            tok_sha: "",
            teacher_id: "user-supplied",
            terms_note: "local projection",
        },
        output,
        0,
        true,
    )?;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let staging = RunDirectory::create(parent)?;
    let staged = staging.0.join("phrases.jsonl");
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&staged)
        .map_err(|e| e.to_string())?;
    file.write_all(records.as_bytes())
        .map_err(|e| e.to_string())?;
    drop(file);
    fs::hard_link(staged, output).map_err(|e| e.to_string())?;
    println!(
        "{}",
        json!({"input_lines":raw.lines().count(),"projection_sha256":sha256_hex(raw.as_bytes()),"unique_phrases":phrases.len(),"excluded_overlap":excluded_overlap,"accepted":counts,"corpus_sha256":sha256_hex(records.as_bytes())})
    );
    Ok(())
}

pub fn evaluate(
    path: &Path,
    model: &Path,
    identity: &str,
    tokenizer: &Path,
    part: &str,
) -> Result<(), String> {
    println!("{}", score(path, model, identity, tokenizer, part)?);
    Ok(())
}

pub(super) fn score(
    path: &Path,
    model: &Path,
    identity: &str,
    tokenizer: &Path,
    part: &str,
) -> Result<serde_json::Value, String> {
    if !matches!(part, "dev" | "test") {
        return Err("choose dev or test".into());
    }
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let rows = parse_corpus_jsonl(&raw)?;
    explicit_splits(&rows)?;
    crate::holdout::records(&rows)?;
    let temp = RunDirectory::create(&std::env::temp_dir())?;
    let hash = if identity == "stock" {
        crate::convert::EXPECTED_MODEL_SHA256.to_owned()
    } else {
        student_identity(Path::new(identity))?
    };
    crate::convert::convert_with_identity(model, tokenizer, &temp.0, Some(&hash), false)?;
    let mut integer = IntTransformer::load(&temp.0)?;
    let tok = Tokenizer::load(tokenizer)?;
    let mut frequencies = BTreeMap::new();
    for row in rows.iter().filter(|r| r.split.as_deref() == Some("train")) {
        *frequencies.entry(row.completion.as_str()).or_insert(0usize) += 1;
    }
    let baseline = frequencies
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)))
        .ok_or("empty training set")?
        .0;
    let mut count = 0;
    let mut exact = 0;
    let mut base_exact = 0;
    let mut eos = 0;
    let mut bounded_nonempty = 0;
    let mut immediate_eos = 0;
    let mut positions = 0;
    let mut nll = 0.;
    for row in rows.iter().filter(|r| r.split.as_deref() == Some(part)) {
        let prompt = tok.encode(&row.prompt, true, false);
        let target = tok.continuation(&row.completion);
        if prompt.len() > 8 || !(5..=9).contains(&target.len()) {
            return Err("phrase outside training envelope".into());
        }
        let generated = integer.expected_tuples(&prompt, 9);
        let stop = generated.iter().position(|t| t.1 == 2);
        let ids: Vec<_> = generated
            .iter()
            .take(stop.map_or(9, |n| n + 1))
            .map(|t| usize::from(t.1))
            .collect();
        exact += usize::from(ids == target);
        eos += usize::from(stop.is_some());
        immediate_eos += usize::from(stop == Some(0));
        if let Some(n @ 4..=8) = stop {
            bounded_nonempty += usize::from(
                tok.decode_ids(&ids[..n])
                    .bytes()
                    .any(|c| c.is_ascii_graphic()),
            );
        }
        base_exact += usize::from(row.completion == baseline);
        count += 1;
        integer.reset_cache();
        let sequence: Vec<_> = prompt.iter().chain(&target).copied().collect();
        for (pos, pair) in sequence.windows(2).enumerate() {
            let logits = integer.forward(pair[0], pos, None);
            if pos + 1 >= prompt.len() {
                let peak = f64::from(*logits.iter().max().unwrap());
                let sum: f64 = logits
                    .iter()
                    .map(|&q| ((f64::from(q) - peak) / 512.).exp())
                    .sum();
                nll += sum.ln() + (peak - f64::from(logits[pair[1]])) / 512.;
                positions += 1;
            }
        }
    }
    if count == 0 {
        return Err("empty held-out set".into());
    }
    Ok(
        json!({"evaluation_registry":crate::holdout::registry_hash(),"split":part,"rows":count,"positions":positions,"target_bits_per_token":nll/(positions as f64*std::f64::consts::LN_2),"exact_including_eos":exact,"eos_within_budget":eos,"four_to_eight_visible_then_eos":bounded_nonempty,"immediate_eos":immediate_eos,"training_mode_suffix":baseline,"baseline_exact":base_exact,"corpus_sha256":sha256_hex(raw.as_bytes()),"model_sha256":hash}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projection_reads_only_complete_plain_activity_fields() {
        let page = json!({"rows":[{"row":{"name":"Private Name","hobbies_and_interests_list":"['Book Clubs', 'C++ tinkering', 'a  b', 'knitting', 'painting by numbers']"},"truncated_cells":[]}]});
        assert_eq!(
            project_page(&page.to_string()).unwrap(),
            "book clubs\npainting by numbers\n"
        );
        let mut cut = page.clone();
        cut["rows"][0]["truncated_cells"] = json!(["hobbies_and_interests_list"]);
        assert!(project_page(&cut.to_string()).is_err());
        assert!(project_page("{}").is_err());
    }
}
