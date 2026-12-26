//! Cost-model calibration (`tokens4nes-cli profile`).
//!
//! Builds the stock SXROM and MMC5 cartridges again with ld65 label files (the ROM
//! bytes must match `build/`), runs a few generated tokens of each in the Rust emulator
//! with the routine profiler attached, checks every token against the host integer
//! reference (T2), fits small linear cost models by least squares, validates them by
//! leave-one-shape-out (matvecs) and leave-one-t-out (attention), and writes a JSON
//! report. Host tooling only.

use crate::nes2::sha256_hex;
use crate::nes_emu::{run_nes_rom, RunConfig, NTSC_CLOCK_HZ};
use crate::profiler::*;
use crate::ref_model::IntTransformer;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

/// Ordinary least squares through the normal equations (X'X) b = X'y.
/// Columns are scaled to unit max magnitude before the solve and the result is
/// unscaled, which keeps the 4x4 systems used here well conditioned.
pub fn least_squares(x: &[Vec<f64>], y: &[f64]) -> Result<Vec<f64>, String> {
    let n = x.len();
    if n == 0 || n != y.len() {
        return Err("least squares needs matching, nonempty X and y".into());
    }
    let k = x[0].len();
    if x.iter().any(|r| r.len() != k) || k == 0 {
        return Err("least squares rows must have the same nonzero width".into());
    }
    if n < k {
        return Err(format!("least squares is underdetermined ({n} samples, {k} terms)"));
    }
    let scale: Vec<f64> = (0..k)
        .map(|j| x.iter().map(|r| r[j].abs()).fold(0.0, f64::max))
        .map(|s| if s > 0.0 { s } else { 1.0 })
        .collect();
    // Augmented normal matrix [X'X | X'y] in scaled coordinates.
    let mut a = vec![vec![0.0f64; k + 1]; k];
    for (row, &yi) in x.iter().zip(y) {
        for i in 0..k {
            let xi = row[i] / scale[i];
            for j in 0..k {
                a[i][j] += xi * row[j] / scale[j];
            }
            a[i][k] += xi * yi;
        }
    }
    let norm = a.iter().flat_map(|r| r[..k].iter()).fold(0.0f64, |m, v| m.max(v.abs()));
    for c in 0..k {
        let p = (c..k)
            .max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))
            .unwrap();
        if a[p][c].abs() <= 1e-12 * norm.max(1.0) {
            return Err("least squares system is singular (terms are not independent)".into());
        }
        a.swap(c, p);
        let (before, rest) = a.split_at_mut(c);
        let (pivot, after) = rest.split_first_mut().unwrap();
        for row in before.iter_mut().chain(after) {
            let f = row[c] / pivot[c];
            for (value, &basis) in row[c..].iter_mut().zip(&pivot[c..]) {
                *value -= f * basis;
            }
        }
    }
    Ok((0..k).map(|i| a[i][k] / a[i][i] / scale[i]).collect())
}

pub(crate) fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// One observation: group key (shape or context length), features, measured cycles.
pub(crate) type Obs = (String, Vec<f64>, f64);

