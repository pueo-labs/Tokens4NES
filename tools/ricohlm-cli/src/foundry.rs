//! Offline Custom Cart Model Utility (Issue #2, pure Rust).
//!
//! Provides a repeatable, local-only path from user-curated or BYO-teacher prompt/completion
//! records to a cart-fit stories260K-geometry student checkpoint, explicit custom hash manifest,
//! reproducible 20-bank conversion, and frozen side-by-side evaluation (stock vs student vs
//! untrained smoke control). Never calls any cloud/network API and never disables stock SHA-256.

use crate::convert::convert_stock_checkpoint;
use crate::nes2::sha256_hex;
use crate::ref_model::{IntTransformer, Tokenizer, MAX_POS};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct CorpusRecord {
    pub family: String,
    pub prompt: String,
    pub completion: String,
}

fn extract_json_str(line: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\"", key);
    let idx = line.find(&needle)?;
    let rest = &line[idx + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    if !after.starts_with('"') {
        return None;
    }
    let mut out = String::new();
    let mut chars = after[1..].chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(esc) = chars.next() {
                match esc {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    other => out.push(other),
                }
            }
        } else if c == '"' {
            return Some(out);
        } else {
            out.push(c);
        }
    }
    None
}

pub fn parse_corpus_jsonl(raw: &str) -> Result<Vec<CorpusRecord>, String> {
    let mut records = Vec::new();
    for (lineno, line) in raw.lines().enumerate() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let family = extract_json_str(t, "family")
            .ok_or_else(|| format!("line {}: missing string field 'family'", lineno + 1))?;
        let prompt = extract_json_str(t, "prompt")
            .ok_or_else(|| format!("line {}: missing string field 'prompt'", lineno + 1))?;
        let completion = extract_json_str(t, "completion")
            .ok_or_else(|| format!("line {}: missing string field 'completion'", lineno + 1))?;
        if family.is_empty() || completion.is_empty() {
            return Err(format!("line {}: family and completion must be non-empty", lineno + 1));
        }
        records.push(CorpusRecord {
            family,
            prompt,
            completion,
        });
    }
    if records.is_empty() {
        return Err("corpus contains zero records".to_string());
    }
    Ok(records)
}

fn trigrams(s: &str) -> HashSet<String> {
    let norm: String = s
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
        .collect();
    let bytes = norm.as_bytes();
    let mut set = HashSet::new();
    if bytes.len() < 3 {
        set.insert(norm);
    } else {
        for w in bytes.windows(3) {
            set.insert(String::from_utf8_lossy(w).into_owned());
        }
    }
    set
}

fn jaccard(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let inter = a.intersection(b).count() as f64;
    let uni = a.union(b).count() as f64;
    if uni == 0.0 { 0.0 } else { inter / uni }
}

pub struct PrepareSummary {
    pub corpus_sha256: String,
    pub total_records: usize,
    pub train_count: usize,
    pub held_out_count: usize,
    pub max_total_tokens: usize,
    pub train_families: usize,
    pub held_out_families: usize,
}

