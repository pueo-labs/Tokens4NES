//! Evaluation rigor verifier (#86, #151):
//! - Value ladder (V0..V3) claim-wording and V1 beats-control enforcement
//! - Holm-Bonferroni (FWER) & Benjamini-Hochberg (FDR) verification
//! - Preregistered human-study plan integrity & SHA-256 stamping
//! - Tin Roof exhaustive 9/9 reachable-state, changed-physics, and deliberately
//!   imperfect partner arm checks (pure (launch, wind) decision; Wave 92 adds
//!   hidden-information playtest checks)
//! - 4-modality Closed & Open Benchmark Suite linked to source receipts

use crate::nes2::sha256_hex;
use crate::roof;
use crate::stats;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ValueTier {
    V0, // Metric with 95% confidence interval
    V1, // Beats fair authored/rule control
    V2, // Validated automatic judge
    V3, // Preregistered blinded human study
}

const V3_ONLY_PHRASES: [&str; 4] = [
    "players prefer",
    "recognizable",
    "intelligible to listeners",
    "humans prefer",
];

/// Enforce the #86 value-ladder rule: human-judgment wording requires V3.
pub fn validate_claim_wording(tier: ValueTier, claim: &str) -> Result<(), String> {
    let lower = claim.to_ascii_lowercase();
    if tier < ValueTier::V3 {
        for phrase in V3_ONLY_PHRASES {
            if lower.contains(phrase) {
                return Err(format!(
                    "claim tier {tier:?} cannot use V3-only wording '{phrase}': \"{claim}\""
                ));
            }
        }
    }
    Ok(())
}

/// Deliberately imperfect Tin Roof partner arm (#86 item 8):
/// Deterministic 7/9 (77.8%) policy that misses edge-wind extremes by 1 lane
/// to test believability vs optimality in blinded human playtests.
pub fn imperfect_roof_partner(weights: &[u8], launch: usize, wind: usize) -> usize {
    let opt = roof::decision(weights, launch, wind);
    if (launch == 0 && wind == 2) || (launch == 2 && wind == 0) {
        // Intentional 1-lane miss on opposite-edge wind extremes.
        if opt == 1 {
            launch
        } else {
            1
        }
    } else {
        opt
    }
}

#[derive(Debug, Clone, Copy)]
struct BenchmarkEntry {
    modality: &'static str,
    division: &'static str,
    name: &'static str,
    source_receipt: &'static str,
    parity: &'static str,
    tier: ValueTier,
    beats_control: bool,
    claim: &'static str,
}

/// Enforce #151: no V1 row may claim a win without beating its own control.
pub fn validate_v1_control_rule(tier: ValueTier, beats_control: bool, name: &str) -> Result<(), String> {
    if tier == ValueTier::V1 && !beats_control {
        return Err(format!(
            "benchmark entry '{name}' is labeled V1 but did not beat its authored/rule control"
        ));
    }
    Ok(())
}

