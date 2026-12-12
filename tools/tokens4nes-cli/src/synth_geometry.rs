//! Synthetic-geometry cost measurement (`tokens4nes-cli profile-synth`), experiment E1
//! of the language brief (#78), second part.
//!
//! The stock profile (`profile`) only sees stories260K shapes. This command links a small
//! test harness (test/cost/synth_*.s, never part of a cartridge) around the unmodified
//! kernels from src/kernels/, writes seeded synthetic weights into its PRG-ROM banks,
//! and runs one job per emulator boot in the Rust NES emulator with the routine profiler
//! attached. Every result is checked against the Rust integer reference before its
//! cycles are used. The report compares the E1 fit from stock shapes with these
//! measurements, refits the matvec model with an identifiable rows*cols term, validates
//! it by leaving out whole shapes, row counts and column counts, and composes per-token
//! predictions for candidate console-native geometries. Host tooling only.

use crate::cost_model::{self as cm, least_squares, round3, MapperRun, Obs};
use crate::nes2::sha256_hex;
use crate::nes_emu::{run_nes_image, RunConfig, NTSC_CLOCK_HZ};
use crate::profiler::*;
use crate::ref_model::{IntTransformer, QView};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

/// PRG-RAM bank 0 layout shared with test/cost/synth_body.inc (offsets from $6000).
const SY_KIND: usize = 0x000;
const SY_ROWS: usize = 0x001;
const SY_NPASS: usize = 0x002;
const SY_MX: usize = 0x003;
const SY_EX: usize = 0x004;
const SY_OUTQ: usize = 0x005;
const SY_LEN: usize = 0x006;
const SY_POS: usize = 0x007;
const SY_PBANK: usize = 0x010;
const SY_PCOLS: usize = 0x018;
const SY_PXOFF: usize = 0x020;
const SY_X: usize = 0x100;
const SY_IN: usize = 0x200;
const SY_IN2: usize = 0x400;
const SY_SM: usize = 0x600;
const SY_SE: usize = 0x700;
const SY_OUT: usize = 0x800;
const SY_OUT2: usize = 0xA00;
const SY_ACC: [usize; 3] = [0xB00, 0xC00, 0xD00];
const SY_DONE: usize = 0x0FFF;
const BANK: usize = 0x4000;
const MAX_PASSES: usize = 8;

/// Deterministic SplitMix64 stream (same generator as the T0 suite).
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed)
    }
    pub(crate) fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }
    fn range(&mut self, lo: i32, hi_incl: i32) -> i32 {
        lo + self.below((hi_incl - lo + 1) as usize) as i32
    }
    fn unit(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }
    fn gauss(&mut self) -> f64 {
        let (u, v) = (self.unit(), self.unit());
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
    }
}

/// Split `cols` weight columns of `rows` bytes each into passes that each fit one
/// 16 KiB bank window, as the cartridge must. Returns (first column, column count).
pub(crate) fn split_passes(rows: usize, cols: usize) -> Vec<(usize, usize)> {
    let per = (BANK / rows).max(1);
    (0..cols).step_by(per).map(|c0| (c0, per.min(cols - c0))).collect()
}

/// Seeded int8 activations shaped like a quantized vector (|max| = 127), with exactly
/// `round(zero_frac * n)` columns forced to zero on top of any that round to zero.
pub(crate) fn synth_activations(rng: &mut Rng, n: usize, zero_frac: f64) -> Vec<i8> {
    let mut x: Vec<i8> = (0..n).map(|_| (rng.gauss() * 40.0).round().clamp(-127.0, 127.0) as i8).collect();
    let peak = rng.below(n);
    x[peak] = if rng.below(2) == 0 { 127 } else { -127 };
    let zeros = (zero_frac * n as f64).round() as usize;
    let mut idx: Vec<usize> = (0..n).filter(|&i| i != peak).collect();
    for k in 0..zeros.min(idx.len()) {
        let j = k + rng.below(idx.len() - k);
        idx.swap(k, j);
        x[idx[k]] = 0;
    }
    x
}

struct Harness {
    label: &'static str,
    image: Vec<u8>,
    sha: String,
    map: Arc<ProfileMap>,
}

fn link_harness(repo: &Path, work: &Path, mapper: &str, label: &'static str) -> Result<Harness, String> {
    fs::create_dir_all(work).map_err(|e| format!("mkdir {}: {e}", work.display()))?;
    let src = repo.join(format!("test/cost/synth_{mapper}.s"));
    let obj = work.join(format!("synth_{mapper}.o"));
    let rom = work.join(format!("synth_{mapper}.nes"));
    let lbl = work.join(format!("synth_{mapper}.lbl"));
    let ok = Command::new("ca65")
        .current_dir(repo)
        .args(["-g", "-t", "none", "-I"])
        .arg(repo)
        .arg(&src)
        .arg("-o")
        .arg(&obj)
        .status()
        .map_err(|e| format!("ca65 failed: {e}"))?;
    if !ok.success() {
        return Err(format!("ca65 failed on {}", src.display()));
    }
    let ok = Command::new("ld65")
        .current_dir(repo)
        .arg("-C")
        .arg(repo.join(format!("cfg/{mapper}.cfg")))
        .arg(&obj)
        .arg("-o")
        .arg(&rom)
        .arg("-Ln")
        .arg(&lbl)
        .status()
        .map_err(|e| format!("ld65 failed: {e}"))?;
    if !ok.success() {
        return Err(format!("ld65 failed on {}", src.display()));
    }
    let image = fs::read(&rom).map_err(|e| e.to_string())?;
    let labels = parse_label_file(&fs::read_to_string(&lbl).map_err(|e| e.to_string())?)?;
    let zp = fs::read_to_string(repo.join("src/zp_defs.inc")).map_err(|e| e.to_string())?;
    let ram = parse_equates(&zp, |n| n.starts_with("RAM_") && n.contains("STUB"));
    let map = Arc::new(ProfileMap::new(&labels, &ram, cm::category, cm::sampled));
    Ok(Harness { label, sha: sha256_hex(&image), image, map })
}

impl Harness {
    /// Boot once with `banks` patched into PRG-ROM and `sram` in PRG-RAM; returns
    /// PRG-RAM bank 0 and the profiler. Fails if the job did not reach its end marker.
    fn run(&self, banks: &[(usize, &[u8])], sram: Vec<u8>) -> Result<(Vec<u8>, Profiler), String> {
        let mut image = self.image.clone();
        for &(b, data) in banks {
            if data.len() > BANK || b >= 19 {
                return Err(format!("weight bank {b} is out of range"));
            }
            image[16 + b * BANK..16 + b * BANK + data.len()].copy_from_slice(data);
        }
        let res = run_nes_image(
            &image,
            RunConfig { sram_in: Some(sram), max_frames: 600, profile: Some(self.map.clone()), ..Default::default() },
        )?;
        if res.prg_ram[SY_DONE] != 0xA5 {
            return Err(format!("{}: harness job did not finish within 600 frames (frames {}, cycles {}, kind {}, ram0 {:02X?})", self.label, res.frames, res.total_cycles, res.prg_ram[0], &res.cpu_ram[0x40..0x52]));
        }
        let prof = res.profile.ok_or("profiler missing")?;
        Ok((res.prg_ram[..0x2000].to_vec(), prof))
    }
}

