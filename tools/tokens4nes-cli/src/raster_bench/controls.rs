//! Fixed strokes versus a per-noun medoid. Selection never sees the test rows.
use super::{BITS, CAP, Harness, VBLANK, encode, gc, link};
use crate::{holdout, nes2::sha256_hex, run_directory::RunDirectory, stats};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

type Mask = [u32; 32];

fn mask(canvas: &[u8]) -> Mask {
    let mut rows = [0; 32];
    for (i, &pixel) in canvas.iter().enumerate() {
        if pixel != 0 {
            rows[i / (4 * gc::SIDE)] |= 1 << ((i % gc::SIDE) / 4);
        }
    }
    rows
}

fn medoid(masks: &[Mask]) -> usize {
    let mut sums = vec![0u64; masks.len()];
    for (i, a) in masks.iter().enumerate() {
        for (j, b) in masks[..i].iter().enumerate() {
            let mut both = 0;
            let mut either = 0;
            for (&x, &y) in a.iter().zip(b) {
                both += (x & y).count_ones();
                either += (x | y).count_ones();
            }
            let points = 1_000_000 * u64::from(both) / u64::from(either.max(1));
            sums[i] += points;
            sums[j] += points;
        }
    }
    // min_by_key retains the first tied index.
    (0..masks.len())
        .min_by_key(|&i| std::cmp::Reverse(sums[i]))
        .unwrap()
}

struct Entry {
    index: usize,
    program: Vec<u8>,
    mask: Mask,
    rendered: gc::Canvas,
}

fn select(training: &[(String, gc::Drawing)], machines: &[Harness]) -> Result<Entry, String> {
    let masks: Vec<_> = training
        .iter()
        .map(|(_, d)| mask(&gc::rasterize(d)))
        .collect();
    let index = medoid(&masks);
    let sketch = gc::quantize(&training[index].1, BITS, CAP);
    let program = encode(&sketch.drawing)?;
    let rendered = gc::rasterize(&sketch.drawing);
    for h in machines {
        let (s, r) = h.run(&program, 6)?;
        if s.max_nmi > VBLANK {
            return Err(format!("{} exceeded vblank", h.label));
        }
        h.check(&r, &rendered, &s)?;
    }
    Ok(Entry {
        index,
        program,
        mask: masks[index],
        rendered,
    })
}

fn score(reference: &[u8], output: &[u8]) -> [f64; 2] {
    let [iou, recall, precision, ..] = gc::score(reference, output);
    [
        iou,
        if precision + recall == 0. {
            0.
        } else {
            2. * precision * recall / (precision + recall)
        },
    ]
}