/// Fit on all observations, then hold out each group in turn and predict it from a
/// fit on the others. Reports the error of the group's total predicted cycles and the
/// per-observation mean and max absolute percentage errors.
pub(crate) fn fit_and_validate(name: &str, terms: &[&str], obs: &[Obs]) -> Value {
    let x: Vec<Vec<f64>> = obs.iter().map(|o| o.1.clone()).collect();
    let y: Vec<f64> = obs.iter().map(|o| o.2).collect();
    let coef = match least_squares(&x, &y) {
        Ok(c) => c,
        Err(e) => return json!({"name": name, "error": e}),
    };
    let fit_err: Vec<f64> = obs.iter().map(|o| (dot(&coef, &o.1) - o.2) / o.2).collect();
    let mut groups: Vec<String> = obs.iter().map(|o| o.0.clone()).collect();
    groups.sort();
    groups.dedup();
    let mut held = Vec::new();
    let mut worst: f64 = 0.0;
    for g in &groups {
        let (test, train): (Vec<&Obs>, Vec<&Obs>) = obs.iter().partition(|o| &o.0 == g);
        let tx: Vec<Vec<f64>> = train.iter().map(|o| o.1.clone()).collect();
        let ty: Vec<f64> = train.iter().map(|o| o.2).collect();
        match least_squares(&tx, &ty) {
            Ok(c) => {
                let meas: f64 = test.iter().map(|o| o.2).sum();
                let pred: f64 = test.iter().map(|o| dot(&c, &o.1)).sum();
                let per: Vec<f64> = test.iter().map(|o| ((dot(&c, &o.1) - o.2) / o.2).abs() * 100.0).collect();
                let total_err = (pred - meas) / meas * 100.0;
                worst = worst.max(total_err.abs());
                held.push(json!({
                    "held_out": g, "n": test.len(),
                    "measured_cycles": meas, "predicted_cycles": pred.round(),
                    "total_error_pct": round3(total_err),
                    "mean_abs_error_pct": round3(per.iter().sum::<f64>() / per.len() as f64),
                    "max_abs_error_pct": round3(per.iter().cloned().fold(0.0, f64::max)),
                }));
            }
            Err(e) => {
                worst = f64::INFINITY;
                held.push(json!({"held_out": g, "n": test.len(), "error": e}));
            }
        }
    }
    json!({
        "name": name,
        "terms": terms,
        "coefficients": coef.iter().map(|c| round3(*c)).collect::<Vec<_>>(),
        "n": obs.len(),
        "groups": groups.len(),
        "fit_mean_abs_error_pct": round3(fit_err.iter().map(|e| e.abs() * 100.0).sum::<f64>() / fit_err.len() as f64),
        "held_out": held,
        "worst_held_out_total_error_pct": if worst.is_finite() { json!(round3(worst)) } else { Value::Null },
        "within_10_pct": worst <= 10.0,
    })
}

pub(crate) fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

pub(crate) const ACCUM: [&str; 4] = [
    "matvec_qsq_accum_pass",
    "matvec_qsq_accum_strided",
    "matvec_mmc5_accum_pass",
    "matvec_mmc5_accum_strided",
];
pub(crate) const ZERO: [&str; 2] = ["matvec_zero_acc", "matvec_mmc5_zero_acc"];
pub(crate) const FINISH: [&str; 2] = ["matvec_qsq_finish_bias", "matvec_mmc5_finish_corr"];
pub(crate) const RESCALE: &str = "matvec_rescale_rows";
const SAMPLING: [&str; 5] = ["argmax_512", "sample_top4_temp", "apply_rep_penalty", "stock_apply_dry", "dry_penalize"];

pub(crate) fn category(name: &str) -> u8 {
    if ACCUM.contains(&name) || (name.starts_with("RAM_") && name.contains("STUB")) {
        CAT_MATVEC_ACCUM
    } else if ZERO.contains(&name) || FINISH.contains(&name) || name == RESCALE {
        CAT_MATVEC_ROW
    } else if name.starts_with("mapper_set_") {
        CAT_BANK
    } else if name == "rmsnorm_quant" {
        CAT_NORM
    } else if name == "softmax_u8" {
        CAT_SOFTMAX
    } else if name == "rope_inplace" {
        CAT_ROPE
    } else if name == "swiglu_q11" {
        CAT_SILU
    } else if name == "quantize_vec_i16" {
        CAT_QUANT
    } else if SAMPLING.contains(&name) {
        CAT_SAMPLING
    } else {
        CAT_NONE
    }
}

pub(crate) fn sampled(name: &str) -> bool {
    let c = category(name);
    (c != CAT_NONE && c != CAT_BANK && !name.contains("STUB"))
        || name == "run_matvec_single"
        || name == "forward_pass"
}

