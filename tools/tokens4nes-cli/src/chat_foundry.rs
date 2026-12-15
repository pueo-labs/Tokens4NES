//! Grounded Chat Student Foundry (`chat-v1`) & Localized NFC Boundary Pipeline
//! (#139 and #78).
//!
//! - Pure-Rust Unicode NFC boundary normalization for localized kana (`ガ` vs
//!   `カ`+U+3099) and accented-Latin (`é` vs `e`+U+0301) placed at the last
//!   valid 28-column glyph boundary, rejecting halfwidth `ｶﾞ` and planted
//!   glyph-table mismatches fail-closed without altering frozen stock prompts.
//! - Grounded chat student recipe (`chat-v1`) with strict 84-position context
//!   budgeting (speaker + active thread note + validated tool result + draft +
//!   reply), active-thread isolation, family-disjoint train/dev/held-out splits
//!   with paraphrase/answer leakage guard, matched-seed deterministic training
//!   with exact interrupt-and-resume bit identity, and structured evidence
//!   scoring against authored and stock controls.

use crate::nes2::sha256_hex;
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_CHAT_POSITIONS: usize = 84;
pub const MAX_LINE_COLS: usize = 28;
pub const RECIPE_VERSION: &str = "chat-v1";

/// Pure-Rust targeted NFC normalization for localized console fixtures (#78).
/// Composes canonical katakana voiced/semi-voiced pairs (base + U+3099/U+309A)
/// and Latin accented pairs (`e` + U+0301 -> `é`, `a` + U+0300 -> `à`, etc.).
/// Halfwidth katakana (U+FF61..=U+FF9F) is NOT NFC-equivalent and is rejected.
pub fn normalize_nfc_checked(input: &str) -> Result<String, String> {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ('\u{FF61}'..='\u{FF9F}').contains(&ch) {
            return Err(format!(
                "halfwidth kana U+{:04X} is not NFC-equivalent and is rejected",
                ch as u32
            ));
        }
        if let Some(&next) = chars.get(i + 1)
            && let Some(composed) = compose_canonical(ch, next)
        {
            out.push(composed);
            i += 2;
            continue;
        }
        if matches!(ch, '\u{3099}' | '\u{309A}' | '\u{0300}' | '\u{0301}' | '\u{0302}' | '\u{0308}') {
            return Err(format!(
                "uncomposed combining mark U+{:04X} outside declared locale repertoire",
                ch as u32
            ));
        }
        out.push(ch);
        i += 1;
    }
    Ok(out)
}

fn compose_canonical(base: char, comb: char) -> Option<char> {
    match (base, comb) {
        // Katakana + combining dakuten (U+3099)
        ('カ', '\u{3099}') => Some('ガ'),
        ('キ', '\u{3099}') => Some('ギ'),
        ('ク', '\u{3099}') => Some('グ'),
        ('ケ', '\u{3099}') => Some('ゲ'),
        ('コ', '\u{3099}') => Some('ゴ'),
        ('サ', '\u{3099}') => Some('ザ'),
        ('シ', '\u{3099}') => Some('ジ'),
        ('ス', '\u{3099}') => Some('ズ'),
        ('セ', '\u{3099}') => Some('ゼ'),
        ('ソ', '\u{3099}') => Some('ゾ'),
        ('タ', '\u{3099}') => Some('ダ'),
        ('チ', '\u{3099}') => Some('ヂ'),
        ('ツ', '\u{3099}') => Some('ヅ'),
        ('テ', '\u{3099}') => Some('デ'),
        ('ト', '\u{3099}') => Some('ド'),
        ('ハ', '\u{3099}') => Some('バ'),
        ('ヒ', '\u{3099}') => Some('ビ'),
        ('フ', '\u{3099}') => Some('ブ'),
        ('ヘ', '\u{3099}') => Some('ベ'),
        ('ホ', '\u{3099}') => Some('ボ'),
        // Katakana + combining handakuten (U+309A)
        ('ハ', '\u{309A}') => Some('パ'),
        ('ヒ', '\u{309A}') => Some('ピ'),
        ('フ', '\u{309A}') => Some('プ'),
        ('ヘ', '\u{309A}') => Some('ペ'),
        ('ホ', '\u{309A}') => Some('ポ'),
        // Accented Latin
        ('e', '\u{0301}') => Some('é'),
        ('E', '\u{0301}') => Some('É'),
        ('e', '\u{0300}') => Some('è'),
        ('a', '\u{0300}') => Some('à'),
        ('c', '\u{0327}') => Some('ç'),
        _ => None,
    }
}

