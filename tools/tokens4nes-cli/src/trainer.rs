//! Offline full-parameter supervised training. Only the converter output enters the ROM.
use crate::backprop::{self, COUNT};
use crate::convert::{EXPECTED_MODEL_SHA256, EXPECTED_TOK_SHA256};
use crate::foundry::{Provenance, explicit_splits, parse_corpus_jsonl, prepare_records};
use crate::nes2::sha256_hex;
use crate::ref_model::Tokenizer;
use crate::run_directory::RunDirectory;
use std::{
    fs,
    path::{Path, PathBuf},
};

const HEADER: [i32; 7] = [64, 172, 5, 8, 4, 512, 512];
const GENERATOR: u64 = 0x9e3779b97f4a7c15;
fn random(state: &mut u64) -> u64 {
    *state = state.wrapping_add(GENERATOR);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}
struct Example {
    ids: Vec<usize>,
    boundary: usize,
}
struct State {
    step: usize,
    rng: u64,
    targets: u64,
    inputs: u64,
    w: Vec<f32>,
    m: Vec<f32>,
    v: Vec<f32>,
}

fn initial(stock: Option<&Path>, seed: u64) -> Result<Vec<f32>, String> {
    if let Some(path) = stock {
        let b = fs::read(path).map_err(|e| e.to_string())?;
        if sha256_hex(&b) != EXPECTED_MODEL_SHA256 {
            return Err("warm start requires the published stock SHA-256".into());
        }
        return Ok(read_floats(&b[28..28 + 4 * COUNT]));
    }
    let mut rng = seed ^ GENERATOR;
    Ok((0..COUNT)
        .map(|i| {
            if backprop::gain(i) {
                1.
            } else {
                let v = (random(&mut rng) >> 40) as f32 / 16777216.;
                (2. * v - 1.) * 0.08
            }
        })
        .collect())
}

