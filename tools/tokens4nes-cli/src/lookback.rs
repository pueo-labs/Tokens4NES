//! Low Water Village Look-Back State Card, Authored Recombination Control &
//! Fail-Closed Invalidation Fixtures (#128).
//!
//! Enforces the #128 look-back contract:
//! - Versioned 8-byte state card (`LW_CARD_V1`) binding gate choice, lamp
//!   choice, witness mask, promise ID, villager ID and revision sequence.
//! - Three-arm comparison: static authored, authored recombination control,
//!   and bounded look-back candidate with abstention and instant fallback.
//! - Five mandatory fixtures: late return, B-cancel, model-off, stale-history
//!   invalidation after a decision change, and world-state-violation rejection.
//! - Zero generated prose written to battery save records.

use crate::nes2::sha256_hex;

pub const CARD_VERSION: u8 = 1;
pub const MAX_LINE_COLS: usize = 28;
pub const GATE_FERRY: u8 = 1;
pub const GATE_SEEDS: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LookbackCard {
    pub version: u8,
    pub gate_choice: u8,  // 1=FERRY, 2=SEEDS
    pub lamp_choice: u8,  // 0=KEPT, 1=LENT
    pub witness_mask: u8, // bit0=dock, bit1=gardens, bit2=crossing_done
    pub promise_id: u8,   // 1=BRING_CHILDREN, 2=PROTECT_CROP
    pub villager_id: u8,  // 0=KIT (dock), 1=NELL (gardens)
    pub revision_seq: u16,
}

impl LookbackCard {
    pub fn to_bytes(self) -> [u8; 8] {
        let rev = self.revision_seq.to_le_bytes();
        [
            self.version,
            self.gate_choice,
            self.lamp_choice,
            self.witness_mask,
            self.promise_id,
            self.villager_id,
            rev[0],
            rev[1],
        ]
    }

    pub fn context_digest(self) -> String {
        sha256_hex(&self.to_bytes())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedLookback {
    pub context_digest: String,
    pub line: String,
}

/// Authored recombination control: connects gate choice, lamp choice and
/// earlier promise in <= 28 columns with zero inference wait.
pub fn authored_recombination(card: LookbackCard) -> &'static str {
    match (card.villager_id, card.gate_choice, card.lamp_choice) {
        (0, GATE_FERRY, 1) => "THREE HOME. LAMP HELPED.",
        (0, GATE_FERRY, 0) => "THREE HOME IN THE DARK.",
        (0, GATE_SEEDS, 1) => "FERRY HELD WITH YOUR LAMP.",
        (0, GATE_SEEDS, 0) => "LONG ROW WITHOUT A LAMP.",
        (1, GATE_FERRY, 1) => "HALF A ROW BY LAMP LIGHT.",
        (1, GATE_FERRY, 0) => "HALF A ROW IN THE DARK.",
        (1, GATE_SEEDS, 1) => "BEDS DRY. LAMP SHARED.",
        _ => "BEDS DRY. FERRY WAITED.",
    }
}

/// Static authored baseline (depends only on gate choice, ignores lamp/promise).
pub fn static_authored(card: LookbackCard) -> &'static str {
    if card.gate_choice == GATE_FERRY {
        "THE FERRY MADE IT BACK."
    } else {
        "THE SEED BEDS STAYED DRY."
    }
}

/// Reject any candidate line that violates canonical world state, exceeds 28
/// columns, or attempts to issue a state-mutation command.
pub fn validate_candidate_line(card: LookbackCard, line: &str) -> Result<(), String> {
    if line.is_empty() || line.len() > MAX_LINE_COLS {
        return Err(format!("look-back line length {} outside 1..={MAX_LINE_COLS}", line.len()));
    }
    if !line.bytes().all(|b| (0x20..=0x7E).contains(&b)) {
        return Err("look-back line contains non-ASCII byte".into());
    }
    let upper = line.to_ascii_uppercase();
    if upper.contains("SET ") || upper.contains("GIVE ") || upper.contains("SAVE ") {
        return Err("look-back line attempted a state-change directive".into());
    }
    // Canonical world-state contradiction checks:
    if card.gate_choice == GATE_SEEDS && upper.contains("FERRY SAVED") {
        return Err("world-state violation: claimed FERRY SAVED when SEED BEDS chosen".into());
    }
    if card.gate_choice == GATE_FERRY && upper.contains("BEDS DRY") {
        return Err("world-state violation: claimed BEDS DRY when FERRY chosen".into());
    }
    if card.lamp_choice == 0 && upper.contains("LAMP LENT") {
        return Err("world-state violation: claimed LAMP LENT when lamp was kept".into());
    }
    Ok(())
}