const BENCHMARK_SUITE: [BenchmarkEntry; 8] = [
    BenchmarkEntry {
        modality: "language",
        division: "closed",
        name: "stories260K Q8_0 (SXROM)",
        source_receipt: "docs/verification-summary.json",
        parity: "T1/T2/T3",
        tier: ValueTier::V0,
        beats_control: false,
        claim: "Five-prompt T3 agreement with Wilson and prompt bootstrap intervals reported by t3",
    },
    BenchmarkEntry {
        modality: "language",
        division: "open",
        name: "Custom NES student (foundry)",
        source_receipt: "docs/eval-receipts.json",
        parity: "T1/T2",
        tier: ValueTier::V0,
        beats_control: false,
        claim: "Outperforms uniform baseline on held-out foundry split",
    },
    BenchmarkEntry {
        modality: "text-to-tiles",
        division: "closed",
        name: "Imagine Studio 2bpp decoder",
        source_receipt: "docs/imagine-grade.json",
        parity: "T2",
        tier: ValueTier::V0,
        beats_control: false,
        claim: "Seen-subject decoder overlap trails the fixed silhouette in imagine-grade.json",
    },
    BenchmarkEntry {
        modality: "text-to-tiles",
        division: "open",
        name: "Native scene composer (scene-compose)",
        source_receipt: "docs/native-graphics-modes.md",
        parity: "render-parity",
        tier: ValueTier::V0,
        beats_control: false,
        claim: "0 differing pixels vs compiled SXROM viewer across 256x240 frame",
    },
    BenchmarkEntry {
        modality: "text-to-speech",
        division: "closed",
        name: "Pip Voice Booth (word-context G2P)",
        source_receipt: "docs/voice-study.json",
        parity: "T2",
        tier: ValueTier::V0,
        beats_control: false,
        claim: "Measured phone error rate with word-family bootstrap 95% CI",
    },
    BenchmarkEntry {
        modality: "text-to-speech",
        division: "open",
        name: "2A03 Formant Score Player (#85)",
        source_receipt: "docs/voice-booth-replay.json",
        parity: "render-parity",
        tier: ValueTier::V1,
        beats_control: true,
        claim: "6.41 dB MRT consonant separation vs 0.00 dB letter-only control at 0.80% CPU",
    },
    BenchmarkEntry {
        modality: "decisions",
        division: "closed",
        name: "Tin Roof Rally (roof_policy.bin)",
        source_receipt: "docs/preregistration/tin-roof-partner-blind.md",
        parity: "T2",
        tier: ValueTier::V1,
        beats_control: true,
        claim: "9/9 optimal landings vs 5/9 launch-only baseline; blinded playtest preregistered",
    },
    BenchmarkEntry {
        modality: "decisions",
        division: "open",
        name: "Tool-Intent Int8 Classifier (#138)",
        source_receipt: "docs/tool-routing.md",
        parity: "host-eval",
        tier: ValueTier::V0,
        beats_control: false,
        claim: "10/11 accuracy with 0 false calls vs 11/11 deterministic rules control",
    },
];

const REQUIRED_PREREG_SECTIONS: [&str; 6] = [
    "## Primary Endpoint",
    "## Controls",
    "## Sample Size",
    "## Blinding",
    "## Stopping Rule",
    "## Multiple Testing",
];

fn verify_preregistration(root: &Path, rel: &str) -> Result<String, String> {
    let path = root.join(rel);
    let body = fs::read_to_string(&path)
        .map_err(|e| format!("missing preregistration plan {rel}: {e}"))?;
    for sec in REQUIRED_PREREG_SECTIONS {
        if !body.contains(sec) {
            return Err(format!("preregistration {rel} missing required section '{sec}'"));
        }
    }
    Ok(sha256_hex(body.as_bytes()))
}

pub fn check_t2_tables(root: &Path, sx: f64, mmc: f64) -> Result<(), String> {
    for (file, prefix, value) in [
        ("README.md", "| T2 token |", format!("{sx:.2} s/token SXROM, {mmc:.2} s/token MMC5")),
        ("docs/math.md", "| 5 presets x 8 tokens | SXROM", format!("| {sx:.2} s |")),
        ("docs/math.md", "| 5 presets x 8 tokens | EWROM", format!("| {mmc:.2} s |")),
        ("docs/verification.md", "| **T1 + T2** Stock SXROM", format!("**{sx:.2} s/tok** mean")),
        ("docs/verification.md", "| **T1 + T2** Stock MMC5", format!("**{mmc:.2} s/tok** mean")),
    ] {
        let text = fs::read_to_string(root.join(file)).map_err(|e| e.to_string())?;
        let mut rows = text.lines().filter(|line| line.starts_with(prefix));
        if !rows.next().is_some_and(|line| line.contains(&value)) || rows.next().is_some() {
            return Err(format!("{file}: expected one {prefix} row with {value}"));
        }
    }
    Ok(())
}

/// The stock CI run supplies actual positions, rather than a second fixture.
pub fn check_t3_row(readme: &str, hits: usize, n: usize, kl: f64, saturations: usize) -> Result<(), String> {
    let pct = 100.0 * hits as f64 / n as f64;
    let expected = format!("PASS, {pct:.2}% top-1 ({hits}/{n}), mean KL {kl:.6} nats, {saturations} saturations");
    let mut rows = readme.lines().filter(|line| line.starts_with("| T3 fidelity |"));
    if rows.next().and_then(|line| line.split('|').nth(3)).map(str::trim) != Some(expected.as_str())
        || rows.next().is_some()
    {
        return Err(format!("expected one README T3 fidelity result: {expected}"));
    }
    Ok(())
}

