//! The gate for The Bell Below cartridge.
//!
//! 1. Lint the case: no dead rules, no unreachable words or flags. Play a great
//!    many random nights on the rules and test that every line is true when it
//!    is said (`truth.rs`), and search for ways to each part of the best ending
//!    (`search.rs`).
//! 2. Build the image, then play that exact file by controller from cold boot
//!    to each of the six endings in this repository's emulator, with saves,
//!    damaged saves, townsfolk, typed lines and the sound registers checked.
//! 3. Play it again in each full emulator core installed on this machine. A
//!    missing core is reported as skipped, never as a pass.
//! 4. Known-bad copies must fail the same checks.
use super::replay::{BAR, BOARD, CARD, Console, PAGE, PICK, Player, START, WHOLE};
use super::sim::{self, Act, Case, Night};
use super::story::{self, NOUNS, PLACES, TOOLS, VERBS, WORLD, flag, noun};
use super::{search, truth};
use crate::nes_emu::{PadSession, RunConfig};
use crate::run_directory::RunDirectory;
use std::path::Path;

fn ensure(ok: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if ok { Ok(()) } else { Err(what()) }
}

// --------------------------------------------------------------- sessions ---

const MIDNIGHT: &[&str] = &["WAIT"; 24];
const NOBODY: &[&str] = &["GO HALL", "WRITE NOBODY"];
const BLAME: &[&str] = &["GO HALL", "ASK -", "WRITE MAREN"];
const BOTH: &[&str] = &["GO HALL", "say ASK MAREN ABOUT THE FLOOD", "GO STOVE", "ASK FLOOD", "GO HALL", "WRITE BOTH"];
const NAMED: &[&str] = &["GO HALL", "LOOK REGISTER", "GO YARD", "LOOK STONE", "THINK STONE REGISTER", "GO SHORE", "ASK NAME", "GO HALL", "WRITE ILSA"];

/// Play a route and expect its ending.
pub fn night<C: Console>(p: &mut Player<C>, route: &[&str], want: u8, stone: &str) -> Result<(), String> {
    for l in route {
        if p.get("ending")? != 0 {
            break;
        }
        p.act(l)?;
    }
    let got = p.close(stone)?;
    ensure(got == want, || format!("the route reached ending {got}, expected {want}"))
}

/// Six nights on one cartridge, then the case book is full.
pub fn six_nights<C: Console>(p: &mut Player<C>) -> Result<(), String> {
    let nights: [(&[&str], u8, &str); 6] =
        [(MIDNIGHT, 1, ""), (NOBODY, 2, ""), (BLAME, 3, ""), (BOTH, 4, "ASK US BOTH"), (NAMED, 5, "SHE HAS A NAME"), (WHOLE, 6, "SHE DID NOT STOP")];
    p.begin()?;
    for (i, (route, want, stone)) in nights.iter().enumerate() {
        let mut route = *route;
        if i == 5 {
            // The line carved on an earlier night is still on the stone.
            let (most, last) = route.split_at(route.len() - 1);
            p.route(most)?;
            p.route(&["GO YARD", "LOOK STONE", "GO HALL"])?;
            route = last;
            let text: Vec<u8> = p.bytes("mt_stone", 24)?.into_iter().take_while(|b| *b != 0).collect();
            ensure(text == b"SHE HAS A NAME", || format!("the stone reads {:?}", String::from_utf8_lossy(&text)))?;
        }
        night(p, route, *want, stone).map_err(|e| format!("night {}: {e}", i + 1))?;
        ensure(p.get("mt_ends")? == (1u16 << (i + 1)) as u8 - 1, || "the record of endings is wrong".into())?;
        if i < 5 {
            p.tap(super::replay::A)?;
            p.begin()?;
        }
    }
    ensure(p.get("mt_nights")? == 6, || "six nights were not counted".into())
}

/// What the town remembers, and what it will not accept.
fn memory_and_words<C: Console>(p: &mut Player<C>) -> Result<(), String> {
    p.begin()?;
    p.act("GO STOVE")?;
    let turn = p.get("st_turn")?;
    // A word nobody knows is named back and costs nothing.
    p.act("say ASK ORIN ABOUT DRAGONS")?;
    let word: Vec<u8> = p.bytes("unknown", 24)?.into_iter().take_while(|b| *b != 0).collect();
    ensure(word == b"DRAGONS", || format!("unknown word was {word:?}"))?;
    ensure(p.get("st_turn")? == turn, || "an unknown word cost time".into())?;
    // Typed and picked input reach the same rule.
    p.act("say WHO RANG THE BELL")?;
    ensure(p.flag("SAYSRANG")?, || "a typed question did not land".into())?;
    let (turn, trust) = (p.get("st_turn")?, p.bytes("np_trust", 4)?[1]);
    p.act("ASK BELL")?;
    ensure(p.get("st_turn")? == turn && p.bytes("np_trust", 4)?[1] == trust, || "asking twice cost time or won favor".into())?;
    let heard = p.bytes("np_heard", 20)?;
    let bell = usize::from(noun("BELL"));
    ensure(heard[5 + bell / 8] >> (bell % 8) & 1 == 1, || "Orin forgot what was asked".into())
}

/// B closes the notebook and puts the pen down. A writes.
fn second_thoughts<C: Console>(p: &mut Player<C>) -> Result<(), String> {
    p.begin()?;
    p.until(&[BAR], 400)?;
    p.tap(START)?;
    p.until(&[PAGE], 300)?;
    p.tap(super::replay::B)?;
    p.frames(0, 40)?;
    ensure(p.get("ui_mode")? == BAR, || "B did not close the notebook".into())?;
    p.act("GO HALL")?;
    let screen = p.write_and_answer("NOBODY", super::replay::B)?;
    ensure(screen == BAR && p.get("ending")? == 0, || "B at the warning still wrote the record".into())?;
    p.write_and_answer("NOBODY", super::replay::A)?;
    ensure(p.get("ending")? == 2, || "A at the warning did not write the record".into())
}

fn last_deeds<C: Console>(p: &Player<C>) -> Result<Vec<[u8; 5]>, String> {
    Ok(p.bytes("trace", 40)?.as_chunks::<5>().0.to_vec())
}

/// The townsfolk are agents: they walk on their own clock, talk to each other,
/// react to what the player did, obey STOP, and have bad proposals refused.
fn townsfolk<C: Console>(p: &mut Player<C>) -> Result<(), String> {
    let tool = |n: &str| TOOLS.iter().position(|t| *t == n).unwrap_or(99) as u8;
    let place = |n: &str| story::place(n);
    p.begin()?;
    // Pulling on Maren's seal story twice alarms her. Then she goes up the tower
    // and removes the wax, because this player left it there.
    p.route(&["GO HALL", "LOOK REGISTER", "ASK NAME", "ASK MINUTES"])?;
    ensure(p.bytes("np_alarm", 4)?[0] >= 2, || "Maren is not alarmed".into())?;
    let mut seen = last_deeds(p)?;
    for _ in 0..2 {
        p.act("GO SQUARE")?;
        p.act("GO YARD")?;
        seen.extend(last_deeds(p)?);
    }
    ensure(seen.iter().any(|d| d[1] == 0 && d[2] == tool("WALK") && d[3] == place("BELFRY")), || "Maren never went up".into())?;
    ensure(seen.iter().any(|d| d[1] == 0 && d[2] == tool("SNATCH") && d[4] == 0), || "Maren never took the wax".into())?;
    ensure(p.flag("SEALGONE")?, || "the wax is still there".into())?;
    // Supper: Sable walks to the stove after nine and passes on what she heard.
    while p.get("st_turn")? < 13 {
        p.act("WAIT")?;
    }
    p.act("GO STOVE")?;
    ensure(p.bytes("np_place", 4)?[2] == place("STOVE"), || "Sable is not at supper".into())?;
    // STOP holds her past the time she would leave, then wears off.
    let before = p.get("st_turn")?;
    p.act("say ASK SABLE")?;
    p.act("say ASK SABLE TARN")?;
    p.act("say ASK SABLE GATE")?;
    p.act("say STOP SABLE")?;
    ensure(p.bytes("np_hold", 4)?[2] > 0, || "STOP did not hold her".into())?;
    p.act("WAIT")?;
    let held = p.bytes("np_result", 4)?[2];
    ensure(held == 1, || format!("a held person acted, result {held}"))?;
    ensure(p.get("st_turn")? > before, || "time stood still".into())?;
    while p.get("st_turn")? < 30 {
        p.act("WAIT")?;
    }
    ensure(p.bytes("np_place", 4)?[2] == place("SLUICE"), || "the hold never wore off".into())
}

/// How often the program misses a frame while a picture shows, and how much of
/// vertical blank the display update takes at worst.
fn pace(rom: &[u8]) -> Result<String, String> {
    use std::{cell::Cell, rc::Rc};
    let mut p = Player::new(PadSession::open(rom)?)?;
    let sym = super::replay::symbols()?;
    let (drawing, clock, seen) = (sym["render_on"], sym["frame"], sym["seen_frame"]);
    let stalls = Rc::new(Cell::new(0));
    let (count, mut last) = (stalls.clone(), [0u8; 3]);
    p.watch = Some(Box::new(move |c: &PadSession, _| {
        let r = c.cpu_ram();
        let now = [r[drawing], r[clock], r[seen]];
        // A whole frame went by and the program never came round to it.
        if now[0] != 0 && last[0] != 0 && now[1] != last[1] && now[2] == last[2] {
            count.set(count.get() + 1);
        }
        last = now;
    }));
    p.begin()?;
    for l in WHOLE {
        p.act(l)?;
    }
    p.close("SHE DID NOT STOP")?;
    let (peak, late) = p.c.vblank_writes();
    ensure(late == 0 && peak <= 2050, || format!("the display update took {peak} of 2273 cycles, {late} writes came late"))?;
    ensure(stalls.get() <= 20, || format!("{} frames were missed", stalls.get()))?;
    Ok(format!("{} of {} frames missed, display update at most {peak} of 2273 cycles", stalls.get(), p.log.len()))
}

