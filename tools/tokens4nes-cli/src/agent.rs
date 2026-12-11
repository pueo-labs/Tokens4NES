//! Prefix-Cached Local Runner & Constrained Logit-Guided Agent Harness (pure Rust).
//!
//! Demonstrates how to run a 260K-parameter int8 NES transformer seriously:
//!   1. `tokens4nes-cli run`: Run arbitrary prompts on the bit-exact 6502 integer
//!      transformer with optional battery-RAM-style KV-prefix snapshotting (`RKV1`),
//!      top-K/temperature/repetition-penalty controls, and exact CRC-16 receipts.
//!   2. `tokens4nes-cli agent`: Deterministic constrained logit-guided agent loop that
//!      caches the system prompt in KV RAM, scores bounded tool actions using exact
//!      Q9 logits via KV-cache branching, enforces the 84-token (32 KiB PRG-RAM)
//!      context window, and executes deterministic tools with zero JSON-parse failures.

use crate::ref_model::{
    crc16_update_token, softmax_f64, IntTransformer, KvSnapshot, Tokenizer, MAX_POS, Q_QK,
};
use std::path::Path;

pub struct RunOptions {
    pub prompt: String,
    pub max_tokens: usize,
    pub top_k: usize,
    pub temp: f32,
    pub rep_pen: bool,
    pub dry: bool,
    pub seed: u16,
    pub json: bool,
}

pub struct AgentEvalMetrics {
    pub prefix_len: usize,
    pub turn_len: usize,
    pub cold_prefill_tokens: usize,
    pub warm_prefill_tokens: usize,
    pub prefix_exact_crc: u16,
    pub prefix_bit_exact: bool,
    pub constrained_valid_turns: usize,
    pub constrained_total_turns: usize,
    pub unconstrained_json_valid: usize,
    pub max_ctx_used: usize,
    pub act_sparsity_pct: f64,
}

fn json_esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

pub fn run_local_inference(
    tok_path: &Path,
    tables_dir: &Path,
    opts: &RunOptions,
    load_prefix: Option<&Path>,
    save_prefix: Option<&Path>,
) -> Result<(), String> {
    if opts.dry && (opts.rep_pen || load_prefix.is_some()) {
        return Err("DRY requires the full prompt history and a single penalty mode".into());
    }
    let tok = Tokenizer::load(tok_path)?;
    let mut model = IntTransformer::load(tables_dir)?;
    model.reset_cache();

    let mut pos = 0usize;
    let mut prev_tok = 1usize;
    let prompt_ids: Vec<usize> = if let Some(pfx_path) = load_prefix {
        let snap = KvSnapshot::load_file(pfx_path)?;
        model.restore_kv(&snap);
        pos = snap.pos;
        tok.encode(&opts.prompt, false, false)
    } else {
        tok.encode(&opts.prompt, true, false)
    };

    if prompt_ids.is_empty() {
        return Err("a loaded KV prefix needs a suffix to produce fresh logits".to_string());
    }
    if pos + prompt_ids.len() > MAX_POS {
        return Err(format!(
            "prompt length {} + prefix {} exceeds 32 KiB PRG-RAM limit ({} tokens)",
            prompt_ids.len(),
            pos,
            MAX_POS
        ));
    }

    let mut last_logits = vec![0i16; 512];
    for &tid in &prompt_ids {
        last_logits = model.forward(tid, pos, None);
        prev_tok = tid;
        pos += 1;
    }

    if let Some(save_p) = save_prefix {
        let snap = model.snapshot_kv(pos);
        snap.save_file(save_p)?;
    }

    let inv_temp_q4 = if opts.temp <= 0.05 {
        16
    } else {
        ((16.0 / opts.temp).round() as i32).clamp(4, 64)
    };
    let mut lfsr = if opts.seed == 0 { 0x1234 } else { opts.seed };
    let mut crc = 0xFFFFu16;
    let mut gen_ids = Vec::new();
    let max_gen = opts.max_tokens.min(MAX_POS - pos + 1);

    let mut dry_history = prompt_ids.clone();
    for index in 0..max_gen {
        if opts.dry { IntTransformer::apply_dry(&mut last_logits, &dry_history, 420, 2); }
        let (nxt, next_lfsr) =
            model.sample_next(&last_logits, opts.top_k, inv_temp_q4, lfsr, &gen_ids, opts.rep_pen);
        lfsr = next_lfsr;
        crc = crc16_update_token(crc, nxt as u16);
        gen_ids.push(nxt);
        if opts.dry { dry_history.push(nxt); }
        if index + 1 == max_gen || pos >= MAX_POS {
            break;
        }
        last_logits = model.forward(nxt, pos, None);
        pos += 1;
    }

    let mut decoded = String::new();
    let mut p = prev_tok;
    for &tid in &gen_ids {
        if tid == 1 || tid == 2 {
            p = tid;
            continue;
        }
        decoded.push_str(&tok.decode(p, tid));
        p = tid;
    }

    let sparsity = if model.total_act_cols > 0 {
        (model.zero_act_cols as f64) * 100.0 / (model.total_act_cols as f64)
    } else {
        0.0
    };

    if opts.json {
        println!(
            "{{\"schema_version\":\"1.0\",\"command\":\"run\",\"status\":\"pass\",\"prompt\":\"{}\",\"generated\":\"{}\",\"generated_tokens\":{},\"context_used\":{},\"context_max\":{},\"crc16\":\"0x{:04X}\",\"residual_sat\":{},\"act_sparsity_pct\":{:.2}}}",
            json_esc(&opts.prompt),
            json_esc(&decoded),
            gen_ids.len(),
            pos,
            MAX_POS,
            crc,
            model.residual_sat,
            sparsity
        );
    } else {
        println!("Prompt       : {}", opts.prompt);
        println!("Generated    : {}", decoded);
        println!(
            "Receipt      : CRC-16=0x{:04X} | tokens={} | ctx={}/{} | res_sat={} | act_zero_skip={:.1}%",
            crc,
            gen_ids.len(),
            pos,
            MAX_POS,
            model.residual_sat,
            sparsity
        );
    }
    Ok(())
}

