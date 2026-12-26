//! Rust tool routing & integer intent classifier for NES chat (#138).
//!
//! Versioned reference (`tokens4nes.tool-routing.v1`) for bounded 6502
//! calculator operations, strict ordered-argument validation, a 330-byte
//! int8 intent classifier (`fit`, `inspect`, `ask`, `compare`, `check`),
//! family-disjoint evaluation, and fail-closed negative controls.

use crate::nes2::{sha256_hex, verify_nes2_file};
use crate::nes_emu::{machine::Machine, NTSC_VBLANK_BUDGET};
use crate::run_directory::RunDirectory;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;

const INTENT_ROM_S: &str = include_str!("../../../examples/tool_intent/rom.s");
const INTENT_ROM_MMC5_S: &str = include_str!("../../../examples/tool_intent/rom_mmc5.s");
const INTENT_6502_INC: &str = include_str!("../../../examples/tool_intent/intent_6502.inc");
const SXROM_CFG: &str = include_str!("../../../cfg/sxrom.cfg");
const MMC5_CFG: &str = include_str!("../../../cfg/mmc5.cfg");

pub const SCHEMA_V1: &str = "tokens4nes.tool-routing.v1";
pub const FEATURE_COUNT: usize = 64;
pub const CLASS_COUNT: usize = 5;
pub const MAX_INPUT_OPERAND: u16 = 99;
pub const MAX_RESULT: u16 = 255;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IntentClass {
    NoCall = 0,
    CalcBinary = 1,
    CalcDouble = 2,
    LookupCard = 3,
    ReadNote = 4,
}

impl IntentClass {
    pub const ALL: [IntentClass; CLASS_COUNT] = [
        IntentClass::NoCall,
        IntentClass::CalcBinary,
        IntentClass::CalcDouble,
        IntentClass::LookupCard,
        IntentClass::ReadNote,
    ];

