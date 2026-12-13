//! Paired comparisons on the two panels frozen in eval-plan-2.md.
use crate::{
    holdout,
    imagine::{self, learn},
    nes2::sha256_hex,
    stats,
};
use serde_json::{Value, json};
use std::{fs, path::Path};

pub const PLAN: &str = "4d5283d579c724e6a599c416c1110963485f925a";
pub const INDEX: &str = include_str!("../../../test/imagine/transfer.txt");
const DECODER: &str = "3824b3ce7827e5799504553c3ca92eda04fe94a32b0de6aead3be01cfeaec209";
const NOUNS: &str = "ant axe bridge bus castle clock dolphin elephant ladder pencil snake train";

// Scale the fair binomial masses by the modal mass. Starting at zero
// successes would underflow before reaching the centre on the speech panel.
fn tail(wins: usize, losses: usize) -> f64 {
    let n = wins + losses;
    let mode = n / 2;
    let mut total = 1.;
    let mut sum = f64::from(mode >= wins);
    let mut w = 1.;
    for i in mode..n {
        w *= (n - i) as f64 / (i + 1) as f64;
        total += w;
        if i + 1 >= wins {
            sum += w;
        }
    }
    w = 1.;
    for i in (1..=mode).rev() {
        w *= i as f64 / (n - i + 1) as f64;
        total += w;
        if i > wins {
            sum += w;
        }
    }
    // Report extremely small tails conservatively, never as zero.
    (sum / total).max(1e-15)
}
pub fn signs(changes: impl Iterator<Item = f64>) -> Value {
    let (mut wins, mut losses, mut ties) = (0, 0, 0);
    for d in changes {
        if d > 0. {
            wins += 1;
        } else if d < 0. {
            losses += 1;
        } else {
            ties += 1;
        }
    }
    json!({"wins":wins,"losses":losses,"ties":ties,"p_floor_1e_15":tail(wins,losses)})
}
fn holm(a: f64, b: f64) -> [f64; 2] {
    let first = (2. * a.min(b)).min(1.);
    [a.max(first), b.max(first)]
}

fn validate(index: &'static str) -> Result<(), String> {
    let mut hashes = std::collections::BTreeSet::new();
    if !learn::rows_of(index)
        .map(|r| r.0)
        .eq(NOUNS.split_whitespace())
    {
        return Err("unexpected noun panel".into());
    }
    for (word, _, hash) in learn::rows_of(index) {
        if !hashes.insert(hash) || learn::rows().any(|(w, _, h)| w == word || h == hash) {
            return Err(format!("drawing overlap for {word}"));
        }
    }
    Ok(())
}

fn control(dir: &Path) -> Result<[bool; 1024], String> {
    let mut mass = [0usize; 1024];
    let mut total = 0;
    for (word, _, sha) in learn::rows().filter(|r| !holdout::UNSEEN.contains(&r.0)) {
        for s in &learn::drawings(dir, word, sha)?[..holdout::TRAIN_END] {
            for (m, ink) in mass.iter_mut().zip(learn::silhouette(s)) {
                *m += usize::from(ink);
            }
            total += 1;
        }
    }
    Ok(mass.map(|x| 4 * x >= total))
}

