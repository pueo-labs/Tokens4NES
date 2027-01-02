//! The night without the pictures: the same rules, clock and townsfolk as
//! `game.inc` and `minds.inc`, fast enough to play millions of nights. `check`
//! plays both side by side and compares every saved byte, so what is proved
//! here holds for the cartridge.
use super::story::{
    self, Habit, LAST, LINES, MIDNIGHT, ODD, PEALS, RINGS, Rule, flag, noun, place, verb,
};

/// Layout of the saved night, the same bytes as `st` in `defs.inc`.
pub const TURN: usize = story::FLAG_BYTES;
pub const PLACE: usize = 15;
pub const TALKED: usize = 16;
pub const RUNG: usize = 17;
pub const RINGS_AT: usize = 18;
pub const NP_PLACE: usize = 20;
pub const TRUST: usize = 24;
pub const ALARM: usize = 28;
pub const HOLD: usize = 32;
pub const TOOL: usize = 36;
pub const ARG: usize = 40;
pub const RESULT: usize = 44;
pub const SEEN: usize = 48;
pub const WHEN: usize = 52;
pub const HEARD: usize = 56;
pub const ASKED: usize = 76;
pub const TOLD: usize = 96;
pub const SIZE: usize = 160;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Act {
    /// Verb, person or 0, two nouns or 0.
    Say(u8, u8, u8, u8),
    Go(u8),
    Wait,
    Ring(u8),
    Write(u8),
    Notes,
}

/// A page the player was shown: the text, whether it opened with "again" (1)
/// or "heard" (2), and the night as it stood before the text changed it.
pub struct Shown {
    pub text: &'static str,
    pub prefix: u8,
    pub rule: Option<usize>,
    pub at: Night,
}

pub struct Case {
    pub rules: Vec<Rule>,
    pub habits: Vec<Habit>,
    /// First row for each verb and person or place. Rows are sorted that way.
    first: Vec<Option<usize>>,
    teaches: Vec<Vec<u8>>,
    /// Nouns each person has something to say about.
    pub topics: [[bool; 40]; 4],
    /// The messages the program shows by name.
    pub lines: Vec<(&'static str, &'static str)>,
}

fn spoken(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for w in text.split(|c: char| !c.is_ascii_uppercase()) {
        if let Some(i) = story::NOUNS.iter().position(|n| *n == w)
            && !out.contains(&(i as u8 + 1))
        {
            out.push(i as u8 + 1);
        }
    }
    out
}

/// The order rules are stored in: by verb, then the rows for one person or
/// place, and the rows for anyone last.
pub fn sort(rules: &mut [Rule]) {
    rules.sort_by_key(|r| (r.verb, if r.who == 0 { 8 } else { r.who }));
}

