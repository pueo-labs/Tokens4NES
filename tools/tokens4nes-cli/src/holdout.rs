//! Frozen evaluation sources. Mixed sources are pinned before splitting.
//! Keep the selector with the source, since the same file can serve two panels.
use crate::{foundry::CorpusRecord, nes2::sha256_hex};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

pub const PLAN: &str = "e41f69de6e136c0775f10b6e54ac4177ce674684";
pub const STORIES: &str = include_str!("../../../test/corpus/tinystories-validation.txt");
pub const SHORT: &str = include_str!("../../../test/corpus/short-passages.txt");
pub const PLACES: &str = include_str!("../../../test/foundry/places.txt");
const PILOT: &str = include_str!("../../../test/foundry/low-water-pilot.jsonl");
pub const UNSEEN: [&str; 3] = ["cactus", "tent", "whale"];
pub const TRAIN_END: usize = 48;
pub const TEST_START: usize = 56;
pub const PANEL: &str = "b36019f03067246df69c5c13d24ef6cda2c4f5951c4756f7d6bb30cb8543e8da";
pub const WORDS: &str = "079dc1c252e8915b39d3384b2ca652d26c4505f25c5611bfe6ff9eaca48c49ff";
pub const TILE_STREAMS: [(&str, &str); 3] = [
    (
        "turtle",
        "ad02dd2d87a1971bfb677849294a1a4068466c0a2b5c13e224ec530b6f264edd",
    ),
    (
        "tin_roof",
        "2b8c3613ca172bd57c640deb1f607732f6da59cb96a2aab597d1a30731acf184",
    ),
    (
        "second_shift",
        "f10a0bd6c1eef2acef60bdbb0216d995523d542c5cda78e44c2b74c36d844b02",
    ),
];

#[derive(Clone, Copy, serde::Serialize)]
pub struct Set {
    pub path: &'static str,
    pub sha256: &'static str,
    selector: &'static str,
}
pub const LANGUAGE: Set = Set {
    path: "test/corpus/tinystories-validation.txt",
    sha256: "8be04e94de0435810c751e86ab8fe9e1566144da600446a3383316bfb57796ab",
    selector: "all 300 excerpts",
};
pub const SMOKE: Set = Set {
    path: "test/corpus/short-passages.txt",
    sha256: "9153df6219061d114ed7be2c5263ede76b63465a58bfac44897de7993054db68",
    selector: "all eight lines",
};
pub const VILLAGE: Set = Set {
    path: "test/foundry/places.txt",
    sha256: "fd958b6de6f873f2f0df7822f8434c142e6ccd7e019f8c4531ba6fc5a5d0e630",
    selector: "test places, every scene",
};
pub const SMALL: Set = Set {
    path: "test/foundry/low-water-pilot.jsonl",
    sha256: "646fe27e8e8ff441b665395eedc00fe1464d3ca36d989e96740c13d1095d95b2",
    selector: "split=test",
};
pub const TITLES: Set = Set {
    path: "test/idea-forge/titles.txt",
    sha256: "6da0c3f898daf89222c32969d1ee393a630ef5d65a15cb71f079a2fbebe4ba91",
    selector: "(7*setting + 3*verb) % 10 = 5",
};
pub const DRAWINGS: Set = Set {
    path: "test/imagine/sources.txt",
    sha256: "db830e602a9b524c57a5f3e342749f2e8ee689c5eef3334522f5600ad41f179b",
    selector: "56..64 per subject, exclude cactus tent whale from fit and selection",
};
pub const NEW_PANEL: &str = "fb5630ca8fe03da38bcae18d5db52836af5ec1004775a009cef046e60a183f82";
pub const FAMILY_WORDS: &str = "c0a49d35c1fb1a40ba6b0392db1fe5575475ccef2b87552a3d5227f936949274";
pub const NEW_DRAWINGS: Set = Set {
    path: "test/imagine/transfer.txt",
    sha256: "2d8f63298511ed05572a02108ee9eb018b8917ad0244af95a0ad562aadba6833",
    selector: "56..64 per new subject, exclude entire subjects from fit and selection",
};
pub const SPEECH: Set = Set {
    path: crate::ci::CMUDICT_URL,
    sha256: crate::voice_model::DIGEST,
    selector: "eligible lowercase words, FNV-1a32 mod 10 = 0",
};
pub const STROKES: Set = Set {
    path: "test/graphics-ceiling/strokes.txt",
    sha256: "d6f504f7a9f1c1e0973159c86a1f1fe7f70b26bf98a79c17001245fa9036030b",
    selector: DRAWINGS.selector,
};