fn check_overlap(json: &str, tier: ValueTier) -> Result<(), String> {
    let report: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let score = |key: &str| {
        report["seen_subjects"][key].as_f64().filter(|v| (0.0..=1.0).contains(v))
            .ok_or_else(|| format!("invalid seen-subject overlap: {key}"))
    };
    let decoder = score("decoder")?;
    let fixed = score("fixed")?;
    if decoder >= fixed || tier != ValueTier::V0 {
        return Err(format!("review Imagine claim and tier: decoder {decoder}, fixed {fixed}"));
    }
    Ok(())
}

pub fn check(root: &Path) -> Result<(), String> {
    let grade = fs::read_to_string(root.join("docs/imagine-grade.json")).map_err(|e| e.to_string())?;
    let imagine = BENCHMARK_SUITE.iter().find(|e| e.modality == "text-to-tiles" && e.division == "closed")
        .ok_or("missing closed Imagine benchmark")?;
    check_overlap(&grade, imagine.tier)?;

    // 2. Verify Holm-Bonferroni and Benjamini-Hochberg monotonicity & bounds.
    let raw_p = [0.008, 0.021, 0.045, 0.190];
    let holm = stats::holm_bonferroni_adjust(&raw_p);
    let bh = stats::benjamini_hochberg_adjust(&raw_p);
    for i in 0..raw_p.len() {
        if bh[i] > holm[i] + 1e-12 || holm[i] < raw_p[i] - 1e-12 {
            return Err(format!("multiple-testing ordering violated at {i}"));
        }
    }

    // 3. Verify Tin Roof exhaustive 9/9 reachable-state policy, changed-physics
    //    adaptation, and deliberately imperfect partner arm.
    //    Note (#151): `roof::decision(&weights, launch, wind)` is a pure function
    //    of (launch, wind) with no hidden-state input; real hidden-information
    //    playtest checks are tracked separately in ROADMAP Wave 92.
    let weights = roof::train()?;
    let truth = [0usize, 0, 1, 0, 1, 2, 1, 2, 2];
    let mut imperfect_correct = 0usize;
    for launch in 0..3 {
        for wind in 0..3 {
            let expected = truth[launch * 3 + wind];
            let base = roof::decision(&weights, launch, wind);
            if base != expected {
                return Err(format!("Tin Roof exhaustive check failed at ({launch},{wind})"));
            }
            if imperfect_roof_partner(&weights, launch, wind) == expected {
                imperfect_correct += 1;
            }
        }
    }
    if imperfect_correct != 7 {
        return Err(format!(
            "Tin Roof rigor check mismatch: imperfect={imperfect_correct}/9"
        ));
    }
    let panel = roof::panel()?;
    if panel.len() != 2
        || panel[0]["correct"]["frozen"] != 9
        || panel[1]["correct"]["frozen"] != 3
        || panel[1]["correct"]["retrained"] != 9
    {
        return Err("Tin Roof changed-physics panel regression".into());
    }

    // 4. Verify committed preregistration plans and compute SHA-256 stamps.
    let h_imagine = verify_preregistration(root, "docs/preregistration/imagine-caption-choice.md")?;
    let h_roof = verify_preregistration(root, "docs/preregistration/tin-roof-partner-blind.md")?;

    // 5. Verify 4-modality Closed/Open benchmark suite, receipt links, V1 beats-control rule,
    //    and value-ladder wording gate (#86, #151).
    for entry in &BENCHMARK_SUITE {
        if entry.source_receipt.is_empty() || entry.parity.is_empty() {
            return Err(format!("incomplete benchmark entry: {}", entry.name));
        }
        if !root.join(entry.source_receipt).is_file() {
            return Err(format!(
                "benchmark entry '{}' references missing receipt '{}'",
                entry.name, entry.source_receipt
            ));
        }
        validate_v1_control_rule(entry.tier, entry.beats_control, entry.name)?;
        validate_claim_wording(entry.tier, entry.claim)?;
    }
    // Verify all 4 modalities have both closed and open divisions.
    for modality in ["language", "text-to-tiles", "text-to-speech", "decisions"] {
        for division in ["closed", "open"] {
            if !BENCHMARK_SUITE
                .iter()
                .any(|e| e.modality == modality && e.division == division)
            {
                return Err(format!("missing benchmark entry for {modality}/{division}"));
            }
        }
    }
    // Negative controls: V0/V1/V2 claims using V3-only wording MUST be rejected; V3 allowed.
    for tier in [ValueTier::V0, ValueTier::V1, ValueTier::V2] {
        if validate_claim_wording(tier, "Players prefer this model").is_ok() {
            return Err(format!(
                "value-ladder wording guard failed to reject V3 wording on {tier:?} claim"
            ));
        }
    }
    validate_claim_wording(ValueTier::V3, "Players prefer this model")?;

    println!(
        "Eval rigor (#86, #151): Imagine overlap receipt checked; Holm/BH verified; Tin Roof 9/9 exhaustive + imperfect arm {}/9; prereg plans imagine={} roof={}; 4-modality Closed/Open receipt-linked suite (8 entries) + V1 control + V3 wording guards PASSED.",
        imperfect_correct,
        &h_imagine[..12],
        &h_roof[..12],
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn published_mapper_means_are_distinct() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(check_t2_tables(&root, 1.0, 1.0).is_err());
        assert!(check_t2_tables(&root, 1.0, 2.0).is_err());
    }

    #[test]
    fn reject_stale_or_ambiguous_t3_rows() {
        let row = "| T3 fidelity | reference | PASS, 97.92% top-1 (235/240), mean KL 0.003737 nats, 0 saturations |";
        let check = |text: &str| check_t3_row(text, 235, 240, 0.003737, 0);
        check(row).unwrap();
        assert!(check(&row.replace("235", "232")).is_err());
        assert!(check(&row.replace("3737", "3738")).is_err());
        assert!(check(&format!("{row}\n{row}")).is_err());
        assert!(check("").is_err());
    }

    #[test]
    fn overlap_loss_cannot_support_a_win() {
        let report = r#"{"seen_subjects":{"decoder":0.326,"fixed":0.344}}"#;
        check_overlap(report, ValueTier::V0).unwrap();
        assert!(check_overlap(report, ValueTier::V1).is_err());
        assert!(check_overlap(&report.replace("326", "344"), ValueTier::V0).is_err());
        assert!(check_overlap(&report.replace("326", "350"), ValueTier::V0).is_err());
        assert!(check_overlap("{}", ValueTier::V0).is_err());
    }

    #[test]
    fn value_ladder_blocks_v3_wording_on_lower_tiers() {
        assert!(validate_claim_wording(ValueTier::V0, "Subjects are recognizable").is_err());
        assert!(validate_claim_wording(ValueTier::V1, "Players prefer the learned partner").is_err());
        assert!(validate_claim_wording(ValueTier::V2, "Speech is intelligible to listeners").is_err());
        assert!(validate_claim_wording(ValueTier::V3, "Players prefer the learned partner").is_ok());
    }

    #[test]
    fn v1_tier_rejects_losing_control() {
        assert!(validate_v1_control_rule(ValueTier::V1, false, "losing-candidate").is_err());
        assert!(validate_v1_control_rule(ValueTier::V1, true, "winning-candidate").is_ok());
        assert!(validate_v1_control_rule(ValueTier::V0, false, "honest-v0").is_ok());
    }

    #[test]
    fn imperfect_partner_is_distinct_from_optimal_and_baseline() {
        let w = roof::train().unwrap();
        let truth = [0usize, 0, 1, 0, 1, 2, 1, 2, 2];
        let mut score = 0;
        for launch in 0..3 {
            for wind in 0..3 {
                if imperfect_roof_partner(&w, launch, wind) == truth[launch * 3 + wind] {
                    score += 1;
                }
            }
        }
        assert_eq!(score, 7);
    }
}
