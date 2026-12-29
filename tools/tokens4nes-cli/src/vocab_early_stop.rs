//! Exact host-only early-stop study for losing vocabulary rows (#158).
//!
//! Limited strictly to deterministic greedy argmax at the tied LM head.
//! Sampling and T3 fidelity checks still require full logits.

use crate::ref_model::{IntTransformer, QView, Q_QK, RECEIPT_PROMPTS, Tokenizer, clamp_i16};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

/// Measured 70-token LM-head share of total cycles from `docs/eval-receipts.json`.
pub const MEASURED_HEAD_FRACTION_SXROM: f64 = 0.0888;
pub const MEASURED_HEAD_FRACTION_MMC5: f64 = 0.0861;

/// Exact integer Q6.9 rescale for one vocabulary row, bit-exact with
/// `IntTransformer::matvec_rescale_raw` (`ref_model.rs`). Monotonically
/// non-decreasing in `acc` for all `m_x >= 0`, `sm >= 0`.
#[inline]
pub fn rescale_row_q9(acc: i64, m_x: u8, e_x: u8, sm: u8, se: u8) -> i16 {
    if m_x == 0 || sm == 0 || acc == 0 {
        return 0;
    }
    let m_comb = ((i64::from(m_x) * i64::from(sm)) + 128) >> 8;
    let shift = i32::from(e_x) + i32::from(se) - 8 - Q_QK;
    let neg = acc < 0;
    let mag = acc.abs();
    let prod = mag * m_comb;
    let mut val = if shift > 0 {
        (prod + (1i64 << (shift - 1))) >> shift
    } else if shift < 0 {
        prod << (-shift)
    } else {
        prod
    };
    if neg {
        val = -val;
    }
    let mut sat = 0usize;
    clamp_i16(val, &mut sat)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BoundKind {
    /// One byte per `(row, block)`: `max_j |w[row, j]|` paired with `sum_j |x_j|`.
    BlockMaxW,
    /// Conservative minimum of `act_l1 * max_w` and `act_max * w_l1` per block.
    TighterDual,
}

impl BoundKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::BlockMaxW => "block_max_w_u8",
            Self::TighterDual => "dual_maxw_l1w",
        }
    }

    pub fn rom_bytes_per_block(self) -> usize {
        match self {
            Self::BlockMaxW => 1,
            Self::TighterDual => 3, // u8 max_w + u16 w_l1
        }
    }
}

/// Precomputed conservative per-block weight bounds for a vocabulary head.
pub struct HeadBounds {
    pub n_out: usize,
    pub n_in: usize,
    pub block_len: usize,
    pub num_blocks: usize,
    /// Row-major `[row * num_blocks + b]`: max |w[row, j]| for j in block b (`0..=128`).
    pub max_w: Vec<u8>,
    /// Row-major `[row * num_blocks + b]`: sum |w[row, j]| for j in block b.
    pub l1_w: Vec<u16>,
}