fn i16s(raw: &[u8], off: usize, n: usize) -> Vec<i16> {
    (0..n).map(|i| i16::from_le_bytes([raw[off + 2 * i], raw[off + 2 * i + 1]])).collect()
}

fn put_i16s(sram: &mut [u8], off: usize, v: &[i16]) {
    for (i, x) in v.iter().enumerate() {
        sram[off + 2 * i..off + 2 * i + 2].copy_from_slice(&x.to_le_bytes());
    }
}

/// Pools of real stock bytes, so synthetic weights and scales follow the shipped
/// distributions (weight magnitudes change carry and page-crossing cycles).
struct Pools {
    w: Vec<u8>,
    sm: Vec<u8>,
    se: Vec<u8>,
}

fn pools(iref: &IntTransformer) -> Pools {
    let mut p = Pools { w: Vec::new(), sm: Vec::new(), se: Vec::new() };
    for l in &iref.layers {
        for m in [&l.wq, &l.wk, &l.wv, &l.wo, &l.w1, &l.w3, &l.w2] {
            p.w.extend_from_slice(&m.w_col);
            p.sm.extend_from_slice(&m.sm);
            p.se.extend_from_slice(&m.se);
        }
    }
    p
}

#[derive(Clone, Debug)]
struct OpSample {
    rows: f64,
    cols: f64,
    nz: f64,
    zero_frac: f64,
    cycles: f64,
    passes: Vec<(f64, f64, f64)>,
    rescale: f64,
    mean_shift: f64,
}

fn run_matvec(h: &Harness, iref: &IntTransformer, pools: &Pools, rows: usize, cols: usize, zf: f64, seed: u64) -> Result<OpSample, String> {
    let mut rng = Rng::new(seed);
    let w: Vec<u8> = (0..rows * cols).map(|_| pools.w[rng.below(pools.w.len())]).collect();
    let x = synth_activations(&mut rng, cols, zf);
    let sm: Vec<u8> = (0..rows).map(|_| pools.sm[rng.below(pools.sm.len())]).collect();
    let se: Vec<u8> = (0..rows).map(|_| pools.se[rng.below(pools.se.len())]).collect();
    let (mx, ex, outq) = (rng.range(128, 255) as u8, rng.range(12, 14) as u8, 11u8);
    let passes = split_passes(rows, cols);
    if passes.len() > MAX_PASSES {
        return Err(format!("{rows}x{cols} needs too many passes"));
    }
    let mut sram = vec![0u8; 0x8000];
    sram[SY_KIND] = 1;
    sram[SY_ROWS] = rows as u8;
    sram[SY_NPASS] = passes.len() as u8;
    sram[SY_MX] = mx;
    sram[SY_EX] = ex;
    sram[SY_OUTQ] = outq;
    let mut banks = Vec::new();
    for (p, &(c0, n)) in passes.iter().enumerate() {
        sram[SY_PBANK + p] = p as u8;
        sram[SY_PCOLS + p] = n as u8;
        sram[SY_PXOFF + p] = c0 as u8;
        banks.push((p, &w[c0 * rows..(c0 + n) * rows]));
    }
    for (i, &v) in x.iter().enumerate() {
        sram[SY_X + i] = v as u8;
    }
    sram[SY_SM..SY_SM + rows].copy_from_slice(&sm);
    sram[SY_SE..SY_SE + rows].copy_from_slice(&se);
    let (ram, prof) = h.run(&banks, sram)?;
    let want_acc = iref.matvec_qsq_kernel(&w, cols, rows, &x);
    let mut sat = 0usize;
    let want_out = iref.matvec_rescale_raw(QView { w_col: &w, sm: &sm, se: &se, n_in: cols, n_out: rows }, &x, mx, ex, outq as i32, &mut sat);
    let got_acc: Vec<i32> = (0..rows)
        .map(|i| {
            let v = ram[SY_ACC[0] + i] as i32 | (ram[SY_ACC[1] + i] as i32) << 8 | (ram[SY_ACC[2] + i] as i32) << 16;
            if v >= 0x80_0000 { v - 0x100_0000 } else { v }
        })
        .collect();
    if got_acc != want_acc || i16s(&ram, SY_OUT, rows) != want_out {
        return Err(format!("{}: matvec {rows}x{cols} (zero {zf}, seed {seed}) differs from the integer reference", h.label));
    }
    let ops = cm::matvec_ops(&prof);
    let [op] = ops.as_slice() else {
        return Err(format!("{}: expected one matvec op, profiler grouped {}", h.label, ops.len()));
    };
    let passes: Vec<(f64, f64, f64)> = prof
        .samples
        .iter()
        .filter(|s| cm::ACCUM.contains(&cm::name_of(&prof, s)))
        .map(|s| (s.cols as f64, s.nz as f64, s.cycles as f64))
        .collect();
    let rescale = prof
        .samples
        .iter()
        .find(|s| cm::name_of(&prof, s) == cm::RESCALE)
        .map_or(0.0, |s| s.cycles as f64);
    let nzcount = x.iter().filter(|&&v| v != 0).count() as f64;
    if (op.nz - nzcount).abs() > 0.0 || op.rows as usize != rows || op.cols as usize != cols {
        return Err(format!("{}: profiler saw {}x{} nz {} for {rows}x{cols} nz {nzcount}", h.label, op.rows, op.cols, op.nz));
    }
    let mean_shift = se.iter().map(|&e| ex as f64 + e as f64 - 8.0 - outq as f64).sum::<f64>() / rows as f64;
    Ok(OpSample { rows: rows as f64, cols: cols as f64, nz: op.nz, zero_frac: zf, cycles: op.cycles, passes, rescale, mean_shift })
}

/// One profiled call of a vector kernel: (kernel, length, nonzero count, cycles).
#[derive(Clone, Debug)]
struct VecSample {
    kernel: &'static str,
    len: f64,
    nnz: f64,
    cycles: f64,
}

fn single_sample(prof: &Profiler, name: &str) -> Result<CallSample, String> {
    let mut it = prof.samples.iter().filter(|s| cm::name_of(prof, s) == name);
    match (it.next(), it.next()) {
        (Some(s), None) => Ok(s.clone()),
        _ => Err(format!("expected exactly one {name} sample")),
    }
}