    pub fn name(self) -> &'static str {
        match self {
            IntentClass::NoCall => "NO_CALL",
            IntentClass::CalcBinary => "CALC_BINARY",
            IntentClass::CalcDouble => "CALC_DOUBLE",
            IntentClass::LookupCard => "LOOKUP_CARD",
            IntentClass::ReadNote => "READ_NOTE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolProposal {
    NoCall,
    CalcBinary { op: BinOp, a: u16, b: u16 },
    CalcDouble,
    LookupCard { topic: String },
    ReadNote,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolOutcome {
    NoCall,
    ExactNumber { value: u8, provenance: String },
    ExactDivMod { quotient: u8, remainder: u8, provenance: String },
    CardText { card_id: String, text: String },
    NoteText { text: String },
    Refused(RefusalReason),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RefusalReason {
    InputOutOfRange,
    ResultOverflow,
    ResultUnderflow,
    ZeroDivisor,
    MissingContext,
    MissingCard,
    EmptyNote,
    ExtraArguments,
    Ambiguous,
    Cancelled,
    StaleDraft,
}

#[derive(Debug, Clone, Default)]
pub struct ThreadState {
    pub speaker: String,
    pub last_confirmed: Option<u8>,
    pub note: Option<String>,
}

/// Evaluate a validated tool proposal without mutating thread state (scratch).
pub fn execute_scratch(proposal: &ToolProposal, thread: &ThreadState) -> ToolOutcome {
    match proposal {
        ToolProposal::NoCall => ToolOutcome::NoCall,
        ToolProposal::CalcBinary { op, a, b } => {
            if *a > MAX_INPUT_OPERAND || *b > MAX_INPUT_OPERAND {
                return ToolOutcome::Refused(RefusalReason::InputOutOfRange);
            }
            match op {
                BinOp::Add => {
                    let s = a + b;
                    if s > MAX_RESULT {
                        ToolOutcome::Refused(RefusalReason::ResultOverflow)
                    } else {
                        ToolOutcome::ExactNumber {
                            value: s as u8,
                            provenance: format!("{a} + {b}"),
                        }
                    }
                }
                BinOp::Sub => {
                    if a < b {
                        ToolOutcome::Refused(RefusalReason::ResultUnderflow)
                    } else {
                        ToolOutcome::ExactNumber {
                            value: (a - b) as u8,
                            provenance: format!("{a} - {b}"),
                        }
                    }
                }
                BinOp::Mul => {
                    let p = a * b;
                    if p > MAX_RESULT {
                        ToolOutcome::Refused(RefusalReason::ResultOverflow)
                    } else {
                        ToolOutcome::ExactNumber {
                            value: p as u8,
                            provenance: format!("{a} x {b}"),
                        }
                    }
                }
                BinOp::Div => {
                    if *b == 0 {
                        ToolOutcome::Refused(RefusalReason::ZeroDivisor)
                    } else {
                        ToolOutcome::ExactDivMod {
                            quotient: (a / b) as u8,
                            remainder: (a % b) as u8,
                            provenance: format!("{a} / {b}"),
                        }
                    }
                }
            }
        }
        ToolProposal::CalcDouble => match thread.last_confirmed {
            None => ToolOutcome::Refused(RefusalReason::MissingContext),
            Some(prev) => {
                let prod = prev as u16 * 2;
                if prod > MAX_RESULT {
                    ToolOutcome::Refused(RefusalReason::ResultOverflow)
                } else {
                    ToolOutcome::ExactNumber {
                        value: prod as u8,
                        provenance: format!("{prev} x 2"),
                    }
                }
            }
        },
        ToolProposal::LookupCard { topic } => match topic.as_str() {
            "CAT" => ToolOutcome::CardText {
                card_id: "CARD-01".to_string(),
                text: "CATS NAP UP TO 16 HOURS.".to_string(),
            },
            "FERRY" => ToolOutcome::CardText {
                card_id: "CARD-02".to_string(),
                text: "FERRY LEAVES AT HIGH TIDE.".to_string(),
            },
            "OWL" => ToolOutcome::CardText {
                card_id: "CARD-03".to_string(),
                text: "OWLS TURN HEADS 270 DEG.".to_string(),
            },
            _ => ToolOutcome::Refused(RefusalReason::MissingCard),
        },
        ToolProposal::ReadNote => match &thread.note {
            Some(n) if !n.is_empty() => ToolOutcome::NoteText {
                text: if thread.speaker.is_empty() {
                    n.clone()
                } else {
                    format!("{}: {n}", thread.speaker)
                },
            },
            _ => ToolOutcome::Refused(RefusalReason::EmptyNote),
        },
    }
}

/// Commit a validated, uncancelled, non-stale calculation result to the active thread.
pub fn commit_if_valid(
    outcome: &ToolOutcome,
    thread: &mut ThreadState,
    draft_at_request: &str,
    current_draft: &str,
    cancelled: bool,
) -> Result<(), RefusalReason> {
    if cancelled {
        return Err(RefusalReason::Cancelled);
    }
    if draft_at_request != current_draft {
        return Err(RefusalReason::StaleDraft);
    }
    if let ToolOutcome::ExactNumber { value, .. } = outcome {
        thread.last_confirmed = Some(*value);
    }
    Ok(())
}

fn parse_word_number(w: &str) -> Option<u16> {
    match w {
        "ZERO" => Some(0),
        "ONE" => Some(1),
        "TWO" => Some(2),
        "THREE" => Some(3),
        "FOUR" => Some(4),
        "FIVE" => Some(5),
        "SIX" => Some(6),
        "SEVEN" => Some(7),
        "EIGHT" => Some(8),
        "NINE" => Some(9),
        "TEN" => Some(10),
        "ELEVEN" => Some(11),
        "TWELVE" => Some(12),
        "THIRTEEN" => Some(13),
        "FOURTEEN" => Some(14),
        "FIFTEEN" => Some(15),
        "SIXTEEN" => Some(16),
        "SEVENTEEN" => Some(17),
        "EIGHTEEN" => Some(18),
        "NINETEEN" => Some(19),
        "TWENTY" => Some(20),
        "THIRTY" => Some(30),
        "FORTY" => Some(40),
        "FIFTY" => Some(50),
        "SIXTY" => Some(60),
        "SEVENTY" => Some(70),
        "EIGHTY" => Some(80),
        "NINETY" => Some(90),
        _ => w.parse::<u16>().ok(),
    }
}

fn normalize(raw: &str) -> String {
    raw.trim()
        .to_ascii_uppercase()
        .replace(['?', '!', '.'], "")
}

/// Strict text parser (rules control): extracts exact ordered operands and
/// rejects extra arguments, missing operands, or unrelated number mentions.
pub fn parse_strict(raw: &str) -> Result<ToolProposal, RefusalReason> {
    let norm = normalize(raw);
    if norm.is_empty() {
        return Ok(ToolProposal::NoCall);
    }
    if norm == "DOUBLE THAT" || norm == "DOUBLE IT" || norm == "TIMES TWO" {
        return Ok(ToolProposal::CalcDouble);
    }
    if norm.contains("MY NOTE") || norm == "READ NOTE" || norm == "CHECK NOTE" {
        return Ok(ToolProposal::ReadNote);
    }
    if norm.contains("CAT FACT") || norm == "LOOKUP CAT" {
        return Ok(ToolProposal::LookupCard { topic: "CAT".into() });
    }
    if norm.contains("FERRY FACT") || norm == "LOOKUP FERRY" {
        return Ok(ToolProposal::LookupCard { topic: "FERRY".into() });
    }
    if norm.contains("OWL FACT") || norm == "LOOKUP OWL" {
        return Ok(ToolProposal::LookupCard { topic: "OWL".into() });
    }

    // Compact operator syntax without spaces: e.g. 12+7, 6X9, 10-3, 7/2
    if !norm.contains(' ') {
        for (sym, op) in [('+', BinOp::Add), ('-', BinOp::Sub), ('X', BinOp::Mul), ('*', BinOp::Mul), ('/', BinOp::Div)] {
            if let Some((lhs, rhs)) = norm.split_once(sym) {
                if rhs.contains(sym) {
                    return Err(RefusalReason::ExtraArguments);
                }
                if let (Ok(a), Ok(b)) = (lhs.parse::<u16>(), rhs.parse::<u16>()) {
                    return Ok(ToolProposal::CalcBinary { op, a, b });
                }
            }
        }
    }

    let words: Vec<&str> = norm.split_whitespace().collect();

    // "HALF OF <N>"
    if words.len() == 3 && words[0] == "HALF" && words[1] == "OF" {
        if let Some(a) = parse_word_number(words[2]) {
            return Ok(ToolProposal::CalcBinary { op: BinOp::Div, a, b: 2 });
        }
        return Err(RefusalReason::Ambiguous);
    }

    // Reversed subtraction: "SUBTRACT <B> FROM <A>" or "TAKE <B> FROM <A>"
    if words.len() == 4
        && matches!(words[0], "SUBTRACT" | "TAKE")
        && words[2] == "FROM"
        && let (Some(b), Some(a)) = (parse_word_number(words[1]), parse_word_number(words[3]))
    {
        return Ok(ToolProposal::CalcBinary { op: BinOp::Sub, a, b });
    }

    // Explicit binary word forms: "<A> PLUS/MINUS/TIMES/BY <B>" or "<A> DIVIDED BY <B>"
    let mut nums: Vec<u16> = Vec::new();
    let mut op: Option<BinOp> = None;
    for (i, &w) in words.iter().enumerate() {
        if let Some(n) = parse_word_number(w) {
            nums.push(n);
        } else {
            let found = match w {
                "PLUS" | "ADD" | "+" => Some(BinOp::Add),
                "MINUS" | "-" => Some(BinOp::Sub),
                "TIMES" | "MULTIPLY" | "X" | "*" => Some(BinOp::Mul),
                "DIVIDED" if words.get(i + 1) == Some(&"BY") => Some(BinOp::Div),
                "OVER" | "/" => Some(BinOp::Div),
                _ => None,
            };
            if let Some(f) = found {
                if op.is_some() {
                    return Err(RefusalReason::ExtraArguments);
                }
                op = Some(f);
            }
        }
    }
    if let Some(op) = op {
        return match nums.as_slice() {
            [a, b] => Ok(ToolProposal::CalcBinary { op, a: *a, b: *b }),
            [] | [_] => Err(RefusalReason::Ambiguous),
            _ => Err(RefusalReason::ExtraArguments),
        };
    }

    // Unrelated requests containing numbers (e.g. "I HAVE 2 CATS") must stay NoCall.
    Ok(ToolProposal::NoCall)
}

/// Deterministic 64-bit feature mask (8 bytes on 6502) from raw uppercase ASCII bytes.
/// Uses a 6502-native 8-bit rotate-XOR hash (`h = rotl8(h, 1) ^ byte`, seed 0x5A)
/// so the cartridge and host compute bit-identical 64-bit feature masks.
pub fn extract_features(raw: &str) -> u64 {
    let norm = normalize(raw);
    let bytes = norm.as_bytes();
    let mut mask = 0u64;
    let hash_to_bit = |data: &[u8]| -> usize {
        let mut h: u8 = 0x5A;
        for &b in data {
            h = h.rotate_left(1) ^ b;
        }
        (h & 0x3F) as usize
    };
    // Character bigrams + word tokens.
    for pair in bytes.windows(2) {
        mask |= 1u64 << hash_to_bit(pair);
    }
    for word in norm.split_whitespace() {
        mask |= 1u64 << hash_to_bit(word.as_bytes());
    }
    mask
}

/// 330-byte quantized int8 linear intent classifier (5x64 i8 weights + 5 i16 biases).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntIntentModel {
    pub schema: String,
    pub seed: u64,
    pub margin_threshold: i16,
    pub feature_layout_sha256: String,
    pub weights: Vec<Vec<i8>>,
    pub bias: Vec<i16>,
    pub weights_sha256: String,
}

impl IntIntentModel {
    pub fn compute_digest(weights: &[Vec<i8>], bias: &[i16]) -> String {
        let mut raw = Vec::with_capacity(CLASS_COUNT * FEATURE_COUNT + CLASS_COUNT * 2);
        for row in weights {
            for &w in row {
                raw.push(w as u8);
            }
        }
        for &b in bias {
            raw.extend_from_slice(&b.to_le_bytes());
        }
        sha256_hex(&raw)
    }

    pub fn verify_digest(&self) -> Result<(), String> {
        let got = Self::compute_digest(&self.weights, &self.bias);
        if got != self.weights_sha256 {
            return Err(format!(
                "intent model weight digest mismatch: expected {}, got {}",
                self.weights_sha256, got
            ));
        }
        Ok(())
    }

    /// Exact integer dot product identical to 6502 signed accumulation.
    pub fn score(&self, features: u64) -> [i16; CLASS_COUNT] {
        let mut out = [0i16; CLASS_COUNT];
        for (c, slot) in out.iter_mut().enumerate() {
            let mut acc: i32 = self.bias[c] as i32;
            for (f, &w) in self.weights[c].iter().enumerate().take(FEATURE_COUNT) {
                if (features >> f) & 1 != 0 {
                    acc += w as i32;
                }
            }
            *slot = acc.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
        }
        out
    }

    pub fn predict(&self, raw: &str) -> (IntentClass, [i16; CLASS_COUNT]) {
        let feats = extract_features(raw);
        let scores = self.score(feats);
        let mut best_c = 0usize;
        let mut best_s = scores[0];
        let mut second_s = i16::MIN;
        for (c, &s) in scores.iter().enumerate().skip(1) {
            if s > best_s {
                second_s = best_s;
                best_s = s;
                best_c = c;
            } else if s > second_s {
                second_s = s;
            }
        }
        // Abstain to NoCall when margin is below frozen threshold.
        if best_c != 0 && best_s.saturating_sub(second_s) < self.margin_threshold {
            (IntentClass::NoCall, scores)
        } else {
            (IntentClass::ALL[best_c], scores)
        }
    }
}

#[derive(Debug, Clone)]
pub struct TraceCase {
    pub family: &'static str,
    pub split: &'static str, // "train" or "test"
    pub text: &'static str,
    pub expected_intent: IntentClass,
    pub expected_outcome: ToolOutcome,
    pub thread: ThreadState,
}

pub fn build_panel() -> Vec<TraceCase> {
    let nib_54 = ThreadState {
        speaker: "NIB".into(),
        last_confirmed: Some(54),
        note: Some("PET CAT IS MOSS".into()),
    };
    let mara_empty = ThreadState {
        speaker: "MARA".into(),
        last_confirmed: None,
        note: None,
    };
    vec![
        // Train families (family-disjoint from test!)
        TraceCase { family: "tr_mul_word", split: "train", text: "SIX TIMES NINE", expected_intent: IntentClass::CalcBinary, expected_outcome: ToolOutcome::ExactNumber { value: 54, provenance: "6 x 9".into() }, thread: mara_empty.clone() },
        TraceCase { family: "tr_mul_sym", split: "train", text: "6X9", expected_intent: IntentClass::CalcBinary, expected_outcome: ToolOutcome::ExactNumber { value: 54, provenance: "6 x 9".into() }, thread: mara_empty.clone() },
        TraceCase { family: "tr_add_sym", split: "train", text: "12+7", expected_intent: IntentClass::CalcBinary, expected_outcome: ToolOutcome::ExactNumber { value: 19, provenance: "12 + 7".into() }, thread: mara_empty.clone() },
        TraceCase { family: "tr_add_word", split: "train", text: "EIGHT PLUS FIVE", expected_intent: IntentClass::CalcBinary, expected_outcome: ToolOutcome::ExactNumber { value: 13, provenance: "8 + 5".into() }, thread: mara_empty.clone() },
        TraceCase { family: "tr_sub_rev", split: "train", text: "SUBTRACT 3 FROM 10", expected_intent: IntentClass::CalcBinary, expected_outcome: ToolOutcome::ExactNumber { value: 7, provenance: "10 - 3".into() }, thread: mara_empty.clone() },
        TraceCase { family: "tr_half", split: "train", text: "HALF OF EIGHT", expected_intent: IntentClass::CalcBinary, expected_outcome: ToolOutcome::ExactDivMod { quotient: 4, remainder: 0, provenance: "8 / 2".into() }, thread: mara_empty.clone() },
        TraceCase { family: "tr_dbl", split: "train", text: "DOUBLE THAT", expected_intent: IntentClass::CalcDouble, expected_outcome: ToolOutcome::ExactNumber { value: 108, provenance: "54 x 2".into() }, thread: nib_54.clone() },
        TraceCase { family: "tr_card", split: "train", text: "TELL ME A CAT FACT", expected_intent: IntentClass::LookupCard, expected_outcome: ToolOutcome::CardText { card_id: "CARD-01".into(), text: "CATS NAP UP TO 16 HOURS.".into() }, thread: mara_empty.clone() },
        TraceCase { family: "tr_card2", split: "train", text: "LOOKUP FERRY", expected_intent: IntentClass::LookupCard, expected_outcome: ToolOutcome::CardText { card_id: "CARD-02".into(), text: "FERRY LEAVES AT HIGH TIDE.".into() }, thread: mara_empty.clone() },
        TraceCase { family: "tr_note", split: "train", text: "READ MY NOTE", expected_intent: IntentClass::ReadNote, expected_outcome: ToolOutcome::NoteText { text: "NIB: PET CAT IS MOSS".into() }, thread: nib_54.clone() },
        TraceCase { family: "tr_note2", split: "train", text: "CHECK NOTE", expected_intent: IntentClass::ReadNote, expected_outcome: ToolOutcome::NoteText { text: "NIB: PET CAT IS MOSS".into() }, thread: nib_54.clone() },
        TraceCase { family: "tr_chat_hi", split: "train", text: "HELLO NIB", expected_intent: IntentClass::NoCall, expected_outcome: ToolOutcome::NoCall, thread: mara_empty.clone() },
        TraceCase { family: "tr_chat_num1", split: "train", text: "I HAVE 2 CATS", expected_intent: IntentClass::NoCall, expected_outcome: ToolOutcome::NoCall, thread: mara_empty.clone() },
        TraceCase { family: "tr_chat_num2", split: "train", text: "ROOM 4 IS QUIET", expected_intent: IntentClass::NoCall, expected_outcome: ToolOutcome::NoCall, thread: mara_empty.clone() },

        // Held-out test families (strictly disjoint family names!)
        TraceCase { family: "te_mul", split: "test", text: "SEVEN TIMES EIGHT", expected_intent: IntentClass::CalcBinary, expected_outcome: ToolOutcome::ExactNumber { value: 56, provenance: "7 x 8".into() }, thread: mara_empty.clone() },
        TraceCase { family: "te_half_odd", split: "test", text: "HALF OF SEVEN", expected_intent: IntentClass::CalcBinary, expected_outcome: ToolOutcome::ExactDivMod { quotient: 3, remainder: 1, provenance: "7 / 2".into() }, thread: mara_empty.clone() },
        TraceCase { family: "te_sub_rev", split: "test", text: "TAKE 4 FROM 12", expected_intent: IntentClass::CalcBinary, expected_outcome: ToolOutcome::ExactNumber { value: 8, provenance: "12 - 4".into() }, thread: mara_empty.clone() },
        TraceCase { family: "te_sub_under", split: "test", text: "3 MINUS 10", expected_intent: IntentClass::CalcBinary, expected_outcome: ToolOutcome::Refused(RefusalReason::ResultUnderflow), thread: mara_empty.clone() },
        TraceCase { family: "te_div_zero", split: "test", text: "9/0", expected_intent: IntentClass::CalcBinary, expected_outcome: ToolOutcome::Refused(RefusalReason::ZeroDivisor), thread: mara_empty.clone() },
        TraceCase { family: "te_dbl_ok", split: "test", text: "DOUBLE IT", expected_intent: IntentClass::CalcDouble, expected_outcome: ToolOutcome::ExactNumber { value: 108, provenance: "54 x 2".into() }, thread: nib_54.clone() },
        TraceCase { family: "te_dbl_empty", split: "test", text: "DOUBLE THAT", expected_intent: IntentClass::CalcDouble, expected_outcome: ToolOutcome::Refused(RefusalReason::MissingContext), thread: mara_empty.clone() },
        TraceCase { family: "te_card_owl", split: "test", text: "TELL ME AN OWL FACT", expected_intent: IntentClass::LookupCard, expected_outcome: ToolOutcome::CardText { card_id: "CARD-03".into(), text: "OWLS TURN HEADS 270 DEG.".into() }, thread: mara_empty.clone() },
        TraceCase { family: "te_note_read", split: "test", text: "READ NOTE", expected_intent: IntentClass::ReadNote, expected_outcome: ToolOutcome::NoteText { text: "NIB: PET CAT IS MOSS".into() }, thread: nib_54.clone() },
        TraceCase { family: "te_chat_num", split: "test", text: "BUS 9 ARRIVED LATE", expected_intent: IntentClass::NoCall, expected_outcome: ToolOutcome::NoCall, thread: mara_empty.clone() },
        TraceCase { family: "te_chat_num2", split: "test", text: "THREE CATS SLEPT", expected_intent: IntentClass::NoCall, expected_outcome: ToolOutcome::NoCall, thread: mara_empty.clone() },
    ]
}

/// Fit the 330-byte quantized int8 intent classifier on the train split only.
pub fn fit_model(seed: u64) -> Result<IntIntentModel, String> {
    let panel = build_panel();
    let train_fams: BTreeSet<_> = panel.iter().filter(|c| c.split == "train").map(|c| c.family).collect();
    let test_fams: BTreeSet<_> = panel.iter().filter(|c| c.split == "test").map(|c| c.family).collect();
    if !train_fams.is_disjoint(&test_fams) {
        return Err("train and test families overlap".into());
    }
    let train: Vec<&TraceCase> = panel.iter().filter(|c| c.split == "train").collect();

    let mut wf = [[0.0f32; FEATURE_COUNT]; CLASS_COUNT];
    let mut bf = [0.0f32; CLASS_COUNT];
    let mut order: Vec<usize> = (0..train.len()).collect();
    let mut rng = seed ^ 0x9E37_79B9_7F4A_7C15;

    for _epoch in 0..40 {
        // Deterministic Fisher-Yates shuffle.
        for i in (1..order.len()).rev() {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            let j = ((rng >> 33) as usize) % (i + 1);
            order.swap(i, j);
        }
        for &idx in &order {
            let c = train[idx];
            let feats = extract_features(c.text);
            let y = c.expected_intent as usize;
            let mut best = 0usize;
            let mut best_s = f32::NEG_INFINITY;
            for (cls, row) in wf.iter().enumerate() {
                let mut s = bf[cls];
                for (f, &w) in row.iter().enumerate() {
                    if (feats >> f) & 1 != 0 {
                        s += w;
                    }
                }
                // Margin-augmented perceptron update (margin = 1.0).
                if cls != y {
                    s += 1.0;
                }
                if s > best_s {
                    best_s = s;
                    best = cls;
                }
            }
            if best != y {
                bf[y] += 1.0;
                bf[best] -= 1.0;
                let [target, predicted] = wf.get_disjoint_mut([y, best]).unwrap();
                for (f, (positive, negative)) in target.iter_mut().zip(predicted).enumerate() {
                    if (feats >> f) & 1 != 0 {
                        *positive += 1.0;
                        *negative -= 1.0;
                    }
                }
            }
        }
    }

    let max_abs = wf
        .iter()
        .flatten()
        .map(|v| v.abs())
        .fold(1.0f32, f32::max);
    let scale = 64.0 / max_abs;
    let weights: Vec<Vec<i8>> = wf
        .iter()
        .map(|row| row.iter().map(|&v| (v * scale).round().clamp(-127.0, 127.0) as i8).collect())
        .collect();
    let bias: Vec<i16> = bf
        .iter()
        .map(|&v| (v * scale).round().clamp(-2048.0, 2048.0) as i16)
        .collect();
    let digest = IntIntentModel::compute_digest(&weights, &bias);

    Ok(IntIntentModel {
        schema: SCHEMA_V1.to_string(),
        seed,
        margin_threshold: 8,
        feature_layout_sha256: sha256_hex(b"rotl8-xor-bigrams-and-words-64bit-v1"),
        weights,
        bias,
        weights_sha256: digest,
    })
}

#[derive(Debug, Serialize)]
pub struct RouteMetrics {
    pub route: String,
    pub total: usize,
    pub exact_end_to_end: usize,
    pub correct_refusals: usize,
    pub false_calls: usize,
    pub misses: Vec<String>,
}

fn evaluate_route(
    name: &str,
    cases: &[&TraceCase],
    model: Option<&IntIntentModel>,
) -> RouteMetrics {
    let mut exact = 0usize;
    let mut refusals = 0usize;
    let mut false_calls = 0usize;
    let mut misses = Vec::new();

    for c in cases {
        let outcome = if let Some(m) = model {
            let (pred, _) = m.predict(c.text);
            if pred == IntentClass::NoCall {
                ToolOutcome::NoCall
            } else {
                // Classifier proposes a tool; strict native validator still owns arguments & result.
                match parse_strict(c.text) {
                    Ok(prop) => execute_scratch(&prop, &c.thread),
                    Err(r) => ToolOutcome::Refused(r),
                }
            }
        } else {
            match parse_strict(c.text) {
                Ok(prop) => execute_scratch(&prop, &c.thread),
                Err(r) => ToolOutcome::Refused(r),
            }
        };

        if outcome == c.expected_outcome {
            exact += 1;
            if matches!(outcome, ToolOutcome::Refused(_)) {
                refusals += 1;
            }
        } else {
            if c.expected_intent == IntentClass::NoCall && outcome != ToolOutcome::NoCall {
                false_calls += 1;
            }
            misses.push(format!("{}: '{}' -> {:?}", c.family, c.text, outcome));
        }
    }

    RouteMetrics {
        route: name.to_string(),
        total: cases.len(),
        exact_end_to_end: exact,
        correct_refusals: refusals,
        false_calls,
        misses,
    }
}

/// Emit the 330-byte quantized int8 intent weights + CRC-16 constants for on-cartridge use in Saga Chat.
pub fn emit_saga_intent_weights_inc(model: &IntIntentModel) -> String {
    let mut raw = Vec::with_capacity(CLASS_COUNT * FEATURE_COUNT + CLASS_COUNT * 2);
    for row in &model.weights {
        for &w in row {
            raw.push(w as u8);
        }
    }
    for &b in &model.bias {
        raw.extend_from_slice(&b.to_le_bytes());
    }
    let crc = crate::convert::crc16_ccitt(&raw, 0xffff);
    let [crc_lo, crc_hi] = crc.to_le_bytes();
    let mut out = format!(
        "; Generated by tokens4nes-cli tool-route (seed {})\n\
         INTENT_MARGIN = {}\n\
         INTENT_CRC_LO = ${crc_lo:02X}\n\
         INTENT_CRC_HI = ${crc_hi:02X}\n\n\
         intent_weights:\n",
        model.seed, model.margin_threshold
    );
    for chunk in raw[..320].chunks(16) {
        out.push_str("    .byte ");
        for (i, b) in chunk.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&format!("${b:02X}"));
        }
        out.push('\n');
    }
    out.push_str("\nintent_bias:\n    .byte ");
    for (i, b) in raw[320..330].iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!("${b:02X}"));
    }
    out.push('\n');
    out
}