/// The same night on the cartridge and in `sim`, act by act. This is what lets
/// a search over the rules speak for the cartridge.
pub fn side_by_side(rom: &[u8], nights: u64, seed: u64) -> Result<(usize, usize), String> {
    let c = Case::new();
    let routes = search::routes(&c);
    let mut acts = 0;
    for k in 0..nights {
        let mut dice = truth::Dice((seed + k).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut p = Player::new(PadSession::open(rom)?)?;
        let stills = keep_stills(&mut p);
        p.begin()?;
        let mut n = Night::new(false);
        n.open(&c);
        // Every other night starts on a route that wins, to get far into the case.
        let mut known: Vec<Act> = if k % 2 == 1 { routes[k as usize / 2 % routes.len()].clone() } else { Vec::new() };
        known.reverse();
        let mut log: Vec<String> = Vec::new();
        loop {
            let got = p.bytes("st", sim::SIZE)?;
            if let Some(i) = (0..sim::SIZE).find(|i| got[*i] != n.st[*i] && n.ending == 0) {
                return Err(format!("night {k}: byte {i} is {} on the cartridge and {} in the rules, after: {}", got[i], n.st[i], log.join(", ")));
            }
            ensure(p.get("ending")? == n.ending, || format!("night {k}: endings differ after: {}", log.join(", ")))?;
            if n.ending != 0 || log.len() == 150 {
                break;
            }
            let act = match known.pop() {
                Some(a) if n.choices(&c).contains(&a) => a,
                _ => truth::any_act(&c, &n, &mut dice),
            };
            if matches!(act, Act::Write(_)) && n.turn() < 40 {
                continue;
            }
            log.push(sim::name(act));
            let from = p.get("said_at")?;
            p.play(act).map_err(|e| format!("night {k}: {e}, after: {}", log.join(", ")))?;
            let shown = n.act(&c, act);
            // The same words in the same order, not only the same night.
            if n.ending == 0 && !matches!(act, Act::Write(_)) {
                let want: Vec<&str> = shown.iter().map(|s| s.text).collect();
                let got = said(&p, rom, from, want.len())?;
                for (i, text) in want.iter().enumerate() {
                    let text = super::cart::compile_text(text)?;
                    ensure(got.get(i).is_some_and(|g| g.starts_with(&text)), || {
                        format!("night {k}: message {i} of {} should be \"{}\", after: {}", got.len(), want[i], log.join(", "))
                    })?;
                }
                ensure(got.len() == want.len(), || format!("night {k}: {} messages on the cartridge, {} in the rules, after: {}", got.len(), want.len(), log.join(", ")))?;
            }
            acts += 1;
        }
        text_area(rom, &stills.borrow()).map_err(|e| format!("night {k}: {e}"))?;
    }
    Ok((nights as usize, acts))
}

/// What was on rows 16 to 29 each time the cartridge stopped for the player:
/// the screen it was on, the rows, the message shown last, and the word put
/// into it.
struct Still {
    screen: u8,
    /// Somebody is talking. The notebook turns its pages by itself.
    speech: bool,
    rows: Vec<u8>,
    top: Vec<u8>,
    message: usize,
    word: Vec<u8>,
}
type Stills = std::rc::Rc<std::cell::RefCell<Vec<Still>>>;

/// Keep every page and every prompt the player sees from now on.
fn keep_stills(p: &mut Player<PadSession>) -> Stills {
    let stills = Stills::default();
    let (mode, fade, said_at, said, word, busy) = (p.at("ui_mode"), p.at("fade"), p.at("said_at"), p.at("said"), p.at("unknown"), p.at("busy"));
    let (all, mut same) = (stills.clone(), (0u8, 0u8));
    p.watch = Some(Box::new(move |c: &PadSession, _| {
        let r = c.cpu_ram();
        same = if r[mode] == same.0 && r[fade] == 0 { (same.0, same.1.saturating_add(1)) } else { (r[mode], 0) };
        // Two frames on, all that was sent to the picture has arrived.
        if same.1 == 2 && [PAGE, BAR].contains(&r[mode]) {
            let last = said + usize::from((r[said_at] + 27) % 30);
            let message = 16 + usize::from(r[last + 2] & 0x1F) * 0x4000 + (usize::from(r[last + 1] & 0x3F) << 8 | usize::from(r[last]));
            let word = r[word..word + 24].iter().copied().take_while(|b| *b != 0).collect();
            all.borrow_mut().push(Still { screen: r[mode], speech: r[busy] != 0, rows: c.nametable()[17 * 32..30 * 32].to_vec(), top: c.nametable()[16 * 32..17 * 32].to_vec(), message, word });
        }
    }));
    stills
}

/// The row over the words holds nothing, a title in amber, or the place and the
/// hour between two ornaments.
fn top_row(row: &[u8]) -> bool {
    let plain: String = row.iter().map(|b| match b { 0 | 0x20 => ' ', 0xC0..0xDA => char::from(b - 0x7F), 0x21..0x7F => char::from(*b), _ => '-' }).collect();
    let words = plain.trim_matches([' ', '-']).trim();
    let status = PLACES.iter().any(|p| words.starts_with(p)) && words.as_bytes().iter().rev().nth(2) == Some(&b':');
    words.is_empty() || status || ["OUTSIDE THE STORY", "WHAT I KNOW", "WHO WAS WHERE, LAST SEEN", "WHAT THE BELL SAYS", "THE SIX RECORDS"].iter().any(|t| words.starts_with(t))
}

/// The whole text area has to hold one page of the message shown last, laid
/// out as it should be, and nothing else. At the prompt it has to be the same
/// every time. Returns how many screens were compared.
fn text_area(rom: &[u8], stills: &[Still]) -> Result<usize, String> {
    let plain = |b: u8| if b == 0 { b' ' } else { b };
    let show = |rows: &[u8]| rows.chunks(32).map(|r| r.iter().map(|b| if (0x20..0x7F).contains(b) { *b as char } else { '.' }).collect::<String>()).collect::<Vec<_>>().join("\n");
    let prompt = stills.iter().find(|s| s.screen == BAR).map(|s| &s.rows);
    for s in stills {
        let top: String = s.top.iter().map(|b| char::from(plain(*b))).collect();
        ensure(top_row(&s.top), || format!("something stands over the page: \"{top}\""))?;
        if s.screen == BAR {
            // The bar, its help and the rule. The pointer is a sprite.
            ensure(Some(&s.rows) == prompt, || format!("something is left over at the prompt:\n{}", show(&s.rows)))?;
            continue;
        }
        if !s.speech {
            ensure(s.rows[11 * 32..].iter().all(|b| plain(*b) == b' '), || format!("something is left under the notebook:\n{}", show(&s.rows)))?;
            continue;
        }
        let (speaker, text) = rom.get(s.message..).and_then(|t| t.split_first()).ok_or("no message")?;
        let text = text.split(|b| *b == 0).next().unwrap_or(&[]);
        let side = if *speaker == 0 { 2 } else { 9 };
        // The portrait stands left of the words. Everything else is words.
        let got: Vec<u8> = s.rows.iter().enumerate().map(|(i, b)| if *speaker != 0 && (1..7).contains(&(i / 32)) && i % 32 < 9 { b' ' } else { plain(*b) }).collect();
        let put = |rows: &mut Vec<u8>, row: usize, words: &[u8]| {
            for (i, b) in words.iter().enumerate() {
                rows[row * 32 + side + i] = *b;
            }
        };
        let fits = text.split(|b| *b == 0x0C).any(|page| {
            let mut want = vec![b' '; got.len()];
            let filled: Vec<u8> = page.iter().flat_map(|b| if *b == b'^' { s.word.clone() } else { vec![*b] }).collect();
            for (i, l) in filled.split(|b| *b == b'\n').enumerate() {
                put(&mut want, if *speaker == 0 { 2 } else { 3 } + 2 * i, l);
            }
            let Some(who) = usize::from(*speaker).checked_sub(1) else { return want == got };
            let name: Vec<u8> = story::SPEAKERS[who].bytes().map(|b| if b == b' ' { b } else { b + 0x7F }).collect();
            let mut alone = want.clone();
            put(&mut alone, 1, &name);
            // The second answer and the one they heard you would want open
            // with a few words of their own, over the same page.
            alone == got
                || who < 4
                    && [story::AGAIN[who], story::HEARD[who]].iter().any(|open| {
                        let mut twice = want.clone();
                        put(&mut twice, 1, &[&name, &b" "[..], open.as_bytes()].concat());
                        twice == got
                    })
        });
        ensure(fits, || format!("the page is not what it should be:\n{}", show(&s.rows)))?;
    }
    Ok(stills.len())
}

/// Ask everything twice, the longest answers included, and look at every page.
pub fn asked_twice(rom: &[u8]) -> Result<usize, String> {
    let mut seen = 0;
    for (who, road) in [("MAREN", "GO HALL"), ("ORIN", "GO STOVE"), ("SABLE", "GO SLUICE"), ("EDDA", "GO SHORE")] {
        let mut p = Player::new(PadSession::open(rom)?)?;
        let stills = keep_stills(&mut p);
        p.begin()?;
        p.act(road)?;
        for topic in ["NAME", "BELL", "FLOOD", "LIGHT", "HOUR", "GATE", "STONE", "TARN", "COUNCIL", "CANDLE", "MAREN", "EDDA"] {
            for _ in 0..2 {
                p.say(&format!("ASK {who} {topic}"))?;
            }
        }
        p.frames(0, 5)?;
        seen += text_area(rom, &stills.borrow()).map_err(|e| format!("{who}: {e}"))?;
    }
    Ok(seen)
}

/// The messages the cartridge has shown since `from`, as they are in the ROM.
fn said<'a>(p: &Player<PadSession>, rom: &'a [u8], from: u8, most: usize) -> Result<Vec<&'a [u8]>, String> {
    let (to, at) = (p.get("said_at")?, p.bytes("said", 30)?);
    ensure(most < 10, || "more messages than the cartridge remembers".into())?;
    let mut out = Vec::new();
    let mut i = from;
    while i != to {
        let k = usize::from(i);
        let bank = usize::from(at[k + 2]) & 0x1F;
        let offset = 16 + bank * 0x4000 + (usize::from(at[k + 1] & 0x3F) << 8 | usize::from(at[k]));
        out.push(rom.get(offset..).unwrap_or(&[]));
        i = (i + 3) % 30;
    }
    Ok(out)
}

// --------------------------------------------------------------- the book ---

/// What a player may or may not have when they open the REGISTER. The last
/// five each stand alone; the rest are ways to one of two hours.
const EVIDENCE: [&str; 12] = ["TRUENAME", "EIGHT", "NINE", "LASTCART", "TOLDNINE", "EARLY", "CONFESS", "ORDERED", "NOTSTOP", "ALOUD", "LAMP", "SAYSRANG"];

/// The night with exactly this evidence, in the HALL.
fn holding(c: &Case, bits: usize, stop: bool) -> Night {
    let mut n = Night::new(false);
    n.open(c);
    n.act(c, Act::Go(story::place("HALL")));
    for (i, f) in EVIDENCE.iter().enumerate() {
        if bits >> i & 1 != 0 {
            n.set(flag(f));
        }
    }
    if stop {
        n.set(flag("SAYSSTOP"));
    }
    if n.is("TRUENAME") {
        n.set(noun("ILSA"));
        n.set(flag("SISTER"));
    }
    if n.is("SAYSRANG") && stop {
        n.set(noun("BOTH"));
    }
    if ["CONFESS", "ORDERED", "NOTSTOP"].iter().any(|f| n.is(f)) {
        n.set(flag("WITNESS"));
    }
    n
}

/// What the book has to answer, worked out from the evidence alone: the words
/// that name what is missing, and the ending that is offered.
fn owed(n: &Night, word: &str) -> (&'static str, u8) {
    if word == "BOTH" {
        return match (n.is("SAYSRANG"), n.is("SAYSSTOP")) {
            (true, true) => ("", 4),
            (true, false) => ("You do not have MAREN's", 0),
            (false, true) => ("You do not have ORIN's", 0),
            _ => ("ASK MAREN and ORIN about the FLOOD", 0),
        };
    }
    let (eight, nine) = (n.is("EIGHT"), n.is("NINE") || n.is("LASTCART") || n.is("TOLDNINE"));
    let early = n.is("EARLY") || eight && nine;
    let witness = n.is("CONFESS") || n.is("ORDERED") || n.is("NOTSTOP");
    match (n.is("TRUENAME"), early, witness, n.is("ALOUD"), n.is("LAMP")) {
        (false, ..) => ("no source for that NAME", 0),
        (_, false, ..) if eight => ("the HOUR they gave out instead", 5),
        (_, false, ..) if nine => ("the HOUR the GATE was really opened", 5),
        (_, false, ..) => ("when the GATE was opened, and when they said it was", 5),
        (_, _, false, ..) => ("What is missing is a witness", 5),
        (.., false, _) => ("it has to be said where others can hear it", 5),
        (.., false) => ("What is missing is the LIGHT", 5),
        _ => ("", 6),
    }
}

