//! The gate for The Bell Below cartridge.
//!
//! 1. Lint the case: no dead rules, no unreachable words or flags.
//! 2. Build the image, then play that exact file by controller from cold boot
//!    to each of the six endings in this repository's emulator, with saves,
//!    damaged saves, townsfolk, typed lines and the sound registers checked.
//! 3. Play it again in each full emulator core installed on this machine. A
//!    missing core is reported as skipped, never as a pass.
//! 4. Known-bad copies must fail the same checks.
use super::replay::{BAR, BOARD, Console, PAGE, PICK, Player, START, WHOLE};
use super::story::{self, FACTS, NOUNS, PLACES, Rule, TOOLS, VERBS, WORLD, flag, noun};
use crate::nes_emu::{PadSession, RunConfig};
use crate::run_directory::RunDirectory;
use std::path::Path;

fn ensure(ok: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if ok { Ok(()) } else { Err(what()) }
}

// ---------------------------------------------------------------- content ---

/// Does rule `a` catch every command that could reach `b`?
fn covers(a: &Rule, b: &Rule) -> bool {
    let noun_ok = |x: u8, y: u8| x == y || (x == 255 && y != 0);
    a.verb == b.verb
        && (a.who == 0 || a.who == b.who)
        && ((noun_ok(a.a, b.a) && noun_ok(a.b, b.b)) || (noun_ok(a.a, b.b) && noun_ok(a.b, b.a)))
        && a.need.iter().all(|n| *n == 0 || b.need.contains(n))
        && (a.not == 0 || a.not == b.not)
        && a.trust <= b.trust
}

pub fn lint(rules: &[Rule]) -> Result<(), String> {
    for (i, b) in rules.iter().enumerate() {
        if let Some(a) = rules[..i].iter().find(|a| covers(a, b)) {
            return Err(format!("rule {i} can never fire, an earlier one always answers first:\n  {}\n  {}", a.text, b.text));
        }
    }
    // Every fact a rule waits for must be something a rule can teach.
    let taught = |f: u8| rules.iter().any(|r| r.set.contains(&f));
    for (i, f) in FACTS.iter().enumerate() {
        let id = (story::FIRST_FACT + i) as u8;
        ensure(taught(id) || f.0 == "LAMP", || format!("nothing in the case can teach {}", f.0))?;
    }
    for r in rules {
        ensure(r.need.iter().all(|n| *n == 0 || usize::from(*n) < story::FLAGS), || format!("unknown flag in {}", r.text))?;
    }
    // Every noun must be met in some text, or nobody can learn to say it.
    let all: Vec<&str> = rules.iter().map(|r| r.text).chain(story::LINES.iter().map(|l| l.1)).collect();
    for n in NOUNS {
        let met = all.iter().any(|t| t.split(|c: char| !c.is_ascii_uppercase()).any(|w| w == n));
        ensure(met || n == "BOTH", || format!("{n} is never mentioned"))?;
    }
    for t in all {
        ensure(!t.contains("  ") && !t.contains(" |") && !t.contains("| "), || format!("loose spaces: {t}"))?;
    }
    Ok(())
}

// --------------------------------------------------------------- sessions ---