/// Assemble with ca65 debug info and link with an ld65 label file into `work`.
/// Debug info changes only the object file; the ROM must equal the one in `build/`.
fn assemble_with_labels(repo: &Path, target: &str, work: &Path) -> Result<(PathBuf, PathBuf, String), String> {
    let (src_rel, cfg_rel, rom_name) = crate::target_spec(target)?;
    fs::create_dir_all(work).map_err(|e| format!("mkdir {}: {}", work.display(), e))?;
    let obj = work.join(format!("{target}.o"));
    let rom = work.join(rom_name);
    let lbl = work.join(format!("{target}.lbl"));
    let ca = Command::new("ca65")
        .current_dir(repo)
        .args(["-g", "-t", "none", "-I"])
        .arg(repo)
        .arg(repo.join(src_rel))
        .arg("-o")
        .arg(&obj)
        .status()
        .map_err(|e| format!("ca65 failed: {e}"))?;
    if !ca.success() {
        return Err(format!("ca65 failed for {target}"));
    }
    let ld = Command::new("ld65")
        .current_dir(repo)
        .arg("-C")
        .arg(repo.join(cfg_rel))
        .arg(&obj)
        .arg("-o")
        .arg(&rom)
        .arg("-Ln")
        .arg(&lbl)
        .status()
        .map_err(|e| format!("ld65 failed: {e}"))?;
    if !ld.success() {
        return Err(format!("ld65 failed for {target}"));
    }
    let built = repo.join("build").join(rom_name);
    let ours = fs::read(&rom).map_err(|e| e.to_string())?;
    let reference = fs::read(&built)
        .map_err(|e| format!("{}: {} (run `tokens4nes-cli build-all` first)", built.display(), e))?;
    if ours != reference {
        return Err(format!("profiled {} differs from {}", rom.display(), built.display()));
    }
    Ok((rom, lbl, sha256_hex(&ours)))
}

pub(crate) struct MapperRun {
    pub label: &'static str,
    pub sha: String,
    pub prof: Profiler,
    pub token_cycles: Vec<u64>,
    pub parity: usize,
}

pub(crate) fn profile_mapper(
    repo: &Path,
    work: &Path,
    target: &str,
    label: &'static str,
    expect: &[(usize, u16, u16)],
) -> Result<MapperRun, String> {
    let (rom, lbl, sha) = assemble_with_labels(repo, target, work)?;
    let labels = parse_label_file(&fs::read_to_string(&lbl).map_err(|e| e.to_string())?)?;
    let zp = fs::read_to_string(repo.join("src/zp_defs.inc")).map_err(|e| e.to_string())?;
    let ram = parse_equates(&zp, |n| n.starts_with("RAM_") && n.contains("STUB"));
    let map = Arc::new(ProfileMap::new(&labels, &ram, category, sampled));
    let res = run_nes_rom(
        &rom,
        RunConfig {
            target_preset: Some(0),
            max_gen_tokens: expect.len(),
            expect: expect.to_vec(),
            profile: Some(map),
            ..Default::default()
        },
    )?;
    let prof = res.profile.ok_or("profiler missing from run result")?;
    let token_cycles: Vec<u64> = res.tokens.iter().map(|t| t.cycles).collect();
    if prof.tokens.len() != token_cycles.len() {
        return Err(format!("{label}: profiler saw {} tokens, emulator {}", prof.tokens.len(), token_cycles.len()));
    }
    for (i, (p, &c)) in prof.tokens.iter().zip(&token_cycles).enumerate() {
        if p.total != c {
            return Err(format!("{label}: token {i} profile sums to {} cycles, emulator measured {c}", p.total));
        }
    }
    Ok(MapperRun { label, sha, parity: res.tokens.len(), prof, token_cycles })
}

pub(crate) fn name_of<'a>(p: &'a Profiler, s: &CallSample) -> &'a str {
    &p.map.names[s.routine as usize]
}

/// A full matvec operation: zero accumulators, one or more accumulate passes,
/// finish (bias or correction) and rescale, grouped in call order.
pub(crate) struct MatvecOp {
    pub rows: f64,
    pub cols: f64,
    pub nz: f64,
    pub cycles: f64,
}

/// Nonzero attention probabilities per token: softmax_u8 calls div24_prob_u8 once per
/// nonzero weight, and the V sum skips zero weights.
pub(crate) fn token_nonzero_probs(p: &Profiler) -> Vec<f64> {
    let mut v = vec![0.0; p.tokens.len()];
    for s in p.samples.iter().filter(|s| name_of(p, s) == "softmax_u8") {
        if let Some(x) = v.get_mut(s.token) {
            *x += s.children as f64;
        }
    }
    v
}

pub(crate) fn matvec_ops(p: &Profiler) -> Vec<MatvecOp> {
    let mut ops = Vec::new();
    let mut cur: Option<MatvecOp> = None;
    for s in &p.samples {
        let n = name_of(p, s);
        if ZERO.contains(&n) {
            cur = Some(MatvecOp { rows: s.rows as f64, cols: 0.0, nz: 0.0, cycles: s.cycles as f64 });
        } else if let Some(op) = cur.as_mut() {
            if ACCUM.contains(&n) {
                op.cols += s.cols as f64;
                op.nz += s.nz as f64;
                op.cycles += s.cycles as f64;
            } else if FINISH.contains(&n) {
                op.cycles += s.cycles as f64;
            } else if n == RESCALE {
                op.cycles += s.cycles as f64;
                ops.push(cur.take().unwrap());
            }
        }
    }
    ops
}