/// Score a multi-token candidate continuation under the exact 6502 int8 model
/// starting from `base_snap` and `base_logits` (without mutating the caller's turn state).
fn score_candidate_q9(
    model: &mut IntTransformer,
    base_snap: &KvSnapshot,
    base_logits: &[i16],
    cand_ids: &[usize],
) -> f64 {
    if cand_ids.is_empty() {
        return f64::NEG_INFINITY;
    }
    model.restore_kv(base_snap);
    let mut pos = base_snap.pos;
    let mut cur_logits = base_logits.to_vec();
    let mut logp_sum = 0.0f64;

    for (i, &tid) in cand_ids.iter().enumerate() {
        let f64_lg: Vec<f64> = cur_logits
            .iter()
            .map(|&v| (v as f64) / ((1 << Q_QK) as f64))
            .collect();
        let probs = softmax_f64(&f64_lg);
        logp_sum += probs[tid].max(1e-12).ln();
        if i + 1 < cand_ids.len() && pos < MAX_POS {
            cur_logits = model.forward(tid, pos, None);
            pos += 1;
        }
    }
    model.restore_kv(base_snap);
    logp_sum / (cand_ids.len() as f64)
}

#[derive(Clone, Copy)]
struct AgentTool {
    name: &'static str,
    phrase: &'static str,
    observation: &'static str,
}

const STATION_TOOLS: [AgentTool; 5] = [
    AgentTool {
        name: "LISTEN",
        phrase: " heard a bell.",
        observation: " Bell north.",
    },
    AgentTool {
        name: "CHECK_LIGHT",
        phrase: " saw the light.",
        observation: " Lamp on.",
    },
    AgentTool {
        name: "SIGNAL_BOAT",
        phrase: " waved to the boat.",
        observation: " Boat safe.",
    },
    AgentTool {
        name: "LOG_NOTE",
        phrase: " wrote a note.",
        observation: " Saved.",
    },
    AgentTool {
        name: "FINISH",
        phrase: " went to sleep.",
        observation: " Done.",
    },
];

