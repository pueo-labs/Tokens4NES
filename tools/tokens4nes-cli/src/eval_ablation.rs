//! Stage ablation on the frozen 300-story stream (#54).
//!
//! One host transformer runs every arithmetic stage either in float64 or with the
//! cartridge integer rule, chosen per stage. With every stage on, its logits must equal
//! the bit-exact `CorpusOracle` at every position; the run fails otherwise. Each row is
//! scored against the float32 reference with the same metric code as `corpus_eval`.
use crate::corpus_eval::frozen_stream;
use crate::ref_model::{
    rshift_round_signed, softmax_f64, CorpusOracle, FloatTransformer, IntTransformer, QMatrix, Tokenizer, Q_QK,
    Q_RES,
};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

pub const STAGE_LETTERS: [char; 8] = ['W', 'A', 'Q', 'N', 'S', 'F', 'R', 'L'];
const STAGE_NAMES: [&str; 8] = [
    "int8 weights and Q11 gains",
    "int8 activations at matvec inputs and KV cache",
    "Q-format accumulators and rescale rounding",
    "integer RMSNorm",
    "integer softmax and attention",
    "integer SiLU and SwiGLU",
    "Q14 RoPE tables",
    "Q9 logits",
];

/// Which stages follow the cartridge integer rule. Bits 0 to 7 follow `STAGE_LETTERS`.
/// Bits 8 and 9 pick the activation quantizer used when A is on and Q is off: 0 float
/// absmax, 1 float absmax on the Q grid, 2 one rounding at the cart block scale,
/// 3 the cart block quantizer itself. With Q on the cart quantizer always runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stages(pub u16);

impl Stages {
    pub const NONE: Stages = Stages(0);
    pub const CART: Stages = Stages(0xFF);
    fn quantizer(self) -> u16 {
        (self.0 >> 8) & 3
    }
    fn has(self, letter: char) -> bool {
        let i = STAGE_LETTERS.iter().position(|&c| c == letter).expect("stage letter");
        self.0 & (1 << i) != 0
    }
    pub fn label(self) -> String {
        if self == Stages::NONE {
            return "none".into();
        }
        STAGE_LETTERS
            .iter()
            .enumerate()
            .filter(|(i, _)| self.0 & (1 << i) != 0)
            .map(|(_, c)| *c)
            .collect::<String>()
            + ["", "/grid", "/single", "/cart"][self.quantizer() as usize]
    }
}

/// The rows of the study: cumulative walk, cart minus one stage, one stage alone, and
/// the W+A row with each activation quantizer.
pub fn study_rows() -> Vec<(String, Stages)> {
    let mut rows = vec![("float64 host, no integer stage".to_string(), Stages::NONE)];
    let mut acc = 0u16;
    for (i, name) in STAGE_NAMES.iter().enumerate() {
        acc |= 1 << i;
        rows.push((format!("cumulative +{} {}", STAGE_LETTERS[i], name), Stages(acc)));
    }
    for (i, name) in STAGE_NAMES.iter().enumerate() {
        rows.push((format!("cart minus {} {}", STAGE_LETTERS[i], name), Stages(0xFF & !(1 << i))));
    }
    for (i, name) in STAGE_NAMES.iter().enumerate().skip(1) {
        rows.push((format!("only {} {}", STAGE_LETTERS[i], name), Stages(1 << i)));
    }
    for (v, name) in ["float absmax on the Q grid", "one rounding at the cart block scale", "cart block quantizer"].iter().enumerate() {
        rows.push((format!("W+A, activation quantizer: {name}"), Stages(3 | ((v as u16 + 1) << 8))));
    }
    rows
}

/// Round a real value to a signed 16-bit fixed-point grid, counting clamps.
pub fn to_grid(v: f64, q: i32, sat: &mut usize) -> i16 {
    let r = (v * f64::from(1u32 << q)).round();
    if r > 32767.0 {
        *sat += 1;
        32767
    } else if r < -32768.0 {
        *sat += 1;
        -32768
    } else {
        r as i16
    }
}

/// The docs/math.md 2.2 rule `q = clamp(round(v / t))` with the cart block scale `t = m_x * 2^-e_x`,
/// rounded once, returned dequantized in real units.
pub fn single_rounding(int: &IntTransformer, xi: &[i16], q: i32) -> Vec<f64> {
    let (_, m, e) = int.quantize_vec_i16(xi, q);
    if m == 0 {
        return vec![0.0; xi.len()];
    }
    let t = f64::from(m) * 2f64.powi(-i32::from(e)) * f64::from(1u32 << q);
    let one = f64::from(1u32 << q);
    xi.iter().map(|&v| (f64::from(v) / t).round().clamp(-127.0, 127.0) * t / one).collect()
}

/// Symmetric per-vector absmax int8 quantization in float, the usual NumPy rule.
pub fn absmax_int8(x: &[f64]) -> Vec<f64> {
    let m = x.iter().fold(0.0f64, |a, &v| a.max(v.abs()));
    if m == 0.0 {
        return vec![0.0; x.len()];
    }
    let s = m / 127.0;
    x.iter().map(|&v| (v / s).round().clamp(-127.0, 127.0) * s).collect()
}