impl HeadBounds {
    pub fn build(w: QView<'_>, block_len: usize) -> Result<Self, String> {
        if block_len == 0 || !w.n_in.is_multiple_of(block_len) {
            return Err(format!(
                "block_len {block_len} does not divide n_in {}",
                w.n_in
            ));
        }
        let num_blocks = w.n_in / block_len;
        let mut max_w = vec![0u8; w.n_out * num_blocks];
        let mut l1_w = vec![0u16; w.n_out * num_blocks];
        for row in 0..w.n_out {
            for b in 0..num_blocks {
                let mut m = 0u8;
                let mut l1 = 0u16;
                for j in (b * block_len)..((b + 1) * block_len) {
                    let wt = (i32::from(w.w_col[j * w.n_out + row]) - 128).unsigned_abs();
                    m = m.max(wt as u8);
                    l1 = l1.saturating_add(wt as u16);
                }
                max_w[row * num_blocks + b] = m;
                l1_w[row * num_blocks + b] = l1;
            }
        }
        Ok(Self {
            n_out: w.n_out,
            n_in: w.n_in,
            block_len,
            num_blocks,
            max_w,
            l1_w,
        })
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct StepStats {
    pub winner: usize,
    pub winner_logit: i16,
    pub complete_rows: usize,
    pub pruned_rows: usize,
    pub blocks_eval: usize,
    pub macs_eval: usize,
    pub nz_macs_eval: usize,
    pub bound_checks: usize,
    pub bound_muls: usize,
    pub rescales: usize,
    pub bytes_read: usize,
    pub bank_switches: usize,
}

/// Deterministic greedy argmax with exact block-wise upper-bound rejection.
/// Preserves the exact tie-breaking order of `sample_next` (lowest token ID wins).
pub fn greedy_early_stop(
    w: QView<'_>,
    bounds: &HeadBounds,
    x_q: &[i8],
    m_x: u8,
    e_x: u8,
    prev_winner: Option<usize>,
    kind: BoundKind,
) -> StepStats {
    assert_eq!(x_q.len(), w.n_in);
    assert_eq!(bounds.n_out, w.n_out);
    assert_eq!(bounds.n_in, w.n_in);

    // If activation scale is zero, every logit is 0 and token 0 wins by tie rule.
    if m_x == 0 {
        return StepStats {
            winner: 0,
            winner_logit: 0,
            complete_rows: 1,
            ..Default::default()
        };
    }

    let nb = bounds.num_blocks;
    let blen = bounds.block_len;
    let mut act_l1 = vec![0u16; nb];
    let mut act_max = vec![0u8; nb];
    let mut act_nz = vec![0usize; nb];
    for b in 0..nb {
        let mut l1 = 0u16;
        let mut mx = 0u8;
        let mut nz = 0usize;
        for &xj in &x_q[b * blen..(b + 1) * blen] {
            if xj != 0 {
                nz += 1;
                let a = i32::from(xj).unsigned_abs();
                l1 += a as u16;
                mx = mx.max(a as u8);
            }
        }
        act_l1[b] = l1;
        act_max[b] = mx;
        act_nz[b] = nz;
    }

    let mut stats = StepStats::default();
    let mut best_id = usize::MAX;
    let mut best_logit = i16::MIN;

    let first = prev_winner.filter(|&id| id < w.n_out);
    let mut order = Vec::with_capacity(w.n_out);
    if let Some(id) = first {
        order.push(id);
    }
    for row in 0..w.n_out {
        if Some(row) != first {
            order.push(row);
        }
    }

    for row in order {
        let sm = w.sm[row];
        let se = w.se[row];
        stats.bytes_read += 2; // sm[row], se[row]
        if sm == 0 {
            stats.complete_rows += 1;
            if best_id == usize::MAX || 0 > best_logit || (0 == best_logit && row < best_id) {
                best_id = row;
                best_logit = 0;
            }
            continue;
        }

        let mut acc = 0i64;
        let mut pruned = false;
        let mut prev_bank = None::<usize>;

        for (b, &block_nz) in act_nz.iter().enumerate() {
            let col_start = b * blen;
            // Emb weights span Bank 0 (cols 0..31) and Bank 1 (cols 32..63) on stock carts.
            let bank = usize::from(col_start >= 32);
            if prev_bank != Some(bank) {
                stats.bank_switches += 1;
                prev_bank = Some(bank);
            }
            for (j, &xq) in x_q.iter().enumerate().skip(col_start).take(blen) {
                let xj = i64::from(xq);
                let wt = i64::from(w.w_col[j * w.n_out + row]) - 128;
                acc += xj * wt;
            }
            stats.blocks_eval += 1;
            stats.macs_eval += blen;
            stats.nz_macs_eval += block_nz;
            stats.bytes_read += blen;

            // Check exact upper bound after non-final blocks once we have an incumbent.
            if b + 1 < nb && best_id != usize::MAX {
                let mut rem_bound = 0i64;
                let mut uncertain = false;
                for k in (b + 1)..nb {
                    let idx = row * nb + k;
                    let term_maxw = i64::from(act_l1[k]) * i64::from(bounds.max_w[idx]);
                    stats.bytes_read += kind.rom_bytes_per_block();
                    stats.bound_muls += 1;
                    let term = match kind {
                        BoundKind::BlockMaxW => term_maxw,
                        BoundKind::TighterDual => {
                            stats.bound_muls += 1;
                            let term_l1w = i64::from(act_max[k]) * i64::from(bounds.l1_w[idx]);
                            term_maxw.min(term_l1w)
                        }
                    };
                    match rem_bound.checked_add(term) {
                        Some(v) => rem_bound = v,
                        None => {
                            uncertain = true;
                            break;
                        }
                    }
                }
                if !uncertain && let Some(acc_upper) = acc.checked_add(rem_bound) {
                    let upper_logit = rescale_row_q9(acc_upper, m_x, e_x, sm, se);
                    stats.bound_checks += 1;
                    stats.rescales += 1;
                    // Exact tie rule: lower token ID wins equal logits.
                    let strictly_loses = if row < best_id {
                        upper_logit < best_logit
                    } else {
                        upper_logit <= best_logit
                    };
                    if strictly_loses {
                        stats.pruned_rows += 1;
                        pruned = true;
                        break;
                    }
                }
            }
        }

        if !pruned {
            let logit = rescale_row_q9(acc, m_x, e_x, sm, se);
            stats.complete_rows += 1;
            stats.rescales += 1;
            if best_id == usize::MAX || logit > best_logit || (logit == best_logit && row < best_id)
            {
                best_id = row;
                best_logit = logit;
            }
        }
    }

    stats.winner = best_id;
    stats.winner_logit = best_logit;
    stats
}

/// Fitted 6502 cycle estimates grounded in `docs/cost-model.md`.
#[derive(Clone, Copy, Default, Debug)]
pub struct CycleEstimate {
    pub baseline_sxrom: f64,
    pub early_stop_sxrom: f64,
    pub baseline_mmc5: f64,
    pub early_stop_mmc5: f64,
}

pub fn estimate_step_cycles(stats: &StepStats, nz_cols: usize, n_out: usize) -> CycleEstimate {
    // Stock column-major LM head: 4 chunks of 128x64 (`docs/cost-model.md` fitted op model):
    //   SXROM: a=63.88/MAC, per-row (zero 22 + finish 33 + rescale 521) = 576/row
    //   MMC5:  a=44.99/MAC, per-row (zero 22 + finish 44.8 + rescale 375.2) = 442/row
    let rows = n_out as f64;
    let baseline_sxrom = 63.88 * rows * (nz_cols as f64) + 576.0 * rows + 4.0 * 11_039.0;
    let baseline_mmc5 = 44.99 * rows * (nz_cols as f64) + 442.0 * rows + 4.0 * 15_755.0;

    // Early-stop row-major cost:
    // - Executed nonzero MACs: inner MAC cost (63.88 SXROM / 44.99 MMC5) + ~18 cyc/col loop & zero check
    // - Row init + scale fetch + 24-bit zero: ~65 cyc SXROM / ~55 cyc MMC5 per visited row
    // - Bank switch on bank crossing: ~45 cyc SXROM (MMC1 5-write shift reg) / ~8 cyc MMC5
    // - Bound multiply (16x8 accumulate over remaining blocks): ~180 cyc SXROM / ~110 cyc MMC5 each
    // - Rescale call (measured `matvec_rescale_rows`): 521.1 cyc SXROM / 375.2 cyc MMC5 per call
    let visited = (stats.complete_rows + stats.pruned_rows) as f64;
    let early_stop_sxrom = (stats.nz_macs_eval as f64) * 63.88
        + (stats.macs_eval as f64) * 18.0
        + visited * 65.0
        + (stats.bank_switches as f64) * 45.0
        + (stats.bound_muls as f64) * 180.0
        + (stats.rescales as f64) * 521.1;
    let early_stop_mmc5 = (stats.nz_macs_eval as f64) * 44.99
        + (stats.macs_eval as f64) * 18.0
        + visited * 55.0
        + (stats.bank_switches as f64) * 8.0
        + (stats.bound_muls as f64) * 110.0
        + (stats.rescales as f64) * 375.2;

    CycleEstimate {
        baseline_sxrom,
        early_stop_sxrom,
        baseline_mmc5,
        early_stop_mmc5,
    }
}

/// Captured final-layer quantized activations `(xf_q, m_x, e_x)` and reference greedy winner.
struct CapturedPos {
    xf_q: Vec<i8>,
    m_x: u8,
    e_x: u8,
    ref_winner: usize,
    ref_logit: i16,
    nz_cols: usize,
    prev_winner: Option<usize>,
}

fn capture_final_activation(model: &mut IntTransformer, token: usize, pos: usize) -> (Vec<i8>, u8, u8, Vec<i16>) {
    let mut layers = Vec::with_capacity(5);
    let logits = model.forward(token, pos, Some(&mut layers));
    let x_final = layers.last().expect("5 transformer layers");
    let rms_final = model.rms_final;
    let (xf_q, m_x, e_x) = model.rmsnorm_quant(x_final, &rms_final);
    (xf_q, m_x, e_x, logits)
}

fn greedy_ref(logits: &[i16]) -> (usize, i16) {
    let mut best_i = 0usize;
    let mut best_v = logits[0];
    for (i, &v) in logits.iter().enumerate().skip(1) {
        if v > best_v {
            best_v = v;
            best_i = i;
        }
    }
    (best_i, best_v)
}

#[derive(Default)]
struct SplitSummary {
    positions: usize,
    mismatches: usize,
    complete_rows_sum: usize,
    macs_eval_sum: usize,
    bytes_read_sum: usize,
    bound_checks_sum: usize,
    rescales_sum: usize,
    base_sxrom_sum: f64,
    es_sxrom_sum: f64,
    base_mmc5_sum: f64,
    es_mmc5_sum: f64,
}

impl SplitSummary {
    fn eval(
        w: QView<'_>,
        bounds: &HeadBounds,
        positions: &[CapturedPos],
        use_prev_winner: bool,
        kind: BoundKind,
    ) -> Self {
        let mut s = Self {
            positions: positions.len(),
            ..Default::default()
        };
        for p in positions {
            let hint = if use_prev_winner { p.prev_winner } else { None };
            let st = greedy_early_stop(w, bounds, &p.xf_q, p.m_x, p.e_x, hint, kind);
            if st.winner != p.ref_winner || st.winner_logit != p.ref_logit {
                s.mismatches += 1;
            }
            let cyc = estimate_step_cycles(&st, p.nz_cols, w.n_out);
            s.complete_rows_sum += st.complete_rows;
            s.macs_eval_sum += st.macs_eval;
            s.bytes_read_sum += st.bytes_read;
            s.bound_checks_sum += st.bound_checks;
            s.rescales_sum += st.rescales;
            s.base_sxrom_sum += cyc.baseline_sxrom;
            s.es_sxrom_sum += cyc.early_stop_sxrom;
            s.base_mmc5_sum += cyc.baseline_mmc5;
            s.es_mmc5_sum += cyc.early_stop_mmc5;
        }
        s
    }

    fn to_json(&self, block_len: usize, num_blocks: usize, kind: BoundKind, prev_first: bool) -> Value {
        let n = self.positions.max(1) as f64;
        let mean_rows = self.complete_rows_sum as f64 / n;
        let row_frac = mean_rows / 512.0;
        let mac_frac = (self.macs_eval_sum as f64 / n) / 32_768.0;
        let mean_bytes = self.bytes_read_sum as f64 / n;
        let base_bytes = 32_768.0 + 1_024.0;
        let sx_head_saving_pct = (1.0 - self.es_sxrom_sum / self.base_sxrom_sum) * 100.0;
        let mm_head_saving_pct = (1.0 - self.es_mmc5_sum / self.base_mmc5_sum) * 100.0;
        let sx_token_saving_pct = sx_head_saving_pct * MEASURED_HEAD_FRACTION_SXROM;
        let mm_token_saving_pct = mm_head_saving_pct * MEASURED_HEAD_FRACTION_MMC5;
        let zero_overhead_sx_tok = (1.0 - mac_frac) * MEASURED_HEAD_FRACTION_SXROM * 100.0;
        let zero_overhead_mm_tok = (1.0 - mac_frac) * MEASURED_HEAD_FRACTION_MMC5 * 100.0;
        let temp_ram_bytes = num_blocks * 3 + 16; // act_l1 (u16), act_max (u8), acc/best/scratch
        let rom_table_bytes = 512 * num_blocks * kind.rom_bytes_per_block();
        let meets_gate = self.mismatches == 0
            && row_frac <= 0.10
            && sx_head_saving_pct > 0.0
            && mm_head_saving_pct > 0.0;
        json!({
            "block_len": block_len,
            "num_blocks": num_blocks,
            "bound": kind.label(),
            "prev_winner_first": prev_first,
            "positions": self.positions,
            "changed_winners": self.mismatches,
            "mean_complete_rows": (mean_rows * 100.0).round() / 100.0,
            "complete_row_pct": (row_frac * 10_000.0).round() / 100.0,
            "mac_fraction_pct": (mac_frac * 10_000.0).round() / 100.0,
            "zero_overhead_mac_ceiling_sxrom_token_pct": (zero_overhead_sx_tok * 100.0).round() / 100.0,
            "zero_overhead_mac_ceiling_mmc5_token_pct": (zero_overhead_mm_tok * 100.0).round() / 100.0,
            "mean_bytes_read": mean_bytes.round() as usize,
            "baseline_bytes_read": base_bytes as usize,
            "mean_bound_checks": (self.bound_checks_sum as f64 / n * 10.0).round() / 10.0,
            "mean_rescales": (self.rescales_sum as f64 / n * 10.0).round() / 10.0,
            "temp_ram_bytes": temp_ram_bytes,
            "rom_bound_table_bytes": rom_table_bytes,
            "est_sxrom_head_cycles_base": (self.base_sxrom_sum / n).round() as u64,
            "est_sxrom_head_cycles_early_stop": (self.es_sxrom_sum / n).round() as u64,
            "est_sxrom_head_saving_pct": (sx_head_saving_pct * 100.0).round() / 100.0,
            "est_sxrom_token_saving_pct": (sx_token_saving_pct * 100.0).round() / 100.0,
            "est_mmc5_head_cycles_base": (self.base_mmc5_sum / n).round() as u64,
            "est_mmc5_head_cycles_early_stop": (self.es_mmc5_sum / n).round() as u64,
            "est_mmc5_head_saving_pct": (mm_head_saving_pct * 100.0).round() / 100.0,
            "est_mmc5_token_saving_pct": (mm_token_saving_pct * 100.0).round() / 100.0,
            "meets_issue_158_gate": meets_gate,
        })
    }
}

pub fn run(root: &Path, tok_path: &Path, tables_dir: &Path, json_out: bool) -> Result<(), String> {
    let tok = Tokenizer::load(tok_path)?;
    let mut model = IntTransformer::load(tables_dir)?;

    // 1. Stock five prompts (240 positions: 48 greedy steps per prompt, matching T3).
    let mut stock_positions = Vec::new();
    for &(_, text) in &RECEIPT_PROMPTS {
        model.reset_cache();
        let mut seq = tok.encode(text, true, false);
        let mut prev_winner = None;
        for pos in 0..48 {
            let tid = seq[pos];
            let (xf_q, m_x, e_x, logits) = capture_final_activation(&mut model, tid, pos);
            let (ref_winner, ref_logit) = greedy_ref(&logits);
            let nz_cols = xf_q.iter().filter(|&&v| v != 0).count();
            stock_positions.push(CapturedPos {
                xf_q,
                m_x,
                e_x,
                ref_winner,
                ref_logit,
                nz_cols,
                prev_winner,
            });
            prev_winner = Some(ref_winner);
            if pos + 1 >= seq.len() {
                seq.push(ref_winner);
            }
        }
    }

    // 2. Held-out text (`test/corpus/short-passages.txt`, teacher-forced).
    let corpus_path = root.join("test/corpus/short-passages.txt");
    let corpus = fs::read_to_string(&corpus_path)
        .map_err(|e| format!("read {}: {e}", corpus_path.display()))?;
    let mut heldout_positions = Vec::new();
    for line in corpus.lines().filter(|l| !l.trim().is_empty()) {
        model.reset_cache();
        let ids = tok.encode(line, true, false);
        let mut prev_winner = None;
        for (pos, &tid) in ids.iter().enumerate().take(ids.len().saturating_sub(1)) {
            let (xf_q, m_x, e_x, logits) = capture_final_activation(&mut model, tid, pos);
            let (ref_winner, ref_logit) = greedy_ref(&logits);
            let nz_cols = xf_q.iter().filter(|&&v| v != 0).count();
            heldout_positions.push(CapturedPos {
                xf_q,
                m_x,
                e_x,
                ref_winner,
                ref_logit,
                nz_cols,
                prev_winner,
            });
            prev_winner = Some(ref_winner);
        }
    }

    let w = model.emb.view();
    let configs = [
        (16usize, BoundKind::BlockMaxW, true),
        (8usize, BoundKind::BlockMaxW, true),
        (8usize, BoundKind::BlockMaxW, false),
        (8usize, BoundKind::TighterDual, true),
    ];

    let mut stock_rows = Vec::new();
    let mut heldout_rows = Vec::new();
    let mut any_passes_gate = false;
    for (block_len, kind, prev_first) in configs {
        let bounds = HeadBounds::build(w, block_len)?;
        let st = SplitSummary::eval(w, &bounds, &stock_positions, prev_first, kind);
        let ho = SplitSummary::eval(w, &bounds, &heldout_positions, prev_first, kind);
        if st.mismatches != 0 || ho.mismatches != 0 {
            return Err(format!(
                "exact early-stop violated winner parity: stock={} heldout={}",
                st.mismatches, ho.mismatches
            ));
        }
        let sj = st.to_json(block_len, bounds.num_blocks, kind, prev_first);
        let hj = ho.to_json(block_len, bounds.num_blocks, kind, prev_first);
        if sj["meets_issue_158_gate"] == true && hj["meets_issue_158_gate"] == true {
            any_passes_gate = true;
        }
        stock_rows.push(sj);
        heldout_rows.push(hj);
    }

    let report = json!({
        "issue": 158,
        "scope": "host_only_greedy_argmax_study",
        "measured_lm_head_share_70tok": {
            "sxrom_pct": MEASURED_HEAD_FRACTION_SXROM * 100.0,
            "mmc5_pct": MEASURED_HEAD_FRACTION_MMC5 * 100.0,
            "source": "docs/eval-receipts.json cycle_profile_70tok_pct"
        },
        "stock_five_prompts": {
            "positions": stock_positions.len(),
            "configs": stock_rows,
        },
        "held_out_passages": {
            "path": "test/corpus/short-passages.txt",
            "positions": heldout_positions.len(),
            "configs": heldout_rows,
        },
        "verdict": if any_passes_gate { "advance_to_6502_prototype" } else { "drop_do_not_port_to_6502" }
    });

    if json_out {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
        );
    } else {
        println!(
            "Exact vocabulary early-stop bench (#158, greedy argmax only, host reference):"
        );
        println!(
            "  Measured LM-head share (70-tok): SXROM {:.2}%, MMC5 {:.2}% (upper ceiling on whole-token saving)",
            MEASURED_HEAD_FRACTION_SXROM * 100.0,
            MEASURED_HEAD_FRACTION_MMC5 * 100.0
        );
        for (label, key) in [
            ("Stock 5 prompts", "stock_five_prompts"),
            ("Held-out passages", "held_out_passages"),
        ] {
            println!("  {label} ({} positions):", report[key]["positions"]);
            for row in report[key]["configs"].as_array().unwrap() {
                println!(
                    "    blk={:>2} {:<14} prev={:<5} | rows={:>6.1}/512 ({:>5.1}%) | MACs={:>5.1}% | bytes={:>5} | SXROM head {:>+6.2}% (tok {:>+5.2}%) | MMC5 head {:>+6.2}% (tok {:>+5.2}%) | diff={}",
                    row["block_len"],
                    row["bound"].as_str().unwrap(),
                    row["prev_winner_first"],
                    row["mean_complete_rows"].as_f64().unwrap(),
                    row["complete_row_pct"].as_f64().unwrap(),
                    row["mac_fraction_pct"].as_f64().unwrap(),
                    row["mean_bytes_read"],
                    row["est_sxrom_head_saving_pct"].as_f64().unwrap(),
                    row["est_sxrom_token_saving_pct"].as_f64().unwrap(),
                    row["est_mmc5_head_saving_pct"].as_f64().unwrap(),
                    row["est_mmc5_token_saving_pct"].as_f64().unwrap(),
                    row["changed_winners"],
                );
            }
        }
        println!("  Verdict: {}", report["verdict"].as_str().unwrap());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full_greedy(w: QView<'_>, x_q: &[i8], m_x: u8, e_x: u8) -> (usize, i16) {
        let mut best_i = 0usize;
        let mut best_v = i16::MIN;
        for row in 0..w.n_out {
            let mut acc = 0i64;
            for (j, &xq) in x_q.iter().enumerate().take(w.n_in) {
                acc += i64::from(xq) * (i64::from(w.w_col[j * w.n_out + row]) - 128);
            }
            let v = rescale_row_q9(acc, m_x, e_x, w.sm[row], w.se[row]);
            if row == 0 || v > best_v {
                best_v = v;
                best_i = row;
            }
        }
        (best_i, best_v)
    }

    fn make_view<'a>(
        w_col: &'a [u8],
        sm: &'a [u8],
        se: &'a [u8],
        n_in: usize,
        n_out: usize,
    ) -> QView<'a> {
        QView { w_col, sm, se, n_in, n_out }
    }

