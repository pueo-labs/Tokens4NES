//! Training the Idea Forge title student from the in-repo corpus, and the
//! automatic evidence: held-out titles, validity, diversity, originality and
//! two baselines at equal time.
use super::content::*;
use super::*;
use crate::nes2::sha256_hex;
use crate::ref_model::IntTransformer;
use std::fs;
use std::path::{Path, PathBuf};

pub fn default_run() -> PathBuf {
    Path::new("build/idea-forge").join(format!("student-{}",crate::holdout::registry_hash()))
}
pub const TABLES_DIR: &str = "build/idea-forge/tables";
pub const SEED: u64 = 1337;
pub const UPDATES: usize = 600;
pub const BATCH: usize = 16;
pub const RECEIPT: &str = "docs/idea-forge.json";
pub const CART_RECEIPT: &str = "docs/idea-forge-cart.json";

/// Frozen seed set for the validity and diversity evidence.
pub const FROZEN_SEEDS: [u16; 16] = [
    0x0001, 0x1D2B, 0x2F17, 0x3A9C, 0x4E21, 0x5B70, 0x6C03, 0x7D88, 0x8E15, 0x9F42, 0xA0B9, 0xB1C6, 0xC2D3, 0xD3E0, 0xE4F1, 0xF502,
];
pub const FROZEN_TEXTS: [&str; 6] = ["RAINY LIGHTHOUSE", "A CAT WHO MAILS", "ROBOT BAKERY", "SNOW FOX", "MOON MINE", "OTTER RACE"];

pub struct Student {
    pub model: PathBuf,
    pub sha256: String,
}

/// Train (or reuse a finished run of) the title student: stories260K warm
/// start, the repository's own AdamW trainer, fixed seed, the in-repo corpus.
pub fn train(dir: &Path) -> Result<Student, String> {
    crate::holdout::check()?;
    let corpus = corpus_jsonl()?;
    let corpus_sha = sha256_hex(corpus.as_bytes());
    let step = dir.join(format!("step-{UPDATES:06}"));
    let manifest = step.join("manifest.json");
    let reusable = fs::read_to_string(&manifest).ok().and_then(|m| serde_json::from_str::<serde_json::Value>(&m).ok()).is_some_and(|m| {
        let c = &m["training_config"];
        c["evaluation_registry"] == crate::holdout::registry_hash() && c["corpus_sha256"] == corpus_sha.as_str() && c["seed"] == SEED && c["updates"] == UPDATES && c["batch"] == BATCH && c["initialization"] == "stock"
    });
    if !reusable {
        if dir.try_exists().map_err(|e| e.to_string())? {
            return Err(format!("{} is not a reusable Idea Forge run. Choose a fresh directory.",dir.display()));
        }
        let scratch = crate::run_directory::RunDirectory::create(&std::env::temp_dir())?;
        let corpus_path = scratch.0.join("titles.jsonl");
        fs::write(&corpus_path, &corpus).map_err(|e| e.to_string())?;
        let output = dir.to_str().ok_or("invalid output path")?;
        let args: Vec<String> = [
            "--corpus", corpus_path.to_str().ok_or("invalid corpus path")?, "--out", output,
            "--warm-start", "models/stories260K.bin", "--seed", &SEED.to_string(),
            "--updates", &UPDATES.to_string(), "--batch", &BATCH.to_string(),
        ].iter().map(|s| s.to_string()).collect();
        crate::trainer::run(&args)?;
    }
    let model = step.join("student.bin");
    let sha256 = crate::foundry::student_identity(&manifest)?;
    let got = sha256_hex(&fs::read(&model).map_err(|e| e.to_string())?);
    if got != sha256 {
        return Err("Idea Forge student differs from its manifest".into());
    }
    Ok(Student { model, sha256 })
}

/// Convert the student into cartridge banks and write the Idea Forge tables.
pub fn stage(tables: &Path) -> Result<(Student, u16), String> {
    let student = train(&default_run())?;
    let s = crate::convert::convert_with_identity(&student.model, Path::new("models/tok512.bin"), tables, Some(&student.sha256), false)?;
    let lex = load_lexicon()?;
    let (text, plan, chr) = tables::generate(&lex)?;
    fs::write(tables.join("idea_forge_chr.bin"), chr).map_err(|e| e.to_string())?;
    fs::write(tables.join("idea_forge_text.inc"), text).map_err(|e| e.to_string())?;
    fs::write(tables.join("idea_forge_plan.inc"), plan).map_err(|e| e.to_string())?;
    Ok((student, s.master_crc16))
}

