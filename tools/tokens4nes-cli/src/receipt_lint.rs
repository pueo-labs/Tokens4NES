//! Receipt-generated verification summary and tier-label linter (#151).
//!
//! - Validates `docs/verification-summary.json` against `docs/eval-receipts.json`
//!   (requiring explicit `tier`, `wave`, `workload`, `forward_pass`, and distinct
//!   SXROM / MMC5 ROM digests on every `T1` and `T2` row).
//! - Generates the `<!-- verification-summary -->` table in `README.md` directly
//!   from `docs/verification-summary.json` and fails closed on drift (with guarded
//!   `--write` support refused when `GITHUB_ACTIONS` is set).
//! - Cross-checks headline T2 and T3 figures across `README.md`, `docs/math.md`,
//!   `docs/verification.md`, and `skills/*/SKILL.md`.
//! - Rejects misapplied `T1`/`T2` labels on non-model receipts (`docs/kv-ring.md`,
//!   `docs/native-graphics-modes.md`, and their Rust modules).

use crate::eval_rigor;
use serde_json::Value;
use std::fs;
use std::path::Path;

pub const SUMMARY_RECEIPT_PATH: &str = "docs/verification-summary.json";
const OPEN_MARKER: &str = "<!-- verification-summary -->";
const CLOSE_MARKER: &str = "<!-- /verification-summary -->";

const ALLOWED_TIERS: &[&str] = &[
    "T0",
    "T1",
    "T2",
    "T3",
    "V0",
    "V1",
    "V2",
    "V3",
    "render-parity",
    "synthetic-fixture",
    "host-eval",
];

#[derive(Debug, Clone, PartialEq)]
pub struct SummaryMetrics {
    pub wave: String,
    pub sxrom_rom_sha256: String,
    pub mmc5_rom_sha256: String,
    pub matvec_cycles_per_mac: f64,
    pub t1_matched: usize,
    pub t1_total: usize,
    pub t2_matched: usize,
    pub t2_total: usize,
    pub sxrom_mean_s: f64,
    pub mmc5_mean_s: f64,
    pub t3_hits: usize,
    pub t3_total: usize,
    pub t3_mean_kl: f64,
    pub t3_saturations: usize,
}

fn req_str<'a>(v: &'a Value, key: &str, ctx: &str) -> Result<&'a str, String> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("{ctx}: missing or empty string field '{key}'"))
}

fn req_f64(v: &Value, key: &str, ctx: &str) -> Result<f64, String> {
    v.get(key)
        .and_then(Value::as_f64)
        .filter(|x| x.is_finite())
        .ok_or_else(|| format!("{ctx}: missing or non-finite numeric field '{key}'"))
}

