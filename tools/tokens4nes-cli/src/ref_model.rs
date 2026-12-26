//! Pure-Rust host reference models for Tokens4NES (FloatTransformer + bit-exact IntTransformer).
//!
//! Every integer operation in IntTransformer mirrors the 6502 assembly kernels bit-for-bit.

use crate::convert::crc16_ccitt;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

pub const Q_RES: i32 = 11;
pub const Q_QK: i32 = 9;
pub const MAX_POS: usize = 84;

pub const RECEIPT_PROMPTS: [(&str, &str); 5] = [
    ("bos_only", ""),
    ("once_upon", "Once upon a time"),
    ("one_day", "One day, a little"),
    ("lily_had", "Lily had a"),
    ("tim_went", "Tim went to the"),
];

/// Activation scale mantissa for normalized max nm = 128..255: m_x = round(32768 / r)
/// with r = round(32512 / nm), clamped to 128..255 (docs/math.md 2.2).
pub fn scale_m128_table() -> [u8; 128] {
    let mut scale_m = [0u8; 128];
    for (i, slot) in scale_m.iter_mut().enumerate() {
        let nm = (128 + i) as f64;
        let r = ((127.0 * 256.0) / nm).round() as i32;
        let sm = ((128.0 * 256.0) / (r as f64)).round() as i32;
        *slot = sm.clamp(128, 255) as u8;
    }
    scale_m
}

/// Block activation quantizer, bit-exact with the cart `quantize_vec_i16`: one block scale
/// (m_x, e_x) per vector and one rounding of each element at that scale (docs/math.md 2.2).
pub fn quantize_block(scale_m128: &[u8; 128], vec: &[i16], q_bits: i32) -> (Vec<i8>, u8, u8) {
    let mut max_abs = 0i32;
    for &v in vec {
        let av = (v as i32).abs();
        if av > max_abs {
            max_abs = av;
        }
    }
    if max_abs == 0 {
        return (vec![0; vec.len()], 0, 0);
    }
    let mut sh = 0i32;
    let mut nm = max_abs;
    while nm >= 256 {
        nm >>= 1;
        sh += 1;
    }
    while nm < 128 {
        nm <<= 1;
        sh -= 1;
    }
    let idx = (nm - 128) as usize;
    let m_x = scale_m128[idx];
    let e_x = (q_bits + 7 - sh) as u8;
    // One rounding at the emitted scale (docs/math.md 2.2): v / t = |v| * 2^(7 - sh) / m_x,
    // rounded half away from zero, so q = floor((|v| * 2^(8 - sh) + m_x) / (2 m_x)).
    // max_abs <= 32768 gives sh <= 8, and max_abs < 256 * 2^sh keeps |v| * 2^(8 - sh) < 2^16.
    debug_assert!((-7..=8).contains(&sh));
    let m = i32::from(m_x);
    let mut out = Vec::with_capacity(vec.len());
    for &v in vec {
        let w = (v as i32).abs() << (8 - sh);
        let qv = ((w + m) / (2 * m)).min(127);
        out.push(if v < 0 { -qv } else { qv } as i8);
    }
    (out, m_x, e_x)
}

#[inline]
pub fn clamp_i16(val: i64, sat_counter: &mut usize) -> i16 {
    if val > 32767 {
        *sat_counter += 1;
        32767
    } else if val < -32768 {
        *sat_counter += 1;
        -32768
    } else {
        val as i16
    }
}

#[inline]
pub fn rshift_round_signed(val: i64, shift: i32) -> i64 {
    if shift == 0 {
        val
    } else if shift < 0 {
        val << (-shift)
    } else if val >= 0 {
        (val + (1i64 << (shift - 1))) >> shift
    } else {
        -(((-val) + (1i64 << (shift - 1))) >> shift)
    }
}

pub fn lfsr16_next(mut state: u16) -> u16 {
    if state == 0 {
        state = 0xACE1;
    }
    let lsb = state & 1;
    state >>= 1;
    if lsb != 0 {
        state ^= 0xB400;
    }
    state
}

pub fn crc16_update_token(crc: u16, token_id: u16) -> u16 {
    let bytes = [(token_id & 0xFF) as u8, ((token_id >> 8) & 0xFF) as u8];
    crc16_ccitt(&bytes, crc)
}

pub struct Tokenizer {
    pub vocab: Vec<Vec<u8>>,
    pub scores: Vec<f32>,
    str_to_id: HashMap<Vec<u8>, usize>,
}

impl Tokenizer {
    pub fn load(path: &Path) -> Result<Self, String> {
        let raw = fs::read(path)
            .map_err(|e| format!("failed to read tokenizer {}: {}", path.display(), e))?;
        Self::from_bytes(&raw)
    }

    pub fn from_bytes(raw:&[u8]) -> Result<Self,String> {
        if raw.len() < 4 {
            return Err("tokenizer file truncated".to_string());
        }
        let mut pos = 4usize;
        let mut vocab = Vec::with_capacity(512);
        let mut scores = Vec::with_capacity(512);
        let mut str_to_id = HashMap::with_capacity(512);
        for i in 0..512 {
            if pos + 8 > raw.len() {
                return Err(format!("tokenizer truncated at entry {}", i));
            }
            let sc = f32::from_le_bytes(raw[pos..pos + 4].try_into().unwrap());
            let slen = i32::from_le_bytes(raw[pos + 4..pos + 8].try_into().unwrap());
            pos += 8;
            if slen < 0 {
                return Err(format!("invalid negative tokenizer string length {} at {}", slen, i));
            }
            let end = pos
                .checked_add(slen as usize)
                .ok_or_else(|| format!("tokenizer length overflow at {}", i))?;
            if end > raw.len() {
                return Err(format!("invalid tokenizer string length {} at {}", slen, i));
            }
            let piece = raw[pos..end].to_vec();
            pos = end;
            str_to_id.insert(piece.clone(), i);
            vocab.push(piece);
            scores.push(sc);
        }
        Ok(Self {
            vocab,
            scores,
            str_to_id,
        })
    }

    pub fn decode(&self, prev_token: usize, token: usize) -> String {
        let mut piece: &[u8] = &self.vocab[token];
        if prev_token == 1 && piece.starts_with(b" ") {
            piece = &piece[1..];
        }
        if piece.len() == 6 && piece.starts_with(b"<0x") && piece.ends_with(b">")
            && let Ok(hex) = std::str::from_utf8(&piece[3..5])
            && let Ok(b) = u8::from_str_radix(hex, 16)
        {
            return String::from_utf8_lossy(&[b]).into_owned();
        }
        String::from_utf8_lossy(piece).into_owned()
    }

    pub fn decode_ids(&self, ids: &[usize]) -> String {
        let mut out = String::new();
        let mut prev = 1usize;
        for &tid in ids {
            if tid == 1 || tid == 2 {
                prev = tid;
                continue;
            }
            out.push_str(&self.decode(prev, tid));
            prev = tid;
        }
        out
    }

    pub fn encode(&self, text: &str, bos: bool, eos: bool) -> Vec<usize> {
        self.encode_piece(text, bos, eos, true)
    }

    pub fn continuation(&self, text: &str) -> Vec<usize> {
        self.encode_piece(text, false, true, false)
    }

    fn encode_piece(&self, text: &str, bos: bool, eos: bool, at_start: bool) -> Vec<usize> {
        let mut tokens = Vec::new();
        if bos {
            tokens.push(1);
        }
        if !text.is_empty() {
            if at_start && let Some(&sp) = self.str_to_id.get(b" ".as_slice()) {
                tokens.push(sp);
            }
            let raw = text.as_bytes();
            let mut i = 0usize;
            while i < raw.len() {
                let b0 = raw[i];
                let clen = if b0 < 0x80 {
                    1
                } else if (b0 & 0xE0) == 0xC0 {
                    2
                } else if (b0 & 0xF0) == 0xE0 {
                    3
                } else {
                    4
                };
                let end = (i + clen).min(raw.len());
                let ch = &raw[i..end];
                i = end;
                if let Some(&tid) = self.str_to_id.get(ch) {
                    tokens.push(tid);
                } else {
                    for &b in ch {
                        tokens.push((b as usize) + 3);
                    }
                }
            }
            loop {
                let mut best_score = -1e10f32;
                let mut best_id = 0usize;
                let mut best_idx: Option<usize> = None;
                for idx in 0..tokens.len().saturating_sub(1) {
                    let mut merged = self.vocab[tokens[idx]].clone();
                    merged.extend_from_slice(&self.vocab[tokens[idx + 1]]);
                    if let Some(&mid) = self.str_to_id.get(&merged)
                        && self.scores[mid] > best_score
                    {
                        best_score = self.scores[mid];
                        best_id = mid;
                        best_idx = Some(idx);
                    }
                }
                if let Some(bi) = best_idx {
                    tokens[bi] = best_id;
                    tokens.remove(bi + 1);
                } else {
                    break;
                }
            }
        }
        if eos {
            tokens.push(2);
        }
        tokens
    }
}