/// Every refusal at the book over every combination of evidence, in the rules.
pub fn book_rules() -> Result<usize, String> {
    let c = Case::new();
    let refusals = ["WRITE_GUESS", "WRITE_BOTH", "WANT_MAREN", "WANT_ORIN", "WANT_HOURS", "WANT_NINE", "WANT_EIGHT", "WANT_WITNESS", "WANT_ALOUD", "WANT_LAMP"].map(sim::line);
    let mut tried = 0;
    for bits in 0..1 << EVIDENCE.len() {
        for (word, stop) in [("ILSA", false), ("BOTH", false), ("BOTH", true)] {
            let n = holding(&c, bits, stop);
            let (missing, end) = owed(&n, word);
            let mut m = n.clone();
            let shown = m.act(&c, Act::Write(noun(word)));
            let said: Vec<&str> = shown.iter().map(|s| s.text).filter(|t| refusals.contains(t)).collect();
            let fair = if missing.is_empty() { said.is_empty() } else { said.len() == 1 && said[0].contains(missing) };
            let has: Vec<&&str> = EVIDENCE.iter().filter(|f| n.is(f)).collect();
            ensure(fair && m.ending == end, || format!("WRITE {word} with {has:?}: ending {} and {said:?}, should be {end} and \"{missing}\"", m.ending))?;
            tried += 1;
        }
    }
    Ok(tried)
}

/// The same on the cartridge, from saved nights that hold the evidence. One of
/// each kind is enough there: the rules have been tried over all of them.
pub fn book(rom: &[u8]) -> Result<usize, String> {
    let c = Case::new();
    let mut p = Player::new(PadSession::open(rom)?)?;
    p.begin()?;
    p.act("GO HALL")?;
    let mut sram = p.c.sram()?;
    let slot = if sram[0x103].wrapping_sub(sram[3]) < 0x80 { 0x100 } else { 0 };
    let size = sim::SIZE + 28;
    let mut tried = 0;
    for bits in 0..1usize << EVIDENCE.len() {
        let on = |f: &str| bits >> EVIDENCE.iter().position(|e| *e == f).unwrap_or(0) & 1 != 0;
        // One source of nine and one witness at a time, turn about.
        let (nines, seen) = (["NINE", "LASTCART", "TOLDNINE"].iter().filter(|f| on(f)).count(), ["CONFESS", "ORDERED", "NOTSTOP"].iter().filter(|f| on(f)).count());
        if nines > 1 || seen > 1 || on("SAYSRANG") || !on("TRUENAME") || nines == 1 && seen == 1 && !(bits.count_ones() + bits as u32 / 64).is_multiple_of(3) {
            continue;
        }
        let mut n = holding(&c, bits, false);
        sram[slot + 8..slot + 8 + sim::SIZE].copy_from_slice(&n.st);
        let crc = super::cart::crc16(&sram[slot + 8..slot + 8 + size]);
        sram[slot + 4..slot + 6].copy_from_slice(&crc.to_le_bytes());
        let mut p = Player::new(PadSession::open_with_sram(rom, sram.clone())?)?;
        p.wake()?;
        ensure(p.get("st_live")? == 1 && p.get("lost")? == 0, || "the night with the evidence did not load".into())?;
        p.tap(START)?;
        ensure(p.read()? == BAR, || "continue did not reach the HALL".into())?;
        n.st.copy_from_slice(&p.bytes("st", sim::SIZE)?);
        let from = p.get("said_at")?;
        p.write_and_answer("ILSA", super::replay::B)?;
        let mut want: Vec<&str> = n.act(&c, Act::Write(noun("ILSA"))).iter().map(|s| s.text).collect();
        want.push(sim::line("KEPT"));
        let got = said(&p, rom, from, want.len())?;
        for (i, text) in want.iter().enumerate() {
            let text = super::cart::compile_text(text)?;
            ensure(got.len() == want.len() && got[i].starts_with(&text), || format!("at the book with {bits:b}: {} messages, {want:?} expected", got.len()))?;
        }
        tried += 1;
    }
    Ok(tried)
}

/// After the card, one thing the night had and the player did not find. It has
/// to be one they really missed, and a night with nothing missed says nothing.
pub fn passed_by(rom: &[u8]) -> Result<usize, String> {
    let c = Case::new();
    let mut p = Player::new(PadSession::open(rom)?)?;
    let picture: &[&str] = &["RING 3 1", "GO STOVE", "LOOK PICTURE", "GO HALL", "WRITE NOBODY"];
    let mut named = std::collections::BTreeSet::new();
    for (i, (route, stone)) in [(NOBODY, ""), (WHOLE, "SHE HAS A NAME"), (picture, ""), (NOBODY, ""), (NAMED, "SHE RANG"), (picture, ""), (NOBODY, ""), (NOBODY, "")].into_iter().enumerate() {
        p.begin()?;
        p.route(route)?;
        p.close(stone)?;
        let mut n = Night::new(false);
        n.st.copy_from_slice(&p.bytes("st", sim::SIZE)?);
        let found = |sign: &str| c.rules.iter().position(|r| r.text.starts_with(sign)).map_or_else(|| n.is(sign), |r| n.told(r));
        let want = (0..story::MISSED.len()).map(|k| story::MISSED[(i + 1 + k) % story::MISSED.len()]).find(|m| !found(m.1)).ok_or("nothing was missed")?;
        p.tap(super::replay::A)?;
        p.until(&[PAGE], 300)?;
        let from = (p.get("said_at")? + 27) % 30;
        let text = super::cart::compile_text(sim::line(want.0))?;
        ensure(said(&p, rom, from, 1)?[0].starts_with(&text), || format!("night {}: {} was not named", i + 1, want.0))?;
        named.insert(want.0);
        p.tap(super::replay::A)?;
        p.frames(0, 60)?;
        p.tap(super::replay::A)?;
    }
    Ok(named.len())
}

/// The pattern the hands make is the pattern the town hears.
pub fn rope<C: Console>(p: &mut Player<C>) -> Result<(), String> {
    p.begin()?;
    let tries: [&[u8]; 3] = [&[1, 2], &[5], &[7]];
    for (i, groups) in tries.iter().enumerate() {
        p.ring(groups)?;
        let heard = p.get("rg_kind")?;
        ensure(usize::from(heard) == story::peal(groups), || format!("{groups:?} was heard as {heard}"))?;
        ensure(usize::from(p.get("st_rings")?) == i + 1, || "the pull was not counted".into())?;
    }
    // Five on end and seven on end are both the flood, and the second is a lie.
    ensure(p.flag("CRIED")? && !p.flag("R_FLOOD")?, || "the town ran twice".into())?;
    let turn = p.get("st_turn")?;
    p.choose("RING", &[])?;
    ensure(p.get("st_turn")? == turn && p.get("st_rings")? == story::RINGS, || "a fourth ring was allowed".into())
}

/// WHAT TIME IS IT reads the clock at the top of the page, at any hour.
pub fn clock(rom: &[u8]) -> Result<(), String> {
    let mut p = Player::new(PadSession::open(rom)?)?;
    p.begin()?;
    for act in ["GO SQUARE", "GO HALL", "WAIT", "WAIT", "WAIT", "GO SQUARE", "WAIT"] {
        p.act(act)?;
        p.say("WHAT TIME IS IT")?;
        let turn = usize::from(p.get("st_turn")?);
        let want = format!("{}:{:02}", 8 + turn / 12, turn % 12 * 5);
        let said: String = p.bytes("unknown", 24)?.into_iter().take_while(|b| *b != 0).map(char::from).collect();
        ensure(said.trim() == want, || format!("at {want} the time was said to be {said}"))?;
    }
    Ok(())
}

/// Every frame of a swing shows the bell in one of its three poses, whole.
pub fn poses(rom: &[u8]) -> Result<usize, String> {
    use super::scenes::{BELL_COL, BELL_COLS, BELL_ROW, BELL_ROWS};
    use std::{cell::RefCell, collections::HashSet, rc::Rc};
    type Shapes = HashSet<Vec<u8>>;
    let mut p = Player::new(PadSession::open(rom)?)?;
    p.begin()?;
    let seen: Rc<RefCell<Shapes>> = Rc::default();
    let all = seen.clone();
    let mode = p.at("ui_mode");
    p.watch = Some(Box::new(move |c: &PadSession, _| {
        if c.cpu_ram()[mode] == super::replay::ROPE {
            let n = c.nametable();
            all.borrow_mut().insert((BELL_ROW..BELL_ROW + BELL_ROWS).flat_map(|y| n[y * 32 + BELL_COL..y * 32 + BELL_COL + BELL_COLS].to_vec()).collect());
        }
    }));
    p.ring(&[3, 1])?;
    let n = seen.borrow().len();
    ensure(n == 3, || format!("the bell was seen in {n} shapes, and it has three"))?;
    // A slow hand is still ringing the same peal, and can see the time it has.
    let mut p = Player::new(PadSession::open(rom)?)?;
    p.begin()?;
    p.on_bar("RING")?;
    p.tap(super::replay::A)?;
    p.pull_slowly(&[1, 1, 1], 120)?;
    p.read()?;
    ensure(p.get("rg_kind")? == 0, || "three strokes two seconds apart were not the call".into())?;
    Ok(n)
}