pub fn run_constrained_agent(
    tok_path: &Path,
    tables_dir: &Path,
    goal: &str,
    max_turns: usize,
    json: bool,
) -> Result<(), String> {
    let tok = Tokenizer::load(tok_path)?;
    let mut model = IntTransformer::load(tables_dir)?;
    model.reset_cache();

    // 1. Prefill compact system prefix ONCE and snapshot KV cache (mirrors 32 KiB PRG-RAM prefix cache)
    let sys_prefix = "At night, Tom";
    let pfx_ids = tok.encode(sys_prefix, true, false);
    let mut pos = 0usize;
    let mut last_logits = vec![0i16; 512];
    for &tid in &pfx_ids {
        last_logits = model.forward(tid, pos, None);
        pos += 1;
    }
    let prefix_snap = model.snapshot_kv(pos);

    // 2. Feed concise goal into active turn context
    let goal_ids = tok.encode(goal, false, false);
    for &tid in &goal_ids {
        if pos + 10 >= MAX_POS {
            break;
        }
        last_logits = model.forward(tid, pos, None);
        pos += 1;
    }

    let mut used_tools = Vec::new();
    let mut trace_rows = Vec::new();
    let mut crc = 0xFFFFu16;
    let turns = max_turns.clamp(1, 5);

    for turn in 0..turns {
        let turn_snap = model.snapshot_kv(pos);
        let mut best_idx = None;
        let mut best_score = f64::NEG_INFINITY;

        for (idx, tool) in STATION_TOOLS.iter().enumerate() {
            if used_tools.contains(&idx) {
                continue;
            }
            if turn == 0 && tool.name == "FINISH" {
                continue;
            }
            let cand_ids = tok.encode(tool.phrase, false, false);
            if pos + cand_ids.len() + 6 >= MAX_POS {
                continue;
            }
            let sc = score_candidate_q9(&mut model, &turn_snap, &last_logits, &cand_ids);
            if sc > best_score {
                best_score = sc;
                best_idx = Some(idx);
            }
        }

        let Some(chosen) = best_idx else {
            break;
        };
        used_tools.push(chosen);
        let tool = STATION_TOOLS[chosen];

        // Commit chosen tool phrase + deterministic tool observation into active KV cache
        let step_text = format!("{}{}", tool.phrase, tool.observation);
        let step_ids = tok.encode(&step_text, false, false);
        for &tid in &step_ids {
            if pos + 2 >= MAX_POS {
                break;
            }
            last_logits = model.forward(tid, pos, None);
            crc = crc16_update_token(crc, tid as u16);
            pos += 1;
        }

        // Bounded 3-token live radio note from the int8 model
        let mut note_ids = Vec::new();
        let mut lfsr = 0x1234u16 ^ ((turn as u16) << 4);
        for _ in 0..3 {
            if pos >= MAX_POS {
                break;
            }
            let (nxt, nl) = model.sample_next(&last_logits, 1, 16, lfsr, &note_ids, true);
            lfsr = nl;
            note_ids.push(nxt);
            crc = crc16_update_token(crc, nxt as u16);
            last_logits = model.forward(nxt, pos, None);
            pos += 1;
        }
        let note_txt = tok.decode_ids(&note_ids);
        trace_rows.push((turn + 1, tool.name, best_score, tool.observation, note_txt, pos));
        if tool.name == "FINISH" {
            break;
        }
    }

    if json {
        let rows_json: Vec<String> = trace_rows
            .iter()
            .map(|(t, name, sc, obs, note, p)| {
                format!(
                    "{{\"turn\":{},\"tool\":\"{}\",\"avg_logp\":{:.4},\"observation\":\"{}\",\"model_note\":\"{}\",\"ctx_pos\":{}}}",
                    t,
                    name,
                    sc,
                    json_esc(obs),
                    json_esc(note),
                    p
                )
            })
            .collect();
        println!(
            "{{\"schema_version\":\"1.0\",\"command\":\"agent\",\"status\":\"pass\",\"prefix_tokens\":{},\"final_ctx\":{},\"max_ctx\":{},\"crc16\":\"0x{:04X}\",\"residual_sat\":{},\"turns\":[{}]}}",
            prefix_snap.pos,
            pos,
            MAX_POS,
            crc,
            model.residual_sat,
            rows_json.join(",")
        );
    } else {
        println!(
            "=== Constrained Logit-Guided 6502 Agent (cached prefix={} toks, SRAM limit={}) ===",
            prefix_snap.pos, MAX_POS
        );
        println!("Goal: {}", goal);
        for (t, name, sc, obs, note, p) in &trace_rows {
            println!(
                "  Turn {} | tool={:<11} (logp={:+.3}) | obs='{}' | live_note='{}' | ctx={}/{}",
                t,
                name,
                sc,
                obs.trim(),
                note.trim(),
                p,
                MAX_POS
            );
        }
        println!(
            "Agent Receipt: CRC-16=0x{:04X} | valid_turns={}/{} | res_sat={}",
            crc,
            trace_rows.len(),
            turns,
            model.residual_sat
        );
    }
    Ok(())
}