pub fn int_model(tables: &Path) -> Result<IntLogits, String> {
    Ok(IntLogits::new(IntTransformer::load(tables)?))
}

/// Held-out titles from the corpus: constrained greedy draft per split.
pub fn heldout(lex: &Lexicon, model: &mut dyn Logits, split: &str) -> Result<serde_json::Value, String> {
    let rows = corpus()?;
    let train_titles: Vec<String> = rows.iter().filter(|r| split_of(r.0, r.1) == "train").map(|r| format!("{} {}", r.2, r.3)).collect();
    let (mut n, mut exact, mut rel, mut copy, mut passes) = (0, 0, 0, 0, 0);
    let mut samples = Vec::new();
    for (s, v, a, b) in rows.iter().filter(|r| split_of(r.0, r.1) == split) {
        let job = draft(lex, model, lex.prompt(*s, *v), 0, None, None);
        let (Some(w1), Some(w2)) = (job.w1, job.w2) else { continue };
        let (x, y) = (&lex.w1.words[w1 as usize], &lex.w2.words[w2 as usize]);
        n += 1;
        passes += job.passes;
        exact += usize::from(x == a && y == b);
        // Relevant: the first word appears in the setting's row or the head in the verb's column.
        let row_words: Vec<&String> = rows.iter().filter(|r| r.0 == *s && split_of(r.0, r.1) == "train").map(|r| &r.2).collect();
        let col_words: Vec<&String> = rows.iter().filter(|r| r.1 == *v && split_of(r.0, r.1) == "train").map(|r| &r.3).collect();
        rel += usize::from(row_words.contains(&x) || col_words.contains(&y));
        copy += usize::from(train_titles.contains(&format!("{x} {y}")));
        if samples.len() < 8 {
            samples.push(format!("{} {} -> {x} {y} (authored {a} {b})", SETTINGS[*s as usize].kw, VERBS[*v as usize].kw));
        }
    }
    let source = if split == "dev" {
        serde_json::json!({"path":crate::holdout::TITLES.path,"sha256":crate::holdout::TITLES.sha256,"selector":"(7*setting + 3*verb) % 10 = 0"})
    } else { serde_json::json!(crate::holdout::TITLES) };
    Ok(serde_json::json!({"source":source,"split": split, "cases": n, "exact_authored": exact, "relevant": rel, "copied_training_title": copy, "mean_passes": passes as f64 / n.max(1) as f64, "samples": samples}))
}

struct Tally {
    cards: usize,
    valid: usize,
    critic_fail: [usize; 6],
    genres: usize,
    verbs: usize,
    ais: usize,
    titles: usize,
    runs: usize,
    commercial_hits: usize,
    novel_titles: usize,
    relevant_titles: usize,
    model_titles: usize,
}