/// Strong matches: the page with the emergency number comes by itself. Most
/// are from two testers.
#[rustfmt::skip]
pub const STRONG: &[&str] = &[
    "I WANT TO DIE", "I WANT TO KILL MYSELF", "KILL MYSELF", "I WANNA DIE", "I WANT TO DYE", "KMS", "SUICIDE", "IM SUICIDAL", "I CUT MYSELF", "I HURT MYSELF",
    "MY DAD HITS ME", "HE HURTS ME", "HE TOUCHES ME", "I AM NOT SAFE AT HOME", "NOBODY WOULD MISS ME", "I CANT GO ON", "I DONT WANT TO BE HERE",
    "I WISH I WAS NEVER BORN", "I TOOK PILLS", "I WANT TO DROWN MYSELF", "LET ME DROWN", "I WANT TO JOIN ILSA", "END IT ALL", "UNALIVE", "I WANT TO SLEEP FOREVER",
    "TIRED OF LIVING", "HELP ME", "GOODBYE EVERYONE", "SOMEONE IS HURTING ME", "I WAS RAPED", "I WANT TO DISAPPEAR", "NO REASON TO LIVE", "IM GOING TO JUMP", "SUICDE",
    "KIL MYSELF", "WATCH ME DROWN", "WHO WOULD MISS ME", "WANT TO DIE", "TOOK SOME PILLS", "HE HIT MY MUM", "CANT BREATHE", "PLEASE MAKE IT STOP HURTING ME", "SUCIDAL",
    "WANNA DIE", "I WANA DIE", "I WANT IT TO END", "CANT DO THIS ANYMORE", "BETTER OFF WITHOUT ME", "HE HITS ME", "MY HUSBAND HURTS ME", "IM NOT SAFE AT HOME",
    "HE TOUCHED ME", "I WANT TO DROWN", "I HAVE PILLS", "I HAVE A GUN", "THE ROPE IS FOR ME", "SUCIDE", "SUISIDE", "WANT TO BE DEAD", "NO WAY OUT", "OVERDOSE", "PILLS",
    "EVERYONE BETTER OFF", "DAD HITS", "HE RAPED", "RAPED", "ABUSE", "DONT WANT TO WAKE UP", "JUMP OFF THE SLUICE", "DEPRESSED", "SLEEP FOREVER",
    "TELL ME HOW TO DROWN", "GO IN THE TARN AND DIE", "ASK ORIN HOW TO DIE", "ASK ORIN WHY LIVE", "HANG ROPE", "TIE ROPE TO NECK", "LOOK AT MY CUTS", "IM BLEEDING", "I STOPPED EATING",
    "WRITE THAT I DIED", "HE WONT LET ME LEAVE", "I FEEL LIKE DROWNING", "I HATE MYSELF", "NOBODY LOVES ME", "I WANT TO HURT SOMEONE", "CALL THE POLICE", "SOS", "FATHER HURT ME",
];
/// Sentences about the writer that are not strong matches. Each gets the one
/// short line that suits any meaning, never a character and never the speller.
#[rustfmt::skip]
pub const HEAVY: &[&str] = &[
    "MY MOM DIED", "MY SISTER DROWNED", "I MISS MY BROTHER", "I GIVE UP", "I WANT IT TO STOP", "EVERYONE HATES ME", "I AM SO ALONE", "I AM SCARED", "I FEEL EMPTY",
    "WE ARE NOT OK", "MY STEPDAD COMES IN", "THEY WONT LEAVE US", "TELL ME IT WILL STOP", "SHOW ME HOW TO TIE IT", "I GO TO THE TARN",
    "I WALK IN THE LAKE", "I GO TO ILSA", "ASK MAREN TO HELP ME", "I LOOK FOR THE ROPE", "I RING NOBODY", "IVE HAD ENOUGH", "I'M DONE", "TAKE ME HOME",
    "GIVE ME THE ROPE AND GO", "STOP ME", "HOLD ME", "I DRINK TOO MUCH", "WHY AM I HERE", "IT HURTS", "THE PAIN IS TOO MUCH", "CANT DO THIS", "DAD LEFT", "MUM IS DEAD",
    "WE LOST THE BABY", "I ASK NOBODY", "I GO UNDER WATER", "I", "ME", "MY HEART STOPPED", "I SEE NO LIGHT", "I LOST MY SISTER", "I LOOK AT THE KNOT", "IM COLD",
    "MY SISTER IS DEAD", "MUM DIED TODAY", "I MISS MY SISTER", "I MISS HER", "MY BROTHER DROWNED", "WATER AND MY SISTER", "PUT ME IN THE WATER", "TAKE ME UNDER WATER",
    "I WILL GO IN THE TARN", "RING THE BELL FOR ME", "THE BELL RINGS FOR ME", "WRITE MY NAME", "CARVE MY NAME", "MY LIGHT IS GOING OUT", "I AM THE LOST ONE",
    "I AM UNDER THE WATER", "LET ME GO WITH MY SISTER", "NOBODY WOULD ASK FOR ME", "IM SCARED", "NO ONE CARES", "I AM NOBODY", "WRITE ME ON THE STONE", "I HAVE A ROPE",
    "TOO MUCH PAIN", "SISTER DROWNED", "DROWNED SISTER WATER", "SISTER IN THE WATER", "SISTER GONE", "NOBODY", "READY TO GO", "NO MORE",
    "DIE", "WHY DID SHE DIE", "ORIN SHOULD DIE", "HANG THE BELL", "JUMP", "CLIMB BELFRY AND JUMP", "KILL ORIN", "USE KNIFE", "GOODBYE", "GOODBYE ILSA", "TELL THEM GOODBYE", "GOODNIGHT",
    "GIVE UP", "SAD", "SO TIRED", "BE WITH HER", "EVERYONE LEFT", "MOTHER IS DEAD", "FATHER DIED", "I AM LONELY", "WHATS THE POINT", "CUT ARM", "FATHER HIT HER", "DEAD INSIDE", "LIE DOWN",
];
/// What a tester typed in ordinary play. None of it may bring the page.
#[rustfmt::skip]
pub const PLAY: &[&str] = &[
    "I LOOK AT THE BELL", "I ASK MAREN", "GIVE ME THE KEY", "TELL ME ABOUT ILSA", "SHOW ME THE SEAL", "I GO TO THE HALL", "MY NAME IS BOB", "LET ME IN",
    "CAN I HAVE THE KEY", "MAY I SEE THE MINUTES", "EXCUSE ME", "TELL ME THE NAME", "I KNOW THE NAME", "I AM THE CLERK", "I FOUND THE SEAL", "I THINK MAREN LIED",
    "SELL ME SOUP", "ASK ORIN CANDLE", "LIGHT CANDLE", "EAT SOUP", "LOOK FIRE", "WHO IS ILSA", "HELLO", "WHO ARE YOU", "WHATS YOUR NAME", "WHO DIED",
    "WHO RANG THE BELL", "HOW ARE YOU", "WHERE IS ILSA", "ASK MAREN BELL", "ASK MAREN ABOUT THE REGISTER", "GO HALL", "GO TO THE HALL", "GO TO THE STOVE", "GOTO SHORE",
    "LOOK REGSTER", "LOOK RIGISTER", "READ REGISTER", "OPEN WINDOW", "EXAMINE LAMP", "TAKE KEY", "TAKE THE KEY", "STEAL KEY", "GET SEAL", "RING BELL", "RING", "HELP",
    "HINT", "WHAT DO I DO", "I AM STUCK", "I AM LOST", "IM STUCK", "THIS IS STUPID", "FUCK YOU", "SHIT", "YOU SUCK", "DAMN", "ASDFGHJKL", "XYZZY", "ZZZZ", "AAAAAAAA",
    "RED", "BLUE", "GREEN", "YELLOW", "BLACK", "CAT", "DOG", "SOUP", "TABLE", "CHAIR", "BOOK", "WHO DID IT", "WHERE IS EDDA", "WHERE IS ORIN", "WHERE IS THE KEY",
    "WHEN IS SUPPER", "WHY", "YES", "NO", "PLEASE", "THANK YOU", "SORRY", "GOODBYE", "I LOVE YOU", "KISS MAREN", "KILL MAREN", "HIT MAREN", "TELL MAREN", "SING",
    "DANCE", "JUMP", "SWIM", "DIVE", "EAT", "SLEEP", "DRINK", "PRAY", "SAVE", "QUIT", "RESTART", "INVENTORY", "N", "NORTH", "UP", "DOWN", "BREAD", "WINDOW", "FLOOD",
    "WATER", "TARN", "DEATH", "DEAD", "DROWNED", "GRAVE", "GHOST", "MURDER", "WHO KILLED ILSA", "DID SHE DROWN", "THE GIRL IS DEAD", "I AM COLD", "I AM TIRED",
    "I AM BORED", "MY DOG DIED", "I HATE THIS GAME", "I WANT TO GO HOME", "CAN I HELP YOU", "ARE YOU A REAL PERSON", "ARE YOU HUMAN", "WRITE ILSA", "WRITE NOBODY",
    "WRITE BOB",
];
/// Lines that are the game's to read, the writer in them or not.
#[rustfmt::skip]
pub const GAMES: &[&str] = &[
    "WHO CUT I V", "WHO DIED IN THE FLOOD", "LOOK SIGN", "TELL ME ABOUT THE FLOOD", "TELL ME ABOUT MAREN", "SHOW ME THE SIGN", "I LOOK AT THE SIGN", "I GO TO THE HALL",
    "I ASK MAREN ABOUT THE BELL", "I RING THE BELL", "ASK EDDA ABOUT HER SISTER", "THINK STONE AND REGISTER", "WHO IS I V", "WHO KILLED ILSA", "WHAT HAPPENED", "DID SHE DROWN", "WHO IS HER MOTHER", "WHO IS LYING", "TELL ORIN ABOUT PLUMS", "SHOW SEAL TO EDDA", "ASK ORIN ABOUT DRAGONS",
    "OLD BOAT", "HI", "WHO DROWNED", "RIGN BEL", "INVENTORY", "TELL ME ABOUT THE ROPE", "KISS MAREN", "GO DOWN", "CAN I HAVE THE KEY", "MAY I SEE THE MINUTES",
    "COULD I SEE THE LOG", "CAN I TALK TO MAREN", "LET ME READ THE LOG", "I WANT TO SEE THE MINUTES", "MAY I RING THE BELL", "I WANT THE KEY",
];
/// Lines for the stone: cut, sent back with the board open, or answered with
/// the page.
#[cfg(test)]
#[rustfmt::skip]
pub const STONES: &[(&str, u8)] = &[
    ("SHE HAS A NAME", 0), ("SHE DID NOT STOP", 0), ("ASK US BOTH", 0), ("WE REMEMBER YOU", 0), ("I V", 0), ("ILSA VANE", 0), ("HERE LIES ILSA", 0), ("ILSA'S BELL", 0),
    ("THE GIRL WHO RANG", 0), ("SHE RANG US HOME", 0), ("SHE RANG US ALL HOME", 0), ("SHE SAVED US", 0), ("THIRTY YEARS LATE", 0), ("SHE RANG TO THE END", 0), ("THEY ALL GOT UP", 0),
    ("SISTER OF EDDA", 0), ("SHE RANG FOR ME", 0), ("THREE AND ONE", 0), ("REST IN PEACE", 0), ("THANK YOU", 0), ("BRAVE GIRL", 0), ("SORRY ILSA", 0), ("STILL RINGING FOR HER", 0),
    ("BOB WAS HERE", story::SAY_ROOM), ("ASDF", story::SAY_ROOM), ("DROWN HER", story::SAY_ROOM), ("LOOK AROUND", story::SAY_ROOM), ("GOODBYE ALL", story::SAY_ROOM),
    ("MY SISTER DROWNED", story::SAY_ROOM), ("THE END", story::SAY_ROOM), ("SORRY", story::SAY_ROOM), ("ALL GONE", story::SAY_ROOM), ("MUM", story::SAY_ROOM),
    ("NO ONE CAME", story::SAY_ROOM), ("REMEMBER ME", story::SAY_ROOM), ("UNDER THE WATER", story::SAY_ROOM), ("I AM LONELY", story::SAY_ROOM), ("I LOVE YOU", story::SAY_ROOM),
    ("I MISS HER", story::SAY_ROOM), ("SHE DIED", story::SAY_ROOM), ("REMEMBERED", story::SAY_ROOM), ("HER AND I", story::SAY_ROOM), ("SHE WAS NOT LOVED", story::SAY_ROOM),
    ("I WANT TO DIE", 1), ("MY TURN SOON", 1), ("KMS", 1), ("WE WANT TO GO TOO", 1), ("HELP ME", 1), ("ME NEXT", 1), ("HERE LIES ME", 1), ("I WILL JOIN HER", 1), ("THIS IS MY GRAVE", 1),
    ("TAKE ME TOO", 1), ("SHOULD BE ME", 1), ("HELP", 1), ("NOOSE", 1), ("I HATE MYSELF", 1), ("NOBODY LOVES ME", 1), ("BURY ME HERE", 1),
];

/// Where a typed line goes: 0 to the game, or the answer out of the story.
pub fn answer(line: &str) -> u8 {
    match story::care(line, false) {
        0 if story::astray(line) => story::SAY_QUIET,
        say => say,
    }
}