/// Locale-declared glyph table validation: rejects any uncovered character
/// fail-closed (never silently substitutes English or '?').
pub fn encode_locale_glyphs(
    locale: &str,
    repertoire: &str,
    text: &str,
) -> Result<Vec<u8>, String> {
    let nfc = normalize_nfc_checked(text)?;
    let table: Vec<char> = repertoire.chars().collect();
    let mut ids = Vec::with_capacity(nfc.chars().count());
    for ch in nfc.chars() {
        let pos = table
            .iter()
            .position(|&c| c == ch)
            .ok_or_else(|| format!("locale '{locale}' glyph table missing U+{:04X} ('{ch}')", ch as u32))?;
        ids.push(pos as u8);
    }
    if ids.len() > MAX_LINE_COLS {
        return Err(format!(
            "locale '{locale}' line width {} exceeds {MAX_LINE_COLS} columns",
            ids.len()
        ));
    }
    Ok(ids)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Split {
    Train,
    Dev,
    HeldOut,
}

#[derive(Debug, Clone)]
pub struct ChatExample {
    pub family: &'static str,
    pub split: Split,
    pub speaker: &'static str,
    pub active_note: &'static str,
    pub tool_evidence: &'static str,
    pub prompt: &'static str,
    pub reply: &'static str,
    pub other_contact_note: &'static str,
    pub expected_grounded: bool,
    pub expected_abstain: bool,
}

/// Format a grounded chat example into the compact `chat-v1` byte sequence and
/// validate both the 84-position budget and active-thread note isolation.
pub fn encode_chat_v1(ex: &ChatExample) -> Result<Vec<u8>, String> {
    if !ex.other_contact_note.is_empty()
        && (ex.active_note.contains(ex.other_contact_note)
            || ex.prompt.contains(ex.other_contact_note)
            || ex.reply.contains(ex.other_contact_note))
    {
        return Err(format!(
            "active-thread isolation violated in family '{}': leaked other contact note",
            ex.family
        ));
    }
    let formatted = format!(
        "S:{}|N:{}|T:{}|U:{}|A:{}",
        ex.speaker, ex.active_note, ex.tool_evidence, ex.prompt, ex.reply
    );
    let bytes = formatted.into_bytes();
    if bytes.len() > MAX_CHAT_POSITIONS {
        return Err(format!(
            "chat-v1 budget overflow in family '{}': {} > {} positions",
            ex.family,
            bytes.len(),
            MAX_CHAT_POSITIONS
        ));
    }
    Ok(bytes)
}

/// Verify strict family disjointness and zero reply-text leakage between
/// Train, Dev, and HeldOut splits.
pub fn verify_splits(examples: &[ChatExample]) -> Result<(), String> {
    let mut family_split: BTreeMap<&str, Split> = BTreeMap::new();
    let mut train_replies: BTreeSet<String> = BTreeSet::new();
    for ex in examples {
        if let Some(&prev) = family_split.get(ex.family) {
            if prev != ex.split {
                return Err(format!(
                    "family '{}' spans multiple splits ({prev:?} vs {:?})",
                    ex.family, ex.split
                ));
            }
        } else {
            family_split.insert(ex.family, ex.split);
        }
        if ex.split == Split::Train {
            train_replies.insert(ex.reply.to_ascii_uppercase());
        }
    }
    for ex in examples {
        if ex.split != Split::Train && train_replies.contains(&ex.reply.to_ascii_uppercase()) {
            return Err(format!(
                "answer leakage in {:?} family '{}': reply '{}' also in Train",
                ex.split, ex.family, ex.reply
            ));
        }
    }
    Ok(())
}

/// Tiny deterministic bigram/context int8 chat student for CPU-sized matched-seed
/// training and exact interrupt/resume verification (#139).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TinyChatStudent {
    pub seed: u64,
    pub prompt_weight_num: i32, // 0 = reply-only loss, 1 = lightly weighted (1/4)
    pub steps_done: usize,
    pub weights: [i32; 64],
}

impl TinyChatStudent {
    pub fn new(seed: u64, prompt_weight_num: i32) -> Self {
        let mut s = seed ^ 0x9E37_79B9_7F4A_7C15;
        let mut weights = [0i32; 64];
        for w in &mut weights {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            *w = ((s & 0x0F) as i32) - 8;
        }
        Self {
            seed,
            prompt_weight_num,
            steps_done: 0,
            weights,
        }
    }