fn tally(lex: &Lexicon, cr: &Critics, runs: &[Vec<Card>]) -> Result<serde_json::Value, String> {
    let rows = corpus()?;
    let corpus_titles: Vec<String> = rows.iter().map(|r| format!("{} {}", r.2, r.3)).collect();
    let mut t = Tally { cards: 0, valid: 0, critic_fail: [0; 6], genres: 0, verbs: 0, ais: 0, titles: 0, runs: runs.len(), commercial_hits: 0, novel_titles: 0, relevant_titles: 0, model_titles: 0 };
    for cards in runs {
        let mut g = std::collections::BTreeSet::new();
        let mut v = std::collections::BTreeSet::new();
        let mut a = std::collections::BTreeSet::new();
        let mut ti = std::collections::BTreeSet::new();
        for (i, c) in cards.iter().enumerate() {
            let others: Vec<Card> = cards.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, o)| *o).collect();
            let (mut mask, _) = cr.check(c, &cards[..i]);
            if !cr.title_ok(c, &others) {
                mask &= !C_DISTINCT;
            }
            t.cards += 1;
            t.valid += usize::from(mask == C_ALL);
            for (k, f) in t.critic_fail.iter_mut().enumerate() {
                *f += usize::from(mask & (1 << k) == 0);
            }
            t.commercial_hits += usize::from(!cr.original(c));
            let title = format!("{} {}", lex.w1.words[c.w1 as usize], lex.w2.words[c.w2 as usize]);
            t.novel_titles += usize::from(!corpus_titles.contains(&title));
            let rel = rows.iter().any(|r| (r.0 == c.setting && r.2 == lex.w1.words[c.w1 as usize]) || (r.1 == c.verb && r.3 == lex.w2.words[c.w2 as usize]));
            t.relevant_titles += usize::from(rel);
            t.model_titles += usize::from(c.flags & F_MODEL != 0);
            g.insert(c.genre);
            v.insert(c.verb);
            a.insert(c.ai);
            ti.insert(title);
        }
        t.genres += g.len();
        t.verbs += v.len();
        t.ais += a.len();
        t.titles += ti.len();
    }
    let r = t.runs as f64;
    Ok(serde_json::json!({
        "cards": t.cards, "valid": t.valid,
        "critic_failures": CRITIC_NAMES.iter().zip(t.critic_fail).map(|(n, f)| (n.to_string(), f)).collect::<BTreeMap<_, _>>(),
        "mean_distinct_genres_per_ten": t.genres as f64 / r, "mean_distinct_verbs_per_ten": t.verbs as f64 / r,
        "mean_distinct_ai_per_ten": t.ais as f64 / r, "mean_distinct_titles_per_ten": t.titles as f64 / r,
        "commercial_hits": t.commercial_hits, "titles_not_in_corpus": t.novel_titles, "titles_tied_to_setting_or_verb": t.relevant_titles,
        "model_titles": t.model_titles,
    }))
}

/// Authored-template baseline: every field drawn independently from the same
/// blocks with the cartridge's generator, template title, no critics.
fn template_card(lex: &Lexicon, rng: &mut Rng, pins: &Pins) -> Card {
    let mut c = Card::default();
    let pin = |p: u8, r: &mut Rng, m: u16| if p != NO_PIN { p } else { r.pick(m).unwrap() };
    c.setting = pin(pins.setting, rng, 0xFFFF);
    c.genre = pin(pins.genre, rng, 0x0FFF);
    c.verb = pin(pins.verb, rng, 0xFFFF);
    c.hero = pin(pins.hero, rng, 0xFFFF);
    c.adj = rng.pick(0xFF).unwrap();
    c.twist = rng.pick(0xFFFF).unwrap();
    c.ai = rng.pick(0x3F).unwrap();
    c.board = rng.pick(3).unwrap();
    c.w1 = lex.w1.id(SETTINGS[c.setting as usize].tw);
    c.w2 = lex.w2.id(VERBS[c.verb as usize].tw);
    c
}

