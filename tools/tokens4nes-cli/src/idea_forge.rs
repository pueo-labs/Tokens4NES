//! Idea Forge: the host reference for the on-console game-idea cartridge
//! (issue #82). Retrieval of authored design blocks, deterministic critics,
//! field-by-field revision and a title drafted by a custom student model under
//! a lexicon constraint. Every decision here is mirrored by the 6502 code in
//! examples/idea_forge, and the cartridge checks compare both byte for byte.
pub mod cart;
pub mod content;
pub mod evidence;
pub mod phase2;
pub mod tables;

use crate::convert::crc16_ccitt;
use crate::ref_model::{IntTransformer, Tokenizer, crc16_update_token};
use content::*;
use std::collections::BTreeMap;
use std::path::Path;

pub const TITLES: &str = include_str!("../../../test/idea-forge/titles.txt");
pub const COMMERCIAL: &str = include_str!("../../../test/idea-forge/commercial-titles.txt");

pub const CARDS: usize = 10;
pub const MAX_PLAN_REVISIONS: u8 = 7;
pub const MAX_TITLE_REVISIONS: u8 = 2;
pub const TITLE_MAX: usize = 13;
/// Highest KV position a title job may compute. Positions 0-11 live in
/// PRG-RAM bank 0, so the NMI can read the card table at $6F80 throughout.
pub const MAX_PASS_POS: usize = 11;
pub const NO_PIN: u8 = 0xFF;

pub const C_FIT: u8 = 1;
pub const C_BUTTONS: u8 = 2;
pub const C_AI: u8 = 4;
pub const C_CONSISTENT: u8 = 8;
pub const C_ORIGINAL: u8 = 16;
pub const C_DISTINCT: u8 = 32;
pub const C_ALL: u8 = 63;
pub const CRITIC_NAMES: [&str; 6] = ["fit", "buttons", "ai", "consistent", "original", "distinct"];

pub fn norm(s: &str) -> Vec<u8> {
    s.bytes().filter(|b| b.is_ascii_alphanumeric()).map(|b| b.to_ascii_uppercase()).collect()
}
pub fn hash(s: &str) -> u16 {
    crc16_ccitt(&norm(s), 0xFFFF)
}
pub fn commercial_entries() -> Vec<&'static str> {
    COMMERCIAL.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect()
}
pub fn commercial_hashes() -> Vec<u16> {
    let mut v: Vec<u16> = commercial_entries().iter().map(|e| hash(e)).collect();
    v.sort();
    v.dedup();
    v
}

/// John Metcalf's 16-bit xorshift (7, 9, 8), step for step as the 6502 runs it.
#[derive(Clone, Copy, Debug)]
pub struct Rng {
    pub lo: u8,
    pub hi: u8,
}
impl Rng {
    pub fn new(seed: u16) -> Self {
        let s = if seed == 0 { 0x1D2B } else { seed };
        Rng { lo: s as u8, hi: (s >> 8) as u8 }
    }
    pub fn next(&mut self) -> u8 {
        let c = self.hi & 1;
        let mut a = (c << 7) | (self.lo >> 1);
        let c2 = self.lo & 1;
        a ^= self.hi;
        self.hi = a;
        a = (c2 << 7) | (a >> 1);
        a ^= self.lo;
        self.lo = a;
        a ^= self.hi;
        self.hi = a;
        a
    }
    /// A uniform-ish choice among the set bits of `mask`: the r-th set bit with
    /// r = (byte * count) >> 8. No draw when the mask is empty.
    pub fn pick(&mut self, mask: u16) -> Option<u8> {
        let count = mask.count_ones() as u16;
        if count == 0 {
            return None;
        }
        let r = (u16::from(self.next()) * count) >> 8;
        let mut seen = 0;
        for bit in 0..16u8 {
            if mask & (1 << bit) != 0 {
                if seen == r {
                    return Some(bit);
                }
                seen += 1;
            }
        }
        unreachable!()
    }
}

/// One word list compiled into a token trie. Words are numbered in trie order
/// (children sorted by token id), so every subtree covers a contiguous id range.
/// One trie edge: token, child node (None for a leaf), first and last word id below it.
pub type Edge = (usize, Option<usize>, u8, u8);

pub struct Trie {
    pub words: Vec<String>,
    pub seqs: Vec<Vec<usize>>,
    /// nodes[n] = children (token, child node or None for a leaf, lo, hi).
    pub nodes: Vec<Vec<Edge>>,
}