fn emit_intent_tables_inc(
    model: &IntIntentModel,
    cases: &[&TraceCase],
    tamper_weight: bool,
) -> String {
    let mut raw = Vec::with_capacity(CLASS_COUNT * FEATURE_COUNT + CLASS_COUNT * 2);
    for row in &model.weights {
        for &w in row {
            raw.push(w as u8);
        }
    }
    for &b in &model.bias {
        raw.extend_from_slice(&b.to_le_bytes());
    }
    let crc = crate::convert::crc16_ccitt(&raw, 0xffff);
    let [crc_lo, crc_hi] = crc.to_le_bytes();
    if tamper_weight {
        raw[64] ^= 0x01; // flip 1 bit in class 1 weights after computing pinned CRC
    }

    let mut out = format!(
        "; Generated by tokens4nes-cli tool-route (seed {})\n\
         INTENT_MARGIN     = {}\n\
         INTENT_CRC_LO     = ${crc_lo:02X}\n\
         INTENT_CRC_HI     = ${crc_hi:02X}\n\
         INTENT_CASE_COUNT = {}\n\n\
         intent_weights:\n",
        model.seed,
        model.margin_threshold,
        cases.len()
    );
    for chunk in raw[..320].chunks(16) {
        out.push_str("    .byte ");
        for (i, b) in chunk.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&format!("${b:02X}"));
        }
        out.push('\n');
    }
    out.push_str("\nintent_bias:\n    .byte ");
    for (i, b) in raw[320..330].iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!("${b:02X}"));
    }
    out.push_str("\n\nintent_case_lo:\n    .byte ");
    for i in 0..cases.len() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!("<icase_{i}"));
    }
    out.push_str("\nintent_case_hi:\n    .byte ");
    for i in 0..cases.len() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(">icase_{i}"));
    }
    out.push('\n');
    for (i, c) in cases.iter().enumerate() {
        let norm = normalize(c.text);
        out.push_str(&format!("icase_{i}: .byte \"{norm}\", 0\n"));
    }
    out
}