pub struct FloatTransformer {
    pub(crate) emb: Vec<f32>,
    pub(crate) rms_att: Vec<f32>,
    pub(crate) wq: Vec<f32>,
    pub(crate) wk: Vec<f32>,
    pub(crate) wv: Vec<f32>,
    pub(crate) wo: Vec<f32>,
    pub(crate) rms_ffn: Vec<f32>,
    pub(crate) w1: Vec<f32>,
    pub(crate) w2: Vec<f32>,
    pub(crate) w3: Vec<f32>,
    pub(crate) rms_final: Vec<f32>,
    pub(crate) key_cache: Vec<f32>,
    pub(crate) val_cache: Vec<f32>,
}

fn rmsnorm_f32(x: &[f32], w: &[f32]) -> Vec<f32> {
    let ss: f64 = x.iter().map(|&v| (v as f64) * (v as f64)).sum::<f64>() / (x.len() as f64);
    let inv = (1.0 / (ss + 1e-5).sqrt()) as f32;
    x.iter().zip(w.iter()).map(|(&xi, &wi)| (xi * inv) * wi).collect()
}

fn matmul_f32(w: &[f32], x: &[f32], n_out: usize, n_in: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; n_out];
    for r in 0..n_out {
        let row = &w[r * n_in..(r + 1) * n_in];
        let mut s = 0.0f32;
        for c in 0..n_in {
            s += row[c] * x[c];
        }
        out[r] = s;
    }
    out
}

pub fn softmax_f64(x: &[f64]) -> Vec<f64> {
    let m = x.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let ex: Vec<f64> = x.iter().map(|&v| (v - m).exp()).collect();
    let sum: f64 = ex.iter().sum();
    ex.into_iter().map(|v| v / sum).collect()
}

impl FloatTransformer {
    pub fn load(model_path: &Path) -> Result<Self, String> {
        let raw = fs::read(model_path)
            .map_err(|e| format!("failed to read model {}: {}", model_path.display(), e))?;
        if raw.len() < 28 {
            return Err("model truncated".to_string());
        }
        let n_floats = (raw.len() - 28) / 4;
        let mut f = Vec::with_capacity(n_floats);
        for i in 0..n_floats {
            let off = 28 + i * 4;
            f.push(f32::from_le_bytes(raw[off..off + 4].try_into().unwrap()));
        }
        let mut pos = 0usize;
        let mut take = |n: usize| -> Result<Vec<f32>, String> {
            if pos + n > f.len() {
                return Err("model payload truncated".to_string());
            }
            let s = f[pos..pos + n].to_vec();
            pos += n;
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
        Ok(Self {
            emb,
            rms_att,
            wq,
            wk,
            wv,
            wo,
            rms_ffn,
            w1,
            w2,
            w3,
            rms_final,
            key_cache: vec![0.0; 5 * 512 * 32],
            val_cache: vec![0.0; 5 * 512 * 32],
        })
    }

    pub fn reset_cache(&mut self) {
        self.key_cache.fill(0.0);
        self.val_cache.fill(0.0);
    }

    pub fn forward(&mut self, token: usize, pos: usize) -> Vec<f32> {
        let mut x = self.emb[token * 64..(token + 1) * 64].to_vec();
        for l in 0..5 {
            let xb = rmsnorm_f32(&x, &self.rms_att[l * 64..(l + 1) * 64]);
            let mut q = matmul_f32(&self.wq[l * 4096..(l + 1) * 4096], &xb, 64, 64);
            let mut k = matmul_f32(&self.wk[l * 2048..(l + 1) * 2048], &xb, 32, 64);
            let v = matmul_f32(&self.wv[l * 2048..(l + 1) * 2048], &xb, 32, 64);

            for i in (0..64).step_by(2) {
                let head_dim = i % 8;
                let freq = 1.0f64 / 10000.0f64.powf((head_dim as f64) / 8.0);
                let val = (pos as f64) * freq;
                let (fcr, fci) = (val.cos(), val.sin());
                let (q0, q1) = (q[i] as f64, q[i + 1] as f64);
                q[i] = (q0 * fcr - q1 * fci) as f32;
                q[i + 1] = (q0 * fci + q1 * fcr) as f32;
                if i < 32 {
                    let (k0, k1) = (k[i] as f64, k[i + 1] as f64);
                    k[i] = (k0 * fcr - k1 * fci) as f32;
                    k[i + 1] = (k0 * fci + k1 * fcr) as f32;
                }
            }

            let cache_off = (l * 512 + pos) * 32;
            self.key_cache[cache_off..cache_off + 32].copy_from_slice(&k);
            self.val_cache[cache_off..cache_off + 32].copy_from_slice(&v);

            let mut xb_att = vec![0.0f32; 64];
            let scale = (1.0f64 / (8.0f64).sqrt()) as f32;
            for h in 0..8 {
                let qh = &q[h * 8..(h + 1) * 8];
                let kvh = (h / 2) * 8;
                let mut att = Vec::with_capacity(pos + 1);
                for t in 0..=pos {
                    let ko = (l * 512 + t) * 32 + kvh;
                    let mut s = 0.0f32;
                    for (d, &query) in qh[..8].iter().enumerate() {
                        s += self.key_cache[ko + d] * query;
                    }
                    att.push((s * scale) as f64);
                }
                let probs = softmax_f64(&att);
                for (t, &prob) in probs.iter().enumerate().take(pos + 1) {
                    let p = prob as f32;
                    let vo = (l * 512 + t) * 32 + kvh;
                    for d in 0..8 {
                        xb_att[h * 8 + d] += p * self.val_cache[vo + d];
                    }
                }
            }
            let xb2 = matmul_f32(&self.wo[l * 4096..(l + 1) * 4096], &xb_att, 64, 64);
            for i in 0..64 {
                x[i] += xb2[i];
            }

            let xb = rmsnorm_f32(&x, &self.rms_ffn[l * 64..(l + 1) * 64]);
            let hb = matmul_f32(&self.w1[l * 11008..(l + 1) * 11008], &xb, 172, 64);
            let hb2 = matmul_f32(&self.w3[l * 11008..(l + 1) * 11008], &xb, 172, 64);
            let mut gated = vec![0.0f32; 172];
            for i in 0..172 {
                let v = hb[i] as f64;
                let silu = (v / (1.0 + (-v).exp())) as f32;
                gated[i] = silu * hb2[i];
            }
            let w2o = matmul_f32(&self.w2[l * 11008..(l + 1) * 11008], &gated, 64, 172);
            for i in 0..64 {
                x[i] += w2o[i];
            }
        }
        let xf = rmsnorm_f32(&x, &self.rms_final);
        matmul_f32(&self.emb, &xf, 512, 64)
    }
}

#[allow(dead_code)]
pub struct QMatrix {
    pub n_in: usize,
    pub n_out: usize,
    pub w_col: Vec<u8>,
    pub sm: Vec<u8>,
    pub se: Vec<u8>,
    pub rs: Vec<u16>,
}

/// DRY repetition penalty: Q9 multiplier and the shortest repeated n-gram it penalizes.
#[derive(Clone, Copy)]
pub struct Dry {
    pub mult_q9: i32,
    pub allowed_len: usize,
}

/// Borrowed packed weights of one matrix: biased columns, row mantissas and exponents.
#[derive(Clone, Copy)]
pub struct QView<'a> {
    pub w_col: &'a [u8],
    pub sm: &'a [u8],
    pub se: &'a [u8],
    pub n_in: usize,
    pub n_out: usize,
}

impl QMatrix {
    pub fn view(&self) -> QView<'_> {
        QView { w_col: &self.w_col, sm: &self.sm, se: &self.se, n_in: self.n_in, n_out: self.n_out }
    }
}

pub struct IntLayer {
    pub wq: QMatrix,
    pub wk: QMatrix,
    pub wv: QMatrix,
    pub wo: QMatrix,
    pub w1: QMatrix,
    pub w3: QMatrix,
    pub w2: QMatrix,
    pub rms_att: [i16; 64],
    pub rms_ffn: [i16; 64],
}

#[derive(Default)]
struct NormProfile {
    count: usize,
    min_energy: Option<f64>,
    max_energy: f64,
    worst: [f64; 7],
}