/// Prepare and validate a split-by-family corpus against tok512 and the 84-token cart budget.
pub fn prepare_corpus(
    corpus_path: &Path,
    tok_path: &Path,
    out_manifest: &Path,
    teacher_id: &str,
    terms_note: &str,
    seed: u64,
    dry_run: bool,
) -> Result<PrepareSummary, String> {
    let raw = fs::read_to_string(corpus_path)
        .map_err(|e| format!("failed to read corpus {}: {}", corpus_path.display(), e))?;
    let corpus_sha = sha256_hex(raw.as_bytes());
    let records = parse_corpus_jsonl(&raw)?;
    let tok = Tokenizer::load(tok_path)?;

    // Group by family to guarantee family-disjoint train vs held-out splits
    let mut families: Vec<String> = records
        .iter()
        .map(|r| r.family.clone())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    families.sort();
    if families.len() < 2 {
        return Err(
            "split-by-family requires at least 2 distinct families (for disjoint train and held_out)"
                .to_string(),
        );
    }

    let mut fam_is_held_out: HashMap<String, bool> = HashMap::new();
    let mut held_fams = 0usize;
    for (idx, fam) in families.iter().enumerate() {
        let h = sha256_hex(format!("{}:{}", seed, fam).as_bytes());
        let b0 = u8::from_str_radix(&h[0..2], 16).unwrap_or(0);
        // Reserve ~25% of families for held_out (at least 1, never all)
        let ho = (b0 % 4 == 0) || (idx == families.len() - 1 && held_fams == 0);
        if ho && held_fams + 1 < families.len() {
            fam_is_held_out.insert(fam.clone(), true);
            held_fams += 1;
        } else {
            fam_is_held_out.insert(fam.clone(), false);
        }
    }

    let mut train_recs = Vec::new();
    let mut held_recs = Vec::new();
    let mut max_total_tokens = 0usize;

    for (i, rec) in records.iter().enumerate() {
        let full = format!("{}{}", rec.prompt, rec.completion);
        let ids = tok.encode(&full, true, true);
        if ids.len() > MAX_POS {
            return Err(format!(
                "record #{} (family '{}') tokenizes to {} tokens (> {} cart limit; no silent truncation)",
                i + 1,
                rec.family,
                ids.len(),
                MAX_POS
            ));
        }
        if ids.len() > max_total_tokens {
            max_total_tokens = ids.len();
        }
        if *fam_is_held_out.get(&rec.family).unwrap_or(&false) {
            held_recs.push(rec);
        } else {
            train_recs.push(rec);
        }
    }

    // Exact-copy and near-copy leakage check between train and held_out
    let train_texts: Vec<(String, HashSet<String>)> = train_recs
        .iter()
        .map(|r| {
            let t = format!("{}{}", r.prompt, r.completion);
            let g = trigrams(&t);
            (t.to_ascii_lowercase(), g)
        })
        .collect();
    for hr in &held_recs {
        let ht = format!("{}{}", hr.prompt, hr.completion);
        let h_low = ht.to_ascii_lowercase();
        let h_tri = trigrams(&ht);
        for (tt, t_tri) in &train_texts {
            if h_low == *tt {
                return Err(format!(
                    "exact-copy leakage detected between train and held_out family '{}'",
                    hr.family
                ));
            }
            let sim = jaccard(&h_tri, t_tri);
            if sim >= 0.80 {
                return Err(format!(
                    "near-copy leakage detected (3-gram Jaccard {:.2} >= 0.80) in held_out family '{}'",
                    sim, hr.family
                ));
            }
        }
    }

    let tok_sha = sha256_hex(
        &fs::read(tok_path).map_err(|e| format!("failed to read {}: {}", tok_path.display(), e))?,
    );
    let manifest_json = format!(
        "{{\n  \"schema_version\": \"1.0\",\n  \"kind\": \"ricohlm_foundry_corpus\",\n  \"teacher_id\": \"{}\",\n  \"terms_review\": \"{}\",\n  \"seed\": {},\n  \"corpus_sha256\": \"{}\",\n  \"tokenizer_sha256\": \"{}\",\n  \"cart_context_cap\": {},\n  \"max_record_tokens\": {},\n  \"train_records\": {},\n  \"held_out_records\": {},\n  \"train_families\": {},\n  \"held_out_families\": {}\n}}\n",
        teacher_id.replace('"', "\\\""),
        terms_note.replace('"', "\\\""),
        seed,
        corpus_sha,
        tok_sha,
        MAX_POS,
        max_total_tokens,
        train_recs.len(),
        held_recs.len(),
        families.len() - held_fams,
        held_fams
    );
    if !dry_run {
        if let Some(p) = out_manifest.parent() {
            let _ = fs::create_dir_all(p);
        }
        fs::write(out_manifest, manifest_json)
            .map_err(|e| format!("failed to write {}: {}", out_manifest.display(), e))?;
    }

    Ok(PrepareSummary {
        corpus_sha256: corpus_sha,
        total_records: records.len(),
        train_count: train_recs.len(),
        held_out_count: held_recs.len(),
        max_total_tokens,
        train_families: families.len() - held_fams,
        held_out_families: held_fams,
    })
}

