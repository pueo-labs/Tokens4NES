//! Select training weights from the reserved development set before grading the winner.
use super::learn;
use crate::nes2::sha256_hex;
use serde_json::{Value, json};
use std::path::Path;

type Mask = [u64; 16];

fn mask(pixel: impl Fn(usize) -> bool) -> Mask {
    std::array::from_fn(|word| {
        (0..64).fold(0, |sum, bit| {
            sum | (u64::from(pixel(word * 64 + bit)) << bit)
        })
    })
}
fn overlap(a: &Mask, b: &Mask) -> f64 {
    let mut both = 0;
    let mut union = 0;
    for (&x, &y) in a.iter().zip(b) {
        both += (x & y).count_ones();
        union += (x | y).count_ones();
    }
    f64::from(both) / f64::from(union.max(1))
}
struct Subject {
    word: &'static str,
    targets: Vec<Mask>,
}
fn panel(dir: &Path, first: usize, include_unseen: bool) -> Result<Vec<Subject>, String> {
    let mut subjects = Vec::new();
    for (word, _, sha) in learn::rows() {
        if !include_unseen && crate::holdout::UNSEEN.contains(&word) {
            continue;
        }
        let samples = learn::drawings(dir, word, sha)?;
        let targets = samples[first..first + 8]
            .iter()
            .map(|raw| {
                mask(|i| {
                    let (x, y) = (i % 32, i / 32);
                    (3..29).contains(&x)
                        && (3..29).contains(&y)
                        && raw[((y - 3) * 28 / 26) * 28 + (x - 3) * 28 / 26] >= 40
                })
            })
            .collect();
        subjects.push(Subject { word, targets });
    }
    Ok(subjects)
}
#[derive(Default)]
struct Score {
    cases: usize,
    top1: usize,
    top5: usize,
    iou: f64,
}
impl Score {
    fn report(&self) -> Value {
        json!({"drawings":self.cases,"top1":self.top1,"top5":self.top5,"mean_iou":self.iou/self.cases as f64})
    }
}
fn measure(weights: &[u8], subjects: &[Subject]) -> Score {
    let output: Vec<_> = subjects
        .iter()
        .map(|subject| {
            let pixels = learn::picture(weights, subject.word, 0).pixels;
            mask(|i| pixels[i] > 0)
        })
        .collect();
    let mut score = Score::default();
    for (label, subject) in subjects.iter().enumerate() {
        for target in &subject.targets {
            let matched = overlap(&output[label], target);
            // Charge all ties against the decoder. Identical images for all prompts
            // cannot earn a correct top-one or top-five label on this panel.
            let other = output
                .iter()
                .enumerate()
                .filter(|(i, img)| *i != label && overlap(img, target) >= matched)
                .count();
            score.cases += 1;
            score.top1 += usize::from(other == 0);
            score.top5 += usize::from(other < 5);
            score.iou += matched;
        }
    }
    score
}
pub(super) fn compare(dir: &Path) -> Result<(Vec<u8>, Value), String> {
    let dev = panel(dir, crate::holdout::TRAIN_END, false)?;
    let base = learn::train(dir)?;
    let base_dev = measure(&base, &dev);
    let mut best = base.clone();
    let mut chosen = "original";
    let mut best_rank = (base_dev.top1, base_dev.top5);
    let mut trials =
        vec![json!({"recipe":chosen,"development":base_dev.report(),"sha256":sha256_hex(&base)})];
    for (name, weight, pen) in [
        ("nouns8", 8., 1.),
        ("nouns32", 32., 1.),
        ("nouns8-fine", 8., 0.75),
        ("nouns32-fine", 32., 0.75),
    ] {
        let model = learn::fit(dir, weight, pen)?;
        let dev_score = measure(&model, &dev);
        let rank = (dev_score.top1, dev_score.top5);
        if dev_score.iou >= base_dev.iou * 0.98 && rank > best_rank {
            best_rank = rank;
            chosen = name;
            best = model.clone();
        }
        trials.push(
            json!({"recipe":name,"development":dev_score.report(),"sha256":sha256_hex(&model)}),
        );
    }
    let test = panel(dir, crate::holdout::TEST_START, true)?;
    let report = json!({"schema":1,"source":crate::holdout::DRAWINGS,"test_sha256":crate::holdout::PANEL,"chosen":chosen,"dev_classes":dev.len(),"test_classes":test.len(),
        "selection":"highest development top1 then top5, at least 98 percent of original development overlap",
        "trials":trials,"heldout_original":measure(&base,&test).report(),"heldout_selected":measure(&best,&test).report(),
        "original_sha256":sha256_hex(&base),"selected_sha256":sha256_hex(&best),"selected_grade":learn::grade(dir,&best)?});
    Ok((best, report))
}

// Exploratory reuse of the same targets and tie rule, without selecting a
// recipe from this result. Pair each subject with itself across both builds.
pub(super) fn layered_comparison(dir: &Path, weights: &[u8]) -> Result<Value, String> {
    let subjects = panel(dir, crate::holdout::TEST_START, true)?;
    let baseline = learn::train(dir)?;
    let mut deltas = vec![];
    for subject in subjects
        .iter()
        .filter(|s| !crate::holdout::UNSEEN.contains(&s.word))
    {
        let average = |model: &[u8]| {
            let pixels = learn::picture(model, subject.word, 0).pixels;
            let output = mask(|i| pixels[i] > 0);
            subject
                .targets
                .iter()
                .map(|m| overlap(&output, m))
                .sum::<f64>()
                / subject.targets.len() as f64
        };
        deltas.push(average(weights) - average(&baseline));
    }
    Ok(json!({
        "panel":"exploratory reuse of the 58-subject test",
        "baseline_sha256":sha256_hex(&baseline),
        "baseline":measure(&baseline,&subjects).report(),
        "layered":measure(weights,&subjects).report(),
        "seen_paired_iou":{"subjects":deltas.len(),"wins":deltas.iter().filter(|&&d|d>0.).count(),
            "mean_delta":deltas.iter().sum::<f64>()/deltas.len() as f64,
            "ci95":crate::stats::interval(deltas.into_iter().map(|d|(d,1.)))}
    }))
}
