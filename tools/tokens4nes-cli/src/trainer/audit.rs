//! Inspect a complete full-adamw-v1 directory without resuming or writing to it.
use super::*;
use serde_json::{Value, json};
use std::io::Read;

pub(super) fn read(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let fail = |e| format!("{}: {e}", path.display());
    let meta = fs::symlink_metadata(path).map_err(fail)?;
    if !meta.is_file() || meta.len() > limit as u64 {
        return Err(format!(
            "{} must be a regular file of at most {limit} bytes",
            path.display()
        ));
    }
    let mut bytes = vec![];
    fs::File::open(path)
        .map_err(fail)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(fail)?;
    if bytes.len() as u64 != meta.len() {
        return Err("file size changed during verification".into());
    }
    Ok(bytes)
}

fn inspect(root: &Path, corpus: &Path, tokenizer: &Path) -> Result<Value, String> {
    if !fs::symlink_metadata(root)
        .map_err(|e| e.to_string())?
        .is_dir()
    {
        return Err("expected a run directory".into());
    }
    let mut steps = std::collections::BTreeMap::new();
    for entry in fs::read_dir(root).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        let step = name
            .to_str()
            .and_then(|n| n.strip_prefix("step-"))
            .and_then(|n| n.parse::<usize>().ok())
            .filter(|n| (1..=600).contains(n))
            .ok_or("unexpected run entry or unfinished checkpoint")?;
        if !entry.file_type().map_err(|e| e.to_string())?.is_dir()
            || name != std::ffi::OsString::from(format!("step-{step:06}"))
        {
            return Err("expected a real step-NNNNNN directory".into());
        }
        steps.insert(step, entry.path());
    }
    let (&last, dir) = steps.last_key_value().ok_or("empty training run")?;
    let metadata: Value = serde_json::from_slice(&read(&dir.join("manifest.json"), 16384)?)
        .map_err(|e| format!("invalid manifest: {e}"))?;
    let cfg = &metadata["training_config"];
    let seed = cfg["seed"].as_u64().ok_or("invalid seed")?;
    let batch = cfg["batch"]
        .as_u64()
        .filter(|b| (1..=32).contains(b))
        .ok_or("invalid batch")? as usize;
    if cfg["updates"].as_u64() != Some(last as u64) {
        return Err("incomplete run or mismatched final update".into());
    }
    for n in (25..last).step_by(25) {
        if !steps.contains_key(&n) {
            return Err(format!("missing checkpoint step-{n:06}"));
        }
    }
    let tok = read(tokenizer, 65536)?;
    if sha256_hex(&tok) != EXPECTED_TOK_SHA256 {
        return Err("tokenizer digest mismatch".into());
    }
    let raw = String::from_utf8(read(corpus, 16 * 1024 * 1024)?)
        .map_err(|_| "invalid corpus encoding")?;
    let (config, id) = recipe(&raw, cfg["initialization"] == "stock", seed, last, batch);
    if config != *cfg {
        return Err("training recipe, registry or corpus mismatch".into());
    }
    let (train, dev) = examples(&raw, &tok, seed).map_err(|_| "invalid training data or split")?;
    let mut rng = seed;
    let (mut targets, mut inputs, mut previous) = (0u64, 0u64, 0);
    let mut checkpoints = Vec::new();
    let mut loss = None;
    for (step, dir) in steps {
        if fs::read_dir(&dir)
            .map_err(|e| e.to_string())?
            .take(4)
            .count()
            != 3
        {
            return Err(format!("incomplete or unexpected files at update {step}"));
        }
        let payload = read(&dir.join("resume.bin"), 164 + COUNT * 12)?;
        let state = decode(&payload, &id)?;
        for _ in 0..(step - previous) * batch {
            let row = &train[(random(&mut rng) % train.len() as u64) as usize];
            targets += (row.ids.len() - row.boundary) as u64;
            inputs += row.ids.len() as u64 - 1;
        }
        previous = step;
        if (step, rng, targets, inputs) != (state.step, state.rng, state.targets, state.inputs) {
            return Err(format!(
                "optimizer sampling or counter mismatch at update {step}"
            ));
        }
        let weights = read(&dir.join("student.bin"), 28 + 4 * COUNT)?;
        if weights != model(&state.w) {
            return Err(format!(
                "student and optimizer weights differ at update {step}"
            ));
        }
        let digest = sha256_hex(&payload[..payload.len() - 64]);
        let expected = manifest(&state, &id, &config, &digest, &weights);
        if read(&dir.join("manifest.json"), 16384)? != expected.to_string().as_bytes() {
            return Err(format!("manifest differs at update {step}"));
        }
        checkpoints.push(
            json!({"update":step,"payload_sha256":digest,"model_sha256":expected["model_sha256"]}),
        );
        if step == last {
            let value = evaluate(&dev, &state.w)?;
            if !value.is_finite() {
                return Err("non-finite development loss".into());
            }
            loss = Some(format!("{value:.6}"));
        }
    }
    Ok(
        json!({"schema":"tokens4nes-run-v1","final":metadata,"checkpoints":checkpoints,
        "host_dev_ce_nats":loss,"dev_examples":dev.len(),"train_examples":train.len(),
        "student_bytes":28+COUNT*4,"cartridge_parity":"untested","test_split":"not evaluated",
        "rights":"unknown","redistribution":"unknown","known_failures":"not assessed"}),
    )
}

