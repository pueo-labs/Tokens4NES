//! Fit a word-context pronunciation table in one MMC1 bank.
//! Training and held-out scoring run on the host. The cart uses byte lookups.
mod family;
use crate::{imagine::bounded_file, nes2::sha256_hex};
use serde_json::json;
use std::{collections::BTreeMap, path::Path};

pub const DIGEST: &str = "81917843c7f44ce2b094ac63873c2c7a4cf802040792c455ba3ca406891c3d22";
pub const PHONES: &str = "_ AA AE AH AO AW AY B CH D DH EH ER EY F G HH IH IY JH K L M N NG OW OY P R S SH T TH UH UW V W Y Z ZH";
const CLASSES: [u8; 26] = [
    1, 8, 9, 10, 2, 11, 9, 12, 3, 9, 9, 13, 8, 14, 4, 8, 9, 13, 15, 10, 5, 11, 6, 15, 7, 15,
];
const CELLS: usize = 26 * 256;
type Pair = [u8; 2];

fn cell(bytes: &[u8], i: usize) -> usize {
    let class = |v: u8| usize::from(CLASSES[usize::from(v - b'a')]);
    let prev = i.checked_sub(1).map_or(0, |k| class(bytes[k]));
    let next = bytes.get(i + 1).map_or(0, |&b| class(b));
    usize::from(bytes[i] - b'a') * 256 + prev * 16 + next
}
fn preferred(c: u8, phone: &str) -> bool {
    let allowed = match c {
        b'a' => "AA AE AH AO AW AY EY",
        b'b' => "B",
        b'c' => "K S CH",
        b'd' => "D DH T",
        b'e' => "EH IY IH ER AH EY",
        b'f' => "F",
        b'g' => "G JH NG",
        b'h' => "HH CH SH TH DH",
        b'i' => "IH IY AY AH ER",
        b'j' => "JH",
        b'k' => "K",
        b'l' => "L",
        b'm' => "M",
        b'n' => "N NG",
        b'o' => "AA AO OW OY AH UW UH AW",
        b'p' => "P F",
        b'q' => "K",
        b'r' => "R ER",
        b's' => "S Z SH ZH",
        b't' => "T TH DH SH CH",
        b'u' => "UW UH AH ER Y",
        b'v' => "V",
        b'w' => "W",
        b'x' => "K S Z G",
        b'y' => "Y IY IH AY",
        b'z' => "Z",
        _ => "",
    };
    allowed.split_whitespace().any(|p| p == phone)
}
// Dynamic alignment to zero, one or two successive phones per letter.
fn align(word: &[u8], pron: &[u8], names: &[&str]) -> Vec<Pair> {
    let width = pron.len() + 1;
    let mut cost = vec![u16::MAX; (word.len() + 1) * width];
    let mut back = vec![0u8; cost.len()];
    cost[0] = 0;
    for (i, &letter) in word.iter().enumerate() {
        for j in 0..width {
            let prior = cost[i * width + j];
            if prior == u16::MAX {
                continue;
            }
            for count in [1usize, 0, 2] {
                if j + count >= width {
                    continue;
                }
                let penalty = match count {
                    0 => {
                        if b"aehiouwy".contains(&letter) {
                            3
                        } else {
                            5
                        }
                    }
                    1 => {
                        if preferred(letter, names[pron[j] as usize]) {
                            0
                        } else {
                            6
                        }
                    }
                    _ => {
                        2 + pron[j..j + 2]
                            .iter()
                            .map(|p| {
                                if preferred(letter, names[*p as usize]) {
                                    0
                                } else {
                                    5
                                }
                            })
                            .sum::<u16>()
                    }
                };
                let k = (i + 1) * width + j + count;
                if prior + penalty < cost[k] {
                    cost[k] = prior + penalty;
                    back[k] = count as u8;
                }
            }
        }
    }
    let mut pos = pron.len();
    let mut out = vec![[0, 0]; word.len()];
    for i in (0..word.len()).rev() {
        let count = back[(i + 1) * width + pos] as usize;
        out[i][..count].copy_from_slice(&pron[pos - count..pos]);
        pos -= count;
    }
    out
}
fn mode(counts: &BTreeMap<Pair, u32>) -> Pair {
    counts
        .iter()
        .max_by_key(|(pair, n)| (**n, std::cmp::Reverse(**pair)))
        .map_or([0, 0], |(p, _)| *p)
}
fn distance(a: &[u8], b: &[u8]) -> usize {
    let mut row = (0..=b.len()).collect::<Vec<_>>();
    for (i, &p) in a.iter().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, &q) in b.iter().enumerate() {
            let old = row[j + 1];
            row[j + 1] = (row[j] + 1).min(old + 1).min(prev + usize::from(p != q));
            prev = old;
        }
    }
    row[b.len()]
}
pub fn pronounce(model: &[u8], word: &[u8]) -> Vec<u8> {
    let mut phones = Vec::new();
    for i in 0..word.len() {
        let k = cell(word, i);
        phones.extend([model[k], model[CELLS + k]].into_iter().filter(|p| *p != 0));
    }
    phones
}
pub fn train(path: &Path) -> Result<(Vec<u8>, serde_json::Value), String> {
    score(path, false)
}

