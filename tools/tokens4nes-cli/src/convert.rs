//! Pure-Rust offline stories260K.bin + tok512.bin converter.
//!
//! Emits exact column-major offset-binary PRG-ROM banks, closed-form LUTs,
//! packed tok512 Bank 20, and table_defs.inc deterministically in pure Rust.

use crate::nes2::sha256_hex;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub const EXPECTED_MODEL_SHA256: &str =
    "b0a507e7ad0f626624f17112325e66691f9076d622e1d3274d103d00299f2696";
pub const EXPECTED_TOK_SHA256: &str =
    "037cb335abb25d1fa9e8ecae30ed2a3a8ace9302862ebcdc05d51a6bbb10c312";
const BANK_SIZE: usize = 16384;

pub fn crc16_ccitt(data: &[u8], init: u16) -> u16 {
    let mut crc = init;
    for &b in data {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

fn read_i32_le(buf: &[u8], off: usize) -> Result<i32, String> {
    let slice = buf
        .get(off..off + 4)
        .ok_or_else(|| format!("unexpected EOF reading i32 at offset {}", off))?;
    Ok(i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_f32_le(buf: &[u8], off: usize) -> Result<f32, String> {
    let slice = buf
        .get(off..off + 4)
        .ok_or_else(|| format!("unexpected EOF reading f32 at offset {}", off))?;
    let v = f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]);
    if !v.is_finite() {
        return Err(format!("non-finite float32 value {} at byte offset {}", v, off));
    }
    Ok(v)
}

/// Round half to even (IEEE 754 banker's rounding) on f64.
fn py_round(x: f64) -> i64 {
    x.round_ties_even() as i64
}

pub(crate) fn rope_pair(pos: usize, p: usize) -> (i16, i16) {
    let freq = 1.0_f64 / (10000.0_f64.powf((2.0 * (p as f64)) / 8.0));
    let angle = (pos as f64) * freq;
    let c = py_round(angle.cos() * 16384.0).clamp(-32768, 32767) as i16;
    let s = py_round(angle.sin() * 16384.0).clamp(-32768, 32767) as i16;
    (c, s)
}

fn encode_block_float_scale(scale: f64) -> Result<(u8, u8), String> {
    if scale <= 0.0 {
        return Ok((0, 0));
    }
    let mut e = (8.0 - scale.log2()).floor() as i32;
    e = e.clamp(0, 31);
    let mut m = py_round(scale * (2.0_f64.powi(e)));
    if m >= 256 {
        m = 128;
        e -= 1;
    } else if m < 128 && e < 31 {
        e += 1;
        m = py_round(scale * (2.0_f64.powi(e)));
    }
    let m = m.clamp(128, 255);
    if !(0..=31).contains(&e) {
        return Err(format!("scale exponent {} out of [0..31] for scale={}", e, scale));
    }
    Ok((m as u8, e as u8))
}

struct QuantMatrix {
    w_col: Vec<u8>,     // [n_in * n_out] column-major offset-binary
    scales_m: Vec<u8>,  // [n_out]
    scales_e: Vec<u8>,  // [n_out]
    row_sums: Vec<u16>, // [n_out]
    rel_frob: f64,
}

impl QuantMatrix {
    fn pack_meta(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.scales_m.len() * 4);
        out.extend_from_slice(&self.scales_m);
        out.extend_from_slice(&self.scales_e);
        for &rs in &self.row_sums {
            out.extend_from_slice(&rs.to_le_bytes());
        }
        out
    }
}

fn quantize_matrix_per_row(w: &[f32], n_out: usize, n_in: usize) -> Result<QuantMatrix, String> {
    if w.len() != n_out * n_in {
        return Err(format!(
            "matrix shape mismatch: got {} floats, expected {}x{}={}",
            w.len(),
            n_out,
            n_in,
            n_out * n_in
        ));
    }
    let mut scales_m = vec![0u8; n_out];
    let mut scales_e = vec![0u8; n_out];
    let mut row_sums = vec![0u16; n_out];
    let mut w_col = vec![128u8; n_in * n_out];

    let mut frob_num_sq = 0.0_f64;
    let mut frob_den_sq = 0.0_f64;

    for i in 0..n_out {
        let row = &w[i * n_in..(i + 1) * n_in];
        let mut max_abs = 0.0_f64;
        for &val in row {
            let av = (val as f64).abs();
            if av > max_abs {
                max_abs = av;
            }
            frob_den_sq += (val as f64) * (val as f64);
        }
        if max_abs == 0.0 {
            // All-zero row: w' = 128 for all j -> row_sum = 128 * n_in
            row_sums[i] = (128 * n_in) as u16;
            continue;
        }
        let s = max_abs / 127.0;
        let (m, e) = encode_block_float_scale(s)?;
        scales_m[i] = m;
        scales_e[i] = e;
        let s_eff = (m as f64) * 2.0_f64.powi(-(e as i32));
        let mut rsum: u32 = 0;
        for (j, &val) in row.iter().enumerate() {
            let vf = val as f64;
            let qi = py_round(vf / s_eff).clamp(-127, 127);
            let w_off = (qi + 128) as u8;
            w_col[j * n_out + i] = w_off;
            rsum += u32::from(w_off);
            let diff = vf - (qi as f64) * s_eff;
            frob_num_sq += diff * diff;
        }
        row_sums[i] = rsum as u16;
    }

    let rel_frob = if frob_den_sq > 0.0 {
        frob_num_sq.sqrt() / frob_den_sq.sqrt()
    } else {
        0.0
    };

    Ok(QuantMatrix {
        w_col,
        scales_m,
        scales_e,
        row_sums,
        rel_frob,
    })
}

fn quantize_norm_gain_q4_11(g: &[f32]) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(g.len() * 2);
    for &v in g {
        let sc = py_round((v as f64) * 2048.0);
        if !(-32768..=32767).contains(&sc) {
            return Err(format!("RMSNorm gain {} overflowed signed Q4.11", v));
        }
        out.extend_from_slice(&(sc as i16).to_le_bytes());
    }
    Ok(out)
}