impl Trie {
    pub fn build(tok: &Tokenizer, list: &[&str]) -> Result<Self, String> {
        let mut entries: Vec<(Vec<usize>, String)> = list
            .iter()
            .map(|w| {
                let mut s = tok.continuation(&format!(" {w}"));
                s.pop();
                (s, w.to_string())
            })
            .collect();
        entries.sort();
        for pair in entries.windows(2) {
            if pair[1].0.starts_with(&pair[0].0) {
                return Err(format!("title words {} and {} are not prefix-free in tok512", pair[0].1, pair[1].1));
            }
        }
        for (s, w) in &entries {
            if !(2..=3).contains(&s.len()) {
                return Err(format!("title word {w} is {} tokens; the lexicon allows 2 or 3", s.len()));
            }
        }
        let mut t = Trie { words: entries.iter().map(|e| e.1.clone()).collect(), seqs: entries.iter().map(|e| e.0.clone()).collect(), nodes: Vec::new() };
        t.node(0, 0, entries.len());
        Ok(t)
    }
    fn node(&mut self, depth: usize, lo: usize, hi: usize) -> usize {
        let id = self.nodes.len();
        self.nodes.push(Vec::new());
        let mut i = lo;
        let mut children = Vec::new();
        while i < hi {
            let t = self.seqs[i][depth];
            let mut j = i;
            while j < hi && self.seqs[j][depth] == t {
                j += 1;
            }
            let child = if j - i == 1 && self.seqs[i].len() == depth + 1 { None } else { Some(self.node(depth + 1, i, j)) };
            children.push((t, child, i as u8, (j - 1) as u8));
            i = j;
        }
        self.nodes[id] = children;
        id
    }
    pub fn id(&self, word: &str) -> u8 {
        self.words.iter().position(|w| w == word).unwrap_or_else(|| panic!("{word} not in lexicon")) as u8
    }
}

pub struct Lexicon {
    pub w1: Trie,
    pub w2: Trie,
    pub setting_prompt: Vec<Vec<usize>>,
    pub verb_prompt: Vec<Vec<usize>>,
}

impl Lexicon {
    pub fn new(tok: &Tokenizer) -> Result<Self, String> {
        let w1 = Trie::build(tok, W1)?;
        let w2 = Trie::build(tok, W2)?;
        let words = |kw: &str| {
            let mut s = tok.continuation(&format!(" {kw}"));
            s.pop();
            s
        };
        let setting_prompt: Vec<_> = SETTINGS.iter().map(|s| words(s.kw)).collect();
        let verb_prompt: Vec<_> = VERBS.iter().map(|v| words(v.kw)).collect();
        for (s, sp) in SETTINGS.iter().zip(&setting_prompt) {
            for (v, vp) in VERBS.iter().zip(&verb_prompt) {
                let mut want = vec![1];
                want.extend(sp);
                want.extend(vp);
                if tok.encode(&format!("{} {}", s.kw, v.kw), true, false) != want {
                    return Err(format!("prompt {} {} does not split at the word boundary", s.kw, v.kw));
                }
                if want.len() > 8 {
                    return Err(format!("prompt {} {} exceeds 8 tokens", s.kw, v.kw));
                }
            }
        }
        Ok(Lexicon { w1, w2, setting_prompt, verb_prompt })
    }
    pub fn title(&self, w1: u8, w2: u8) -> String {
        format!("{} {}", self.w1.words[w1 as usize], self.w2.words[w2 as usize]).to_uppercase()
    }
    pub fn prompt(&self, setting: u8, verb: u8) -> Vec<usize> {
        let mut p = vec![1];
        p.extend(&self.setting_prompt[setting as usize]);
        p.extend(&self.verb_prompt[verb as usize]);
        p
    }
}

/// The authored corpus: (setting, verb, title).
pub fn corpus() -> Result<Vec<(u8, u8, String, String)>, String> {
    let mut out = Vec::new();
    let rows: Vec<&str> = TITLES.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).collect();
    if rows.len() != SETTINGS.len() {
        return Err("titles.txt needs one row per setting".into());
    }
    for (s, row) in rows.iter().enumerate() {
        let (kw, rest) = row.split_once(':').ok_or("titles.txt row without setting")?;
        if kw.trim() != SETTINGS[s].kw {
            return Err(format!("titles.txt row {} is {kw}, expected {}", s + 1, SETTINGS[s].kw));
        }
        let titles: Vec<&str> = rest.split(',').map(str::trim).collect();
        if titles.len() != VERBS.len() {
            return Err(format!("titles.txt row {kw} has {} titles", titles.len()));
        }
        for (v, t) in titles.iter().enumerate() {
            let (a, b) = t.split_once(' ').ok_or_else(|| format!("title {t} is not two words"))?;
            if !W1.contains(&a) || !W2.contains(&b) {
                return Err(format!("title {t} uses a word outside the title lexicon"));
            }
            out.push((s as u8, v as u8, a.to_string(), b.to_string()));
        }
    }
    Ok(out)
}