pub struct IntTransformer {
    norm_profile: Option<NormProfile>,
    pub qsq_b: Vec<u16>,
    pub qsq_p: Vec<u16>,
    pub sq256: Vec<u16>,
    pub rsqrt: Vec<u16>,
    pub exp_lut: Vec<u16>,
    pub sig_lut: Vec<u8>,
    pub rope_cos: Vec<i16>,
    pub rope_sin: Vec<i16>,
    scale_m128: [u8; 128],
    pub emb: QMatrix,
    pub layers: Vec<IntLayer>,
    pub rms_final: [i16; 64],
    k_cache_q: Vec<i8>,
    k_cache_m: Vec<u8>,
    k_cache_e: Vec<u8>,
    v_cache_q: Vec<i8>,
    v_cache_m: Vec<u8>,
    v_cache_e: Vec<u8>,
    pub residual_sat: usize,
    pub other_sat: usize,
    /// The share of `other_sat` from the RMSNorm int16 output clamp after the gain.
    pub norm_clip: usize,
    pub max_abs_res_q11: i32,
    pub max_abs_qk_q9: i32,
    pub zero_act_cols: u64,
    pub total_act_cols: u64,
}

#[derive(Clone)]
pub struct KvSnapshot {
    pub pos: usize,
    pub k_cache_q: Vec<i8>,
    pub k_cache_m: Vec<u8>,
    pub k_cache_e: Vec<u8>,
    pub v_cache_q: Vec<i8>,
    pub v_cache_m: Vec<u8>,
    pub v_cache_e: Vec<u8>,
}

impl KvSnapshot {
    pub fn save_file(&self, path: &Path) -> Result<(), String> {
        let mut buf = Vec::with_capacity(8 + self.k_cache_q.len() * 2 + self.k_cache_m.len() * 4);
        buf.extend_from_slice(b"RKV1");
        buf.extend_from_slice(&(self.pos as u32).to_le_bytes());
        for &b in &self.k_cache_q {
            buf.push(b as u8);
        }
        buf.extend_from_slice(&self.k_cache_m);
        buf.extend_from_slice(&self.k_cache_e);
        for &b in &self.v_cache_q {
            buf.push(b as u8);
        }
        buf.extend_from_slice(&self.v_cache_m);
        buf.extend_from_slice(&self.v_cache_e);
        if let Some(p) = path.parent()
            && !p.as_os_str().is_empty()
        {
            fs::create_dir_all(p).map_err(|e| format!("mkdir {}: {}", p.display(), e))?;
        }
        fs::write(path, buf).map_err(|e| format!("write {}: {}", path.display(), e))
    }

    pub fn load_file(path: &Path) -> Result<Self, String> {
        let raw = fs::read(path).map_err(|e| format!("read {}: {}", path.display(), e))?;
        let q_len = 5 * MAX_POS * 32;
        let m_len = 5 * MAX_POS;
        let expected = 8 + 2 * q_len + 4 * m_len;
        if raw.len() != expected || &raw[0..4] != b"RKV1" {
            return Err(format!("invalid KV snapshot file {}", path.display()));
        }
        let pos = u32::from_le_bytes(raw[4..8].try_into().unwrap()) as usize;
        if pos > MAX_POS {
            return Err(format!("invalid KV snapshot pos {} > {}", pos, MAX_POS));
        }
        let mut off = 8usize;
        let k_cache_q = raw[off..off + q_len].iter().map(|&b| b as i8).collect();
        off += q_len;
        let k_cache_m = raw[off..off + m_len].to_vec();
        off += m_len;
        let k_cache_e = raw[off..off + m_len].to_vec();
        off += m_len;
        let v_cache_q = raw[off..off + q_len].iter().map(|&b| b as i8).collect();
        off += q_len;
        let v_cache_m = raw[off..off + m_len].to_vec();
        off += m_len;
        let v_cache_e = raw[off..off + m_len].to_vec();
        // quantize_vec_i16 emits e = q_bits + 7 - sh with sh in -7..=7, so a larger
        // exponent cannot come from this reference and would overflow a shift.
        let max_e = (Q_QK.max(Q_RES) + 14) as u8;
        if k_cache_e.iter().chain(&v_cache_e).any(|&e| e > max_e) {
            return Err(format!("invalid KV snapshot exponent in {}", path.display()));
        }
        Ok(Self {
            pos,
            k_cache_q,
            k_cache_m,
            k_cache_e,
            v_cache_q,
            v_cache_m,
            v_cache_e,
        })
    }
}

fn parse_table_defs(inc_text: &str) -> HashMap<String, usize> {
    let mut map = HashMap::new();
    for line in inc_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(';') {
            continue;
        }
        if let Some((lhs, rhs)) = trimmed.split_once('=') {
            let key = lhs.trim().to_string();
            let val_s = rhs.trim();
            if let Some(hex) = val_s.strip_prefix('$')
                && let Ok(v) = usize::from_str_radix(hex, 16)
            {
                map.insert(key, v);
            }
        }
    }
    map
}

fn read_u16_split(b19: &[u8], off_lo: usize, off_hi: usize, count: usize) -> Vec<u16> {
    (0..count)
        .map(|i| (b19[off_lo + i] as u16) | ((b19[off_hi + i] as u16) << 8))
        .collect()
}

fn unpack_meta(bank: &[u8], off: usize, n_out: usize) -> (Vec<u8>, Vec<u8>, Vec<u16>) {
    let sm = bank[off..off + n_out].to_vec();
    let se = bank[off + n_out..off + 2 * n_out].to_vec();
    let mut rs = Vec::with_capacity(n_out);
    for i in 0..n_out {
        let o = off + 2 * n_out + i * 2;
        rs.push(u16::from_le_bytes([bank[o], bank[o + 1]]));
    }
    (sm, se, rs)
}

fn unpack_i16_64(bank: &[u8], off: usize) -> [i16; 64] {
    let mut out = [0i16; 64];
    for (i, slot) in out.iter_mut().enumerate() {
        let o = off + i * 2;
        *slot = i16::from_le_bytes([bank[o], bank[o + 1]]);
    }
    out
}

/// This host scorer exposes no snapshot API. RKV1 stays cartridge-sized.
pub(crate) struct CorpusOracle(IntTransformer);

impl CorpusOracle {
    /// Full-story host comparison only. Cartridge runs use the 84-position loader.
    pub(crate) fn load(tables: &Path, full_story: bool) -> Result<Self, String> {
        let mut model = IntTransformer::load(tables)?;
        if !full_story { return Ok(Self(model)); }
        for pos in 0..512 {
            for pair in 0..4 {
                let (c, s) = crate::convert::rope_pair(pos, pair);
                if pos < 128 {
                    let i = pos * 4 + pair;
                    if (model.rope_cos[i], model.rope_sin[i]) != (c, s) {
                        return Err(format!("packed RoPE mismatch at {pos}/{pair}"));
                    }
                } else {
                    model.rope_cos.push(c);
                    model.rope_sin.push(s);
                }
            }
        }
        model.k_cache_q.resize(5 * 512 * 32, 0);
        model.v_cache_q.resize(5 * 512 * 32, 0);
        for cache in [&mut model.k_cache_m, &mut model.k_cache_e,
                      &mut model.v_cache_m, &mut model.v_cache_e] {
            cache.resize(5 * 512, 0);
        }
        Ok(Self(model))
    }

    /// The extended model, for host ablations that reuse its tables and full-story RoPE.
    pub(crate) fn into_inner(self) -> IntTransformer { self.0 }

    pub(crate) fn step(&mut self, token: usize, pos: usize) -> (Vec<i16>, usize) {
        if pos == 0 { self.0.reset_cache(); }
        let before = self.0.residual_sat;
        let logits = self.0.forward(token, pos, None);
        (logits, self.0.residual_sat - before)
    }
}