fn pad_bank(mut data: Vec<u8>, name: &str) -> Result<Vec<u8>, String> {
    if data.len() > BANK_SIZE {
        return Err(format!(
            "bank {} overflowed 16 KiB ({} > {})",
            name,
            data.len(),
            BANK_SIZE
        ));
    }
    data.resize(BANK_SIZE, 0);
    Ok(data)
}

fn build_luts() -> Vec<(&'static str, Vec<u8>)> {
    let mut qsq_b_lo = vec![0u8; 512];
    let mut qsq_b_hi = vec![0u8; 512];
    let mut qsq_p_lo = vec![0u8; 512];
    let mut qsq_p_hi = vec![0u8; 512];
    for k in 0..512usize {
        let u = (k as i32) - 256;
        let sq = (u * u) / 4;
        let sq_b = sq + 16384;
        qsq_p_lo[k] = (sq & 0xFF) as u8;
        qsq_p_hi[k] = ((sq >> 8) & 0xFF) as u8;
        qsq_b_lo[k] = (sq_b & 0xFF) as u8;
        qsq_b_hi[k] = ((sq_b >> 8) & 0xFF) as u8;
    }

    let mut sq256_lo = vec![0u8; 256];
    let mut sq256_hi = vec![0u8; 256];
    for k in 0..256usize {
        let v = k * k;
        sq256_lo[k] = (v & 0xFF) as u8;
        sq256_hi[k] = ((v >> 8) & 0xFF) as u8;
    }

    let mut rsqrt_lo = vec![0u8; 768];
    let mut rsqrt_hi = vec![0u8; 768];
    for i in 0..768usize {
        let m = (256 + i) as f64;
        let val = py_round(32768.0 / m.sqrt()) as u16;
        rsqrt_lo[i] = (val & 0xFF) as u8;
        rsqrt_hi[i] = ((val >> 8) & 0xFF) as u8;
    }

    let mut exp_lo = vec![0u8; 768];
    let mut exp_hi = vec![0u8; 768];
    for k in 0..768usize {
        let val = py_round(65535.0 * (-(k as f64) / 64.0).exp()).clamp(0, 65535) as u16;
        exp_lo[k] = (val & 0xFF) as u8;
        exp_hi[k] = ((val >> 8) & 0xFF) as u8;
    }

    let mut sig_lut = vec![0u8; 8 * 256];
    for e in 0..8i32 {
        let scale = 2.0_f64.powi(e - 7);
        for b in 0..256usize {
            let sb = if b < 128 { b as i32 } else { (b as i32) - 256 };
            let z = (sb as f64) * scale;
            let s = if z >= 20.0 {
                255
            } else if z <= -20.0 {
                0
            } else {
                py_round(255.0 / (1.0 + (-z).exp()))
            };
            sig_lut[(e as usize) * 256 + b] = s as u8;
        }
    }

    let mut rope_cos = Vec::with_capacity(128 * 4 * 2);
    let mut rope_sin = Vec::with_capacity(128 * 4 * 2);
    for pos in 0..128usize {
        for p in 0..4usize {
            let (c, s) = rope_pair(pos, p);
            rope_cos.extend_from_slice(&c.to_le_bytes());
            rope_sin.extend_from_slice(&s.to_le_bytes());
        }
    }

    // Activation scale mantissa per normalized max nm = 128..255 (docs/math.md 2.2):
    // m_x = round(32768 / r) with r = round(32512 / nm), clamped to 128..255.
    let mut scale_m128 = vec![0u8; 128];
    for (i, slot) in scale_m128.iter_mut().enumerate() {
        let nm = (128 + i) as f64;
        let r = py_round(127.0 * 256.0 / nm);
        let sm = py_round(128.0 * 256.0 / (r as f64)).clamp(128, 255);
        *slot = sm as u8;
    }

    vec![
        ("qsq_biased_lo", qsq_b_lo),
        ("qsq_biased_hi", qsq_b_hi),
        ("qsq_plain_lo", qsq_p_lo),
        ("qsq_plain_hi", qsq_p_hi),
        ("sq256_lo", sq256_lo),
        ("sq256_hi", sq256_hi),
        ("rsqrt_lo", rsqrt_lo),
        ("rsqrt_hi", rsqrt_hi),
        ("exp_lo", exp_lo),
        ("exp_hi", exp_hi),
        ("sig_lut", sig_lut),
        ("rope_cos", rope_cos),
        ("rope_sin", rope_sin),
        ("scale_m128", scale_m128),
    ]
}