pub(crate) fn fits_for(run: &MapperRun) -> Value {
    let p = &run.prof;
    let accum: Vec<&CallSample> = p.samples.iter().filter(|s| ACCUM.contains(&name_of(p, s))).collect();
    let key = |r: f64, c: f64| format!("{}x{}", r, c);
    let kernel_obs: Vec<Obs> = accum
        .iter()
        .map(|s| {
            let (r, c, z) = (s.rows as f64, s.cols as f64, s.nz as f64);
            (key(r, c), vec![r * z, z, c, 1.0], s.cycles as f64)
        })
        .collect();
    let ops = matvec_ops(p);
    let op_cols: Vec<Obs> = ops
        .iter()
        .map(|o| (key(o.rows, o.cols), vec![o.rows * o.cols, o.rows, o.cols, 1.0], o.cycles))
        .collect();
    let op_nz: Vec<Obs> = ops
        .iter()
        .map(|o| (key(o.rows, o.cols), vec![o.rows * o.nz, o.rows, o.nz, 1.0], o.cycles))
        .collect();
    let per_row = |names: &[&str]| -> Vec<Obs> {
        p.samples
            .iter()
            .filter(|s| names.contains(&name_of(p, s)))
            .map(|s| (format!("rows={}", s.rows), vec![s.rows as f64, 1.0], s.cycles as f64))
            .collect()
    };
    let softmax: Vec<Obs> = p
        .samples
        .iter()
        .filter(|s| name_of(p, s) == "softmax_u8")
        .map(|s| (format!("len={:02}", s.len), vec![s.len as f64, 1.0], s.cycles as f64))
        .collect();
    let softmax_nnz: Vec<Obs> = p
        .samples
        .iter()
        .filter(|s| name_of(p, s) == "softmax_u8")
        .map(|s| (format!("len={:02}", s.len), vec![s.len as f64, s.children as f64, 1.0], s.cycles as f64))
        .collect();
    let nnz = token_nonzero_probs(p);
    let per_t_nnz = |f: &dyn Fn(&TokenProfile) -> u64| -> Vec<Obs> {
        p.tokens
            .iter()
            .zip(&nnz)
            .map(|(t, &z)| (format!("t={:02}", t.pos + 1), vec![(t.pos + 1) as f64, z, 1.0], f(t) as f64))
            .collect()
    };
    let per_t = |f: &dyn Fn(&TokenProfile) -> u64| -> Vec<Obs> {
        p.tokens
            .iter()
            .map(|t| (format!("t={:02}", t.pos + 1), vec![(t.pos + 1) as f64, 1.0], f(t) as f64))
            .collect()
    };
    json!({
        "matvec_accumulate_pass": fit_and_validate(
            "accumulate pass cycles = a*rows*nz + b*nz + c*cols + d (nz = nonzero input columns)",
            &["rows*nz", "nz", "cols", "1"], &kernel_obs),
        "matvec_op_brief_form": fit_and_validate(
            "full matvec op cycles = a*rows*cols + b*rows + c*cols + d",
            &["rows*cols", "rows", "cols", "1"], &op_cols),
        "matvec_op_nz_form": fit_and_validate(
            "full matvec op cycles = a*rows*nz + b*rows + c*nz + d",
            &["rows*nz", "rows", "nz", "1"], &op_nz),
        "zero_accumulators": fit_and_validate("cycles = a*rows + b", &["rows", "1"], &per_row(&ZERO)),
        "finish": fit_and_validate("cycles = a*rows + b", &["rows", "1"], &per_row(&FINISH)),
        "rescale_rows": fit_and_validate("cycles = a*rows + b", &["rows", "1"], &per_row(&[RESCALE])),
        "softmax_per_head": fit_and_validate("softmax_u8 cycles = a*len + b (len = t)", &["len", "1"], &softmax),
        "softmax_per_head_nnz": fit_and_validate(
            "softmax_u8 cycles = a*len + b*nnz + c (nnz = nonzero probabilities, one division each)",
            &["len", "nnz", "1"], &softmax_nnz),
        "attention_glue_per_token_nnz": fit_and_validate(
            "uncategorized attention-phase cycles per token = a*t + b*nnz + c (nnz summed over 40 heads)",
            &["t", "nnz", "1"], &per_t_nnz(&|t| t.att_glue)),
        "token_total_nnz": fit_and_validate("token cycles = a*t + b*nnz + c", &["t", "nnz", "1"],
            &per_t_nnz(&|t| t.total)),
        "attention_glue_per_token": fit_and_validate(
            "uncategorized attention-phase cycles per token = a*t + b",
            &["t", "1"], &per_t(&|t| t.att_glue)),
        "softmax_per_token": fit_and_validate("softmax cycles per token = a*t + b", &["t", "1"],
            &per_t(&|t| t.cats[CAT_SOFTMAX as usize])),
        "bank_switch_per_token": fit_and_validate("bank switching cycles per token = a*t + b", &["t", "1"],
            &per_t(&|t| t.cats[CAT_BANK as usize])),
        "token_total": fit_and_validate("token cycles = a*t + b", &["t", "1"], &per_t(&|t| t.total)),
    })
}