impl IntTransformer {
    pub fn load(tables_dir: &Path) -> Result<Self, String> {
        let defs_text = fs::read_to_string(tables_dir.join("table_defs.inc"))
            .map_err(|e| format!("failed to read table_defs.inc: {}", e))?;
        let defs = parse_table_defs(&defs_text);
        let off = |k: &str| -> Result<usize, String> {
            let v = defs
                .get(k)
                .copied()
                .ok_or_else(|| format!("missing {} in table_defs.inc", k))?;
            v.checked_sub(0x8000)
                .ok_or_else(|| format!("invalid table_defs.inc address 0x{:04X} for {}", v, k))
        };
        let load_bank = |b: usize| -> Result<Vec<u8>, String> {
            let p = tables_dir.join(format!("bank_{:02}.bin", b));
            fs::read(&p).map_err(|e| format!("failed to read {}: {}", p.display(), e))
        };

        let b19 = load_bank(19)?;
        let qsq_b = read_u16_split(&b19, off("LUT_QSQ_BIASED_LO")?, off("LUT_QSQ_BIASED_HI")?, 512);
        let qsq_p = read_u16_split(&b19, off("LUT_QSQ_PLAIN_LO")?, off("LUT_QSQ_PLAIN_HI")?, 512);
        let sq256 = read_u16_split(&b19, off("LUT_SQ256_LO")?, off("LUT_SQ256_HI")?, 256);
        let rsqrt = read_u16_split(&b19, off("LUT_RSQRT_LO")?, off("LUT_RSQRT_HI")?, 768);
        let exp_lut = read_u16_split(&b19, off("LUT_EXP_LO")?, off("LUT_EXP_HI")?, 768);
        let sig_off = off("LUT_SIG_LUT")?;
        let sig_lut = b19[sig_off..sig_off + 2048].to_vec();
        let rc_off = off("LUT_ROPE_COS")?;
        let rs_off = off("LUT_ROPE_SIN")?;
        let rope_cos: Vec<i16> = (0..512)
            .map(|i| i16::from_le_bytes([b19[rc_off + i * 2], b19[rc_off + i * 2 + 1]]))
            .collect();
        let rope_sin: Vec<i16> = (0..512)
            .map(|i| i16::from_le_bytes([b19[rs_off + i * 2], b19[rs_off + i * 2 + 1]]))
            .collect();

        let mut emb_w = load_bank(0)?;
        emb_w.extend_from_slice(&load_bank(1)?);
        let b2 = load_bank(2)?;
        let (emb_sm, emb_se, emb_rs) = unpack_meta(&b2, 0, 512);
        let emb = QMatrix {
            n_in: 64,
            n_out: 512,
            w_col: emb_w,
            sm: emb_sm,
            se: emb_se,
            rs: emb_rs,
        };

        let layer_bases = [3usize, 6, 9, 12, 16];
        let mut layers = Vec::with_capacity(5);
        let mut rms_final = [0i16; 64];
        for (l, &base) in layer_bases.iter().enumerate() {
            let ba = load_bank(base)?;
            let bb = load_bank(base + 1)?;
            let bc = load_bank(base + 2)?;

            let mk = |buf: &[u8], woff: usize, n_in: usize, n_out: usize, moff: usize| -> QMatrix {
                let (sm, se, rs) = unpack_meta(&ba, moff, n_out);
                QMatrix {
                    n_in,
                    n_out,
                    w_col: buf[woff..woff + n_in * n_out].to_vec(),
                    sm,
                    se,
                    rs,
                }
            };
            let wq = mk(&ba, off("OFF_WQ_COL")?, 64, 64, off("OFF_WQ_META")?);
            let wk = mk(&ba, off("OFF_WK_COL")?, 64, 32, off("OFF_WK_META")?);
            let wv = mk(&ba, off("OFF_WV_COL")?, 64, 32, off("OFF_WV_META")?);
            let wo = mk(&ba, off("OFF_WO_COL")?, 64, 64, off("OFF_WO_META")?);
            let w1 = mk(&bb, off("OFF_W1_COL")?, 64, 172, off("OFF_W1_META")?);
            let w3 = mk(&bc, off("OFF_W3_COL")?, 64, 172, off("OFF_W3_META")?);

            let mut w2_col = Vec::with_capacity(172 * 64);
            let p0 = off("OFF_W2_PART0")?;
            let p1 = off("OFF_W2_PART1")?;
            let p2 = off("OFF_W2_PART2")?;
            w2_col.extend_from_slice(&ba[p0..p0 + 16 * 64]);
            w2_col.extend_from_slice(&bb[p1..p1 + 84 * 64]);
            w2_col.extend_from_slice(&bc[p2..p2 + 72 * 64]);
            let (w2_sm, w2_se, w2_rs) = unpack_meta(&ba, off("OFF_W2_META")?, 64);
            let w2 = QMatrix {
                n_in: 172,
                n_out: 64,
                w_col: w2_col,
                sm: w2_sm,
                se: w2_se,
                rs: w2_rs,
            };
            let rms_att = unpack_i16_64(&ba, off("OFF_RMS_ATT_GAIN")?);
            let rms_ffn = unpack_i16_64(&ba, off("OFF_RMS_FFN_GAIN")?);
            if l == 4 {
                rms_final = unpack_i16_64(&ba, off("OFF_RMS_FINAL_GAIN")?);
            }
            layers.push(IntLayer {
                wq,
                wk,
                wv,
                wo,
                w1,
                w3,
                w2,
                rms_att,
                rms_ffn,
            });
        }

        let scale_m128 = scale_m128_table();
        Ok(Self {
            qsq_b,
            qsq_p,
            sq256,
            rsqrt,
            exp_lut,
            sig_lut,
            rope_cos,
            rope_sin,
            scale_m128,
            emb,
            layers,
            rms_final,
            norm_profile: None,
            k_cache_q: vec![0; 5 * MAX_POS * 32],
            k_cache_m: vec![0; 5 * MAX_POS],
            k_cache_e: vec![0; 5 * MAX_POS],
            v_cache_q: vec![0; 5 * MAX_POS * 32],
            v_cache_m: vec![0; 5 * MAX_POS],
            v_cache_e: vec![0; 5 * MAX_POS],
            residual_sat: 0,
            other_sat: 0,
            norm_clip: 0,
            max_abs_res_q11: 0,
            max_abs_qk_q9: 0,
            zero_act_cols: 0,
            total_act_cols: 0,
        })
    }

    pub fn snapshot_kv(&self, next_pos: usize) -> KvSnapshot {
        KvSnapshot {
            pos: next_pos,
            k_cache_q: self.k_cache_q.clone(),
            k_cache_m: self.k_cache_m.clone(),
            k_cache_e: self.k_cache_e.clone(),
            v_cache_q: self.v_cache_q.clone(),
            v_cache_m: self.v_cache_m.clone(),
            v_cache_e: self.v_cache_e.clone(),
        }
    }

    pub fn restore_kv(&mut self, snap: &KvSnapshot) {
        self.k_cache_q.copy_from_slice(&snap.k_cache_q);
        self.k_cache_m.copy_from_slice(&snap.k_cache_m);
        self.k_cache_e.copy_from_slice(&snap.k_cache_e);
        self.v_cache_q.copy_from_slice(&snap.v_cache_q);
        self.v_cache_m.copy_from_slice(&snap.v_cache_m);
        self.v_cache_e.copy_from_slice(&snap.v_cache_e);
    }

    pub fn reset_cache(&mut self) {
        self.k_cache_q.fill(0);
        self.k_cache_m.fill(0);
        self.k_cache_e.fill(0);
        self.v_cache_q.fill(0);
        self.v_cache_m.fill(0);
        self.v_cache_e.fill(0);
        self.residual_sat = 0;
        self.other_sat = 0;
        self.norm_clip = 0;
        self.max_abs_res_q11 = 0;
        self.max_abs_qk_q9 = 0;
        self.zero_act_cols = 0;
        self.total_act_cols = 0;
    }

    pub fn quantize_vec_i16(&self, vec: &[i16], q_bits: i32) -> (Vec<i8>, u8, u8) {
        quantize_block(&self.scale_m128, vec, q_bits)
    }

    pub fn matvec_qsq_kernel(&self, w_col: &[u8], n_in: usize, n_out: usize, x_q: &[i8]) -> Vec<i32> {
        let mut acc = vec![0i32; n_out];
        let mut nz = 0i32;
        for j in 0..n_in {
            let xj = x_q[j] as i32;
            if xj == 0 {
                continue;
            }
            nz += 1;
            let xp = (xj + 128) as usize;
            let xm = 256 - xp;
            let col = &w_col[j * n_out..(j + 1) * n_out];
            for i in 0..n_out {
                let wp = col[i] as usize;
                let diff = (self.qsq_b[xp + wp] as i32) - (self.qsq_p[xm + wp] as i32);
                acc[i] = (acc[i] + diff) & 0xFF_FFFF;
            }
        }
        let bias = 16384 * nz;
        acc.into_iter()
            .map(|a| {
                let mut v = a - bias;
                if v >= 0x80_0000 {
                    v -= 0x100_0000;
                }
                v
            })
            .collect()
    }

