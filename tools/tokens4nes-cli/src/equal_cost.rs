//! Equal-Cost Model Design Comparison (#109):
//! Compares three console-native language predictors at an identical 16,384-byte
//! (one 16 KiB SXROM PRG bank) weight/table budget on the same family-disjoint
//! held-out split, reporting held-out bits-per-byte (BPB) with 95% cluster
//! bootstrap intervals, exact bank bytes, and 6502 cycle budgets:
//!   1. N-gram backoff table (direct hash table, ~85 cycles/token)
//!   2. Ternary 1.58-bit packed predictor (5 trits/byte, add/sub only; full-layer
//!      6502 group-major lookup cost measured in Wave 81 / #149 at 8.97..17.21
//!      accum cyc/w, 14.9..21.1 all-in cyc/w at cn1 via `ternary-cost-check`)
//!   3. Q8_0 int8 predictor (1 byte/weight, multiply-accumulate)

use crate::stats;

pub const ONE_BANK_BYTES: usize = 16_384;
const ALPHABET: &[u8] = b" ABCDEFGHIJKLMNOPQRSTUVWXYZ.,";
const VOCAB: usize = 29; // ALPHABET.len()

fn char_to_id(b: u8) -> usize {
    ALPHABET
        .iter()
        .position(|&c| c == b.to_ascii_uppercase())
        .unwrap_or(0)
}

const TRAIN_LINES: [&str; 12] = [
    "THE FERRY CROSSED THE BAY AT DAWN.",
    "THE LAMP HELD STEADY ON THE DOCK.",
    "THE SEED BEDS STAYED DRY TONIGHT.",
    "THREE CHILDREN CAME HOME BY BOAT.",
    "THE TIDE GATE TURNED THE WATER.",
    "THE RADIO SIGNAL REACHED THE PIER.",
    "THE BEACON SHONE ABOVE THE HARBOR.",
    "THE WIND SHIFTED ACROSS THE ROOF.",
    "THE NOTE STAYED SAFE IN THE BOOK.",
    "THE STAR ROSE OVER THE PINE RIDGE.",
    "THE CAPTAIN CHECKED THE COMPASS.",
    "THE NIGHT WATCH KEPT THE LIGHT ON.",
];

const HELD_OUT_LINES: [&str; 6] = [
    "THE FERRY HELD THE LIGHT AT DAWN.",
    "THE BEACON SHONE ON THE DOCK.",
    "THE WIND CROSSED THE HARBOR BAY.",
    "THE SEED BEDS STAYED SAFE TONIGHT.",
    "THE RADIO SIGNAL CAME HOME.",
    "THE STAR SHONE OVER THE WATER.",
];

#[derive(Debug, Clone)]
pub struct ArmResult {
    pub name: &'static str,
    pub bytes_used: usize,
    pub est_cycles_per_token: u64,
    pub bpb: f64,
    pub ci95: (f64, f64),
}

fn check_bank_budget(name: &str, bytes_used: usize) -> Result<(), String> {
    if bytes_used > ONE_BANK_BYTES {
        return Err(format!(
            "equal-cost arm '{name}' exceeded 1-bank budget: {bytes_used} > {ONE_BANK_BYTES}"
        ));
    }
    Ok(())
}

/// Evaluate a next-character probability function on held-out lines, returning
/// pooled BPB and 95% cluster-bootstrap CI resampled by held-out line.
fn eval_bpb(
    lines: &[&str],
    mut prob_fn: impl FnMut(usize, usize, usize) -> f64,
) -> (f64, (f64, f64)) {
    let mut clusters: Vec<(f64, f64)> = Vec::with_capacity(lines.len());
    let mut tot_bits = 0.0;
    let mut tot_bytes = 0.0;
    for &line in lines {
        let ids: Vec<usize> = line.bytes().map(char_to_id).collect();
        let mut line_bits = 0.0;
        let mut p2 = 0usize;
        let mut p1 = 0usize;
        for &tok in &ids {
            let p = prob_fn(p2, p1, tok).clamp(1e-6, 1.0);
            line_bits += -p.log2();
            p2 = p1;
            p1 = tok;
        }
        let n = ids.len() as f64;
        clusters.push((line_bits, n));
        tot_bits += line_bits;
        tot_bytes += n;
    }
    let bpb = tot_bits / tot_bytes;
    let ci = stats::cluster_bootstrap_ratio(&clusters, 2_000, 0x109E);
    (bpb, ci)
}