fn dequant(m: &QMatrix) -> Vec<f64> {
    let mut d = vec![0.0; m.n_in * m.n_out];
    for i in 0..m.n_out {
        let s = f64::from(m.sm[i]) * 2f64.powi(-i32::from(m.se[i]));
        for j in 0..m.n_in {
            d[i * m.n_in + j] = (f64::from(m.w_col[j * m.n_out + i]) - 128.0) * s;
        }
    }
    d
}

struct Mat {
    n_in: usize,
    n_out: usize,
    f: Vec<f64>,
    d: Vec<f64>,
}

struct LayerW {
    m: [Mat; 7], // wq wk wv wo w1 w3 w2
    rms_att_f: Vec<f64>,
    rms_ffn_f: Vec<f64>,
}

/// Weights in float, dequantized int8, and the packed integer model.
pub struct Shared {
    int: IntTransformer,
    emb: Mat,
    layers: Vec<LayerW>,
    rms_final_f: Vec<f64>,
}

impl Shared {
    pub fn load(model: &Path, tables: &Path) -> Result<Self, String> {
        let f = FloatTransformer::load(model)?;
        let int = CorpusOracle::load(tables, true)?.into_inner();
        let fv = |v: &[f32]| v.iter().map(|&x| f64::from(x)).collect::<Vec<f64>>();
        let mk = |fw: &[f32], q: &QMatrix| Mat { n_in: q.n_in, n_out: q.n_out, f: fv(fw), d: dequant(q) };
        let emb = mk(&f.emb, &int.emb);
        let mut layers = Vec::new();
        for l in 0..5 {
            let il = &int.layers[l];
            let s = |w: &[f32], n: usize| w[l * n..(l + 1) * n].to_vec();
            layers.push(LayerW {
                m: [
                    mk(&s(&f.wq, 4096), &il.wq),
                    mk(&s(&f.wk, 2048), &il.wk),
                    mk(&s(&f.wv, 2048), &il.wv),
                    mk(&s(&f.wo, 4096), &il.wo),
                    mk(&s(&f.w1, 11008), &il.w1),
                    mk(&s(&f.w3, 11008), &il.w3),
                    mk(&s(&f.w2, 11008), &il.w2),
                ],
                rms_att_f: fv(&s(&f.rms_att, 64)),
                rms_ffn_f: fv(&s(&f.rms_ffn, 64)),
            });
        }
        Ok(Self { emb, layers, rms_final_f: fv(&f.rms_final), int })
    }

    fn qmat(&self, l: usize, k: usize) -> &QMatrix {
        let il = &self.int.layers[l];
        [&il.wq, &il.wk, &il.wv, &il.wo, &il.w1, &il.w3, &il.w2][k]
    }
}

/// A quantized matvec input: dequantized values, plus the exact cart form when available.
struct QIn {
    deq: Vec<f64>,
    exact: Option<(Vec<i8>, u8, u8)>,
}

pub struct Hybrid<'a> {
    w: &'a Shared,
    st: Stages,
    cap: usize,
    kf: Vec<f64>,
    vf: Vec<f64>,
    kq: Vec<i8>,
    vq: Vec<i8>,
    km: Vec<u8>,
    ke: Vec<u8>,
    vm: Vec<u8>,
    ve: Vec<u8>,
    pub residual_sat: usize,
    pub other_sat: usize,
}

impl<'a> Hybrid<'a> {
    pub fn new(w: &'a Shared, st: Stages, cap: usize) -> Self {
        Self {
            w,
            st,
            cap,
            kf: vec![0.0; 5 * cap * 32],
            vf: vec![0.0; 5 * cap * 32],
            kq: vec![0; 5 * cap * 32],
            vq: vec![0; 5 * cap * 32],
            km: vec![0; 5 * cap],
            ke: vec![0; 5 * cap],
            vm: vec![0; 5 * cap],
            ve: vec![0; 5 * cap],
            residual_sat: 0,
            other_sat: 0,
        }
    }

    fn exact_q(&self) -> bool {
        self.st.has('A') && self.st.has('Q')
    }

    fn grid(&mut self, x: &mut [f64], q: i32) {
        for v in x.iter_mut() {
            *v = f64::from(to_grid(*v, q, &mut self.other_sat)) / f64::from(1u32 << q);
        }
    }

    fn quant_input(&mut self, x: &[f64], q: i32) -> QIn {
        if !self.st.has('A') {
            return QIn { deq: x.to_vec(), exact: None };
        }
        if !self.st.has('Q') {
            let quantizer = self.st.quantizer();
            if quantizer == 0 {
                return QIn { deq: absmax_int8(x), exact: None };
            }
            let mut unused = 0usize;
            let xi: Vec<i16> = x.iter().map(|&v| to_grid(v, q, &mut unused)).collect();
            let one = f64::from(1u32 << q);
            let deq = match quantizer {
                1 => absmax_int8(&xi.iter().map(|&v| f64::from(v) / one).collect::<Vec<_>>()),
                2 => single_rounding(&self.w.int, &xi, q),
                _ => {
                    let (xq, m, e) = self.w.int.quantize_vec_i16(&xi, q);
                    let s = f64::from(m) * 2f64.powi(-i32::from(e));
                    xq.iter().map(|&v| f64::from(v) * s).collect()
                }
            };
            return QIn { deq, exact: None };
        }
        let xi: Vec<i16> = x.iter().map(|&v| to_grid(v, q, &mut self.other_sat)).collect();
        let (xq, m, e) = self.w.int.quantize_vec_i16(&xi, q);
        let s = f64::from(m) * 2f64.powi(-i32::from(e));
        QIn { deq: xq.iter().map(|&v| f64::from(v) * s).collect(), exact: Some((xq, m, e)) }
    }