fn breakdown(run: &MapperRun, fits: &Value, idx: usize) -> Value {
    let p = &run.prof;
    let t = &p.tokens[idx];
    let coef: Vec<f64> = fits["matvec_accumulate_pass"]["coefficients"]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_f64()).collect())
        .unwrap_or_default();
    let (mut rz, mut z, mut c) = (0.0, 0.0, 0.0);
    for s in p.samples.iter().filter(|s| s.token == idx && ACCUM.contains(&name_of(p, s))) {
        rz += s.rows as f64 * s.nz as f64;
        z += s.nz as f64;
        c += s.cols as f64;
    }
    let accum = t.cats[CAT_MATVEC_ACCUM as usize] as f64;
    let (inner, column) = if coef.len() == 4 { (coef[0] * rz, coef[1] * z + coef[2] * c) } else { (0.0, 0.0) };
    let cat = |c: u8| t.cats[c as usize] as f64;
    let other = cat(CAT_NONE) - t.att_glue as f64;
    let rows: Vec<(&str, &str, f64)> = vec![
        ("matvec inner multiply-accumulate (a*rows*nz)", "fit split of measured", inner),
        ("matvec per-column overhead (b*nz + c*cols)", "fit split of measured", column),
        ("matvec per-pass fixed cost and fit residual", "fit split of measured", accum - inner - column),
        ("matvec per-row work (zero, finish, rescale)", "measured", cat(CAT_MATVEC_ROW)),
        ("bank switching (mapper_set_*)", "measured", cat(CAT_BANK)),
        ("RMSNorm", "measured", cat(CAT_NORM)),
        ("softmax", "measured", cat(CAT_SOFTMAX)),
        ("RoPE", "measured", cat(CAT_ROPE)),
        ("SwiGLU (SiLU)", "measured", cat(CAT_SILU)),
        ("activation requantization", "measured", cat(CAT_QUANT)),
        ("sampling", "measured", cat(CAT_SAMPLING)),
        ("attention scores, V sum, KV store and call setup", "measured", t.att_glue as f64),
        ("other glue (embedding, residual, copies, runtime, UI)", "measured", other),
        ("NMI (video, audio, input)", "measured", t.nmi as f64),
    ];
    let total = t.total as f64;
    json!({
        "token_index": idx,
        "pos": t.pos,
        "t": t.pos + 1,
        "total_cycles": t.total,
        "seconds": round3(total / NTSC_CLOCK_HZ),
        "macs_rows_times_nz": rz,
        "rows": rows.iter().map(|(n, k, v)| json!({
            "part": n, "kind": k, "cycles": v.round(), "pct": round3(v / total * 100.0)
        })).collect::<Vec<_>>(),
    })
}

fn routine_table(p: &Profiler) -> Vec<Value> {
    let mut idx: Vec<usize> = (0..p.map.names.len()).filter(|&i| p.excl[i] + p.nmi_excl[i] + p.calls[i] > 0).collect();
    idx.sort_by_key(|&i| std::cmp::Reverse(p.excl[i] + p.nmi_excl[i]));
    idx.iter()
        .map(|&i| json!({
            "routine": p.map.names[i],
            "exclusive_cycles": p.excl[i],
            "inclusive_cycles": p.incl[i],
            "calls": p.calls[i],
            "nmi_cycles": p.nmi_excl[i],
        }))
        .collect()
}