#[derive(Debug)]
pub struct ConvertSummary {
    pub model_sha256: String,
    pub tok_sha256: String,
    pub master_crc16: u16,
    pub bank19_crc16: u16,
    pub bank20_crc16: u16,
    pub frob_mean: f64,
    pub frob_max: f64,
    pub bank_count: usize,
}

// Bank 22 stores the byte vocabulary and the legal adjacent-token merges.
// Integer priorities preserve the tokenizer's score order and ties.
fn pad_encoder_index(vocab: &[&[u8]], scores: &[f32]) -> Result<Vec<u8>, String> {
    let ids: BTreeMap<&[u8], usize> = vocab.iter().enumerate().map(|(i, &p)| (p, i)).collect();
    let mut ranks = scores.to_vec();
    ranks.sort_by(f32::total_cmp);
    ranks.dedup_by(|a, b| *a == *b);
    let mut pairs = vec![Vec::new(); vocab.len()];
    for (&piece, &result) in &ids {
        if scores[result] <= -1.0e10 { continue; }
        for split in 1..piece.len() {
            if let (Some(&left), Some(&right)) = (ids.get(&piece[..split]), ids.get(&piece[split..])) {
                let rank = ranks.iter().position(|&s| s == scores[result]).ok_or("invalid BPE priority")? + 1;
                pairs[left].push((right, result, rank));
            }
        }
    }
    let mut index = vec![0; 1536];
    for byte in 0..=255u8 {
        let id = ids.get(&[byte][..]).copied().unwrap_or(usize::from(byte) + 3);
        index[usize::from(byte)] = id as u8;
        index[256 + usize::from(byte)] = (id >> 8) as u8;
    }
    let empty = index.len();
    index.push(0xff);
    index.push(u8::from(ids.contains_key(&b" "[..])));
    for (left, list) in pairs.iter().enumerate() {
        let offset = if list.is_empty() { empty } else { index.len() };
        let addr = 0x8000 + offset;
        index[512 + left] = addr as u8;
        index[1024 + left] = (addr >> 8) as u8;
        for &(right, result, rank) in list {
            index.push((right >> 8) as u8);
            index.push(right as u8);
            index.extend_from_slice(&(result as u16).to_le_bytes());
            index.extend_from_slice(&(rank as u16).to_le_bytes());
        }
        if !list.is_empty() { index.push(0xff); }
    }
    if index.len() > BANK_SIZE { return Err("pad tokenizer merge index exceeds bank 22".into()); }
    Ok(index)
}