    /// `qm` is the packed matrix for the exact path; `round` selects a Q-format output.
    fn matvec(&mut self, mat: &Mat, qm: &QMatrix, x: &QIn, out_q: i32, round: bool) -> Vec<f64> {
        if let (true, true, Some((xq, m, e))) = (round && self.exact_q(), self.st.has('W'), &x.exact) {
            let mut sat = self.other_sat;
            let o = self.w.int.matvec_rescale_raw(qm.view(), xq, *m, *e, out_q, &mut sat);
            self.other_sat = sat;
            return o.into_iter().map(|v| f64::from(v) / f64::from(1u32 << out_q)).collect();
        }
        let w = if self.st.has('W') { &mat.d } else { &mat.f };
        let mut out: Vec<f64> = (0..mat.n_out)
            .map(|r| w[r * mat.n_in..(r + 1) * mat.n_in].iter().zip(&x.deq).map(|(a, b)| a * b).sum())
            .collect();
        if round {
            self.grid(&mut out, out_q);
        }
        out
    }

    fn rmsnorm(&mut self, x: &[f64], gain_f: &[f64], gain_q: &[i16]) -> Vec<f64> {
        if self.st.has('N') {
            let xi: Vec<i16> = x.iter().map(|&v| to_grid(v, Q_RES, &mut self.other_sat)).collect();
            return int_rmsnorm_q11(&self.w.int, &xi, gain_q, &mut self.other_sat)
                .into_iter()
                .map(|v| f64::from(v) / 2048.0)
                .collect();
        }
        let g: Vec<f64> = if self.st.has('W') {
            gain_q.iter().map(|&v| f64::from(v) / 2048.0).collect()
        } else {
            gain_f.to_vec()
        };
        let ss = x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64;
        let inv = 1.0 / (ss + 1e-5).sqrt();
        let mut y: Vec<f64> = x.iter().zip(&g).map(|(a, b)| a * inv * b).collect();
        if self.st.has('Q') {
            self.grid(&mut y, Q_RES);
        }
        y
    }

    fn rope(&mut self, v: &mut [f64], heads: usize, pos: usize) {
        let int = &self.w.int;
        for h in 0..heads {
            for p in 0..4 {
                let (a, b) = (h * 8 + 2 * p, h * 8 + 2 * p + 1);
                if self.st.has('R') {
                    let (c, s) = (int.rope_cos[pos * 4 + p], int.rope_sin[pos * 4 + p]);
                    if self.st.has('Q') {
                        let mut sat = self.other_sat;
                        let v0 = i64::from(to_grid(v[a], Q_QK, &mut sat));
                        let v1 = i64::from(to_grid(v[b], Q_QK, &mut sat));
                        let (c, s) = (i64::from(c), i64::from(s));
                        let n0 = rshift_round_signed(v0 * c - v1 * s, 14);
                        let n1 = rshift_round_signed(v0 * s + v1 * c, 14);
                        v[a] = f64::from(crate::ref_model::clamp_i16(n0, &mut sat)) / 512.0;
                        v[b] = f64::from(crate::ref_model::clamp_i16(n1, &mut sat)) / 512.0;
                        self.other_sat = sat;
                    } else {
                        let (c, s) = (f64::from(c) / 16384.0, f64::from(s) / 16384.0);
                        let (v0, v1) = (v[a], v[b]);
                        v[a] = v0 * c - v1 * s;
                        v[b] = v0 * s + v1 * c;
                    }
                } else {
                    let freq = 1.0f64 / 10000.0f64.powf((2 * p) as f64 / 8.0);
                    let (c, s) = ((pos as f64 * freq).cos(), (pos as f64 * freq).sin());
                    let (v0, v1) = (v[a], v[b]);
                    v[a] = v0 * c - v1 * s;
                    v[b] = v0 * s + v1 * c;
                }
            }
        }
        if !self.st.has('R') && self.st.has('Q') {
            self.grid(v, Q_QK);
        }
    }

    fn residual_add(&mut self, x: &mut [f64], o: &[f64]) {
        for (a, b) in x.iter_mut().zip(o) {
            *a += b;
            if self.st.has('Q') {
                *a = f64::from(to_grid(*a, Q_RES, &mut self.residual_sat)) / 2048.0;
            } else if (*a * 2048.0).round().abs() > 32767.0 {
                self.residual_sat += 1;
            }
        }
    }