fn shape_lists(p: &Profiler) -> Value {
    let mut by: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for s in &p.samples {
        let n = name_of(p, s);
        let v = if ACCUM.contains(&n) || ZERO.contains(&n) || FINISH.contains(&n) || n == RESCALE || n == "run_matvec_single" {
            json!([s.token, s.pos, s.phase, s.layer, s.rows, s.cols, s.nz, s.cycles])
        } else if n == "softmax_u8" {
            json!([s.token, s.pos, s.phase, s.layer, s.len, s.children, s.cycles])
        } else {
            json!([s.token, s.pos, s.phase, s.layer, s.cycles])
        };
        by.entry(n.to_string()).or_default().push(v);
    }
    json!({
        "columns": {
            "matvec": ["token", "pos", "phase", "layer", "rows", "cols", "nz", "cycles"],
            "softmax_u8": ["token", "pos", "phase", "layer", "len", "nnz", "cycles"],
            "other": ["token", "pos", "phase", "layer", "cycles"],
        },
        "calls": by,
    })
}

pub fn run_profile(args: &[String]) -> Result<(), String> {
    let mut repo = std::env::current_dir().map_err(|e| e.to_string())?;
    let mut n_tokens = 8usize;
    let mut out: Option<PathBuf> = None;
    let mut work: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        let next = || args.get(i + 1).cloned().ok_or(format!("{} needs a value", args[i]));
        match args[i].as_str() {
            "--tokens" => n_tokens = next()?.parse().map_err(|e| format!("--tokens: {e}"))?,
            "--out" => out = Some(PathBuf::from(next()?)),
            "--work-dir" => work = Some(PathBuf::from(next()?)),
            "--repo-root" => repo = PathBuf::from(next()?),
            other => return Err(format!("unknown flag for profile: {other}")),
        }
        i += 2;
    }
    if !(3..=84).contains(&n_tokens) {
        return Err("--tokens must be 3..84 (leave-one-t-out needs at least three context lengths)".into());
    }
    let work = work.unwrap_or_else(|| repo.join("build/profile"));
    let out = out.unwrap_or_else(|| work.join("cost-model.json"));
    let mut model = IntTransformer::load(&repo.join("tables"))?;
    let expect = model.expected_tuples(&[1], n_tokens);
    let mut mappers = Vec::new();
    for (target, label) in [("stock-sxrom", "SXROM"), ("stock-mmc5", "MMC5")] {
        let run = profile_mapper(&repo, &work, target, label, &expect)?;
        let fits = fits_for(&run);
        let last = run.prof.tokens.len() - 1;
        let mut at = vec![0, 23.min(last), last];
        at.dedup();
        let bd: Vec<Value> = at.into_iter().map(|i| breakdown(&run, &fits, i)).collect();
        print_summary(&run, &fits, &bd);
        let p = &run.prof;
        let nnz = token_nonzero_probs(p);
        mappers.push(json!({
            "mapper": run.label,
            "rom_sha256": run.sha,
            "parity": {"tier": "T2", "exact_tokens": run.parity, "of": n_tokens},
            "tokens": p.tokens.iter().zip(&run.token_cycles).zip(&nnz).map(|((t, c), z)| json!({
                "pos": t.pos, "t": t.pos + 1, "cycles": c, "nmi_cycles": t.nmi, "nonzero_probs": z,
                "attention_glue_cycles": t.att_glue,
                "phase_cycles_excluding_nmi": t.phase.to_vec(),
            })).collect::<Vec<_>>(),
            "routines": routine_table(p),
            "per_call": shape_lists(p),
            "fits": fits,
            "breakdown": bd,
        }));
    }
    let report = json!({
        "schema_version": "1.0",
        "command": "profile",
        "prompt": "BOS, greedy preset 0",
        "tokens": n_tokens,
        "clock_hz": NTSC_CLOCK_HZ,
        "mappers": mappers,
    });
    if let Some(dir) = out.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    fs::write(&out, serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?)
        .map_err(|e| format!("{}: {}", out.display(), e))?;
    println!("Profile report written to {}", out.display());
    Ok(())
}

