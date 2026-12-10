//! Teacher-forced validation with both the original story context and the NES cache limit.
use crate::nes2::sha256_hex;
use crate::ref_model::{CorpusOracle, FloatTransformer, MAX_POS, Q_QK, Tokenizer, softmax_f64};
use std::path::Path;

const FIXTURE: &str = include_str!("../../../test/corpus/tinystories-validation.txt");
const HASH: &str = "8be04e94de0435810c751e86ab8fe9e1566144da600446a3383316bfb57796ab";

pub fn evaluate(tok: &Tokenizer, model: &Path, tables: &Path) -> Result<String, String> {
    if sha256_hex(FIXTURE.as_bytes()) != HASH {
        return Err("validation fixture checksum mismatch".into());
    }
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
    let mut rows = Vec::new();
    for (label, limit) in [("full_story_host", 512), ("cart_context_blocks", MAX_POS)] {
        let mut float = FloatTransformer::load(model)?;
        let mut integer = CorpusOracle::load(tables, limit != MAX_POS)?;
        let (mut bits_f, mut bits_i, mut kl) = (0.0, 0.0, 0.0);
        let (mut top1, mut top5, mut saturations) = (0, 0, 0);
        for ids in &encoded {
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
        }
        if ![bits_f, bits_i, kl].iter().all(|v| v.is_finite()) {
            return Err(format!("nonfinite validation result for {label}"));
        }
        let row = format!(
            r#"{{"context":"{label}","stories":300,"bytes":{bytes},"positions":{positions},"fixture_sha256":"{HASH}","float_bpb":{:.6},"int_bpb":{:.6},"top1_pct":{:.4},"top5_pct":{:.4},"kl_float_to_int_nats":{:.6},"residual_saturations":{saturations}}}"#,
            bits_f / bytes as f64,
            bits_i / bytes as f64,
            100.0 * top1 as f64 / positions as f64,
            100.0 * top5 as f64 / positions as f64,
            kl / positions as f64
        );
        println!("{row}");
        rows.push(row);
    }
    Ok(format!("[{}]", rows.join(",\n")))
}