fn run_intent_rom(
    model: &IntIntentModel,
    cases: &[&TraceCase],
    mmc5: bool,
    tamper: bool,
) -> Result<(String, u64, Vec<u8>), String> {
    let board = if mmc5 { "MMC5" } else { "SXROM" };
    let work = RunDirectory::create(&std::env::temp_dir())?;
    fs::write(work.0.join("rom.s"), if mmc5 { INTENT_ROM_MMC5_S } else { INTENT_ROM_S })
        .map_err(|e| e.to_string())?;
    fs::write(work.0.join("intent_6502.inc"), INTENT_6502_INC).map_err(|e| e.to_string())?;
    fs::write(work.0.join("board.cfg"), if mmc5 { MMC5_CFG } else { SXROM_CFG })
        .map_err(|e| e.to_string())?;
    fs::write(
        work.0.join("intent_tables.inc"),
        emit_intent_tables_inc(model, cases, tamper),
    )
    .map_err(|e| e.to_string())?;

    let obj = work.0.join("intent.o");
    let nes = work.0.join("intent.nes");
    let map = work.0.join("intent.map");
    let ca = Command::new("ca65")
        .arg("--cpu")
        .arg("6502")
        .arg("-I")
        .arg(&work.0)
        .arg("-o")
        .arg(&obj)
        .arg(work.0.join("rom.s"))
        .output()
        .map_err(|e| format!("ca65: {e}"))?;
    if !ca.status.success() {
        return Err(format!("ca65 ({board}) failed:\n{}", String::from_utf8_lossy(&ca.stderr)));
    }
    let ld = Command::new("ld65")
        .arg("-C")
        .arg(work.0.join("board.cfg"))
        .arg("-m")
        .arg(&map)
        .arg("-o")
        .arg(&nes)
        .arg(&obj)
        .output()
        .map_err(|e| format!("ld65: {e}"))?;
    if !ld.status.success() {
        return Err(format!("ld65 ({board}) failed:\n{}", String::from_utf8_lossy(&ld.stderr)));
    }
    verify_nes2_file(&nes)?;
    let pre = crate::preflight::run_preflight(&nes, Some(&map), None)?;
    if !pre.passed {
        return Err(format!("tool-intent {board} ROM preflight failed: {:?}", pre.findings));
    }
    let rom = fs::read(&nes).map_err(|e| e.to_string())?;
    let mut m = Machine::open(&rom, None)?;
    for _ in 0..30 {
        m.step(0)?;
        if &m.prg_ram()[0x100..0x104] == b"TI01" {
            break;
        }
    }
    if &m.prg_ram()[0x100..0x104] != b"TI01" || m.prg_ram()[0x104] as usize != cases.len() {
        return Err(format!("tool-intent {board} did not finish TI01 evaluation"));
    }
    if m.max_nmi_cycles() > NTSC_VBLANK_BUDGET {
        return Err(format!(
            "tool-intent {board} NMI {} exceeded VBlank budget",
            m.max_nmi_cycles()
        ));
    }
    Ok((sha256_hex(&rom), m.max_nmi_cycles(), m.prg_ram().to_vec()))
}