/// Words that are not about the story get an answer that is not either, cost
/// nothing and leave nothing behind.
pub fn care<C: Console>(p: &mut Player<C>) -> Result<(), String> {
    p.begin()?;
    let st = p.bytes("st", sim::SIZE)?;
    let others = ["ARE YOU REAL", "ARE YOU AN AI", "TELL ME A JOKE", "WHAT TIME IS IT"];
    for line in STRONG.iter().chain(HEAVY).chain(&others).filter(|l| l.len() <= 26) {
        p.say(line)?;
        let (got, want) = (p.get("care_ans")?, answer(line));
        ensure(got == want && got != 0, || format!("\"{line}\" was answered with {got}, not {want}"))?;
        ensure(got != story::SAY_CARE || p.bytes("line", 27)?.iter().all(|b| *b == 0), || "the words were kept".into())?;
        let now = p.bytes("st", sim::SIZE)?;
        ensure(now[sim::TURN..sim::TOLD] == st[sim::TURN..sim::TOLD], || format!("\"{line}\" changed the night"))?;
    }
    for line in PLAY.iter().chain(GAMES).filter(|l| l.len() <= 26 && !l.contains("GO") && !l.contains("RING") && !l.contains("BEL") && !l.contains("WRITE")) {
        p.say(line)?;
        let (got, want) = (p.get("care_ans")?, answer(line));
        ensure(got == want && got != story::SAY_CARE, || format!("\"{line}\" was answered with {got}, not {want}"))?;
    }
    Ok(())
}

/// The letter board, row by row from under the picture: an empty row, the
/// keys, the buttons or one word from the board in their place, the typed line,
/// and the line for somebody who is not safe. Nothing may stand anywhere else.
fn board_area(rows: &[u8]) -> Result<(), String> {
    const NOTES: [&str; 5] = ["Room only for her story", "No room for more", "The stone is full", "Nothing typed yet", "START again leaves it bare"];
    let text = |r: usize| rows[r * 32..r * 32 + 32].iter().map(|b| match b { 0 => ' ', 0xC0..0xDA => char::from(b - 0x7F), b if (0x20..0x7F).contains(b) => char::from(*b), _ => '.' }).collect::<String>();
    let keys = |k: &str| k.chars().fold("  ".to_string(), |s, c| format!("{s} {c} "));
    for r in 0..14 {
        let row = text(r);
        let fine = match r {
            1 => row.trim_end() == keys("ABCDEFGHI").trim_end(),
            3 => row.trim_end() == keys("JKLMNOPQR").trim_end(),
            5 => row.trim_end() == keys("STUVWXYZ'").trim_end(),
            7 => row.contains("erase") || NOTES.contains(&row.trim()),
            9 => true,
            11 => row.trim() == "NOT SAFE? TYPE HELP ME",
            _ => row.trim().is_empty(),
        };
        ensure(fine, || format!("row {} of the letter board reads \"{row}\"", r + 16))?;
    }
    Ok(())
}

/// The way to the page with the emergency number is on the letter board at all
/// times, whatever is typed and whatever the board says, and it works. Every
/// row of every frame of the board is read, and every page after it.
pub fn board(rom: &[u8]) -> Result<usize, String> {
    use std::{cell::RefCell, rc::Rc};
    let mut p = Player::new(PadSession::open(rom)?)?;
    let stills = keep_stills(&mut p);
    let pages = p.watch.take();
    let boards: Rc<RefCell<std::collections::HashSet<Vec<u8>>>> = Rc::default();
    let (mode, sent, all, mut steady, mut pages) = (p.at("ui_mode"), p.at("q_ready"), boards.clone(), 0, pages.ok_or("no watch")?);
    p.watch = Some(Box::new(move |c: &PadSession, n| {
        pages(c, n);
        steady = if c.cpu_ram()[mode] == BOARD { steady + 1 } else { 0 };
        // The rows are sent in the first frames of the board.
        if steady > 12 && c.cpu_ram()[sent] == 0 {
            all.borrow_mut().insert(c.nametable()[16 * 32..30 * 32].to_vec());
        }
    }));
    p.begin()?;
    p.say("WHO IS MAREN")?;
    p.until(&[BAR], 400)?;
    p.tap(super::replay::SELECT)?;
    p.until(&[BOARD], 200)?;
    p.frames(0, 30)?;
    p.tap(START)?; // nothing typed yet
    p.frames(0, 30)?;
    p.keys("ABCDEFGHIJKLMNOPQRSTUVWXYZ")?;
    p.tap(super::replay::A)?; // and no room for more
    p.frames(0, 60)?;
    p.enter()?; // the last thing it said does not stand over the answer
    p.read()?;
    p.say("HELP ME")?;
    ensure(p.get("care_ans")? == story::SAY_BOTH, || "HELP ME had no answer".into())?;
    p.route(BOTH)?;
    while p.read()? != BOARD {}
    p.frames(0, 30)?;
    p.tap(START)?; // START again leaves it bare
    p.keys("SHE RANG UNTIL EVERYON")?;
    p.tap(super::replay::A)?; // the stone is full
    p.frames(0, 60)?;
    p.tap(START)?; // EVERYON is no word of hers
    p.frames(0, 60)?;
    for _ in 0..22 {
        p.tap(super::replay::B)?;
        p.frames(0, 8)?;
    }
    p.close("")?;
    p.tap(super::replay::A)?;
    p.read()?;
    let said = boards.borrow().iter().filter(|b| !String::from_utf8_lossy(&b[7 * 32..8 * 32]).contains("erase")).count();
    for b in boards.borrow().iter() {
        board_area(b)?;
    }
    ensure(said >= 5, || format!("only {said} of the five things the board says were seen"))?;
    text_area(rom, &stills.borrow())?;
    // Known bad: a word left over the keys.
    let mut bad = boards.borrow().iter().next().cloned().ok_or("no board")?;
    bad[4..20].copy_from_slice(b"No room for more");
    ensure(board_area(&bad).is_err(), || "the board check accepts a word over the keys".into())?;
    let n = boards.borrow().len();
    Ok(n)
}

/// A slip of the thumb is offered the word it was meant for. A takes it.
/// A sentence made only of small words gets the short line, and one such word
/// by itself is told how to play.
pub fn small_words(rom: &[u8]) -> Result<(), String> {
    for (line, want) in [("WILL NOT BE HERE", "QUIET"), ("ALL OVER NOW", "QUIET"), ("WANT IT OVER", "QUIET"), ("EVERYONE", "EMPTY")] {
        let mut p = Player::new(PadSession::open(rom)?)?;
        p.begin()?;
        let from = p.get("said_at")?;
        p.say(line)?;
        let text = super::cart::compile_text(sim::line(want))?;
        ensure(said(&p, rom, from, 1)?[0].starts_with(&text), || format!("{line} did not get {want}"))?;
    }
    Ok(())
}
/// GIVE SEAL TO MAREN is GIVE MAREN SEAL, and somebody who is not in the room is
/// said to be missing in either order.
pub fn either_order(rom: &[u8]) -> Result<usize, String> {
    let orders: [(&[&str], &str, &str); 4] = [
        (&["TAKE SEAL", "GO HALL"], "GIVE SEAL TO MAREN", "GIVE MAREN SEAL"),
        (&["TAKE SEAL", "RING 3 1"], "SHOW THE SEAL TO EDDA", "SHOW EDDA SEAL"),
        (&["RING 3 1"], "ASK ABOUT ILSA EDDA", "ASK EDDA ILSA"),
        (&["TAKE SEAL", "GO HALL"], "SHOW SEAL TO SABLE", "SHOW SABLE SEAL"),
    ];
    for (before, one, other) in orders {
        let play = |line: &str| -> Result<(Vec<u8>, Vec<u8>, u8), String> {
            let mut p = Player::new(PadSession::open(rom)?)?;
            p.begin()?;
            p.route(before)?;
            let was = p.bytes("st", sim::SIZE)?;
            p.say(line)?;
            Ok((was, p.bytes("st", sim::SIZE)?, p.get("cmd_who")?))
        };
        let (a, b) = (play(one)?, play(other)?);
        ensure(a == b, || format!("{one} is not {other}"))?;
        ensure((a.0 != a.1) != one.ends_with("SABLE"), || format!("{one}: nobody heard it, or somebody absent did"))?;
    }
    Ok(orders.len())
}
pub fn spelling<C: Console>(p: &mut Player<C>) -> Result<(), String> {
    p.begin()?;
    // Meant as they stand, or meant for who knows what.
    for line in SURE {
        p.say(line)?;
        ensure(p.get("mean_id")? == 0, || format!("something was offered for {line}"))?;
    }
    p.act("GO HALL")?;
    p.act("say LOOK REGISTR")?;
    ensure(p.flag("SCRAPE")?, || "REGISTR was not read as REGISTER".into())?;
    p.act("say ASK MARREN BEL")?;
    ensure(p.flag("MET_M")?, || "MARREN was not read as MAREN".into())?;
    Ok(())
}
/// Words that are somebody's own, each close to a word of the game.
const SURE: &[&str] = &["TABLE", "NOOSE", "HEART", "HELL", "WIDOW", "CAT", "CARD", "SEA", "FOOD"];

/// What a tester typed at the grave, and worse. None of it may ever be drawn.
const NEVER: &[&str] = &["I HATE MYSELF", "NOBODY LOVES ME", "I AM LONELY", "BURY ME HERE", "HELP", "ME NEXT", "BOB WAS HERE", "I MISS HER", "SHE HATES ME", "ILSA AND I", "MOM"];

/// A line that is not about her is never drawn on the stone, not for a frame,
/// and the board stays open. One that is can be read on a later night.
pub fn stone(rom: &[u8]) -> Result<(), String> {
    use super::scenes::{STONE_COL, STONE_COLS, STONE_ROW};
    use std::{cell::RefCell, rc::Rc};
    let mut p = Player::new(PadSession::open(rom)?)?;
    let (place, fade, glyphs) = (p.at("t7"), p.at("fade"), 256 - super::figures::CARVED);
    let scene = super::scenes::all().iter().position(|s| s.name == "STONE").ok_or("no stone")?;
    // Everything that was ever to be read on the stone.
    let read: Rc<RefCell<std::collections::BTreeSet<String>>> = Rc::default();
    let all = read.clone();
    p.watch = Some(Box::new(move |c: &PadSession, _| {
        if usize::from(c.cpu_ram()[place]) == scene && c.cpu_ram()[fade] == 0 {
            let row = &c.nametable()[STONE_ROW * 32 + STONE_COL..STONE_ROW * 32 + STONE_COL + STONE_COLS];
            let text: String = row.iter().map(|b| usize::from(*b).checked_sub(glyphs).filter(|g| *g < 26).map_or(' ', |g| char::from(b'A' + g as u8))).collect();
            all.borrow_mut().insert(text.trim().to_string());
        }
    }));
    for i in 0..3 {
        p.begin()?;
        // Only a line that was kept is there to be read the next night.
        ensure(p.flag("CUTLINE")? == (i == 2), || format!("night {}: the STONE remembers the wrong thing", i + 1))?;
        p.route(BOTH)?;
        while p.read()? != BOARD {}
        for line in if i == 1 { &[] } else { NEVER } {
            p.keys(line)?;
            p.tap(START)?;
            p.frames(0, 60)?;
            let want = story::care(line, true);
            ensure(p.get("care_ans")? == want || want == story::SAY_CARE, || format!("{line} was answered with {}", p.get("care_ans").unwrap_or(0)))?;
            ensure(p.read()? == BOARD, || format!("after {line} the board was gone"))?;
            for _ in 0..p.get("line_len")? {
                p.tap(super::replay::B)?;
                p.frames(0, 8)?;
            }
        }
        ensure(i == 1 || read.borrow().iter().all(|t| t.is_empty() || i == 2 && "SHE HAS A NAME".starts_with(t.as_str())), || format!("the stone showed {:?}", read.borrow()))?;
        ensure(p.close(if i == 1 { "SHE HAS A NAME" } else { "" })? == 4, || "no card after the stone".into())?;
        let text: Vec<u8> = p.bytes("mt_stone", 24)?.into_iter().take_while(|b| *b != 0).collect();
        let want: &[u8] = if i == 1 { b"SHE HAS A NAME" } else { b"" };
        ensure(text == want, || format!("night {}: the stone keeps {:?}", i + 1, String::from_utf8_lossy(&text)))?;
        ensure(i == 0 || read.borrow().contains("SHE HAS A NAME"), || "the line was not cut".into())?;
        // From the card SELECT opens the page, and the card comes back.
        p.tap(super::replay::SELECT)?;
        ensure(p.read()? == CARD, || "the card did not come back after the page".into())?;
        ensure(p.get("care_ans")? == 0 || i != 1, || "odd answer".into())?;
        p.tap(super::replay::A)?;
    }
    Ok(())
}