const MIDNIGHT: &[&str] = &["WAIT"; 16];
const NOBODY: &[&str] = &["GO HALL", "WRITE NOBODY"];
const BLAME: &[&str] = &["GO HALL", "say WRITE MAREN"];
const BOTH: &[&str] = &["GO HALL", "say ASK MAREN ABOUT THE FLOOD", "GO STOVE", "ASK FLOOD", "GO HALL", "WRITE BOTH"];
const NAMED: &[&str] = &["GO YARD", "LOOK STONE", "GO SHORE", "ASK STONE", "GO HALL", "WRITE ILSA"];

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
fn six_nights<C: Console>(p: &mut Player<C>) -> Result<(), String> {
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
            let text: Vec<u8> = p.bytes("unknown", 24)?.into_iter().take_while(|b| *b != 0).collect();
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
    ensure(place < 7 && turn <= 48 && trust.iter().all(|t| *t < 10), || format!("odd state: place {place} turn {turn} trust {trust:?}"))?;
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

/// Play, pull the plug, and come back to the same minute.
fn saves(rom: &[u8]) -> Result<(), String> {
    let open = |sram: Vec<u8>| PadSession::open_with_sram(rom, sram).and_then(Player::new);
    let mut p = Player::new(PadSession::open(rom)?)?;
    p.begin()?;
    p.route(&["GO HALL", "LOOK REGISTER"])?;
    let older = p.bytes("st", 101)?;
    let before = p.c.sram()?;
    p.act("ASK BELL")?;
    let newer = p.bytes("st", 101)?;
    let sram = p.c.sram()?;
    ensure(older != newer, || "nothing changed between saves".into())?;
    let back = |sram: Vec<u8>, want: Option<&[u8]>| -> Result<(), String> {
        let mut p = open(sram)?;
        p.frames(0, 100)?;
        let Some(want) = want else {
            return ensure(p.get("st_live")? == 0, || "a ruined save was offered as a night".into());
        };
        ensure(p.get("st_live")? == 1, || "the night was lost".into())?;
        // CONTINUE is the first choice: one press resumes the same minute.
        p.tap(super::replay::START)?;
        ensure(p.read()? == BAR, || "continue did not reach the town".into())?;
        let got = p.bytes("st", 101)?;
        // The arrival text may mark one more rule as told.
        ensure(got[..52] == want[..52], || "the saved night came back different".into())
    };
    back(sram.clone(), Some(&newer))?;
    // Find the newest slot and damage it: the one before must be used.
    let (a, b) = (sram[3], sram[0x103]);
    let newest = if b.wrapping_sub(a) < 0x80 { 0x100 } else { 0 };
    // Cut the power after each of these bytes of the last save, in the order the
    // program writes them. Only the last byte makes the new slot count.
    let order: Vec<usize> = [0, 1, 3, 4, 5].into_iter().chain(8..136).chain([2, 1, 0]).collect();
    for done in [0, 1, 2, 3, 5, 6, 70, 132, 133, 134, 135] {
        let mut cut = before.clone();
        for (i, at) in order[..done].iter().enumerate() {
            cut[newest + at] = if i < 2 { 0 } else { sram[newest + at] };
        }
        back(cut, Some(&older)).map_err(|e| format!("power cut after {done} bytes: {e}"))?;
    }
    let mut torn = sram.clone();
    torn[newest] = 0;
    back(torn, Some(&older)).map_err(|e| format!("power cut during a save: {e}"))?;
    let mut flipped = sram.clone();
    flipped[newest + 8 + 30] ^= 0x10;
    back(flipped.clone(), Some(&older)).map_err(|e| format!("damaged save: {e}"))?;
    flipped[(newest ^ 0x100) + 8 + 30] ^= 0x10;
    back(flipped, None)?;
    back(vec![0xA5; 0x8000], None)?;
    // Known bad: a damaged slot compared with the newest state must not pass.
    let mut bad = sram;
    bad[newest + 8] ^= 1;
    ensure(back(bad, Some(&newer)).is_err(), || "the save check accepts damage".into())
}

// ------------------------------------------------------------------ sound ---

/// What the sound chip was told during the title and a bell stroke.
fn sound(rom: &[u8]) -> Result<String, String> {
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
    Ok(format!("{lead}, {second} and {bass} pitch values on the two pulses and triangle"))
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
        for k in 8..10 {
            let b = &mut bad[base + i * 16 + k];
            if *b == flag("TRUENAME") {
                *b = 0;
                hit += 1;
            }
        }
    }
    ensure(hit > 3, || "no rule teaches the name".into())?;
    Ok(bad)
}

pub fn check() -> Result<(), String> {
    let rules = story::rules();
    lint(&rules)?;
    let mut shadowed = story::rules();
    shadowed.push(story::r("LOOK HALL BELL", "", "c0", "N:Never shown."));
    ensure(lint(&shadowed).is_err(), || "the lint accepts a dead rule".into())?;
    println!("bell-cart: {} rules, {} nouns, {} verbs, {} places, {} world flags, no dead rules", rules.len(), NOUNS.len(), VERBS.len(), PLACES.len(), WORLD.len());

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
    memory_and_words(&mut player()?).map_err(|e| format!("memory and words: {e}"))?;
    second_thoughts(&mut player()?).map_err(|e| format!("second thoughts: {e}"))?;
    // Memory holds noise when a real console is switched on.
    let noisy = PadSession::open_with_config(&rom, RunConfig { power_seed: Some(140), ..Default::default() })?;
    townsfolk(&mut Player::new(noisy)?).map_err(|e| format!("townsfolk: {e}"))?;
    for seed in [1, 77] {
        masher(&mut player()?, seed).map_err(|e| format!("masher {seed}: {e}"))?;
    }
    saves(&rom)?;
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

    #[test]
    fn the_case_has_no_dead_rules_and_the_lint_sees_one() {
        let mut rules = story::rules();
        lint(&rules).unwrap();
        rules.push(story::r("ASK MAREN BELL", "", "c0", "M:Never shown."));
        assert!(lint(&rules).is_err());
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