    pub fn matvec_rescale_raw(
        &self,
        w: QView,
        x_q: &[i8],
        m_x: u8,
        e_x: u8,
        out_q: i32,
        sat_counter: &mut usize,
    ) -> Vec<i16> {
        let QView { w_col, sm, se, n_in, n_out } = w;
        if m_x == 0 {
            return vec![0; n_out];
        }
        let mut acc = vec![0i32; n_out];
        for j in 0..n_in {
            let xj = x_q[j] as i32;
            if xj == 0 {
                continue;
            }
            let col = &w_col[j * n_out..(j + 1) * n_out];
            for i in 0..n_out {
                acc[i] += xj * ((col[i] as i32) - 128);
            }
        }
        let mut out = Vec::with_capacity(n_out);
        for i in 0..n_out {
            let mw = sm[i] as i64;
            let a = acc[i] as i64;
            if mw == 0 || a == 0 {
                out.push(0);
                continue;
            }
            let ew = se[i] as i32;
            let m_comb = ((m_x as i64) * mw + 128) >> 8;
            let shift = (e_x as i32) + ew - 8 - out_q;
            let neg = a < 0;
            let mag = a.abs();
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
            out.push(clamp_i16(val, sat_counter));
        }
        out
    }

    fn matvec_rescale(
        &self,
        m: &QMatrix,
        x_q: &[i8],
        m_x: u8,
        e_x: u8,
        out_q: i32,
        sat_counter: &mut usize,
    ) -> Vec<i16> {
        self.matvec_rescale_raw(m.view(), x_q, m_x, e_x, out_q, sat_counter)
    }

    pub fn rmsnorm_quant(&mut self, x_q11: &[i16], gain_q11: &[i16]) -> (Vec<i8>, u8, u8) {
        let n = x_q11.len();
        let mut max_abs = 0i32;
        for &v in x_q11 {
            let av = (v as i32).abs();
            if av > max_abs {
                max_abs = av;
            }
        }
        if max_abs == 0 {
            return (vec![0; n], 0, 0);
        }
        let mut sh_u = 0i32;
        let mut t = max_abs;
        while t > 127 {
            t >>= 1;
            sh_u += 1;
        }
        while t < 64 && sh_u > -8 {
            t <<= 1;
            sh_u -= 1;
        }
        let mut u = Vec::with_capacity(n);
        let mut ss = 0u32;
        for &v in x_q11 {
            let uv = rshift_round_signed(v as i64, sh_u).clamp(-127, 127) as i32;
            u.push(uv);
            ss += self.sq256[uv.unsigned_abs() as usize] as u32;
        }
        if ss == 0 {
            return (vec![0; n], 0, 0);
        }
        let mut k = 0i32;
        let mut m = ss;
        while m >= 1024 {
            m >>= 2;
            k += 1;
        }
        while m < 256 {
            m <<= 2;
            k -= 1;
        }
        let r = self.rsqrt[(m - 256) as usize] as i64;
        let mut y_q11 = Vec::with_capacity(n);
        for i in 0..n {
            let norm_q11 = rshift_round_signed((u[i] as i64) * r, k + 1);
            let yv = rshift_round_signed(norm_q11 * (gain_q11[i] as i64), 11);
            let before = self.other_sat;
            y_q11.push(clamp_i16(yv, &mut self.other_sat));
            self.norm_clip += self.other_sat - before;
        }
        let output = self.quantize_vec_i16(&y_q11, Q_RES);
        if let Some(profile) = &mut self.norm_profile {
            let energy = x_q11.iter().map(|&x| (f64::from(x) / 2048.0).powi(2)).sum::<f64>() / n as f64;
            profile.count += 1;
            profile.min_energy = Some(profile.min_energy.map_or(energy, |v| v.min(energy)));
            profile.max_energy = profile.max_energy.max(energy);
            for i in 0..n {
                let gain = f64::from(gain_q11[i]) / 2048.0;
                let x = f64::from(x_q11[i]) / 2048.0;
                let byte = f64::from(u[i]);
                let factor = 2f64.powi(k);
                let stages = [
                    x * gain / (energy + 1e-5).sqrt(),
                    x * gain / energy.sqrt(),
                    8.0 * byte * gain / f64::from(ss).sqrt(),
                    8.0 * byte * gain / (f64::from(m).sqrt() * factor),
                    byte * (r as f64) * gain / (2.0 * factor * 2048.0),
                    rshift_round_signed(i64::from(u[i]) * r, k + 1) as f64 * gain / 2048.0,
                    f64::from(y_q11[i]) / 2048.0,
                    f64::from(output.0[i]) * f64::from(output.1) * 2f64.powi(-i32::from(output.2)),
                ];
                for (worst, adjacent) in profile.worst.iter_mut().zip(stages.windows(2)) {
                    *worst = worst.max((adjacent[0] - adjacent[1]).abs());
                }
            }
        }
        output
    }

    pub fn profile_receipt_norms(&mut self, tok: &Tokenizer) -> Result<(), String> {
        self.norm_profile = Some(NormProfile::default());
        for (_, text) in RECEIPT_PROMPTS {
            let ids = tok.encode(text, true, false);
            self.expected_tuples(&ids, 49 - ids.len());
        }
        let p = self.norm_profile.take().unwrap();
        if p.count != 2640 { return Err(format!("unexpected nonzero norm count {}", p.count)); }
        println!("Norm profile ({} nonzero calls), energy {:?}..{}, maximum component differences [epsilon, input bytes, sum mantissa, reciprocal LUT, normalized Q11, gain/clamp, block quantization]: {:?}", p.count, p.min_energy, p.max_energy, p.worst);
        Ok(())
    }

    pub fn rope_inplace(&mut self, vec: &mut [i16], n_heads: usize, pos: usize) {
        let base = pos * 4;
        for h in 0..n_heads {
            let hb = h * 8;
            for p in 0..4 {
                let c = self.rope_cos[base + p] as i64;
                let s = self.rope_sin[base + p] as i64;
                let v0 = vec[hb + 2 * p] as i64;
                let v1 = vec[hb + 2 * p + 1] as i64;
                let n0 = rshift_round_signed(v0 * c - v1 * s, 14);
                let n1 = rshift_round_signed(v0 * s + v1 * c, 14);
                vec[hb + 2 * p] = clamp_i16(n0, &mut self.other_sat);
                vec[hb + 2 * p + 1] = clamp_i16(n1, &mut self.other_sat);
            }
        }
    }

    pub fn softmax_u8(&self, scores_q6: &[i16]) -> Vec<u8> {
        let max_s = *scores_q6.iter().max().unwrap_or(&0) as i32;
        let mut weights = Vec::with_capacity(scores_q6.len());
        let mut z = 0u32;
        for &s in scores_q6 {
            let delta = max_s - (s as i32);
            let w = if delta >= 768 {
                0u32
            } else {
                self.exp_lut[delta as usize] as u32
            };
            weights.push(w);
            z += w;
        }
        if z == 0 {
            return (0..scores_q6.len()).map(|i| if i == 0 { 255 } else { 0 }).collect();
        }
        let half_z = z >> 1;
        weights
            .into_iter()
            .map(|w| ((w * 255 + half_z) / z).min(255) as u8)
            .collect()
    }

    pub fn swiglu_q11(&mut self, hb_q11: &[i16], hb2_q11: &[i16]) -> Vec<i16> {
        let mut max_abs = 0i32;
        for &v in hb_q11 {
            let av = (v as i32).abs();
            if av > max_abs {
                max_abs = av;
            }
        }
        let mut e = 0i32;
        while e < 7 && (max_abs >> (e + 4)) > 127 {
            e += 1;
        }
        let sh = e + 4;
        let lut_base = (e as usize) * 256;
        let mut out = Vec::with_capacity(hb_q11.len());
        for i in 0..hb_q11.len() {
            let h1 = hb_q11[i] as i64;
            let idx_s = rshift_round_signed(h1, sh).clamp(-128, 127) as i8;
            let sig = self.sig_lut[lut_base + (idx_s as u8 as usize)] as i64;
            let silu_q11 = rshift_round_signed(h1 * sig, 8);
            let gated = rshift_round_signed(silu_q11 * (hb2_q11[i] as i64), Q_RES);
            out.push(clamp_i16(gated, &mut self.other_sat));
        }
        out
    }