    #[test]
    fn equal_score_ties_preserve_lowest_token_id_even_with_higher_prev_winner() {
        // 8 rows, 16 cols. Rows 2 and 5 produce the exact same winning score;
        // prev_winner = Some(5) must still let row 2 win the tie!
        let (n_in, n_out) = (16, 8);
        let mut w_col = vec![128u8; n_in * n_out];
        for j in 0..n_in {
            w_col[j * n_out + 2] = 128 + 40;
            w_col[j * n_out + 5] = 128 + 40;
            w_col[j * n_out + 7] = 128 - 50;
        }
        let sm = vec![200u8; n_out];
        let se = vec![12u8; n_out];
        let w = make_view(&w_col, &sm, &se, n_in, n_out);
        let x_q = vec![64i8; n_in];
        let bounds = HeadBounds::build(w, 4).unwrap();
        let (ref_id, ref_v) = full_greedy(w, &x_q, 180, 14);
        assert_eq!(ref_id, 2);

        for kind in [BoundKind::BlockMaxW, BoundKind::TighterDual] {
            let st = greedy_early_stop(w, &bounds, &x_q, 180, 14, Some(5), kind);
            assert_eq!((st.winner, st.winner_logit), (ref_id, ref_v));
            assert!(st.pruned_rows >= 1, "losing row 7 should prune");
        }
    }

