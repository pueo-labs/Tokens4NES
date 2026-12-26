//! Causal transformer training for the existing stories260K tensor layout.
use crate::ref_model::softmax_f64;
use std::ops::Range;

pub const COUNT: usize = 260032;
const EMB: usize = 0;
const ATTN_GAIN: usize = 32768;
const WQ: usize = 33088;
const WK: usize = 53568;
const WV: usize = 63808;
const WO: usize = 74048;
const FF_GAIN: usize = 94528;
const W1: usize = 94848;
const W2: usize = 149888;
const W3: usize = 204928;
const LAST_GAIN: usize = 259968;

pub fn gain(index: usize) -> bool {
    (ATTN_GAIN..WQ).contains(&index) || (FF_GAIN..W1).contains(&index) || index >= LAST_GAIN
}

enum Op {
    Embed(usize),
    Linear {
        src: usize,
        offset: usize,
    },
    Norm {
        src: usize,
        offset: usize,
        inv: f32,
    },
    Rotate {
        src: usize,
        pos: usize,
    },
    Add(usize, usize),
    Gate(usize, usize),
    Attend {
        q: usize,
        history: Vec<(usize, usize)>,
        prob: Vec<f32>,
    },
}
struct Node {
    value: Vec<f32>,
    grad: Vec<f32>,
    op: Op,
}
struct Tape<'a> {
    w: &'a [f32],
    nodes: Vec<Node>,
}
fn rotate(x: &[f32], pos: usize, reverse: bool) -> Vec<f32> {
    let mut out = x.to_vec();
    for i in (0..x.len()).step_by(2) {
        let angle =
            pos as f64 / 10000f64.powf((i % 8) as f64 / 8.0) * if reverse { -1.0 } else { 1.0 };
        let (s, c) = angle.sin_cos();
        out[i] = (x[i] as f64 * c - x[i + 1] as f64 * s) as f32;
        out[i + 1] = (x[i] as f64 * s + x[i + 1] as f64 * c) as f32;
    }
    out
}
fn add_into(dst: &mut [f32], src: &[f32]) {
    for (a, b) in dst.iter_mut().zip(src) {
        *a += b;
    }
}
impl<'a> Tape<'a> {
    fn push(&mut self, value: Vec<f32>, op: Op) -> usize {
        let id = self.nodes.len();
        self.nodes.push(Node {
            grad: vec![0.; value.len()],
            value,
            op,
        });
        id
    }
    fn linear(&mut self, src: usize, offset: usize, out: usize) -> usize {
        let x = &self.nodes[src].value;
        let mut y = vec![0.; out];
        for (r, v) in y.iter_mut().enumerate() {
            let at = offset + r * x.len();
            for (a, b) in self.w[at..at + x.len()].iter().zip(x) {
                *v += a * b;
            }
        }
        self.push(y, Op::Linear { src, offset })
    }
    fn norm(&mut self, src: usize, offset: usize) -> usize {
        let x = &self.nodes[src].value;
        let inv = (1.0
            / (x.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / x.len() as f64 + 1e-5).sqrt())
            as f32;
        let y = x
            .iter()
            .enumerate()
            .map(|(j, &v)| (v * inv) * self.w[offset + j])
            .collect();
        self.push(y, Op::Norm { src, offset, inv })
    }
    fn rot(&mut self, src: usize, pos: usize) -> usize {
        self.push(
            rotate(&self.nodes[src].value, pos, false),
            Op::Rotate { src, pos },
        )
    }
    fn add(&mut self, a: usize, b: usize) -> usize {
        self.push(
            self.nodes[a]
                .value
                .iter()
                .zip(&self.nodes[b].value)
                .map(|(u, v)| u + v)
                .collect(),
            Op::Add(a, b),
        )
    }
    fn gate(&mut self, a: usize, b: usize) -> usize {
        let y = self.nodes[a]
            .value
            .iter()
            .zip(&self.nodes[b].value)
            .map(|(&v, w)| {
                let z = f64::from(v);
                (z / (1. + (-z).exp())) as f32 * w
            })
            .collect();
        self.push(y, Op::Gate(a, b))
    }
    fn attend(&mut self, q: usize, history: &[(usize, usize)]) -> usize {
        let mut y = vec![0.; 64];
        let mut prob = Vec::with_capacity(8 * history.len());
        let scale = (1. / 8f64.sqrt()) as f32;
        for h in 0..8 {
            let start = h * 8;
            let kv = h / 2 * 8;
            let qv = &self.nodes[q].value[start..start + 8];
            let score: Vec<_> = history
                .iter()
                .map(|&(k, _)| {
                    let s: f32 = qv
                        .iter()
                        .zip(&self.nodes[k].value[kv..kv + 8])
                        .map(|(a, b)| a * b)
                        .sum();
                    f64::from(s * scale)
                })
                .collect();
            for (&(_, v), p) in history.iter().zip(softmax_f64(&score)) {
                let p = p as f32;
                prob.push(p);
                for d in 0..8 {
                    y[start + d] += p * self.nodes[v].value[kv + d];
                }
            }
        }
        self.push(
            y,
            Op::Attend {
                q,
                history: history.to_vec(),
                prob,
            },
        )
    }
    fn token(&mut self, id: usize, pos: usize, caches: &mut [Vec<(usize, usize)>]) -> usize {
        let at = EMB + id * 64;
        let mut x = self.push(self.w[at..at + 64].to_vec(), Op::Embed(at));
        for (l, cache) in caches.iter_mut().enumerate() {
            let u = self.norm(x, ATTN_GAIN + l * 64);
            let q = self.linear(u, WQ + l * 4096, 64);
            let q = self.rot(q, pos);
            let k = self.linear(u, WK + l * 2048, 32);
            let k = self.rot(k, pos);
            let v = self.linear(u, WV + l * 2048, 32);
            cache.push((k, v));
            let attended = self.attend(q, cache);
            let projected = self.linear(attended, WO + l * 4096, 64);
            x = self.add(x, projected);
            let n = self.norm(x, FF_GAIN + l * 64);
            let a = self.linear(n, W1 + l * 11008, 172);
            let b = self.linear(n, W3 + l * 11008, 172);
            let g = self.gate(a, b);
            let ff = self.linear(g, W2 + l * 11008, 64);
            x = self.add(x, ff);
        }
        let xf = self.norm(x, LAST_GAIN);
        self.linear(xf, EMB, 512)
    }
    fn backward(mut self, dw: &mut [f32]) {
        while let Some(Node { grad: dy, op, .. }) = self.nodes.pop() {
            match op {
                Op::Embed(at) => add_into(&mut dw[at..at + 64], &dy),
                Op::Add(a, b) => {
                    add_into(&mut self.nodes[a].grad, &dy);
                    add_into(&mut self.nodes[b].grad, &dy);
                }
                Op::Rotate { src, pos } => {
                    add_into(&mut self.nodes[src].grad, &rotate(&dy, pos, true))
                }
                Op::Linear { src, offset } => {
                    let n = &mut self.nodes[src];
                    let width = n.value.len();
                    for (r, &g) in dy.iter().enumerate() {
                        let off = offset + r * width;
                        for ((wg, gx), (&x, &w)) in dw[off..off + width]
                            .iter_mut()
                            .zip(&mut n.grad)
                            .zip(n.value.iter().zip(&self.w[off..off + width]))
                        {
                            *wg += g * x;
                            *gx += g * w;
                        }
                    }
                }
                Op::Norm { src, offset, inv } => {
                    let n = &mut self.nodes[src];
                    let size = n.value.len();
                    let mut dot = 0.;
                    for (j, (&x, &g)) in n.value.iter().zip(&dy).enumerate() {
                        dw[offset + j] += g * (x * inv);
                        dot += g * self.w[offset + j] * x;
                    }
                    let corr = dot * inv * inv / (size as f32);
                    for (j, &gradient) in dy[..size].iter().enumerate() {
                        n.grad[j] += inv * (gradient * self.w[offset + j] - n.value[j] * corr);
                    }
                }
                Op::Gate(a, b) => {
                    for (i, &g) in dy.iter().enumerate() {
                        let x = self.nodes[a].value[i];
                        let y = self.nodes[b].value[i];
                        let sig = (1. / (1. + (-f64::from(x)).exp())) as f32;
                        self.nodes[a].grad[i] += g * y * sig * (1. + x * (1. - sig));
                        self.nodes[b].grad[i] += g * x * sig;
                    }
                }
                Op::Attend { q, history, prob } => {
                    let len = history.len();
                    let scale = (1. / 8f64.sqrt()) as f32;
                    for h in 0..8 {
                        let qo = h * 8;
                        let kv = h / 2 * 8;
                        let mut dp = vec![0.; len];
                        let mut avg = 0.;
                        for (t, &(_, v)) in history.iter().enumerate() {
                            let p = prob[h * len + t];
                            for d in 0..8 {
                                dp[t] += dy[qo + d] * self.nodes[v].value[kv + d];
                                self.nodes[v].grad[kv + d] += p * dy[qo + d];
                            }
                            avg += p * dp[t];
                        }
                        for (t, &(k, _)) in history.iter().enumerate() {
                            let ds = prob[h * len + t] * (dp[t] - avg) * scale;
                            for d in 0..8 {
                                let key = self.nodes[k].value[kv + d];
                                let query = self.nodes[q].value[qo + d];
                                self.nodes[q].grad[qo + d] += ds * key;
                                self.nodes[k].grad[kv + d] += ds * query;
                            }
                        }
                    }
                }
            }
        }
    }
}