    pub fn forward(&mut self, token: usize, pos: usize, mut dump_layers: Option<&mut Vec<Vec<i16>>>) -> Vec<i16> {
        let capacity = self.k_cache_m.len() / 5;
        assert!(pos < capacity);
        let mw = self.emb.sm[token] as i64;
        let ew = self.emb.se[token] as i32;
        let shift = ew - Q_RES;
        let mut x = Vec::with_capacity(64);
        for j in 0..64 {
            let qij = (self.emb.w_col[j * 512 + token] as i64) - 128;
            let val = rshift_round_signed(qij * mw, shift);
            x.push(clamp_i16(val, &mut self.residual_sat));
        }
        for &v in &x {
            self.max_abs_res_q11 = self.max_abs_res_q11.max((v as i32).abs());
        }

        for l in 0..5 {
            let rms_att = self.layers[l].rms_att;
            let (xb_q, mx, ex) = self.rmsnorm_quant(&x, &rms_att);
            let mut other_sat = self.other_sat;
            let mut q = self.matvec_rescale(&self.layers[l].wq, &xb_q, mx, ex, Q_QK, &mut other_sat);
            let mut k = self.matvec_rescale(&self.layers[l].wk, &xb_q, mx, ex, Q_QK, &mut other_sat);
            let v = self.matvec_rescale(&self.layers[l].wv, &xb_q, mx, ex, Q_RES, &mut other_sat);
            self.other_sat = other_sat;

            self.rope_inplace(&mut q, 8, pos);
            self.rope_inplace(&mut k, 4, pos);
            for &z in q.iter().chain(k.iter()) {
                self.max_abs_qk_q9 = self.max_abs_qk_q9.max((z as i32).abs());
            }

            let (k_q, mk, ek) = self.quantize_vec_i16(&k, Q_QK);
            let (v_q, mv, ev) = self.quantize_vec_i16(&v, Q_RES);
            let kv_slot = l * capacity + pos;
            self.k_cache_q[kv_slot * 32..(kv_slot + 1) * 32].copy_from_slice(&k_q);
            self.k_cache_m[kv_slot] = mk;
            self.k_cache_e[kv_slot] = ek;
            self.v_cache_q[kv_slot * 32..(kv_slot + 1) * 32].copy_from_slice(&v_q);
            self.v_cache_m[kv_slot] = mv;
            self.v_cache_e[kv_slot] = ev;

            let (q_q, mq, eq) = self.quantize_vec_i16(&q, Q_QK);

            let mut att_out_q11 = [0i16; 64];
            let mut min_ev = 255u8;
            for t in 0..=pos {
                let ts = l * capacity + t;
                if self.v_cache_m[ts] != 0 && self.v_cache_e[ts] < min_ev {
                    min_ev = self.v_cache_e[ts];
                }
            }

            for h in 0..8 {
                let kvh = (h >> 1) * 8;
                let qh_off = h * 8;
                let mut scores_q6 = Vec::with_capacity(pos + 1);
                for t in 0..=pos {
                    let ts = l * capacity + t;
                    let mkt = self.k_cache_m[ts] as i64;
                    if mq == 0 || mkt == 0 {
                        scores_q6.push(0);
                        continue;
                    }
                    let ekt = self.k_cache_e[ts] as i32;
                    let mut dot = 0i64;
                    let kbase = ts * 32 + kvh;
                    for d in 0..8 {
                        dot += (q_q[qh_off + d] as i64) * (self.k_cache_q[kbase + d] as i64);
                    }
                    let m_qk = ((mq as i64) * mkt + 128) >> 8;
                    let m_sc = (m_qk * 181 + 128) >> 8;
                    let sh_sc = (eq as i32) + ekt - 13;
                    let sc_val = rshift_round_signed(dot * m_sc, sh_sc);
                    scores_q6.push(clamp_i16(sc_val, &mut self.other_sat));
                }
                let probs = self.softmax_u8(&scores_q6);
                if min_ev < 255 {
                    let mut acc_v = [0i64; 8];
                    for (t, &prob) in probs.iter().enumerate().take(pos + 1) {
                        let pt = prob as i64;
                        let ts = l * capacity + t;
                        let mvt = self.v_cache_m[ts] as i64;
                        if pt == 0 || mvt == 0 {
                            continue;
                        }
                        let evt = self.v_cache_e[ts];
                        let ediff = (evt as i32) - (min_ev as i32);
                        let pw = if ediff < 16 {
                            ((pt * mvt) + (1i64 << (ediff + 7))) >> (ediff + 8)
                        } else {
                            0
                        };
                        if pw == 0 {
                            continue;
                        }
                        let vbase = ts * 32 + kvh;
                        for (d, sum) in acc_v.iter_mut().enumerate() {
                            *sum += pw * (self.v_cache_q[vbase + d] as i64);
                        }
                    }
                    let sh_v = (min_ev as i32) - Q_RES;
                    for d in 0..8 {
                        att_out_q11[qh_off + d] =
                            clamp_i16(rshift_round_signed(acc_v[d], sh_v), &mut self.other_sat);
                    }
                }
            }

            let (att_q, ma, ea) = self.quantize_vec_i16(&att_out_q11, Q_RES);
            self.total_act_cols += att_q.len() as u64;
            self.zero_act_cols += att_q.iter().filter(|&&v| v == 0).count() as u64;
            let mut other_sat = self.other_sat;
            let wo_out = self.matvec_rescale(&self.layers[l].wo, &att_q, ma, ea, Q_RES, &mut other_sat);
            self.other_sat = other_sat;
            for i in 0..64 {
                x[i] = clamp_i16((x[i] as i64) + (wo_out[i] as i64), &mut self.residual_sat);
                self.max_abs_res_q11 = self.max_abs_res_q11.max((x[i] as i32).abs());
            }

            let rms_ffn = self.layers[l].rms_ffn;
            let (xb_q, mx, ex) = self.rmsnorm_quant(&x, &rms_ffn);
            self.total_act_cols += (xb_q.len() * 2) as u64;
            self.zero_act_cols += (xb_q.iter().filter(|&&v| v == 0).count() * 2) as u64;
            let mut other_sat = self.other_sat;
            let hb = self.matvec_rescale(&self.layers[l].w1, &xb_q, mx, ex, Q_RES, &mut other_sat);
            let hb2 = self.matvec_rescale(&self.layers[l].w3, &xb_q, mx, ex, Q_RES, &mut other_sat);
            self.other_sat = other_sat;
            let gated_q11 = self.swiglu_q11(&hb, &hb2);
            let (g_q, mg, eg) = self.quantize_vec_i16(&gated_q11, Q_RES);
            self.total_act_cols += g_q.len() as u64;
            self.zero_act_cols += g_q.iter().filter(|&&v| v == 0).count() as u64;
            let mut other_sat = self.other_sat;
            let w2_out = self.matvec_rescale(&self.layers[l].w2, &g_q, mg, eg, Q_RES, &mut other_sat);
            self.other_sat = other_sat;
            for i in 0..64 {
                x[i] = clamp_i16((x[i] as i64) + (w2_out[i] as i64), &mut self.residual_sat);
                self.max_abs_res_q11 = self.max_abs_res_q11.max((x[i] as i32).abs());
            }

            if let Some(ref mut dl) = dump_layers {
                dl.push(x.clone());
            }
        }

        let rms_final = self.rms_final;
        let (xf_q, mxf, exf) = self.rmsnorm_quant(&x, &rms_final);
        let mut other_sat = self.other_sat;
        let logits = self.matvec_rescale(&self.emb, &xf_q, mxf, exf, Q_QK, &mut other_sat);
        self.other_sat = other_sat;
        logits
    }

    pub fn sample_next(
        &self,
        logits_q9: &[i16],
        top_k: usize,
        inv_temp_q4: i32,
        mut lfsr_state: u16,
        recent_tokens: &[usize],
        rep_penalty: bool,
    ) -> (usize, u16) {
        let mut work = logits_q9.to_vec();
        if rep_penalty && !recent_tokens.is_empty() {
            let mut seen = [false; 512];
            for &tid in recent_tokens {
                if tid < work.len() && !seen[tid] {
                    seen[tid] = true;
                    let v = work[tid] as i32;
                    if v > 0 {
                        work[tid] = ((v * 213) >> 8) as i16;
                    } else if v < 0 {
                        work[tid] = -((((-v) * 307) >> 8) as i16);
                    }
                }
            }
        }
        if top_k <= 1 {
            let mut best_i = 0usize;
            let mut best_v = work[0];
            for (i, &v) in work.iter().enumerate().skip(1) {
                if v > best_v {
                    best_v = v;
                    best_i = i;
                }
            }
            return (best_i, lfsr_state);
        }
        let k = top_k.min(work.len());
        let mut top_ids = Vec::with_capacity(k);
        let mut top_vals = Vec::with_capacity(k);
        for (i, &v) in work.iter().enumerate() {
            if top_ids.len() < k {
                top_ids.push(i);
                top_vals.push(v);
            } else {
                let mut min_pos = 0usize;
                for j in 1..k {
                    if top_vals[j] < top_vals[min_pos]
                        || (top_vals[j] == top_vals[min_pos] && top_ids[j] > top_ids[min_pos])
                    {
                        min_pos = j;
                    }
                }
                if v > top_vals[min_pos] {
                    top_ids[min_pos] = i;
                    top_vals[min_pos] = v;
                }
            }
        }
        let mut pairs: Vec<(i16, usize)> = top_vals.into_iter().zip(top_ids).collect();
        pairs.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let max_v = pairs[0].0 as i32;
        let mut weights = Vec::with_capacity(k);
        let mut z = 0u32;
        for &(v, _) in &pairs {
            let diff_q9 = max_v - (v as i32);
            let delta_q6 = (diff_q9 * inv_temp_q4 + 64) >> 7;
            let w = if delta_q6 >= 768 {
                0u32
            } else {
                self.exp_lut[delta_q6 as usize] as u32
            };
            weights.push(w);
            z += w;
        }
        lfsr_state = lfsr16_next(lfsr_state);
        if z == 0 {
            return (pairs[0].1, lfsr_state);
        }
        let thresh = (((lfsr_state as u64) * (z as u64)) >> 16) as u32;
        let mut cdf = 0u32;
        for (&(_, tid), &w) in pairs.iter().zip(weights.iter()) {
            cdf += w;
            if thresh < cdf {
                return (tid, lfsr_state);
            }
        }
        (pairs[pairs.len() - 1].1, lfsr_state)
    }