fn run_vector(h: &Harness, iref: &mut IntTransformer, kind: u8, len: usize, spread: i32, seed: u64) -> Result<VecSample, String> {
    let mut rng = Rng::new(seed);
    let mut sram = vec![0u8; 0x8000];
    sram[SY_KIND] = kind;
    sram[SY_LEN] = len as u8;
    sram[SY_OUTQ] = 11;
    sram[SY_POS] = 17;
    let (name, sample): (&'static str, CallSample) = match kind {
        2 => {
            let scores: Vec<i16> = (0..len).map(|_| rng.range(-spread, 0) as i16).collect();
            put_i16s(&mut sram, SY_IN, &scores);
            let (ram, prof) = h.run(&[], sram)?;
            if ram[SY_OUT..SY_OUT + len] != iref.softmax_u8(&scores)[..] {
                return Err(format!("{}: softmax len {len} differs from the integer reference", h.label));
            }
            ("softmax_u8", single_sample(&prof, "softmax_u8")?)
        }
        3 => {
            let v: Vec<i16> = (0..len).map(|_| (rng.gauss() * spread as f64).round().clamp(-32767.0, 32767.0) as i16).collect();
            put_i16s(&mut sram, SY_IN, &v);
            let (ram, prof) = h.run(&[], sram)?;
            let (q, m, e) = iref.quantize_vec_i16(&v, 11);
            let got: Vec<i8> = ram[SY_OUT..SY_OUT + len].iter().map(|&b| b as i8).collect();
            if got != q || ram[SY_OUT2] != m || ram[SY_OUT2 + 1] != e {
                return Err(format!("{}: quantize len {len} differs from the integer reference", h.label));
            }
            ("quantize_vec_i16", single_sample(&prof, "quantize_vec_i16")?)
        }
        4 => {
            let hb: Vec<i16> = (0..len).map(|_| rng.range(-spread, spread) as i16).collect();
            let hb2: Vec<i16> = (0..len).map(|_| rng.range(-6000, 6000) as i16).collect();
            put_i16s(&mut sram, SY_IN, &hb);
            put_i16s(&mut sram, SY_IN2, &hb2);
            let (ram, prof) = h.run(&[], sram)?;
            if i16s(&ram, SY_IN, len) != iref.swiglu_q11(&hb, &hb2) {
                return Err(format!("{}: swiglu len {len} differs from the integer reference", h.label));
            }
            ("swiglu_q11", single_sample(&prof, "swiglu_q11")?)
        }
        5 => {
            let n = 8 * len;
            let mut v: Vec<i16> = (0..n).map(|_| rng.range(-spread, spread) as i16).collect();
            put_i16s(&mut sram, SY_IN, &v);
            let (ram, prof) = h.run(&[], sram)?;
            let before = iref.other_sat;
            iref.rope_inplace(&mut v, len, 17);
            let sat = (iref.other_sat - before) as u16;
            if i16s(&ram, SY_IN, n) != v || u16::from_le_bytes([ram[SY_OUT2 + 2], ram[SY_OUT2 + 3]]) != sat {
                return Err(format!("{}: rope {len} heads differs from the integer reference", h.label));
            }
            ("rope_inplace", single_sample(&prof, "rope_inplace")?)
        }
        _ => return Err(format!("unknown job kind {kind}")),
    };
    Ok(VecSample { kernel: name, len: len as f64, nnz: sample.children as f64, cycles: sample.cycles as f64 })
}

/// Matvec op feature sets. "nz" is the E1 form; "full" adds the rows*cols and cols
/// terms that the stock shapes could not identify.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Form {
    Brief,
    Nz,
    Full,
}

impl Form {
    pub(crate) fn features(self, r: f64, c: f64, nz: f64) -> Vec<f64> {
        match self {
            Form::Brief => vec![r * c, r, c, 1.0],
            Form::Nz => vec![r * nz, r, nz, 1.0],
            Form::Full => vec![r * nz, r * c, r, nz, c, 1.0],
        }
    }
    fn terms(self) -> &'static [&'static str] {
        match self {
            Form::Brief => &["rows*cols", "rows", "cols", "1"],
            Form::Nz => &["rows*nz", "rows", "nz", "1"],
            Form::Full => &["rows*nz", "rows*cols", "rows", "nz", "cols", "1"],
        }
    }
    fn name(self) -> &'static str {
        match self {
            Form::Brief => "a*rows*cols + b*rows + c*cols + d",
            Form::Nz => "a*rows*nz + b*rows + c*nz + d",
            Form::Full => "a*rows*nz + b*rows*cols + c*rows + d*nz + e*cols + f",
        }
    }
}

/// One matvec observation for fitting: (rows, cols, nz, cycles, source).
#[derive(Clone, Debug)]
pub(crate) struct Op {
    pub rows: f64,
    pub cols: f64,
    pub nz: f64,
    pub cycles: f64,
    /// Target fraction of zeroed input columns (synthetic), or -1 for stock ops.
    pub zero: f64,
}

/// Least squares on raw cycles, or on relative error (each row divided by its cycles),
/// which weights small and large shapes equally.
pub(crate) fn fit(x: &[Vec<f64>], y: &[f64], relative: bool) -> Result<Vec<f64>, String> {
    if relative {
        let xs: Vec<Vec<f64>> = x.iter().zip(y).map(|(r, &v)| r.iter().map(|a| a / v).collect()).collect();
        least_squares(&xs, &vec![1.0; y.len()])
    } else {
        least_squares(x, y)
    }
}

/// Group-total percentage errors of `coef` over `ops`, keyed by `key`.
pub(crate) fn group_errors(coef: &[f64], form: Form, ops: &[&Op], key: &dyn Fn(&Op) -> String) -> Vec<(String, usize, f64)> {
    let mut g: BTreeMap<String, (usize, f64, f64)> = BTreeMap::new();
    for o in ops {
        let e = g.entry(key(o)).or_default();
        e.0 += 1;
        e.1 += cm::dot(coef, &form.features(o.rows, o.cols, o.nz));
        e.2 += o.cycles;
    }
    g.into_iter().map(|(k, (n, p, m))| (k, n, (p - m) / m * 100.0)).collect()
}

/// Leave each group out in turn, fit on the rest, and report the held-out group error.
pub(crate) fn leave_group_out(form: Form, ops: &[Op], relative: bool, key: &dyn Fn(&Op) -> String) -> Vec<(String, usize, Result<f64, String>)> {
    let mut keys: Vec<String> = ops.iter().map(key).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .map(|k| {
            let (test, train): (Vec<&Op>, Vec<&Op>) = ops.iter().partition(|o| key(o) == k);
            let x: Vec<Vec<f64>> = train.iter().map(|o| form.features(o.rows, o.cols, o.nz)).collect();
            let y: Vec<f64> = train.iter().map(|o| o.cycles).collect();
            let r = fit(&x, &y, relative).map(|c| group_errors(&c, form, &test, &|_| String::new())[0].2);
            (k, test.len(), r)
        })
        .collect()
}