impl Case {
    pub fn new() -> Self {
        Self::with(story::rules(), story::habits(), LINES.to_vec())
    }
    pub fn line(&self, name: &str) -> &'static str {
        self.lines
            .iter()
            .find(|l| l.0 == name)
            .unwrap_or_else(|| panic!("line {name}"))
            .1
    }
    pub fn with(
        mut rules: Vec<Rule>,
        habits: Vec<Habit>,
        lines: Vec<(&'static str, &'static str)>,
    ) -> Self {
        sort(&mut rules);
        let mut first = vec![None; story::VERBS.len() * 8 + 8];
        for (i, r) in rules.iter().enumerate().rev() {
            first[usize::from(r.verb) * 8 - 8 + usize::from(r.who)] = Some(i);
        }
        let teaches = rules.iter().map(|r| spoken(r.text)).collect();
        let mut topics = [[false; 40]; 4];
        for r in rules.iter().filter(|r| r.verb == verb("ASK")) {
            for n in [r.a, r.b].into_iter().filter(|n| *n != 0 && *n != 255) {
                topics[usize::from(r.who) - 1][usize::from(n)] = true;
            }
        }
        Self {
            rules,
            habits,
            first,
            teaches,
            topics,
            lines,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Night {
    pub st: [u8; SIZE],
    pub ending: u8,
}

pub fn person_verb(v: u8) -> bool {
    ["ASK", "SHOW", "GIVE", "ACCUSE", "STOP"]
        .iter()
        .any(|w| verb(w) == v)
}

pub fn line(name: &str) -> &'static str {
    LINES
        .iter()
        .find(|l| l.0 == name)
        .unwrap_or_else(|| panic!("line {name}"))
        .1
}

impl Night {
    pub fn new(before: bool) -> Self {
        let mut n = Self {
            st: [0; SIZE],
            ending: 0,
        };
        for (i, p) in ["HALL", "STOVE", "SLUICE", "SHORE"].iter().enumerate() {
            n.st[NP_PLACE + i] = place(p);
            n.st[SEEN + i] = 255;
            n.st[TRUST + i] = 1;
        }
        n.st[PLACE] = place("BELFRY");
        for w in ["BELL", "NOBODY"].iter().chain(&story::PLACES) {
            n.set(noun(w));
        }
        if before {
            n.set(flag("BEFORE"));
        }
        n
    }
    /// A line from another night is on the stone.
    pub fn carved(mut self) -> Self {
        self.set(flag("CUTLINE"));
        self
    }
    pub fn has(&self, f: u8) -> bool {
        self.st[usize::from(f) / 8] >> (f % 8) & 1 != 0
    }
    pub fn is(&self, f: &str) -> bool {
        self.has(flag(f))
    }
    pub fn set(&mut self, f: u8) {
        self.st[usize::from(f) / 8] |= 1 << (f % 8);
    }
    fn clear(&mut self, f: u8) {
        self.st[usize::from(f) / 8] &= !(1 << (f % 8));
    }
    fn put(&mut self, f: &str, on: bool) {
        if on {
            self.set(flag(f))
        } else {
            self.clear(flag(f))
        }
    }
    pub fn turn(&self) -> u8 {
        self.st[TURN]
    }
    pub fn place(&self) -> u8 {
        self.st[PLACE]
    }
    pub fn rings(&self) -> u8 {
        self.st[RINGS_AT]
    }
    pub fn where_is(&self, who: usize) -> u8 {
        self.st[NP_PLACE + who]
    }
    pub fn here(&self, who: usize) -> bool {
        self.where_is(who) == self.place()
    }
    pub fn told(&self, rule: usize) -> bool {
        self.st[TOLD + rule / 8] >> (rule % 8) & 1 != 0
    }
    fn bit(&self, base: usize, who: usize, n: u8) -> bool {
        self.st[base + who * 5 + usize::from(n) / 8] >> (n % 8) & 1 != 0
    }
    fn mark(&mut self, base: usize, who: usize, n: u8) {
        self.st[base + who * 5 + usize::from(n) / 8] |= 1 << (n % 8);
    }

    // ---- rules ----

    fn nouns_fit(r: &Rule, a: u8, b: u8) -> bool {
        let fit = |w: u8, n: u8| if w == 255 { n != 0 } else { w == n };
        (fit(r.a, a) && fit(r.b, b)) || (fit(r.a, b) && fit(r.b, a))
    }
    /// The first rule that fits: the rows for this person or place, then the
    /// rows for anyone.
    pub fn find(&self, c: &Case, v: u8, who: u8, a: u8, b: u8) -> Option<usize> {
        let slot = if person_verb(v) {
            who
        } else {
            self.place() + 1
        };
        for w in [slot, 0] {
            let Some(at) = c.first[usize::from(v) * 8 - 8 + usize::from(w)] else {
                continue;
            };
            for (i, r) in c.rules.iter().enumerate().skip(at) {
                if r.verb != v || r.who != w {
                    break;
                }
                let here = self.place() + 1;
                let ok = Self::nouns_fit(r, a, b)
                    && r.need.iter().all(|f| *f == 0 || self.has(*f))
                    && r.not.iter().all(|f| *f == 0 || !self.has(*f))
                    && (r.at == 0
                        || if r.at & 0x80 != 0 {
                            r.at & 0x7F != here
                        } else {
                            r.at == here
                        })
                    && self.turn() >= r.from
                    && self.turn() < r.until
                    && !(r.act == story::ACT_ONCE && self.told(i))
                    && (r.trust == 0 || self.st[TRUST + usize::from(who) - 1] >= r.trust);
                if ok {
                    return Some(i);
                }
            }
            if slot == 0 {
                break;
            }
        }
        None
    }

    // ---- townsfolk ----

    fn fresh_news(&self, x: usize, y: usize) -> Option<(usize, u8)> {
        (0..5).find_map(|i| {
            let news = self.st[HEARD + x * 5 + i] & !self.st[HEARD + y * 5 + i];
            (news != 0).then_some((i, news))
        })
    }
    fn check(&self, who: usize, tool: u8, arg: &mut u8) -> bool {
        match story::TOOLS[usize::from(tool)] {
            "STAY" => true,
            "WALK" | "GATHER" => *arg < 7,
            "TELL" => match (0..4).find(|y| {
                *y != who
                    && self.where_is(*y) == self.where_is(who)
                    && self.fresh_news(who, *y).is_some()
            }) {
                Some(y) => {
                    *arg = y as u8;
                    true
                }
                None => false,
            },
            "SNATCH" => self.where_is(who) == place("BELFRY") && !self.is("SEALGONE"),
            "HIDE" => self.where_is(who) == place("HALL") && !self.is("HAVEKEY"),
            _ => self.where_is(who) == place("YARD") && self.is("GAVECANDLE"),
        }
    }
    fn mind(&mut self, c: &Case, who: usize, events: &mut Vec<&'static str>) {
        let (mut tool, mut arg, mut result) = (0u8, 0u8, 0u8);
        if self.st[HOLD + who] != 0 {
            self.st[HOLD + who] -= 1;
            result = 1;
        } else {
            for h in &c.habits {
                let fits = usize::from(h.who) == who
                    && (h.at == 255 || h.at == self.where_is(who))
                    && self.turn() >= h.from
                    && self.turn() < h.until
                    && (h.need == 0 || self.has(h.need))
                    && (h.not == 0 || !self.has(h.not))
                    && self.st[ALARM + who] >= h.alarm;
                if !fits {
                    continue;
                }
                (tool, arg) = (h.tool, h.arg);
                let walks = ["WALK", "GATHER"].contains(&story::TOOLS[usize::from(tool)]);
                if walks && arg == self.where_is(who) {
                    tool = 0;
                }
                if self.check(who, tool, &mut arg) {
                    self.deed(who, tool, arg, events);
                    break;
                }
                // What is left when every proposal is refused is staying put.
                (tool, arg) = (0, 0);
            }
        }
        self.st[RESULT + who] = result;
        self.st[TOOL + who] = tool;
        self.st[ARG + who] = arg;
    }
    fn deed(&mut self, who: usize, tool: u8, arg: u8, events: &mut Vec<&'static str>) {
        let here = self.here(who);
        let mut seen = |l: &'static str| {
            if here {
                events.push(l);
            }
        };
        match story::TOOLS[usize::from(tool)] {
            "WALK" | "GATHER" => self.st[NP_PLACE + who] = arg,
            "TELL" => {
                let y = usize::from(arg);
                if let Some((i, news)) = self.fresh_news(who, y) {
                    self.st[HEARD + y * 5 + i] |= news;
                }
                let (from, to) = (self.st[TRUST + who], self.st[TRUST + y]);
                if from == 0 {
                    self.st[TRUST + y] = to.saturating_sub(1);
                } else if from >= 4 && to < 6 {
                    self.st[TRUST + y] += 1;
                }
                if here && !self.is("GOSSIPED") {
                    seen("GOSSIP");
                    self.set(flag("GOSSIPED"));
                }
            }
            "SNATCH" => {
                self.set(flag("SEALGONE"));
                self.st[ALARM + who] = self.st[ALARM + who].saturating_sub(2);
                seen("SNATCH");
            }
            "HIDE" => {
                self.set(flag("NOMINUTES"));
                seen("BURN");
            }
            "KINDLE" => {
                self.set(flag("LITSTONE"));
                seen("KINDLE");
            }
            _ => {}
        }
    }
    /// Flags that only say how things stand now.
    fn derive(&mut self) {
        for (f, who, home) in [
            ("OUT_M", 0, "HALL"),
            ("OUT_O", 1, "STOVE"),
            ("OUT_S", 2, "SLUICE"),
            ("OUT_E", 3, "SHORE"),
        ] {
            self.put(f, self.where_is(who) != place(home));
        }
        self.put("PAIR", self.where_is(0) == self.where_is(3));
        // Others are here, and one of those who knows is among them. What is
        // said before the bell has called is only talk.
        let crowd = (0..4).filter(|w| self.here(*w)).count() > 1 && (self.here(0) || self.here(2));
        self.put("CROWD", crowd && self.rings() > 0);
        self.put("HUSH", crowd && self.rings() == 0);
    }
    fn minds(&mut self, c: &Case, events: &mut Vec<&'static str>) {
        if self.turn() >= self.st[RUNG] {
            for p in &PEALS {
                self.clear(flag(p.live));
            }
        }
        self.put("R_LAST", self.turn() + 1 >= self.st[RUNG]);
        for who in 0..4 {
            self.mind(c, who, events);
        }
        self.derive();
    }
    /// Returns true when the clock struck.
    fn pass(&mut self, c: &Case, turns: u8, events: &mut Vec<&'static str>) -> bool {
        for _ in 0..turns {
            self.st[TURN] += 1;
            self.minds(c, events);
            if self.turn() >= LAST {
                break;
            }
            if self.turn().is_multiple_of(12) {
                return true;
            }
            // Waiting stops when something happens in the room.
            if !events.is_empty() {
                break;
            }
        }
        false
    }
    fn mark_seen(&mut self, at: u8) {
        for who in 0..4 {
            if self.where_is(who) == at {
                self.st[SEEN + who] = at;
                self.st[WHEN + who] = self.turn();
            }
        }
    }

    // ---- what the player does ----

    fn show(&mut self, c: &Case, out: &mut Vec<Shown>, name: &str) {
        let text = c.line(name);
        out.push(Shown {
            text,
            prefix: 0,
            rule: None,
            at: self.clone(),
        });
        for n in spoken(text) {
            self.set(n);
        }
    }
    fn tell(&mut self, c: &Case, out: &mut Vec<Shown>, i: usize, prefix: u8) {
        out.push(Shown {
            text: c.rules[i].text,
            prefix,
            rule: Some(i),
            at: self.clone(),
        });
        for n in &c.teaches[i] {
            self.set(*n);
        }
    }
    /// They heard it, and the player now knows who they are.
    fn hear(&mut self, who: u8, a: u8, b: u8) {
        self.set(flag("MET_M") + who - 1);
        self.set(who);
        for n in [a, b].into_iter().filter(|n| *n != 0) {
            self.set(n);
            self.mark(HEARD, usize::from(who) - 1, n);
            self.mark(ASKED, usize::from(who) - 1, n);
        }
    }
    fn settle(&mut self, c: &Case, out: &mut Vec<Shown>, events: &[&'static str], struck: bool) {
        self.mark_seen(self.place());
        for e in events {
            self.show(c, out, e);
        }
        if struck {
            self.toll(c, out);
        }
        if self.turn() >= LAST && self.ending == 0 {
            self.ending = 1;
        }
        self.put(
            "WITNESS",
            self.is("CONFESS") || self.is("ORDERED") || self.is("NOTSTOP"),
        );
        // Whoever has the name from Edda knows whose sister it was.
        if self.is("TRUENAME") {
            self.set(flag("SISTER"));
        }
        if self.ending != 0 {
            return;
        }
        if !self.is("EARLY") && self.is("EIGHT") && self.is("TOLDNINE") {
            self.sum(c, out);
        }
        if !self.has(noun("BOTH")) && self.is("SAYSRANG") && self.is("SAYSSTOP") {
            self.show(c, out, "LEARN_BOTH");
        }
    }
    /// Two times that do not agree, from wherever they came.
    fn sum(&mut self, c: &Case, out: &mut Vec<Shown>) {
        self.show(c, out, "SUM");
        self.set(flag("EARLY"));
    }
    fn vision(&mut self, c: &Case, out: &mut Vec<Shown>) {
        self.show(
            c,
            out,
            if self.is("LAMP") {
                "VISION_AGAIN"
            } else {
                "VISION"
            },
        );
        self.set(flag("LAMP"));
        self.set(flag("K_HOME"));
    }
    fn toll(&mut self, c: &Case, out: &mut Vec<Shown>) {
        let shore = self.place() == place("SHORE");
        if shore {
            self.vision(c, out);
        }
        if self.turn() >= MIDNIGHT {
            self.show(c, out, "TOLL_MIDNIGHT");
        } else if !shore {
            let first = if self.place() == place("BELFRY") {
                "TOLL_BELFRY"
            } else {
                "TOLL"
            };
            self.show(
                c,
                out,
                if self.is("K_HOME") {
                    "TOLL_AGAIN"
                } else {
                    first
                },
            );
        }
        self.set(flag("K_HOME"));
    }
    fn look_round(&mut self, c: &Case, out: &mut Vec<Shown>) {
        if let Some(i) = self.find(c, verb("LOOK"), 0, 0, 0)
            && !self.told(i)
        {
            self.st[TOLD + i / 8] |= 1 << (i % 8);
            self.tell(c, out, i, 0);
        }
    }
    /// What the player sees when a night begins.
    pub fn open(&mut self, c: &Case) -> Vec<Shown> {
        let mut out = Vec::new();
        self.show(c, &mut out, "INTRO1");
        self.mark_seen(self.place());
        self.look_round(c, &mut out);
        out
    }

    pub fn act(&mut self, c: &Case, act: Act) -> Vec<Shown> {
        let mut out = Vec::new();
        let mut events = Vec::new();
        match act {
            Act::Say(v, who, a, b) => {
                if v == verb("LOOK") && (1..=4).contains(&a) && b == 0 {
                    // A look at a person, if they are here to be looked at.
                    let name = if self.here(usize::from(a) - 1) {
                        ["LOOK_M", "LOOK_O", "LOOK_S", "LOOK_E"][usize::from(a) - 1]
                    } else {
                        "NOT_HERE"
                    };
                    self.show(c, &mut out, name);
                    return out;
                }
                let mut fit = self.find(c, v, who, a, b);
                if fit.is_none() && b != 0 {
                    // Nothing for the pair: try each word alone. Both words
                    // were still asked about, and both are remembered.
                    fit = self.find(c, v, who, a, 0);
                    if fit.is_some() {
                        return self.answer(c, v, who, (a, b), a, fit, out);
                    }
                    fit = self.find(c, v, who, b, 0);
                    return self.answer(c, v, who, (a, b), b, fit, out);
                }
                return self.answer(c, v, who, (a, b), a, fit, out);
            }
            Act::Go(p) => {
                self.st[PLACE] = p;
                let struck = self.pass(c, 1, &mut events);
                self.mark_seen(p);
                self.look_round(c, &mut out);
                self.settle(c, &mut out, &[], struck);
                // The hour goes on ringing for one more turn, and midnight for good.
                // While the peal for home is answered the water is open too.
                let t = self.turn();
                if !struck
                    && p == place("SHORE")
                    && self.ending == 0
                    && (t >= MIDNIGHT || t > 12 && t % 12 == 1 || self.is("R_HOME"))
                {
                    self.vision(c, &mut out);
                }
            }
            Act::Wait => {
                let late = self.turn() >= MIDNIGHT;
                self.show(c, &mut out, if late { "WAIT_LATE" } else { "WAITED" });
                let struck = self.pass(c, if late { 1 } else { 3 }, &mut events);
                self.settle(c, &mut out, &events, struck);
            }
            Act::Ring(k) => self.ring(c, usize::from(k), &mut out),
            Act::Write(n) => self.write(c, n, &mut out),
            Act::Notes => {
                if let Some(i) = self.find(c, verb("NUDGE"), 0, 0, 0) {
                    self.tell(c, &mut out, i, 0);
                    self.st[TOLD + i / 8] |= 1 << (i % 8);
                }
            }
        }
        out
    }
    #[allow(clippy::too_many_arguments)]
    fn answer(
        &mut self,
        c: &Case,
        v: u8,
        who: u8,
        (a, b): (u8, u8),
        on: u8,
        fit: Option<usize>,
        mut out: Vec<Shown>,
    ) -> Vec<Shown> {
        let person = person_verb(v);
        if person {
            self.st[TALKED] = who;
        }
        let Some(i) = fit else {
            if person && v == verb("ASK") {
                self.hear(who, a, b);
                out.push(Shown {
                    text: story::SHRUGS[usize::from(who) - 1][0],
                    prefix: 0,
                    rule: None,
                    at: self.clone(),
                });
            } else {
                self.show(c, &mut out, "NOTHING");
            }
            return out;
        };
        let r = &c.rules[i];
        let (mut cost, mut gain, mut prefix) = (r.cost, r.gain, 0);
        let told = self.told(i);
        if told {
            (cost, gain, prefix) = (0, 0, 1);
        } else {
            self.st[TOLD + i / 8] |= 1 << (i % 8);
            if person
                && on != 0
                && self.bit(HEARD, usize::from(who) - 1, on)
                && !self.bit(ASKED, usize::from(who) - 1, on)
            {
                prefix = 2;
            }
        }
        let mut overheard = false;
        for f in r.set.into_iter().rev().filter(|f| *f != 0) {
            self.set(f);
            // Owned to in company, in words that do not say so themselves.
            if self.is("CROWD")
                && !self.is("ALOUD")
                && ["CONFESS", "ORDERED", "NOTSTOP"]
                    .iter()
                    .any(|w| flag(w) == f)
            {
                self.set(flag("ALOUD"));
                overheard = true;
            }
        }
        if person {
            self.hear(who, a, b);
            let t = &mut self.st[TRUST + usize::from(who) - 1];
            *t = (*t as i8 + gain).clamp(0, 9) as u8;
        }
        if r.act == story::ACT_HOLD {
            self.st[HOLD + usize::from(who) - 1] = 6;
        }
        if !told {
            let w = usize::from(who).wrapping_sub(1);
            match r.act {
                story::ACT_ALARM => self.st[ALARM + w] += 1,
                story::ACT_SCORN => {
                    self.st[TRUST + w] = 0;
                    self.st[ALARM + w] += 2;
                    self.chill();
                }
                story::ACT_GIVEN => self.clear(r.need[0]),
                _ => {}
            }
        }
        // A page is written from the night as the rule found it and left it.
        self.tell(c, &mut out, i, prefix);
        if overheard {
            self.show(c, &mut out, "OVERHEARD");
        }
        let mut events = Vec::new();
        let struck = self.pass(c, cost, &mut events);
        self.settle(c, &mut out, &events, struck);
        if v == verb("LOOK") && a == 0 && b == 0 {
            let name = if self.people_here().is_empty() {
                "ALONE"
            } else {
                "WITH"
            };
            self.show(c, &mut out, name);
        }
        out
    }
    /// The pages of the ending this night has come to.
    pub fn close(&self, c: &Case) -> Vec<Shown> {
        let mut out = Vec::new();
        let names: Vec<&str> = match self.ending {
            1 => vec!["END1"],
            2 => vec!["END2"],
            3 => vec!["END3"],
            4 => vec!["END4"],
            5 => vec!["END5"],
            _ => {
                let street = if self.is("MENDED") { "END6M" } else { "END6B" };
                let did = story::DID
                    .iter()
                    .filter(|d| self.found(c, d.1))
                    .map(|d| d.0);
                ["END6", "END6A", street]
                    .into_iter()
                    .chain(did)
                    .chain(["END6N", "END6C", "END6R", "END6D", "END6E"])
                    .collect()
            }
        };
        for name in names {
            self.clone().show(c, &mut out, name);
        }
        out
    }
    /// A sign of something done: a flag, or else the start of a page that was
    /// read.
    pub fn found(&self, c: &Case, sign: &str) -> bool {
        c.rules
            .iter()
            .position(|r| r.text.starts_with(sign))
            .map_or_else(|| self.is(sign), |r| self.told(r))
    }
    fn chill(&mut self) {
        for w in 0..4 {
            self.st[TRUST + w] = self.st[TRUST + w].saturating_sub(1);
        }
    }
    fn ring(&mut self, c: &Case, k: usize, out: &mut Vec<Shown>) {
        if self.place() != place("BELFRY") {
            return self.show(c, out, "RING_WHERE");
        }
        if self.rings() >= RINGS {
            return self.show(c, out, "RING_SPENT");
        }
        let beside = self.here(3);
        self.st[RINGS_AT] += 1;
        // The bell outranks a promise to stay where you are.
        self.st[HOLD..HOLD + 4].fill(0);
        if self.rings() == RINGS {
            self.set(flag("SPENT"));
        }
        let p = &PEALS[k];
        for q in &PEALS {
            self.clear(flag(q.live));
        }
        if !p.known.is_empty() {
            self.set(flag(p.known));
        }
        let twice = p.live == "R_FLOOD" && self.is("CRIED");
        if twice {
            self.st[RUNG] = 0;
        } else {
            self.set(flag(p.live));
            self.st[RUNG] = self.turn() + 1 + p.hold;
        }
        match p.live {
            "R_FLOOD" if !twice => {
                self.set(flag("CRIED"));
                self.chill();
            }
            "R_HOME" => self.set(flag("RANGHOME")),
            "R_ODD" => self.st[ALARM] += 1,
            _ => {}
        }
        let mut events = Vec::new();
        let struck = self.pass(c, 1, &mut events);
        if twice {
            self.show(c, out, "RANG_TWICE");
        } else if k == ODD {
            self.show(c, out, "RANG4");
        } else {
            let to = place(p.to);
            if k == 3 {
                let came = self.where_is(3) == place("BELFRY");
                let name = match (came, beside) {
                    (true, true) => "RANG3_HERE",
                    (true, false) => "RANG3",
                    _ => "RANG3_ALONE",
                };
                self.show(c, out, name);
            } else if (0..4).any(|w| self.where_is(w) == to) {
                self.mark_seen(to);
                self.show(c, out, ["RANG0", "RANG1", "RANG2"][k]);
            } else {
                self.show(c, out, "RANG_ALONE");
            }
        }
        self.settle(c, out, &events, struck);
    }
    fn write(&mut self, c: &Case, n: u8, out: &mut Vec<Shown>) {
        if self.place() != place("HALL") {
            return self.show(c, out, "WRITE_WHERE");
        }
        let end = match n {
            1..=4 => 3,
            n if n == noun("ILSA") => {
                if !self.is("TRUENAME") {
                    return self.show(c, out, "WRITE_GUESS");
                }
                // What the player has read counts, laid side by side or not.
                let nine = self.is("NINE") || self.is("LASTCART") || self.is("TOLDNINE");
                if !self.is("EARLY") && self.is("EIGHT") && nine {
                    self.sum(c, out);
                }
                let hours = match (self.is("EIGHT"), nine) {
                    (true, _) => "WANT_NINE",
                    (false, true) => "WANT_EIGHT",
                    (false, false) => "WANT_HOURS",
                };
                let want = [
                    ("EARLY", hours),
                    ("WITNESS", "WANT_WITNESS"),
                    ("ALOUD", "WANT_ALOUD"),
                    ("LAMP", "WANT_LAMP"),
                ];
                match want.iter().find(|w| !self.is(w.0)) {
                    Some(w) => {
                        self.show(c, out, w.1);
                        5
                    }
                    None => 6,
                }
            }
            n if n == noun("NOBODY") => 2,
            n if n == noun("BOTH") => match (self.is("SAYSRANG"), self.is("SAYSSTOP")) {
                (true, true) => 4,
                (true, false) => return self.show(c, out, "WANT_MAREN"),
                (false, true) => return self.show(c, out, "WANT_ORIN"),
                _ => return self.show(c, out, "WRITE_BOTH"),
            },
            _ => return self.show(c, out, "WRITE_WHO"),
        };
        self.show(c, out, "SURE");
        self.ending = end;
    }

    // ---- what the lists offer ----

    pub fn people_here(&self) -> Vec<u8> {
        (0..4)
            .filter(|w| self.here(*w))
            .map(|w| w as u8 + 1)
            .collect()
    }
    /// Topics in the word list for one listener.
    pub fn topics(&self, c: &Case, who: u8) -> Vec<u8> {
        (1..=story::NOUNS.len() as u8)
            .filter(|n| {
                story::class(story::NOUNS[usize::from(*n) - 1]) & 1 != 0
                    && *n != who
                    && self.has(*n)
                    && c.topics[usize::from(who) - 1][usize::from(*n)]
            })
            .collect()
    }
    pub fn clues(&self) -> Vec<u8> {
        (1..=story::NOUNS.len() as u8)
            .filter(|n| story::class(story::NOUNS[usize::from(*n) - 1]) & 2 != 0 && self.has(*n))
            .collect()
    }
    pub fn things(&self) -> Vec<u8> {
        story::THINGS[usize::from(self.place())]
            .iter()
            .map(|w| noun(w))
            .collect()
    }
    pub fn items(&self) -> Vec<u8> {
        story::ITEMS
            .iter()
            .filter(|i| self.is(i.1))
            .map(|i| noun(i.0))
            .collect()
    }
    /// Everything the lists let the player do now. Typed extras are not here.
    pub fn choices(&self, c: &Case) -> Vec<Act> {
        let v = |w: &str| verb(w);
        let mut out = Vec::new();
        out.push(Act::Say(v("LOOK"), 0, 0, 0));
        out.extend(self.things().iter().map(|n| Act::Say(v("LOOK"), 0, *n, 0)));
        out.extend(self.things().iter().map(|n| Act::Say(v("TAKE"), 0, *n, 0)));
        for p in self.people_here() {
            let t = self.topics(c, p);
            out.push(Act::Say(v("ASK"), p, 0, 0));
            for (i, a) in t.iter().enumerate() {
                out.push(Act::Say(v("ASK"), p, *a, 0));
                out.extend(t[i + 1..].iter().map(|b| Act::Say(v("ASK"), p, *a, *b)));
            }
            for n in self.items() {
                out.push(Act::Say(v("SHOW"), p, n, 0));
                out.push(Act::Say(v("GIVE"), p, n, 0));
            }
            out.push(Act::Say(v("ACCUSE"), p, 0, 0));
            out.push(Act::Say(v("STOP"), p, 0, 0));
        }
        let t = self.clues();
        for (i, a) in t.iter().enumerate() {
            out.extend(t[i + 1..].iter().map(|b| Act::Say(v("THINK"), 0, *a, *b)));
        }
        out.extend((0..7).filter(|p| *p != self.place()).map(Act::Go));
        out.push(Act::Wait);
        out.push(Act::Notes);
        if self.place() == place("BELFRY") && self.rings() < RINGS {
            out.extend((0..PEALS.len() as u8).map(Act::Ring));
        }
        if self.place() == place("HALL") {
            out.extend(
                [1, 2, 3, 4, noun("ILSA"), noun("NOBODY"), noun("BOTH")]
                    .into_iter()
                    .filter(|n| self.has(*n))
                    .map(Act::Write),
            );
        }
        out
    }
}

/// The name of an act, in the words of a route.
pub fn name(act: Act) -> String {
    let n = |i: u8| {
        if i == 0 {
            "-"
        } else {
            story::NOUNS[usize::from(i) - 1]
        }
    };
    match act {
        Act::Say(v, who, a, b) => {
            let mut s = story::VERBS[usize::from(v) - 1].to_string();
            if who != 0 {
                s += &format!(" {}", n(who));
            }
            s += &format!(" {}", n(a));
            if b != 0 {
                s += &format!(" {}", n(b));
            }
            s
        }
        Act::Go(p) => format!("GO {}", story::PLACES[usize::from(p)]),
        Act::Wait => "WAIT".into(),
        Act::Ring(k) => format!(
            "RING {}",
            if usize::from(k) == ODD {
                "ODD"
            } else {
                PEALS[usize::from(k)].name
            }
        ),
        Act::Write(w) => format!("WRITE {}", n(w)),
        Act::Notes => "NOTES".into(),
    }
}