    pub fn apply_dry(work: &mut [i16], history: &[usize], dry_mult_q9: i32, dry_allowed_len: usize) {
        // 1. Integer DRY n-gram suffix penalty (leaves normal single words unpenalized!)
        if dry_allowed_len > 0 && dry_mult_q9 > 0 && history.len() > dry_allowed_len {
            let n = history.len();
            let mut max_match = [0usize; 512];
            for end_idx in (dry_allowed_len - 1)..(n - 1) {
                let mut m = 0usize;
                while m <= end_idx
                    && m < n - 1 - end_idx
                    && history[end_idx - m] == history[n - 1 - m]
                {
                    m += 1;
                }
                if m >= dry_allowed_len {
                    let next_tok = history[end_idx + 1];
                    if next_tok < work.len() && m > max_match[next_tok] {
                        max_match[next_tok] = m;
                    }
                }
            }
            for (tid, &m) in max_match.iter().enumerate() {
                if m >= dry_allowed_len {
                    let shift = (m - dry_allowed_len).min(4);
                    let pen = dry_mult_q9 << shift;
                    work[tid] = ((work[tid] as i32) - pen).clamp(-32768, 32767) as i16;
                }
            }
        }

    }

    /// 2025/2026 SLM Sampler: Exact Q6.9 integer Min-P truncation + DRY n-gram penalty.
    /// Both operations are 100% integer (no float needed on 6502):
    ///   - DRY: scans recent history for suffix matches of length >= dry_allowed_len and
    ///     penalizes only the token that would continue the repeated n-gram.
    ///   - Min-P: keeps candidates within `logit >= max_logit - delta_q9` where
    ///     `delta_q9 = round(-ln(min_p) * 512 * T)`.
    pub fn sample_next_minp_dry(
        &self,
        logits_q9: &[i16],
        min_p: f64,
        inv_temp_q4: i32,
        mut lfsr_state: u16,
        history: &[usize],
        dry: Dry,
    ) -> (usize, u16) {
        let Dry { mult_q9: dry_mult_q9, allowed_len: dry_allowed_len } = dry;
        let mut work = logits_q9.to_vec();

        Self::apply_dry(&mut work, history, dry_mult_q9, dry_allowed_len);

        // 2. Find max logit
        let mut max_v = work[0] as i32;
        let mut best_i = 0usize;
        for (i, &v) in work.iter().enumerate().skip(1) {
            if (v as i32) > max_v {
                max_v = v as i32;
                best_i = i;
            }
        }

        // Greedy + DRY when min_p >= 1.0
        if min_p >= 1.0 {
            return (best_i, lfsr_state);
        }

        // 3. Exact Q6.9 Min-P threshold: logit >= max_v - round(-ln(min_p) * 512 * T)
        let temp = 16.0 / (inv_temp_q4.max(1) as f64);
        let delta_q9 = ((-min_p.clamp(1e-4, 0.9999).ln()) * 512.0 * temp).round() as i32;
        let cutoff = max_v - delta_q9;

        let mut pairs: Vec<(i16, usize)> = work
            .iter()
            .enumerate()
            .filter(|&(_, &v)| (v as i32) >= cutoff)
            .map(|(i, &v)| (v, i))
            .collect();
        pairs.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        if pairs.len() > 16 {
            pairs.truncate(16);
        }

        let mut weights = Vec::with_capacity(pairs.len());
        let mut z = 0u32;
        for &(v, _) in &pairs {
            let diff_q9 = max_v - (v as i32);
            let delta_q6 = (diff_q9 * inv_temp_q4 + 64) >> 7;
            let w = if delta_q6 >= 768 {
                0u32
            } else {
                self.exp_lut[delta_q6 as usize] as u32
            };
            weights.push(w);
            z += w;
        }
        lfsr_state = lfsr16_next(lfsr_state);
        if z == 0 {
            return (pairs[0].1, lfsr_state);
        }
        let thresh = (((lfsr_state as u64) * (z as u64)) >> 16) as u32;
        let mut cdf = 0u32;
        for (&(_, tid), &w) in pairs.iter().zip(weights.iter()) {
            cdf += w;
            if thresh < cdf {
                return (tid, lfsr_state);
            }
        }
        (pairs[pairs.len() - 1].1, lfsr_state)
    }

    pub fn expected_tuples(&mut self, prompt_ids: &[usize], n_gen: usize) -> Vec<(usize, u16, u16)> {
        self.reset_cache();
        let mut seq = prompt_ids.to_vec();
        let mut crc = 0xFFFFu16;
        let mut rows = Vec::new();
        for pos in 0..(prompt_ids.len() + n_gen - 1) {
            let logits = self.forward(seq[pos], pos, None);
            if pos + 1 >= seq.len() {
                let (nxt, _) = self.sample_next(&logits, 1, 16, 0x1234, &[], false);
                seq.push(nxt);
                crc = crc16_update_token(crc, nxt as u16);
                rows.push((pos, nxt as u16, crc));
            }
        }
        rows
    }
}