fn print_summary(run: &MapperRun, fits: &Value, bd: &[Value]) {
    println!("=== {} ({} tokens, T2 parity {}/{} exact) ROM SHA-256 {} ===", run.label,
        run.prof.tokens.len(), run.parity, run.prof.tokens.len(), &run.sha[..16]);
    let n = run.prof.tokens.len();
    for (t, c) in run.prof.tokens.iter().zip(&run.token_cycles) {
        if t.pos < 4 || (t.pos + 1) % 10 == 0 || t.pos + 1 == n {
            println!("  t={:<3} cycles={:<10} ({:.3} s) nmi={}", t.pos + 1, c, *c as f64 / NTSC_CLOCK_HZ, t.nmi);
        }
    }
    if let Some(m) = fits.as_object() {
        for (k, f) in m {
            println!("  fit {:<30} coef={} worst held-out={}% within 10%={}", k, f["coefficients"],
                f["worst_held_out_total_error_pct"], f["within_10_pct"]);
            if let Some(e) = f["error"].as_str() {
                println!("      not identifiable: {e}");
            }
            // Only held-out groups beyond 10% are printed; the JSON report has all of them.
            if let Some(h) = f["held_out"].as_array() {
                for g in h.iter().filter(|g| g["total_error_pct"].as_f64().is_none_or(|e| e.abs() > 10.0)) {
                    println!("      {:<10} n={:<4} total_err={:>8}% mean_abs={:>8}% max_abs={:>8}%", g["held_out"].as_str().unwrap_or(""),
                        g["n"], g["total_error_pct"], g["mean_abs_error_pct"], g["max_abs_error_pct"]);
                }
            }
        }
    }
    for b in bd {
        println!("  breakdown t={} total={} cycles ({} s)", b["t"], b["total_cycles"], b["seconds"]);
        for r in b["rows"].as_array().into_iter().flatten() {
            println!("    {:<58} {:>10} {:>7}% [{}]", r["part"].as_str().unwrap_or(""), r["cycles"], r["pct"], r["kind"].as_str().unwrap_or(""));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn least_squares_recovers_exact_coefficients() {
        let truth = [64.5, 21.0, 9.0, 140.0];
        let mut x = Vec::new();
        let mut y = Vec::new();
        for &(r, c, z) in &[(32.0, 64.0, 60.0), (64.0, 64.0, 50.0), (172.0, 64.0, 63.0), (64.0, 172.0, 90.0), (128.0, 32.0, 31.0), (64.0, 44.0, 40.0)] {
            let row = vec![r * z, z, c, 1.0];
            y.push(dot(&truth, &row));
            x.push(row);
        }
        let b = least_squares(&x, &y).unwrap();
        for (got, want) in b.iter().zip(truth) {
            assert!((got - want).abs() < 1e-6, "{got} vs {want}");
        }
    }

    #[test]
    fn least_squares_fits_a_noisy_line_and_rejects_bad_systems() {
        let x: Vec<Vec<f64>> = (0..5).map(|t| vec![t as f64, 1.0]).collect();
        let y = [1.0, 3.1, 4.9, 7.0, 9.0];
        let b = least_squares(&x, &y).unwrap();
        assert!((b[0] - 1.99).abs() < 1e-9 && (b[1] - 1.02).abs() < 1e-9, "{b:?}");
        let collinear: Vec<Vec<f64>> = (0..4).map(|t| vec![t as f64, 2.0 * t as f64]).collect();
        assert!(least_squares(&collinear, &[0.0, 1.0, 2.0, 3.0]).is_err());
        assert!(least_squares(&[vec![1.0, 1.0]], &[1.0]).is_err());
        assert!(least_squares(&[], &[]).is_err());
    }

    #[test]
    fn leave_one_group_out_reports_each_group() {
        let obs: Vec<Obs> = (1..=4)
            .flat_map(|t| (0..2).map(move |_| (format!("t={t}"), vec![t as f64, 1.0], 100.0 * t as f64 + 50.0)))
            .collect();
        let v = fit_and_validate("line", &["t", "1"], &obs);
        assert_eq!(v["held_out"].as_array().unwrap().len(), 4);
        assert_eq!(v["within_10_pct"], json!(true));
        assert_eq!(v["coefficients"], json!([100.0, 50.0]));
    }
}
