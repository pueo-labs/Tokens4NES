//! Learn a text-to-pixel decoder directly in the quantized NES output space.
use crate::nes2::sha256_hex;
use std::{fs, path::Path};

pub const INDEX: &str = include_str!("../../../../test/imagine/sources.txt");
const N: usize = 129;
const OUTPUT: usize = 1028;
pub const BYTES: usize = 8 * 16384 + 1024 + 4 * 129;
fn bucket(h: u8) -> usize {
    let x = usize::from(h & 127);
    if x >= 124 { x - 124 } else { x }
}
pub fn features(text: &str, seed: u8) -> Vec<usize> {
    let mut active = Vec::new();
    let mut add = |i| {
        if !active.contains(&i) {
            active.push(i);
        }
    };
    for word in text.split_ascii_whitespace() {
        let mut hash = 0u8;
        let mut prev = 0u8;
        for c in word.bytes().map(|b| b.to_ascii_uppercase()) {
            hash = hash.wrapping_mul(5).wrapping_add(c);
            if prev != 0 {
                add(bucket(prev.wrapping_mul(5) ^ c));
            }
            prev = c;
        }
        add(bucket(hash ^ 0x55));
        add(bucket(hash ^ (seed & 3).wrapping_mul(31)));
    }
    add(124 + usize::from(seed & 3));
    active
}
pub(crate) fn rows() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    rows_of(INDEX)
}
pub(crate) fn rows_of(index: &'static str) -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    index.lines().map(|l| {
        let mut p = l.split_whitespace();
        (p.next().unwrap(), p.next().unwrap(), p.next().unwrap())
    })
}
pub fn fetch(dir: &Path) -> Result<(), String> {
    fetch_index(dir, INDEX)
}
pub(crate) fn fetch_index(dir: &Path, index: &'static str) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = crate::run_directory::RunDirectory::create(dir)?;
    for (word, generation, sha) in rows_of(index) {
        let name = format!("{word}.npy");
        let path = dir.join(&name);
        if path.exists() {
            if sha256_hex(&super::bounded_file(&path, 50256)?) != sha {
                return Err(format!("existing {name} differs from pinned drawings"));
            }
            continue;
        }
        let staged = tmp.0.join(&name);
        let url = format!(
            "https://storage.googleapis.com/quickdraw_dataset/full/numpy_bitmap/{word}.npy?generation={generation}"
        );
        let status = std::process::Command::new("curl")
            .args([
                "--fail",
                "--silent",
                "--show-error",
                "--location",
                "--retry",
                "2",
                "--max-time",
                "45",
                "--range",
                "0-50255",
                "--max-filesize",
                "50256",
                "--output",
            ])
            .arg(&staged)
            .arg(url)
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() || sha256_hex(&super::bounded_file(&staged, 50256)?) != sha {
            return Err(format!("download disagrees with pinned {name}"));
        }
        match fs::hard_link(&staged, &path) {
            Ok(()) => (),
            Err(e)
                if e.kind() == std::io::ErrorKind::AlreadyExists
                    && sha256_hex(&super::bounded_file(&path, 50256)?) == sha =>
            {
                
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(())
}
pub(crate) fn drawings(dir: &Path, word: &str, sha: &str) -> Result<Vec<Vec<u8>>, String> {
    let b = super::bounded_file(&dir.join(format!("{word}.npy")), 50256)?;
    if b.len() != 50256
        || sha256_hex(&b) != sha
        || &b[..8] != b"\x93NUMPY\x01\x00"
        || u16::from_le_bytes([b[8], b[9]]) != 70
    {
        return Err(format!("invalid pinned drawing slice {word}"));
    }
    Ok(b[80..].as_chunks::<784>().0.iter().map(|v| v.to_vec()).collect())
}
fn ink(word: &str) -> usize {
    match word {
        "apple" | "candle" | "car" | "crab" | "heart" | "flower" | "mushroom" | "pig"
        | "strawberry" => 0,
        "bee" | "banana" | "bread" | "cake" | "cat" | "chair" | "crown" | "guitar" | "key"
        | "lion" | "moon" | "star" | "sun" => 1,
        "cactus" | "frog" | "leaf" | "pear" | "tent" | "tree" | "turtle" => 2,
        _ => 3,
    }
}
use crate::holdout::{TRAIN_END,TEST_START,UNSEEN};
const _: () = assert!(TRAIN_END + 8 == TEST_START && TEST_START + 8 == 64);
pub fn train(dir: &Path) -> Result<Vec<u8>, String> {
    fit(dir, 1., 1.)
}
pub(super) fn fit(dir: &Path, noun_weight: f64, base_pen: f64) -> Result<Vec<u8>, String> {
    crate::holdout::check()?;
    // Ridge regression accumulates sparse caption features against native pixel
    // intensities and four color scores. The last feature is the intercept.
    let mut gram = vec![0f64; N * N];
    let mut rhs = vec![0f64; N * OUTPUT];
    for (word, _, sha) in rows() {
        let mut samples = drawings(dir, word, sha)?;
        if UNSEEN.contains(&word) {
            continue;
        }
        samples.truncate(TRAIN_END);
        // Learn the contour of a typical drawing rather than a blurred
        // superposition. The center example is chosen on training pixels only.
        let mut mean = [0.; 784];
        for image in &samples {
            for (out, &value) in mean.iter_mut().zip(image) {
                *out += f64::from(value) / TRAIN_END as f64;
            }
        }
        let representative = samples
            .iter()
            .min_by_key(|img| {
                let mut overlap = 0.;
                let mut mass = 0.;
                for (&v, &m) in img.iter().zip(&mean) {
                    overlap += f64::from(v) * m;
                    mass += f64::from(v).powi(2) + m * m;
                }
                (1_000_000. * (1. - 2. * overlap / mass.max(1.))) as u64
            })
            .unwrap();
        for style in 0..4 {
            for (prefix, size, offx, offy, color) in [
                ("", 26, 3, 3, ink(word)),
                ("SMALL", 26, 3, 3, ink(word)),
                ("LEFT", 26, 3, 3, ink(word)),
                ("RIGHT", 26, 3, 3, ink(word)),
                ("RED", 26, 3, 3, 0),
                ("GOLD", 26, 3, 3, 1),
                ("GREEN", 26, 3, 3, 2),
                ("BLUE", 26, 3, 3, 3),
            ] {
                let mut x = features(&format!("{prefix} {word}"), style as u8);
                x.push(128);
                let importance = if prefix.is_empty() { noun_weight } else { 1. };
                let mut target = [0.; OUTPUT];
                for y in 0..size {
                    for px in 0..size {
                        let k = (y * 28 / size) * 28 + px * 28 / size;
                        let nib = [0.48, 0.58, 0.68, 0.78][style] * base_pen;
                        let shade = if style >= 2 && px > 0 && y > 0 {
                            f64::from(
                                representative[((y - 1) * 28 / size) * 28 + (px - 1) * 28 / size],
                            ) * 0.11
                        } else {
                            0.
                        };
                        target[(y + offy) * 32 + px + offx] =
                            ((mean[k] * 0.08 + f64::from(representative[k]) * 0.92) * nib + shade)
                                .min(127.);
                    }
                }
                target[1024 + color] = 96.;
                for &i in &x {
                    for &j in &x {
                        gram[i * N + j] += importance;
                    }
                    for (v, &t) in rhs[i * OUTPUT..(i + 1) * OUTPUT].iter_mut().zip(&target) {
                        *v += t * importance;
                    }
                }
            }
        }
    }
    solve(gram,rhs)
}
fn solve(mut gram: Vec<f64>, mut rhs: Vec<f64>) -> Result<Vec<u8>, String> {
    // Positive ridge gives a full-rank system even for unused text buckets.
    for i in 0..N {
        gram[i * N + i] += if i == 128 { 0.01 } else { 0.3 };
    }
    for i in 0..N {
        for j in 0..=i {
            let mut v = gram[i * N + j];
            for k in 0..j {
                v -= gram[i * N + k] * gram[j * N + k];
            }
            gram[i * N + j] = if i == j {
                v.sqrt()
            } else {
                v / gram[j * N + j]
            };
        }
    }
    for i in 0..N {
        for o in 0..OUTPUT {
            let mut v = rhs[i * OUTPUT + o];
            for j in 0..i {
                v -= gram[i * N + j] * rhs[j * OUTPUT + o];
            }
            rhs[i * OUTPUT + o] = v / gram[i * N + i];
        }
    }
    for i in (0..N).rev() {
        for o in 0..OUTPUT {
            let mut v = rhs[i * OUTPUT + o];
            for j in i + 1..N {
                v -= gram[j * N + i] * rhs[j * OUTPUT + o];
            }
            rhs[i * OUTPUT + o] = v / gram[i * N + i];
        }
    }
    let mut bytes = Vec::with_capacity(BYTES);
    let quant = |v: f64| v.round().clamp(-127., 127.) as i8 as u8;
    for i in 0..N {
        for o in 0..1024 {
            bytes.push(quant(rhs[i * OUTPUT + o]));
        }
    }
    for o in 1024..1028 {
        for i in 0..N {
            bytes.push(quant(rhs[i * OUTPUT + o]));
        }
    }
    Ok(bytes)
}
pub fn render(weights: &[u8], text: &str, seed: u8) -> ([u8; 1024], usize) {
    let (mut pixels, hue) = sketch(weights, text, seed);
    if super::layered(weights) {
        paint(&mut pixels, brush(weights, text).1);
    }
    (pixels, hue)
}

pub(crate) fn sketch(weights: &[u8], text: &str, seed: u8) -> ([u8; 1024], usize) {
    let (text, _) = brush(weights, text);
    let mut active = features(text, seed);
    active.push(128);
    let mut weak = [false; N];
    if super::layered(weights) {
        let last = text.split_ascii_whitespace().next_back().unwrap_or("");
        let head = features(last, seed);
        for &i in &active {
            weak[i] = i < 124 && !head.contains(&i);
        }
    }
    let weight = |i: usize, value: u8| i16::from(value as i8) >> if weak[i] { 2 } else { 0 };
    let mut pixels = [0; 1024];
    for (i, v) in pixels.iter_mut().enumerate() {
        let level: i16 = active
            .iter()
            .map(|&j| weight(j, weights[j * 1024 + i]))
            .sum();
        *v = u8::from(level >= 17) + u8::from(level >= 39) + u8::from(level >= 67);
    }
    let mut best = (i16::MIN, 0);
    for color in 0..4 {
        let level: i16 = active
            .iter()
            .map(|&j| weight(j, weights[129 * 1024 + color * 129 + j]))
            .sum();
        if level > best.0 {
            best = (level, color);
        }
    }
    (pixels, best.1)
}

pub struct Picture {
    pub layered: bool,
    pub pixels: [u8; 1024],
    pub first: usize,
    pub second: Option<usize>,
    direction: u8,
}
impl Picture {
    pub fn palette(&self, x: usize, y: usize, density: u8) -> u8 {
        if self.second.is_none() {
            return density;
        }
        let second = match self.direction {
            2 => x >= 16,
            3 => y >= 16,
            4 => y < 16,
            _ => false,
        };
        u8::from(second) * 2 + density / 2
    }
}
// Keep color and quantity out of the shape features. Only consume a
// modifier if it leaves a nonempty subject for the decoder.
fn subject(text: &str, counted: bool) -> (&str, Option<usize>) {
    let text = text.strip_prefix("A ").filter(|s| !s.is_empty()).unwrap_or(text);
    let (mut noun, ink) = ["RED ", "GOLD ", "GREEN ", "BLUE "]
        .into_iter().enumerate()
        .find_map(|(i, color)| text.strip_prefix(color)
            .filter(|s| !s.is_empty()).map(|s| (s, Some(i))))
        .unwrap_or((text, None));
    if counted && noun.len() >= 4 && let Some(stem) = noun.strip_suffix('S')
        && !stem.ends_with(['U', 'S'])
    {
        noun = stem;
    }
    (noun, ink)
}

fn tail_clause(text: &str) -> Option<(&str, u8)> {
    let (body, suffix) = [" WITH ", " HAS "]
        .into_iter()
        .filter_map(|sep| text.rsplit_once(sep))
        .max_by_key(|(body, _)| body.len())?;
    if body.is_empty() {
        return None;
    }
    let (part, count) = ["A ", "ONE ", "1 ", "TWO ", "2 "]
        .into_iter()
        .find_map(|prefix| {
            suffix
                .strip_prefix(prefix)
                .map(|s| (s, matches!(prefix, "TWO " | "2 ")))
        })
        .unwrap_or((suffix, false));
    let kind = match (part, count) {
        ("CAT TAIL", false) => 10,
        ("FISH TAIL", false) => 11,
        ("CAT TAILS", true) => 12,
        ("FISH TAILS", true) => 13,
        _ => return None,
    };
    Some((body, kind))
}

fn attach_tail(canvas: &mut [u8; 1024], kind: u8) {
    let Some(anchor) = (4..20).rev().find(|&x| canvas[15 * 32 + x] != 0) else {
        return;
    };
    canvas[15 * 32 + anchor + 1..=15 * 32 + 20].fill(3);
    let shape = if kind & 1 == 0 {
        [
            "....###.", "...##.##", "......##", "##....##", ".######.", "........", "........",
            "........",
        ]
    } else {
        [
            "......##", "....####", "..#####.", "######..", "..####..", "...####.", "....####",
            "......##",
        ]
    };
    let tops: &[usize] = if kind < 12 {
        &[12]
    } else {
        for y in 10..=20 {
            canvas[y * 32 + 20] = 3;
        }
        &[7, 17]
    };
    for &top in tops {
        for (dy, row) in shape.iter().enumerate() {
            for (dx, ink) in row.bytes().enumerate() {
                if ink == b'#' {
                    canvas[(top + dy) * 32 + 21 + dx] = 3;
                }
            }
        }
    }
}

pub fn picture(weights: &[u8], text: &str, seed: u8) -> Picture {
    let text = text.to_ascii_uppercase();
    let relation = [
        (" AND ", 2),
        (" BESIDE ", 2),
        (" ABOVE ", 3),
        (" UNDER ", 4),
        (" NEXT TO ", 2),
        (" OVER ", 3),
        (" BELOW ", 4),
    ]
    .into_iter()
    .filter_map(|(word, kind)| {
        text.find(word)
            .filter(|i| *i > 0 && i + word.len() < text.len())
            .map(|i| (i, word.len(), kind))
    })
    .min();
    let (first, second, kind) = if let Some((i, len, kind)) = relation {
        (&text[..i], Some(&text[i + len..]), kind)
    } else if let Some((body, kind)) = tail_clause(&text) {
        (body, None, kind)
    } else if let Some((rest, kind)) = [
        ("SMALL ", 1), ("LEFT ", 5), ("RIGHT ", 6),
        ("TWO ", 7), ("THREE ", 8), ("FOUR ", 9),
        ("2 ", 7), ("3 ", 8), ("4 ", 9),
    ]
        .into_iter()
        .find_map(|(word, kind)| {
            text.strip_prefix(word)
                .filter(|s| !s.is_empty())
                .map(|s| (s, kind))
        })
    {
        (rest, None, kind)
    } else {
        (text.as_str(), None, 0)
    };
    let (first, ink) = subject(first, (7..=9).contains(&kind));
    let (raw, hue) = render(weights, first, seed);
    let mut p = Picture {
        layered: super::layered(weights),
        pixels: [0; 1024],
        first: ink.unwrap_or(hue),
        second: None,
        direction: kind,
    };
    if kind == 0 {
        p.pixels = raw;
        return p;
    }
    let origin = match kind {
        1 => (8, 8),
        2 | 5 | 7 => (0, 8),
        3 | 8 => (8, 0),
        4 => (8, 16),
        9 => (0, 0),
        10..=13 => (4, 8),
        _ => (16, 8),
    };
    let shrink = |out: &mut [u8; 1024], src: &[u8; 1024], (x0, y0): (usize, usize)| {
        for y in 0..16 {
            for x in 0..16 {
                let i = 2 * y * 32 + 2 * x;
                out[(y + y0) * 32 + x + x0] =
                    (src[i] + src[i + 1] + src[i + 32] + src[i + 33] + if super::layered(weights) {3} else {2}) / 4;
            }
        }
    };
    shrink(&mut p.pixels, &raw, origin);
    if kind >= 10 {
        attach_tail(&mut p.pixels, kind);
        return p;
    }
    if kind == 7 || kind == 9 {
        shrink(&mut p.pixels, &raw, (16, origin.1));
    }
    if kind >= 8 {
        shrink(&mut p.pixels, &raw, (0, 16));
        shrink(&mut p.pixels, &raw, (16, 16));
    }
    if let Some(rest) = second {
        let (rest, ink) = subject(rest, false);
        let (raw, hue) = render(weights, rest, seed);
        p.second = Some(ink.unwrap_or(hue));
        shrink(
            &mut p.pixels,
            &raw,
            match kind {
                2 => (16, 8),
                3 => (8, 16),
                _ => (8, 0),
            },
        );
    }
    p
}

pub(crate) fn silhouette(image: &[u8]) -> [bool; 1024] {
    std::array::from_fn(|i| {
        let (x, y) = (i % 32, i / 32);
        (3..29).contains(&x)
            && (3..29).contains(&y)
            && image[((y - 3) * 28 / 26) * 28 + (x - 3) * 28 / 26] >= 40
    })
}
pub(crate) fn iou(a: &[bool; 1024], b: &[bool; 1024]) -> f64 {
    let (mut overlap, mut union) = (0, 0);
    for (&x, &y) in a.iter().zip(b) {
        overlap += usize::from(x && y);
        union += usize::from(x || y);
    }
    overlap as f64 / union.max(1) as f64
}

/// Score aligned silhouettes against drawings never used to fit the decoder.
/// Each baseline sees training classes and their first 48 drawings only.
pub fn grade(dir: &Path, weights: &[u8]) -> Result<serde_json::Value, String> {
    use serde_json::json;
    crate::holdout::check()?;
    let mut held_bytes = Vec::new();
    let mut library = Vec::new();
    let mut mass = [0usize; 1024];
    let mut total = 0;
    let mut panel = Vec::new();
    for (word, _, sha) in rows() {
        let samples = drawings(dir, word, sha)?;
        held_bytes.extend(samples[TEST_START..].iter().flatten().copied());
        panel.push((
            word,
            samples[TEST_START..64]
                .iter()
                .map(|s| silhouette(s))
                .collect::<Vec<_>>(),
        ));
        if UNSEEN.contains(&word) {
            continue;
        }
        let shapes = samples[..TRAIN_END]
            .iter()
            .map(|s| silhouette(s))
            .collect::<Vec<_>>();
        for s in &shapes {
            for (m, &ink) in mass.iter_mut().zip(s) {
                *m += usize::from(ink);
            }
        }
        total += shapes.len();
        let reference = shapes
            .iter()
            .max_by_key(|s| {
                shapes
                    .iter()
                    .map(|t| (100000. * iou(s, t)) as u64)
                    .sum::<u64>()
            })
            .unwrap();
        library.push((features(word, 0), *reference));
    }
    if sha256_hex(&held_bytes) != crate::holdout::PANEL { return Err("Quick Draw test panel mismatch".into()); }
    let mut clusters = [Vec::new(), Vec::new()];
    let fixed = mass.map(|v| 4 * v >= total);
    let mut sums = [[0.; 3]; 2];
    let mut counts = [0; 2];
    for (word, tests) in panel {
        let key = features(word, 0);
        let retrieved = library
            .iter()
            .max_by_key(|(candidate, _)| {
                let both = key.iter().filter(|i| candidate.contains(i)).count();
                100000 * both / (key.len() + candidate.len() - both)
            })
            .unwrap();
        let output = picture(weights, word, 0).pixels.map(|p| p > 0);
        let group = usize::from(UNSEEN.contains(&word));
        let initial = sums[group];
        for test in tests {
            for (sum, base) in sums[group].iter_mut().zip([&output, &fixed, &retrieved.1]) {
                *sum += iou(base, &test);
            }
            counts[group] += 1;
        }
        clusters[group].push(std::array::from_fn::<_,3,_>(|i| (sums[group][i]-initial[i])/8.));
    }
    let score = |g: usize| {
        let [model, fixed, retrieved] = sums[g].map(|s| s / counts[g] as f64);
        let ci = |i:usize,j:Option<usize>| crate::stats::interval(clusters[g].iter().map(|s| (s[i] - j.map_or(0., |k| s[k]),1.)));
        json!({"drawings":counts[g],"subjects":clusters[g].len(),"decoder":model,"fixed":fixed,"retrieved":retrieved,
            "subject_ci95":{"decoder":ci(0,None),"fixed":ci(1,None),"retrieved":ci(2,None),"decoder_minus_fixed":ci(0,Some(1)),"decoder_minus_retrieved":ci(0,Some(2))}})
    };
    Ok(
        json!({"source":crate::holdout::DRAWINGS,"plan_commit":crate::holdout::PLAN,"test_sha256":crate::holdout::PANEL,"metric":"mean silhouette intersection over union","model_sha256":sha256_hex(weights),
        "training_drawings":if super::layered(weights){55}else{total},"seen_subjects":score(0),"unseen_subjects":score(1)}),
    )
}

// A single training example can teach a noun and more than one useful
// description. These words and the source bitmaps stop at the trainer.
pub fn illustrate(dir: &Path) -> Result<Vec<u8>, String> {
    crate::holdout::check()?;
    let mut gram = vec![0.; N * N];
    let mut rhs = vec![0.; N * OUTPUT];
    let mut labels = include_str!("../../../../test/imagine/sketches.txt").lines();
    for (noun, _, digest) in rows().filter(|(w, _, _)| !UNSEEN.contains(w)) {
        let fields: Vec<_> = labels.next().unwrap_or("").split_whitespace().collect();
        if !(4..=5).contains(&fields.len()) || fields[0] != noun {
            return Err(format!("missing sketch for {noun}"));
        }
        let row = fields[1].parse::<usize>().map_err(|e| e.to_string())?;
        if row >= TRAIN_END {
            return Err("sketch outside training split".into());
        }
        let samples = drawings(dir, noun, digest)?;
        let sample = &samples[row];
        let mirror = fields
            .get(4)
            .map(|v| v.parse::<usize>())
            .transpose()
            .map_err(|e| e.to_string())?;
        if mirror.is_some_and(|v| !(14..=28).contains(&v)) {
            return Err("invalid mirror axis".into());
        }
        let phrase = format!("{} {}", fields[2], fields[3]);
        for seed in 0..4 {
            let mut target = [0.; OUTPUT];
            for (i, &original) in sample.iter().enumerate() {
                let v = mirror.map_or(original, |k| {
                    sample[i / 28 * 28 + k - 14 + (i % 28).min(27 - i % 28)]
                });
                let at = (2 + i / 28) * 32 + 2 + i % 28;
                let level = (f64::from(v) * [0.62, 0.41, 0.75, 0.91][seed]).min(100.);
                target[at] = level;
            }
            target[1024 + ink(noun)] = 96.;
            for (text, importance) in [
                (noun, 40.),
                (phrase.as_str(), 1.),
                (fields[2], 0.15),
                (fields[3], 0.15),
            ] {
                let mut x = features(text, seed as u8);
                x.push(128);
                let head = features(
                    text.split_ascii_whitespace().next_back().unwrap_or(""),
                    seed as u8,
                );
                let strength = |i| {
                    if i < 124 && !head.contains(&i) {
                        0.25
                    } else {
                        1.0
                    }
                };
                for &i in &x {
                    for &j in &x {
                        gram[i * N + j] += importance * strength(i) * strength(j);
                    }
                    for (v, &t) in rhs[i * OUTPUT..(i + 1) * OUTPUT].iter_mut().zip(&target) {
                        *v += t * importance * strength(i);
                    }
                }
            }
        }
    }
    if labels.next().is_some() {
        return Err("surplus sketch labels".into());
    }
    let mut bytes = solve(gram, rhs)?;
    bytes.extend_from_slice(super::LAYERS);
    Ok(bytes)
}
fn brush<'a>(weights: &[u8], text: &'a str) -> (&'a str, usize) {
    if super::layered(weights) {
        for (i, label) in [
            "HOLLOW ", "SOLID ", "STRIPED ", "SPOTTED ", "WIDE ", "TALL ",
        ]
        .iter()
        .enumerate()
        {
            if let Some(s) = text.strip_prefix(label).filter(|s| !s.is_empty()) {
                return (s, i + 1);
            }
        }
    }
    (text, 0)
}
fn paint(pixels: &mut [u8; 1024], style: usize) {
    let sketch = *pixels;
    for (i, v) in pixels.iter_mut().enumerate() {
        if *v >= 2 {
            continue;
        }
        let x = i % 32;
        let y = i / 32;
        let hit = |j: usize| sketch[j] >= 2;
        let inside = (0..x).any(|k| hit(32 * y + k))
            && (x + 1..32).any(|k| hit(32 * y + k))
            && (0..y).any(|k| hit(32 * k + x))
            && (y + 1..32).any(|k| hit(32 * k + x));
        *v = if !inside {
            0
        } else {
            match style {
                1 => 0,
                2 => 2,
                3 if x & 2 != 0 => 2,
                4 if x % 4 == 2 && y % 4 == 2 => 2,
                _ => 1,
            }
        };
    }
    if matches!(style, 5 | 6) {
        let layer = *pixels;
        pixels.fill(0);
        for y in 0..32 {
            for x in 0..16 {
                let (dst, src, delta) = if style == 5 {
                    ((x + 8) * 32 + y, 64 * x + y, 32)
                } else {
                    (y * 32 + x + 8, y * 32 + 2 * x, 1)
                };
                pixels[dst] = (layer[src] + layer[src + delta]).div_ceil(2);
            }
        }
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn tails_need_a_complete_suffix_and_an_anchor() {
        for prompt in [
            "CAT WITH FISH TAIL LIGHT",
            "CAT WITH BIRD TAIL",
            " WITH CAT TAIL",
            "CAT WITH TWO CAT TAIL",
            "FISH HAS A CAT TAILS",
            "CAT HAS TAIL",
        ] {
            assert_eq!(tail_clause(prompt), None);
        }
        let mut blank = [0; 1024];
        attach_tail(&mut blank, 13);
        assert_eq!(blank, [0; 1024]);
        for anchor in 4..20 {
            for kind in 10..=13 {
                let mut p = [0; 1024];
                p[15 * 32 + anchor] = 1;
                attach_tail(&mut p, kind);
                assert_eq!(p[15 * 32 + anchor], 1);
                assert!(
                    p[15 * 32 + anchor + 1..=15 * 32 + 20]
                        .iter()
                        .all(|&v| v == 3)
                );
            }
        }
    }

    #[test]
    fn tail_roles_preserve_the_original_collision_as_a_control() {
        let prompts = ["CAT WITH FISH TAIL", "FISH WITH CAT TAIL"];
        for seed in 0..4 {
            let [a, b] = prompts.map(|p| {
                let mut v = features(p, seed);
                v.sort();
                v
            });
            assert_eq!(a, b);
        }
        assert_eq!(tail_clause(prompts[0]), Some(("CAT", 11)));
        assert_eq!(tail_clause(prompts[1]), Some(("FISH", 10)));
        for alias in [
            "CAT HAS A FISH TAIL",
            "CAT WITH 1 FISH TAIL",
            "CAT WITH ONE FISH TAIL",
        ] {
            assert_eq!(tail_clause(alias), tail_clause(prompts[0]));
        }
        assert_eq!(tail_clause("CAT HAS 2 FISH TAILS"), Some(("CAT", 13)));
    }

    #[test]
    fn modifiers_are_whole_words_and_leave_a_subject() {
        assert_eq!(subject("RED ", false), ("RED ", None));
        assert_eq!(subject("A BLUEBIRD", false), ("BLUEBIRD", None));
        assert_eq!(subject("A GREEN CAT", false), ("CAT", Some(2)));
        assert_eq!(subject("GOLD CATS", true), ("CAT", Some(1)));
        for noun in ["GLASS", "CACTUS", "BUS", "S"] {
            assert_eq!(subject(noun, true), (noun, None));
        }
        assert_eq!(subject("CATS", false), ("CATS", None));
    }

    #[test]
    fn changing_color_preserves_shape_for_every_style() {
        let mut weights = vec![0; BYTES];
        // Each bucket activates a different cell, so an extra feature is visible.
        for i in 0..129 {
            weights[1024 * i + i] = 70;
        }
        for seed in 0..4 {
            let plain = picture(&weights, "CAT", seed).pixels;
            for (i, ink) in ["RED", "GOLD", "GREEN", "BLUE"].into_iter().enumerate() {
                let named = picture(&weights, &format!("{ink} CAT"), seed);
                assert_eq!(named.first, i);
                assert_eq!(named.pixels, plain);
            }
        }
    }
}

#[cfg(test)]
mod brush_tests {
    use super::*;

    #[test]
    fn paint_preserves_ink_and_keeps_open_background_clear() {
        let mut sketch = [0; 1024];
        for y in 9..23 {
            for x in 6..26 {
                if y == 9 || y == 22 || x == 6 || x == 25 {
                    sketch[y * 32 + x] = 2;
                }
            }
        }
        sketch[15 * 32 + 16] = 3;
        sketch[1] = 1;
        for style in 0..=4 {
            let mut canvas = sketch;
            paint(&mut canvas, style);
            for (i, &v) in canvas.iter().enumerate() {
                let (x, y) = (i % 32, i / 32);
                if sketch[i] >= 2 {
                    assert_eq!(v, sketch[i]);
                } else if !(7..25).contains(&x) || !(10..22).contains(&y) {
                    assert_eq!(v, 0);
                } else {
                    let expected = [
                        1,
                        0,
                        2,
                        1 + u8::from(x % 4 >= 2),
                        1 + u8::from(x % 4 == 2 && y % 4 == 2),
                    ];
                    assert_eq!(v, expected[style]);
                }
            }
        }
    }

    #[test]
    fn each_axis_retains_edge_ink_without_crossing_the_canvas() {
        let mut p = [0; 1024];
        p[0] = 3;
        p[1023] = 2;
        let mut wide = p;
        paint(&mut wide, 5);
        let mut tall = p;
        paint(&mut tall, 6);
        assert_eq!((wide[8 * 32], wide[24 * 32 - 1]), (2, 1));
        assert_eq!((tall[8], tall[31 * 32 + 23]), (2, 1));
        for v in [wide, tall] {
            assert_eq!(v.iter().filter(|&&p| p > 0).count(), 2);
        }
    }

    #[test]
    fn layered_words_do_not_eat_partial_or_empty_subjects() {
        let mut w = vec![0; BYTES];
        assert_eq!(brush(&w, "WIDE FOX"), ("WIDE FOX", 0));
        w.extend_from_slice(super::super::LAYERS);
        for text in ["WIDE ", "TALLSHIP", "WIDEN SKY"] {
            assert_eq!(brush(&w, text), (text, 0));
        }
        assert_eq!(brush(&w, "WIDE NEW TERM"), ("NEW TERM", 5));
    }
}