    pub fn forward(&mut self, token: usize, pos: usize) -> Vec<f64> {
        assert!(pos < self.cap);
        let w = self.w;
        let mut x: Vec<f64> = if self.st.has('W') && self.st.has('Q') {
            let (mw, ew) = (i64::from(w.int.emb.sm[token]), i32::from(w.int.emb.se[token]));
            (0..64)
                .map(|j| {
                    let q = i64::from(w.int.emb.w_col[j * 512 + token]) - 128;
                    let v = rshift_round_signed(q * mw, ew - Q_RES);
                    f64::from(crate::ref_model::clamp_i16(v, &mut self.residual_sat)) / 2048.0
                })
                .collect()
        } else {
            let src = if self.st.has('W') { &w.emb.d } else { &w.emb.f };
            let mut x = src[token * 64..(token + 1) * 64].to_vec();
            self.residual_add(&mut x, &[0.0; 64]);
            x
        };
        for l in 0..5 {
            let lw = &w.layers[l];
            let il = &w.int.layers[l];
            let xb = self.rmsnorm(&x, &lw.rms_att_f, &il.rms_att);
            let xin = self.quant_input(&xb, Q_RES);
            let mut q = self.matvec(&lw.m[0], w.qmat(l, 0), &xin, Q_QK, self.st.has('Q'));
            let mut k = self.matvec(&lw.m[1], w.qmat(l, 1), &xin, Q_QK, self.st.has('Q'));
            let v = self.matvec(&lw.m[2], w.qmat(l, 2), &xin, Q_RES, self.st.has('Q'));
            self.rope(&mut q, 8, pos);
            self.rope(&mut k, 4, pos);
            let slot = l * self.cap + pos;
            let kin = self.quant_input(&k, Q_QK);
            let vin = self.quant_input(&v, Q_RES);
            self.kf[slot * 32..(slot + 1) * 32].copy_from_slice(&kin.deq);
            self.vf[slot * 32..(slot + 1) * 32].copy_from_slice(&vin.deq);
            if let (Some((kq, mk, ek)), Some((vq, mv, ev))) = (&kin.exact, &vin.exact) {
                self.kq[slot * 32..(slot + 1) * 32].copy_from_slice(kq);
                self.vq[slot * 32..(slot + 1) * 32].copy_from_slice(vq);
                (self.km[slot], self.ke[slot], self.vm[slot], self.ve[slot]) = (*mk, *ek, *mv, *ev);
            }
            let qin = self.quant_input(&q, Q_QK);
            let att = self.attention(l, pos, &qin);
            let ain = self.quant_input(&att, Q_RES);
            let o = self.matvec(&lw.m[3], w.qmat(l, 3), &ain, Q_RES, self.st.has('Q'));
            self.residual_add(&mut x, &o);

            let xb = self.rmsnorm(&x, &lw.rms_ffn_f, &il.rms_ffn);
            let xin = self.quant_input(&xb, Q_RES);
            let hb = self.matvec(&lw.m[4], w.qmat(l, 4), &xin, Q_RES, self.st.has('Q'));
            let hb2 = self.matvec(&lw.m[5], w.qmat(l, 5), &xin, Q_RES, self.st.has('Q'));
            let gated: Vec<f64> = if self.st.has('F') {
                let mut sat = self.other_sat;
                let a: Vec<i16> = hb.iter().map(|&v| to_grid(v, Q_RES, &mut sat)).collect();
                let b: Vec<i16> = hb2.iter().map(|&v| to_grid(v, Q_RES, &mut sat)).collect();
                let g = int_swiglu_q11(&w.int, &a, &b, &mut sat);
                self.other_sat = sat;
                g.into_iter().map(|v| f64::from(v) / 2048.0).collect()
            } else {
                let mut g: Vec<f64> = hb.iter().zip(&hb2).map(|(&a, &b)| a / (1.0 + (-a).exp()) * b).collect();
                if self.st.has('Q') {
                    self.grid(&mut g, Q_RES);
                }
                g
            };
            let gin = self.quant_input(&gated, Q_RES);
            let o = self.matvec(&lw.m[6], w.qmat(l, 6), &gin, Q_RES, self.st.has('Q'));
            self.residual_add(&mut x, &o);
        }
        let xf = self.rmsnorm(&x, &w.rms_final_f, &w.int.rms_final);
        let xin = self.quant_input(&xf, Q_RES);
        // The classifier output follows L alone; Q covers every other matvec.
        self.matvec(&w.emb, &w.int.emb, &xin, Q_QK, self.st.has('L'))
    }