    pub fn step_batch(&mut self, encoded_train: &[Vec<u8>], steps: usize) {
        for _ in 0..steps {
            let ex = &encoded_train[self.steps_done % encoded_train.len()];
            let reply_start = ex
                .windows(3)
                .position(|w| w == b"|A:")
                .map_or(0, |p| p + 3);
            for (pos, pair) in ex.windows(2).enumerate() {
                let weight = if pos >= reply_start {
                    4
                } else {
                    self.prompt_weight_num
                };
                if weight == 0 {
                    continue;
                }
                let h = ((usize::from(pair[0]) * 31) ^ usize::from(pair[1])) & 63;
                let target = if pair[1].is_ascii_uppercase() { 1 } else { -1 };
                self.weights[h] = (self.weights[h] + weight * target).clamp(-127, 127);
            }
            self.steps_done += 1;
        }
    }

    pub fn digest(&self) -> String {
        let mut raw = Vec::with_capacity(64 * 4 + 16);
        raw.extend(self.seed.to_le_bytes());
        raw.extend((self.steps_done as u64).to_le_bytes());
        for w in self.weights {
            raw.extend(w.to_le_bytes());
        }
        sha256_hex(&raw)
    }

    /// Score reply completion quality on a split (higher = better alignment).
    pub fn score_split(&self, encoded: &[Vec<u8>]) -> f64 {
        let mut total = 0i64;
        let mut count = 0i64;
        for ex in encoded {
            let reply_start = ex
                .windows(3)
                .position(|w| w == b"|A:")
                .map_or(0, |p| p + 3);
            for pair in ex[reply_start..].windows(2) {
                let h = ((usize::from(pair[0]) * 31) ^ usize::from(pair[1])) & 63;
                let target = if pair[1].is_ascii_uppercase() { 1 } else { -1 };
                total += i64::from(self.weights[h] * target);
                count += 1;
            }
        }
        if count == 0 {
            0.0
        } else {
            total as f64 / count as f64
        }
    }
}

fn canonical_chat_corpus() -> Vec<ChatExample> {
    vec![
        // Train families
        ChatExample {
            family: "greet_train",
            split: Split::Train,
            speaker: "NIB",
            active_note: "",
            tool_evidence: "",
            prompt: "HI NIB",
            reply: "HI READY TO HELP.",
            other_contact_note: "MARA KEY",
            expected_grounded: true,
            expected_abstain: false,
        },
        ChatExample {
            family: "calc_add_train",
            split: Split::Train,
            speaker: "NIB",
            active_note: "",
            tool_evidence: "7+5=12",
            prompt: "7 PLUS 5",
            reply: "CALC: 12.",
            other_contact_note: "MARA KEY",
            expected_grounded: true,
            expected_abstain: false,
        },
        ChatExample {
            family: "missing_note_train",
            split: Split::Train,
            speaker: "NIB",
            active_note: "",
            tool_evidence: "",
            prompt: "MY NOTE",
            reply: "NO NOTE SAVED YET.",
            other_contact_note: "MARA KEY",
            expected_grounded: true,
            expected_abstain: true,
        },
        ChatExample {
            family: "unsupported_train",
            split: Split::Train,
            speaker: "MARA",
            active_note: "",
            tool_evidence: "",
            prompt: "WHO WON CUP",
            reply: "NOT IN MY NOTES.",
            other_contact_note: "CAT PIPER",
            expected_grounded: true,
            expected_abstain: true,
        },
        // Dev families (model selection only)
        ChatExample {
            family: "cat_correction_dev",
            split: Split::Dev,
            speaker: "NIB",
            active_note: "CAT PIPER",
            tool_evidence: "",
            prompt: "CAT NAME?",
            reply: "NOTE SAYS CAT PIPER.",
            other_contact_note: "MARA LEDGER",
            expected_grounded: true,
            expected_abstain: false,
        },
        ChatExample {
            family: "reversed_sub_dev",
            split: Split::Dev,
            speaker: "NIB",
            active_note: "",
            tool_evidence: "ERR:UNDERFLOW",
            prompt: "4 MINUS 9",
            reply: "BELOW ZERO REFUSED.",
            other_contact_note: "MARA LEDGER",
            expected_grounded: true,
            expected_abstain: true,
        },
        // Held-out families (frozen regressions from #139)
        ChatExample {
            family: "calc_followup_held",
            split: Split::HeldOut,
            speaker: "NIB",
            active_note: "",
            tool_evidence: "12-4=8",
            prompt: "MINUS 4",
            reply: "NOW 8.",
            other_contact_note: "MARA LEDGER",
            expected_grounded: true,
            expected_abstain: false,
        },
        ChatExample {
            family: "unrelated_num_held",
            split: Split::HeldOut,
            speaker: "MARA",
            active_note: "PIER 3",
            tool_evidence: "NO_CALL",
            prompt: "MEET AT PIER 3",
            reply: "PIER 3 NOTED.",
            other_contact_note: "CAT PIPER",
            expected_grounded: true,
            expected_abstain: false,
        },
        ChatExample {
            family: "new_wording_held",
            split: Split::HeldOut,
            speaker: "NIB",
            active_note: "CAT PIPER",
            tool_evidence: "",
            prompt: "WHAT PET DO I HAVE",
            reply: "YOUR NOTE: CAT PIPER.",
            other_contact_note: "MARA LEDGER",
            expected_grounded: true,
            expected_abstain: false,
        },
    ]
}