pub fn run_t3_fidelity_suite(
    model_path: &Path,
    tok_path: &Path,
    tables_dir: &Path,
    steps_per_prompt: usize,
    published: Option<&Path>,
) -> Result<(), String> {
    let tok = Tokenizer::load(tok_path)?;
    let mut f_model = FloatTransformer::load(model_path)?;
    let mut i_model = IntTransformer::load(tables_dir)?;

    let mut total_pos = 0usize;
    let mut top1_matches = 0usize;
    let mut kl_vals = Vec::new();
    let mut max_logit_diff = 0.0f64;
    let mut receipts = Vec::new();
    let mut per_prompt = Vec::new();
    let mut kl_per_prompt = Vec::new();
    // reset_cache clears the per-run counters, so fold them in before every reset.
    let (mut res_sat, mut oth_sat, mut norm_clip, mut peak_res, mut peak_qk) = (0usize, 0usize, 0usize, 0i32, 0i32);
    let mut fold = |m: &IntTransformer| {
        res_sat += m.residual_sat;
        oth_sat += m.other_sat;
        norm_clip += m.norm_clip;
        peak_res = peak_res.max(m.max_abs_res_q11);
        peak_qk = peak_qk.max(m.max_abs_qk_q9);
    };

    for &(name, text) in &RECEIPT_PROMPTS {
        let (start_matches, start_pos, start_kl) = (top1_matches, total_pos, kl_vals.len());
        f_model.reset_cache();
        fold(&i_model);
        i_model.reset_cache();
        let prompt_ids = tok.encode(text, true, false);
        let mut tf_ids = prompt_ids.clone();

        for pos in 0..steps_per_prompt {
            let tid = tf_ids[pos];
            let f_logits = f_model.forward(tid, pos);
            let i_logits_q9 = i_model.forward(tid, pos, None);
            let i_logits_f: Vec<f64> = i_logits_q9
                .iter()
                .map(|&v| (v as f64) / ((1 << Q_QK) as f64))
                .collect();

            let f_top1 = f_logits
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .map(|(i, _)| i)
                .unwrap();
            let i_top1 = i_logits_q9
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(&a.0)))
                .map(|(i, _)| i)
                .unwrap();
            total_pos += 1;
            if f_top1 == i_top1 {
                top1_matches += 1;
            }
            for k in 0..512 {
                let d = ((f_logits[k] as f64) - i_logits_f[k]).abs();
                if d > max_logit_diff {
                    max_logit_diff = d;
                }
            }
            let f64_vec: Vec<f64> = f_logits.iter().map(|&v| v as f64).collect();
            let p_f = softmax_f64(&f64_vec);
            let p_i = softmax_f64(&i_logits_f);
            let kl: f64 = p_f
                .iter()
                .zip(p_i.iter())
                .map(|(&pf, &pi)| pf * ((pf + 1e-12) / (pi + 1e-12)).ln())
                .sum();
            kl_vals.push(kl.max(0.0));

            if pos + 1 >= tf_ids.len() {
                tf_ids.push(f_top1);
            }
        }
        per_prompt.push((top1_matches - start_matches, total_pos - start_pos));
        kl_per_prompt.push(kl_vals[start_kl..].to_vec());

        fold(&i_model);
        i_model.reset_cache();
        f_model.reset_cache();
        let mut free_i = prompt_ids.clone();
        let mut free_f = prompt_ids.clone();
        let mut crc = 0xFFFFu16;
        for pos in 0..steps_per_prompt {
            let i_lg = i_model.forward(free_i[pos], pos, None);
            if pos + 1 >= free_i.len() {
                let (nxt, _) = i_model.sample_next(&i_lg, 1, 16, 0x1234, &[], false);
                free_i.push(nxt);
                crc = crc16_update_token(crc, nxt as u16);
            }
            let f_lg = f_model.forward(free_f[pos], pos);
            if pos + 1 >= free_f.len() {
                let nxt = f_lg
                    .iter()
                    .enumerate()
                    .max_by(|a, b| a.1.total_cmp(b.1))
                    .map(|(i, _)| i)
                    .unwrap();
                free_f.push(nxt);
            }
        }
        let gen_i = &free_i[prompt_ids.len()..];
        let gen_f = &free_f[prompt_ids.len()..];
        let mut pm = 0usize;
        for (a, b) in gen_i.iter().zip(gen_f.iter()) {
            if a == b {
                pm += 1;
            } else {
                break;
            }
        }
        receipts.push((name, crc, pm, gen_i.len(), tok.decode_ids(&free_i)));
    }

    fold(&i_model);
    let top1_pct = (top1_matches as f64) * 100.0 / (total_pos as f64);
    let kl_mean = kl_vals.iter().sum::<f64>() / (kl_vals.len() as f64);
    let kl_max = kl_vals.iter().copied().fold(0.0f64, f64::max);

    println!(
        "T3 Fidelity Results ({} teacher-forced positions across 5 prompts, pure Rust):",
        total_pos
    );
    println!(
        "  Top-1 agreement:   {}/{} ({:.2}%)  [gate >= 92.0%]",
        top1_matches, total_pos, top1_pct
    );
    let (w_lo, w_hi) = crate::stats::wilson(top1_matches, total_pos, crate::stats::Z95);
    let (b_lo, b_hi) = crate::stats::cluster_bootstrap(&per_prompt, 10_000, 0x7433);
    println!(
        "  Top-1 95% interval: {:.2}% to {:.2}% (Wilson, positions independent); {:.2}% to {:.2}% (bootstrap over {} prompts)",
        100.0 * w_lo, 100.0 * w_hi, 100.0 * b_lo, 100.0 * b_hi, per_prompt.len()
    );
    println!("  KL mean:           {:.6} nats  [gate <= 0.050]", kl_mean);
    let (k_lo, k_hi) = crate::stats::cluster_bootstrap_mean(&kl_per_prompt, 10_000, 0x7433);
    println!("  KL mean 95% interval: {:.6} to {:.6} nats (bootstrap over prompts)", k_lo, k_hi);
    println!("  KL max:            {:.6} nats  [gate <= 0.500]", kl_max);
    println!("  Max logit diff:    {:.4}", max_logit_diff);
    println!("  Residual sat cnt:  {res_sat}  [gate == 0, all prompts, teacher-forced and free-running]");
    println!(
        "  Other sat cnt:     {oth_sat} ({norm_clip} RMSNorm output clamps after the gain, {} elsewhere)  [gate elsewhere == 0]",
        oth_sat - norm_clip
    );
    println!(
        "  Peak residual:     {:.4} (Q4.11 max 16.0) | peak Q/K after RoPE: {:.4} (Q6.9 max 64.0)",
        f64::from(peak_res) / 2048.0,
        f64::from(peak_qk) / 512.0
    );
    for (name, crc, pm, total, txt) in receipts {
        println!(
            "  [{}] CRC=0x{:04X} free-match={}/{} | '{}'",
            name,
            crc,
            pm,
            total,
            txt.chars().take(90).collect::<String>()
        );
    }

    if top1_pct < 92.0 {
        return Err(format!("T3 top-1 gate failed: {:.2}% < 92.0%", top1_pct));
    }
    if kl_mean > 0.05 {
        return Err(format!("T3 mean KL gate failed: {:.6} > 0.05", kl_mean));
    }
    if kl_max > 0.50 {
        return Err(format!("T3 max KL gate failed: {:.6} > 0.50", kl_max));
    }
    if res_sat != 0 {
        return Err(format!("T3 residual saturation gate failed: {res_sat}"));
    }
    if oth_sat != norm_clip {
        return Err(format!("T3 saturation gate failed: {} outside the RMSNorm output clamp", oth_sat - norm_clip));
    }
    if let Some(root) = published {
        let readme = std::fs::read_to_string(root.join("README.md")).map_err(|e| e.to_string())?;
        crate::eval_rigor::check_t3_row(&readme, top1_matches, total_pos, kl_mean, res_sat)?;
    }
    println!("T3 FIDELITY GATE PASSED (pure Rust)!");
    Ok(())
}

#[cfg(test)]
mod quantize_tests {
    use super::*;

    /// docs/math.md 2.2 from the emitted scale alone: q = clamp(round(v / t), -127, 127) with
    /// t = m * 2^-e in real units, v in Q(q_bits), ties away from zero, in exact integers.
    fn exact_rule(v: i16, m: u8, e: u8, q_bits: i32) -> i8 {
        if m == 0 {
            return 0;
        }
        let d = i32::from(e) - q_bits;
        let a = i128::from(v).abs();
        let (num, den) = if d >= 0 { (a << d, i128::from(m)) } else { (a, i128::from(m) << -d) };
        let q = ((2 * num + den) / (2 * den)).min(127) as i8;
        if v < 0 { -q } else { q }
    }

    #[test]
    fn block_quantizer_rounds_once_for_every_scale_and_magnitude() {
        let table = scale_m128_table();
        let (mut ties, mut clamps) = (0usize, 0usize);
        // Every block maximum 1..=32768 fixes (sh, nm); each check covers every magnitude
        // up to that maximum on the largest maximum of each (sh, nm) pair, both signs.
        let mut tops: Vec<i32> = Vec::new();
        for max_abs in 1..=32768i32 {
            let next = max_abs + 1;
            let norm = |x: i32| {
                let (mut n, mut sh) = (x, 0);
                while n >= 256 { n >>= 1; sh += 1; }
                while n < 128 { n <<= 1; sh -= 1; }
                (n, sh)
            };
            if max_abs == 32768 || norm(max_abs) != norm(next) {
                tops.push(max_abs);
            }
        }
        // 255 maxima below 256 (sh <= 0), 128 per shift 1..=7 and 32768 alone at sh 8.
        assert_eq!(tops.len(), 255 + 7 * 128 + 1);
        for &max_abs in &tops {
            for q_bits in [9, 11] {
                let mut v: Vec<i16> = (0..=max_abs).flat_map(|a| [a, -a]).map(|x| x.clamp(-32768, 32767) as i16).collect();
                if max_abs == 32768 {
                    v.push(i16::MIN);
                }
                let (q, m, e) = quantize_block(&table, &v, q_bits);
                for (&x, &got) in v.iter().zip(&q) {
                    assert_eq!(got, exact_rule(x, m, e, q_bits), "v {x} max {max_abs} Q{q_bits}");
                    let d = i32::from(e) - q_bits;
                    let a = i128::from(x).abs();
                    let (num, den) = if d >= 0 { (a << d, i128::from(m)) } else { (a, i128::from(m) << -d) };
                    if (2 * num) % (2 * den) == den {
                        ties += 1;
                    }
                    if 2 * num >= 255 * den {
                        clamps += 1;
                    }
                }
            }
        }
        assert!(ties > 0 && clamps > 0, "ties {ties} clamps {clamps}");
    }
}
