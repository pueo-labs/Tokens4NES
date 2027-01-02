//! Can the case be solved, in how many ways, and how late? A wide search over
//! the real rules. Every state it keeps is a night really played, so a route it
//! prints can be walked on the cartridge. What it fails to find is not proved
//! impossible, and the gate never claims that it is.
use super::sim::{ALARM, Act, Case, NP_PLACE, Night, RUNG, TRUST, TURN, name, person_verb};
use super::story::{self, FACTS, FIRST_FACT, LAST, MIDNIGHT, flag, noun, place, verb};
use super::truth::{Dice, any_act};
use std::collections::HashSet;

/// What the best ending asks for.
pub const NEEDS: [&str; 5] = ["TRUENAME", "EARLY", "WITNESS", "ALOUD", "LAMP"];

struct Step {
    night: Night,
    from: usize,
    act: Act,
}

/// A way to answer "how did you learn it": the page that first gave it.
pub type Sources = [&'static str; 5];

pub struct Route {
    pub acts: Vec<Act>,
    pub sources: Sources,
    pub rings: u8,
    pub turn: u8,
}

/// Acts that could matter: moving, waiting, ringing, and anything that says
/// something new. Small talk is left out.
fn useful(c: &Case, n: &Night, ban: &dyn Fn(Act, Option<usize>) -> bool) -> Vec<Act> {
    let mut out: Vec<Act> = (0..7).filter(|p| *p != n.place()).map(Act::Go).collect();
    out.push(Act::Wait);
    if n.place() == place("BELFRY") && n.rings() < story::RINGS {
        out.extend((0..story::PEALS.len() as u8).map(Act::Ring));
    }
    let v = |w: &str| verb(w);
    let mut say = |verb: u8, who: u8, a: u8, b: u8| {
        if let Some(i) = n.find(c, verb, who, a, b) {
            let r = &c.rules[i];
            if !n.told(i)
                && (r.gain > 0 || r.set.iter().any(|f| *f != 0 && !n.has(*f)) || r.act != 0)
            {
                out.push(Act::Say(verb, who, a, b));
            }
        }
    };
    for t in n.things() {
        say(v("LOOK"), 0, t, 0);
        say(v("TAKE"), 0, t, 0);
    }
    for p in n.people_here() {
        say(v("ASK"), p, 0, 0);
        for t in n.topics(c, p) {
            say(v("ASK"), p, t, 0);
        }
        for (a, b) in [("LOG", "MINUTES"), ("SEAL", "KNOT"), ("PICTURE", "LIGHT")] {
            if n.has(noun(a)) && n.has(noun(b)) {
                say(v("ASK"), p, noun(a), noun(b));
            }
        }
        for i in n.items() {
            say(v("GIVE"), p, i, 0);
        }
    }
    for (a, b) in [
        ("SEAL", "KNOT"),
        ("LOG", "MINUTES"),
        ("LOG", "PICTURE"),
        ("STONE", "REGISTER"),
        ("PICTURE", "LIGHT"),
    ] {
        if n.has(noun(a)) && n.has(noun(b)) {
            say(v("THINK"), 0, noun(a), noun(b));
        }
    }
    out.retain(|a| {
        let rule = if let Act::Say(v, w, x, y) = *a {
            n.find(c, v, w, x, y)
        } else {
            None
        };
        !ban(*a, rule)
    });
    out
}

fn score(n: &Night) -> u32 {
    let needs = NEEDS.iter().filter(|f| n.is(f)).count() as u32;
    let facts = (FIRST_FACT..FIRST_FACT + FACTS.len())
        .filter(|f| n.has(*f as u8))
        .count() as u32;
    needs * 40
        + facts * 4
        + n.st[TRUST..TRUST + 4]
            .iter()
            .map(|t| u32::from(*t))
            .sum::<u32>()
        + u32::from(n.place() == place("HALL"))
}

/// Search on from `start` to the best ending, `width` nights wide at each
/// turn. Acts that `ban` names are not allowed.
pub fn solve(
    c: &Case,
    start: &Night,
    width: usize,
    ban: &dyn Fn(Act, Option<usize>) -> bool,
) -> Option<Route> {
    let mut steps = vec![Step {
        night: start.clone(),
        from: usize::MAX,
        act: Act::Notes,
    }];
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); usize::from(LAST) + 8];
    rows[usize::from(start.turn())].push(0);
    let mut seen = HashSet::new();
    for t in usize::from(start.turn())..usize::from(LAST) {
        let mut row = std::mem::take(&mut rows[t]);
        row.sort_by_key(|i| std::cmp::Reverse(score(&steps[*i].night)));
        row.truncate(width);
        let mut k = 0;
        while k < row.len() {
            let i = row[k];
            k += 1;
            let n = steps[i].night.clone();
            if n.place() == place("HALL") && NEEDS.iter().all(|f| n.is(f)) {
                return Some(trace(c, &steps, i));
            }
            for act in useful(c, &n, ban) {
                let mut m = n.clone();
                m.act(c, act);
                if m.ending != 0 {
                    continue;
                }
                let key = (
                    m.st[..TURN + 2].to_vec(),
                    m.st[RUNG..RUNG + 2].to_vec(),
                    m.st[NP_PLACE..ALARM + 8].to_vec(),
                );
                if !seen.insert(key) {
                    continue;
                }
                let at = usize::from(m.turn());
                steps.push(Step {
                    night: m,
                    from: i,
                    act,
                });
                if at == t {
                    if row.len() < width * 4 {
                        row.push(steps.len() - 1);
                    }
                } else {
                    rows[at].push(steps.len() - 1);
                }
            }
        }
    }
    None
}