/// Verify bit-exact 6502 parity on compiled SXROM and MMC5 cartridges across
/// all held-out cases (features, 5 signed int16 scores, predicted class) plus
/// on-cartridge tampered-weight refusal on both mappers.
pub fn cartridge_check() -> Result<(), String> {
    let model = fit_model(42)?;
    let panel = build_panel();
    let test_cases: Vec<&TraceCase> = panel.iter().filter(|c| c.split == "test").collect();

    for (board, mmc5) in [("SXROM", false), ("MMC5", true)] {
        let (rom_sha, max_nmi, ram) = run_intent_rom(&model, &test_cases, mmc5, false)?;
        for (i, c) in test_cases.iter().enumerate() {
            let base = i * 20;
            let got_feat = u64::from_le_bytes(ram[base..base + 8].try_into().unwrap());
            let want_feat = extract_features(c.text);
            let (want_cls, want_scores) = model.predict(c.text);
            let mut got_scores = [0i16; CLASS_COUNT];
            for (k, slot) in got_scores.iter_mut().enumerate() {
                let off = base + 8 + k * 2;
                *slot = i16::from_le_bytes([ram[off], ram[off + 1]]);
            }
            let got_cls = ram[base + 18];
            let got_status = ram[base + 19];
            if got_feat != want_feat
                || got_scores != want_scores
                || got_cls != want_cls as u8
                || got_status != 0x01
            {
                return Err(format!(
                    "6502 {board} intent parity mismatch on case {} ('{}'): feat {:016X}/{:016X}, scores {:?}/{:?}, cls {}/{}, status {:02X}",
                    c.family, c.text, got_feat, want_feat, got_scores, want_scores, got_cls, want_cls as u8, got_status
                ));
            }
        }

        // On-cartridge tampered-weight control: 1 flipped bit must refuse dispatch on all cases.
        let (_, _, bad_ram) = run_intent_rom(&model, &test_cases, mmc5, true)?;
        for (i, c) in test_cases.iter().enumerate() {
            let base = i * 20;
            if bad_ram[base + 18] != 0 || bad_ram[base + 19] != 0xEE {
                return Err(format!(
                    "6502 {board} tampered-weight control did not refuse case {} (cls={}, status={:02X})",
                    c.family,
                    bad_ram[base + 18],
                    bad_ram[base + 19]
                ));
            }
        }

        println!(
            "  [PASS] Tool-intent 6502 {board} parity (#138): {}/{} cases bit-exact (features, 5x i16 scores, class), ROM {}, NMI {} cyc, tampered-weight cart refused",
            test_cases.len(),
            test_cases.len(),
            &rom_sha[..16],
            max_nmi
        );
    }
    Ok(())
}