/// Export a deterministic untrained smoke-control student in exact stories260K float32 layout
/// plus an explicit custom hash manifest (never disabling stock SHA-256 validation).
pub fn export_smoke_student(
    out_model: &Path,
    out_manifest: &Path,
    seed: u64,
) -> Result<String, String> {
    let mut data = Vec::with_capacity(28 + 260_032 * 4);
    for v in [64i32, 172, 5, 8, 4, 512, 512] {
        data.extend_from_slice(&v.to_le_bytes());
    }
    let mut st = seed ^ 0x9E37_79B9_7F4A_7C15;
    let mut next_f = || -> f32 {
        st = st.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = st;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        // Small bounded weights in [-0.08, +0.08]
        let u = ((z >> 40) as f32) / ((1u32 << 24) as f32);
        (u * 2.0 - 1.0) * 0.08
    };
    // Match exact stories260K tensor count (260,032 floats):
    // emb(32768) + rms_att(320) + wq/wk/wv/wo(61440) + rms_ffn(320)
    // + w1/w2/w3(165120) + rms_final(64) = 260,032
    for idx in 0..260_032usize {
        let is_rms = (32768..32768 + 320).contains(&idx)
            || (94528..94528 + 320).contains(&idx)
            || idx >= 259_968;
        let val = if is_rms { 1.0f32 } else { next_f() };
        data.extend_from_slice(&val.to_le_bytes());
    }
    let sha = sha256_hex(&data);
    if let Some(p) = out_model.parent() {
        let _ = fs::create_dir_all(p);
    }
    fs::write(out_model, &data)
        .map_err(|e| format!("failed to write {}: {}", out_model.display(), e))?;
    let manifest = format!(
        "{{\n  \"schema_version\": \"1.0\",\n  \"kind\": \"ricohlm_custom_student\",\n  \"seed\": {},\n  \"geometry\": [64, 172, 5, 8, 4, 512],\n  \"model_sha256\": \"{}\"\n}}\n",
        seed, sha
    );
    fs::write(out_manifest, manifest)
        .map_err(|e| format!("failed to write {}: {}", out_manifest.display(), e))?;
    Ok(sha)
}

/// Frozen side-by-side comparison: stock stories260K vs verified custom student checkpoint.
pub fn eval_custom_student(
    stock_model: &Path,
    custom_model: &Path,
    custom_manifest: &Path,
    tok_path: &Path,
    work_dir: &Path,
) -> Result<(), String> {
    let manifest_raw = fs::read_to_string(custom_manifest)
        .map_err(|e| format!("failed to read custom manifest {}: {}", custom_manifest.display(), e))?;
    let expected_sha = extract_json_str(&manifest_raw, "model_sha256")
        .ok_or_else(|| "custom manifest missing 'model_sha256'".to_string())?;
    let got_sha = sha256_hex(
        &fs::read(custom_model)
            .map_err(|e| format!("failed to read {}: {}", custom_model.display(), e))?,
    );
    if got_sha != expected_sha {
        return Err(format!(
            "custom student SHA-256 mismatch: expected {}, got {}",
            expected_sha, got_sha
        ));
    }

    let stock_dir = work_dir.join("stock_banks");
    let custom_dir = work_dir.join("custom_banks");
    let stock_sum = convert_stock_checkpoint(stock_model, tok_path, &stock_dir, false, false)?;
    let custom_sum = convert_stock_checkpoint(custom_model, tok_path, &custom_dir, true, false)?;

    let tok = Tokenizer::load(tok_path)?;
    let mut m_stock = IntTransformer::load(&stock_dir)?;
    let mut m_custom = IntTransformer::load(&custom_dir)?;

    let eval_prompts: [(&str, &[usize]); 3] = [
        ("midnight_t0", &[1, 338]),
        ("midnight_t1", &[1, 346]),
        ("notice_one", &[1, 385]),
    ];

    println!("=== Foundry Frozen Eval Comparison (Stock vs Verified Custom Student) ===");
    println!(
        "  Stock  : 20 banks, master_crc=0x{:04X}, frob_mean={:.3}%",
        stock_sum.master_crc16,
        stock_sum.frob_mean * 100.0
    );
    println!(
        "  Custom : 20 banks, master_crc=0x{:04X}, frob_mean={:.3}%, sha256={}",
        custom_sum.master_crc16,
        custom_sum.frob_mean * 100.0,
        got_sha
    );
    for (name, pr) in eval_prompts {
        let s_rows = m_stock.expected_tuples(pr, 4);
        let c_rows = m_custom.expected_tuples(pr, 4);
        let s_ids: Vec<usize> = s_rows.iter().map(|r| r.1 as usize).collect();
        let c_ids: Vec<usize> = c_rows.iter().map(|r| r.1 as usize).collect();
        println!(
            "  [{}] stock='{}' (CRC=0x{:04X}, sat={}) | custom='{}' (CRC=0x{:04X}, sat={})",
            name,
            tok.decode_ids(&s_ids),
            s_rows.last().unwrap().2,
            m_stock.residual_sat,
            tok.decode_ids(&c_ids),
            c_rows.last().unwrap().2,
            m_custom.residual_sat
        );
        if m_custom.residual_sat != 0 {
            return Err(format!(
                "custom student had non-zero residual saturation ({}) on {}",
                m_custom.residual_sat, name
            ));
        }
    }
    println!("FOUNDRY FROZEN EVAL PASSED.");
    Ok(())
}