/// Hold out whole spelling families for the second plan. The production
/// model remains the historical word-split control.
pub fn family_score(path: &Path) -> Result<serde_json::Value, String> {
    score_split(path, true, true).map(|(_, report)| report)
}
fn test_fold(word: &[u8]) -> bool {
    word.iter()
        .fold(2166136261u32, |h, b| {
            (h ^ u32::from(*b)).wrapping_mul(16777619)
        })
        .is_multiple_of(10)
}

pub fn score(path: &Path, intervals: bool) -> Result<(Vec<u8>, serde_json::Value), String> {
    score_split(path, intervals, false)
}

fn score_split(
    path: &Path,
    intervals: bool,
    disjoint: bool,
) -> Result<(Vec<u8>, serde_json::Value), String> {
    crate::holdout::check()?;
    let file = bounded_file(path, 3618488)?;
    if sha256_hex(&file) != DIGEST {
        return Err("CMUdict digest mismatch".into());
    }
    let data = std::str::from_utf8(&file).map_err(|e| e.to_string())?;
    let names: Vec<_> = PHONES.split_whitespace().collect();
    let mut contexts = vec![BTreeMap::<Pair, u32>::new(); CELLS];
    let mut letters = vec![BTreeMap::<Pair, u32>::new(); 26];
    let mut held = Vec::new();
    let mut fixture = Vec::new();
    let mut fitted = 0;
    let mut eligible = Vec::new();
    for line in data.lines() {
        let mut parts = line.split('#').next().unwrap_or("").split_whitespace();
        let Some(word) = parts.next() else { continue };
        if word.len() > 24 || !word.bytes().all(|b| b.is_ascii_lowercase()) {
            continue;
        }
        let pron = parts
            .map(|s| {
                let plain = s.trim_end_matches(|c: char| c.is_ascii_digit());
                names
                    .iter()
                    .position(|p| *p == plain)
                    .map(|i| i as u8)
                    .ok_or_else(|| format!("unknown phone {plain}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if pron.is_empty() || pron.len() > word.len() * 2 {
            continue;
        }
        eligible.push((word, pron));
    }
    let groups = disjoint.then(|| family::keys(eligible.iter().map(|(word, _)| *word)));
    let mut excluded = 0;
    let mut train_keys = std::collections::BTreeSet::new();
    for (word, pron) in eligible {
        let w = word.as_bytes();
        let key = groups.as_ref().map_or(w, |g| g[word].as_bytes());
        if test_fold(key) {
            fixture.push(w.len() as u8);
            fixture.extend_from_slice(w);
            fixture.push(pron.len() as u8);
            fixture.extend_from_slice(&pron);
            held.push((w, pron, key));
            continue;
        }
        if disjoint && test_fold(w) {
            excluded += 1;
            continue;
        }
        if disjoint {
            train_keys.insert(key);
        }
        fitted += 1;
        for (i, pair) in align(w, &pron, &names).into_iter().enumerate() {
            *letters[(w[i] - b'a') as usize].entry(pair).or_default() += 1;
            *contexts[cell(w, i)].entry(pair).or_default() += 1;
        }
    }
    if disjoint && sha256_hex(&fixture) != crate::holdout::FAMILY_WORDS {
        return Err(format!(
            "speech family test fold changed: {}",
            sha256_hex(&fixture)
        ));
    }
    if !disjoint && sha256_hex(&fixture) != crate::holdout::WORDS {
        return Err("speech test fold changed".into());
    }
    let mut model = vec![0; CELLS * 2];
    let mut base = vec![0; CELLS * 2];
    for i in 0..CELLS {
        let fallback = mode(&letters[i / 256]);
        let pair = if contexts[i].is_empty() {
            fallback
        } else {
            mode(&contexts[i])
        };
        for j in 0..2 {
            model[i + j * CELLS] = pair[j];
            base[i + j * CELLS] = fallback[j];
        }
    }
    let evaluate = |m: &[u8]| {
        let mut edits = 0;
        let mut phones = 0;
        let mut exact = 0;
        for (word, want, _) in &held {
            let got = pronounce(m, word);
            edits += distance(&got, want);
            phones += want.len();
            exact += usize::from(got == *want);
        }
        json!({"exact_words":exact,"phone_edits":edits,"reference_phones":phones,"phone_error_rate":edits as f64/phones as f64})
    };
    let mut report = json!({"schema":2,"source":crate::holdout::SPEECH,"plan_commit":crate::holdout::PLAN,"dictionary_sha256":DIGEST,"model_sha256":sha256_hex(&model),"bytes":model.len(),
        "training_words":fitted,"test_words":held.len(),"letter_baseline":evaluate(&base),"context_model":evaluate(&model)});
    if intervals {
        // On the legacy split, group spelling relatives for inference
        // only. A shared prefix is an imperfect proxy for a word family.
        let mut families = BTreeMap::<&[u8], [f64; 6]>::new();
        for (word, want, key) in &held {
            let unit = if disjoint {
                *key
            } else {
                &word[..word.len().min(4)]
            };
            let family = families.entry(unit).or_default();
            family[0] += 1.;
            family[1] += want.len() as f64;
            for (i, table) in [&base, &model].into_iter().enumerate() {
                let got = pronounce(table, word);
                family[2 + i] += f64::from(got == *want);
                family[4 + i] += distance(&got, want) as f64;
            }
        }
        let ci = |num: usize, sub: Option<usize>, den: usize| {
            crate::stats::interval(
                families
                    .values()
                    .map(|r| (r[num] - sub.map_or(0., |i| r[i]), r[den])),
            )
        };
        report["test_sha256"] = json!(sha256_hex(&fixture));
        report["family_ci95"] = json!({"unit":"first four letters, shorter words intact","groups":families.len(),
            "letter_exact_rate":ci(2,None,0),"context_exact_rate":ci(3,None,0),"context_minus_letter_exact_rate":ci(3,Some(2),0),
            "letter_phone_error":ci(4,None,1),"context_phone_error":ci(5,None,1),"context_minus_letter_phone_error":ci(5,Some(4),1)});
        if disjoint {
            if families.is_empty()
                || train_keys.is_empty()
                || families.keys().any(|k| train_keys.contains(k))
            {
                return Err("speech folds overlap or are empty".into());
            }
            report["plan_commit"] = json!(crate::transfer::PLAN);
            report["source"]["selector"] =
                json!("FNV-1a32 of smallest family spelling modulo 10 equals zero");
            report["family_ci95"]["unit"] = json!("connected spelling family");
            report["excluded_legacy_test_words"] = json!(excluded);
            report["training_families"] = json!(train_keys.len());
            report["control_sha256"] = json!(sha256_hex(&base));
            report["signs"] = crate::transfer::signs(families.values().map(|row| row[4] - row[5]));
        }
    }
    Ok((model, report))
}
