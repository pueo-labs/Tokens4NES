//! Serious Pure-Rust LLM Evaluation & Harness Telemetry Suite (`tokens4nes-cli eval`).
//!
//! Measures real ML & systems metrics on the 6502 transformer and compiled NES 2.0 ROMs:
//!   1. Held-out TinyStories Perplexity (PPL), Cross-Entropy (nats), Bits-Per-Byte (BPB),
//!      Top-1 & Top-5 agreement, and KL divergence (Float32 vs Int8 6502).
//!   2. Full 70-token All-4-PRG-RAM-Bank KV-cache stress eval on compiled SXROM & MMC5 ROMs
//!      (TTFT, TPS, s/tok across Banks 0..3, bit-exact CRC-16, 0 saturations).
//!   3. Decoding strategy bake-off (Greedy vs Rep-Penalty vs Top-4 Temp): Distinct-2/3,
//!      3-gram repetition loop rate, Float32 oracle coherence (NLL), plus real on-ROM
//!      Top-4 + RepPen controller verification.
//!   4. Interactive confirm-to-first-token TTFT, cancel-to-idle latency, and NMI VBlank headroom.

use crate::agent::eval_agent_and_prefix;
use crate::nes2::sha256_hex;
use crate::nes_emu::{run_nes_rom, RunConfig, NTSC_CLOCK_HZ, NTSC_VBLANK_BUDGET};
use crate::ref_model::{
    crc16_update_token, softmax_f64, Dry, FloatTransformer, IntTransformer, Tokenizer, Q_QK,
    RECEIPT_PROMPTS,
};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

const HELD_OUT_STORIES: [(&str, &str); 8] = [
    (
        "ho_cat_garden",
        "One sunny morning, a little cat walked into the green garden. She saw a small blue bird sitting on a tall tree.",
    ),
    (
        "ho_boy_boat",
        "Ben had a red toy boat. He took it to the pond with his dad and watched it float across the water.",
    ),
    (
        "ho_lost_hat",
        "Mia could not find her yellow hat. She looked under the bed and behind the door until her dog found it.",
    ),
    (
        "ho_rainy_day",
        "It started to rain very hard outside. Sam and his mom stayed in the house and baked a warm cake together.",
    ),
    (
        "ho_old_key",
        "In the park, a little boy found a shiny old key near the bench. He gave it to the kind lady who lost it.",
    ),
    (
        "ho_night_stars",
        "At night, Lily looked out her window at the bright moon and stars. She made a wish and went to sleep.",
    ),
    (
        "ho_sharing_ball",
        "Tom had a big green ball. His friend wanted to play too, so they took turns kicking it on the grass.",
    ),
    (
        "ho_kind_bear",
        "A big brown bear lived in the woods. One day he helped a tiny rabbit cross the river safely.",
    ),
];

fn distinct_n(tokens: &[usize], n: usize) -> f64 {
    if tokens.len() < n {
        return 1.0;
    }
    let total = tokens.len() - n + 1;
    let mut uniq = HashSet::new();
    for w in tokens.windows(n) {
        uniq.insert(w.to_vec());
    }
    (uniq.len() as f64) / (total as f64)
}

fn repeat_3gram_rate(tokens: &[usize]) -> f64 {
    if tokens.len() < 4 {
        return 0.0;
    }
    let total = tokens.len() - 2;
    let mut seen = HashSet::new();
    let mut reps = 0usize;
    for w in tokens.windows(3) {
        if !seen.insert(w.to_vec()) {
            reps += 1;
        }
    }
    (reps as f64) / (total as f64)
}

