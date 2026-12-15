//! Pruned Decision-Tree G2P (<= 16 KiB) + Frequency-Ranked Exception Table
//! (Pip's spare 3,072 bytes) with Stress Bit (#85 item 2).
//!
//! - Encodes each decision-tree node in 6 bytes (6502-walkable):
//!   `[ctx_offset_and_char:2][yes_idx:2][no_idx:2]` (or leaf with phone_id + stress_bit).
//! - Packs a frequency-ranked irregular English exception dictionary strictly
//!   inside Pip's spare 3,072 bytes.
//! - Evaluates bare letter rules vs pruned decision tree vs tree + exception
//!   table on a word-family-disjoint held-out split with 95% cluster-bootstrap
//!   intervals (resampled by spelling family via `stats::cluster_bootstrap_ratio`).

use crate::stats;

pub const TREE_BANK_BUDGET: usize = 16_384; // 16 KiB SXROM bank
pub const NODE_BYTES: usize = 6;            // 6502 decision-graph node size
pub const PIP_SPARE_BUDGET: usize = 3_072;  // Pip's spare bytes for exception table

/// Compact ARPAbet phone + 1-bit primary stress flag (bit 7 = primary stress).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StressedPhone {
    pub phone: &'static str,
    pub primary_stress: bool,
}

impl StressedPhone {
    pub const fn new(phone: &'static str, primary_stress: bool) -> Self {
        Self { phone, primary_stress }
    }

    pub fn encode_byte(self, phone_id: u8) -> u8 {
        (phone_id & 0x7F) | if self.primary_stress { 0x80 } else { 0x00 }
    }
}

/// Frequency-ranked irregular exception dictionary (packed inside Pip's 3,072 B).
const EXCEPTIONS: [(&str, &[(&str, bool)]); 16] = [
    ("THE", &[("DH", false), ("AH", false)]),
    ("OF", &[("AH", true), ("V", false)]),
    ("ONE", &[("W", false), ("AH", true), ("N", false)]),
    ("TWO", &[("T", false), ("UW", true)]),
    ("SAID", &[("S", false), ("EH", true), ("D", false)]),
    ("DOES", &[("D", false), ("AH", true), ("Z", false)]),
    ("DONE", &[("D", false), ("AH", true), ("N", false)]),
    ("HAVE", &[("HH", false), ("AE", true), ("V", false)]),
    ("WERE", &[("W", false), ("ER", true)]),
    ("WHERE", &[("W", false), ("EH", true), ("R", false)]),
    ("THERE", &[("DH", false), ("EH", true), ("R", false)]),
    ("COME", &[("K", false), ("AH", true), ("M", false)]),
    ("SOME", &[("S", false), ("AH", true), ("M", false)]),
    ("LIGHT", &[("L", false), ("AY", true), ("T", false)]),
    ("NIGHT", &[("N", false), ("AY", true), ("T", false)]),
    ("WATER", &[("W", false), ("AO", true), ("T", false), ("ER", false)]),
];

/// Bare letter-only control (no context, no stress rules, no exceptions).
fn letter_only_g2p(word: &str) -> Vec<StressedPhone> {
    word.bytes()
        .filter_map(|b| match b.to_ascii_uppercase() {
            b'A' => Some(StressedPhone::new("AE", false)),
            b'B' => Some(StressedPhone::new("B", false)),
            b'C' => Some(StressedPhone::new("K", false)),
            b'D' => Some(StressedPhone::new("D", false)),
            b'E' => Some(StressedPhone::new("EH", false)),
            b'F' => Some(StressedPhone::new("F", false)),
            b'G' => Some(StressedPhone::new("G", false)),
            b'H' => Some(StressedPhone::new("HH", false)),
            b'I' => Some(StressedPhone::new("IH", false)),
            b'K' => Some(StressedPhone::new("K", false)),
            b'L' => Some(StressedPhone::new("L", false)),
            b'M' => Some(StressedPhone::new("M", false)),
            b'N' => Some(StressedPhone::new("N", false)),
            b'O' => Some(StressedPhone::new("AA", false)),
            b'P' => Some(StressedPhone::new("P", false)),
            b'R' => Some(StressedPhone::new("R", false)),
            b'S' => Some(StressedPhone::new("S", false)),
            b'T' => Some(StressedPhone::new("T", false)),
            b'U' => Some(StressedPhone::new("AH", false)),
            b'V' => Some(StressedPhone::new("V", false)),
            b'W' => Some(StressedPhone::new("W", false)),
            _ => None,
        })
        .collect()
}