    fn attention(&mut self, l: usize, pos: usize, qin: &QIn) -> Vec<f64> {
        let int = &self.w.int;
        let exact = self.exact_q() && self.st.has('S');
        let mut out = vec![0.0f64; 64];
        let mut min_ev = 255u8;
        if exact {
            for t in 0..=pos {
                let ts = l * self.cap + t;
                if self.vm[ts] != 0 && self.ve[ts] < min_ev {
                    min_ev = self.ve[ts];
                }
            }
        }
        for h in 0..8 {
            let kvh = (h >> 1) * 8;
            let qo = h * 8;
            if self.st.has('S') {
                let mut scores = Vec::with_capacity(pos + 1);
                for t in 0..=pos {
                    let ts = l * self.cap + t;
                    if exact {
                        let (q_q, mq, eq) = qin.exact.as_ref().unwrap();
                        let mkt = i64::from(self.km[ts]);
                        if *mq == 0 || mkt == 0 {
                            scores.push(0);
                            continue;
                        }
                        let dot: i64 = (0..8)
                            .map(|d| i64::from(q_q[qo + d]) * i64::from(self.kq[ts * 32 + kvh + d]))
                            .sum();
                        let m_qk = (i64::from(*mq) * mkt + 128) >> 8;
                        let m_sc = (m_qk * 181 + 128) >> 8;
                        let sh = i32::from(*eq) + i32::from(self.ke[ts]) - 13;
                        scores.push(crate::ref_model::clamp_i16(rshift_round_signed(dot * m_sc, sh), &mut self.other_sat));
                    } else {
                        let s: f64 = (0..8).map(|d| qin.deq[qo + d] * self.kf[ts * 32 + kvh + d]).sum();
                        scores.push(to_grid(s / 8f64.sqrt(), 6, &mut self.other_sat));
                    }
                }
                let probs = int.softmax_u8(&scores);
                if exact {
                    if min_ev < 255 {
                        let mut acc = [0i64; 8];
                        for (t, &prob) in probs.iter().enumerate().take(pos + 1) {
                            let ts = l * self.cap + t;
                            let (pt, mvt) = (i64::from(prob), i64::from(self.vm[ts]));
                            if pt == 0 || mvt == 0 {
                                continue;
                            }
                            let ediff = i32::from(self.ve[ts]) - i32::from(min_ev);
                            let pw = if ediff < 16 { ((pt * mvt) + (1i64 << (ediff + 7))) >> (ediff + 8) } else { 0 };
                            if pw == 0 {
                                continue;
                            }
                            for (d, sum) in acc.iter_mut().enumerate() {
                                *sum += pw * i64::from(self.vq[ts * 32 + kvh + d]);
                            }
                        }
                        let sh = i32::from(min_ev) - Q_RES;
                        for d in 0..8 {
                            let v = crate::ref_model::clamp_i16(rshift_round_signed(acc[d], sh), &mut self.other_sat);
                            out[qo + d] = f64::from(v) / 2048.0;
                        }
                    }
                } else {
                    for (t, &prob) in probs.iter().enumerate().take(pos + 1) {
                        let p = f64::from(prob) / 255.0;
                        let vo = (l * self.cap + t) * 32 + kvh;
                        for d in 0..8 {
                            out[qo + d] += p * self.vf[vo + d];
                        }
                    }
                }
            } else {
                let scores: Vec<f64> = (0..=pos)
                    .map(|t| {
                        let ko = (l * self.cap + t) * 32 + kvh;
                        (0..8).map(|d| qin.deq[qo + d] * self.kf[ko + d]).sum::<f64>() / 8f64.sqrt()
                    })
                    .collect();
                let probs = softmax_f64(&scores);
                for (t, &p) in probs.iter().enumerate().take(pos + 1) {
                    let vo = (l * self.cap + t) * 32 + kvh;
                    for d in 0..8 {
                        out[qo + d] += p * self.vf[vo + d];
                    }
                }
            }
        }
        if self.st.has('Q') && !exact {
            self.grid(&mut out, Q_RES);
        }
        out
    }
}

/// The normalization half of `IntTransformer::rmsnorm_quant`, without the block quantizer.
pub fn int_rmsnorm_q11(int: &IntTransformer, x: &[i16], gain: &[i16], sat: &mut usize) -> Vec<i16> {
    let n = x.len();
    let max_abs = x.iter().map(|&v| i32::from(v).abs()).max().unwrap_or(0);
    if max_abs == 0 {
        return vec![0; n];
    }
    let (mut sh, mut t) = (0i32, max_abs);
    while t > 127 {
        t >>= 1;
        sh += 1;
    }
    while t < 64 && sh > -8 {
        t <<= 1;
        sh -= 1;
    }
    let u: Vec<i64> = x.iter().map(|&v| rshift_round_signed(i64::from(v), sh).clamp(-127, 127)).collect();
    let ss: u32 = u.iter().map(|&v| u32::from(int.sq256[v.unsigned_abs() as usize])).sum();
    if ss == 0 {
        return vec![0; n];
    }
    let (mut k, mut m) = (0i32, ss);
    while m >= 1024 {
        m >>= 2;
        k += 1;
    }
    while m < 256 {
        m <<= 2;
        k -= 1;
    }
    let r = i64::from(int.rsqrt[(m - 256) as usize]);
    (0..n)
        .map(|i| {
            let norm = rshift_round_signed(u[i] * r, k + 1);
            crate::ref_model::clamp_i16(rshift_round_signed(norm * i64::from(gain[i]), 11), sat)
        })
        .collect()
}

/// `IntTransformer::swiglu_q11` with an external saturation counter.
pub fn int_swiglu_q11(int: &IntTransformer, hb: &[i16], hb2: &[i16], sat: &mut usize) -> Vec<i16> {
    let max_abs = hb.iter().map(|&v| i32::from(v).abs()).max().unwrap_or(0);
    let mut e = 0i32;
    while e < 7 && (max_abs >> (e + 4)) > 127 {
        e += 1;
    }
    hb.iter()
        .zip(hb2)
        .map(|(&a, &b)| {
            let h1 = i64::from(a);
            let idx = rshift_round_signed(h1, e + 4).clamp(-128, 127) as i8;
            let sig = i64::from(int.sig_lut[(e as usize) * 256 + (idx as u8 as usize)]);
            let silu = rshift_round_signed(h1 * sig, 8);
            crate::ref_model::clamp_i16(rshift_round_signed(silu * i64::from(b), Q_RES), sat)
        })
        .collect()
}

