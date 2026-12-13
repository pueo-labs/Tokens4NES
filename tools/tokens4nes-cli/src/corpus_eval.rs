//! Teacher-forced validation with both the original story context and the NES cache limit.
use crate::ref_model::{CorpusOracle, FloatTransformer, MAX_POS, Q_QK, Tokenizer, softmax_f64};
use std::path::Path;

use crate::holdout::{LANGUAGE, STORIES as FIXTURE};
const HASH: &str = LANGUAGE.sha256;

/// The frozen 300-story stream: story texts and their BOS-prefixed token IDs.
pub(crate) fn frozen_stream(
    tok: &Tokenizer,
) -> Result<(Vec<&'static str>, Vec<Vec<usize>>), String> {
    crate::holdout::check()?;
    let stories: Vec<_> = FIXTURE
        .trim_end_matches('\n')
        .split("\n<|endoftext|>\n")
        .collect();
    let bytes: usize = stories.iter().map(|s| s.len()).sum();
    let encoded: Vec<_> = stories.iter().map(|s| tok.encode(s, true, false)).collect();
    let positions: usize = encoded.iter().map(|ids| ids.len() - 1).sum();
    if (stories.len(), bytes, positions) != (300, 141668, 66296)
        || encoded.iter().any(|ids| ids.len() <= 1 || ids.len() > 513)
    {
        return Err("unexpected corpus or tokenizer geometry".into());
    }
    Ok((stories, encoded))
}

pub fn evaluate(tok: &Tokenizer, model: &Path, tables: &Path) -> Result<String, String> {
    let (stories, encoded) = frozen_stream(tok)?;
    let bytes: usize = stories.iter().map(|s| s.len()).sum();
    let positions: usize = encoded.iter().map(|ids| ids.len() - 1).sum();
    let mut rows = Vec::new();
    let plan = crate::holdout::PLAN;
    for (label, limit) in [("full_story_host", 512), ("cart_context_blocks", MAX_POS)] {
        let mut float = FloatTransformer::load(model)?;
        let mut integer = CorpusOracle::load(tables, limit != MAX_POS)?;
        let (mut bits_f, mut bits_i, mut kl) = (0.0, 0.0, 0.0);
        let (mut top1, mut top5, mut saturations) = (0, 0, 0);
        // Per-story totals for intervals that resample whole stories.
        let mut extra = Vec::new();
        let (mut story_top1, mut story_bpb, mut story_gap) = (Vec::new(), Vec::new(), Vec::new());
        for (ids, story) in encoded.iter().zip(&stories) {
            let (start_top5, start_kl) = (top5, kl);
            let (start_top1, start_f, start_i) = (top1, bits_f, bits_i);
            for (index, pair) in ids.windows(2).enumerate() {
                let pos = index % limit;
                if pos == 0 {
                    float.reset_cache();
                }
                let f = float.forward(pair[0], pos);
                let (i, clipped) = integer.step(pair[0], pos);
                saturations += clipped;
                let pf = softmax_f64(&f.iter().map(|&x| f64::from(x)).collect::<Vec<_>>());
                let pi = softmax_f64(
                    &i.iter()
                        .map(|&x| f64::from(x) / f64::from(1 << Q_QK))
                        .collect::<Vec<_>>(),
                );
                bits_f -= pf[pair[1]].log2();
                bits_i -= pi[pair[1]].log2();
                kl += pf
                    .iter()
                    .zip(&pi)
                    .map(|(&p, &q)| p * (p / q).ln())
                    .sum::<f64>();
                let best = (0..f.len())
                    .max_by(|&x, &y| f[x].total_cmp(&f[y]).then(y.cmp(&x)))
                    .unwrap();
                let rank = (0..i.len())
                    .filter(|&x| i[x] > i[best] || (i[x] == i[best] && x < best))
                    .count();
                top1 += usize::from(rank == 0);
                top5 += usize::from(rank < 5);
            }
            let len = story.len() as f64;
            story_top1.push(((top1 - start_top1) as f64, (ids.len() - 1) as f64));
            story_bpb.push((bits_i - start_i, len));
            story_gap.push(((bits_i - start_i) - (bits_f - start_f), len));
            extra.push(crate::stats::LanguageSample {
                top5: top5 - start_top5,
                kl: kl - start_kl,
                positions: ids.len() - 1,
                float_bits: bits_f - start_f,
                bytes: story.len(),
            });
        }
        if ![bits_f, bits_i, kl].iter().all(|v| v.is_finite()) {
            return Err(format!("nonfinite validation result for {label}"));
        }
        let (t_lo, t_hi) = crate::stats::cluster_bootstrap_ratio(&story_top1, 10_000, 0x7433);
        let (b_lo, b_hi) = crate::stats::cluster_bootstrap_ratio(&story_bpb, 10_000, 0x7433);
        let (g_lo, g_hi) = crate::stats::cluster_bootstrap_ratio(&story_gap, 10_000, 0x7433);
        let intervals = crate::stats::language_intervals(&extra);
        let row = format!(
            r#"{{"plan_commit":"{plan}","additional_ci95":{intervals},"context":"{label}","stories":300,"bytes":{bytes},"positions":{positions},"fixture_sha256":"{HASH}","float_bpb":{:.6},"int_bpb":{:.6},"top1_pct":{:.4},"top5_pct":{:.4},"kl_float_to_int_nats":{:.6},"residual_saturations":{saturations},"top1_pct_ci95":[{:.4},{:.4}],"int_bpb_ci95":[{:.6},{:.6}],"bpb_gap_ci95":[{:.6},{:.6}],"interval":"percentile bootstrap over 300 stories, 10000 resamples, seed 0x7433"}}"#,
            bits_f / bytes as f64,
            bits_i / bytes as f64,
            100.0 * top1 as f64 / positions as f64,
            100.0 * top5 as f64 / positions as f64,
            kl / positions as f64,
            100.0 * t_lo,
            100.0 * t_hi,
            b_lo,
            b_hi,
            g_lo,
            g_hi
        );
        println!("{row}");
        rows.push(row);
    }
    Ok(format!("[{}]", rows.join(",\n")))
}