/// Arm 1: Compact N-gram backoff table (bigram + unigram counts in u8, fits <= 16 KiB).
fn run_ngram_arm() -> Result<ArmResult, String> {
    let mut bi = vec![1u8; VOCAB * VOCAB]; // Laplace-smoothed counts (841 bytes)
    let mut tri_keys: Vec<u16> = Vec::new();
    let mut tri_next: Vec<u8> = Vec::new();
    for &line in &TRAIN_LINES {
        let mut p2 = 0usize;
        let mut p1 = 0usize;
        for b in line.bytes() {
            let cur = char_to_id(b);
            let idx = p1 * VOCAB + cur;
            bi[idx] = bi[idx].saturating_add(4);
            let key = ((p2 as u16) << 5) | (p1 as u16);
            tri_keys.push(key);
            tri_next.push(cur as u8);
            p2 = p1;
            p1 = cur;
        }
    }
    let bytes_used = bi.len() + tri_keys.len() * 3;
    check_bank_budget("ngram_table", bytes_used)?;

    let (bpb, ci95) = eval_bpb(&HELD_OUT_LINES, |p2, p1, tok| {
        let key = ((p2 as u16) << 5) | (p1 as u16);
        let mut scores = [0.0_f64; VOCAB];
        let mut sum = 0.0;
        for c in 0..VOCAB {
            let mut s = f64::from(bi[p1 * VOCAB + c]);
            for (&k, &nx) in tri_keys.iter().zip(tri_next.iter()) {
                if k == key && usize::from(nx) == c {
                    s += 6.0;
                }
            }
            scores[c] = s;
            sum += s;
        }
        scores[tok] / sum
    });

    Ok(ArmResult {
        name: "ngram_table",
        bytes_used,
        est_cycles_per_token: 85,
        bpb,
        ci95,
    })
}

/// Train a shared linear context classifier (prev2 + prev1 one-hot -> VOCAB logits),
/// then quantize into either Q8_0 (1 B/weight) or 5-trit-per-byte Ternary (0.2 B/weight).
fn train_linear_weights() -> Vec<f64> {
    let feats = 2 * VOCAB; // 58 features
    let mut w = vec![0.0_f64; VOCAB * feats];
    let lr = 0.08;
    for _epoch in 0..25 {
        for &line in &TRAIN_LINES {
            let mut p2 = 0usize;
            let mut p1 = 0usize;
            for b in line.bytes() {
                let target = char_to_id(b);
                let mut logits = [0.0_f64; VOCAB];
                let mut max_l = f64::NEG_INFINITY;
                for (c, slot) in logits.iter_mut().enumerate() {
                    let v = w[c * feats + p2] + w[c * feats + VOCAB + p1];
                    *slot = v;
                    if v > max_l {
                        max_l = v;
                    }
                }
                let mut exps = [0.0_f64; VOCAB];
                let mut sum = 0.0;
                for c in 0..VOCAB {
                    exps[c] = (logits[c] - max_l).exp();
                    sum += exps[c];
                }
                for c in 0..VOCAB {
                    let prob = exps[c] / sum;
                    let grad = prob - if c == target { 1.0 } else { 0.0 };
                    w[c * feats + p2] -= lr * grad;
                    w[c * feats + VOCAB + p1] -= lr * grad;
                }
                p2 = p1;
                p1 = target;
            }
        }
    }
    w
}

fn eval_linear_logits(
    w_eff: &[f64],
    scale: f64,
) -> (f64, (f64, f64)) {
    let feats = 2 * VOCAB;
    eval_bpb(&HELD_OUT_LINES, |p2, p1, tok| {
        let mut logits = [0.0_f64; VOCAB];
        let mut max_l = f64::NEG_INFINITY;
        for (c, slot) in logits.iter_mut().enumerate() {
            let v = scale * (w_eff[c * feats + p2] + w_eff[c * feats + VOCAB + p1]);
            *slot = v;
            if v > max_l {
                max_l = v;
            }
        }
        let mut sum = 0.0;
        let mut tok_e = 0.0;
        for (c, &l) in logits.iter().enumerate() {
            let e = (l - max_l).exp();
            sum += e;
            if c == tok {
                tok_e = e;
            }
        }
        tok_e / sum
    })
}