/// Index of the largest value, ties to the lowest index.
pub fn argmax_low(v: &[f64]) -> usize {
    (0..v.len()).max_by(|&a, &b| v[a].total_cmp(&v[b]).then(b.cmp(&a))).unwrap()
}

/// Rank of `best` in `v` with ties broken toward the lowest index (0 means top).
pub fn rank_low(v: &[f64], best: usize) -> usize {
    (0..v.len()).filter(|&x| v[x] > v[best] || (v[x] == v[best] && x < best)).count()
}

/// Rank with ties broken toward the highest index.
pub fn rank_high(v: &[f64], best: usize) -> usize {
    (0..v.len()).filter(|&x| v[x] > v[best] || (v[x] == v[best] && x > best)).count()
}

/// Forward KL(p || q) in nats.
pub fn kl(p: &[f64], q: &[f64]) -> f64 {
    p.iter().zip(q).map(|(&a, &b)| if a == 0.0 { 0.0 } else { a * (a / b).ln() }).sum()
}

/// Per-story sums: top1, top5, kl, bits, top1 ties high, top1 ties any, reverse kl,
/// stage argmax hits target, top1 and kl after the first prediction, saturations.

#[derive(Clone, Default)]
struct StorySums {
    v: [f64; 12],
}

struct StoryResult {
    positions: usize,
    bytes: usize,
    bits_f: f64,
    float_hits_target: usize,
    rows: Vec<StorySums>,
}

fn run_story(shared: &Shared, oracle: &mut CorpusOracle, float: &mut FloatTransformer, rows: &[Stages], ids: &[usize], bytes: usize) -> Result<StoryResult, String> {
    let cap = ids.len();
    let mut models: Vec<Hybrid> = rows.iter().map(|&s| Hybrid::new(shared, s, cap)).collect();
    let mut sums = vec![StorySums::default(); rows.len()];
    let (mut bits_f, mut float_hits) = (0.0, 0usize);
    float.reset_cache();
    for (pos, pair) in ids.windows(2).enumerate() {
        let f = float.forward(pair[0], pos);
        let fv: Vec<f64> = f.iter().map(|&x| f64::from(x)).collect();
        let pf = softmax_f64(&fv);
        bits_f -= pf[pair[1]].log2();
        let best = argmax_low(&fv);
        float_hits += usize::from(best == pair[1]);
        let (oracle_logits, _) = oracle.step(pair[0], pos);
        for (r, m) in models.iter_mut().enumerate() {
            let li = m.forward(pair[0], pos);
            if rows[r] == Stages::CART {
                let same = li.iter().zip(&oracle_logits).all(|(&a, &b)| a * 512.0 == f64::from(b));
                if !same {
                    return Err(format!("all-integer ablation diverged from CorpusOracle at position {pos}"));
                }
            }
            let pi = softmax_f64(&li);
            let s = &mut sums[r].v;
            let rk = rank_low(&li, best);
            let k = kl(&pf, &pi);
            s[0] += f64::from(u8::from(rk == 0));
            s[1] += f64::from(u8::from(rk < 5));
            s[2] += k;
            s[3] -= pi[pair[1]].log2();
            s[4] += f64::from(u8::from(rank_high(&li, best) == 0));
            s[5] += f64::from(u8::from(li.iter().all(|&v| v <= li[best])));
            s[6] += kl(&pi, &pf);
            s[7] += f64::from(u8::from(argmax_low(&li) == pair[1]));
            if pos > 0 {
                s[8] += f64::from(u8::from(rk == 0));
                s[9] += k;
            }
        }
    }
    for (r, m) in models.iter().enumerate() {
        sums[r].v[10] = m.residual_sat as f64;
        sums[r].v[11] = m.other_sat as f64;
    }
    Ok(StoryResult { positions: ids.len() - 1, bytes, bits_f, float_hits_target: float_hits, rows: sums })
}

pub fn run(model: &Path, tok_path: &Path, tables: &Path, out: &Path, limit: usize, threads: usize) -> Result<(), String> {
    let tok = Tokenizer::load(tok_path)?;
    let (stories, encoded) = frozen_stream(&tok)?;
    let n = limit.min(stories.len());
    let shared = Shared::load(model, tables)?;
    let rows = study_rows();
    let stages: Vec<Stages> = rows.iter().map(|r| r.1).collect();
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<StoryResult>>> = Mutex::new((0..n).map(|_| None).collect());
    let failure: Mutex<Option<String>> = Mutex::new(None);
    eprintln!("eval-ablation: {} configurations over {} stories on {} threads", rows.len(), n, threads);
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| {
                let mut float = match FloatTransformer::load(model) {
                    Ok(f) => f,
                    Err(e) => {
                        *failure.lock().unwrap() = Some(e);
                        return;
                    }
                };
                let mut oracle = match CorpusOracle::load(tables, true) {
                    Ok(o) => o,
                    Err(e) => {
                        *failure.lock().unwrap() = Some(e);
                        return;
                    }
                };
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= n || failure.lock().unwrap().is_some() {
                        return;
                    }
                    match run_story(&shared, &mut oracle, &mut float, &stages, &encoded[i], stories[i].len()) {
                        Ok(r) => results.lock().unwrap()[i] = Some(r),
                        Err(e) => {
                            *failure.lock().unwrap() = Some(format!("story {i}: {e}"));
                            return;
                        }
                    }
                    if (i + 1).is_multiple_of(25) {
                        eprintln!("eval-ablation: story {} of {n} started", i + 1);
                    }
                }
            });
        }
    });
    if let Some(e) = failure.into_inner().unwrap() {
        return Err(e);
    }
    let results: Vec<StoryResult> = results.into_inner().unwrap().into_iter().map(|r| r.unwrap()).collect();
    let json = report(&rows, &results);
    if let Some(p) = out.parent() {
        fs::create_dir_all(p).map_err(|e| format!("mkdir {}: {e}", p.display()))?;
    }
    fs::write(out, &json).map_err(|e| format!("write {}: {e}", out.display()))?;
    println!("Wrote {}", out.display());
    Ok(())
}