fn read_floats(data: &[u8]) -> Vec<f32> {
    data.as_chunks::<4>()
        .0
        .iter()
        .map(|&v| f32::from_le_bytes(v))
        .collect()
}
fn append_floats(out: &mut Vec<u8>, data: &[f32]) {
    for &v in data {
        out.extend(v.to_le_bytes());
    }
}
fn model(weights: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(28 + 4 * COUNT);
    for d in HEADER {
        out.extend(d.to_le_bytes());
    }
    append_floats(&mut out, weights);
    out
}
fn checkpoint(
    state: &State,
    id: &str,
    config: &serde_json::Value,
    dir: &Path,
) -> Result<PathBuf, String> {
    let tmp = RunDirectory::create(dir)?;
    let staged = tmp.0.join("checkpoint");
    fs::create_dir(&staged).map_err(|e| e.to_string())?;
    let mut payload = Vec::with_capacity(100 + COUNT * 12);
    payload.extend(b"RFT1");
    payload.extend(id.as_bytes());
    for v in [state.step as u64, state.rng, state.targets, state.inputs] {
        payload.extend(v.to_le_bytes());
    }
    for data in [&state.w, &state.m, &state.v] {
        append_floats(&mut payload, data);
    }
    let digest = sha256_hex(&payload);
    payload.extend(digest.as_bytes());
    let binary = model(&state.w);
    let manifest = manifest(state, id, config, &digest, &binary);
    fs::write(staged.join("resume.bin"), payload)
        .and_then(|_| fs::write(staged.join("student.bin"), binary))
        .and_then(|_| fs::write(staged.join("manifest.json"), manifest.to_string()))
        .map_err(|e| e.to_string())?;
    let dest = dir.join(format!("step-{:06}", state.step));
    fs::rename(staged, &dest).map_err(|e| format!("publish {}: {e}", dest.display()))?;
    Ok(dest)
}
fn restore(path: &Path, id: &str) -> Result<State, String> {
    decode(&audit::read(&path.join("resume.bin"), 164 + COUNT * 12)?, id)
}
fn decode(data: &[u8], id: &str) -> Result<State, String> {
    let end = 100 + COUNT * 12;
    if data.len() != end + 64
        || &data[..4] != b"RFT1"
        || &data[4..68] != id.as_bytes()
        || sha256_hex(&data[..end]).as_bytes() != &data[end..]
    {
        return Err("checkpoint identity, length or checksum mismatch".into());
    }
    let u = |i: usize| u64::from_le_bytes(data[i..i + 8].try_into().unwrap());
    let tensors: Vec<_> = data[100..end]
        .as_chunks::<{ COUNT * 4 }>()
        .0
        .iter()
        .map(|t| read_floats(t))
        .collect();
    if tensors.iter().flatten().any(|v| !v.is_finite()) || tensors[2].iter().any(|&v| v < 0.) {
        return Err("invalid checkpoint parameters or moments".into());
    }
    let [w, m, v] = tensors.try_into().unwrap();
    Ok(State {
        step: usize::try_from(u(68)).map_err(|_| "invalid checkpoint update")?,
        rng: u(76),
        targets: u(84),
        inputs: u(92),
        w,
        m,
        v,
    })
}
fn evaluate(rows: &[Example], weights: &[f32]) -> Result<f64, String> {
    let mut sum = 0.;
    let mut n = 0;
    for e in rows {
        sum += backprop::sequence(weights, &e.ids, e.boundary..e.ids.len(), None)?.0;
        n += e.ids.len() - e.boundary;
    }
    Ok(sum / n as f64)
}
pub fn run(args: &[String]) -> Result<(), String> {
    let mut corpus = None;
    let mut out = None;
    let mut tok = PathBuf::from("models/tok512.bin");
    let mut warm = None;
    let mut resume = None;
    let mut seed = 42u64;
    let mut total = 100usize;
    let mut batch = 8usize;
    let mut stop = None;
    let (opts, rest) = args.as_chunks::<2>();
    for [flag, value] in opts {
        match flag.as_str() {
            "--corpus" => corpus = Some(PathBuf::from(value)),
            "--out" => out = Some(PathBuf::from(value)),
            "--tokenizer" => tok = PathBuf::from(value),
            "--warm-start" => warm = Some(PathBuf::from(value)),
            "--resume" => resume = Some(PathBuf::from(value)),
            "--seed" => seed = value.parse().map_err(|_| "bad seed")?,
            "--updates" => total = value.parse().map_err(|_| "bad updates")?,
            "--batch" => batch = value.parse().map_err(|_| "bad batch")?,
            "--stop-after" => stop = Some(value.parse::<usize>().map_err(|_| "bad stop")?),
            a => return Err(format!("unknown option {a}")),
        }
    }
    if !rest.is_empty() {
        return Err("training option requires its value".into());
    }
    let corpus = corpus.ok_or("foundry train requires --corpus")?;
    let out = out.ok_or("foundry train requires --out")?;
    let end = stop.unwrap_or(total);
    if !(1..=600).contains(&total) || !(1..=32).contains(&batch) || end == 0 || end > total {
        return Err(
            "expected 1..600 updates, 1..32 sequences per batch and a valid stop boundary".into(),
        );
    }
    let tokenizer_bytes = fs::read(&tok).map_err(|e| e.to_string())?;
    let tok_sha = sha256_hex(&tokenizer_bytes);
    if tok_sha != EXPECTED_TOK_SHA256 {
        return Err("training requires the published cartridge tokenizer".into());
    }
    let raw = fs::read_to_string(&corpus).map_err(|e| e.to_string())?;
    let (train, dev) = examples(&raw, &tokenizer_bytes, seed)?;
    let (config, id) = recipe(&raw, warm.is_some(), seed, total, batch);
    let mut state = if let Some(path) = resume {
        restore(&path, &id)?
    } else {
        if out.exists() {
            return Err("new training run needs a fresh output directory".into());
        }
        State {
            step: 0,
            rng: seed,
            targets: 0,
            inputs: 0,
            w: initial(warm.as_deref(), seed)?,
            m: vec![0.; COUNT],
            v: vec![0.; COUNT],
        }
    };
    if state.step >= end {
        return Err("resume must advance the optimizer".into());
    }
    let samples = (state.step * batch) as u64;
    if !(5 * samples..=9 * samples).contains(&state.targets)
        || !(state.targets..=state.targets + 7 * samples).contains(&state.inputs)
    {
        return Err("checkpoint counters outside the configured sequence bounds".into());
    }
    if state.step == 0 {
        let parent = out
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        fs::create_dir(&out).map_err(|e| format!("claim new run directory: {e}"))?;
    } else {
        fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    }
    let rate = if warm.is_some() { 1e-4 } else { 3e-4 };
    let warmup = total.div_ceil(20);
    let mut gradient = vec![0.; COUNT];
    let start = std::time::Instant::now();
    while state.step < end {
        gradient.fill(0.);
        let mut tokens = 0;
        let mut loss = 0.;
        for _ in 0..batch {
            let sample = &train[(random(&mut state.rng) % train.len() as u64) as usize];
            loss += backprop::sequence(
                &state.w,
                &sample.ids,
                sample.boundary..sample.ids.len(),
                Some(&mut gradient),
            )?
            .0;
            tokens += sample.ids.len() - sample.boundary;
            state.inputs += sample.ids.len() as u64 - 1;
        }
        state.targets += tokens as u64;
        state.step += 1;
        let scale = 1.0 / tokens as f32;
        let norm = gradient
            .iter()
            .map(|&v| f64::from(v * scale).powi(2))
            .sum::<f64>()
            .sqrt();
        if !norm.is_finite() {
            return Err("non-finite gradient".into());
        }
        let clip = scale / norm.max(1.) as f32;
        let t = state.step;
        let lr = rate
            * if t <= warmup {
                t as f32 / warmup as f32
            } else {
                0.1 + 0.45
                    * (1.
                        + (std::f32::consts::PI * (t - warmup) as f32 / (total - warmup) as f32)
                            .cos())
            };
        let mfix = 1. - 0.9f32.powi(t as i32);
        let vfix = 1. - 0.95f32.powi(t as i32);
        for (i, &raw) in gradient.iter().enumerate() {
            let g = raw * clip;
            state.m[i] = 0.9 * state.m[i] + 0.1 * g;
            state.v[i] = 0.95 * state.v[i] + 0.05 * g * g;
            let decay = if backprop::gain(i) {
                0.
            } else {
                0.01 * state.w[i]
            };
            state.w[i] -= lr * (state.m[i] / mfix / ((state.v[i] / vfix).sqrt() + 1e-8) + decay);
        }
        if t % 25 == 0 || t == end {
            if !state.w.iter().all(|v| v.is_finite()) {
                return Err("non-finite weights".into());
            }
            let dev_loss = evaluate(&dev, &state.w)?;
            let path = checkpoint(&state, &id, &config, &out)?;
            eprintln!(
                "update {t}/{total} targets {} inputs {} batch CE {:.5} development CE {:.5} elapsed {:.2}s {}",
                state.targets,
                state.inputs,
                loss / tokens as f64,
                dev_loss,
                start.elapsed().as_secs_f64(),
                path.display()
            );
        }
    }
    Ok(())
}