pub fn registry() -> Value {
    json!({"plan_commit":PLAN,"sources":[LANGUAGE,SMOKE,SMALL,VILLAGE,TITLES,DRAWINGS,STROKES,SPEECH],
        "quick_draw_test_sha256":PANEL,"speech_test_sha256":WORDS,
        "transfer":{"plan_commit":crate::transfer::PLAN,"source":NEW_DRAWINGS,"quick_draw_test_sha256":NEW_PANEL,"speech_test_sha256":FAMILY_WORDS,"speech_selector":"FNV-1a32 of smallest family spelling modulo 10 equals zero"},
        "tile_streams":TILE_STREAMS.map(|(name,hash)|json!({"path":format!("build/{name}_sxrom.nes"),"tile_stream_sha256":hash}))})
}
pub fn registry_hash() -> String {
    sha256_hex(registry().to_string().as_bytes())
}

fn verify(set: Set, bytes: &[u8]) -> Result<(), String> {
    if sha256_hex(bytes) != set.sha256 {
        return Err(format!("frozen evaluation source changed: {}", set.path));
    }
    Ok(())
}

const EMBEDDED: [(Set, &str); 8] = [
    (LANGUAGE, STORIES),
    (SMOKE, SHORT),
    (SMALL, PILOT),
    (VILLAGE, PLACES),
    (TITLES, crate::idea_forge::TITLES),
    (DRAWINGS, crate::imagine::learn::INDEX),
    (NEW_DRAWINGS, crate::transfer::INDEX),
    (STROKES, crate::graphics_ceiling::INDEX),
];
static SOURCES: LazyLock<Result<(), String>> = LazyLock::new(|| {
    for (set, source) in EMBEDDED {
        verify(set, source.as_bytes())?;
    }
    if sha256_hex(include_bytes!("../../../docs/eval-plan-2.md"))
        != "3aeaaaab64ccd6509c591a86cedd3f50cefa2e679825d10291f361032303cf1a"
    {
        return Err("transfer plan changed, register a new plan".into());
    }
    if sha256_hex(include_bytes!("../../../docs/eval-plan.md"))
        != "4d581fda1841abbe3c498076168aacca6af1de2ae80a8ac5f9efe3a355265f46"
    {
        return Err("evaluation plan changed, register a new plan".into());
    }
    Ok(())
});
pub fn check() -> Result<(), String> {
    SOURCES.clone()
}

// The model sees short fragments. Detect a copied span even when a whole
// passage would exceed the training envelope or its punctuation was edited.
const WIDTH: usize = 12;
fn spans(text: &str) -> impl Iterator<Item = String> + '_ {
    let mut window = std::collections::VecDeque::with_capacity(WIDTH);
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .filter_map(move |w| {
            if window.len() == WIDTH {
                window.pop_front();
            }
            window.push_back(w.to_lowercase());
            (window.len() == WIDTH).then(|| window.make_contiguous().join(" "))
        })
}
static SPANS: LazyLock<HashSet<String>> = LazyLock::new(|| {
    STORIES
        .split("<|endoftext|>")
        .chain(SHORT.lines())
        .flat_map(spans)
        .collect()
});

fn sorted_hash(text: &str) -> String {
    let mut rows: Vec<_> = text.lines().collect();
    rows.sort_unstable();
    rows.push("");
    sha256_hex(rows.join("\n").as_bytes())
}

