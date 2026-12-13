//! Controlled ferry-access and dock-light reactions under the NES tokenizer budget.
use crate::convert::convert_with_identity;
use crate::foundry::{parse_corpus_jsonl, student_identity};
use crate::ref_model::{FloatTransformer, IntTransformer, Tokenizer};
use crate::run_directory::RunDirectory;
use std::{fs, path::Path};

pub(crate) const SCENES: [(&str, &str); 8] = [
    ("+L", " Go now."),
    ("-L", " Stay here."),
    ("+D", " Too dark."),
    ("-D", " No boat."),
    ("+?", " Go slow."),
    ("-?", " Wait here."),
    ("?L", " I can see."),
    ("?D", " Hold on."),
];

pub fn corpus(path: &Path) -> Result<(), String> {
    let mut rows = String::new();
    for line in crate::holdout::PLACES.lines() {
        let mut words = line.split_whitespace();
        let split = words.next().ok_or("missing family split")?;
        for place in words {
            for (state, completion) in SCENES {
                let row = serde_json::json!({"family":place,"split":split,"prompt":format!("{place}{state}"),"completion":completion});
                rows.push_str(&row.to_string());
                rows.push('\n');
            }
        }
    }
    use std::io::Write;
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    out.write_all(rows.as_bytes()).map_err(|e| e.to_string())
}

