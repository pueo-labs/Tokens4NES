//! Select a checkpoint using development responses before opening the test panel.
use crate::{nes2::sha256_hex, run_directory::RunDirectory};
use serde_json::{Value, json};
use std::{fs, path::Path};

fn rank(score: &Value) -> (bool, std::cmp::Reverse<u64>, u64) {
    let rows = score["rows"].as_u64().unwrap();
    let eos = score["eos_within_budget"].as_u64().unwrap();
    (
        eos * 2 < rows,
        std::cmp::Reverse(score["exact_including_eos"].as_u64().unwrap()),
        score["target_bits_per_token"].as_f64().unwrap().to_bits(),
    )
}

fn write(path: &Path, value: &Value) -> Result<(), String> {
    fs::write(
        path,
        serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

fn study(corpus: &Path, dir: &Path) -> Result<Value, String> {
    let stock = Path::new("models/stories260K.bin");
    let tok = Path::new("models/tok512.bin");
    let frozen = dir.join("corpus.jsonl");
    fs::copy(corpus, &frozen).map_err(|e| e.to_string())?;
    let digest = sha256_hex(&fs::read(&frozen).map_err(|e| e.to_string())?);
    let steps = [25, 50, 75, 80];
    let spec = json!({"schema":1,"seed":1337,"batch":16,"updates":80,"checkpoints":steps,"corpus_sha256":digest,"rank":["EOS for at least half the development cases","most exact lines including EOS","least integer bits per target token","stock then earlier candidate on ties"],"tie_order":["stock","scratch","warm"]});
    write(&dir.join("protocol.json"), &spec)?;
    let mut best = super::phrases::score(&frozen, stock, "stock", tok, "dev")?;
    let stock_dev = best.clone();
    let mut winner = "stock".to_string();
    let mut model = stock.to_owned();
    let mut manifest = "stock".to_string();
    let mut dev = vec![json!({"candidate":"stock","score":best})];
    for arm in ["scratch", "warm"] {
        let target = dir.join(arm);
        let mut args: Vec<String> = vec![
            "--corpus".into(),
            frozen.display().to_string(),
            "--out".into(),
            target.display().to_string(),
            "--updates".into(),
            "80".into(),
            "--batch".into(),
            "16".into(),
            "--seed".into(),
            "1337".into(),
        ];
        if arm == "warm" {
            args.extend(["--warm-start".into(), stock.display().to_string()]);
        }
        crate::trainer::run(&args)?;
        for n in steps {
            let name = format!("{arm}/step-{n:06}");
            let step = dir.join(&name);
            let candidate = step.join("student.bin");
            let identity = step.join("manifest.json").display().to_string();
            let score = super::phrases::score(&frozen, &candidate, &identity, tok, "dev")?;
            dev.push(json!({"candidate":name,"score":score}));
            if rank(&score) < rank(&best) {
                winner = name;
                best = score;
                model = candidate;
                manifest = identity;
            }
        }
    }
    let selection = json!({"winner":winner,"model_sha256":best["model_sha256"],"development":dev,"corpus_sha256":digest});
    write(&dir.join("selection.json"), &selection)?;
    let test = super::phrases::score(&frozen, &model, &manifest, tok, "test")?;
    let control = super::phrases::score(&frozen, stock, "stock", tok, "test")?;
    let report = json!({"schema":1,"corpus_sha256":digest,"winner":winner,"deployment":if best["exact_including_eos"].as_u64()>stock_dev["exact_including_eos"].as_u64() && best["four_to_eight_visible_then_eos"].as_u64().unwrap()*2>=best["rows"].as_u64().unwrap() {"candidate for cartridge comparison"} else {"retain stock"}, "selected":test,"stock":control});
    write(&dir.join("test.json"), &report)?;
    Ok(report)
}

pub fn run(corpus: &Path, output: &Path) -> Result<(), String> {
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if output.exists() {
        return Err("refinement needs a new output directory".into());
    }
    let staging = RunDirectory::create(parent)?;
    let work = staging.0.join("study");
    fs::create_dir(&work).map_err(|e| e.to_string())?;
    let result = study(corpus, &work)?;
    fs::create_dir(output).map_err(|e| e.to_string())?;
    if let Err(e) = fs::rename(work, output.join("study")) {
        let _ = fs::remove_dir(output);
        return Err(e.to_string());
    }
    println!("{result}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_replies_then_answer_quality_then_loss() {
        let score = |end, exact, bits| json!({"rows":10,"eos_within_budget":end,"exact_including_eos":exact,"target_bits_per_token":bits});
        assert!(rank(&score(5, 1, 8.0)) < rank(&score(4, 2, 3.0)));
        assert!(rank(&score(5, 2, 8.0)) < rank(&score(5, 1, 3.0)));
        assert!(rank(&score(5, 2, 3.0)) < rank(&score(5, 2, 8.0)));
    }
}