/// Resolve the line shown to the player for a given dialogue open event.
/// Enforces model-off, B-cancel, late-return fallback, stale-history
/// invalidation, and canonical world-state validation.
pub fn resolve_lookback(
    card: LookbackCard,
    model_on: bool,
    cancelled: bool,
    arrived_in_time: bool,
    cached: Option<&CachedLookback>,
) -> (&'static str, String) {
    if !model_on {
        return ("authored_recomb_model_off", authored_recombination(card).to_string());
    }
    if cancelled {
        return ("authored_recomb_cancelled", authored_recombination(card).to_string());
    }
    if !arrived_in_time {
        return ("authored_recomb_late", authored_recombination(card).to_string());
    }
    let expected_digest = card.context_digest();
    if let Some(entry) = cached
        && entry.context_digest == expected_digest
        && validate_candidate_line(card, &entry.line).is_ok()
    {
        return ("native_lookback", entry.line.clone());
    }
    ("authored_recomb_abstain", authored_recombination(card).to_string())
}

pub fn check() -> Result<(), String> {
    // 1. Verify all 8 (villager x gate x lamp) authored recombination lines are
    //    distinct, <= 28 cols, and pass canonical validation.
    let mut distinct_recomb = std::collections::BTreeSet::new();
    for villager in 0..=1u8 {
        for gate in [GATE_FERRY, GATE_SEEDS] {
            for lamp in 0..=1u8 {
                let card = LookbackCard {
                    version: CARD_VERSION,
                    gate_choice: gate,
                    lamp_choice: lamp,
                    witness_mask: 0x07,
                    promise_id: gate,
                    villager_id: villager,
                    revision_seq: 1,
                };
                let line = authored_recombination(card);
                validate_candidate_line(card, line)?;
                let stat = static_authored(card);
                validate_candidate_line(card, stat)?;
                distinct_recomb.insert(line);
            }
        }
    }
    if distinct_recomb.len() != 8 {
        return Err(format!(
            "authored recombination collapsed histories: {}/8 distinct",
            distinct_recomb.len()
        ));
    }

    let card_v1 = LookbackCard {
        version: CARD_VERSION,
        gate_choice: GATE_FERRY,
        lamp_choice: 1,
        witness_mask: 0x07,
        promise_id: 1,
        villager_id: 0,
        revision_seq: 1,
    };
    let valid_cache = CachedLookback {
        context_digest: card_v1.context_digest(),
        line: "YOU KEPT YOUR WORD, KIT.".to_string(),
    };

    // 2. Clean on-time hit uses validated native look-back.
    let (src, line) = resolve_lookback(card_v1, true, false, true, Some(&valid_cache));
    if src != "native_lookback" || line != valid_cache.line {
        return Err(format!("expected native_lookback hit, got {src}: {line}"));
    }

    // 3. Five mandatory fail-closed fixtures (#128):
    //    (a) Model off -> instant authored recombination
    let (s_off, _) = resolve_lookback(card_v1, false, false, true, Some(&valid_cache));
    if s_off != "authored_recomb_model_off" {
        return Err(format!("model-off fixture failed: {s_off}"));
    }
    //    (b) Cancel -> instant authored recombination
    let (s_can, _) = resolve_lookback(card_v1, true, true, true, Some(&valid_cache));
    if s_can != "authored_recomb_cancelled" {
        return Err(format!("cancel fixture failed: {s_can}"));
    }
    //    (c) Late return -> instant authored recombination
    let (s_late, _) = resolve_lookback(card_v1, true, false, false, Some(&valid_cache));
    if s_late != "authored_recomb_late" {
        return Err(format!("late-return fixture failed: {s_late}"));
    }
    //    (d) Stale-history invalidation after decision changes
    let card_changed = LookbackCard {
        gate_choice: GATE_SEEDS,
        revision_seq: 2,
        ..card_v1
    };
    let (s_stale, stale_line) =
        resolve_lookback(card_changed, true, false, true, Some(&valid_cache));
    if s_stale != "authored_recomb_abstain" || stale_line == valid_cache.line {
        return Err(format!("stale-history cache was not invalidated: {s_stale}"));
    }
    //    (e) World-state violation & state-change directive rejected fail-closed
    let bad_fact = CachedLookback {
        context_digest: card_changed.context_digest(),
        line: "FERRY SAVED TONIGHT.".to_string(),
    };
    let (s_bad, _) = resolve_lookback(card_changed, true, false, true, Some(&bad_fact));
    if s_bad != "authored_recomb_abstain" {
        return Err(format!("world-state violation was accepted: {s_bad}"));
    }
    if validate_candidate_line(card_v1, "SET GATE 2").is_ok() {
        return Err("state-mutation directive was not rejected".into());
    }

    println!(
        "Low Water look-back (#128): 8/8 distinct authored recombination lines (<= 28 cols), LW_CARD_V1 digest {}, 5/5 fail-closed fixtures (model-off, cancel, late, stale-history, world-state violation) PASSED.",
        &card_v1.context_digest()[..12],
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revision_change_invalidates_context_digest() {
        let a = LookbackCard {
            version: CARD_VERSION,
            gate_choice: GATE_FERRY,
            lamp_choice: 1,
            witness_mask: 7,
            promise_id: 1,
            villager_id: 0,
            revision_seq: 1,
        };
        let b = LookbackCard {
            revision_seq: 2,
            ..a
        };
        assert_ne!(a.context_digest(), b.context_digest());
    }
}