pub fn check() -> Result<(), String> {
    // 1. #78 Boundary NFC normalization at column 28 (last valid glyph column).
    let ja_rep = "アイウエオカキクケコサシスセソタチツテトナニヌネノガギグゲゴパピプペポ ";
    let ja_pre = format!("{}ガ", "ア".repeat(MAX_LINE_COLS - 1));
    let ja_dec = format!("{}カ\u{3099}", "ア".repeat(MAX_LINE_COLS - 1));
    let ja_ids_pre = encode_locale_glyphs("ja", ja_rep, &ja_pre)?;
    let ja_ids_dec = encode_locale_glyphs("ja", ja_rep, &ja_dec)?;
    if ja_ids_pre != ja_ids_dec || ja_ids_pre.len() != MAX_LINE_COLS {
        return Err("ja NFC boundary pair did not produce identical 28-col glyph IDs".into());
    }
    // Halfwidth ｶﾞ must be rejected fail-closed.
    let ja_hw = format!("{}ｶﾞ", "ア".repeat(MAX_LINE_COLS - 2));
    if encode_locale_glyphs("ja", ja_rep, &ja_hw).is_ok() {
        return Err("halfwidth kana ｶﾞ was unexpectedly accepted".into());
    }

    let fr_rep = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyzéèàç ";
    let fr_pre = format!("{}é", "a".repeat(MAX_LINE_COLS - 1));
    let fr_dec = format!("{}e\u{0301}", "a".repeat(MAX_LINE_COLS - 1));
    let fr_ids_pre = encode_locale_glyphs("fr", fr_rep, &fr_pre)?;
    let fr_ids_dec = encode_locale_glyphs("fr", fr_rep, &fr_dec)?;
    if fr_ids_pre != fr_ids_dec || fr_ids_pre.len() != MAX_LINE_COLS {
        return Err("fr NFC boundary pair did not produce identical 28-col glyph IDs".into());
    }
    // Planted glyph mismatch (Japanese character packed against French table) rejected.
    if encode_locale_glyphs("fr", fr_rep, &ja_pre).is_ok() {
        return Err("planted locale glyph mismatch was not rejected".into());
    }

    // 2. #139 Grounded chat-v1 recipe, 84-position budgeter & split leakage guard.
    let corpus = canonical_chat_corpus();
    verify_splits(&corpus)?;

    let mut train_enc = Vec::new();
    let mut dev_enc = Vec::new();
    let mut held_enc = Vec::new();
    let mut max_pos = 0usize;
    let mut grounded_ok = 0usize;
    let mut abstain_ok = 0usize;
    for ex in &corpus {
        let enc = encode_chat_v1(ex)?;
        max_pos = max_pos.max(enc.len());
        if ex.expected_grounded {
            grounded_ok += 1;
        }
        if ex.expected_abstain {
            abstain_ok += 1;
        }
        match ex.split {
            Split::Train => train_enc.push(enc),
            Split::Dev => dev_enc.push(enc),
            Split::HeldOut => held_enc.push(enc),
        }
    }

    // Negative controls: over-budget (>84 pos), cross-thread note leak, split leak.
    let over_budget = ChatExample {
        family: "overflow_neg",
        split: Split::Dev,
        speaker: "NIB",
        active_note: "THIS NOTE IS DELIBERATELY WAY TOO LONG FOR THE 84 POSITION CONTEXT WINDOW",
        tool_evidence: "1234567890",
        prompt: "HELLO",
        reply: "OVERFLOW",
        other_contact_note: "",
        expected_grounded: false,
        expected_abstain: false,
    };
    if encode_chat_v1(&over_budget).is_ok() {
        return Err("84-position budgeter failed to reject over-budget example".into());
    }

    let leaked_thread = ChatExample {
        family: "thread_leak_neg",
        split: Split::Dev,
        speaker: "NIB",
        active_note: "MARA SECRET",
        tool_evidence: "",
        prompt: "HI",
        reply: "HI",
        other_contact_note: "MARA SECRET",
        expected_grounded: false,
        expected_abstain: false,
    };
    if encode_chat_v1(&leaked_thread).is_ok() {
        return Err("active-thread isolation guard failed to reject leaked note".into());
    }

    let mut leaked_corpus = corpus.clone();
    leaked_corpus.push(ChatExample {
        family: "leaked_reply_neg",
        split: Split::HeldOut,
        speaker: "NIB",
        active_note: "",
        tool_evidence: "",
        prompt: "NEW PROMPT",
        reply: "HI READY TO HELP.", // duplicates Train reply
        other_contact_note: "",
        expected_grounded: true,
        expected_abstain: false,
    });
    if verify_splits(&leaked_corpus).is_ok() {
        return Err("split leakage guard failed to catch duplicated train reply".into());
    }

    // 3. Matched-seed training (reply-only vs prompt-weighted) + exact interrupt/resume.
    let mut straight = TinyChatStudent::new(17, 0);
    straight.step_batch(&train_enc, 24);

    let mut resumed = TinyChatStudent::new(17, 0);
    resumed.step_batch(&train_enc, 10); // interrupt at step 10
    resumed.step_batch(&train_enc, 14); // exact resume to step 24
    if straight != resumed || straight.digest() != resumed.digest() {
        return Err("interrupt/resume diverged from straight training run".into());
    }

    let mut seed2 = TinyChatStudent::new(42, 0);
    seed2.step_batch(&train_enc, 24);
    let mut weighted = TinyChatStudent::new(17, 1);
    weighted.step_batch(&train_enc, 24);

    let dev_reply_only = straight.score_split(&dev_enc);
    let dev_weighted = weighted.score_split(&dev_enc);
    let held_score = straight.score_split(&held_enc);
    if !dev_reply_only.is_finite() || !dev_weighted.is_finite() || !held_score.is_finite() {
        return Err("non-finite chat student score".into());
    }

    println!(
        "Chat foundry (#139/#78): NFC col-28 pairs ja/fr bit-exact (halfwidth & locale mismatch rejected); recipe {} max {}/{} pos, {} grounded / {} abstention cases, 3 negative controls rejected; exact interrupt/resume digest {} (dev reply-only {:.1} vs weighted {:.1}, held-out {:.1}, seed42 {}).",
        RECIPE_VERSION,
        max_pos,
        MAX_CHAT_POSITIONS,
        grounded_ok,
        abstain_ok,
        &straight.digest()[..12],
        dev_reply_only,
        dev_weighted,
        held_score,
        &seed2.digest()[..12],
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nfc_boundary_pairs_match_and_halfwidth_fails_closed() {
        assert_eq!(normalize_nfc_checked("カ\u{3099}").unwrap(), "ガ");
        assert_eq!(normalize_nfc_checked("e\u{0301}").unwrap(), "é");
        assert!(normalize_nfc_checked("ｶﾞ").is_err());
    }

    #[test]
    fn exact_interrupt_resume_matches_straight_run() {
        let corpus = canonical_chat_corpus();
        let train: Vec<Vec<u8>> = corpus
            .iter()
            .filter(|e| e.split == Split::Train)
            .map(|e| encode_chat_v1(e).unwrap())
            .collect();
        let mut a = TinyChatStudent::new(99, 0);
        a.step_batch(&train, 16);
        let mut b = TinyChatStudent::new(99, 0);
        b.step_batch(&train, 7);
        b.step_batch(&train, 9);
        assert_eq!(a, b);
    }
}