fn report(rows: &[(String, Stages)], res: &[StoryResult]) -> String {
    let positions: usize = res.iter().map(|r| r.positions).sum();
    let after_first = positions - res.len();
    let bytes: usize = res.iter().map(|r| r.bytes).sum();
    let bits_f: f64 = res.iter().map(|r| r.bits_f).sum();
    let float_hits: usize = res.iter().map(|r| r.float_hits_target).sum();
    let boot = |c: Vec<(f64, f64)>| crate::stats::cluster_bootstrap_ratio(&c, 10_000, 0x7433);
    println!(
        "Stories {}, positions {positions}, bytes {bytes}. Float32 reference BPB {:.6}, float argmax equals target {:.4}%.",
        res.len(),
        bits_f / bytes as f64,
        100.0 * float_hits as f64 / positions as f64
    );
    println!(
        "{:<58} {:>8} {:>17} {:>8} {:>9} {:>17} {:>9} {:>17} {:>5}",
        "Stages (measured, float32 reference to stage)", "Top 1 %", "95% interval", "Top 5 %", "KL nats", "95% interval", "Int BPB", "95% interval", "Sat"
    );
    let mut items = Vec::new();
    for (r, (label, st)) in rows.iter().enumerate() {
        let tot = |k: usize| res.iter().map(|s| s.rows[r].v[k]).sum::<f64>();
        let per = |k: usize, den: fn(&StoryResult) -> f64| boot(res.iter().map(|s| (s.rows[r].v[k], den(s))).collect());
        let pos_of = |s: &StoryResult| s.positions as f64;
        let bytes_of = |s: &StoryResult| s.bytes as f64;
        let p = positions as f64;
        let (t1, t5, klv, bpb) = (100.0 * tot(0) / p, 100.0 * tot(1) / p, tot(2) / p, tot(3) / bytes as f64);
        let (t1lo, t1hi) = per(0, pos_of);
        let (t5lo, t5hi) = per(1, pos_of);
        let (kllo, klhi) = per(2, pos_of);
        let (blo, bhi) = per(3, bytes_of);
        println!(
            "{:<58} {:>8.4} {:>8.4}..{:<8.4} {:>8.4} {:>9.6} {:>8.6}..{:<8.6} {:>9.6} {:>8.6}..{:<8.6} {:>5}",
            label, t1, 100.0 * t1lo, 100.0 * t1hi, t5, klv, kllo, klhi, bpb, blo, bhi, tot(10)
        );
        items.push(format!(
            concat!(
                r#"{{"row":"{}","stages":"{}","top1_pct":{:.4},"top1_pct_ci95":[{:.4},{:.4}],"top5_pct":{:.4},"top5_pct_ci95":[{:.4},{:.4}],"#,
                r#""kl_float_to_stage_nats":{:.6},"kl_ci95":[{:.6},{:.6}],"stage_bpb":{:.6},"stage_bpb_ci95":[{:.6},{:.6}],"#,
                r#""residual_saturations":{},"other_saturations":{},"top1_pct_ties_to_highest_id":{:.4},"top1_pct_ties_count_as_agreement":{:.4},"#,
                r#""kl_stage_to_float_nats":{:.6},"stage_argmax_equals_target_pct":{:.4},"top1_pct_without_first_prediction":{:.4},"kl_without_first_prediction":{:.6}}}"#
            ),
            label, st.label(), t1, 100.0 * t1lo, 100.0 * t1hi, t5, 100.0 * t5lo, 100.0 * t5hi, klv, kllo, klhi, bpb, blo, bhi,
            tot(10), tot(11), 100.0 * tot(4) / p, 100.0 * tot(5) / p, tot(6) / p, 100.0 * tot(7) / p,
            100.0 * tot(8) / after_first as f64, tot(9) / after_first as f64
        ));
    }
    format!(
        concat!(
            r#"{{"schema":"eval-ablation 1","fixture_sha256":"{}","plan_commit":"{}","issue":54,"stories":{},"positions":{},"bytes":{},"float32_bpb":{:.6},"float_argmax_equals_target_pct":{:.4},"#,
            r#""reference":"float32 FloatTransformer, full story context, BOS and no EOS","stages":"{}","interval":"percentile bootstrap over stories, 10000 resamples, seed 0x7433","#,
            r#""rows":[{}]}}"#, "\n"
        ),
        crate::holdout::LANGUAGE.sha256, crate::holdout::PLAN,
        res.len(),
        positions,
        bytes,
        bits_f / bytes as f64,
        100.0 * float_hits as f64 / positions as f64,
        STAGE_LETTERS.iter().zip(STAGE_NAMES).map(|(c, n)| format!("{c}={n}")).collect::<Vec<_>>().join("; "),
        items.join(",\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_rounds_and_counts_clamps() {
        let mut sat = 0;
        assert_eq!(to_grid(1.0, 11, &mut sat), 2048);
        assert_eq!(to_grid(-0.000_244_140_625 * 1.5, 11, &mut sat), -1);
        assert_eq!(to_grid(20.0, 11, &mut sat), 32767);
        assert_eq!(to_grid(-20.0, 11, &mut sat), -32768);
        assert_eq!(sat, 2);
    }

    #[test]
    fn absmax_keeps_the_peak_and_zero_vectors() {
        let q = absmax_int8(&[0.5, -1.0, 0.25]);
        assert_eq!(q[1], -1.0);
        assert!((q[0] - 64.0 / 127.0).abs() < 1e-12, "{}", q[0]);
        assert_eq!(absmax_int8(&[0.0, 0.0]), vec![0.0, 0.0]);
    }

    #[test]
    fn ranks_follow_the_tie_rules() {
        let v = [1.0, 3.0, 3.0, 2.0];
        assert_eq!(argmax_low(&v), 1);
        assert_eq!(rank_low(&v, 1), 0);
        assert_eq!(rank_low(&v, 2), 1);
        assert_eq!(rank_high(&v, 1), 1);
        assert_eq!(rank_high(&v, 2), 0);
        assert_eq!(rank_low(&v, 0), 3);
    }

    #[test]
    fn kl_is_zero_for_equal_and_positive_otherwise() {
        let p = [0.5, 0.5];
        assert_eq!(kl(&p, &p), 0.0);
        let q = [0.25, 0.75];
        let want = 0.5 * (2.0f64).ln() + 0.5 * (0.5f64 / 0.75).ln();
        assert!((kl(&p, &q) - want).abs() < 1e-15);
        assert!(kl(&q, &p) != kl(&p, &q));
    }

    #[test]
    fn study_rows_cover_the_walk() {
        let rows = study_rows();
        assert_eq!(rows.len(), 1 + 8 + 8 + 7 + 3);
        assert_eq!(rows[0].1, Stages::NONE);
        assert_eq!(rows[8].1, Stages::CART);
        assert_eq!(rows[1].1.label(), "W");
        assert_eq!(rows[9].1.label(), "AQNSFRL");
        assert_eq!(rows[26].1.label(), "WA/cart");
    }

    /// With every stage on, the ablation must reproduce the bit-exact oracle, and with
    /// none it must track the float32 reference closely.
    #[test]
    fn extremes_match_the_references() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let (model, tok) = (root.join("models/stories260K.bin"), root.join("models/tok512.bin"));
        if !model.exists() || !tok.exists() {
            eprintln!("skipping: stock checkpoint absent");
            return;
        }
        let dir = std::env::temp_dir().join(format!("t4n-ablation-{}", std::process::id()));
        crate::convert::convert_stock_checkpoint(&model, &tok, &dir, false, false).unwrap();
        let shared = Shared::load(&model, &dir).unwrap();
        let mut oracle = CorpusOracle::load(&dir, true).unwrap();
        let mut float = FloatTransformer::load(&model).unwrap();
        let mut cart = Hybrid::new(&shared, Stages::CART, 200);
        let mut none = Hybrid::new(&shared, Stages::NONE, 200);
        let ids = Tokenizer::load(&tok).unwrap().encode("Once upon a time, there was a little girl named Lily. She liked to play outside in the park with her dog.", true, false);
        for (pos, &t) in ids.iter().enumerate() {
            let (o, sat) = oracle.step(t, pos);
            let c = cart.forward(t, pos);
            assert!(c.iter().zip(&o).all(|(&a, &b)| a * 512.0 == f64::from(b)), "position {pos}");
            assert_eq!(sat, 0);
            let f = float.forward(t, pos);
            let n = none.forward(t, pos);
            let worst = f.iter().zip(&n).map(|(&a, &b)| (f64::from(a) - b).abs()).fold(0.0, f64::max);
            assert!(worst < 1e-3, "position {pos}: {worst}");
        }
        // One rounding at the cart block scale stays within half a step, or clamps at 127 steps.
        let xi: Vec<i16> = (0..64).map(|i| ((i * 977 + 13) % 6001) as i16 - 3000).collect();
        let (_, m, e) = shared.int.quantize_vec_i16(&xi, Q_RES);
        let t = f64::from(m) * 2f64.powi(-i32::from(e));
        for (s, &v) in single_rounding(&shared.int, &xi, Q_RES).iter().zip(&xi) {
            let x = f64::from(v) / 2048.0;
            let want = if x.abs() <= 127.5 * t { t / 2.0 } else { x.abs() - 127.0 * t };
            assert!((s - x).abs() <= want + 1e-12, "{v}: {s} vs {x}, step {t}");
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