/// A raw phrase file has no separate evaluation rows. Compare shuffled
/// inventories too, before the projector has a chance to drop records.
pub fn reject_text(text: &str) -> Result<(), String> {
    check()?;
    let count = text.lines().count();
    let sorted = std::cell::LazyCell::new(|| sorted_hash(text));
    for (set, source) in EMBEDDED {
        if count == source.lines().count() && *sorted == sorted_hash(source) {
            return Err(format!("protected evaluation file: {}", set.path));
        }
    }
    if count == 135166
        && *sorted == "b5d066684afe19c49d9bb7d6ad174ed1741637f8cfd1e4b595a1970bc410f7f9"
    {
        return Err("protected evaluation file: CMUdict".into());
    }
    reject_span(text)
}

fn reject_span(text: &str) -> Result<(), String> {
    if spans(text).any(|span| SPANS.contains(&span)) {
        return Err("protected evaluation text in training input".into());
    }
    Ok(())
}

fn key(prompt: &str) -> String {
    prompt.split_whitespace().collect::<String>().to_lowercase()
}
fn prompts() -> Result<HashMap<String, &'static str>, String> {
    let mut held = HashMap::new();
    for row in PILOT.lines() {
        let r: CorpusRecord = serde_json::from_str(row).map_err(|e| e.to_string())?;
        if r.split.as_deref() == Some("test") {
            held.insert(key(&r.prompt), SMALL.path);
        }
    }
    for family in PLACES
        .lines()
        .filter_map(|l| l.strip_prefix("test "))
        .flat_map(str::split_whitespace)
    {
        for (state, _) in crate::scene_student::SCENES {
            held.insert(key(&format!("{family}{state}")), VILLAGE.path);
        }
    }
    for row in crate::idea_forge::corpus_jsonl()?.lines() {
        let r: CorpusRecord = serde_json::from_str(row).map_err(|e| e.to_string())?;
        if r.split.as_deref() == Some("test") {
            held.insert(key(&r.prompt), TITLES.path);
        }
    }
    Ok(held)
}

pub fn records(rows: &[CorpusRecord]) -> Result<(), String> {
    check()?;
    static HELD: LazyLock<Result<HashMap<String, &'static str>, String>> = LazyLock::new(prompts);
    let held = HELD.as_ref().map_err(Clone::clone)?;
    for (i, row) in rows.iter().enumerate() {
        if row.split.as_deref() == Some("test") {
            continue;
        }
        let joined = format!("{}{}", row.prompt, row.completion);
        if let Some(source) = held
            .get(&key(&row.prompt))
            .or_else(|| held.get(&key(&joined)))
        {
            return Err(format!(
                "record {} uses a protected test prompt from {source}",
                i + 1
            ));
        }
        reject_span(&joined)?;
        if !row.prompt.ends_with(char::is_whitespace)
            && !row.completion.starts_with(char::is_whitespace)
        {
            reject_span(&format!("{} {}", row.prompt, row.completion))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registry_matches_sources_and_plaintext_leaks_fail() {
        check().unwrap();
        for (_, fixture) in EMBEDDED {
            assert!(reject_text(fixture).is_err());
            assert!(reject_text(&fixture.lines().rev().collect::<Vec<_>>().join("\r\n")).is_err());
        }
        assert!(
            reject_text(
                &SHORT
                    .lines()
                    .next()
                    .unwrap()
                    .to_uppercase()
                    .replace("CAT", "DOG")
            )
            .is_err()
        );
        reject_text("One sunny morning, a little cat walked out of the village.").unwrap();
        assert!(verify(SMOKE, b"modified").is_err());
    }
    #[test]
    fn protected_rows_may_be_scored_but_never_fit_or_tuned() {
        let mut pilot = crate::foundry::parse_corpus_jsonl(PILOT).unwrap();
        records(&pilot).unwrap();
        pilot.reverse();
        for split in [None, Some("train"), Some("dev")] {
            pilot[0].family = "renamed".into();
            pilot[0].split = split.map(String::from);
            assert!(records(&pilot).is_err());
        }
    }
}