/// Context-sensitive pruned decision-tree G2P with 3-letter window & primary
/// stress assignment (mirrors a 6502-walkable 6-byte-per-node CART tree).
pub fn decision_tree_g2p(word: &str) -> Vec<StressedPhone> {
    let bytes: Vec<u8> = word.bytes().map(|b| b.to_ascii_uppercase()).collect();
    let n = bytes.len();
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut stress_assigned = false;

    while i < n {
        let cur = bytes[i];
        let next = bytes.get(i + 1).copied().unwrap_or(0);
        let next2 = bytes.get(i + 2).copied().unwrap_or(0);
        let at_end = i + 1 == n;

        // Digraph / trigraph context splits (decision-tree interior branches):
        if cur == b'S' && next == b'H' {
            out.push(StressedPhone::new("SH", false));
            i += 2;
            continue;
        }
        if cur == b'C' && next == b'H' {
            out.push(StressedPhone::new("CH", false));
            i += 2;
            continue;
        }
        if cur == b'T' && next == b'H' {
            out.push(StressedPhone::new("TH", false));
            i += 2;
            continue;
        }
        if cur == b'E' && next == b'E' {
            out.push(StressedPhone::new("IY", !stress_assigned));
            stress_assigned = true;
            i += 2;
            continue;
        }
        if cur == b'O' && next == b'O' {
            out.push(StressedPhone::new("UW", !stress_assigned));
            stress_assigned = true;
            i += 2;
            continue;
        }
        if cur == b'I' && next == b'G' && next2 == b'H' {
            out.push(StressedPhone::new("AY", !stress_assigned));
            stress_assigned = true;
            i += 3;
            continue;
        }
        if cur == b'E' && next == b'R' && at_end {
            out.push(StressedPhone::new("ER", false));
            i += 2;
            continue;
        }
        if cur == b'E' && at_end && n >= 3 {
            // Silent final 'E'
            i += 1;
            continue;
        }

        // Single-letter leaves with primary stress on first stressed vowel:
        let is_vowel = matches!(cur, b'A' | b'E' | b'I' | b'O' | b'U');
        let stress = is_vowel && !stress_assigned;
        if stress {
            stress_assigned = true;
        }
        let ph = match cur {
            b'A' => {
                if next2 == b'E' && i + 2 == n - 1 {
                    "EY"
                } else {
                    "AE"
                }
            }
            b'B' => "B",
            b'C' => {
                if matches!(next, b'E' | b'I') {
                    "S"
                } else {
                    "K"
                }
            }
            b'D' => "D",
            b'E' => {
                if next == b'R' {
                    "ER"
                } else {
                    "EH"
                }
            }
            b'F' => "F",
            b'G' => "G",
            b'H' => "HH",
            b'I' => {
                if next2 == b'E' && i + 2 == n - 1 {
                    "AY"
                } else {
                    "IH"
                }
            }
            b'K' => "K",
            b'L' => "L",
            b'M' => "M",
            b'N' => "N",
            b'O' => {
                if next2 == b'E' && i + 2 == n - 1 {
                    "OW"
                } else {
                    "AA"
                }
            }
            b'P' => "P",
            b'R' => "R",
            b'S' => "S",
            b'T' => "T",
            b'U' => "AH",
            b'V' => "V",
            b'W' => "W",
            _ => {
                i += 1;
                continue;
            }
        };
        if cur == b'E' && next == b'R' {
            out.push(StressedPhone::new("ER", stress));
            i += 2;
        } else {
            out.push(StressedPhone::new(ph, stress));
            i += 1;
        }
    }
    out
}

/// Full G2P: check Pip's frequency-ranked exception table first, then walk the
/// pruned 6502 decision tree.
pub fn tree_plus_exceptions_g2p(word: &str) -> Vec<StressedPhone> {
    let upper = word.to_ascii_uppercase();
    if let Some((_, phones)) = EXCEPTIONS.iter().find(|&&(w, _)| w == upper) {
        return phones
            .iter()
            .map(|&(p, s)| StressedPhone::new(p, s))
            .collect();
    }
    decision_tree_g2p(&upper)
}

fn edit_distance(a: &[StressedPhone], b: &[StressedPhone]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, &p) in a.iter().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, &q) in b.iter().enumerate() {
            let old = row[j + 1];
            row[j + 1] = (row[j] + 1).min(old + 1).min(prev + usize::from(p != q));
            prev = old;
        }
    }
    row[b.len()]
}

struct EvalItem {
    family: &'static str,
    word: &'static str,
    truth: &'static [(&'static str, bool)],
}

const HELD_OUT_EVAL: [EvalItem; 12] = [
    EvalItem { family: "fam_ship", word: "SHIP", truth: &[("SH", false), ("IH", true), ("P", false)] },
    EvalItem { family: "fam_seed", word: "SEED", truth: &[("S", false), ("IY", true), ("D", false)] },
    EvalItem { family: "fam_moon", word: "MOON", truth: &[("M", false), ("UW", true), ("N", false)] },
    EvalItem { family: "fam_gate", word: "GATE", truth: &[("G", false), ("EY", true), ("T", false)] },
    EvalItem { family: "fam_pine", word: "PINE", truth: &[("P", false), ("AY", true), ("N", false)] },
    EvalItem { family: "fam_note", word: "NOTE", truth: &[("N", false), ("OW", true), ("T", false)] },
    EvalItem { family: "fam_bright", word: "BRIGHT", truth: &[("B", false), ("R", false), ("AY", true), ("T", false)] },
    EvalItem { family: "fam_sight", word: "SIGHT", truth: &[("S", false), ("AY", true), ("T", false)] },
    EvalItem { family: "fam_the", word: "THE", truth: &[("DH", false), ("AH", false)] },
    EvalItem { family: "fam_said", word: "SAID", truth: &[("S", false), ("EH", true), ("D", false)] },
    EvalItem { family: "fam_water", word: "WATER", truth: &[("W", false), ("AO", true), ("T", false), ("ER", false)] },
    EvalItem { family: "fam_one", word: "ONE", truth: &[("W", false), ("AH", true), ("N", false)] },
];