pub fn convert_stock_checkpoint(
    model_path: &Path,
    tok_path: &Path,
    out_dir: &Path,
    allow_custom_hashes: bool,
    dry_run: bool,
) -> Result<ConvertSummary, String> {
    convert_with_identity(model_path, tok_path, out_dir,
        (!allow_custom_hashes).then_some(EXPECTED_MODEL_SHA256), dry_run)
}

/// A qualified student binds the bytes being parsed to its manifest and to tok512.
pub fn convert_with_identity(
    model_path: &Path, tok_path: &Path, out_dir: &Path, expected_model: Option<&str>,
    dry_run: bool,
) -> Result<ConvertSummary, String> {
    let model_raw = fs::read(model_path)
        .map_err(|e| format!("failed to read model {}: {}", model_path.display(), e))?;
    let tok_raw = fs::read(tok_path)
        .map_err(|e| format!("failed to read tokenizer {}: {}", tok_path.display(), e))?;

    let model_sha = sha256_hex(&model_raw);
    let tok_sha = sha256_hex(&tok_raw);
    if let Some(expected_model) = expected_model {
        if model_sha != expected_model {
            return Err(format!(
                "model SHA-256 mismatch for {}:\n  expected: {}\n  actual:   {}\n(pass --allow-custom-hashes only for explicitly qualified custom models)",
                model_path.display(),
                expected_model,
                model_sha
            ));
        }
        if tok_sha != EXPECTED_TOK_SHA256 {
            return Err(format!(
                "tokenizer SHA-256 mismatch for {}:\n  expected: {}\n  actual:   {}",
                tok_path.display(),
                EXPECTED_TOK_SHA256,
                tok_sha
            ));
        }
    }

    if model_raw.len() < 28 {
        return Err("model file truncated before 28-byte llama2.c header".to_string());
    }
    let dim = read_i32_le(&model_raw, 0)?;
    let hidden_dim = read_i32_le(&model_raw, 4)?;
    let n_layers = read_i32_le(&model_raw, 8)?;
    let n_heads = read_i32_le(&model_raw, 12)?;
    let n_kv_heads = read_i32_le(&model_raw, 16)?;
    let vocab_raw = read_i32_le(&model_raw, 20)?;
    let seq_len = read_i32_le(&model_raw, 24)?;

    if vocab_raw <= 0 {
        return Err(format!(
            "untied classifier weights (vocab_size={}) are not supported by stock stories260K bank layout",
            vocab_raw
        ));
    }
    if (dim, hidden_dim, n_layers, n_heads, n_kv_heads, vocab_raw) != (64, 172, 5, 8, 4, 512) {
        return Err(format!(
            "unsupported model geometry ({},{},{},{},{},{}); stock cartridge requires (64,172,5,8,4,512)",
            dim, hidden_dim, n_layers, n_heads, n_kv_heads, vocab_raw
        ));
    }

    if seq_len != 512 { return Err(format!("unsupported model context dimension {seq_len}, expected 512")); }
    let rem_bytes = model_raw.len() - 28;
    if rem_bytes % 4 != 0 {
        return Err(format!("model payload byte length {} not multiple of 4", rem_bytes));
    }
    let n_floats = rem_bytes / 4;
    let mut floats = Vec::with_capacity(n_floats);
    for i in 0..n_floats {
        floats.push(read_f32_le(&model_raw, 28 + i * 4)?);
    }

    let mut pos = 0usize;
    let mut take = |n: usize| -> Result<&[f32], String> {
        let end = pos
            .checked_add(n)
            .ok_or_else(|| "float tensor index overflow".to_string())?;
        if end > floats.len() {
            return Err(format!(
                "model file truncated: needed {} floats, only {} available",
                end,
                floats.len()
            ));
        }
        let s = &floats[pos..end];
        pos = end;
        Ok(s)
    };

    let emb = take(512 * 64)?;
    let rms_att = take(5 * 64)?;
    let wq = take(5 * 64 * 64)?;
    let wk = take(5 * 32 * 64)?;
    let wv = take(5 * 32 * 64)?;
    let wo = take(5 * 64 * 64)?;
    let rms_ffn = take(5 * 64)?;
    let w1 = take(5 * 172 * 64)?;
    let w2 = take(5 * 64 * 172)?;
    let w3 = take(5 * 172 * 64)?;
    let rms_final = take(64)?;
    let freq_expected = (seq_len as usize) * 4 * 2;
    if pos + freq_expected == floats.len() {
        pos += freq_expected;
    }
    if pos != floats.len() {
        return Err(format!("unconsumed floats in checkpoint: {}", floats.len() - pos));
    }

    // Parse tokenizer tok512.bin
    if tok_raw.len() < 4 {
        return Err("tokenizer file truncated".to_string());
    }
    let _max_tok_len = read_i32_le(&tok_raw, 0)?;
    let mut toff = 4usize;
    let mut tok_off_lo = vec![0u8; 512];
    let mut tok_off_hi = vec![0u8; 512];
    let mut tok_lens = vec![0u8; 512];
    let mut tok_scores = Vec::with_capacity(512 * 2);
    let mut tok_pool = Vec::new();
    let mut pieces = Vec::new();
    let mut piece_scores = Vec::new();
    for i in 0..512usize {
        let score = read_f32_le(&tok_raw, toff)?;
        let slen = read_i32_le(&tok_raw, toff + 4)?;
        toff += 8;
        if !(0..256).contains(&slen) || toff + (slen as usize) > tok_raw.len() {
            return Err(format!("malformed token {} length {} in tokenizer", i, slen));
        }
        pieces.push(&tok_raw[toff..toff + slen as usize]);
        piece_scores.push(score);
        let pool_off = tok_pool.len();
        tok_off_lo[i] = (pool_off & 0xFF) as u8;
        tok_off_hi[i] = ((pool_off >> 8) & 0xFF) as u8;
        tok_lens[i] = slen as u8;
        tok_pool.extend_from_slice(&tok_raw[toff..toff + (slen as usize)]);
        toff += slen as usize;
        let sc_i16 = py_round((score as f64) * 16.0).clamp(-32768, 32767) as i16;
        tok_scores.extend_from_slice(&sc_i16.to_le_bytes());
    }
    if toff != tok_raw.len() {
        return Err(format!("unconsumed bytes in tokenizer: {}", tok_raw.len() - toff));
    }

    let mut frob_errors = Vec::with_capacity(36);
    let q_emb = quantize_matrix_per_row(emb, 512, 64)?;
    frob_errors.push(q_emb.rel_frob);

    let mut banks: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
    banks.insert(0, q_emb.w_col[0..16384].to_vec());
    banks.insert(1, q_emb.w_col[16384..32768].to_vec());
    banks.insert(2, pad_bank(q_emb.pack_meta(), "bank_02_emb_meta")?);

    let rms_final_q = quantize_norm_gain_q4_11(rms_final)?;
    let layer_bases = [3usize, 6, 9, 12, 16];
    let mut layer_offsets: Vec<(&'static str, usize)> = Vec::new();

    for l in 0..5usize {
        let q_wq = quantize_matrix_per_row(&wq[l * 4096..(l + 1) * 4096], 64, 64)?;
        let q_wk = quantize_matrix_per_row(&wk[l * 2048..(l + 1) * 2048], 32, 64)?;
        let q_wv = quantize_matrix_per_row(&wv[l * 2048..(l + 1) * 2048], 32, 64)?;
        let q_wo = quantize_matrix_per_row(&wo[l * 4096..(l + 1) * 4096], 64, 64)?;
        let q_w1 = quantize_matrix_per_row(&w1[l * 11008..(l + 1) * 11008], 172, 64)?;
        let q_w3 = quantize_matrix_per_row(&w3[l * 11008..(l + 1) * 11008], 172, 64)?;
        let q_w2 = quantize_matrix_per_row(&w2[l * 11008..(l + 1) * 11008], 64, 172)?;
        for qm in [&q_wq, &q_wk, &q_wv, &q_wo, &q_w1, &q_w3, &q_w2] {
            frob_errors.push(qm.rel_frob);
        }
        let rms_att_q = quantize_norm_gain_q4_11(&rms_att[l * 64..(l + 1) * 64])?;
        let rms_ffn_q = quantize_norm_gain_q4_11(&rms_ffn[l * 64..(l + 1) * 64])?;

        let mut ba = Vec::with_capacity(BANK_SIZE);
        let mut offs = Vec::new();
        {
            let mut put_a = |name: &'static str, blob: &[u8]| {
                offs.push((name, 0x8000 + ba.len()));
                ba.extend_from_slice(blob);
            };
            put_a("wq_col", &q_wq.w_col);
            put_a("wk_col", &q_wk.w_col);
            put_a("wv_col", &q_wv.w_col);
            put_a("wo_col", &q_wo.w_col);
            put_a("wq_meta", &q_wq.pack_meta());
            put_a("wk_meta", &q_wk.pack_meta());
            put_a("wv_meta", &q_wv.pack_meta());
            put_a("wo_meta", &q_wo.pack_meta());
            put_a("w1_meta", &q_w1.pack_meta());
            put_a("w3_meta", &q_w3.pack_meta());
            put_a("w2_meta", &q_w2.pack_meta());
            put_a("rms_att_gain", &rms_att_q);
            put_a("rms_ffn_gain", &rms_ffn_q);
            if l == 4 {
                put_a("rms_final_gain", &rms_final_q);
            } else {
                put_a("rms_final_gain", &[0u8; 128]);
            }
        }
        ba.resize(0x3B00, 0);
        offs.push(("w2_part0", 0x8000 + ba.len()));
        ba.extend_from_slice(&q_w2.w_col[0..16 * 64]);

        let mut bb = Vec::with_capacity(BANK_SIZE);
        offs.push(("w1_col", 0x8000));
        bb.extend_from_slice(&q_w1.w_col);
        offs.push(("w2_part1", 0x8000 + bb.len()));
        bb.extend_from_slice(&q_w2.w_col[16 * 64..100 * 64]);

        let mut bc = Vec::with_capacity(BANK_SIZE);
        offs.push(("w3_col", 0x8000));
        bc.extend_from_slice(&q_w3.w_col);
        offs.push(("w2_part2", 0x8000 + bc.len()));
        bc.extend_from_slice(&q_w2.w_col[100 * 64..172 * 64]);

        let base = layer_bases[l];
        banks.insert(base, pad_bank(ba, "layer_A")?);
        banks.insert(base + 1, pad_bank(bb, "layer_B")?);
        banks.insert(base + 2, pad_bank(bc, "layer_C")?);
        if l == 0 {
            layer_offsets = offs;
        }
    }

    // Bank 19: Page-aligned closed-form LUTs
    let luts = build_luts();
    let mut b19 = Vec::with_capacity(BANK_SIZE);
    let mut lut_offsets = Vec::new();
    for (name, blob) in &luts {
        let rem = b19.len() & 0xFF;
        if rem != 0 {
            b19.resize(b19.len() + (256 - rem), 0);
        }
        lut_offsets.push((*name, 0x8000 + b19.len()));
        b19.extend_from_slice(blob);
    }
    banks.insert(19, pad_bank(b19, "bank_19_luts")?);

    // Bank 20: Packed tok512
    let mut tok_blob = Vec::new();
    tok_blob.extend_from_slice(&tok_off_lo);
    tok_blob.extend_from_slice(&tok_off_hi);
    tok_blob.extend_from_slice(&tok_lens);
    tok_blob.extend_from_slice(&tok_scores);
    tok_blob.extend_from_slice(&tok_pool);
    banks.insert(20, pad_bank(tok_blob.clone(), "bank_20_tokenizer")?);

    // Compute bank CRCs & master CRC-16
    let mut all_crc_bytes = Vec::new();
    for bdata in banks.values() {
        let bcrc = crc16_ccitt(bdata, 0xFFFF);
        all_crc_bytes.extend_from_slice(&bcrc.to_le_bytes());
    }
    let master_crc16 = crc16_ccitt(&all_crc_bytes, 0xFFFF);
    let bank19_crc16 = crc16_ccitt(&banks[&19], 0xFFFF);
    let bank20_crc16 = crc16_ccitt(&banks[&20], 0xFFFF);

    let frob_mean = frob_errors.iter().sum::<f64>() / (frob_errors.len() as f64);
    let frob_max = frob_errors
        .iter()
        .copied()
        .fold(0.0_f64, f64::max);

    let pad_index = pad_encoder_index(&pieces, &piece_scores)?;
    if !dry_run {
        fs::create_dir_all(out_dir)
            .map_err(|e| format!("failed to create {}: {}", out_dir.display(), e))?;
        for (&bid, bdata) in &banks {
            let p = out_dir.join(format!("bank_{:02}.bin", bid));
            fs::write(&p, bdata).map_err(|e| format!("failed to write {}: {}", p.display(), e))?;
        }
        for (name, blob) in &luts {
            let p = out_dir.join(format!("lut_{}.bin", name));
            fs::write(&p, blob).map_err(|e| format!("failed to write {}: {}", p.display(), e))?;
        }
        fs::write(out_dir.join("pad_encoder.bin"), &pad_index)
            .map_err(|e| format!("write pad encoder index: {e}"))?;
        fs::write(out_dir.join("tokenizer_packed.bin"), &tok_blob)
            .map_err(|e| format!("failed to write tokenizer_packed.bin: {}", e))?;

        let mut inc = String::new();
        inc.push_str("; Auto-generated by tokens4nes-cli convert - do not edit by hand\n");
        inc.push_str(&format!("TABLE_MASTER_CRC16 = ${:04X}\n", master_crc16));
        inc.push_str(&format!("BANK19_LUT_CRC16   = ${:04X}\n", bank19_crc16));
        inc.push_str(&format!("BANK20_TOK_CRC16   = ${:04X}\n", bank20_crc16));
        inc.push_str(&format!("PAD_INDEX_END = ${:04X}\nPAD_INDEX_CRC = ${:04X}\n", 0x8000 + pad_index.len(), crc16_ccitt(&pad_index, 0xffff)));
        inc.push_str(&format!("TOK_POOL_OFFSET    = ${:04X}\n\n", 512 * 5));
        inc.push_str("; Layer Bank A / B / C fixed offsets (shared across all 5 layers)\n");
        for (k, v) in &layer_offsets {
            inc.push_str(&format!("OFF_{:<16} = ${:04X}\n", k.to_uppercase(), v));
        }
        inc.push_str("\n; Bank 19 page-aligned LUT offsets\n");
        for (k, v) in &lut_offsets {
            inc.push_str(&format!("LUT_{:<16} = ${:04X}\n", k.to_uppercase(), v));
        }
        fs::write(out_dir.join("table_defs.inc"), inc)
            .map_err(|e| format!("failed to write table_defs.inc: {}", e))?;
    }

    Ok(ConvertSummary {
        model_sha256: model_sha,
        tok_sha256: tok_sha,
        master_crc16,
        bank19_crc16,
        bank20_crc16,
        frob_mean,
        frob_max,
        bank_count: banks.len(),
    })
}