fn summarize(errs: &[(String, usize, Result<f64, String>)]) -> Value {
    let ok: Vec<f64> = errs.iter().filter_map(|e| e.2.as_ref().ok().copied()).collect();
    let worst = errs.iter().filter_map(|e| e.2.as_ref().ok().map(|v| (e.0.clone(), *v))).max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
    let failed = errs.len() - ok.len();
    json!({
        "groups": errs.len(),
        "not_identifiable": failed,
        "mean_abs_pct": round3(ok.iter().map(|v| v.abs()).sum::<f64>() / ok.len().max(1) as f64),
        "worst": worst.map(|(k, v)| json!({"held_out": k, "pct": round3(v)})),
        "within_10_pct": failed == 0 && ok.iter().all(|v| v.abs() <= 10.0),
        "within_10_count": ok.iter().filter(|v| v.abs() <= 10.0).count(),
        "per_group": errs.iter().map(|(k, n, r)| json!({"held_out": k, "n": n,
            "pct": r.as_ref().map(|v| json!(round3(*v))).unwrap_or_else(|e| json!(e))})).collect::<Vec<_>>(),
    })
}

fn shape_key(o: &Op) -> String {
    format!("{}x{}", o.rows, o.cols)
}

/// A candidate geometry in the brief's notation. `kv` is the total K (and V) width.
#[derive(Clone, Debug)]
pub(crate) struct Geometry {
    pub name: &'static str,
    pub vocab: usize,
    pub d: usize,
    pub layers: usize,
    pub heads: usize,
    pub head_dim: usize,
    pub kv: usize,
    pub ffn: usize,
}

impl Geometry {
    pub(crate) fn q(&self) -> usize {
        self.heads * self.head_dim
    }
    /// (rows, cols) of every matvec op per token, in stock order. The tied classifier
    /// runs as 128-row chunks, as in forward.inc.
    pub(crate) fn matvecs(&self) -> Vec<(usize, usize)> {
        let (d, q, kv, h) = (self.d, self.q(), self.kv, self.ffn);
        let mut v = Vec::new();
        for _ in 0..self.layers {
            v.extend([(q, d), (kv, d), (kv, d), (d, q), (h, d), (h, d), (d, h)]);
        }
        for c in 0..self.vocab.div_ceil(128) {
            v.push(((self.vocab - c * 128).min(128), d));
        }
        v
    }
    /// Lengths of every quantize_vec_i16 call per token: two RMSNorm tails, K, V, Q,
    /// attention output and SwiGLU output per layer, plus the final RMSNorm.
    pub(crate) fn quantize_lens(&self) -> Vec<usize> {
        let mut v = Vec::new();
        for _ in 0..self.layers {
            v.extend([self.d, self.kv, self.kv, self.q(), self.q(), self.ffn, self.d]);
        }
        v.push(self.d);
        v
    }
}

pub(crate) fn candidates() -> Vec<Geometry> {
    let g = |name, vocab, d, layers, heads, head_dim, kv, ffn| Geometry { name, vocab, d, layers, heads, head_dim, kv, ffn };
    vec![
        g("A stories260K (stock)", 512, 64, 5, 8, 8, 32, 172),
        g("B A with V=256", 256, 64, 5, 8, 8, 32, 172),
        g("C deep-thin", 256, 48, 8, 6, 8, 16, 128),
        g("E fast, 2 heads", 256, 48, 4, 2, 24, 24, 128),
        g("H tiny", 128, 32, 4, 2, 16, 16, 96),
        g("cn1 proposal", 256, 64, 4, 2, 32, 32, 128),
    ]
}

/// Per-unit costs for one mapper, from synthetic fits and the stock profile.
#[derive(Clone, Debug, Default)]
pub(crate) struct Units {
    pub op_form: Option<Form>,
    pub op: Vec<f64>,
    pub nz_frac: f64,
    pub quant: Vec<f64>,
    pub swiglu: Vec<f64>,
    pub rope: Vec<f64>,
    pub softmax: Vec<f64>,
    /// Stock attention glue per token = a*t + b*nnz + c over 40 heads and 5 layers.
    pub att: Vec<f64>,
    pub mul8: f64,
    pub norm_per_call: f64,
    pub sampling: f64,
    pub bank: f64,
    pub other: f64,
    pub nmi_share: f64,
    /// Nonzero attention probabilities per head-position by context length (stock).
    pub density: Vec<f64>,
}

/// Per-dimension attention glue beyond the multiplies, counted from forward.inc:
/// the score loop (about 106 cycles per element with average branches and the JSR)
/// and the value loop (about 90.5 per element, only for nonzero weights).
pub(crate) const ATT_DOT_GLUE: f64 = 106.0;
pub(crate) const ATT_VSUM_GLUE: f64 = 90.5;