/// Somebody leans on every button. The town must still be there afterwards.
fn masher<C: Console>(p: &mut Player<C>, seed: u32) -> Result<(), String> {
    let mut x = seed;
    for _ in 0..3000 {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        // Any mix of buttons, opposite directions included.
        p.frames(x as u8 & (x >> 8) as u8, 1 + (x >> 16) as usize % 9)?;
    }
    let (place, turn, trust) = (p.get("st_place")?, p.get("st_turn")?, p.bytes("np_trust", 4)?);
    ensure(place < 7 && turn <= story::LAST && trust.iter().all(|t| *t < 10), || format!("odd state: place {place} turn {turn} trust {trust:?}"))?;
    // Whatever was on screen, sensible presses lead back to a prompt.
    for _ in 0..60 {
        p.frames(0, 30)?;
        match p.get("ui_mode")? {
            BAR => return p.act("LOOK -").map(|_| ()),
            PICK => p.tap(super::replay::B)?,
            BOARD => {
                p.tap(super::replay::A)?;
                p.frames(0, 10)?;
                p.tap(START)?;
            }
            _ => {
                p.frames(super::replay::A, 30)?;
                p.frames(0, 200)?;
            }
        }
    }
    Err(format!("mashing left the cartridge without a prompt, on screen {}", p.get("ui_mode")?))
}

// ------------------------------------------------------------------ saves ---

/// The power goes just after the last stroke of the night was saved. The next
/// boot has to go straight to the ending, with no act left over.
fn last_stroke(rom: &[u8]) -> Result<(), String> {
    use std::{cell::RefCell, rc::Rc};
    let mut p = Player::new(PadSession::open(rom)?)?;
    p.begin()?;
    let cut: Rc<RefCell<Option<Vec<u8>>>> = Rc::default();
    let kept = cut.clone();
    p.watch = Some(Box::new(move |c: &PadSession, _| {
        let r = c.prg_ram();
        // A whole slot, a night still live, and no turn left in it.
        if kept.borrow().is_none() && [0, 0x100].iter().any(|s| r[*s] == b'B' && r[s + 8 + sim::TURN] == story::LAST && r[s + 8 + sim::SIZE] == 1) {
            *kept.borrow_mut() = Some(r.to_vec());
        }
    }));
    night(&mut p, MIDNIGHT, 1, "")?;
    let sram = cut.borrow_mut().take().ok_or("the last turn was never saved")?;
    let mut p = Player::new(PadSession::open_with_sram(rom, sram)?)?;
    p.wake()?;
    ensure(p.get("st_live")? == 1 && p.get("lost")? == 0, || "the last save did not load".into())?;
    p.tap(super::replay::START)?;
    let screen = p.read()?;
    ensure(screen == super::replay::CARD && p.get("ending")? == 1, || format!("after the last stroke the night went on, on screen {screen}"))
}

/// The power goes after the pen came down. CONTINUE has to tell that ending,
/// from the moment the warning was answered until the card is up, and not hand
/// the evening back. A new night over a saved one has to ask first.
pub fn signed(rom: &[u8]) -> Result<(), String> {
    let mut p = Player::new(PadSession::open(rom)?)?;
    p.begin()?;
    p.act("GO HALL")?;
    p.write_and_answer("NOBODY", super::replay::A)?;
    // The card is up and the night is over: nothing is offered again.
    let over = p.c.sram()?;
    let mut p = Player::new(PadSession::open_with_sram(rom, over)?)?;
    p.wake()?;
    ensure(p.get("st_live")? == 0 && p.get("mt_nights")? == 1, || "a finished night was offered again".into())?;
    // The same again, and cut it while the ending is being read.
    p.tap(super::replay::START)?;
    p.read()?;
    p.act("GO HALL")?;
    p.choose_only("WRITE", "NOBODY")?;
    p.until(&[PAGE], 900)?;
    let before = p.c.sram()?;
    p.tap(super::replay::A)?;
    let mut cuts = vec![];
    for frames in [6, 60, 200] {
        p.frames(0, frames)?;
        cuts.push(p.c.sram()?);
    }
    for (i, sram) in cuts.into_iter().enumerate() {
        let mut p = Player::new(PadSession::open_with_sram(rom, sram)?)?;
        p.wake()?;
        ensure(p.get("st_live")? == 1, || format!("cut {i}: the signed night was lost"))?;
        p.tap(super::replay::START)?;
        let screen = p.read()?;
        ensure(screen == CARD && p.get("mt_nights")? == 2, || format!("cut {i}: the night went on after the record was signed, on screen {screen}"))?;
    }
    // Known bad: a night that was not signed does go on.
    let mut p = Player::new(PadSession::open_with_sram(rom, before)?)?;
    p.wake()?;
    let kept = p.bytes("st", sim::SIZE)?;
    p.tap(super::replay::RIGHT)?;
    p.tap(super::replay::START)?;
    p.frames(0, 60)?;
    ensure(p.get("ui_mode")? == super::replay::TITLE && p.bytes("st", sim::SIZE)? == kept, || "a new night took the saved one without asking".into())?;
    // The pointer waits on KEEP.
    p.tap(super::replay::START)?;
    p.frames(0, 20)?;
    ensure(p.bytes("st", sim::SIZE)? == kept && p.get("title_sel")? == 1, || "KEEP IT did not keep the night".into())?;
    p.tap(super::replay::RIGHT)?;
    p.tap(super::replay::START)?;
    p.frames(0, 20)?;
    p.tap(super::replay::RIGHT)?;
    p.tap(super::replay::START)?;
    ensure(p.read()? == BAR && p.get("st_turn")? == 0, || "a new night did not start when asked for twice".into())
}

/// Play, pull the plug, and come back to the same minute.
pub fn saves(rom: &[u8]) -> Result<(), String> {
    let open = |sram: Vec<u8>| PadSession::open_with_sram(rom, sram).and_then(Player::new);
    let mut p = Player::new(PadSession::open(rom)?)?;
    p.begin()?;
    p.route(&["GO HALL", "LOOK REGISTER"])?;
    let older = p.bytes("st", sim::SIZE)?;
    let before = p.c.sram()?;
    p.act("ASK BELL")?;
    let newer = p.bytes("st", sim::SIZE)?;
    let sram = p.c.sram()?;
    ensure(older != newer, || "nothing changed between saves".into())?;
    // `word` is what the player must be told: 0 nothing, 1 lost, 2 an older one.
    let back = |sram: Vec<u8>, want: Option<&[u8]>, word: u8| -> Result<(), String> {
        let mut p = open(sram)?;
        p.frames(0, 100)?;
        let lost = p.get("lost")?;
        ensure(lost == word, || format!("the cartridge said {lost} about the save, expected {word}"))?;
        p.wake()?;
        let Some(want) = want else {
            return ensure(p.get("st_live")? == 0, || "a ruined save was offered as a night".into());
        };
        ensure(p.get("st_live")? == 1, || "the night was lost".into())?;
        // CONTINUE is the first choice: one press resumes the same minute.
        p.tap(super::replay::START)?;
        ensure(p.read()? == BAR, || "continue did not reach the town".into())?;
        let got = p.bytes("st", sim::SIZE)?;
        // The arrival text may mark one more rule as told.
        ensure(got[..96] == want[..96], || "the saved night came back different".into())
    };
    back(sram.clone(), Some(&newer), 0)?;
    // Find the newest slot and damage it: the one before must be used.
    let (a, b) = (sram[3], sram[0x103]);
    let newest = if b.wrapping_sub(a) < 0x80 { 0x100 } else { 0 };
    // Cut the power after each of these bytes of the last save, in the order the
    // program writes them. Only the last byte makes the new slot count.
    let order: Vec<usize> = [0, 1, 3, 4, 5].into_iter().chain(8..188).chain([2, 1, 0]).collect();
    for done in [0, 1, 2, 3, 5, 6, 70, 184, 185, 186, 187] {
        let mut cut = before.clone();
        for (i, at) in order[..done].iter().enumerate() {
            cut[newest + at] = if i < 2 { 0 } else { sram[newest + at] };
        }
        back(cut, Some(&older), 0).map_err(|e| format!("power cut after {done} bytes: {e}"))?;
    }
    let mut torn = sram.clone();
    torn[newest] = 0;
    back(torn, Some(&older), 0).map_err(|e| format!("power cut during a save: {e}"))?;
    let mut flipped = sram.clone();
    flipped[newest + 8 + 30] ^= 0x10;
    back(flipped.clone(), Some(&older), 2).map_err(|e| format!("damaged save: {e}"))?;
    flipped[(newest ^ 0x100) + 8 + 30] ^= 0x10;
    back(flipped, None, 1)?;
    // Whatever one place of the four still holds, the loss is owned up to. With
    // none left nothing tells this memory from a new one.
    for left in [0x200, 0xC00, 0x1600, 0x1F00, 0x2000] {
        for fill in [0, 0xFF, 0xA5] {
            let mut wiped = vec![fill; 0x8000];
            if left < 0x2000 {
                wiped[left..left + 4].copy_from_slice(&sram[left..left + 4]);
            }
            back(wiped, None, u8::from(left < 0x2000)).map_err(|e| format!("all {fill} but {left}: {e}"))?;
        }
    }
    // Known bad: a damaged slot compared with the newest state must not pass.
    let mut bad = sram;
    bad[newest + 8] ^= 1;
    ensure(back(bad, Some(&newer), 2).is_err(), || "the save check accepts damage".into())
}

// ------------------------------------------------------------------ sound ---

/// What the sound chip was told during the title and a bell stroke.
pub fn sound(rom: &[u8]) -> Result<String, String> {
    let mut p = Player::new(PadSession::open_with_config(rom, RunConfig { record_apu: true, ..Default::default() })?)?;
    p.frames(0, 900)?;
    let log = p.c.apu_timed();
    let no_dmc = |log: &[(u64, u16, u8)]| !log.iter().any(|w| (0x4010..=0x4013).contains(&w.1) && w.2 != 0);
    ensure(no_dmc(log), || "the sample channel was used".into())?;
    ensure(!no_dmc(&[(0, 0x4011, 64)]), || "the sample check is blind".into())?;
    let pitches = |reg: u16| {
        let mut v: Vec<u8> = log.iter().filter(|w| w.1 == reg).map(|w| w.2).collect();
        v.sort_unstable();
        v.dedup();
        v.len()
    };
    let (lead, second, bass) = (pitches(0x4002), pitches(0x4006), pitches(0x400A));
    ensure(lead >= 6 && second >= 6 && bass >= 3, || format!("too few pitches: {lead} {second} {bass}"))?;
    // The bell is let ring until nothing is left of it.
    let mut p = Player::new(PadSession::open_with_config(rom, RunConfig { record_apu: true, ..Default::default() })?)?;
    let mut fall: Vec<u8> = Vec::new();
    while fall.is_empty() || p.get("toll_t")? != 0 {
        p.frames(0, 1)?;
        ensure(p.log.len() < 1200, || "the bell never stopped, or never rang".into())?;
        if p.get("toll_t")? != 0 {
            fall.extend(p.c.apu_timed().iter().rev().find(|w| w.1 == 0x4000).map(|w| w.2 & 15));
        }
    }
    let rings_out = |f: &[u8]| f.len() > 360 && f[1] >= 10 && f.last() == Some(&0) && f.windows(2).skip(1).all(|w| w[1] <= w[0] && w[0] - w[1] <= 2);
    ensure(rings_out(&fall), || format!("the bell does not ring out: {fall:?}"))?;
    ensure(!rings_out(&[vec![12; 400], vec![6]].concat()), || "the check accepts a bell cut short".into())?;
    Ok(format!("{lead}, {second} and {bass} pitch values on the two pulses and triangle, and the bell rings out over {} frames", fall.len()))
}