type Means = [[f64; 2]; 3];
fn report(subjects: &[Means]) -> Value {
    let metric = |k: usize| {
        let mean = |index: usize| {
            subjects.iter().map(|s| s[index][k]).sum::<f64>() / subjects.len() as f64
        };
        let diff =
            |other: usize| stats::reported(subjects.iter().map(|s| (s[0][k] - s[other][k], 1.)));
        json!({"lookup":mean(0),"fixed_stroke":mean(1),"fixed_mask":mean(2),
            "lookup_minus_stroke_ci95":diff(1),"lookup_minus_mask_ci95":diff(2)})
    };
    json!({"subjects":subjects.len(),"iou":metric(0),"f1":metric(1)})
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let [dir] = args else {
        return Err("raster-controls <drawing-directory>".into());
    };
    let dir = Path::new(dir);
    holdout::check()?;
    if sha256_hex(include_bytes!("../../../../docs/stroke-control-plan.md"))
        != "915b3a0ce422c7f120e552cad139b738ccb910718c8eb9073c2cef2ce54cac9c"
    {
        return Err("stroke comparison plan changed".into());
    }
    gc::fetch(dir)?;
    let root = std::env::current_dir().map_err(|e| e.to_string())?;
    let tmp = RunDirectory::create(&std::env::temp_dir())?;
    let machines = [
        link(&root, &tmp.0, "sxrom", "SXROM", true)?,
        link(&root, &tmp.0, "mmc5", "MMC5", false)?,
    ];
    let mut entries = BTreeMap::new();
    let mut counts = [0usize; 1024];
    for (word, _, len, sha) in gc::rows().filter(|r| !holdout::UNSEEN.contains(&r.0)) {
        let drawings = gc::load(dir, word, len, sha)?;
        let training = &drawings[..holdout::TRAIN_END];
        let entry = select(training, &machines).map_err(|e| format!("{word}: {e}"))?;
        entries.insert(word, entry);
        for (_, d) in training {
            let bits = mask(&gc::rasterize(d));
            for (i, c) in counts.iter_mut().enumerate() {
                *c += ((bits[i / 32] >> (i % 32)) & 1) as usize;
            }
        }
    }
    if entries.len() != 55 {
        return Err("wrong training cohort".into());
    }
    let fixed: Vec<u8> = (0..gc::SIDE * gc::SIDE)
        .map(|i| {
            let cell = i / (4 * gc::SIDE) * 32 + i % gc::SIDE / 4;
            if 4 * counts[cell] >= entries.len() * holdout::TRAIN_END {
                3
            } else {
                0
            }
        })
        .collect();
    let slot = medoid(&entries.values().map(|e| e.mask).collect::<Vec<_>>());
    let (&fallback, base) = entries.iter().nth(slot).unwrap();
    let mut cases = Vec::new();
    let mut cohorts = [Vec::new(), Vec::new()];
    for (word, _, len, sha) in gc::rows() {
        let drawings = gc::load(dir, word, len, sha)?;
        let selected = entries.get(word).unwrap_or(base);
        let unseen = holdout::UNSEEN.contains(&word);
        if unseen == entries.contains_key(word) {
            return Err(format!("split mismatch for {word}"));
        }
        let mut means = [[0.; 2]; 3];
        for (_, drawing) in &drawings[gc::HELD] {
            let reference = gc::rasterize(drawing);
            for (sum, output) in means
                .iter_mut()
                .zip([&selected.rendered, &base.rendered, &fixed])
            {
                for (v, n) in sum.iter_mut().zip(score(&reference, output)) {
                    *v += n / gc::HELD.len() as f64;
                }
            }
        }
        cohorts[usize::from(unseen)].push(means);
        cases.push(json!({"subject":word,"lookup":if unseen{fallback}else{word},"training_row":selected.index,
            "bytes":selected.program.len(),"program_sha256":sha256_hex(&selected.program),"means":means}));
    }
    if cohorts[1].len() != 3 {
        return Err("wrong fallback cohort".into());
    }
    let report = json!({"schema":1,"plan_commit":"2cffd11dc576cc684fb9e0e45f0799640578ebbe",
        "source":holdout::STROKES,"fixed_subject":fallback,"program_bytes":entries.values().map(|e|e.program.len()).sum::<usize>(),
        "parity":machines.map(|h|json!({"mapper":h.label,"harness_sha256":h.sha,"checked_programs":entries.len(),"ppu_patterns":h.chr_ram})),
        "known":report(&cohorts[0]),"fallback":report(&cohorts[1]),"means_order":"lookup, fixed stroke, fixed mask, each [IoU, F1]","cases":cases});
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn representative_uses_shared_ink_and_first_tie() {
        let a = [1; 32];
        let b = [3; 32];
        let c = [2; 32];
        assert_eq!(medoid(&[a, b, c]), 1);
        assert_eq!(medoid(&[a, c]), 0);
        let mut canvas = vec![0; gc::SIDE * gc::SIDE];
        canvas[0] = 3;
        canvas[gc::SIDE * gc::SIDE - 1] = 3;
        let bits = mask(&canvas);
        assert_eq!((bits[0], bits[31]), (1, 1 << 31));
        assert_eq!(score(&canvas, &canvas), [1., 1.]);
    }
}