/// Deterministic split by family: one family per (setting, verb) pair.
pub fn split_of(setting: u8, verb: u8) -> &'static str {
    match (u16::from(setting) * 7 + u16::from(verb) * 3) % 10 {
        0 => "dev",
        5 => "test",
        _ => "train",
    }
}

pub fn corpus_jsonl() -> Result<String, String> {
    let mut out = String::new();
    for (s, v, a, b) in corpus()? {
        let rec = serde_json::json!({
            "family": format!("{}-{}", SETTINGS[s as usize].kw, VERBS[v as usize].kw),
            "prompt": format!("{} {}", SETTINGS[s as usize].kw, VERBS[v as usize].kw),
            "completion": format!(" {a} {b}"),
            "split": split_of(s, v),
        });
        out.push_str(&rec.to_string());
        out.push('\n');
    }
    Ok(out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Card {
    pub genre: u8,
    pub verb: u8,
    pub setting: u8,
    pub hero: u8,
    pub adj: u8,
    pub twist: u8,
    pub ai: u8,
    pub board: u8,
    pub w1: u8,
    pub w2: u8,
    /// bit 0 model title, bit 1 planning fallback, bit 2 model draft tried
    pub flags: u8,
    /// low nibble planning revisions, high nibble title revisions
    pub revs: u8,
    pub critics: u8,
}
pub const F_MODEL: u8 = 1;
pub const F_FALLBACK: u8 = 2;
pub const F_TRIED: u8 = 4;

impl Card {
    /// The 12-byte record the cartridge keeps at $6F80 + 12 * index and saves.
    /// Layout: genre, verb, setting, hero, adj, twist, ai, critics, w1, w2,
    /// flags, revisions. The board is always the AI's preferred board.
    pub fn bytes(&self) -> [u8; 12] {
        [self.genre, self.verb, self.setting, self.hero, self.adj, self.twist, self.ai, self.critics, self.w1, self.w2, self.flags, self.revs]
    }
    pub fn from_bytes(b: &[u8]) -> Self {
        Card { genre: b[0], verb: b[1], setting: b[2], hero: b[3], adj: b[4], twist: b[5], ai: b[6], board: AIS[b[6] as usize % AIS.len()].pref_board, w1: b[8], w2: b[9], flags: b[10] & 7, revs: b[11], critics: b[7] }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fix {
    Title,
    Verb,
    Ai,
    Twist,
}

pub struct Critics<'a> {
    pub lex: &'a Lexicon,
    pub hashes: Vec<u16>,
    pub w1_flag: Vec<bool>,
    pub w2_flag: Vec<bool>,
    pub hero_flag: Vec<bool>,
}

impl<'a> Critics<'a> {
    pub fn new(lex: &'a Lexicon) -> Self {
        let hashes = commercial_hashes();
        let has = |s: &str| hashes.binary_search(&hash(s)).is_ok();
        Critics {
            w1_flag: lex.w1.words.iter().map(|w| has(w)).collect(),
            w2_flag: lex.w2.words.iter().map(|w| has(w)).collect(),
            hero_flag: HEROES.iter().map(|h| has(h.name)).collect(),
            hashes,
            lex,
        }
    }
    pub fn title_len(&self, c: &Card) -> usize {
        self.lex.w1.words[c.w1 as usize].len() + 1 + self.lex.w2.words[c.w2 as usize].len()
    }
    pub fn original(&self, c: &Card) -> bool {
        let pair = format!("{}{}", self.lex.w1.words[c.w1 as usize], self.lex.w2.words[c.w2 as usize]);
        !(self.w1_flag[c.w1 as usize] || self.w2_flag[c.w2 as usize] || self.hero_flag[c.hero as usize] || self.hashes.binary_search(&hash(&pair)).is_ok())
    }
    /// Six critic bits, and the field to revise for the first one that fails.
    /// `others` are the cards whose pair and title this card must not repeat.
    pub fn check(&self, c: &Card, others: &[Card]) -> (u8, Option<Fix>) {
        let (g, v, a, s, t) = (&GENRES[c.genre as usize], &VERBS[c.verb as usize], &AIS[c.ai as usize], &SETTINGS[c.setting as usize], &TWISTS[c.twist as usize]);
        let mut mask = 0;
        let mut fix = None;
        let mut fail = |bit: u8, f: Option<Fix>| {
            if let Some(f) = f {
                if fix.is_none() {
                    fix = Some(f);
                }
            } else {
                mask |= bit;
            }
        };
        fail(C_FIT, (self.title_len(c) > TITLE_MAX).then_some(Fix::Title));
        let b_users = u8::from(g.b.is_some()) + u8::from(v.b.is_some()) + u8::from(a.button == BTN_B);
        fail(C_BUTTONS, if g.b.is_some() && v.b.is_some() { Some(Fix::Verb) } else if b_users > 1 { Some(Fix::Ai) } else { None });
        let ai_ok = a.boards & (1 << c.board) != 0 && a.genres & (1 << c.genre) != 0 && GAME_BANKS + a.banks <= BOARD_BANKS;
        fail(C_AI, (!ai_ok).then_some(Fix::Ai));
        let verb_ok = v.need == 0 || s.tags & v.need != 0;
        let twist_ok = (t.need == 0 || s.tags & t.need != 0) && s.tags & t.forbid == 0;
        fail(C_CONSISTENT, if !verb_ok { Some(Fix::Verb) } else if !twist_ok { Some(Fix::Twist) } else { None });
        fail(C_ORIGINAL, (!self.original(c)).then_some(Fix::Title));
        let pair_dup = others.iter().any(|o| o.genre == c.genre && o.verb == c.verb && o.ai == c.ai);
        let title_dup = others.iter().any(|o| o.w1 == c.w1 && o.w2 == c.w2);
        let same_word = self.lex.w1.words[c.w1 as usize] == self.lex.w2.words[c.w2 as usize];
        fail(C_DISTINCT, if pair_dup { Some(Fix::Verb) } else if title_dup || same_word { Some(Fix::Title) } else { None });
        (mask, fix)
    }
    /// The title part of the critics, used to accept or revise a model draft.
    pub fn title_ok(&self, c: &Card, others: &[Card]) -> bool {
        let same_word = self.lex.w1.words[c.w1 as usize] == self.lex.w2.words[c.w2 as usize];
        self.title_len(c) <= TITLE_MAX
            && self.original(c)
            && !same_word
            && !others.iter().any(|o| o.w1 == c.w1 && o.w2 == c.w2)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Pins {
    pub setting: u8,
    pub verb: u8,
    pub hero: u8,
    pub genre: u8,
}
impl Pins {
    pub fn none() -> Self {
        Pins { setting: NO_PIN, verb: NO_PIN, hero: NO_PIN, genre: NO_PIN }
    }
}

/// Typed words: the first matching keyword of each kind pins that field.
pub fn pins_for(text: &str) -> Pins {
    let mut p = Pins::none();
    for word in text.split(' ').filter(|w| w.len() >= 3) {
        let w = word.as_bytes();
        if let Some(&(_, kind, value)) = KEYWORDS.iter().find(|(k, _, _)| w.len() >= k.len() && &w[..k.len()] == k.as_bytes()) {
            let slot = match kind {
                0 => &mut p.setting,
                1 => &mut p.verb,
                2 => &mut p.hero,
                _ => &mut p.genre,
            };
            if *slot == NO_PIN {
                *slot = value;
            }
        }
    }
    p
}

/// The seed a typed prompt produces: CRC-16/CCITT-FALSE of its bytes.
pub fn text_seed(text: &str) -> u16 {
    crc16_ccitt(text.as_bytes(), 0xFFFF)
}

pub fn genre_verbs(genre: u8) -> u16 {
    VERBS.iter().enumerate().filter(|(_, v)| v.genres & (1 << genre) != 0).fold(0, |m, (i, _)| m | (1 << i))
}
pub fn genre_ais(genre: u8) -> u16 {
    AIS.iter().enumerate().filter(|(_, a)| a.genres & (1 << genre) != 0).fold(0, |m, (i, _)| m | (1 << i))
}

/// One agent step, as the cartridge shows it on the status line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Plan(usize),
    Check(usize),
    Revise(usize, u8),
    Pass(usize),
    Draft(usize),
    TitleCheck(usize),
    TitleRevise(usize, u8),
    Done,
}

pub struct Run {
    pub cards: Vec<Card>,
    pub steps: Vec<Step>,
}

/// Retrieval proposal, critics and field-by-field revision for ten cards.
pub fn plan(cr: &Critics, seed: u16, text: &str) -> Run {
    let pins = pins_for(text);
    let mut rng = Rng::new(seed);
    let (mut used_g, mut used_v, mut used_ai) = (0u16, 0u16, 0u16);
    let mut cards: Vec<Card> = Vec::new();
    let mut steps = Vec::new();
    for i in 0..CARDS {
        steps.push(Step::Plan(i));
        let mut c = Card { setting: if pins.setting != NO_PIN { pins.setting } else { rng.pick(0xFFFF).unwrap() }, ..Default::default() };
        if pins.verb != NO_PIN {
            c.verb = pins.verb;
            let vg = VERBS[c.verb as usize].genres;
            c.genre = if pins.genre != NO_PIN { pins.genre } else { rng.pick(vg & !used_g).or_else(|| rng.pick(vg)).unwrap() };
        } else {
            c.genre = if pins.genre != NO_PIN { pins.genre } else { rng.pick(0x0FFF & !used_g).or_else(|| rng.pick(0x0FFF)).unwrap() };
            let gv = genre_verbs(c.genre);
            c.verb = rng.pick(gv & !used_v).or_else(|| rng.pick(gv)).unwrap();
        }
        c.hero = if pins.hero != NO_PIN { pins.hero } else { rng.pick(0xFFFF).unwrap() };
        c.adj = rng.pick(0x00FF).unwrap();
        c.twist = rng.pick(0xFFFF).unwrap();
        let ga = genre_ais(c.genre);
        c.ai = rng.pick(ga & !used_ai).or_else(|| rng.pick(ga)).unwrap();
        c.board = AIS[c.ai as usize].pref_board;
        c.w1 = cr.lex.w1.id(SETTINGS[c.setting as usize].tw);
        c.w2 = cr.lex.w2.id(VERBS[c.verb as usize].tw);
        let (mut tried_v, mut tried_g, mut tried_ai, mut tried_t, mut tvar) = (0u16, 0u16, 0u16, 0u16, 0u8);
        let mut revs = 0u8;
        loop {
            steps.push(Step::Check(i));
            let (_, fix) = cr.check(&c, &cards);
            let Some(fix) = fix else { break };
            if revs == MAX_PLAN_REVISIONS {
                // Authored fallback for every field that can still fail.
                let g = &GENRES[c.genre as usize];
                c.verb = g.safe_verb;
                c.w2 = cr.lex.w2.id(VERBS[c.verb as usize].tw);
                c.ai = g.safe_ai;
                c.board = AIS[c.ai as usize].pref_board;
                c.twist = 0;
                c.flags |= F_FALLBACK;
                break;
            }
            revs += 1;
            steps.push(Step::Revise(i, revs));
            match fix {
                Fix::Verb => {
                    tried_v |= 1 << c.verb;
                    if pins.verb != NO_PIN {
                        tried_g |= 1 << c.genre;
                        if let Some(g) = rng.pick(VERBS[c.verb as usize].genres & !tried_g) {
                            c.genre = g;
                            continue;
                        }
                    }
                    // Unpinned, or every genre tried for the pinned verb: this card
                    // takes another verb of its genre.
                    if let Some(v) = rng.pick(genre_verbs(c.genre) & !tried_v) {
                        c.verb = v;
                        c.w2 = cr.lex.w2.id(VERBS[v as usize].tw);
                    }
                }
                Fix::Ai => {
                    tried_ai |= 1 << c.ai;
                    if let Some(a) = rng.pick(genre_ais(c.genre) & !tried_ai) {
                        c.ai = a;
                        c.board = AIS[a as usize].pref_board;
                    }
                }
                Fix::Twist => {
                    tried_t |= 1 << c.twist;
                    if let Some(t) = rng.pick(!tried_t) {
                        c.twist = t;
                    }
                }
                Fix::Title => {
                    tvar += 1;
                    c.w1 = if tvar == 1 { cr.lex.w1.id(HEROES[c.hero as usize].tw) } else { ((c.w1 as usize + 7) % cr.lex.w1.words.len()) as u8 };
                }
            }
        }
        c.revs = revs;
        c.critics = cr.check(&c, &cards).0;
        if c.critics == C_ALL {
            steps.push(Step::Pass(i));
        }
        used_g |= 1 << c.genre;
        used_v |= 1 << c.verb;
        used_ai |= 1 << c.ai;
        if used_g == 0x0FFF {
            used_g = 0;
        }
        if used_v == 0xFFFF {
            used_v = 0;
        }
        if used_ai == 0x3F {
            used_ai = 0;
        }
        cards.push(c);
    }
    Run { cards, steps }
}

/// One title job as the cartridge runs it.
#[derive(Clone, Debug, Default)]
pub struct Job {
    pub tokens: Vec<(usize, u16, u16)>,
    pub passes: usize,
    pub w1: Option<u8>,
    pub w2: Option<u8>,
}

pub trait Logits {
    fn logits(&mut self, seq: &[usize]) -> Vec<i16>;
}

/// The integer reference: recomputes the whole sequence, which equals the
/// cartridge's reuse of earlier KV positions because attention is causal.
pub struct IntLogits(pub IntTransformer, Vec<usize>, Vec<i16>);
impl IntLogits {
    pub fn new(m: IntTransformer) -> Self {
        IntLogits(m, Vec::new(), Vec::new())
    }
}
impl Logits for IntLogits {
    fn logits(&mut self, seq: &[usize]) -> Vec<i16> {
        if !(seq.starts_with(&self.1) && !self.1.is_empty() && seq.len() > self.1.len()) {
            self.0.reset_cache();
            self.1.clear();
        }
        for (pos, &tok) in seq.iter().enumerate().skip(self.1.len()) {
            self.2 = self.0.forward(tok, pos, None);
        }
        self.1 = seq.to_vec();
        self.2.clone()
    }
}

fn non_banned(lo: u8, hi: u8, ban: Option<u8>) -> usize {
    (hi - lo + 1) as usize - usize::from(ban.is_some_and(|b| (lo..=hi).contains(&b)))
}

/// Constrained greedy decoding of `W1 W2` (or of W2 after a fixed W1) through
/// the two tries. Stops as soon as the second word is unique, because no later
/// decision depends on its remaining tokens.
pub fn draft(lex: &Lexicon, model: &mut dyn Logits, prompt: Vec<usize>, start: usize, fixed_w1: Option<u8>, ban: Option<u8>) -> Job {
    let mut job = Job { w1: fixed_w1, ..Default::default() };
    let mut seq = prompt;
    let (mut role, mut node) = if fixed_w1.is_some() { (2, 0) } else { (1, 0) };
    let mut crc = 0xFFFFu16;
    job.passes = seq.len() - start;
    loop {
        let pos = seq.len() - 1;
        if pos > MAX_PASS_POS {
            job.w2 = None;
            return job;
        }
        let trie = if role == 1 { &lex.w1 } else { &lex.w2 };
        let cands: Vec<_> = trie.nodes[node].iter().filter(|c| !(role == 2 && c.2 == c.3 && Some(c.2) == ban)).collect();
        let pick = if cands.len() == 1 {
            *cands[0]
        } else {
            let logits = model.logits(&seq);
            let mut best = *cands[0];
            for c in &cands[1..] {
                if logits[c.0] > logits[best.0] {
                    best = **c;
                }
            }
            best
        };
        crc = crc16_update_token(crc, pick.0 as u16);
        job.tokens.push((pos, pick.0 as u16, crc));
        seq.push(pick.0);
        let unique = role == 2 && non_banned(pick.2, pick.3, ban) == 1;
        match pick.1 {
            None if role == 1 => {
                job.w1 = Some(pick.2);
                role = 2;
                node = 0;
            }
            _ if unique || pick.1.is_none() => {
                job.w2 = Some(if Some(pick.2) == ban { pick.3 } else { pick.2 });
                return job;
            }
            Some(n) => node = n,
            None => unreachable!(),
        }
        job.passes += 1;
    }
}

pub struct Forge {
    pub run: Run,
    pub jobs: Vec<Job>,
}

/// The whole run: plan ten cards, then draft each title with the model while
/// the budget lasts (`limit` cards), keeping the template title on failure.
pub fn forge(cr: &Critics, model: Option<&mut dyn Logits>, seed: u16, text: &str, limit: usize) -> Forge {
    let mut run = plan(cr, seed, text);
    let mut jobs = Vec::new();
    if let Some(model) = model {
        let mut kv_setting: Option<u8> = None;
        for i in 0..limit.min(CARDS) {
            run.steps.push(Step::Draft(i));
            let c = run.cards[i];
            let prompt = cr.lex.prompt(c.setting, c.verb);
            let prefix = 1 + cr.lex.setting_prompt[c.setting as usize].len();
            let start = if kv_setting == Some(c.setting) { prefix } else { 0 };
            let mut job = draft(cr.lex, model, prompt.clone(), start, None, None);
            if !job.tokens.is_empty() {
                kv_setting = Some(c.setting);
            }
            let mut card = c;
            card.flags |= F_TRIED;
            let others: Vec<Card> = run.cards.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, o)| *o).collect();
            let mut trevs = 0u8;
            loop {
                run.steps.push(Step::TitleCheck(i));
                let ok = match (job.w1, job.w2) {
                    (Some(a), Some(b)) => {
                        card.w1 = a;
                        card.w2 = b;
                        cr.title_ok(&card, &others)
                    }
                    _ => false,
                };
                jobs.push(job.clone());
                if ok {
                    card.flags |= F_MODEL;
                    break;
                }
                card.w1 = c.w1;
                card.w2 = c.w2;
                let (Some(a), Some(b)) = (job.w1, job.w2) else { break };
                if trevs == MAX_TITLE_REVISIONS {
                    break;
                }
                trevs += 1;
                run.steps.push(Step::TitleRevise(i, trevs));
                // Keep the drafted first word and its KV positions; recompute
                // only its last position and ban the rejected second word.
                let mut p = prompt.clone();
                p.extend(&cr.lex.w1.seqs[a as usize]);
                let start = p.len() - 1;
                job = draft(cr.lex, model, p, start, Some(a), Some(b));
            }
            card.revs = (card.revs & 0x0F) | (trevs << 4);
            card.critics = cr.check(&card, &run.cards[..i]).0;
            run.cards[i] = card;
        }
    }
    run.steps.push(Step::Done);
    Forge { run, jobs }
}

/// Card text exactly as the cartridge's NMI draws it, 28 columns from column 2.
/// `header` is row 2; the full view and the gallery change it.
pub fn card_rows(lex: &Lexicon, c: &Card, header: &str, seed: u16, text: &str) -> BTreeMap<usize, String> {
    let (g, v, s, a, t) = (&GENRES[c.genre as usize], &VERBS[c.verb as usize], &SETTINGS[c.setting as usize], &AIS[c.ai as usize], &TWISTS[c.twist as usize]);
    let mut rows = BTreeMap::new();
    rows.insert(2, format!("{header:<28}"));
    rows.insert(3, format!("{:<28}", format!("SEED {seed:04X}  {}", if text.is_empty() { "RANDOM" } else { text })));
    let mut put = |r: usize, label: &str, value: String| {
        let line = format!("{label:<7}{value}");
        rows.insert(r, format!("{line:<28}"));
    };
    put(5, "TITLE", lex.title(c.w1, c.w2));
    put(6, "PITCH", format!("A {} {}", ADJECTIVES[c.adj as usize], HEROES[c.hero as usize].name));
    put(7, "", v.phrase.to_string());
    put(8, "", s.phrase.to_string());
    put(10, "GENRE", g.name.to_string());
    put(11, "LOOP", v.lp.to_string());
    put(12, "PADS", format!("D-PAD {}  A {}", g.pad, v.a));
    let b = g.b.or(v.b).or(if a.button == BTN_B { Some(a.action) } else { None }).unwrap_or("--");
    let sel = if a.button == BTN_SELECT { a.action } else { "--" };
    put(13, "", format!("B {b}  SELECT {sel}"));
    put(15, "AI", a.name.to_string());
    put(16, "", a.lines[0].to_string());
    put(17, "", a.lines[1].to_string());
    put(19, "TWIST", t.lines[0].to_string());
    put(20, "", t.lines[1].to_string());
    put(21, "WIN", v.win.to_string());
    put(22, "BOARD", format!("{} {}/32", BOARD_NAMES[c.board as usize], GAME_BANKS + a.banks));
    put(23, "KIT", a.kit.to_string());
    let by = if c.flags & F_MODEL != 0 { "MODEL TITLE" } else if c.flags & F_FALLBACK != 0 { "FALLBACK" } else { "TEMPLATE TITLE" };
    put(24, "CHECK", format!("{}/6 {by}", c.critics.count_ones()));
    rows
}

pub fn header_card(index: usize, fav: bool) -> String {
    format!("IDEA FORGE    CARD {:02}/10 {}", index + 1, if fav { '*' } else { ' ' })
}

pub fn load_lexicon() -> Result<Lexicon, String> {
    Lexicon::new(&Tokenizer::load(Path::new("models/tok512.bin"))?)
}

pub fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("tokens") => {
            let tok = Tokenizer::load(Path::new("models/tok512.bin"))?;
            for text in &args[1..] {
                let ids = tok.continuation(text);
                println!("{text:?} -> {} {:?}", ids.len() - 1, ids);
            }
            Ok(())
        }
        Some("corpus") if args.len() == 2 => {
            use std::io::Write;
            let records=corpus_jsonl()?;
            std::fs::File::create_new(&args[1]).and_then(|mut f| f.write_all(records.as_bytes())).map_err(|e| e.to_string())?;
            println!("wrote {} records to {}", corpus()?.len(), args[1]);
            Ok(())
        }
        Some("train") if args.len() <= 2 => evidence::train(&args.get(1).map(std::path::PathBuf::from).unwrap_or_else(evidence::default_run)).map(|_| ()),
        Some("plan") => {
            let lex = load_lexicon()?;
            let cr = Critics::new(&lex);
            let seed = u16::from_str_radix(args.get(1).map(String::as_str).unwrap_or("1"), 16).map_err(|e| e.to_string())?;
            let text = args.get(2).cloned().unwrap_or_default();
            let seed = if text.is_empty() { seed } else { text_seed(&text) };
            let f = forge(&cr, None, seed, &text, 0);
            for (i, c) in f.run.cards.iter().enumerate() {
                for row in card_rows(&lex, c, &header_card(i, false), seed, &text).values() {
                    println!("{row}");
                }
                println!();
            }
            Ok(())
        }
        Some("evidence") => evidence::report(&args[1..]),
        Some("check") => cart::check(&args[1..]),
        Some("phase2") => {
            let root = std::env::current_dir().map_err(|e| e.to_string())?;
            phase2::verify_phase2(
                &root,
                &root.join("models/stories260K.bin"),
                &root.join("models/tok512.bin"),
            )
        }
        Some("screen") => cart::screen(&args[1..]),
        _ => Err("idea-forge corpus <out.jsonl> | train [dir] | plan <hex seed> [typed words] | evidence [receipt] | check [captures dir] | phase2 | tokens <text>...".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rng_matches_metcalf_sequence() {
        let mut r = Rng::new(1);
        let mut seen = std::collections::HashSet::new();
        let mut state = (r.lo, r.hi);
        for _ in 0..65535 {
            assert!(seen.insert(state));
            r.next();
            state = (r.lo, r.hi);
        }
        assert_eq!(state, (1, 0), "period 65535");
    }

    #[test]
    fn fallback_fields_always_pass() {
        for (gi, gn) in GENRES.iter().enumerate() {
            let a = &AIS[gn.safe_ai as usize];
            let v = &VERBS[gn.safe_verb as usize];
            assert!(v.genres & (1 << gi) != 0, "{} safe verb", gn.name);
            assert!(a.genres & (1 << gi) != 0 && a.boards & (1 << a.pref_board) != 0, "{} safe ai", gn.name);
            assert_eq!(v.need, 0);
            let b = u8::from(gn.b.is_some()) + u8::from(v.b.is_some()) + u8::from(a.button == BTN_B);
            assert!(b <= 1, "{} buttons", gn.name);
            assert!(genre_ais(gi as u8) != 0 && genre_verbs(gi as u8) != 0);
        }
        assert_eq!(TWISTS[0].need | TWISTS[0].forbid, 0);
    }

    #[test]
    fn every_row_fits_28_columns() {
        let all = GENRES.iter().flat_map(|g| [g.name, g.pad]).chain(VERBS.iter().flat_map(|v| [v.phrase, v.lp, v.win, v.a]))
            .chain(SETTINGS.iter().map(|s| s.phrase)).chain(TWISTS.iter().flat_map(|t| t.lines)).chain(AIS.iter().flat_map(|a| [a.lines[0], a.lines[1], a.kit]));
        for s in all {
            assert!(s.len() <= 21, "{s} is longer than 21 columns");
        }
        for g in &GENRES {
            for v in &VERBS {
                assert!(format!("D-PAD {}  A {}", g.pad, v.a).len() <= 21);
            }
        }
    }

    #[test]
    fn corpus_avoids_commercial_titles() {
        let hashes = commercial_hashes();
        for (_, _, a, b) in corpus().unwrap() {
            let t = format!("{a}{b}");
            assert!(hashes.binary_search(&hash(&t)).is_err(), "{a} {b}");
            for e in commercial_entries() {
                assert_ne!(norm(e), norm(&t));
            }
        }
        for h in &HEROES {
            assert!(hashes.binary_search(&hash(h.name)).is_err());
        }
    }

    #[test]
    fn splits_cover_dev_and_test() {
        let c = corpus().unwrap();
        let n = |s| c.iter().filter(|(a, b, _, _)| split_of(*a, *b) == s).count();
        assert!(n("dev") >= 20 && n("test") >= 20 && n("train") >= 180, "{} {} {}", n("train"), n("dev"), n("test"));
    }

    #[test]
    fn pins_follow_keywords() {
        let p = pins_for("RAINY LIGHTHOUSE");
        assert_eq!((p.setting, p.verb, p.hero), (0, NO_PIN, NO_PIN));
        let p = pins_for("A CAT WHO DELIVERS MAIL");
        assert_eq!((p.verb, p.hero), (0, 0));
    }
}