fn card(report: &Value) -> String {
    let m = &report["final"];
    format!(
        "# NES student\n\nModel SHA-256 `{}`\n\nTraining identity `{}`\n\n{} parameters, {} bytes before packing. {} updates on {} training examples.\n\n## Host evaluation\n\nDevelopment cross-entropy {} nats per target across {} examples. Test families held out and unscored. Known failures have not been assessed.\n\n## Cartridge\n\nPack and check bank fit on the target MMC1 or MMC5 board separately. Cartridge parity is untested.\n\n## Rights\n\nTraining rights unknown. Redistribution unknown.",
        m["model_sha256"].as_str().unwrap(),
        m["training_identity"].as_str().unwrap(),
        COUNT,
        report["student_bytes"],
        m["update"],
        report["train_examples"],
        report["host_dev_ce_nats"].as_str().unwrap(),
        report["dev_examples"]
    )
}

pub fn verify_run(args: &[String]) -> Result<(), String> {
    let [root, corpus, tok, rest @ ..] = args else {
        return Err("expected run directory, corpus and tokenizer".into());
    };
    let report = inspect(Path::new(root), Path::new(corpus), Path::new(tok))?;
    match rest {
        [] => println!("{report}"),
        [flag] if flag == "--card" => println!("{}", card(&report)),
        [flag, path] if flag == "--check" => {
            let saved = read(Path::new(path), 256 * 1024)?;
            if saved.trim_ascii() != report.to_string().as_bytes() {
                return Err("saved run receipt or metric differs".into());
            }
            println!("{report}");
        }
        _ => return Err("expected --card or --check <receipt.json>".into()),
    }
    Ok(())
}

// Called only on train-check's disposable CPU fixture. Keep the uninterrupted
// copy intact as the reference while planting faults in the resumed run.
pub(crate) fn controls(full: &Path, split: &Path, corpus: &Path, tok: &Path) -> Result<(), String> {
    let report = inspect(full, corpus, tok)?;
    let audit = || inspect(split, corpus, tok);
    if audit()? != report || card(&report).contains(&full.display().to_string()) {
        return Err("inconsistent run receipts or private model card path".into());
    }
    let expect = |needle: &str| match audit() {
        Err(e) if e.contains(needle) => Ok(()),
        Err(e) => Err(format!("wanted {needle}, got {e}")),
        Ok(_) => Err(format!("verifier missed {needle}")),
    };
    let map = |e: std::io::Error| e.to_string();
    let partial = split.join("private-run-interrupted");
    fs::create_dir(&partial).map_err(map)?;
    expect("unfinished checkpoint")?;
    fs::remove_dir(&partial).map_err(map)?;
    let step = split.join("step-000080");
    let weights = step.join("student.bin");
    fs::remove_file(&weights).map_err(map)?;
    expect("incomplete")?;
    let other = split.with_extension("independent");
    super::run(&[
        "--out".into(),
        other.display().to_string(),
        "--corpus".into(),
        corpus.display().to_string(),
        "--tokenizer".into(),
        tok.display().to_string(),
        "--updates".into(),
        "1".into(),
    ])?;
    inspect(&other, corpus, tok)?;
    let foreign = other.join("step-000001/student.bin");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&foreign, &weights).map_err(map)?;
        expect("regular file")?;
        fs::remove_file(&weights).map_err(map)?;
    }
    fs::copy(foreign, &weights).map_err(map)?;
    expect("weights differ")?;
    fs::File::create(&weights)
        .and_then(|f| f.set_len((29 + 4 * COUNT) as u64))
        .map_err(map)?;
    expect("at most")?;
    fs::copy(full.join("step-000080/student.bin"), &weights).map_err(map)?;
    let receipt = split.with_extension("json");
    let mut forged = report.clone();
    forged["host_dev_ce_nats"] = json!("0.000000");
    let forged = forged.to_string();
    fs::write(&receipt, &forged).map_err(map)?;
    let args = [
        split.display().to_string(),
        corpus.display().to_string(),
        tok.display().to_string(),
        "--check".to_owned(),
        receipt.display().to_string(),
    ];
    if !verify_run(&args).is_err_and(|e| e.contains("metric differs"))
        || fs::read_to_string(&receipt).map_err(map)? != forged
        || audit()? != report
    {
        return Err("changed metric accepted or run modified".into());
    }
    Ok(())
}