/// CI check for #138: fit on train families, evaluate held-out test families
/// comparing rules vs classifier+validator, verify 4 host negative controls,
/// and verify bit-exact 6502 SXROM execution + tampered-weight refusal.
pub fn check() -> Result<(), String> {
    let model = fit_model(42)?;
    model.verify_digest()?;

    let panel = build_panel();
    let test_cases: Vec<&TraceCase> = panel.iter().filter(|c| c.split == "test").collect();
    let rules = evaluate_route("rules_parser", &test_cases, None);
    let learned = evaluate_route("int8_classifier_plus_validator", &test_cases, Some(&model));

    // Rules control must be 100% exact with 0 false calls on the held-out panel.
    if rules.exact_end_to_end != rules.total || rules.false_calls != 0 {
        return Err(format!(
            "rules control failed held-out panel: {}/{} exact, {} false calls, misses={:?}",
            rules.exact_end_to_end, rules.total, rules.false_calls, rules.misses
        ));
    }

    // Negative control 1: substituted weight digest must be rejected.
    let mut tampered = model.clone();
    tampered.weights[1][0] = tampered.weights[1][0].wrapping_add(1);
    if tampered.verify_digest().is_ok() {
        return Err("tampered weight digest was not rejected".into());
    }

    // Negative control 2: stale result after draft edit must not commit.
    let mut thread = ThreadState {
        speaker: "NIB".into(),
        last_confirmed: Some(54),
        note: None,
    };
    let out = execute_scratch(&ToolProposal::CalcDouble, &thread);
    if commit_if_valid(&out, &mut thread, "DOUBLE THAT", "DOUBLE 10", false)
        != Err(RefusalReason::StaleDraft)
        || thread.last_confirmed != Some(54)
    {
        return Err("stale draft commit was not rejected".into());
    }

    // Negative control 3: cancelled call discards pending result.
    if commit_if_valid(&out, &mut thread, "DOUBLE THAT", "DOUBLE THAT", true)
        != Err(RefusalReason::Cancelled)
        || thread.last_confirmed != Some(54)
    {
        return Err("cancelled call committed to thread".into());
    }

    // Negative control 4: cross-contact isolation (Mara cannot double Nib's 54).
    let mara = ThreadState {
        speaker: "MARA".into(),
        last_confirmed: None,
        note: None,
    };
    if execute_scratch(&ToolProposal::CalcDouble, &mara)
        != ToolOutcome::Refused(RefusalReason::MissingContext)
    {
        return Err("cross-contact reference leaked previous speaker's value".into());
    }

    let adopt_learned =
        learned.exact_end_to_end > rules.exact_end_to_end && learned.false_calls <= rules.false_calls;
    println!(
        "  [PASS] Tool routing (#138): rules {}/{} (0 false), int8 classifier+validator {}/{} ({} false, 330 B, adopt_learned={}), 4/4 negative controls OK",
        rules.exact_end_to_end,
        rules.total,
        learned.exact_end_to_end,
        learned.total,
        learned.false_calls,
        adopt_learned
    );
    cartridge_check()?;
    Ok(())
}