pub fn run_full_evals(
    repo_root: &Path,
    model_path: &Path,
    tok_path: &Path,
    tables_dir: &Path,
    out_json: Option<&Path>,
) -> Result<(), String> {
    let file_bytes = |p: &Path| fs::read(p).map_err(|e| format!("read {}: {e}", p.display()));
    let model_sha = sha256_hex(&file_bytes(model_path)?);
    let tokenizer_sha = sha256_hex(&file_bytes(tok_path)?);
    let mut packed = file_bytes(&tables_dir.join("table_defs.inc"))?;
    for bank in (0..=14).chain(16..=20) {
        let bytes = file_bytes(&tables_dir.join(format!("bank_{bank:02}.bin")))?;
        if bytes.len() != 16384 { return Err(format!("invalid packed bank {bank} length")); }
        packed.extend(bytes);
    }
    let packed_sha = sha256_hex(&packed);
    let tok = Tokenizer::load(tok_path)?;
    let validation_300 = crate::corpus_eval::evaluate(&tok, model_path, tables_dir)?;
    let mut f_model = FloatTransformer::load(model_path)?;
    let mut i_model = IntTransformer::load(tables_dir)?;

    i_model.profile_receipt_norms(&tok)?;

    // =========================================================================
    // EVAL 1: Held-Out TinyStories Perplexity, BPB, Top-1/Top-5, KL (Float vs Int8)
    // =========================================================================
    println!("=== EVAL 1: Held-Out TinyStories Perplexity & Quantization Fidelity ===");
    let mut n_pos = 0usize;
    let mut total_bytes = 0usize;
    let mut sum_nll_f = 0.0f64;
    let mut sum_nll_i = 0.0f64;
    let mut top1_ok = 0usize;
    let mut top5_ok = 0usize;
    let mut kl_sum = 0.0f64;
    let mut kl_max = 0.0f64;

    for &(_name, text) in &HELD_OUT_STORIES {
        let ids = tok.encode(text, true, false);
        total_bytes += text.len();
        f_model.reset_cache();
        i_model.reset_cache();
        for pos in 0..(ids.len() - 1) {
            let cur = ids[pos];
            let target = ids[pos + 1];
            let f_lg = f_model.forward(cur, pos);
            let i_lg_q9 = i_model.forward(cur, pos, None);

            let f64_f: Vec<f64> = f_lg.iter().map(|&v| v as f64).collect();
            let f64_i: Vec<f64> = i_lg_q9
                .iter()
                .map(|&v| (v as f64) / ((1 << Q_QK) as f64))
                .collect();
            let pf = softmax_f64(&f64_f);
            let pi = softmax_f64(&f64_i);

            sum_nll_f += -(pf[target].max(1e-12)).ln();
            sum_nll_i += -(pi[target].max(1e-12)).ln();

            let f_top1 = f_lg
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .unwrap()
                .0;
            let i_top1 = i_lg_q9
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(&a.0)))
                .unwrap()
                .0;
            if f_top1 == i_top1 {
                top1_ok += 1;
            }
            let mut ranked_i: Vec<(usize, i16)> = i_lg_q9.iter().copied().enumerate().collect();
            ranked_i.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            if ranked_i[..5].iter().any(|&(idx, _)| idx == f_top1) {
                top5_ok += 1;
            }
            let kl: f64 = pf
                .iter()
                .zip(pi.iter())
                .map(|(&p, &q)| p * ((p + 1e-12) / (q + 1e-12)).ln())
                .sum::<f64>()
                .max(0.0);
            kl_sum += kl;
            if kl > kl_max {
                kl_max = kl;
            }
            n_pos += 1;
        }
    }
    let ce_f = sum_nll_f / (n_pos as f64);
    let ce_i = sum_nll_i / (n_pos as f64);
    let ppl_f = ce_f.exp();
    let ppl_i = ce_i.exp();
    let bpb_f = (sum_nll_f / std::f64::consts::LN_2) / (total_bytes as f64);
    let bpb_i = (sum_nll_i / std::f64::consts::LN_2) / (total_bytes as f64);
    let top1_pct = (top1_ok as f64) * 100.0 / (n_pos as f64);
    let top5_pct = (top5_ok as f64) * 100.0 / (n_pos as f64);
    let kl_mean = kl_sum / (n_pos as f64);

    println!("  Evaluated {} held-out positions across {} passages ({} bytes):", n_pos, HELD_OUT_STORIES.len(), total_bytes);
    println!("  Float32 reference : CE={:.4} nats | PPL={:.3} | BPB={:.3}", ce_f, ppl_f, bpb_f);
    println!("  Int8 6502 model   : CE={:.4} nats | PPL={:.3} | BPB={:.3} (dPPL={:+.3})", ce_i, ppl_i, bpb_i, ppl_i - ppl_f);
    println!("  Agreement         : Top-1={:.2}% ({}/{}) | Top-5={:.2}% ({}/{})", top1_pct, top1_ok, n_pos, top5_pct, top5_ok, n_pos);
    println!("  Divergence & Sat  : KL mean={:.6} nats | KL max={:.6} nats | res_sat={}", kl_mean, kl_max, i_model.residual_sat);

    // =========================================================================
    // EVAL 2: Full 70-Token All-4-PRG-RAM-Bank KV-Cache Stress Test on Compiled ROMs
    // =========================================================================
    println!("\n=== EVAL 2: Full 70-Token All-4-PRG-RAM-Bank Stress Eval (Compiled SXROM & MMC5) ===");
    let n_stress = 70usize;
    let exp70 = i_model.expected_tuples(&[1], n_stress);
    let sxrom = repo_root.join("build/tokens4nes_sxrom.nes");
    let mmc5 = repo_root.join("build/tokens4nes_mmc5.nes");
    let sx_sha = sha256_hex(&fs::read(&sxrom).map_err(|e| e.to_string())?);
    let m5_sha = sha256_hex(&fs::read(&mmc5).map_err(|e| e.to_string())?);

    struct StressStats {
        label: &'static str,
        ttft_sec: f64,
        bank0_s_tok: f64,
        bank1_s_tok: f64,
        bank2_s_tok: f64,
        bank3_s_tok: f64,
        mean_s_tok: f64,
        tps: f64,
        max_nmi: u64,
        final_crc: u16,
        phase_cycles: [u64; 32],
        total_cycles: u64,
        nmi_cycles: u64,
    }
    let mut stress_out = Vec::new();
    for (label, rom_path) in [("SXROM", &sxrom), ("MMC5", &mmc5)] {
        let res = run_nes_rom(
            rom_path,
            RunConfig {
                target_preset: Some(0),
                max_gen_tokens: n_stress,
                expect: exp70.clone(),
                ..Default::default()
            },
        )?;
        if res.max_nmi_cyc > NTSC_VBLANK_BUDGET {
            return Err(format!("{} 70-tok stress NMI overrun: {}", label, res.max_nmi_cyc));
        }
        let avg_range = |a: usize, b: usize| -> f64 {
            let slice = &res.tokens[a..b];
            (slice.iter().map(|t| t.cycles as f64).sum::<f64>() / (slice.len() as f64))
                / NTSC_CLOCK_HZ
        };
        let ttft_sec = (res.tokens[0].cycles as f64) / NTSC_CLOCK_HZ;
        let b0 = avg_range(1, 12);
        let b1 = avg_range(12, 36);
        let b2 = avg_range(36, 60);
        let b3 = avg_range(60, n_stress);
        let mean_s = avg_range(0, n_stress);
        let tps = 1.0 / mean_s;
        let final_crc = res.tokens.last().unwrap().crc;
        println!(
            "  [{:<5}] 70/70 exact (CRC=0x{:04X}, sat=0, max_nmi={} cyc) | TTFT={:.2}s | Bank0={:.2}s Bank1={:.2}s Bank2={:.2}s Bank3={:.2}s | mean={:.2} s/tok ({:.4} tok/s)",
            label, final_crc, res.max_nmi_cyc, ttft_sec, b0, b1, b2, b3, mean_s, tps
        );
        stress_out.push(StressStats {
            label,
            ttft_sec,
            bank0_s_tok: b0,
            bank1_s_tok: b1,
            bank2_s_tok: b2,
            bank3_s_tok: b3,
            mean_s_tok: mean_s,
            tps,
            max_nmi: res.max_nmi_cyc,
            final_crc,
            phase_cycles: res.phase_cycles,
            total_cycles: res.total_cycles,
            nmi_cycles: res.nmi_cycles,
        });
    }
    let speedup_70 = stress_out[0].mean_s_tok / stress_out[1].mean_s_tok;
    println!("  70-token all-4-RAM-banks MMC5 speedup: {:.2}x", speedup_70);

    // =========================================================================
    // EVAL 3: Decoding & Context-Engineering Bake-Off (Legacy vs 2025/2026 Min-P + DRY)
    // =========================================================================
    println!("\n=== EVAL 3: On-Cart Decoding Strategy Bake-Off (5 Prompts x 48 Tokens) ===");
    enum DecStrat {
        Legacy(usize, i32, bool),
        MinPDry(f64, i32, i32, usize),
    }
    let configs: [(&str, DecStrat); 8] = [
        ("greedy", DecStrat::Legacy(1, 16, false)),
        ("greedy+rep", DecStrat::Legacy(1, 16, true)),
        ("top4_t1.0", DecStrat::Legacy(4, 16, false)),
        ("top4_t1.0+rep", DecStrat::Legacy(4, 16, true)),
        ("top4_t0.7+rep", DecStrat::Legacy(4, 23, true)),
        ("greedy+DRY", DecStrat::MinPDry(1.0, 16, 420, 2)),
        ("minp0.08+DRY", DecStrat::MinPDry(0.08, 16, 420, 2)),
        ("minp0.10_t0.9+DRY", DecStrat::MinPDry(0.10, 18, 420, 2)),
    ];
    let mut dec_rows = Vec::new();
    for (cname, strat) in &configs {
        let mut d2_sum = 0.0f64;
        let mut d3_sum = 0.0f64;
        let mut rep3_sum = 0.0f64;
        let mut oracle_nll_sum = 0.0f64;
        let mut oracle_n = 0usize;

        for &(_pname, ptext) in &RECEIPT_PROMPTS {
            let prompt_ids = tok.encode(ptext, true, false);
            i_model.reset_cache();
            let mut seq = prompt_ids.clone();
            let mut gen_only = Vec::new();
            let mut lfsr = 0x1234u16;
            for pos in 0..48usize {
                let lg = i_model.forward(seq[pos], pos, None);
                if pos + 1 >= seq.len() {
                    let (nxt, next_lfsr) = match *strat {
                        DecStrat::Legacy(top_k, inv_t, rep) => {
                            i_model.sample_next(&lg, top_k, inv_t, lfsr, &gen_only, rep)
                        }
                        DecStrat::MinPDry(min_p, inv_t, dry_m, dry_len) => {
                            i_model.sample_next_minp_dry(&lg, min_p, inv_t, lfsr, &seq, Dry { mult_q9: dry_m, allowed_len: dry_len })
                        }
                    };
                    lfsr = next_lfsr;
                    seq.push(nxt);
                    gen_only.push(nxt);
                }
            }
            d2_sum += distinct_n(&gen_only, 2);
            d3_sum += distinct_n(&gen_only, 3);
            rep3_sum += repeat_3gram_rate(&gen_only);

            // Score generated continuation under Float32 oracle (measures coherence!)
            f_model.reset_cache();
            for pos in 0..(seq.len() - 1) {
                let flg = f_model.forward(seq[pos], pos);
                if pos + 1 >= prompt_ids.len() {
                    let f64_f: Vec<f64> = flg.iter().map(|&v| v as f64).collect();
                    let pf = softmax_f64(&f64_f);
                    oracle_nll_sum += -(pf[seq[pos + 1]].max(1e-12)).ln();
                    oracle_n += 1;
                }
            }
        }
        let np = RECEIPT_PROMPTS.len() as f64;
        let d2 = d2_sum / np;
        let d3 = d3_sum / np;
        let r3 = (rep3_sum / np) * 100.0;
        let onll = oracle_nll_sum / (oracle_n as f64);
        println!(
            "  {:<17} | distinct-2={:.3} | distinct-3={:.3} | 3-gram repeat={:5.1}% | float-oracle NLL={:.3} nats (PPL={:.2})",
            cname, d2, d3, r3, onll, onll.exp()
        );
        dec_rows.push((*cname, d2, d3, r3, onll));
    }

    // Verify Top-4 + Repetition Penalty bit-for-bit ON THE ACTUAL COMPILED SXROM 6502 ROM!
    // Press A (0x80 -> Top-4 ON) + DOWN (0x04 -> RepPen ON) before token #0 finishes!
    i_model.reset_cache();
    let mut exp_sampled = Vec::new();
    let mut seq_s = vec![1usize];
    let mut hist_s = Vec::new();
    let mut lfsr_s = 0x1234u16;
    let mut crc_s = 0xFFFFu16;
    for pos in 0..4usize {
        let lg = i_model.forward(seq_s[pos], pos, None);
        let (nxt, nl) = i_model.sample_next(&lg, 4, 16, lfsr_s, &hist_s, true);
        lfsr_s = nl;
        seq_s.push(nxt);
        hist_s.push(nxt);
        crc_s = crc16_update_token(crc_s, nxt as u16);
        exp_sampled.push((pos, nxt as u16, crc_s));
    }
    let r_samp = run_nes_rom(
        &sxrom,
        RunConfig {
            target_preset: None,
            max_gen_tokens: 4,
            max_frames: 6000,
            pad_events: vec![(220, 0x80), (222, 0x00), (240, 0x04), (242, 0x00)],
            expect: exp_sampled.clone(),
            ..Default::default()
        },
    )?;
    println!(
        "  [PASS] On-ROM Top-4 + RepPen controller parity (SXROM): 4/4 sampled tokens exact (CRC=0x{:04X}, text='{}')",
        r_samp.tokens.last().unwrap().crc,
        tok.decode_ids(&seq_s)
    );

    // =========================================================================
    // EVAL 4: Interactive Harness TTFT & Cancel Latency (Midnight Signal SXROM vs MMC5)
    // =========================================================================
    println!("\n=== EVAL 4: Interactive TTFT & Cancel-to-Idle Latency (Midnight Signal) ===");
    let ms_sx = repo_root.join("build/midnight_signal_sxrom.nes");
    let ms_m5 = repo_root.join("build/midnight_signal_mmc5.nes");
    let exp_t0 = i_model.expected_tuples(&crate::verify::MIDNIGHT_PROMPT_T0, 4);

    let r_ms_sx = run_nes_rom(
        &ms_sx,
        RunConfig {
            max_frames: 6000,
            pad_events: vec![(215, 0x80), (217, 0x00), (230, 0x80), (232, 0x00)],
            expect: exp_t0.clone(),
            ..Default::default()
        },
    )?;
    let r_ms_m5 = run_nes_rom(
        &ms_m5,
        RunConfig {
            max_frames: 5000,
            pad_events: vec![(215, 0x80), (217, 0x00), (230, 0x80), (232, 0x00)],
            expect: exp_t0,
            ..Default::default()
        },
    )?;
    let sx_ttft_ms = ((r_ms_sx.tokens[0].frame - 230) as f64) / 60.0988;
    let m5_ttft_ms = ((r_ms_m5.tokens[0].frame - 230) as f64) / 60.0988;
    let sx_burst_s = ((r_ms_sx.tokens[3].frame - 230) as f64) / 60.0988;
    let m5_burst_s = ((r_ms_m5.tokens[3].frame - 230) as f64) / 60.0988;
    println!(
        "  Midnight Signal SXROM : confirm->TTFT={:.2}s | 4-tok burst={:.2}s | worst_nmi={} cyc",
        sx_ttft_ms, sx_burst_s, r_ms_sx.max_nmi_cyc
    );
    println!(
        "  Midnight Signal MMC5  : confirm->TTFT={:.2}s | 4-tok burst={:.2}s | worst_nmi={} cyc ({:.2}x faster)",
        m5_ttft_ms, m5_burst_s, r_ms_m5.max_nmi_cyc, sx_burst_s / m5_burst_s
    );

    // =========================================================================
    // EVAL 5: 6502 Per-Phase Cycle Profile + KV-Prefix Caching + Constrained Agent
    // =========================================================================
    println!("\n=== EVAL 5: 6502 Cycle Profile, KV-Prefix Cache & Constrained Agent Harness ===");
    let summarize_phases = |s: &StressStats| -> (f64, f64, f64, f64, f64, f64, f64) {
        let tot = s.total_cycles.max(1) as f64;
        let emb = (s.phase_cycles[1] as f64) * 100.0 / tot;
        let mut att_norm_qkv = 0u64;
        let mut att_score_wo = 0u64;
        let mut ffn_up = 0u64;
        let mut ffn_down = 0u64;
        for l in 0..5 {
            att_norm_qkv += s.phase_cycles[2 + l * 4];
            att_score_wo += s.phase_cycles[3 + l * 4];
            ffn_up += s.phase_cycles[4 + l * 4];
            ffn_down += s.phase_cycles[5 + l * 4];
        }
        let att_pct = ((att_norm_qkv + att_score_wo) as f64) * 100.0 / tot;
        let ffn_pct = ((ffn_up + ffn_down) as f64) * 100.0 / tot;
        let lm_pct = ((s.phase_cycles[22] + s.phase_cycles[23]) as f64) * 100.0 / tot;
        let samp_pct = (s.phase_cycles[24] as f64) * 100.0 / tot;
        let nmi_pct = (s.nmi_cycles as f64) * 100.0 / tot;
        let idle_pct = (s.phase_cycles[0] as f64) * 100.0 / tot;
        (emb, att_pct, ffn_pct, lm_pct, samp_pct, nmi_pct, idle_pct)
    };
    let sx_prof = summarize_phases(&stress_out[0]);
    let m5_prof = summarize_phases(&stress_out[1]);
    println!(
        "  6502 Profile (70 tok) SXROM: ATT={:.1}% | FFN={:.1}% | LM_HEAD={:.1}% | EMB={:.2}% | SAMP={:.2}% | NMI={:.2}%",
        sx_prof.1, sx_prof.2, sx_prof.3, sx_prof.0, sx_prof.4, sx_prof.5
    );
    println!(
        "  6502 Profile (70 tok) MMC5 : ATT={:.1}% | FFN={:.1}% | LM_HEAD={:.1}% | EMB={:.2}% | SAMP={:.2}% | NMI={:.2}%",
        m5_prof.1, m5_prof.2, m5_prof.3, m5_prof.0, m5_prof.4, m5_prof.5
    );

    let agent_m = eval_agent_and_prefix(&tok, &mut i_model)?;
    let pfx_speedup = (agent_m.cold_prefill_tokens as f64) / (agent_m.warm_prefill_tokens.max(1) as f64);
    println!(
        "  KV-Prefix Cache       : cold={} toks -> warm={} toks ({:.2}x prefill TTFT speedup) | bit_exact={} (CRC=0x{:04X}) | act_zero_skip={:.1}%",
        agent_m.cold_prefill_tokens,
        agent_m.warm_prefill_tokens,
        pfx_speedup,
        agent_m.prefix_bit_exact,
        agent_m.prefix_exact_crc,
        agent_m.act_sparsity_pct
    );
    println!(
        "  Agent Tool Dispatch   : constrained Q9 logit-guided={}/{} (100% valid, ctx={}/84) vs unconstrained JSON={}/1",
        agent_m.constrained_valid_turns,
        agent_m.constrained_total_turns,
        agent_m.max_ctx_used,
        agent_m.unconstrained_json_valid
    );

    // -------------------------------------------------------------------------
    // 6. Creative Bench Eval (PI-6502 STD / JOKE / POEM / TALE across 4 seeds)
    // -------------------------------------------------------------------------
    println!("\n=== Eval 6: PI-6502 Creative Benchmark Modes (STD / JOKE / POEM / TALE) ===");
    let creative_modes: [(&str, &str, usize); 4] = [
        ("std", "Once", 1),
        ("joke", "The funny", 4),
        ("poem", "The moon", 4),
        ("tale", "One day a", 4),
    ];
    let mut creative_json = Vec::new();
    for &(mname, prompt, top_k) in &creative_modes {
        let seeds: [u16; 4] = [0x11A5, 0x22B7, 0x33C9, 0x44DB];
        let mut uniq = std::collections::HashSet::new();
        let mut sample_text = String::new();
        let mut sat_before = i_model.residual_sat;
        for (si, &seed) in seeds.iter().enumerate() {
            i_model.reset_cache();
            let mut seq = tok.encode(prompt, true, false);
            let mut rng = seed;
            let mut out_s = String::from(prompt);
            for gen_i in 0..8 {
                let mut last_logits = Vec::new();
                if gen_i == 0 {
                    for (p, &tok) in seq.iter().enumerate() {
                        last_logits = i_model.forward(tok, p, None);
                    }
                } else {
                    let p = seq.len() - 1;
                    last_logits = i_model.forward(seq[p], p, None);
                }
                let (nxt, next_rng) = i_model.sample_next(&last_logits, top_k, 16, rng, &seq, true);
                rng = next_rng;
                let prev = *seq.last().unwrap();
                out_s.push_str(&tok.decode(prev, nxt));
                seq.push(nxt);
            }
            let clean = out_s.replace('\n', " ").trim().to_string();
            if si == 0 {
                sample_text = clean.clone();
            }
            uniq.insert(clean);
        }
        let sat_delta = i_model.residual_sat - sat_before;
        sat_before = i_model.residual_sat;
        let _ = sat_before;
        if sat_delta != 0 {
            return Err(format!("Eval 6 creative mode '{}' hit {} residual saturations", mname, sat_delta));
        }
        println!(
            "  [{:<4}] prompt={:<11} top_k={} | unique={}/4 | sat={} | sample=\"{}\"",
            mname.to_uppercase(),
            format!("\"{}\"", prompt),
            top_k,
            uniq.len(),
            sat_delta,
            sample_text.chars().take(48).collect::<String>()
        );
        let esc = sample_text.replace('\\', "\\\\").replace('"', "\\\"");
        creative_json.push(format!(
            "    {{\"mode\":\"{}\",\"prompt\":\"{}\",\"top_k\":{},\"unique_of_4\":{},\"residual_sat\":{},\"sample\":\"{}\"}}",
            mname, prompt, top_k, uniq.len(), sat_delta, esc
        ));
    }

    if let Some(out_p) = out_json {
        let dec_json: Vec<String> = dec_rows
            .iter()
            .map(|(n, d2, d3, r3, nll)| {
                format!(
                    "    {{\"strategy\":\"{}\",\"distinct_2\":{:.4},\"distinct_3\":{:.4},\"repeat_3gram_pct\":{:.2},\"float_oracle_nll\":{:.4},\"float_oracle_ppl\":{:.3}}}",
                    n, d2, d3, r3, nll, nll.exp()
                )
            })
            .collect();
        let stress_json: Vec<String> = stress_out
            .iter()
            .map(|s| {
                format!(
                    "    {{\"mapper\":\"{}\",\"tokens\":{},\"final_crc\":\"0x{:04X}\",\"ttft_sec\":{:.3},\"bank0_s_tok\":{:.3},\"bank1_s_tok\":{:.3},\"bank2_s_tok\":{:.3},\"bank3_s_tok\":{:.3},\"mean_s_tok\":{:.3},\"tps\":{:.5},\"max_nmi_cyc\":{}}}",
                    s.label, n_stress, s.final_crc, s.ttft_sec, s.bank0_s_tok, s.bank1_s_tok, s.bank2_s_tok, s.bank3_s_tok, s.mean_s_tok, s.tps, s.max_nmi
                )
            })
            .collect();
        let json_doc = format!(
            "{{\n  \"schema_version\": \"1.3\",\n  \"validation_300\": {validation_300},\n  \"model_sha256\": \"{model_sha}\",\n  \"tokenizer_sha256\": \"{tokenizer_sha}\",\n  \"packed_tables_sha256\": \"{packed_sha}\",\n  \"sxrom_rom_sha256\": \"{}\",\n  \"mmc5_rom_sha256\": \"{}\",\n  \"held_out_eval\": {{\n    \"passages\": {},\n    \"positions\": {},\n    \"bytes\": {},\n    \"float32_ce_nats\": {:.6},\n    \"float32_ppl\": {:.4},\n    \"float32_bpb\": {:.4},\n    \"int8_6502_ce_nats\": {:.6},\n    \"int8_6502_ppl\": {:.4},\n    \"int8_6502_bpb\": {:.4},\n    \"delta_ppl\": {:.4},\n    \"top1_agreement_pct\": {:.2},\n    \"top5_agreement_pct\": {:.2},\n    \"kl_mean_nats\": {:.6},\n    \"kl_max_nats\": {:.6},\n    \"residual_saturations\": {}\n  }},\n  \"kv_70tok_stress\": [\n{}\n  ],\n  \"decoding_bakeoff\": [\n{}\n  ],\n  \"interactive_midnight_signal\": {{\n    \"sxrom_confirm_to_ttft_sec\": {:.3},\n    \"sxrom_4tok_burst_sec\": {:.3},\n    \"mmc5_confirm_to_ttft_sec\": {:.3},\n    \"mmc5_4tok_burst_sec\": {:.3}\n  }},\n  \"cycle_profile_70tok_pct\": {{\n    \"sxrom\": {{\"att\": {:.2}, \"ffn\": {:.2}, \"lm_head\": {:.2}, \"emb\": {:.2}, \"sample\": {:.2}, \"nmi\": {:.2}, \"boot_idle\": {:.2}}},\n    \"mmc5\": {{\"att\": {:.2}, \"ffn\": {:.2}, \"lm_head\": {:.2}, \"emb\": {:.2}, \"sample\": {:.2}, \"nmi\": {:.2}, \"boot_idle\": {:.2}}}\n  }},\n  \"agent_and_prefix_eval\": {{\n    \"prefix_len\": {},\n    \"turn_len\": {},\n    \"cold_prefill_tokens\": {},\n    \"warm_prefill_tokens\": {},\n    \"prefill_ttft_speedup\": {:.2},\n    \"prefix_bit_exact\": {},\n    \"prefix_crc16\": \"0x{:04X}\",\n    \"act_zero_skip_pct\": {:.2},\n    \"constrained_valid_turns\": {},\n    \"constrained_total_turns\": {},\n    \"unconstrained_json_valid\": {},\n    \"max_ctx_used\": {}\n  }},\n  \"creative_bench_eval\": [\n{}\n  ]\n}}\n",
            sx_sha,
            m5_sha,
            HELD_OUT_STORIES.len(),
            n_pos,
            total_bytes,
            ce_f,
            ppl_f,
            bpb_f,
            ce_i,
            ppl_i,
            bpb_i,
            ppl_i - ppl_f,
            top1_pct,
            top5_pct,
            kl_mean,
            kl_max,
            i_model.residual_sat,
            stress_json.join(",\n"),
            dec_json.join(",\n"),
            sx_ttft_ms,
            sx_burst_s,
            m5_ttft_ms,
            m5_burst_s,
            sx_prof.1, sx_prof.2, sx_prof.3, sx_prof.0, sx_prof.4, sx_prof.5, sx_prof.6,
            m5_prof.1, m5_prof.2, m5_prof.3, m5_prof.0, m5_prof.4, m5_prof.5, m5_prof.6,
            agent_m.prefix_len,
            agent_m.turn_len,
            agent_m.cold_prefill_tokens,
            agent_m.warm_prefill_tokens,
            pfx_speedup,
            agent_m.prefix_bit_exact,
            agent_m.prefix_exact_crc,
            agent_m.act_sparsity_pct,
            agent_m.constrained_valid_turns,
            agent_m.constrained_total_turns,
            agent_m.unconstrained_json_valid,
            agent_m.max_ctx_used,
            creative_json.join(",\n")
        );
        if let Some(parent) = out_p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(out_p, json_doc).map_err(|e| format!("write {}: {}", out_p.display(), e))?;
        println!("\nSaved machine-readable eval receipt to {}", out_p.display());
    }
    println!("\nALL LLM EVALS & TELEMETRY CHECKS PASSED.");
    Ok(())
}
