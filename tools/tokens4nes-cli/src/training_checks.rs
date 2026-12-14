use crate::backprop;
use crate::convert::{self, EXPECTED_MODEL_SHA256};
use crate::nes2::sha256_hex;
use crate::ref_model::{FloatTransformer, IntTransformer, Tokenizer};
use crate::run_directory::RunDirectory;
use std::fs;
use std::path::Path;

fn verify_derivatives(stock: &Path) -> Result<(), String> {
    let bytes = fs::read(stock).map_err(|e| e.to_string())?;
    if sha256_hex(&bytes) != EXPECTED_MODEL_SHA256 {
        return Err("unexpected derivative reference".into());
    }
    let mut w: Vec<_> = bytes[28..28 + 4 * backprop::COUNT]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&b| f32::from_le_bytes(b))
        .collect();
    let mut reference = FloatTransformer::load(stock)?;
    let ids = [1, 403, 407, 261, 378, 432];
    let mut gradient = vec![0.; backprop::COUNT];
    let (loss, last) = backprop::sequence(&w, &ids, 2..6, Some(&mut gradient))?;
    let mut shifted = 0.;
    for (pos, &token) in ids[..5].iter().enumerate() {
        let logits = reference.forward(token, pos);
        if pos >= 1 {
            let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            shifted += logits
                .iter()
                .map(|v| f64::from(v - max).exp())
                .sum::<f64>()
                .ln()
                + f64::from(max - logits[ids[pos + 1]]);
        }
        if pos == 4 && logits != last {
            return Err("training logits differ from float inference".into());
        }
    }
    if (shifted - loss).abs() > 1e-5 {
        return Err("masked loss misaligned".into());
    }
    let mut suffix = ids.to_vec();
    suffix.extend([3, 4]);
    let mut padded = vec![0.; backprop::COUNT];
    if backprop::sequence(&w, &suffix, 2..6, Some(&mut padded))? != (loss, last)
        || padded != gradient
    {
        return Err("future or padding leaked into gradients".into());
    }
    for range in [
        403 * 64..404 * 64,
        32768..33088,
        33088..53568,
        53568..63808,
        63808..74048,
        74048..94528,
        94528..94848,
        94848..149888,
        149888..204928,
        204928..259968,
        259968..260032,
    ] {
        let j = range
            .max_by(|&a, &b| gradient[a].abs().total_cmp(&gradient[b].abs()))
            .unwrap();
        let delta = 0.0005;
        let old = w[j];
        w[j] = old + delta;
        let plus = backprop::sequence(&w, &ids, 2..6, None)?.0;
        w[j] = old - delta;
        let minus = backprop::sequence(&w, &ids, 2..6, None)?.0;
        w[j] = old;
        if ((plus - minus) / (2. * f64::from(delta)) - f64::from(gradient[j])).abs() > 0.001 {
            return Err(format!("finite difference failed at parameter {j}"));
        }
    }
    Ok(())
}