fn trace(c: &Case, steps: &[Step], end: usize) -> Route {
    let mut acts = vec![Act::Write(noun("ILSA"))];
    let mut i = end;
    while steps[i].from != usize::MAX {
        acts.push(steps[i].act);
        i = steps[i].from;
    }
    acts.reverse();
    let mut n = steps[i].night.clone();
    let mut sources = [""; 5];
    for a in &acts {
        let was = n.clone();
        let shown = n.act(c, *a);
        for (k, f) in NEEDS.iter().enumerate() {
            if n.is(f) && !was.is(f) {
                sources[k] = shown
                    .iter()
                    .find(|s| s.rule.is_some_and(|r| c.rules[r].set.contains(&flag(f))))
                    .or(shown.last())
                    .map_or("", |s| s.text);
            }
        }
    }
    Route {
        acts,
        sources,
        rings: n.rings(),
        turn: steps[end].night.turn(),
    }
}

pub fn print(r: &Route) -> String {
    r.acts
        .iter()
        .map(|a| name(*a))
        .collect::<Vec<_>>()
        .join(", ")
}

/// One way of playing at a time, with that way taken out or kept alone.
type Ban = (&'static str, fn(Act) -> bool);
const WITHOUT: [Ban; 12] = [
    ("anything allowed", |_| false),
    ("never ringing three and one", |a| a == Act::Ring(3)),
    ("never ringing supper", |a| a == Act::Ring(1)),
    (
        "only ever ringing supper",
        |a| matches!(a, Act::Ring(p) if p != 1),
    ),
    (
        "only ever ringing the call",
        |a| matches!(a, Act::Ring(p) if p != 0),
    ),
    (
        "only ever ringing the flood",
        |a| matches!(a, Act::Ring(p) if p != 2),
    ),
    (
        "only ever ringing three and one",
        |a| matches!(a, Act::Ring(p) if p != 3),
    ),
    ("never reading the YARD stone", |a| a == Act::Go(5)),
    (
        "never touching the wax SEAL",
        |a| matches!(a, Act::Say(v, 0, s, 0) if v == verb("TAKE") && s == noun("SEAL")),
    ),
    (
        "never asking MAREN",
        |a| matches!(a, Act::Say(v, 1, ..) if person_verb(v)),
    ),
    (
        "never asking SABLE",
        |a| matches!(a, Act::Say(v, 3, ..) if person_verb(v)),
    ),
    (
        "never using THINK",
        |a| matches!(a, Act::Say(v, ..) if v == verb("THINK")),
    ),
];

/// Habits that should not solve the case by themselves.
fn habit(c: &Case, which: usize, seed: u64) -> u8 {
    let mut n = Night::new(false);
    n.open(c);
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9) | 1);
    let mut guard = 0;
    while n.ending == 0 && guard < 4000 {
        guard += 1;
        let all = n.choices(c);
        let is = |a: &Act, w: &str| matches!(a, Act::Say(v, ..) if *v == verb(w));
        if n.turn() + 2 >= MIDNIGHT {
            // All of them know to write something down before the end.
            n.act(c, Act::Go(place("HALL")));
            n.act(
                c,
                Act::Write(if n.is("TRUENAME") {
                    noun("ILSA")
                } else {
                    noun("NOBODY")
                }),
            );
            continue;
        }
        let keep: Vec<Act> = all
            .into_iter()
            .filter(|a| match which {
                // Only rings, and waits. Only three and one. Only looks. Only
                // talks. Only sits at the SHORE. Only follows one person.
                0 => matches!(a, Act::Ring(_) | Act::Wait),
                1 => {
                    matches!(a, Act::Ring(3))
                        || n.rings() >= 3 && (matches!(a, Act::Go(_)) || is(a, "LOOK"))
                }
                2 => matches!(a, Act::Go(_)) || is(a, "LOOK"),
                3 => matches!(a, Act::Go(_)) || is(a, "ASK"),
                6 => {
                    matches!(a, Act::Go(_) | Act::Wait)
                        || ["LOOK", "ASK", "THINK", "TAKE", "GIVE"]
                            .iter()
                            .any(|v| is(a, v))
                }
                4 => {
                    (if n.place() == place("SHORE") {
                        matches!(a, Act::Wait)
                    } else {
                        *a == Act::Go(place("SHORE"))
                    }) || is(a, "ASK")
                }
                _ => matches!(a, Act::Go(_)) || is(a, "THINK") || is(a, "TAKE"),
            })
            .collect();
        let fresh: Vec<Act> = keep.iter().copied().filter(|a| matches!(a, Act::Say(v, w, x, y) if n.find(c, *v, *w, *x, *y).is_some_and(|i| !n.told(i)))).collect();
        let from = if fresh.is_empty() || dice.roll(4) == 0 {
            &keep
        } else {
            &fresh
        };
        let act = if from.is_empty() {
            Act::Wait
        } else {
            from[dice.roll(from.len())]
        };
        n.act(c, act);
    }
    n.ending
}
const HABITS: [&str; 7] = [
    "only ringing",
    "three and one, then looking",
    "only looking",
    "only asking",
    "only the SHORE",
    "only taking and thinking",
    "looking at everything and asking everybody, and never ringing",
];