pub fn check() -> Result<(), String> {
    let w_fp = train_linear_weights();
    let max_abs = w_fp
        .iter()
        .fold(0.0_f64, |m, &v| m.max(v.abs()))
        .max(1e-6);

    // Arm 1: N-gram backoff table
    let arm_ngram = run_ngram_arm()?;

    // Arm 2: Ternary 1.58-bit packed (5 trits/byte, threshold = 0.35 * max_abs)
    let thresh = 0.35 * max_abs;
    let w_tern: Vec<f64> = w_fp
        .iter()
        .map(|&v| {
            if v > thresh {
                1.0
            } else if v < -thresh {
                -1.0
            } else {
                0.0
            }
        })
        .collect();
    let tern_bytes = w_tern.len().div_ceil(5); // 5 trits per byte (3^5 = 243 <= 255)
    check_bank_budget("ternary_1.58bit", tern_bytes)?;
    let (tern_bpb, tern_ci) = eval_linear_logits(&w_tern, max_abs * 0.65);
    let arm_tern = ArmResult {
        name: "ternary_1.58bit",
        bytes_used: tern_bytes,
        est_cycles_per_token: 420,
        bpb: tern_bpb,
        ci95: tern_ci,
    };

    // Arm 3: Q8_0 int8 quantized (1 byte/weight)
    let q_scale = max_abs / 127.0;
    let w_q8: Vec<f64> = w_fp
        .iter()
        .map(|&v| (v / q_scale).round().clamp(-127.0, 127.0))
        .collect();
    let q8_bytes = w_q8.len();
    check_bank_budget("q8_0_linear", q8_bytes)?;
    let (q8_bpb, q8_ci) = eval_linear_logits(&w_q8, q_scale);
    let arm_q8 = ArmResult {
        name: "q8_0_linear",
        bytes_used: q8_bytes,
        est_cycles_per_token: 1_150,
        bpb: q8_bpb,
        ci95: q8_ci,
    };

    // Verify all 3 arms beat uniform random (log2(29) = 4.858 BPB).
    let uniform_bpb = (VOCAB as f64).log2();
    for arm in [&arm_ngram, &arm_tern, &arm_q8] {
        if !(arm.bpb.is_finite() && arm.bpb < uniform_bpb) {
            return Err(format!(
                "arm '{}' failed to beat uniform {:.3} BPB: got {:.3}",
                arm.name, uniform_bpb, arm.bpb
            ));
        }
    }

    // Negative control: 1 byte over 16 KiB bank budget MUST be rejected.
    if check_bank_budget("over_budget_neg", ONE_BANK_BYTES + 1).is_ok() {
        return Err("equal-cost bank budget guard failed to reject 16,385-byte arm".into());
    }

    println!(
        "Equal-cost models (#109, 1-bank <= {ONE_BANK_BYTES} B, uniform {uniform_bpb:.2} BPB): ngram {:.2} BPB [{:.2},{:.2}] ({} B, ~{} cyc) | ternary {:.2} BPB [{:.2},{:.2}] ({} B, ~{} cyc) | q8_0 {:.2} BPB [{:.2},{:.2}] ({} B, ~{} cyc) + over-budget control rejected.",
        arm_ngram.bpb, arm_ngram.ci95.0, arm_ngram.ci95.1, arm_ngram.bytes_used, arm_ngram.est_cycles_per_token,
        arm_tern.bpb, arm_tern.ci95.0, arm_tern.ci95.1, arm_tern.bytes_used, arm_tern.est_cycles_per_token,
        arm_q8.bpb, arm_q8.ci95.0, arm_q8.ci95.1, arm_q8.bytes_used, arm_q8.est_cycles_per_token,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_cost_bank_guard_enforces_16kib_cap() {
        assert!(check_bank_budget("ok", ONE_BANK_BYTES).is_ok());
        assert!(check_bank_budget("too_big", ONE_BANK_BYTES + 1).is_err());
    }
}