    #[test]
    fn negative_extreme_and_near_tie_fixtures_never_prune_true_winner() {
        let (n_in, n_out) = (16, 6);
        let mut w_col = vec![128u8; n_in * n_out];
        // All rows strongly negative; row 4 is slightly less negative than row 1 (near-tie).
        for j in 0..n_in {
            for r in 0..n_out {
                w_col[j * n_out + r] = 128 - 120;
            }
            w_col[j * n_out + 1] = 128 - 100;
            w_col[j * n_out + 4] = if j < 12 { 128 - 102 } else { 128 - 93 };
        }
        let sm = vec![255u8; n_out];
        let se = vec![10u8; n_out];
        let w = make_view(&w_col, &sm, &se, n_in, n_out);
        let x_q = vec![127i8; n_in];
        let bounds = HeadBounds::build(w, 4).unwrap();
        let (ref_id, ref_v) = full_greedy(w, &x_q, 255, 11);
        assert!(ref_v < 0);
        for prev in [None, Some(1), Some(4), Some(0)] {
            for kind in [BoundKind::BlockMaxW, BoundKind::TighterDual] {
                let st = greedy_early_stop(w, &bounds, &x_q, 255, 11, prev, kind);
                assert_eq!((st.winner, st.winner_logit), (ref_id, ref_v));
            }
        }
    }