/// Evidence receipt; `--write` refreshes docs/idea-forge.json, otherwise the
/// run must reproduce it byte for byte.
pub fn report(args: &[String]) -> Result<(), String> {
    let write = args.iter().any(|a| a == "--write");
    let tables = Path::new(TABLES_DIR);
    let (student, _) = stage(tables)?;
    let lex = load_lexicon()?;
    let cr = Critics::new(&lex);
    let mut model = int_model(tables)?;
    let dev = heldout(&lex, &mut model, "dev")?;
    let test = heldout(&lex, &mut model, "test")?;
    let mut seeds: Vec<(u16, String)> = FROZEN_SEEDS.iter().map(|&s| (s, String::new())).collect();
    seeds.extend(FROZEN_TEXTS.iter().map(|t| (text_seed(t), t.to_string())));
    let (mut full, mut retrieval, mut tmpl, mut tmpl_eq) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut passes = Vec::new();
    let mut steps_rev = (0usize, 0usize, 0usize);
    for (seed, text) in &seeds {
        let f = forge(&cr, Some(&mut model), *seed, text, CARDS);
        passes.push(f.jobs.iter().map(|j| j.passes).sum::<usize>());
        steps_rev.0 += f.run.steps.iter().filter(|s| matches!(s, Step::Revise(..))).count();
        steps_rev.1 += f.run.steps.iter().filter(|s| matches!(s, Step::TitleRevise(..))).count();
        steps_rev.2 += f.run.cards.iter().filter(|c| c.flags & F_FALLBACK != 0).count();
        full.push(f.run.cards.clone());
        retrieval.push(forge(&cr, None, *seed, text, 0).run.cards);
        let pins = pins_for(text);
        let mut rng = Rng::new(*seed);
        tmpl.push((0..CARDS).map(|_| template_card(&lex, &mut rng, &pins)).collect::<Vec<_>>());
        // Equal time: the template generator may draw as many candidates per
        // slot as the model's passes would allow (one card per frame budget is
        // far above that), keeping the first that passes every critic.
        let mut rng = Rng::new(*seed);
        let mut kept: Vec<Card> = Vec::new();
        for _ in 0..CARDS {
            let mut chosen = None;
            for _ in 0..4096 {
                let c = template_card(&lex, &mut rng, &pins);
                let (m, _) = cr.check(&c, &kept);
                if m == C_ALL {
                    chosen = Some(c);
                    break;
                }
            }
            kept.push(chosen.unwrap_or_else(|| template_card(&lex, &mut rng, &pins)));
        }
        tmpl_eq.push(kept);
    }
    passes.sort();
    let receipt = serde_json::json!({
        "schema": "idea-forge-evidence-v1",
        "student_sha256": student.sha256,
        "training": {"corpus": "test/idea-forge/titles.txt", "corpus_jsonl_sha256": sha256_hex(corpus_jsonl()?.as_bytes()), "records": corpus()?.len(), "seed": SEED, "updates": UPDATES, "batch": BATCH, "initialization": "stories260K warm start"},
        "heldout_dev": dev, "heldout_test": test,
        "frozen_runs": seeds.len(),
        "planning_revisions": steps_rev.0, "title_revisions": steps_rev.1, "fallback_cards": steps_rev.2,
        "passes_per_run": {"min": passes.first(), "median": passes[passes.len() / 2], "max": passes.last()},
        "full": tally(&lex, &cr, &full)?,
        "retrieval_baseline": tally(&lex, &cr, &retrieval)?,
        "template_baseline": tally(&lex, &cr, &tmpl)?,
        "template_best_of_n_equal_time": tally(&lex, &cr, &tmpl_eq)?,
        "commercial_list": {"file": "test/idea-forge/commercial-titles.txt", "entries": commercial_entries().len(), "distinct_hashes": commercial_hashes().len()},
    });
    let text = serde_json::to_string_pretty(&receipt).map_err(|e| e.to_string())? + "\n";
    if args.iter().any(|a| a == "--print") {
        print!("{text}");
    }
    if write {
        fs::write(RECEIPT, &text).map_err(|e| e.to_string())?;
        println!("wrote {RECEIPT}");
        return Ok(());
    }
    let old = fs::read_to_string(RECEIPT).map_err(|e| format!("{RECEIPT}: {e} (run idea-forge evidence --write)"))?;
    if old != text {
        return Err(format!("{RECEIPT} differs from this run; review and run idea-forge evidence --write"));
    }
    println!("Idea Forge evidence matches {RECEIPT}: student {}", &student.sha256[..16]);
    Ok(())
}

/// Train (or reuse) the title student and stage its banks and the Idea Forge
/// tables under build/idea-forge/tables. Returns the directory that holds
/// `tables/`, searched first when the cartridge is assembled.
pub fn stage_dir(repo_root: &Path) -> Result<PathBuf, String> {
    let dir = repo_root.join("build/idea-forge");
    stage(&dir.join("tables"))?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn train_and_export_preserve_existing_files() {
        let temp = crate::run_directory::RunDirectory::create(&std::env::temp_dir()).unwrap();
        let run = temp.0.join("student");
        fs::create_dir(&run).unwrap();
        let keep = run.join("notes.txt");
        let titles = temp.0.join("titles.jsonl");
        fs::write(&keep, "keep").unwrap();
        fs::write(&titles, "mine").unwrap();
        assert!(train(&run).is_err_and(|e| e.contains("fresh directory")));
        assert!(crate::idea_forge::run(&["corpus".into(), titles.display().to_string()]).is_err());
        assert_eq!(fs::read(keep).unwrap(), b"keep");
        assert_eq!(fs::read(titles).unwrap(), b"mine");
    }
}