fn pictures(dir: &Path, decoder: &Path, stage: &Path) -> Result<Value, String> {
    let bytes = imagine::load(decoder)?;
    let rom = imagine::bounded_file(Path::new("build/imagine_sxrom.nes"), 16 + 512 * 1024)?;
    crate::nes2::verify_sxrom_bytes("imagine", &rom)?;
    if sha256_hex(&bytes) != DECODER || rom.get(16..16 + bytes.len()) != Some(bytes.as_slice()) {
        return Err("expected frozen Imagine decoder and matching ROM".into());
    }
    validate(INDEX)?;
    let fixed = control(dir)?;
    learn::fetch_index(dir, INDEX)?;
    let mut panel = Vec::new();
    let mut cases = Vec::new();
    let mut pairs = Vec::new();
    for (word, _, sha) in learn::rows_of(INDEX) {
        let prompt = word.to_ascii_uppercase();
        let img = learn::picture(&bytes, &prompt, 0);
        let frame = crate::nes_emu::pictures::transfer_frame(&rom, &prompt, &img)?;
        fs::write(stage.join(format!("{word}.png")), &frame).map_err(|e| e.to_string())?;
        let mask = img.pixels.map(|v| v > 0);
        let drawings = learn::drawings(dir, word, sha)?;
        let tests = &drawings[holdout::TEST_START..64];
        panel.extend(tests.iter().flatten().copied());
        let [model, base] = [mask, fixed].map(|m| {
            tests
                .iter()
                .map(|s| learn::iou(&m, &learn::silhouette(s)))
                .sum::<f64>()
                / tests.len() as f64
        });
        pairs.push([model, base]);
        cases.push(
            json!({"subject":word,"decoder":model,"fixed":base,"png_sha256":sha256_hex(&frame)}),
        );
    }
    if sha256_hex(&panel) != holdout::NEW_PANEL {
        return Err("new drawing panel changed".into());
    }
    let mean = |i: usize| pairs.iter().map(|r| r[i]).sum::<f64>() / pairs.len() as f64;
    let delta = || pairs.iter().map(|[a, b]| a - b);
    Ok(
        json!({"model_sha256":DECODER,"rom_sha256":sha256_hex(&rom),"source":holdout::NEW_DRAWINGS,
        "test_sha256":sha256_hex(&panel),"cases":cases,"decoder_iou":mean(0),"fixed_iou":mean(1),
        "decoder_minus_fixed_ci95":stats::reported(delta().map(|d|(d,1.))),"signs":signs(delta())}),
    )
}

pub fn run(args: &[String]) -> Result<(), String> {
    let [dir, decoder, dict, dest] = args else {
        return Err("eval-transfer <drawings> <decoder> <CMUdict> <gallery>".into());
    };
    holdout::check()?;
    let dest = Path::new(dest);
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let stage = crate::run_directory::RunDirectory::create(dest)?;
    let mut pictures = pictures(Path::new(dir), Path::new(decoder), &stage.0)?;
    let mut speech = crate::voice_model::family_score(Path::new(dict))?;
    let p = |v: &Value| v["signs"]["p_floor_1e_15"].as_f64().unwrap();
    let adjusted = holm(p(&pictures), p(&speech));
    for (report, q) in [&mut pictures, &mut speech].into_iter().zip(adjusted) {
        report["holm_p"] = json!(q);
        report["beats_control_at_005"] = json!(q <= 0.05);
    }
    let files: Vec<_> = NOUNS
        .split_whitespace()
        .map(|word| {
            let name = format!("{word}.png");
            (stage.0.join(&name), dest.join(name))
        })
        .collect();
    let refs: Vec<_> = files
        .iter()
        .map(|(a, b)| (a.as_path(), b.as_path()))
        .collect();
    crate::run_directory::publish(&refs, false, Some(Path::new(decoder)))?;
    println!(
        "{}",
        serde_json::to_string_pretty(
            &json!({"schema":1,"plan_commit":PLAN,"pictures":pictures,"speech":speech})
        )
        .unwrap()
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signs_and_adjustment() {
        assert_eq!(signs([0., 0.].into_iter())["p_floor_1e_15"], 1.);
        assert!((tail(3, 1) - 5. / 16.).abs() < 1e-14);
        assert!((tail(1001, 1000) - 0.5).abs() < 1e-13);
        assert_eq!(tail(5000, 0), 1e-15);
        assert_eq!(holm(0.01, 0.019), [0.02, 0.02]);
        assert_eq!(holm(0.6, 0.01), [0.6, 0.02]);
        assert_eq!(holm(0.9, 0.9), [1., 1.]);
    }
    #[test]
    fn subjects_must_be_new_and_complete() {
        assert!(validate(learn::INDEX).is_err());
        assert!(validate("").is_err());
        validate(INDEX).unwrap();
    }
}