    #[test]
    fn zero_scales_and_clamping_extremes_match_reference() {
        let (n_in, n_out) = (16, 4);
        let w_col = vec![255u8; n_in * n_out]; // +127 everywhere
        let sm = vec![0u8, 255, 255, 0];
        let se = vec![8u8, 8, 8, 8];
        let w = make_view(&w_col, &sm, &se, n_in, n_out);
        let x_q = vec![-127i8; n_in];
        let bounds = HeadBounds::build(w, 4).unwrap();

        // Zero m_x -> token 0 wins with logit 0.
        let z = greedy_early_stop(w, &bounds, &x_q, 0, 12, Some(2), BoundKind::BlockMaxW);
        assert_eq!((z.winner, z.winner_logit), (0, 0));

        // Rows 0 and 3 have sm=0 (logit 0), while rows 1 and 2 clamp to -32768 -> row 0 wins!
        let (ref_id, ref_v) = full_greedy(w, &x_q, 255, 9);
        assert_eq!((ref_id, ref_v), (0, 0));
        let st = greedy_early_stop(w, &bounds, &x_q, 255, 9, Some(1), BoundKind::BlockMaxW);
        assert_eq!((st.winner, st.winner_logit), (0, 0));
    }

    #[test]
    fn seeded_random_matrices_match_full_reference_exactly() {
        let (n_in, n_out) = (64, 64);
        let mut seed = 0x1234_5678u32;
        let mut next = || -> u32 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed
        };
        let w_col: Vec<u8> = (0..n_in * n_out).map(|_| (next() >> 24) as u8).collect();
        let sm: Vec<u8> = (0..n_out).map(|_| 128 + ((next() >> 25) as u8)).collect();
        let se: Vec<u8> = (0..n_out).map(|_| 11 + ((next() >> 30) as u8)).collect();
        let w = make_view(&w_col, &sm, &se, n_in, n_out);
        for block_len in [8, 16] {
            let bounds = HeadBounds::build(w, block_len).unwrap();
            for step in 0..16 {
                let x_q: Vec<i8> = (0..n_in).map(|_| (((next() >> 24) as i16) - 128).clamp(-127, 127) as i8).collect();
                let m_x = 128 + ((next() >> 25) as u8);
                let e_x = 12 + ((next() >> 30) as u8);
                let (ref_id, ref_v) = full_greedy(w, &x_q, m_x, e_x);
                for kind in [BoundKind::BlockMaxW, BoundKind::TighterDual] {
                    let st = greedy_early_stop(w, &bounds, &x_q, m_x, e_x, Some(step % n_out), kind);
                    assert_eq!((st.winner, st.winner_logit), (ref_id, ref_v));
                }
            }
        }
    }
}