/// Every line that tells the player what to do next, the steps it asks for, and
/// what they must bring that was not there before: a flag, or an ending for
/// "=". `truth` tries each one from the night in which it was said, so a hint
/// that is done, or can no longer help, or spends a ring on nothing, is found.
#[rustfmt::skip]
pub const FOLLOW: &[(&str, &[&str], &str)] = &[
    ("Go to the HALL and WRITE her NAME, while", &["GO HALL", "WRITE ILSA"], "="),
    ("Go to the HALL and WRITE what you can", &["GO HALL", "WRITE NOBODY"], "="),
    ("It will stand without the HOUR", &["GO HALL", "WRITE ILSA"], "="),
    ("LOOK at the SIGN in the BELFRY", &["GO BELFRY", "LOOK SIGN"], "K_SOUP"),
    ("LOOK at the REGISTER in the HALL", &["GO HALL", "LOOK REGISTER"], "SCRAPE"),
    ("The TARN is open. Go down", &["GO SHORE"], "LAMP"),
    ("RING three and one in the BELFRY, then go", &["GO BELFRY", "RING 3", "GO SHORE"], "LAMP"),
    ("Be on the SHORE when the clock strikes", &["GO SHORE", "WATCH"], "LAMP"),
    ("RING three and one in the BELFRY. Somebody", &["GO BELFRY", "RING 3", "ASK EDDA NAME"], "RANGHOME"),
    ("LOOK at the pale STONE", &["GO YARD", "LOOK STONE"], "INITIALS"),
    ("THINK of the STONE and the REGISTER", &["THINK STONE REGISTER"], "THELINE"),
    ("ASK MAREN or SABLE about the HOUR now, while", &["ASK MAREN HOUR", "ASK SABLE HOUR"], "ALOUD"),
    ("Supper is on. Go to the STOVE", &["GO STOVE", "ASK MAREN HOUR", "ASK SABLE HOUR"], "ALOUD"),
    ("Bring them in to supper: RING two and two", &["GO BELFRY", "RING 1", "GO STOVE", "ASK MAREN HOUR", "ASK SABLE HOUR"], "ALOUD"),
    ("SABLE comes to the HALL after eleven", &["GO HALL", "MEET", "ASK SABLE HOUR", "ASK MAREN HOUR"], "ALOUD"),
    ("EDDA knows. Her home", &["FIND EDDA", "ASK EDDA NAME"], "TRUENAME"),
    ("THINK of the LOG and the MINUTES", &["THINK LOG MINUTES"], "EARLY"),
    ("hold the page to the LIGHT", &["GO HALL", "LOOK LIGHT"], "EARLY"),
    ("LOOK at the LOG in the SLUICE now", &["GO SLUICE", "LOOK LOG"], "EIGHT"),
    ("RING supper, two and two, in the BELFRY", &["GO BELFRY", "RING 1", "GO SLUICE", "LOOK LOG"], "EIGHT"),
    ("Her hut at the SLUICE is empty at supper", &["GO SLUICE", "OUTSIT SABLE", "LOOK LOG"], "EIGHT"),
    ("SABLE shows the LOG to people she knows", SABLE, ""),
    ("LOOK at the PICTURE in the STOVE", &["GO STOVE", "LOOK PICTURE"], "LASTCART"),
    ("THINK of the LOG and the PICTURE", &["THINK LOG PICTURE"], "EARLY"),
    ("ASK MAREN or SABLE about the HOUR, or", &["FIND MAREN", "ASK MAREN HOUR"], "WITNESS"),
    ("Go to the HALL and WRITE BOTH", &["GO HALL", "WRITE BOTH"], "="),
    ("A BELL would do", &["GO BELFRY", "RING 0", "GO SQUARE", "ASK EDDA MAREN"], "MENDED"),
    ("If a BELL put us in one place", &["GO BELFRY", "RING 0", "GO SQUARE", "ASK MAREN EDDA"], "MENDED"),
    ("Go to the HALL and WRITE ILSA", &["GO HALL", "WRITE ILSA"], "="),
    // What people say, when it is something to do.
    ("RING it back to her from the BELFRY", &["GO BELFRY", "RING 3"], "RANGHOME"),
    ("You have a BELL. RING it", &["GO BELFRY", "RING 3"], "RANGHOME"),
    ("when supper is rung: two and two", &["GO SLUICE", "LOOK LOG"], ""),
    ("Or ring supper, two and two, and she comes", &["GO BELFRY", "RING 1", "GO SLUICE", "LOOK LOG"], "EIGHT"),
    ("Ring supper, two and two, and she would", &["GO BELFRY", "RING 1", "GO SLUICE", "LOOK LOG"], "EIGHT"),
];
/// Get to know her, and if that fails see what the HALL has left open.
#[rustfmt::skip]
const SABLE: &[&str] = &[
    "FIND SABLE", "ASK SABLE -", "ASK SABLE GATE", "ASK SABLE FLOOD", "ASK SABLE BELL", "ASK SABLE COUNCIL", "GO SLUICE", "ASK SABLE LOG", "GO HALL", "LOOK MINUTES",
    "LOOK LIGHT", "WAIT",
];