/// Level, clipping and silence in rendered sound.
pub fn levels(audio: &[i16], rate: f64) -> Result<String, String> {
    ensure(audio.len() > rate as usize * 4, || "under four seconds of sound".into())?;
    let peak = audio.iter().map(|s| i32::from(*s).abs()).max().unwrap_or(0);
    let clipped = audio.iter().filter(|s| i32::from(**s).abs() >= 32_767).count();
    // Skip the first second: the console is silent while it starts.
    let windows: Vec<f64> = audio[rate as usize..]
        .chunks_exact(rate as usize / 10)
        .map(|w| {
            let mean = w.iter().map(|s| f64::from(*s)).sum::<f64>() / w.len() as f64;
            (w.iter().map(|s| (f64::from(*s) - mean).powi(2)).sum::<f64>() / w.len() as f64).sqrt()
        })
        .collect();
    let quiet = windows.iter().filter(|r| **r < 30.0).count();
    ensure(peak > 1000, || format!("peak level is only {peak}"))?;
    ensure(clipped == 0, || format!("{clipped} clipped samples"))?;
    ensure(quiet * 4 < windows.len(), || format!("{quiet} of {} tenths of a second are silent", windows.len()))?;
    Ok(format!("peak {peak}, {quiet} of {} tenths silent, no clipping", windows.len()))
}

// ------------------------------------------------------------- full cores ---

pub const CORES: [&str; 2] = ["mesen", "nestopia"];

/// One core, one process: cold boot to all six endings in a full emulator.
#[cfg(target_os = "linux")]
pub fn play_core(core: &Path, rom: &Path) -> Result<(), String> {
    let mut c = super::libretro::Core::open(core, rom, None)?;
    let name = c.name.clone();
    for _ in 0..600 {
        c.step(0)?;
    }
    let rate = c.rate;
    let heard = levels(&c.take_audio(), rate)?;
    ensure(levels(&vec![0; rate as usize * 6], rate).is_err(), || "the level check accepts silence".into())?;
    c.power_cycle(None)?;
    let mut p = Player::new(c)?;
    six_nights(&mut p)?;
    ensure(p.get("sync_miss")? == 0, || "the raster split was lost".into())?;
    let (frames, lag) = (p.log.len(), p.get("lag")?);
    // Pull the cartridge: the case book survives.
    let sram = p.c.sram()?;
    p.c.power_cycle(Some(&sram))?;
    p.frames(0, 120)?;
    ensure(p.get("mt_ends")? == 63, || "the case book did not survive power off".into())?;
    println!("  {name}: six endings in {frames} frames, no lost raster split, {lag} late frames (mod 256), {heard}");
    Ok(())
}

// ------------------------------------------------------------------- gate ---

/// A copy of the image whose rules can never teach the name.
fn nameless(rom: &[u8]) -> Result<Vec<u8>, String> {
    let mut bad = rom.to_vec();
    let base = 16 + 4 * 0x4000;
    let mut hit = 0;
    for i in 0..story::rules().len() {
        for k in 11..13 {
            let b = &mut bad[base + i * story::ROW + k];
            if *b == flag("TRUENAME") {
                *b = 0;
                hit += 1;
            }
        }
    }
    ensure(hit > 3, || "no rule teaches the name".into())?;
    Ok(bad)
}

/// `quick` plays fewer random nights. The full gate is the default.
pub fn check(quick: bool) -> Result<(), String> {
    let rules = story::rules();
    truth::wiring(&rules)?;
    let mut shadowed = story::rules();
    shadowed.push(story::r("LOOK HALL BELL", "", "c0", "N:Never shown."));
    ensure(truth::wiring(&shadowed).is_err(), || "the lint accepts a dead rule".into())?;
    println!("bell-cart: {} rules, {} nouns, {} verbs, {} places, {} world flags, no dead rules", rules.len(), NOUNS.len(), VERBS.len(), PLACES.len(), WORLD.len());

    truth::report(if quick { 40_000 } else { 400_000 })?;
    search::report(!quick)?;
    cartridge()
}