fn req_usize(v: &Value, key: &str, ctx: &str) -> Result<usize, String> {
    let n = v
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("{ctx}: missing integer field '{key}'"))?;
    usize::try_from(n).map_err(|_| format!("{ctx}: integer overflow on '{key}'"))
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Validate `docs/verification-summary.json` against `docs/eval-receipts.json`
/// and return the extracted metrics used to render the `README.md` table.
pub fn validate_summary_json(summary_text: &str, eval_text: &str) -> Result<SummaryMetrics, String> {
    let summary: Value = serde_json::from_str(summary_text)
        .map_err(|e| format!("parse {SUMMARY_RECEIPT_PATH}: {e}"))?;
    let eval: Value = serde_json::from_str(eval_text)
        .map_err(|e| format!("parse docs/eval-receipts.json: {e}"))?;

    let wave = req_str(&summary, "wave", SUMMARY_RECEIPT_PATH)?.to_string();
    let sxrom_sha = req_str(&summary, "sxrom_rom_sha256", SUMMARY_RECEIPT_PATH)?.to_string();
    let mmc5_sha = req_str(&summary, "mmc5_rom_sha256", SUMMARY_RECEIPT_PATH)?.to_string();
    if !is_sha256_hex(&sxrom_sha) || !is_sha256_hex(&mmc5_sha) {
        return Err(format!(
            "{SUMMARY_RECEIPT_PATH}: sxrom_rom_sha256 and mmc5_rom_sha256 must be 64-hex SHA-256 digests"
        ));
    }
    if sxrom_sha == mmc5_sha {
        return Err(format!(
            "{SUMMARY_RECEIPT_PATH}: SXROM and MMC5 ROM digests must be distinct"
        ));
    }
    let eval_sx = req_str(&eval, "sxrom_rom_sha256", "docs/eval-receipts.json")?;
    let eval_m5 = req_str(&eval, "mmc5_rom_sha256", "docs/eval-receipts.json")?;
    if sxrom_sha != eval_sx || mmc5_sha != eval_m5 {
        return Err(format!(
            "{SUMMARY_RECEIPT_PATH}: ROM digests disagree with docs/eval-receipts.json"
        ));
    }

    let rows = summary
        .get("rows")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{SUMMARY_RECEIPT_PATH}: missing 'rows' array"))?;
    if rows.len() != 4 {
        return Err(format!(
            "{SUMMARY_RECEIPT_PATH}: expected 4 rows (T0..T3), got {}",
            rows.len()
        ));
    }

    let mut matvec = None;
    let mut t1 = None;
    let mut t2 = None;
    let mut t3 = None;

    for (idx, row) in rows.iter().enumerate() {
        let ctx = format!("{SUMMARY_RECEIPT_PATH} rows[{idx}]");
        let tier = req_str(row, "tier", &ctx)?;
        if !ALLOWED_TIERS.contains(&tier) {
            return Err(format!("{ctx}: unsupported tier '{tier}'"));
        }
        let _ = req_str(row, "label", &ctx)?;
        let _ = req_str(row, "what_must_match", &ctx)?;
        let _ = req_str(row, "workload", &ctx)?;
        let _ = req_str(row, "forward_pass", &ctx)?;
        let status = req_str(row, "status", &ctx)?;
        if status != "PASS" {
            return Err(format!("{ctx}: status must be PASS, got '{status}'"));
        }
        // #151 gate: every T1 or T2 label must name a forward pass and separate SXROM & MMC5 ROM digests.
        if tier == "T1" || tier == "T2" {
            let r_sx = req_str(row, "sxrom_rom_sha256", &ctx)?;
            let r_m5 = req_str(row, "mmc5_rom_sha256", &ctx)?;
            if r_sx != sxrom_sha || r_m5 != mmc5_sha {
                return Err(format!(
                    "{ctx}: {tier} row ROM digests do not match top-level SXROM/MMC5 digests"
                ));
            }
        }
        match tier {
            "T0" => {
                matvec = Some(req_f64(row, "matvec_qsq_cycles_per_mac", &ctx)?);
            }
            "T1" => {
                t1 = Some((
                    req_usize(row, "layers_matched", &ctx)?,
                    req_usize(row, "layers_total", &ctx)?,
                ));
            }
            "T2" => {
                t2 = Some((
                    req_usize(row, "tokens_matched", &ctx)?,
                    req_usize(row, "tokens_total", &ctx)?,
                    req_f64(row, "sxrom_mean_s_per_tok", &ctx)?,
                    req_f64(row, "mmc5_mean_s_per_tok", &ctx)?,
                ));
            }
            "T3" => {
                t3 = Some((
                    req_usize(row, "top1_hits", &ctx)?,
                    req_usize(row, "top1_total", &ctx)?,
                    req_f64(row, "mean_kl_nats", &ctx)?,
                    req_usize(row, "saturations", &ctx)?,
                ));
            }
            other => {
                return Err(format!(
                    "{ctx}: unexpected tier '{other}' in README summary rows"
                ));
            }
        }
    }

    let non_model = summary
        .get("non_model_parity_receipts")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            format!("{SUMMARY_RECEIPT_PATH}: missing 'non_model_parity_receipts' array")
        })?;
    for (idx, item) in non_model.iter().enumerate() {
        let ctx = format!("{SUMMARY_RECEIPT_PATH} non_model_parity_receipts[{idx}]");
        let tier = req_str(item, "tier", &ctx)?;
        if tier == "T1" || tier == "T2" {
            return Err(format!(
                "{ctx}: non-model receipt cannot carry model tier '{tier}'"
            ));
        }
        if !ALLOWED_TIERS.contains(&tier) {
            return Err(format!("{ctx}: unsupported tier '{tier}'"));
        }
        let _ = req_str(item, "doc", &ctx)?;
        let _ = req_str(item, "source", &ctx)?;
    }

    let matvec_cycles_per_mac = matvec.ok_or("missing T0 row in verification-summary.json")?;
    let (t1_matched, t1_total) = t1.ok_or("missing T1 row in verification-summary.json")?;
    let (t2_matched, t2_total, sxrom_mean_s, mmc5_mean_s) =
        t2.ok_or("missing T2 row in verification-summary.json")?;
    let (t3_hits, t3_total, t3_mean_kl, t3_saturations) =
        t3.ok_or("missing T3 row in verification-summary.json")?;

    Ok(SummaryMetrics {
        wave,
        sxrom_rom_sha256: sxrom_sha,
        mmc5_rom_sha256: mmc5_sha,
        matvec_cycles_per_mac,
        t1_matched,
        t1_total,
        t2_matched,
        t2_total,
        sxrom_mean_s,
        mmc5_mean_s,
        t3_hits,
        t3_total,
        t3_mean_kl,
        t3_saturations,
    })
}