/// Carry out the steps of a hint. Returns what was done.
pub fn follow(c: &Case, n: &mut Night, steps: &[&str]) -> Vec<Act> {
    let mut log = Vec::new();
    for line in steps {
        let w: Vec<&str> = line.split(' ').collect();
        let who = |p: &str| story::PEOPLE.iter().position(|x| *x == p).unwrap_or(0);
        let word = |k: usize| w.get(k).map_or(0, |w| if *w == "-" { 0 } else { noun(w) });
        // Somebody on the move may have left again by the time you arrive.
        if w[0] == "FIND" {
            for _ in 0..4 {
                if n.here(who(w[1])) || n.ending != 0 {
                    break;
                }
                let act = Act::Go(n.where_is(who(w[1])));
                log.push(act);
                n.act(c, act);
            }
            continue;
        }
        let act = match w[0] {
            "GO" => {
                let to = place(w[1]);
                if to == n.place() {
                    continue;
                }
                Act::Go(to)
            }
            // Stay until the water has shown what it shows.
            "WATCH" => {
                while !n.is("LAMP") && n.ending == 0 {
                    log.push(Act::Wait);
                    n.act(c, Act::Wait);
                }
                continue;
            }
            // Stay until there is company.
            "MEET" => {
                while !n.is("CROWD") && n.ending == 0 {
                    log.push(Act::Wait);
                    n.act(c, Act::Wait);
                }
                continue;
            }
            // Stay until this person has left the room.
            "OUTSIT" => {
                while n.here(who(w[1])) && n.ending == 0 {
                    log.push(Act::Wait);
                    n.act(c, Act::Wait);
                }
                continue;
            }
            "WAIT" => Act::Wait,
            "RING" => Act::Ring(w[1].parse().unwrap_or(0)),
            "WRITE" => Act::Write(word(1)),
            v @ ("ASK" | "GIVE") => {
                if !n.here(who(w[1])) {
                    continue;
                }
                Act::Say(verb(v), who(w[1]) as u8 + 1, word(2), 0)
            }
            v => Act::Say(verb(v), 0, word(1), word(2)),
        };
        log.push(act);
        n.act(c, act);
        if n.ending != 0 {
            break;
        }
    }
    log
}