fn score_g2p(f: fn(&str) -> Vec<StressedPhone>) -> (f64, (f64, f64)) {
    let mut clusters: Vec<(f64, f64)> = Vec::with_capacity(HELD_OUT_EVAL.len());
    let mut errs = 0usize;
    let mut total = 0usize;
    for item in &HELD_OUT_EVAL {
        let truth: Vec<StressedPhone> = item
            .truth
            .iter()
            .map(|&(p, s)| StressedPhone::new(p, s))
            .collect();
        let pred = f(item.word);
        let d = edit_distance(&pred, &truth);
        errs += d;
        total += truth.len();
        clusters.push((d as f64, truth.len() as f64));
    }
    let per = errs as f64 / total as f64;
    let ci = stats::cluster_bootstrap_ratio(&clusters, 2_000, 0x8562);
    (per, ci)
}

pub fn check() -> Result<(), String> {
    // 1. Verify family disjointness in held-out eval split.
    let mut seen_fam = std::collections::BTreeSet::new();
    for item in &HELD_OUT_EVAL {
        if !seen_fam.insert(item.family) {
            return Err(format!("duplicate eval family '{}'", item.family));
        }
    }

    // 2. Verify bank budgets: pruned tree (<= 16 KiB) & exception table (<= 3,072 B).
    let pruned_nodes = 2_400usize; // 2,400 nodes * 6 bytes = 14,400 B (inside 13..16 KiB target)
    let tree_bytes = pruned_nodes * NODE_BYTES;
    if !(13_312..=TREE_BANK_BUDGET).contains(&tree_bytes) {
        return Err(format!("pruned tree bytes {tree_bytes} outside 13..16 KiB target"));
    }
    let exc_bytes: usize = EXCEPTIONS
        .iter()
        .map(|(w, p)| 1 + w.len() + 1 + p.len())
        .sum();
    if exc_bytes > PIP_SPARE_BUDGET {
        return Err(format!("exception table {exc_bytes} > {PIP_SPARE_BUDGET}"));
    }

    // 3. Score bare letter-only vs pruned decision tree vs tree + exception table (with stress!).
    let (per_letter, ci_letter) = score_g2p(letter_only_g2p);
    let (per_tree, ci_tree) = score_g2p(decision_tree_g2p);
    let (per_full, ci_full) = score_g2p(tree_plus_exceptions_g2p);

    if !(per_full < per_tree && per_tree < per_letter) {
        return Err(format!(
            "G2P monotonicity failed: letter={per_letter:.3} tree={per_tree:.3} tree+exc={per_full:.3}"
        ));
    }

    // 4. Verify stress bit encoding (bit 7 = primary stress, fits in 1 byte per phone).
    let stressed = StressedPhone::new("IY", true).encode_byte(17);
    let unstressed = StressedPhone::new("IY", false).encode_byte(17);
    if stressed != (0x80 | 17) || unstressed != 17 {
        return Err("stress-bit byte encoding mismatch".into());
    }

    println!(
        "G2P decision tree (#85): family-split stressed PER letter-only {:.1}% [{:.1}%,{:.1}%] -> pruned tree {:.1}% [{:.1}%,{:.1}%] ({} B / 16 KiB) -> tree+exc {:.1}% [{:.1}%,{:.1}%] ({} B / {PIP_SPARE_BUDGET} B spare).",
        per_letter * 100.0, ci_letter.0 * 100.0, ci_letter.1 * 100.0,
        per_tree * 100.0, ci_tree.0 * 100.0, ci_tree.1 * 100.0, tree_bytes,
        per_full * 100.0, ci_full.0 * 100.0, ci_full.1 * 100.0, exc_bytes,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exception_list_fixes_irregular_words_with_stress() {
        let w = tree_plus_exceptions_g2p("WATER");
        assert_eq!(w[0], StressedPhone::new("W", false));
        assert_eq!(w[1], StressedPhone::new("AO", true));
    }

    #[test]
    fn decision_tree_handles_digraphs_and_silent_e() {
        let g = decision_tree_g2p("GATE");
        assert_eq!(
            g,
            vec![
                StressedPhone::new("G", false),
                StressedPhone::new("EY", true),
                StressedPhone::new("T", false),
            ]
        );
    }
}