/// Render the canonical Markdown table for `README.md` from `SummaryMetrics`.
pub fn render_readme_table(m: &SummaryMetrics) -> String {
    let pct = 100.0 * m.t3_hits as f64 / m.t3_total as f64;
    format!(
        "| Tier | What must match | Current result |\n\
         | --- | --- | --- |\n\
         | T0 kernel | Each 6502 kernel against the integer reference under `sim65 -c` | PASS, bit exact; quarter-square matvec {:.2} cycles per MAC |\n\
         | T1 layer | Per-layer activations of the built ROMs | PASS, {}/{} layers on SXROM and MMC5 |\n\
         | T2 token | Generated token IDs and running CRC-16 | PASS, {}/{} tokens per mapper; {:.2} s/token SXROM, {:.2} s/token MMC5 (mean, T2 exact) |\n\
         | T3 fidelity | Integer reference against the float model | PASS, {:.2}% top-1 ({}/{}), mean KL {:.6} nats, {} saturations |",
        m.matvec_cycles_per_mac,
        m.t1_matched,
        m.t1_total,
        m.t2_matched,
        m.t2_total,
        m.sxrom_mean_s,
        m.mmc5_mean_s,
        pct,
        m.t3_hits,
        m.t3_total,
        m.t3_mean_kl,
        m.t3_saturations,
    )
}

/// Replace the `<!-- verification-summary --> ... <!-- /verification-summary -->`
/// block inside `doc` with `rendered`.
pub fn splice_marked_block(doc: &str, rendered: &str) -> Result<String, String> {
    let start = doc
        .find(OPEN_MARKER)
        .ok_or_else(|| format!("README.md missing {OPEN_MARKER}"))?;
    let after_open = start + OPEN_MARKER.len();
    let end = doc[after_open..]
        .find(CLOSE_MARKER)
        .map(|rel| after_open + rel)
        .ok_or_else(|| format!("README.md missing {CLOSE_MARKER}"))?;
    let mut out = String::with_capacity(doc.len() + rendered.len());
    out.push_str(&doc[..after_open]);
    out.push('\n');
    out.push_str(rendered);
    out.push('\n');
    out.push_str(&doc[end..]);
    Ok(out)
}

/// Reject forbidden `T1/T2` claims in non-model parity files and require their honest tier tag.
pub fn lint_non_model_tier(path_label: &str, content: &str, required_tier: &str) -> Result<(), String> {
    if content.contains("T1/T2") || content.contains("T1 / T2") {
        return Err(format!(
            "{path_label}: non-model parity check must not claim 'T1/T2' (expected '{required_tier}')"
        ));
    }
    if !content.contains(required_tier) {
        return Err(format!(
            "{path_label}: missing explicit honest tier label '{required_tier}'"
        ));
    }
    Ok(())
}