/// Play by the hints alone from a given night. Returns the ending.
fn hinted(c: &Case, mut n: Night) -> Result<u8, String> {
    let mut log = Vec::new();
    for _ in 0..80 {
        n.act(c, Act::Notes);
        // The first page may only be a question. Asked again, it is plain.
        let pages = n.act(c, Act::Notes);
        let hint = pages.first().ok_or("the notebook has no hint")?.text;
        let (_, todo, _) = FOLLOW
            .iter()
            .find(|h| hint.contains(h.0))
            .ok_or_else(|| format!("nobody knows how to follow: {hint}"))?;
        log.extend(follow(c, &mut n, todo).into_iter().map(name));
        if n.ending != 0 {
            return Ok(n.ending);
        }
    }
    Err(format!(
        "the hints go round in a circle: {}",
        log[log.len().saturating_sub(24)..].join(", ")
    ))
}

/// A night spent at random until `turn`.
fn adrift(c: &Case, turn: u8, seed: u64) -> Night {
    let mut dice = Dice((seed + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut n = Night::new(false);
    n.open(c);
    while n.turn() < turn {
        let act = any_act(c, &n, &mut dice);
        if !matches!(act, Act::Write(_)) {
            n.act(c, act);
        }
    }
    n
}

/// How often a night spent at random until a given turn can still be won.
fn rescue(c: &Case, turn: u8, nights: u64, width: usize) -> usize {
    let some = |part: u64| {
        (0..nights)
            .filter(|seed| seed % 4 == part)
            .filter(|seed| {
                let n = adrift(c, turn, *seed);
                // What a narrow search misses, a wide one may find.
                [width, width * 10]
                    .iter()
                    .any(|w| solve(c, &n, *w, &|_, _| false).is_some())
            })
            .count()
    };
    std::thread::scope(|s| {
        let hands: Vec<_> = (0..4).map(|p| s.spawn(move || some(p))).collect();
        hands.into_iter().map(|h| h.join().unwrap_or(0)).sum()
    })
}

/// Winning routes of several kinds, for the truth walk to start from.
pub fn routes(c: &Case) -> Vec<Vec<Act>> {
    let mut start = Night::new(false);
    start.open(c);
    let mut out: Vec<Vec<Act>> = WITHOUT
        .iter()
        .filter_map(|w| solve(c, &start, 200, &|a, _| w.1(a)))
        .map(|r| r.acts)
        .collect();
    // And one that has time for people: a message carried, a candle brought.
    let mut acts = follow(c, &mut start, KINDNESS);
    if let Some(r) = solve(c, &start, 200, &|_, _| false) {
        acts.extend(r.acts);
        out.push(acts);
    }
    out
}
/// The message and the candle, each taken to the one it is for.
#[rustfmt::skip]
const KINDNESS: &[&str] = &[
    "LOOK SEAL", "TAKE SEAL", "FIND MAREN", "ASK MAREN -", "GIVE MAREN SEAL", "FIND ORIN", "ASK ORIN -", "ASK ORIN CANDLE", "FIND EDDA", "ASK EDDA -", "ASK EDDA MAREN",
    "GIVE EDDA CANDLE", "FIND MAREN", "ASK MAREN EDDA", "GO BELFRY", "RING 0", "GO SQUARE", "ASK EDDA MAREN", "ASK MAREN EDDA", "ASK EDDA MAREN", "ASK MAREN PLUMS",
];

pub fn report(wide: bool) -> Result<(), String> {
    let c = Case::new();
    let mut start = Night::new(false);
    start.open(&c);
    let width = if wide { 3000 } else { 600 };
    let mut ways: HashSet<Sources> = HashSet::new();
    for (what, ban) in &WITHOUT {
        let r = solve(&c, &start, width, &|a, _| ban(a))
            .ok_or_else(|| format!("no way to the best ending, {what}"))?;
        println!(
            "  best ending, {what}: {} acts, {} rings, at turn {}",
            r.acts.len(),
            r.rings,
            r.turn
        );
        println!("    {}", print(&r));
        if r.rings == 0 {
            return Err(format!("the best ending came with no ring, {what}"));
        }
        ways.insert(r.sources);
    }
    if solve(&c, &start, width, &|a, _| matches!(a, Act::Ring(_))).is_some() {
        return Err("the best ending can be had without the bell".into());
    }
    println!("  best ending, never ringing: none found");
    // Each page that can give a needed fact must be enough when all the others
    // that give it are taken away.
    for need in &NEEDS[..4] {
        let f = flag(if *need == "WITNESS" { "CONFESS" } else { need });
        let gives = |r: usize| {
            c.rules[r].set.contains(&f)
                || *need == "WITNESS"
                    && (c.rules[r].set.contains(&flag("ORDERED"))
                        || c.rules[r].set.contains(&flag("NOTSTOP")))
        };
        let all: Vec<usize> = (0..c.rules.len()).filter(|r| gives(*r)).collect();
        let (mut alone, mut not) = (0, Vec::new());
        for only in &all {
            match solve(&c, &start, width, &|_, r| {
                r.is_some_and(|r| r != *only && gives(r))
            }) {
                Some(r) => {
                    alone += 1;
                    ways.insert(r.sources);
                }
                None => not.push(c.rules[*only].text),
            }
        }
        println!(
            "  {need}: {alone} of {} pages that give it are each enough for the best ending",
            all.len()
        );
        for t in not {
            println!("    not found with only: {t}");
        }
    }
    println!(
        "  {} different sets of sources among those routes",
        ways.len()
    );
    for (k, what) in HABITS.iter().enumerate() {
        let mut ends = [0; 7];
        for seed in 0..if wide { 2000 } else { 200 } {
            ends[usize::from(habit(&c, k, seed + 1))] += 1;
        }
        println!("  habit, {what}: endings {:?}", &ends[1..]);
        if ends[6] > 0 {
            return Err(format!("{what} is enough to win"));
        }
    }
    // The notebook's hints, followed to the letter, lead to the best ending from
    // the start and help from anywhere else.
    let end = hinted(&c, start.clone())?;
    println!("  following every hint in the notebook from the start: ending {end}");
    if end != 6 {
        return Err("the hints do not lead to the best ending".into());
    }
    let mut ends = [0; 7];
    for seed in 0..if wide { 20_000 } else { 2_000 } {
        ends[usize::from(hinted(&c, adrift(&c, 24, seed))?)] += 1;
    }
    println!(
        "  following every hint after a random start to ten o'clock: endings {:?}",
        &ends[1..]
    );
    for turn in [12, 24, 30, 36, 42] {
        let nights = if wide { 200 } else { 24 };
        println!(
            "  after a random start to turn {turn}: the best ending found in {} of {nights}",
            rescue(&c, turn, nights, 300)
        );
    }
    Ok(())
}