pub fn sequence(
    weights: &[f32],
    ids: &[usize],
    targets: Range<usize>,
    gradient: Option<&mut [f32]>,
) -> Result<(f64, Vec<f32>), String> {
    if weights.len() != COUNT
        || ids.len() < 2
        || ids.len() > 84
        || ids.iter().any(|&id| id >= 512)
        || targets.is_empty()
        || targets.start == 0
        || targets.end > ids.len()
        || gradient.as_ref().is_some_and(|g| g.len() != COUNT)
    {
        return Err("invalid training sequence or tensor layout".into());
    }
    let mut tape = Tape {
        w: weights,
        nodes: Vec::new(),
    };
    let mut caches = vec![Vec::new(); 5];
    let mut loss = 0.;
    let mut last = Vec::new();
    for pos in 0..targets.end - 1 {
        let node = tape.token(ids[pos], pos, &mut caches);
        if !targets.contains(&(pos + 1)) {
            continue;
        }
        let logits = &tape.nodes[node].value;
        let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let partition = logits
            .iter()
            .map(|&v| f64::from(v - max).exp())
            .sum::<f64>();
        loss += partition.ln() + f64::from(max) - f64::from(logits[ids[pos + 1]]);
        if pos + 2 == targets.end {
            last = logits.clone();
        }
        if gradient.is_some() {
            let g: Vec<_> = logits
                .iter()
                .enumerate()
                .map(|(j, &v)| {
                    (f64::from(v - max).exp() / partition) as f32
                        - (u8::from(j == ids[pos + 1]) as f32)
                })
                .collect();
            tape.nodes[node].grad = g;
        }
    }
    if !loss.is_finite() {
        return Err("non-finite training loss".into());
    }
    if let Some(g) = gradient {
        tape.backward(g);
    }
    Ok((loss, last))
}