/// Verify receipt-generated `README.md` table, cross-doc T2/T3 consistency,
/// non-model tier labels, and skill accuracy (`cargo t4n receipt-lint [--write]`).
pub fn check(root: &Path, write: bool) -> Result<(), String> {
    if write && std::env::var_os("GITHUB_ACTIONS").is_some() {
        return Err("receipt-lint --write is not allowed in CI (GITHUB_ACTIONS is set)".into());
    }
    let summary_text = fs::read_to_string(root.join(SUMMARY_RECEIPT_PATH))
        .map_err(|e| format!("read {SUMMARY_RECEIPT_PATH}: {e}"))?;
    let eval_text = fs::read_to_string(root.join("docs/eval-receipts.json"))
        .map_err(|e| format!("read docs/eval-receipts.json: {e}"))?;
    let metrics = validate_summary_json(&summary_text, &eval_text)?;

    let readme_path = root.join("README.md");
    let readme = fs::read_to_string(&readme_path)
        .map_err(|e| format!("read README.md: {e}"))?;
    let rendered = render_readme_table(&metrics);
    let expected_readme = splice_marked_block(&readme, &rendered)?;

    if readme != expected_readme {
        if write {
            fs::write(&readme_path, &expected_readme)
                .map_err(|e| format!("write README.md: {e}"))?;
        } else {
            return Err(
                "README.md verification summary drifted from docs/verification-summary.json (run `cargo t4n receipt-lint --write` locally)"
                    .into(),
            );
        }
    }

    // Cross-file T2 & T3 consistency driven directly from the receipt.
    eval_rigor::check_t2_tables(root, metrics.sxrom_mean_s, metrics.mmc5_mean_s)?;
    eval_rigor::check_t3_row(
        &expected_readme,
        metrics.t3_hits,
        metrics.t3_total,
        metrics.t3_mean_kl,
        metrics.t3_saturations,
    )?;

    // Non-model parity tier lint (#151 build-out step 2).
    for (rel, tier) in [
        ("docs/kv-ring.md", "synthetic-fixture"),
        ("tools/tokens4nes-cli/src/kv_ring.rs", "synthetic-fixture"),
        ("docs/native-graphics-modes.md", "render-parity"),
        ("tools/tokens4nes-cli/src/native_graphics.rs", "render-parity"),
        ("docs/mmc5-exram-profile.md", "render-parity"),
        ("tools/tokens4nes-cli/src/scene_composer.rs", "render-parity"),
    ] {
        let text = fs::read_to_string(root.join(rel))
            .map_err(|e| format!("read {rel}: {e}"))?;
        lint_non_model_tier(rel, &text, tier)?;
    }

    // Skill consistency checks (#151 census items).
    let gm_skill = fs::read_to_string(root.join("skills/tokens4nes-game-maker/SKILL.md"))
        .map_err(|e| format!("read skills/tokens4nes-game-maker/SKILL.md: {e}"))?;
    if gm_skill.contains("15 to 22 s/token") {
        return Err(
            "skills/tokens4nes-game-maker/SKILL.md carries stale '15 to 22 s/token' range".into(),
        );
    }
    if !gm_skill.contains("12.94 to 19.56") || !gm_skill.contains("9.48 to 14.47") {
        return Err(
            "skills/tokens4nes-game-maker/SKILL.md must quote Wave 80 SXROM (12.94 to 19.56) and EWROM (9.48 to 14.47) ranges"
                .into(),
        );
    }

    let sr_skill = fs::read_to_string(root.join("skills/tokens4nes-speedrun/SKILL.md"))
        .map_err(|e| format!("read skills/tokens4nes-speedrun/SKILL.md: {e}"))?;
    for mapper in ["NROM", "MMC1", "UxROM", "CNROM", "MMC5"] {
        if !sr_skill.contains(mapper) {
            return Err(format!(
                "skills/tokens4nes-speedrun/SKILL.md missing supported mapper '{mapper}'"
            ));
        }
    }

    println!(
        "Receipt lint (#151): {} summary table exact (SXROM {} / MMC5 {}); cross-doc T2/T3 tables match; non-model tiers (synthetic-fixture, render-parity) and skills verified.",
        metrics.wave,
        &metrics.sxrom_rom_sha256[..12],
        &metrics.mmc5_rom_sha256[..12],
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_receipt_lint_passes() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        check(&root, false).expect("receipt-lint should pass on repo");
    }

    #[test]
    fn t1_or_t2_row_without_rom_digests_is_rejected() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let summary_text = fs::read_to_string(root.join(SUMMARY_RECEIPT_PATH)).unwrap();
        let eval_text = fs::read_to_string(root.join("docs/eval-receipts.json")).unwrap();
        let mut val: Value = serde_json::from_str(&summary_text).unwrap();
        val["rows"][2].as_object_mut().unwrap().remove("mmc5_rom_sha256");
        let broken = serde_json::to_string(&val).unwrap();
        assert!(validate_summary_json(&broken, &eval_text).is_err());
    }

    #[test]
    fn identical_sxrom_and_mmc5_digests_are_rejected() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let summary_text = fs::read_to_string(root.join(SUMMARY_RECEIPT_PATH)).unwrap();
        let eval_text = fs::read_to_string(root.join("docs/eval-receipts.json")).unwrap();
        let mut val: Value = serde_json::from_str(&summary_text).unwrap();
        let sx = val["sxrom_rom_sha256"].clone();
        val["mmc5_rom_sha256"] = sx;
        let broken = serde_json::to_string(&val).unwrap();
        assert!(validate_summary_json(&broken, &eval_text).is_err());
    }

    #[test]
    fn non_model_tier_lint_rejects_t1_t2_claims() {
        assert!(lint_non_model_tier("docs/kv-ring.md", "Dual-Mapper Parity (T1/T2)", "synthetic-fixture").is_err());
        assert!(lint_non_model_tier("docs/kv-ring.md", "No tier label here", "synthetic-fixture").is_err());
        assert!(lint_non_model_tier("docs/kv-ring.md", "Parity tier: synthetic-fixture", "synthetic-fixture").is_ok());
    }

    #[test]
    fn splice_marked_block_detects_readme_drift() {
        let doc = "head\n<!-- verification-summary -->\n| old |\n<!-- /verification-summary -->\ntail\n";
        let updated = splice_marked_block(doc, "| new |").unwrap();
        assert_ne!(doc, updated);
        assert!(updated.contains("| new |"));
        assert!(splice_marked_block("no markers here", "| new |").is_err());
    }
}