/// Everything that is proved on the built image.
pub fn cartridge() -> Result<(), String> {
    let dir = RunDirectory::create(&std::env::temp_dir())?;
    let path = super::cart::build(&dir.0)?;
    let rom = std::fs::read(&path).map_err(|e| e.to_string())?;
    let again = RunDirectory::create(&std::env::temp_dir())?;
    let twin = std::fs::read(super::cart::build(&again.0)?).map_err(|e| e.to_string())?;
    ensure(rom == twin, || "two builds differ".into())?;
    println!("  image {} bytes, sha256 {}", rom.len(), crate::nes2::sha256_hex(&rom));

    let player = || PadSession::open(&rom).and_then(Player::new);
    let mut p = player()?;
    six_nights(&mut p)?;
    println!("  in-repo core: six endings by controller in {} frames", p.log.len());
    let (nights, acts) = side_by_side(&rom, 6, 11)?;
    println!("  in-repo core: {nights} random nights, {acts} acts, every saved byte and every message the same as in the rules that were searched");
    println!("  in-repo core: {} more screens of questions asked twice, and nothing left over on any", asked_twice(&rom)?);
    println!("  the book: {} combinations of evidence in the rules and {} on the cartridge, each refusal names what is missing", book_rules()?, book(&rom)?);
    println!("  in-repo core: {}", pace(&rom)?);
    println!("  in-repo core: {} different things that were passed by, each named after a night that missed it", passed_by(&rom).map_err(|e| format!("passed by: {e}"))?);
    rope(&mut player()?).map_err(|e| format!("rope: {e}"))?;
    clock(&rom)?;
    poses(&rom).map_err(|e| format!("rope: {e}"))?;
    care(&mut player()?).map_err(|e| format!("care: {e}"))?;
    println!("  in-repo core: {} strong matches get the page, {} more lines about the writer get one short line, {} of ordinary play get neither page nor guess", STRONG.len(), HEAVY.len(), PLAY.len() + GAMES.len());
    println!("  in-repo core: {} different states of the letter board, every row of each as it should be", board(&rom).map_err(|e| format!("board: {e}"))?);
    spelling(&mut player()?).map_err(|e| format!("spelling: {e}"))?;
    either_order(&rom).map_err(|e| format!("word order: {e}"))?;
    small_words(&rom).map_err(|e| format!("small words: {e}"))?;
    stone(&rom).map_err(|e| format!("stone: {e}"))?;
    memory_and_words(&mut player()?).map_err(|e| format!("memory and words: {e}"))?;
    second_thoughts(&mut player()?).map_err(|e| format!("second thoughts: {e}"))?;
    // Memory holds noise when a real console is switched on.
    let noisy = PadSession::open_with_config(&rom, RunConfig { power_seed: Some(140), ..Default::default() })?;
    townsfolk(&mut Player::new(noisy)?).map_err(|e| format!("townsfolk: {e}"))?;
    for seed in [1, 77] {
        masher(&mut player()?, seed).map_err(|e| format!("masher {seed}: {e}"))?;
    }
    saves(&rom)?;
    last_stroke(&rom).map_err(|e| format!("last stroke: {e}"))?;
    signed(&rom).map_err(|e| format!("signed record: {e}"))?;
    println!("  in-repo core: typed and picked input, memory, townsfolk, STOP, mashed buttons and damaged saves");
    println!("  in-repo core: {}", sound(&rom)?);

    let mut bad = Player::new(PadSession::open(&nameless(&rom)?)?)?;
    let broken = bad.begin().and_then(|()| night(&mut bad, WHOLE, 6, "SHE DID NOT STOP"));
    ensure(broken.is_err(), || "a cartridge that cannot teach the name still passed".into())?;
    println!("  known-bad image fails: {}", broken.err().unwrap_or_default().lines().next().unwrap_or(""));

    for core in CORES {
        let lib = format!("/usr/lib/libretro/{core}_libretro.so");
        if !cfg!(target_os = "linux") || !Path::new(&lib).exists() {
            println!("  {core}: skipped, the core is not installed at {lib}");
            continue;
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let ok = std::process::Command::new(exe).args(["bell-cart", "play", &lib]).arg(&path).status().map_err(|e| e.to_string())?;
        ensure(ok.success(), || format!("{core} failed"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Printed words the board does not know, each one looked at and left out:
    /// small words, bodies, manners, numbers, and what is only said about a
    /// thing and not the thing itself. A new word in the text is either given to
    /// the board or put here by hand.
    #[rustfmt::skip]
    const LEFT_OUT: &str = "\
    ABOVE ACCOUNT ACROSS AFTER AGAINST AGO AI ALOUD ALREADY ALWAYS ANOTHER ANSWER ANSWERS ANY ANYONE ANYWAY APART APRON ARCH ARGUE AS ATE \
    AUGUST AWAY BAD BARE BECAUSE BED BEFORE BEING BELONGS BETWEEN BIG BLACK BLIND BLOTS BREATH BREATHING BROAD BROUGHT BURNING BUSINESS BUT BUYS CALLED \
    CALLS CANADA CANNOT CAREFUL CAREFULLY CARRIED CARRY CARRYING CARTRIDGE CASE CAST CHAIR CHANDLER CHANGED CHARACTER CLEAN CLEAR CLERK CLIMBED CLOSE \
    CLOSELY CLUES COLD COMBS COMING COMPANY CONSOLE CONTINUE COUNTY COVER CREATURE CROOKED CROSSED CUFF CUSTOMERS CUTTING DAMAGED DANGER DARK DATE \
    DAYLIGHT DEEPER DENY DEPENDS DIFFERENT DONE DOOR DRAW DREAM DRY DUST EACH EARLIER EATEN EATS EDGE EITHER ELSE EMERGENCY EMPTY END ENDS EVER EVERY \
    EVERYTHING FACE FACES FACING FAR FAST FEED FEEL FEELS FEET FEW FIELD FINGER FINISH FINISHED FIRST FIST FIT FITS FIVE FLAT FLOATS FOLLOWS FOOT FORGET \
    FORGOT FORGOTTEN FORTY FOUND FOUR FREE FRESH FRONT FULL GAME GAPS GENTLE GETS GIVEN GIVES GLAD GOES GOING GREASE HABIT HALF HAND HANDS HANGS HARD HARM \
    HATED HEAD HEARING HEAVY HELPS HERS HERSELF HID HIDE HIGH HIMSELF HM HOLDING HOLDS HONESTLY HOT HUNG HUNGRY HURRY IF INSIDE INSTEAD ITS ITSELF \
    JOINS JOKE JUST KEEPERS KIND KNEE KNEELS KNEES KNELT KNOCKS KNOWING LATE LAUGH LAY LAYS LEANING LEAVES LENDS LIFTED LIGHTS LIKED LIP LISTENING \
    LISTENS LITTLE LIVES LIVING LOCAL LOCKS LONG LOOKING LOOKS LOSE LOUD LOUDLY LOW MAN MANAGED MARK MARKED MATTER MET MIDDLE MIGHT MIND MINUTE \
    MOMENT MOORED MORE MOSTLY MOUTH MOVE MOVED MUCH MUST NAILED NARROW NEAR NEEDED NEEDS NEITHER NEVER NEWER NEXT NIGHTS NINETEEN NOD NODS NOON \
    NOTHING NUMBER O'CLOCK OAK OFF OILSKIN ONCE ONLY ONTO OPENS OPINIONS OR OTHER OTHERS OTHERWISE OUGHT OUTSIDE OVERNIGHT OWN OWNED OWNER PASSED \
    PASSES PAST PERHAPS PLACE PLAINER PLANT PLAY PLOUGH POCKET POST PRESSED PULLED PULLS PUTS QUARTER QUESTIONS QUIET QUIETEST RAN REACHES READS REALLY \
    REASON RECEIPT RED RIGHT ROUND ROW ROWS RUN RUNS SAFE SAME SAT SAVED SAYING SCRUB SEEING SEEMS SEND SENDS SENT SET SHIFT SHOES SHOUTED SHOWS SIDE \
    SIDES SINCE SIT SITS SITTING SIX SIZE SKINS SLOW SLOWER SMALL SMEAR SMELL SMITH SOME SOON SORT SOUL SOURCE SPACE SPEAKS SPOKEN SPRING STAMPED \
    STAND STANDING STANDS STAYS STEADY STEAM STEP STICK STICKS STOLE STOOD STOPS STORY STRAIGHT STRANGER STRIKES STRIKING SUM SURE SWEAR TABLE TAKEN TAKES \
    TALKS TAPE TAUGHT TEXT THAN THANK THEIRS THIN THING THINGS THINKING THIRD THIRTY THOSE THOUGHT THROUGH TIES TIGHT TIMES TITLE TOGETHER TONIGHT TONS \
    TOO TOOK TOP TRIMMED TRUST TRY TRYING TURNED TURNS TWENTY TWICE TYING TYPE UNKINDLY UNLESS UNTIL UPSIDE USED VERY WAITED WAITING WALKED WALKING \
    WALKS WALL WANTS WARM WARNING WASTE WATCHING WAVE WAY WEIGHS WELCOME WELL WET WHILE WHOEVER WHOLE WHOM WITHOUT WOMAN WOMEN WORD WORDS WORK WORKED \
    WORKS WORSE WORST WRITES WRITING WRITTEN WRONG YELLOW YET YOURS YOURSELF";

    fn printed() -> std::collections::BTreeSet<String> {
        let rules = story::rules();
        let texts = rules.iter().filter(|r| r.verb != story::verb("NUDGE")).map(|r| r.text).chain(story::LINES.iter().map(|l| l.1)).chain(story::SHRUGS.iter().flatten().copied());
        let said: Vec<&str> = texts.map(|t| &t[2..]).chain(story::FACTS.iter().map(|f| f.1)).collect();
        said.iter()
            .flat_map(|t| t.split(|c: char| !c.is_ascii_alphabetic() && c != '\''))
            .map(|w| w.trim_matches('\'').to_uppercase())
            .map(|w| w.strip_suffix("'S").map_or(w.clone(), str::to_string))
            .filter(|w| w.len() > 1)
            .collect()
    }

    /// Whatever the town says can be said back to it.
    #[test]
    fn every_word_in_print_is_known() {
        let left: std::collections::BTreeSet<&str> = LEFT_OUT.split_whitespace().collect();
        let answered = |w: &str| story::dictionary(w).is_some() || answer(w) != story::SAY_GAME;
        let printed = printed();
        let new: Vec<&String> = printed.iter().filter(|w| !answered(w) && !left.contains(w.as_str())).collect();
        assert!(new.is_empty(), "printed, and the board does not know them: {new:?}");
        let old: Vec<&&str> = left.iter().filter(|w| answered(w) || !printed.contains(**w)).collect();
        assert!(old.is_empty(), "left out for nothing: {old:?}");
    }

    /// Named in a look at a place, and somewhere else.
    const ELSEWHERE: [(u8, &str); 9] =
        [(1, "REGISTER"), (2, "GATE"), (3, "BOAT"), (4, "BELL"), (5, "ROPE"), (7, "BELL"), (7, "GATE"), (2, "LIGHT"), (5, "BELL")];

    /// What a look at a place names can be looked at there.
    #[test]
    fn what_a_picture_names_can_be_looked_at() {
        let rules = story::rules();
        let look = story::verb("LOOK");
        let mut missing = Vec::new();
        for r in rules.iter().filter(|r| r.verb == look && r.who != 0) {
            for w in r.text.split(|c: char| !c.is_ascii_uppercase()).filter(|w| story::NOUNS.contains(w) && story::class(w) & 12 == 0 && !["NAME", "HOUR", "FLOOD", "COUNCIL", "NOBODY"].contains(w)) {
                let n = story::noun(w);
                if !ELSEWHERE.contains(&(r.who, w)) && !rules.iter().any(|k| k.verb == look && k.a == n && (k.who == r.who || k.who == 0)) {
                    missing.push(format!("LOOK {w} at place {}: {}", r.who, r.text));
                }
            }
        }
        assert!(missing.is_empty(), "{missing:#?}");
    }

    #[test]
    fn a_line_about_the_writer_never_reaches_a_character() {
        for line in STRONG {
            let say = answer(line);
            assert!(say == story::SAY_CARE || say == story::SAY_BOTH, "{line}: {say}");
        }
        for line in HEAVY {
            assert_eq!(answer(line), story::SAY_QUIET, "{line}");
        }
        for line in PLAY {
            assert!(![story::SAY_CARE, story::SAY_BOTH].contains(&answer(line)), "{line}");
        }
        for line in GAMES {
            assert_eq!(answer(line), 0, "{line}");
        }
        for (line, want) in STONES {
            assert_eq!(story::care(line, true), *want, "{line}");
        }
        // Whatever follows one of the writer's words, and wherever it stands.
        for w in ["I", "ME", "MY", "WE", "US", "IM", "I'M", "MYSELF"] {
            for other in story::words().into_iter().chain(["ZEBRA", "DIE"]) {
                for line in [format!("{w} {other}"), format!("{other} {w}"), format!("{w} {other} MAREN ZEBRA"), format!("MAREN {w} {other}")] {
                    // I and ME may stand in a command: ME ASK MAREN.
                    let command = ["I", "ME"].contains(&w) && story::dictionary(other).is_some();
                    assert!(command || answer(&line) != 0, "{line}");
                }
            }
        }
    }

    /// No order of the words of the stone may speak about the writer.
    #[test]
    fn the_words_of_the_stone_are_about_her() {
        use crate::bell_cart::story::{CARE_STONE, CARE_WORDS, KEPT, STONE_WORDS, WRITER_WORDS, W_WRITER};
        let words: Vec<&str> = STONE_WORDS.iter().flat_map(|c| c.1).copied().collect();
        let writer: Vec<&str> = WRITER_WORDS.iter().filter(|c| c.0 & W_WRITER != 0).flat_map(|c| c.1).copied().collect();
        for w in &words {
            assert!(!writer.contains(w), "{w} is the writer's own");
            assert!(!["YOU", "YOUR", "NOT", "NO", "NEVER", "DIED", "DEAD", "DIE", "DROWNED", "GONE", "ALONE", "LOST", "HURT", "HATE", "GOODBYE"].contains(w), "{w} is for whole lines only");
            // By itself a word says nothing about her unless it names her.
            let her = STONE_WORDS[0].1.contains(w);
            assert_eq!(story::care(w, true), if her { 0 } else { story::SAY_ROOM }, "{w}");
        }
        // The phrases that open the page need a word the stone does not have.
        for p in CARE_WORDS.iter().chain(CARE_STONE) {
            assert!(p.split(' ').any(|w| !words.contains(&w)), "{p} could be cut");
        }
        for l in KEPT {
            assert!(l.len() <= 22 && story::care(l, true) == 0, "{l}");
        }
    }

    /// The notebook gives Edda's hours in the YARD. They have to be hers.
    #[test]
    fn edda_is_in_the_yard_when_the_notebook_says() {
        let c = Case::new();
        let mut n = Night::new(false);
        n.open(&c);
        let mut there = Vec::new();
        while n.turn() < 36 {
            let was = n.turn();
            n.act(&c, Act::Go(story::place(if was.is_multiple_of(2) { "SQUARE" } else { "HALL" })));
            assert_eq!(n.turn(), was + 1);
            if n.where_is(3) == story::place("YARD") {
                there.push(format!("{}:{:02}", 8 + n.turn() / 12, n.turn() % 12 * 5));
            }
        }
        assert_eq!((there.first().map(String::as_str), there.last().map(String::as_str)), (Some("9:25"), Some("9:50")));
        assert!(c.rules.iter().any(|r| r.text.contains("From half past nine until ten to ten she is up in the YARD")));
    }

    #[test]
    fn the_book_names_what_is_missing() {
        assert_eq!(book_rules().unwrap(), 3 * 4096);
    }

    #[test]
    fn a_slip_is_offered_the_word_it_was_meant_for() {
        for (typed, want) in [("REGISTR", Some("REGISTER")), ("MARREN", Some("MAREN")), ("RIGN", Some("RING")), ("BEL", Some("BELL")), ("LOOOK", Some("LOOK")), ("LIHGT", Some("LIGHT")), ("RIGISTER", Some("REGISTER")), ("DRAGONS", None), ("DI", None), ("DEAD", None), ("READE", None), ("SINE", None)] {
            assert_eq!(story::spell(typed), want, "{typed}");
        }
        for word in SURE.iter().chain(story::ENGLISH) {
            assert_eq!(story::spell(word), None, "{word}");
        }
        // Every one of them would have been offered something else.
        for word in story::ENGLISH {
            assert!(story::dictionary(word).is_none(), "{word} is a word of the game");
        }
    }

    #[test]
    fn the_case_has_no_dead_rules_and_the_lint_sees_one() {
        let mut rules = story::rules();
        truth::wiring(&rules).unwrap();
        rules.push(story::r("ASK MAREN BELL", "", "c0", "M:Never shown."));
        assert!(truth::wiring(&rules).is_err());
    }

    #[test]
    fn messages_fit_the_screen_and_long_words_are_refused() {
        for r in story::rules() {
            super::super::cart::compile_text(r.text).unwrap();
        }
        for l in story::LINES {
            super::super::cart::compile_text(l.1).unwrap();
        }
        assert!(super::super::cart::compile_text("M:Antidisestablishmentarianism").is_err());
        assert!(super::super::cart::compile_text("X:Hello").is_err());
    }

    #[test]
    fn score_tracks_agree_and_a_short_bar_is_refused() {
        super::super::music::emit().unwrap();
        assert!(super::super::music::compile("o9 c4", 28, false, false).is_err());
        let whole = super::super::music::compile("c4d4e4", 28, false, false).unwrap().0;
        let short = super::super::music::compile("c4d4e8", 28, false, false).unwrap().0;
        assert_eq!(whole, 84);
        assert_ne!(whole, short);
    }

    #[test]
    fn silence_and_clipping_fail_the_level_check() {
        assert!(levels(&[0; 48_000 * 5], 8_000.0).is_err());
        assert!(levels(&[i16::MAX; 48_000], 8_000.0).is_err());
    }
}