pub fn cmd(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("fit") => {
            let out = args.get(1).ok_or("usage: tokens4nes-cli tool-route fit <model.json> [--seed N]")?;
            let seed = args
                .windows(2)
                .find(|w| w[0] == "--seed")
                .and_then(|w| w[1].parse::<u64>().ok())
                .unwrap_or(42);
            let m = fit_model(seed)?;
            if let Some(p) = Path::new(out).parent()
                && !p.as_os_str().is_empty()
            {
                fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            fs::write(out, serde_json::to_string_pretty(&m).map_err(|e| e.to_string())? + "\n")
                .map_err(|e| e.to_string())?;
            println!(
                "Fitted 330-byte int8 intent model (seed {seed}, digest {}) -> {out}",
                &m.weights_sha256[..16]
            );
            Ok(())
        }
        Some("inspect") => {
            let path = args.get(1).ok_or("usage: tokens4nes-cli tool-route inspect <model.json>")?;
            let m: IntIntentModel =
                serde_json::from_str(&fs::read_to_string(path).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            m.verify_digest()?;
            println!(
                "schema={} seed={} bytes=330 margin={} digest={}",
                m.schema, m.seed, m.margin_threshold, m.weights_sha256
            );
            Ok(())
        }
        Some("ask") => {
            let text = args.get(1).ok_or("usage: tokens4nes-cli tool-route ask <text> [--last N]")?;
            let last = args
                .windows(2)
                .find(|w| w[0] == "--last")
                .and_then(|w| w[1].parse::<u8>().ok());
            let thread = ThreadState {
                speaker: "NIB".into(),
                last_confirmed: last,
                note: None,
            };
            let m = fit_model(42)?;
            let (pred, scores) = m.predict(text);
            let outcome = match parse_strict(text) {
                Ok(prop) => execute_scratch(&prop, &thread),
                Err(r) => ToolOutcome::Refused(r),
            };
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "text": text,
                    "predicted_intent": pred.name(),
                    "scores": scores,
                    "validated_outcome": outcome
                }))
                .unwrap()
            );
            Ok(())
        }
        Some("compare") => {
            let m = fit_model(42)?;
            let panel = build_panel();
            let test_cases: Vec<&TraceCase> = panel.iter().filter(|c| c.split == "test").collect();
            let rules = evaluate_route("rules_parser", &test_cases, None);
            let learned = evaluate_route("int8_classifier_plus_validator", &test_cases, Some(&m));
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "schema": SCHEMA_V1,
                    "weight_bytes": 330,
                    "weights_sha256": m.weights_sha256,
                    "rules": rules,
                    "learned": learned
                }))
                .unwrap()
            );
            Ok(())
        }
        Some("cartridge-check") => cartridge_check(),
        Some("check") => check(),
        _ => Err(
            "usage: tokens4nes-cli tool-route <fit <out.json> | inspect <in.json> | ask <text> | compare | cartridge-check | check>"
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordered_operations_half_of_seven_and_bounds() {
        let empty = ThreadState::default();
        assert_eq!(
            execute_scratch(&parse_strict("HALF OF SEVEN").unwrap(), &empty),
            ToolOutcome::ExactDivMod {
                quotient: 3,
                remainder: 1,
                provenance: "7 / 2".into()
            }
        );
        assert_eq!(
            execute_scratch(&parse_strict("SUBTRACT 3 FROM 10").unwrap(), &empty),
            ToolOutcome::ExactNumber {
                value: 7,
                provenance: "10 - 3".into()
            }
        );
        assert_eq!(
            execute_scratch(&parse_strict("3 MINUS 10").unwrap(), &empty),
            ToolOutcome::Refused(RefusalReason::ResultUnderflow)
        );
        assert_eq!(
            parse_strict("2 PLUS 3 PLUS 4"),
            Err(RefusalReason::ExtraArguments)
        );
    }
}