pub fn check(root: &Path, stock: &Path, tok: &Path) -> Result<(), String> {
    verify_derivatives(stock)?;
    let tokenizer = Tokenizer::load(tok)?;
    crate::teacher_panel::controls(&tokenizer)?;
    let mut split = tokenizer.encode("a", true, false);
    split.extend(tokenizer.continuation("nd"));
    if split == tokenizer.encode("and", true, true) || split.last() != Some(&2) {
        return Err("lost BPE boundary".into());
    }
    let base = RunDirectory::create(&std::env::temp_dir())?;
    let source = base.0.join("sample-activities.txt");
    let phrases = base.0.join("activities.jsonl");
    fs::write(&source, "reed gardening\nlake painting\nsteep climbing\nREED GARDENING\n").map_err(|e|e.to_string())?;
    crate::foundry::phrases::corpus(&source, &phrases, &tokenizer, false)?;
    let before = fs::read_to_string(&phrases).map_err(|e|e.to_string())?;
    if crate::foundry::phrases::corpus(&source,&phrases,&tokenizer,false).is_ok() ||
        fs::read_to_string(&phrases).map_err(|e|e.to_string())? != before ||
        crate::foundry::parse_corpus_jsonl(&before)?.len()!=3 {
        return Err("phrase corpus duplicate or collision control failed".into());
    }
    crate::foundry::phrases::evaluate(&phrases, stock, "stock", tok, "test")?;
    let corpus = base.0.join("scenes.jsonl");
    crate::scene_student::corpus(&corpus)?;
    let run = |out: &Path, extra: &[&str]| {
        let mut args = vec![
            "--corpus".into(),
            corpus.display().to_string(),
            "--out".into(),
            out.display().to_string(),
            "--warm-start".into(),
            stock.display().to_string(),
            "--tokenizer".into(),
            tok.display().to_string(),
            "--updates".into(),
            "80".into(),
            "--batch".into(),
            "32".into(),
            "--seed".into(),
            "1337".into(),
        ];
        args.extend(extra.iter().map(|s| s.to_string()));
        crate::trainer::run(&args)
    };
    let uninterrupted = base.0.join("full");
    let interrupted = base.0.join("split");
    // A valid JSONL corpus can hide a test prompt under a different family.
    // Make it a training row and exercise the actual trainer before any update.
    let original = fs::read_to_string(&corpus).map_err(|e|e.to_string())?;
    let blocked = base.0.join("blocked");
    for prompt in ["Hut+L", "Cider-L", crate::holdout::SHORT.lines().next().unwrap()] {
        let leak = serde_json::json!({"family":"new","prompt":prompt,"completion":" Go now.","split":"train"});
        fs::write(&corpus, format!("{leak}\n{original}")).map_err(|e|e.to_string())?;
        if !run(&blocked, &[]).is_err_and(|e| e.contains("protected")) || blocked.exists() {
            return Err("trainer accepted protected data or created output before refusing it".into());
        }
    }
    fs::write(&corpus,original).map_err(|e|e.to_string())?;
    run(&uninterrupted, &[])?;
    run(&interrupted, &["--stop-after", "75"])?;
    let prior = interrupted.join("step-000075");
    run(
        &interrupted,
        &["--resume", prior.to_str().ok_or("non-UTF8 path")?],
    )?;
    let damaged = base.0.join("damaged");
    fs::create_dir(&damaged).map_err(|e| e.to_string())?;
    let mut checkpoint = fs::read(prior.join("resume.bin")).map_err(|e| e.to_string())?;
    checkpoint[84..92].copy_from_slice(&u64::MAX.to_le_bytes());
    let payload_len = checkpoint.len() - 64;
    let digest = sha256_hex(&checkpoint[..payload_len]);
    checkpoint[payload_len..].copy_from_slice(digest.as_bytes());
    fs::write(damaged.join("resume.bin"), &checkpoint).map_err(|e| e.to_string())?;
    let rejected = run(
        &base.0.join("never-created"),
        &["--resume", damaged.to_str().ok_or("non-UTF8 path")?],
    );
    if !rejected.is_err_and(|e| e.contains("counters")) {
        return Err("invalid resume counters accepted".into());
    }
    checkpoint[104] ^= 1;
    fs::write(damaged.join("resume.bin"), &checkpoint).map_err(|e| e.to_string())?;
    if !run(
        &base.0.join("never-created"),
        &["--resume", damaged.to_str().ok_or("non-UTF8 path")?],
    )
    .is_err_and(|e| e.contains("checksum"))
    {
        return Err("damaged optimizer payload accepted".into());
    }
    if !run(
        &interrupted,
        &[
            "--seed",
            "13",
            "--resume",
            prior.to_str().ok_or("non-UTF8 path")?,
        ],
    )
    .is_err_and(|e| e.contains("identity"))
    {
        return Err("resume accepted changed seed".into());
    }
    crate::trainer::controls(&uninterrupted, &interrupted, &corpus, tok)?;
    let final_dir = uninterrupted.join("step-000080");
    for name in ["student.bin", "resume.bin", "manifest.json"] {
        let read = |path| fs::read(path).map_err(|e| e.to_string());
        if read(final_dir.join(name))? != read(interrupted.join("step-000080").join(name))? {
            return Err(format!("resume diverged for {name}"));
        }
    }
    let manifest = final_dir.join("manifest.json");
    let model = final_dir.join("student.bin");
    let metrics = crate::scene_student::evaluate(
        &corpus,
        &model,
        manifest.to_str().ok_or("non-UTF8 path")?,
        tok,
        "test",
    )?;
    // Wave 80 single-rounding quantizer: (160, 138, 61) before, (160, 137, 59) after.
    if metrics != (160, 137, 59) {
        return Err(format!(
            "qualified student held-out regression: {metrics:?}"
        ));
    }
    replay_checkpoint(root, tok, &final_dir)?;
    println!("Full and resumed models, manifests and optimizer payloads are byte-identical.");
    Ok(())
}

pub fn replay_checkpoint(root: &Path, tok: &Path, final_dir: &Path) -> Result<(), String> {
    let base = RunDirectory::create(&std::env::temp_dir())?;
    let tokenizer = Tokenizer::load(tok)?;
    let model = final_dir.join("student.bin");
    let manifest = final_dir.join("manifest.json");
    let expected = crate::foundry::student_identity(&manifest)?;
    let banks = base.0.join("banks");
    if convert::convert_with_identity(&model, tok, &banks, Some(EXPECTED_MODEL_SHA256), true)
        .is_ok()
    {
        return Err("custom checkpoint passed stock digest".into());
    }
    let converted = convert::convert_with_identity(&model, tok, &banks, Some(&expected), false)?;
    let mut oracle = IntTransformer::load(&banks)?;
    for (target, rom_name) in [
        ("low-water", "low_water_sxrom.nes"),
        ("low-water-mmc5", "low_water_mmc5.nes"),
    ] {
        crate::cmd_build(&[
            "--target".into(),
            target.into(),
            "--model".into(),
            model.display().to_string(),
            "--tokenizer".into(),
            tok.display().to_string(),
            "--student-manifest".into(),
            manifest.display().to_string(),
            "--out-dir".into(),
            base.0.display().to_string(),
            "--repo-root".into(),
            root.display().to_string(),
        ])?;
        crate::game_checks::student_village(&base.0.join(rom_name), &tokenizer, &mut oracle)?;
    }
    println!(
        "Student {expected}, converted CRC {:04X}, dual-mapper replay passed.",
        converted.master_crc16
    );
    Ok(())
}