mod audit;
pub use audit::verify_run;
pub(crate) use audit::controls;

fn manifest(state: &State, id: &str, config: &serde_json::Value, digest: &str, binary: &[u8]) -> serde_json::Value {
    serde_json::json!({"kind":"tokens4nes_custom_student","schema_version":"1.0","model_sha256":sha256_hex(binary),"tokenizer_sha256":EXPECTED_TOK_SHA256,"training_identity":id,"training_config":config,"update":state.step,"seen_targets":state.targets,"seen_inputs":state.inputs,"checkpoint_payload_sha256":digest,"parameters":COUNT})
}

fn recipe(raw: &str, warm: bool, seed: u64, total: usize, batch: usize) -> (serde_json::Value, String) {
    let corpus_hash = sha256_hex(raw.as_bytes());
    let tok_sha = EXPECTED_TOK_SHA256;
    let kind = if warm { "stock" } else { "scratch" };
    let config = serde_json::json!({"evaluation_registry":crate::holdout::registry_hash(),"recipe":"full-adamw-v1","corpus_sha256":corpus_hash,
        "tokenizer_sha256":tok_sha,"initialization":kind,
        "initial_model_sha256":warm.then_some(EXPECTED_MODEL_SHA256),
        "seed":seed,"updates":total,"batch":batch,"prompt_cap_including_bos":8,"completion_cap_excluding_eos":8,
        "warmup_updates":total.div_ceil(20),"peak_lr":if warm{1e-4}else{3e-4},
        "final_lr_fraction":0.1,"beta1":0.9,"beta2":0.95,"epsilon":1e-8,"matrix_decay":0.01,"clip_norm":1.0});
    let id = sha256_hex(
        format!(
            "full-adamw-v1 {} {tok_sha} {kind} {seed} {total} {batch}",
            corpus_hash
        )
        .as_bytes(),
    );
    (config, id)
}

fn examples(raw: &str, tokenizer_bytes: &[u8], seed: u64) -> Result<(Vec<Example>, Vec<Example>), String> {
    let tok_sha = EXPECTED_TOK_SHA256;
    let records = parse_corpus_jsonl(raw)?;
    let splits = explicit_splits(&records)?;
    let tokenizer = Tokenizer::from_bytes(tokenizer_bytes)?;
    let corpus_hash = sha256_hex(raw.as_bytes());
    prepare_records(
        &records,
        &tokenizer,
        Provenance { corpus_sha: &corpus_hash, tok_sha, teacher_id: "local-original", terms_note: "local corpus" },
        Path::new("intake.json"),
        seed,
        true,
    )?;
    let mut train = Vec::new();
    let mut dev = Vec::new();
    for r in &records {
        let mut ids = tokenizer.encode(&r.prompt, true, false);
        let boundary = ids.len();
        let targets = tokenizer.continuation(&r.completion);
        if boundary > 8
            || !(4..=8).contains(&(targets.len() - 1))
            || !r.completion.bytes().all(|b| (32..=126).contains(&b))
        {
            return Err(format!(
                "family {} outside 8-token prompt or 4..8 visible-token reaction envelope",
                r.family
            ));
        }
        ids.extend(targets);
        let e = Example { ids, boundary };
        match splits[&r.family].as_str() {
            "train" => train.push(e),
            "dev" => dev.push(e),
            _ => {}
        }
    }
    Ok((train, dev))
}