pub fn eval_agent_and_prefix(
    tok: &Tokenizer,
    model: &mut IntTransformer,
) -> Result<AgentEvalMetrics, String> {
    // 5a. Prove KV-Prefix Caching is 100% bit-exact with cold full prefill!
    let prefix_text = "Once upon a time, at night,";
    let turn_text = " a boat";
    let pfx_ids = tok.encode(prefix_text, true, false);
    let turn_ids = tok.encode(turn_text, false, false);
    let mut full_ids = pfx_ids.clone();
    full_ids.extend_from_slice(&turn_ids);

    // Cold run: prefill all prefix + turn tokens from pos 0
    model.reset_cache();
    let mut cold_lg = vec![0i16; 512];
    for (p, &tid) in full_ids.iter().enumerate() {
        cold_lg = model.forward(tid, p, None);
    }
    let mut cold_crc = 0xFFFFu16;
    let mut cold_pos = full_ids.len();
    for _ in 0..4 {
        let (nxt, _) = model.sample_next(&cold_lg, 1, 16, 0x1234, &[], false);
        cold_crc = crc16_update_token(cold_crc, nxt as u16);
        cold_lg = model.forward(nxt, cold_pos, None);
        cold_pos += 1;
    }

    // Warm run: snapshot after prefix, restore snapshot, only prefill turn_ids!
    model.reset_cache();
    for (p, &tid) in pfx_ids.iter().enumerate() {
        let _ = model.forward(tid, p, None);
    }
    let snap = model.snapshot_kv(pfx_ids.len());

    // Corrupt live cache to prove restore_kv actually reconstructs exact state
    model.reset_cache();
    model.restore_kv(&snap);

    let mut warm_lg = vec![0i16; 512];
    let mut warm_pos = snap.pos;
    for &tid in &turn_ids {
        warm_lg = model.forward(tid, warm_pos, None);
        warm_pos += 1;
    }
    let mut warm_crc = 0xFFFFu16;
    for _ in 0..4 {
        let (nxt, _) = model.sample_next(&warm_lg, 1, 16, 0x1234, &[], false);
        warm_crc = crc16_update_token(warm_crc, nxt as u16);
        warm_lg = model.forward(nxt, warm_pos, None);
        warm_pos += 1;
    }

    let sparsity = if model.total_act_cols > 0 {
        (model.zero_act_cols as f64) * 100.0 / (model.total_act_cols as f64)
    } else {
        0.0
    };

    if cold_crc != warm_crc {
        return Err(format!(
            "KV-prefix cache mismatch: cold CRC=0x{:04X} != warm CRC=0x{:04X}",
            cold_crc, warm_crc
        ));
    }

    // 5b. Compare Unconstrained Free-Form JSON vs Constrained Logit-Guided Tool Dispatch
    let mut uncon_valid = 0usize;
    let json_prompt = tok.encode("{\"tool\":", true, false);
    model.reset_cache();
    let mut lg = vec![0i16; 512];
    for (p, &tid) in json_prompt.iter().enumerate() {
        lg = model.forward(tid, p, None);
    }
    let mut uncon_gen = Vec::new();
    for step in 0..12 {
        let (nxt, _) = model.sample_next(&lg, 1, 16, 0x1234, &uncon_gen, true);
        uncon_gen.push(nxt);
        lg = model.forward(nxt, json_prompt.len() + step, None);
    }
    let uncon_txt = format!("{{\"tool\":{}", tok.decode_ids(&uncon_gen));
    if uncon_txt.contains("\"LISTEN\"") && uncon_txt.contains('}') {
        uncon_valid += 1;
    }

    // Constrained 4-turn agent benchmark (reuses cached prefix!)
    model.restore_kv(&snap);
    let mut pos = snap.pos;
    let mut last_lg = vec![0i16; 512];
    for &tid in &turn_ids {
        last_lg = model.forward(tid, pos, None);
        pos += 1;
    }
    let mut used = Vec::new();
    let mut valid_turns = 0usize;
    let total_turns = 4usize;
    for turn in 0..total_turns {
        let tsnap = model.snapshot_kv(pos);
        let mut best_idx = None;
        let mut best_sc = f64::NEG_INFINITY;
        for (idx, tool) in STATION_TOOLS.iter().enumerate() {
            if used.contains(&idx) || (turn == 0 && tool.name == "FINISH") {
                continue;
            }
            let cids = tok.encode(tool.phrase, false, false);
            if pos + cids.len() + 6 >= MAX_POS {
                continue;
            }
            let sc = score_candidate_q9(model, &tsnap, &last_lg, &cids);
            if sc > best_sc {
                best_sc = sc;
                best_idx = Some(idx);
            }
        }
        if let Some(ch) = best_idx {
            used.push(ch);
            valid_turns += 1;
            let st = format!("{}{}", STATION_TOOLS[ch].phrase, STATION_TOOLS[ch].observation);
            for &tid in &tok.encode(&st, false, false) {
                if pos + 2 >= MAX_POS {
                    break;
                }
                last_lg = model.forward(tid, pos, None);
                pos += 1;
            }
        }
    }

    Ok(AgentEvalMetrics {
        prefix_len: pfx_ids.len(),
        turn_len: turn_ids.len(),
        cold_prefill_tokens: full_ids.len(),
        warm_prefill_tokens: turn_ids.len(),
        prefix_exact_crc: warm_crc,
        prefix_bit_exact: cold_crc == warm_crc,
        constrained_valid_turns: valid_turns,
        constrained_total_turns: total_turns,
        unconstrained_json_valid: uncon_valid,
        max_ctx_used: pos,
        act_sparsity_pct: sparsity,
    })
}