pub fn evaluate(
    corpus: &Path,
    model: &Path,
    identity: &str,
    tokenizer: &Path,
    split: &str,
) -> Result<(usize, usize, usize), String> {
    if !["train", "dev", "test"].contains(&split) {
        return Err("expected train, dev or test".into());
    }
    let scratch = RunDirectory::create(&std::env::temp_dir())?;
    let digest = if identity == "stock" {
        crate::convert::EXPECTED_MODEL_SHA256.to_owned()
    } else {
        student_identity(Path::new(identity))?
    };
    let frozen_model = scratch.0.join("candidate");
    let frozen_tok = scratch.0.join("tokenizer");
    fs::copy(model, &frozen_model)
        .and_then(|_| fs::copy(tokenizer, &frozen_tok))
        .map_err(|e| e.to_string())?;
    convert_with_identity(&frozen_model, &frozen_tok, &scratch.0, Some(&digest), false)?;
    let mut integer = IntTransformer::load(&scratch.0)?;
    let mut float = FloatTransformer::load(&frozen_model)?;
    let tok = Tokenizer::load(&frozen_tok)?;
    let raw = fs::read_to_string(corpus).map_err(|e| e.to_string())?;
    let records = parse_corpus_jsonl(&raw)?;
    crate::foundry::explicit_splits(&records)?;
    crate::holdout::records(&records)?;
    println!("evaluation registry={} corpus_sha256={}", crate::holdout::registry_hash(), crate::nes2::sha256_hex(raw.as_bytes()));
    let mut total = 0;
    let mut exact = 0;
    let mut sampled_exact = [0; 3];
    let mut float_exact = 0;
    let mut agreement = 0;
    let mut missed_eos = 0;
    let mut unsupported = 0;
    let mut oracle_lines = 0;
    let mut pairs = 0;
    let mut correct_pairs = 0;
    let (mut top1, mut positions, mut saturations) = (0usize, 0usize, 0usize);
    let mut kl = 0.;
    let mut cases = std::collections::BTreeMap::new();
    for r in records.iter().filter(|r| r.split.as_deref() == Some(split)) {
        let suffix = r
            .prompt
            .strip_prefix(&r.family)
            .ok_or("unknown scene cue")?;
        let target = SCENES
            .iter()
            .find(|(s, _)| *s == suffix)
            .ok_or("unrecognized observation")?
            .1;
        if target != r.completion {
            return Err("scene completion disagrees with authored control".into());
        }
        oracle_lines += 1;
        let mut input = tok.encode(&r.prompt, true, false);
        let wanted = tok.continuation(&r.completion);
        if input.len() > 8 || !(5..=9).contains(&wanted.len()) {
            return Err("scene outside the cartridge token budget".into());
        }
        integer.reset_cache();
        float.reset_cache();
        let teacher: Vec<_> = input.iter().chain(&wanted).copied().collect();
        for (pos, pair) in teacher.windows(2).enumerate() {
            let f = float.forward(pair[0], pos);
            let q = integer.forward(pair[0], pos, None);
            if pos + 1 < input.len() {
                continue;
            }
            let best = (0..512)
                .max_by(|&a, &b| f[a].total_cmp(&f[b]).then(b.cmp(&a)))
                .unwrap();
            top1 += usize::from(!(0..512).any(|j| q[j] > q[best] || (q[j] == q[best] && j < best)));
            let fp =
                crate::ref_model::softmax_f64(&f.iter().map(|&x| f64::from(x)).collect::<Vec<_>>());
            let qp = crate::ref_model::softmax_f64(
                &q.iter().map(|&x| f64::from(x) / 512.).collect::<Vec<_>>(),
            );
            kl += fp
                .iter()
                .zip(&qp)
                .map(|(p, q)| p * (p / q).ln())
                .sum::<f64>();
            positions += 1;
        }
        saturations += integer.residual_sat;
        for (arm, seed) in [42u16, 1337, 2026].into_iter().enumerate() {
            integer.reset_cache();
            let mut history = input.clone();
            let mut state = seed;
            for pos in 0..input.len() + 8 {
                let logits = integer.forward(history[pos], pos, None);
                if pos + 1 < input.len() {
                    continue;
                }
                let (next, new_state) = integer.sample_next(&logits, 4, 16, state, &[], false);
                state = new_state;
                history.push(next);
                if next == 2 {
                    break;
                }
            }
            sampled_exact[arm] += usize::from(history[input.len()..] == wanted);
        }
        let predicted = integer.expected_tuples(&input, 9);
        let mut got: Vec<_> = predicted.iter().map(|row| row.1 as usize).collect();
        if let Some(p) = got.iter().position(|&id| id == 2) {
            got.truncate(p + 1);
        } else {
            missed_eos += 1;
        }
        let boundary = input.len();
        float.reset_cache();
        let mut f_ids = Vec::new();
        for pos in 0..boundary + 8 {
            let logits = float.forward(input[pos], pos);
            if pos + 1 >= boundary {
                let mut best = 0;
                for j in 1..logits.len() {
                    if logits[j] > logits[best] {
                        best = j;
                    }
                }
                input.push(best);
                f_ids.push(best);
                if best == 2 {
                    break;
                }
            }
        }
        let correct = got == wanted;
        total += 1;
        exact += usize::from(correct);
        float_exact += usize::from(f_ids == wanted);
        agreement += usize::from(f_ids == got);
        let line = tok.decode_ids(&got);
        if SCENES
            .iter()
            .any(|(s, t)| *s != suffix && t.trim_start() == line)
        {
            unsupported += 1;
        }
        if cases.insert((r.family.as_str(), suffix), correct).is_some() {
            return Err("duplicate scene case".into());
        }
    }
    let families: std::collections::BTreeSet<_> = cases.keys().map(|(family, _)| *family).collect();
    if families.is_empty() {
        return Err("empty scene panel".into());
    }
    for family in families {
        for &(left, right) in &[("+L", "-L"), ("+D", "-D"), ("+?", "-?"), ("?L", "?D")] {
            let a = cases.get(&(family, left)).ok_or("missing fact swap")?;
            let b = cases.get(&(family, right)).ok_or("missing fact swap")?;
            pairs += 1;
            correct_pairs += usize::from(*a && *b);
        }
    }
    if !kl.is_finite() {
        return Err("non-finite quantization divergence".into());
    }
    println!("sampled_int8_exact_per_seed={sampled_exact:?}");
    println!(
        "supervised_positions={positions} fp32_int8_top1={top1} mean_kl_nats={:.6} residual_saturations={saturations}",
        kl / positions as f64
    );
    println!(
        "split={split} records={total} authored_exact={oracle_lines} fp32_exact={float_exact} int8_exact={exact} same_greedy_sequence={agreement} exact_pairs={correct_pairs}/{pairs} other_known_line={unsupported} missing_eos={missed_eos} model_sha256={digest}"
    );
    Ok((total, exact, correct_pairs))
}