pub(crate) fn predict_token(g: &Geometry, u: &Units, t: usize) -> (f64, Vec<(&'static str, f64)>) {
    let form = u.op_form.unwrap_or(Form::Full);
    let dens = u.density.get(t.saturating_sub(1)).or(u.density.last()).copied().unwrap_or(1.0);
    let line = |c: &[f64], x: f64| c[0] * x + c[1];
    let matvec: f64 = g.matvecs().iter().map(|&(r, c)| {
        let (r, c) = (r as f64, c as f64);
        cm::dot(&u.op, &form.features(r, c, c * u.nz_frac))
    }).sum();
    let quant: f64 = g.quantize_lens().iter().map(|&n| line(&u.quant, n as f64)).sum();
    let (l, hh, tf) = (g.layers as f64, g.heads as f64, t as f64);
    let norm = (2.0 * l + 1.0) * u.norm_per_call * g.d as f64 / 64.0;
    let silu = l * line(&u.swiglu, g.ffn as f64);
    let rope = if t > 1 { l * (line(&u.rope, g.q() as f64 / 8.0) + line(&u.rope, g.kv as f64 / 8.0)) } else { 0.0 };
    let nnz_head = tf * dens;
    let softmax = l * hh * (u.softmax[0] * tf + u.softmax[1] * nnz_head + u.softmax[2]);
    let per_dim = ATT_DOT_GLUE + u.mul8 + (ATT_VSUM_GLUE + u.mul8) * dens;
    let att = l * hh * tf * (u.att[0] / 40.0 + u.att[1] * dens + (g.head_dim as f64 - 8.0) * per_dim) + l * u.att[2] / 5.0;
    let sampling = u.sampling * g.vocab as f64 / 512.0;
    let bank = u.bank * l / 5.0;
    let other = u.other * l * g.d as f64 / (5.0 * 64.0);
    let main = matvec + quant + norm + silu + rope + softmax + att + sampling + bank + other;
    let total = main / (1.0 - u.nmi_share);
    let parts = vec![
        ("matvec ops", matvec),
        ("activation requantization", quant),
        ("RMSNorm (scaled from d=64)", norm),
        ("SwiGLU", silu),
        ("RoPE", rope),
        ("softmax", softmax),
        ("attention scores, V sum, KV", att),
        ("sampling", sampling),
        ("bank switching", bank),
        ("other glue", other),
        ("NMI", total - main),
    ];
    (total, parts)
}

fn coefs(v: &Value) -> Vec<f64> {
    v["coefficients"].as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default()
}

fn stock_ops(run: &MapperRun) -> Vec<Op> {
    cm::matvec_ops(&run.prof)
        .into_iter()
        .map(|o| Op { rows: o.rows, cols: o.cols, nz: o.nz, cycles: o.cycles, zero: -1.0 })
        .collect()
}

fn stock_vec(run: &MapperRun, kernel: &'static str) -> Vec<VecSample> {
    let p = &run.prof;
    p.samples
        .iter()
        .filter(|s| cm::name_of(p, s) == kernel)
        // RoPE returns early at position 0; those calls are not per-head work.
        .filter(|s| kernel != "rope_inplace" || s.pos > 0)
        .map(|s| VecSample { kernel, len: s.len as f64, nnz: s.children as f64, cycles: s.cycles as f64 })
        .collect()
}

fn vec_feats(kernel: &str, s: &VecSample) -> Vec<f64> {
    if kernel == "softmax_u8" { vec![s.len, s.nnz, 1.0] } else { vec![s.len, 1.0] }
}

/// Synthetic fit for one vector kernel, its leave-one-length-out errors, the stock-only
/// fit's error on the synthetic lengths, and the synthetic fit's error on stock calls.
fn vector_report(kernel: &'static str, synth: &[VecSample], stock: &[VecSample]) -> (Vec<f64>, Value) {
    let obs = |v: &[VecSample]| -> Vec<Obs> {
        v.iter().filter(|s| s.kernel == kernel).map(|s| (format!("len={:03}", s.len), vec_feats(kernel, s), s.cycles)).collect()
    };
    let (so, to) = (obs(synth), obs(stock));
    let terms: &[&str] = if kernel == "softmax_u8" { &["len", "nnz", "1"] } else { &["len", "1"] };
    let synth_fit = cm::fit_and_validate(kernel, terms, &so);
    let c = coefs(&synth_fit);
    let err_on = |coef: &[f64], o: &[Obs]| -> Value {
        if coef.is_empty() || o.is_empty() {
            return Value::Null;
        }
        let p: f64 = o.iter().map(|x| cm::dot(coef, &x.1)).sum();
        let m: f64 = o.iter().map(|x| x.2).sum();
        let worst = o.iter().map(|x| (cm::dot(coef, &x.1) - x.2) / x.2 * 100.0).fold(0.0f64, |a, b| if b.abs() > a.abs() { b } else { a });
        json!({"total_pct": round3((p - m) / m * 100.0), "worst_call_pct": round3(worst), "n": o.len()})
    };
    let stock_coef = least_squares(&to.iter().map(|o| o.1.clone()).collect::<Vec<_>>(), &to.iter().map(|o| o.2).collect::<Vec<_>>());
    let stock_on_synth = match &stock_coef {
        Ok(sc) => json!({"coefficients": sc.iter().map(|v| round3(*v)).collect::<Vec<_>>(), "error_on_synthetic": err_on(sc, &so)}),
        Err(e) => json!({"error": e}),
    };
    (c.clone(), json!({
        "synthetic_fit": synth_fit,
        "stock_only_fit": stock_on_synth,
        "synthetic_fit_error_on_stock_calls": err_on(&c, &to),
    }))
}

struct MapperData {
    label: &'static str,
    harness_sha: String,
    ops: Vec<OpSample>,
    vecs: Vec<VecSample>,
    stock: MapperRun,
}

fn analyze(m: &MapperData) -> (Value, Units) {
    let run = &m.stock;
    let p = &run.prof;
    let stock = stock_ops(run);
    let synth: Vec<Op> = m.ops.iter().map(|o| Op { rows: o.rows, cols: o.cols, nz: o.nz, cycles: o.cycles, zero: o.zero_frac }).collect();
    let all: Vec<Op> = synth.iter().chain(&stock).cloned().collect();
    let xy = |ops: &[&Op], f: Form| -> (Vec<Vec<f64>>, Vec<f64>) {
        (ops.iter().map(|o| f.features(o.rows, o.cols, o.nz)).collect(), ops.iter().map(|o| o.cycles).collect())
    };
    let srefs: Vec<&Op> = stock.iter().collect();
    let yrefs: Vec<&Op> = synth.iter().collect();

    // (a) The E1 stock-only fit applied to the synthetic shapes.
    let (sx, sy) = xy(&srefs, Form::Nz);
    let e1 = least_squares(&sx, &sy).unwrap_or_default();
    let e1_shape = group_errors(&e1, Form::Nz, &yrefs, &shape_key);
    let e1_zero = group_errors(&e1, Form::Nz, &yrefs, &|o| format!("zero={:.2}", o.zero));
    let e1_rows = group_errors(&e1, Form::Nz, &yrefs, &|o| format!("rows={:03}", o.rows));
    let as_res = |v: Vec<(String, usize, f64)>| -> Vec<(String, usize, Result<f64, String>)> { v.into_iter().map(|(k, n, e)| (k, n, Ok(e))).collect() };
    let e1_ops: Vec<f64> = synth.iter().map(|o| (cm::dot(&e1, &Form::Nz.features(o.rows, o.cols, o.nz)) - o.cycles) / o.cycles * 100.0).collect();
    // Accumulate pass and rescale sub-models from stock, on synthetic calls.
    let pass_obs: Vec<(f64, f64, f64, f64)> = m.ops.iter().flat_map(|o| o.passes.iter().map(move |&(c, z, y)| (o.rows, c, z, y))).collect();
    let stock_fits = cm::fits_for(run);
    let pass_c = coefs(&stock_fits["matvec_accumulate_pass"]);
    let resc_c = coefs(&stock_fits["rescale_rows"]);
    let pass_err = if pass_c.len() == 4 {
        let pr: f64 = pass_obs.iter().map(|&(r, c, z, _)| cm::dot(&pass_c, &[r * z, z, c, 1.0])).sum();
        let me: f64 = pass_obs.iter().map(|o| o.3).sum();
        json!(round3((pr - me) / me * 100.0))
    } else { Value::Null };
    let resc_err = if resc_c.len() == 2 {
        let pr: f64 = m.ops.iter().map(|o| resc_c[0] * o.rows + resc_c[1]).sum();
        let me: f64 = m.ops.iter().map(|o| o.rescale).sum();
        json!(round3((pr - me) / me * 100.0))
    } else { Value::Null };
    let old = json!({
        "model": "E1 full op = a*rows*nz + b*rows + c*nz + d, OLS on stock ops only",
        "coefficients": e1.iter().map(|v| round3(*v)).collect::<Vec<_>>(),
        "by_shape": summarize(&as_res(e1_shape)),
        "by_zero_fraction": summarize(&as_res(e1_zero)),
        "by_rows": summarize(&as_res(e1_rows)),
        "per_op_mean_abs_pct": round3(e1_ops.iter().map(|v| v.abs()).sum::<f64>() / e1_ops.len().max(1) as f64),
        "per_op_worst_pct": round3(e1_ops.iter().cloned().fold(0.0, |a, b| if b.abs() > a.abs() { b } else { a })),
        "stock_accumulate_pass_model_total_error_on_synthetic_passes_pct": pass_err,
        "stock_rescale_model_total_error_on_synthetic_ops_pct": resc_err,
    });

    // (b) Refits on synthetic plus stock ops.
    // The brief form has no nz term, so it is also fitted on dense ops only (synthetic
    // zero fraction 0 plus stock), where cols and nz nearly coincide.
    let dense: Vec<Op> = all.iter().filter(|o| o.zero <= 0.0).cloned().collect();
    let mut refits = serde_json::Map::new();
    for (form, set, tag) in [(Form::Brief, &all, ""), (Form::Brief, &dense, "_dense"), (Form::Nz, &all, ""), (Form::Full, &all, "")] {
        for relative in [false, true] {
            let all = set;
            let refs: Vec<&Op> = all.iter().collect();
            let (x, y) = xy(&refs, form);
            let c = fit(&x, &y, relative);
            let key = format!("{:?}{tag}_{}", form, if relative { "relative" } else { "ols" }).to_lowercase();
            refits.insert(key, json!({
                "model": form.name(),
                "weighting": if relative { "relative error (rows divided by measured cycles)" } else { "ordinary least squares on cycles" },
                "terms": form.terms(),
                "coefficients": c.as_ref().map(|c| json!(c.iter().map(|v| round3(*v)).collect::<Vec<_>>())).unwrap_or_else(|e| json!(e)),
                "leave_one_shape_out": summarize(&leave_group_out(form, all, relative, &shape_key)),
                "leave_one_row_count_out": summarize(&leave_group_out(form, all, relative, &|o| format!("rows={:03}", o.rows))),
                "leave_one_col_count_out": summarize(&leave_group_out(form, all, relative, &|o| format!("cols={:03}", o.cols))),
            }));
        }
    }
    // Calibration: fit on synthetic only, predict the in-ROM stock ops.
    let (yx, yy) = xy(&yrefs, Form::Full);
    let synth_only = fit(&yx, &yy, true).unwrap_or_default();
    let calib = group_errors(&synth_only, Form::Full, &srefs, &shape_key);
    let full_rel = fit(&xy(&all.iter().collect::<Vec<_>>(), Form::Full).0, &xy(&all.iter().collect::<Vec<_>>(), Form::Full).1, true).unwrap_or_default();

    // Rescale per row: synthetic, with and without the mean shift.
    let resc_obs: Vec<Obs> = m.ops.iter().map(|o| (format!("rows={:03}", o.rows), vec![o.rows, 1.0], o.rescale)).collect();
    let resc_shift: Vec<Obs> = m.ops.iter().map(|o| (format!("rows={:03}", o.rows), vec![o.rows, o.rows * o.mean_shift, 1.0], o.rescale)).collect();
    let mean_shift = m.ops.iter().map(|o| o.mean_shift).sum::<f64>() / m.ops.len().max(1) as f64;

    // Vector kernels.
    let mut vreport = serde_json::Map::new();
    let mut vc = BTreeMap::new();
    for k in ["quantize_vec_i16", "swiglu_q11", "rope_inplace", "softmax_u8"] {
        let (c, r) = vector_report(k, &m.vecs, &stock_vec(run, k));
        vc.insert(k, c);
        vreport.insert(k.to_string(), r);
    }

    // Units for token predictions.
    let n = p.tokens.len() as f64;
    let sum_cat = |c: u8| p.tokens.iter().map(|t| t.cats[c as usize] as f64).sum::<f64>() / n;
    let nnz = cm::token_nonzero_probs(p);
    let (mut nzs, mut cols) = (0.0, 0.0);
    for s in p.samples.iter().filter(|s| cm::ACCUM.contains(&cm::name_of(p, s))) {
        nzs += s.nz as f64;
        cols += s.cols as f64;
    }
    let idx = |name: &str| p.map.names.iter().position(|x| x == name);
    // Inclusive cycles less the caller's 6-cycle JSR, which ATT_DOT_GLUE already counts. Since
    // Wave 76 mul8x8_u on SXROM calls the quarter-square core, which exclusive cycles omit.
    let mul8 = idx("mul8x8_u").map_or(0.0, |i| p.incl[i] as f64 / p.calls[i].max(1) as f64 - 6.0);
    let norm_calls = idx("rmsnorm_quant").map_or(1.0, |i| p.calls[i].max(1) as f64);
    let other = p.tokens.iter().map(|t| t.cats[CAT_NONE as usize] as f64 - t.att_glue as f64).sum::<f64>() / n;
    let units = Units {
        op_form: Some(Form::Full),
        op: full_rel.clone(),
        nz_frac: nzs / cols.max(1.0),
        quant: vc["quantize_vec_i16"].clone(),
        swiglu: vc["swiglu_q11"].clone(),
        rope: vc["rope_inplace"].clone(),
        softmax: vc["softmax_u8"].clone(),
        att: {
            let a = coefs(&stock_fits["attention_glue_per_token_nnz"]);
            let b = coefs(&stock_fits["attention_glue_per_token"]);
            if a.len() == 3 { a } else if b.len() == 2 { vec![b[0], 0.0, b[1]] } else { vec![0.0; 3] }
        },
        mul8,
        norm_per_call: sum_cat(CAT_NORM) * n / norm_calls,
        sampling: sum_cat(CAT_SAMPLING),
        bank: sum_cat(CAT_BANK),
        other,
        nmi_share: p.tokens.iter().map(|t| t.nmi as f64).sum::<f64>() / p.tokens.iter().map(|t| t.total as f64).sum::<f64>(),
        density: p.tokens.iter().zip(&nnz).map(|(t, z)| z / (40.0 * (t.pos + 1) as f64)).collect(),
    };

    // Composition check on the stock geometry against measured stock tokens.
    let stock_g = &candidates()[0];
    let check: Vec<Value> = p.tokens.iter().zip(&run.token_cycles).map(|(t, &c)| {
        let (pred, _) = predict_token(stock_g, &units, t.pos + 1);
        json!({"t": t.pos + 1, "measured": c, "predicted": pred.round(), "pct": round3((pred - c as f64) / c as f64 * 100.0)})
    }).collect();
    let worst_check = check.iter().filter_map(|v| v["pct"].as_f64()).fold(0.0f64, |a, b| a.max(b.abs()));

    let report = json!({
        "mapper": m.label,
        "harness_rom_sha256": m.harness_sha,
        "stock_rom_sha256": run.sha,
        "stock_parity": {"tier": "T2", "exact_tokens": run.parity, "of": p.tokens.len()},
        "synthetic_ops": m.ops.len(),
        "synthetic_parity": "every synthetic op and vector call matched the Rust integer reference exactly",
        "e1_stock_fit_on_synthetic": old,
        "refits": refits,
        "synthetic_only_full_relative_fit": synth_only.iter().map(|v| round3(*v)).collect::<Vec<_>>(),
        "synthetic_only_fit_error_on_stock_ops": summarize(&as_res(calib)),
        "rescale_per_row_synthetic": cm::fit_and_validate("rescale cycles = a*rows + b", &["rows", "1"], &resc_obs),
        "rescale_per_row_with_shift": cm::fit_and_validate("rescale cycles = a*rows + b*rows*mean_shift + c", &["rows", "rows*shift", "1"], &resc_shift),
        "synthetic_mean_rescale_shift": round3(mean_shift),
        "vector_kernels": vreport,
        "units": {
            "op_full_relative": units.op.iter().map(|v| round3(*v)).collect::<Vec<_>>(),
            "nonzero_column_fraction_stock": round3(units.nz_frac),
            "mul8x8_u_cycles_per_call_stock": round3(units.mul8),
            "rmsnorm_own_cycles_per_call_stock": round3(units.norm_per_call),
            "nmi_share_stock": round3(units.nmi_share),
            "attention_glue_stock_fit": units.att.iter().map(|v| round3(*v)).collect::<Vec<_>>(),
        },
        "composition_check_on_stock": {"worst_abs_pct": round3(worst_check), "tokens": check},
    });
    (report, units)
}

fn grid_jobs(quick: bool) -> (Vec<usize>, Vec<usize>, Vec<f64>) {
    if quick {
        (vec![16, 64, 172], vec![16, 64, 172], vec![0.0, 0.5])
    } else {
        let g = vec![16, 32, 48, 64, 96, 128, 172];
        (g.clone(), g, vec![0.0, 0.25, 0.5])
    }
}

pub fn run_profile_synth(args: &[String]) -> Result<(), String> {
    let mut repo = std::env::current_dir().map_err(|e| e.to_string())?;
    let (mut out, mut work, mut stock_tokens, mut seeds, mut quick) = (None, None, 24usize, 1u64, false);
    let mut i = 0;
    while i < args.len() {
        let next = || args.get(i + 1).cloned().ok_or(format!("{} needs a value", args[i]));
        match args[i].as_str() {
            "--out" => out = Some(PathBuf::from(next()?)),
            "--work-dir" => work = Some(PathBuf::from(next()?)),
            "--repo-root" => repo = PathBuf::from(next()?),
            "--stock-tokens" => stock_tokens = next()?.parse().map_err(|e| format!("--stock-tokens: {e}"))?,
            "--seeds" => seeds = next()?.parse().map_err(|e| format!("--seeds: {e}"))?,
            "--quick" => {
                quick = true;
                i += 1;
                continue;
            }
            other => return Err(format!("unknown flag for profile-synth: {other}")),
        }
        i += 2;
    }
    if !(3..=84).contains(&stock_tokens) || !(1..=8).contains(&seeds) {
        return Err("--stock-tokens must be 3..84 and --seeds 1..8".into());
    }
    let work = work.unwrap_or_else(|| repo.join("build/profile/synth"));
    let out = out.unwrap_or_else(|| repo.join("build/profile/synth-geometry.json"));
    let mut iref = IntTransformer::load(&repo.join("tables"))?;
    let pool = pools(&iref);
    let expect = iref.expected_tuples(&[1], stock_tokens);
    let (rows, cols, zeros) = grid_jobs(quick);
    let mut mappers = Vec::new();
    let mut predictions = Vec::new();
    for (mapper, target, label) in [("sxrom", "stock-sxrom", "SXROM"), ("mmc5", "stock-mmc5", "MMC5")] {
        let h = link_harness(&repo, &work, mapper, label)?;
        let mut ops = Vec::new();
        let mut seed = 0x5EED_0000u64;
        for &r in &rows {
            for &c in &cols {
                for &z in &zeros {
                    for _ in 0..seeds {
                        seed += 1;
                        ops.push(run_matvec(&h, &iref, &pool, r, c, z, seed)?);
                    }
                }
            }
        }
        println!("{label}: {} synthetic matvec ops exact against the integer reference", ops.len());
        let mut vecs = Vec::new();
        let lens = [16usize, 24, 32, 48, 64, 96, 128, 172];
        for &n in &lens {
            seed += 1;
            for spread in [300, 3000, 12000] {
                seed += 1;
                vecs.push(run_vector(&h, &mut iref, 3, n, spread, seed)?);
            }
            seed += 1;
            vecs.push(run_vector(&h, &mut iref, 4, n, 6000, seed)?);
        }
        for heads in [1usize, 2, 3, 4, 6, 8] {
            seed += 1;
            vecs.push(run_vector(&h, &mut iref, 5, heads, 16000, seed)?);
        }
        for len in [1usize, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 84] {
            for spread in [200, 800, 3000] {
                seed += 1;
                vecs.push(run_vector(&h, &mut iref, 2, len, spread, seed)?);
            }
        }
        println!("{label}: {} synthetic vector-kernel calls exact against the integer reference", vecs.len());
        let stock = cm::profile_mapper(&repo, &repo.join("build/profile"), target, label, &expect)?;
        let data = MapperData { label, harness_sha: h.sha.clone(), ops, vecs, stock };
        let (report, units) = analyze(&data);
        print_summary(&report);
        for g in candidates() {
            let rows: Vec<Value> = [1usize, 24, 64].iter().map(|&t| {
                let (c, parts) = predict_token(&g, &units, t);
                json!({"t": t, "cycles": c.round(), "seconds": round3(c / NTSC_CLOCK_HZ),
                    "parts": parts.iter().map(|(k, v)| json!({"part": k, "cycles": v.round()})).collect::<Vec<_>>()})
            }).collect();
            predictions.push(json!({"mapper": label, "geometry": format!("{:?}", g), "name": g.name,
                "kind": "model prediction, no ROM exists, no parity tier", "at": rows}));
        }
        let mut report = report;
        report["synthetic_ops_raw"] = json!(data.ops.iter().map(|o| json!([o.rows, o.cols, o.nz, o.zero_frac, o.cycles, o.rescale, round3(o.mean_shift)])).collect::<Vec<_>>());
        report["synthetic_vector_raw"] = json!(data.vecs.iter().map(|v| json!([v.kernel, v.len, v.nnz, v.cycles])).collect::<Vec<_>>());
        mappers.push(report);
    }
    for p in &predictions {
        let at = p["at"].as_array().cloned().unwrap_or_default();
        println!("  [predicted] {:<5} {:<24} t=1 {:>6} s  t=24 {:>6} s  t=64 {:>6} s", p["mapper"].as_str().unwrap_or(""),
            p["name"].as_str().unwrap_or(""), at[0]["seconds"], at[1]["seconds"], at[2]["seconds"]);
    }
    let report = json!({
        "schema_version": "1.0",
        "command": "profile-synth",
        "grid": {"rows": rows, "cols": cols, "zero_fractions": zeros, "seeds": seeds},
        "stock_tokens": stock_tokens,
        "clock_hz": NTSC_CLOCK_HZ,
        "mappers": mappers,
        "predictions": predictions,
    });
    if let Some(dir) = out.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    fs::write(&out, serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?).map_err(|e| format!("{}: {e}", out.display()))?;
    println!("Synthetic-geometry report written to {}", out.display());
    Ok(())
}

fn print_summary(r: &Value) {
    println!("=== {} synthetic geometry ===", r["mapper"].as_str().unwrap_or(""));
    let o = &r["e1_stock_fit_on_synthetic"];
    println!("  E1 stock fit on synthetic: by shape mean {}% worst {}; per-op mean {}% worst {}%; pass model {}%, rescale model {}%",
        o["by_shape"]["mean_abs_pct"], o["by_shape"]["worst"], o["per_op_mean_abs_pct"], o["per_op_worst_pct"],
        o["stock_accumulate_pass_model_total_error_on_synthetic_passes_pct"], o["stock_rescale_model_total_error_on_synthetic_ops_pct"]);
    if let Some(m) = r["refits"].as_object() {
        for (k, f) in m {
            println!("  refit {:<16} coef={} shape-out worst={} rows-out worst={} cols-out worst={}", k, f["coefficients"],
                f["leave_one_shape_out"]["worst"], f["leave_one_row_count_out"]["worst"], f["leave_one_col_count_out"]["worst"]);
        }
    }
    println!("  synthetic-only fit on stock ops: {}", r["synthetic_only_fit_error_on_stock_ops"]["per_group"]);
    println!("  composition check on stock: worst {}%", r["composition_check_on_stock"]["worst_abs_pct"]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passes_fit_one_bank_window() {
        assert_eq!(split_passes(64, 172), vec![(0, 172)]);
        assert_eq!(split_passes(172, 172), vec![(0, 95), (95, 77)]);
        assert_eq!(split_passes(128, 128), vec![(0, 128)]);
        assert_eq!(split_passes(128, 172), vec![(0, 128), (128, 44)]);
        for (r, c) in [(16, 172), (96, 172), (172, 96), (172, 16)] {
            let p = split_passes(r, c);
            assert_eq!(p.iter().map(|x| x.1).sum::<usize>(), c);
            assert!(p.iter().all(|x| x.1 * r <= BANK));
        }
    }

    #[test]
    fn activations_have_full_scale_and_the_requested_zeros() {
        for (n, zf) in [(16, 0.0), (64, 0.25), (172, 0.5)] {
            let mut rng = Rng::new(7);
            let x = synth_activations(&mut rng, n, zf);
            assert_eq!(x.len(), n);
            assert_eq!(x.iter().map(|v| v.unsigned_abs()).max(), Some(127));
            assert!(x.iter().all(|&v| v != -128));
            let zeros = x.iter().filter(|&&v| v == 0).count();
            assert!(zeros >= (zf * n as f64).round() as usize, "{n} {zf} {zeros}");
            assert!(zeros <= (zf * n as f64).round() as usize + n / 8);
        }
    }

    #[test]
    fn full_form_is_identifiable_on_a_grid_and_held_out_groups_are_exact() {
        let truth = [64.0, 0.5, 1100.0, 120.0, 20.0, 900.0];
        let mut ops = Vec::new();
        for r in [16.0, 64.0, 172.0] {
            for c in [16.0, 64.0, 172.0] {
                for nz in [c, (c * 0.5f64).round()] {
                    let cycles = cm::dot(&truth, &Form::Full.features(r, c, nz));
                    ops.push(Op { rows: r, cols: c, nz, cycles, zero: 0.0 });
                }
            }
        }
        for relative in [false, true] {
            let (x, y): (Vec<_>, Vec<_>) = ops.iter().map(|o| (Form::Full.features(o.rows, o.cols, o.nz), o.cycles)).unzip();
            let c = fit(&x, &y, relative).unwrap();
            for (g, w) in c.iter().zip(truth) {
                assert!((g - w).abs() < 1e-6 * w.abs().max(1.0), "{c:?}");
            }
            for (_, _, e) in leave_group_out(Form::Full, &ops, relative, &shape_key) {
                assert!(e.unwrap().abs() < 1e-6);
            }
        }
        // Stock-like shapes (cols = 64 for most) leave the brief form singular.
        let stock: Vec<Op> = [(32.0, 64.0), (64.0, 64.0), (128.0, 64.0), (172.0, 64.0)]
            .iter()
            .map(|&(r, c)| Op { rows: r, cols: c, nz: c, cycles: r * c, zero: -1.0 })
            .collect();
        let (x, y): (Vec<_>, Vec<_>) = stock.iter().map(|o| (Form::Brief.features(o.rows, o.cols, o.nz), o.cycles)).unzip();
        assert!(fit(&x, &y, false).is_err());
    }

    #[test]
    fn stock_geometry_matches_the_cartridge_call_counts() {
        let g = &candidates()[0];
        let mv = g.matvecs();
        // 7 per layer plus four 128-row classifier chunks: 39 rescale calls per token.
        assert_eq!(mv.len(), 39);
        assert_eq!(mv.iter().map(|&(r, c)| r * c).sum::<usize>(), 259_328);
        // 36 quantize_vec_i16 calls per token (2880 over 80 tokens in the stock profile).
        assert_eq!(g.quantize_lens().len(), 36);
        let h = candidates().into_iter().find(|g| g.name.starts_with("H")).unwrap();
        assert_eq!(h.matvecs().last(), Some(&(128, 32)));
        assert_eq!(h.q(), 32);
    }

    #[test]
    fn token_prediction_adds_up_and_scales_with_context() {
        let u = Units {
            op_form: Some(Form::Nz),
            op: vec![64.0, 1100.0, 100.0, 1000.0],
            nz_frac: 1.0,
            quant: vec![100.0, 500.0],
            swiglu: vec![2000.0, 1000.0],
            rope: vec![12000.0, 100.0],
            softmax: vec![120.0, 400.0, 1600.0],
            att: vec![140_000.0, 1600.0, 600_000.0],
            mul8: 196.0,
            norm_per_call: 140_000.0,
            sampling: 37_000.0,
            bank: 1000.0,
            other: 80_000.0,
            nmi_share: 0.06,
            density: vec![1.0; 84],
        };
        let g = &candidates()[0];
        let (t1, parts) = predict_token(g, &u, 1);
        let (t24, _) = predict_token(g, &u, 24);
        assert!((parts.iter().map(|p| p.1).sum::<f64>() - t1).abs() < 1e-6 * t1);
        assert!(t24 > t1);
        // Each extra head dimension adds the per-dimension glue and multiplies once per
        // head-position; head width 8 (stock) adds nothing.
        let mut wide = g.clone();
        wide.head_dim = 16;
        let att = |g: &Geometry| predict_token(g, &u, 24).1.iter().find(|p| p.0.starts_with("attention")).unwrap().1;
        let per_dim = ATT_DOT_GLUE + ATT_VSUM_GLUE + 2.0 * u.mul8;
        assert!((att(&wide) - att(g) - 5.0 * 8.0 * 24.0 * 8.0 * per_dim).abs() < 1e-6);
    }
}
