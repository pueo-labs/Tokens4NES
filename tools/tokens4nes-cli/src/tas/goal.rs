//! Goal predicates over machine state.
//!
//! A goal is clauses joined by `&`; all must hold at the end of a frame:
//!
//! | Clause | Holds when |
//! | --- | --- |
//! | `text:WORDS` | the first nametable's visible text contains `WORDS` |
//! | `!text:WORDS` | it does not |
//! | `ram:ADDR<op>VALUE` | CPU RAM byte `ADDR` ($0000-$07FF) compares true |
//! | `prg:ADDR<op>VALUE` | PRG-RAM byte at flat offset `ADDR` compares true |
//! | `prgtext:ADDR=TEXT` | PRG-RAM starting at `ADDR` holds the ASCII bytes `TEXT` |
//! | `notokens` | the cartridge has emitted no model token since power-on |
//! | `nmi<=CYCLES` | no NMI handler has run longer than `CYCLES` since power-on |
//! | `nocancel` | the kit runtime has not cancelled a model job since power-on |
//! | `never(C1,C2,...)` | on no frame so far have the state clauses `C1`, `C2`, ... all held at once |
//!
//! `<op>` is one of `==`, `!=`, `>=`, `<=`, `>`, `<`. Numbers are decimal, or hex
//! with a `0x` or `$` prefix. `notokens`, `nmi<=` and `nocancel` are path
//! constraints: the machine keeps them since power-on, so checking them at the
//! goal frame covers the whole run. `never(...)` is a rule about every frame:
//! search drops a branch on the frame that breaks one, and movie record and
//! verify replay every frame and name the first broken rule.

use crate::nes_emu::machine::Machine;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Eq,
    Ne,
    Ge,
    Le,
    Gt,
    Lt,
}

impl Op {
    fn holds(self, a: u32, b: u32) -> bool {
        match self {
            Op::Eq => a == b,
            Op::Ne => a != b,
            Op::Ge => a >= b,
            Op::Le => a <= b,
            Op::Gt => a > b,
            Op::Lt => a < b,
        }
    }
    fn text(self) -> &'static str {
        match self {
            Op::Eq => "==",
            Op::Ne => "!=",
            Op::Ge => ">=",
            Op::Le => "<=",
            Op::Gt => ">",
            Op::Lt => "<",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Clause {
    Text(String, bool),
    Ram(u16, Op, u8),
    Prg(u16, Op, u8),
    PrgText(u16, Vec<u8>),
    NoTokens,
    NmiAtMost(u64),
    NoCancel,
    /// State clauses that must never all hold at the end of a frame.
    Never(Vec<Clause>),
}

impl Clause {
    /// A clause about the current frame's state, as opposed to a path constraint or rule.
    fn is_state(&self) -> bool {
        matches!(self, Clause::Text(..) | Clause::Ram(..) | Clause::Prg(..) | Clause::PrgText(..))
    }

    fn spec(&self) -> String {
        Goal { clauses: vec![self.clone()] }.spec()
    }
}

/// Where [`Goal::state_holds`] reads memory: another emulator, for example.
pub trait StateSource {
    fn ram(&mut self, addr: u16) -> Result<u8, String>;
    /// PRG-RAM at a flat offset.
    fn prg(&mut self, offset: u16) -> Result<u8, String>;
    /// The first nametable's 960 tile bytes as text, as [`Machine::screen_text`] gives it.
    fn text(&mut self) -> Result<String, String>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Goal {
    pub clauses: Vec<Clause>,
}

pub fn parse_number(s: &str) -> Result<u32, String> {
    let s = s.trim();
    let (digits, radix) = if let Some(h) = s.strip_prefix("0x").or_else(|| s.strip_prefix('$')) {
        (h, 16)
    } else {
        (s, 10)
    };
    u32::from_str_radix(digits, radix).map_err(|_| format!("bad number '{s}'"))
}

fn split_op(s: &str) -> Result<(&str, Op, &str), String> {
    for (tok, op) in [("==", Op::Eq), ("!=", Op::Ne), (">=", Op::Ge), ("<=", Op::Le), (">", Op::Gt), ("<", Op::Lt)] {
        if let Some(i) = s.find(tok) {
            return Ok((&s[..i], op, &s[i + tok.len()..]));
        }
    }
    Err(format!("'{s}' needs a comparison (==, !=, >=, <=, >, <)"))
}

impl Goal {
    pub fn parse(spec: &str) -> Result<Goal, String> {
        let mut clauses = Vec::new();
        for raw in spec.split('&') {
            let c = raw.trim();
            if c.is_empty() {
                continue;
            }
            let clause = if c == "nocancel" {
                Clause::NoCancel
            } else if let Some(inner) = c.strip_prefix("never(").and_then(|r| r.strip_suffix(')')) {
                let inner = Goal::parse(&inner.replace(',', "&"))?;
                if inner.clauses.iter().any(|c| !c.is_state()) {
                    return Err(format!("'{c}': never() takes state clauses only"));
                }
                Clause::Never(inner.clauses)
            } else if let Some(t) = c.strip_prefix("!text:") {
                Clause::Text(t.to_string(), false)
            } else if let Some(t) = c.strip_prefix("text:") {
                Clause::Text(t.to_string(), true)
            } else if let Some(rest) = c.strip_prefix("prgtext:") {
                let (addr, text) = rest.split_once('=').ok_or("prgtext needs ADDR=TEXT")?;
                Clause::PrgText(parse_number(addr)? as u16, text.as_bytes().to_vec())
            } else if c == "notokens" {
                Clause::NoTokens
            } else if let Some(n) = c.strip_prefix("nmi<=") {
                Clause::NmiAtMost(u64::from(parse_number(n)?))
            } else if let Some(rest) = c.strip_prefix("ram:").or_else(|| c.strip_prefix("prg:")) {
                let (addr, op, value) = split_op(rest)?;
                let addr = parse_number(addr)?;
                let value = parse_number(value)?;
                if value > 255 {
                    return Err(format!("'{c}': byte value above 255"));
                }
                if c.starts_with("ram:") {
                    if addr > 0x7FF {
                        return Err(format!("'{c}': CPU RAM ends at $07FF"));
                    }
                    Clause::Ram(addr as u16, op, value as u8)
                } else {
                    if addr > 0x7FFF {
                        return Err(format!("'{c}': PRG-RAM offsets end at $7FFF"));
                    }
                    Clause::Prg(addr as u16, op, value as u8)
                }
            } else {
                return Err(format!("unknown goal clause '{c}'"));
            };
            clauses.push(clause);
        }
        if clauses.is_empty() {
            return Err("empty goal".into());
        }
        Ok(Goal { clauses })
    }

    pub fn spec(&self) -> String {
        self.clauses
            .iter()
            .map(|c| match c {
                Clause::Text(t, true) => format!("text:{t}"),
                Clause::Text(t, false) => format!("!text:{t}"),
                Clause::Ram(a, op, v) => format!("ram:0x{a:03X}{}{v}", op.text()),
                Clause::Prg(a, op, v) => format!("prg:0x{a:04X}{}{v}", op.text()),
                Clause::PrgText(a, t) => format!("prgtext:0x{a:04X}={}", String::from_utf8_lossy(t)),
                Clause::NoTokens => "notokens".into(),
                Clause::NmiAtMost(n) => format!("nmi<={n}"),
                Clause::NoCancel => "nocancel".into(),
                Clause::Never(cs) => format!("never({})", Goal { clauses: cs.clone() }.spec().replace('&', ",")),
            })
            .collect::<Vec<_>>()
            .join("&")
    }

    fn clause_holds(c: &Clause, m: &Machine, text: &mut Option<String>) -> bool {
        match c {
            Clause::Text(t, want) => text.get_or_insert_with(|| m.screen_text()).contains(t.as_str()) == *want,
            Clause::Ram(a, op, v) => op.holds(u32::from(m.ram()[usize::from(*a)]), u32::from(*v)),
            Clause::Prg(a, op, v) => op.holds(u32::from(m.prg_ram()[usize::from(*a)]), u32::from(*v)),
            Clause::PrgText(a, t) => m.prg_ram().get(usize::from(*a)..usize::from(*a) + t.len()) == Some(t.as_slice()),
            Clause::NoTokens => m.tokens_emitted() == 0,
            Clause::NmiAtMost(n) => m.max_nmi_cycles() <= *n,
            Clause::NoCancel => !m.saw_cancel(),
            Clause::Never(cs) => {
                let mut inner = None;
                !cs.iter().all(|c| Self::clause_holds(c, m, &mut inner))
            }
        }
    }

    /// State clauses only, read through `src`. Path constraints (`notokens`, `nmi<=`)
    /// need this emulator's harness and are skipped; [`Goal::path_clauses`] lists them.
    pub fn state_holds(&self, src: &mut dyn StateSource) -> Result<bool, String> {
        let mut text: Option<String> = None;
        for c in &self.clauses {
            let ok = match c {
                Clause::Text(t, want) => {
                    if text.is_none() {
                        text = Some(src.text()?);
                    }
                    text.as_deref().is_some_and(|s| s.contains(t.as_str())) == *want
                }
                Clause::Ram(a, op, v) => op.holds(u32::from(src.ram(*a)?), u32::from(*v)),
                Clause::Prg(a, op, v) => op.holds(u32::from(src.prg(*a)?), u32::from(*v)),
                Clause::PrgText(a, t) => {
                    let mut all = true;
                    for (i, b) in t.iter().enumerate() {
                        all &= src.prg(*a + i as u16)? == *b;
                    }
                    all
                }
                Clause::NoTokens | Clause::NmiAtMost(_) | Clause::NoCancel | Clause::Never(_) => true,
            };
            if !ok {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub fn path_clauses(&self) -> Vec<String> {
        let only = Goal { clauses: self.clauses.iter().filter(|c| matches!(c, Clause::NoTokens | Clause::NmiAtMost(_) | Clause::NoCancel)).cloned().collect() };
        if only.clauses.is_empty() { Vec::new() } else { only.spec().split('&').map(str::to_string).collect() }
    }

    pub fn holds(&self, m: &Machine) -> bool {
        let mut text = None;
        self.clauses.iter().all(|c| Self::clause_holds(c, m, &mut text))
    }

    /// The first path constraint or rule broken at this frame, as its spec. A broken
    /// path constraint stays broken, and a run that broke a rule on any frame is
    /// out, so callers check this after every frame.
    pub fn broken(&self, m: &Machine) -> Option<String> {
        let mut text = None;
        self.clauses.iter().find(|c| !c.is_state() && !Self::clause_holds(c, m, &mut text)).map(Clause::spec)
    }

    /// A path constraint or rule is broken: this run can never count.
    pub fn dead(&self, m: &Machine) -> bool {
        self.broken(m).is_some()
    }

    /// The first `never(...)` rule broken now, read through another emulator's state.
    pub fn state_rule_broken(&self, src: &mut dyn StateSource) -> Result<Option<String>, String> {
        for c in &self.clauses {
            if let Clause::Never(cs) = c
                && (Goal { clauses: cs.clone() }).state_holds(src)?
            {
                return Ok(Some(c.spec()));
            }
        }
        Ok(None)
    }

    /// Fraction of state clauses that hold, with partial credit for numeric
    /// `>=`/`>` clauses below their target. A search heuristic, never a verdict.
    /// The RAM and PRG-RAM bytes this goal and its rules read, in clause order.
    /// Search folds them into its novelty cells, so a state one step nearer the
    /// goal is always a new cell.
    pub fn state_bytes(&self, m: &Machine) -> Vec<u8> {
        fn walk(cs: &[Clause], m: &Machine, out: &mut Vec<u8>) {
            for c in cs {
                match c {
                    Clause::Ram(a, ..) => out.push(m.ram()[usize::from(*a)]),
                    Clause::Prg(a, ..) => out.push(m.prg_ram().get(usize::from(*a)).copied().unwrap_or(0)),
                    Clause::Never(inner) => walk(inner, m, out),
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.clauses, m, &mut out);
        out
    }

    /// Go-Explore's level: progress over the goal's RAM and PRG-RAM byte clauses
    /// only, 0 when it has none. Text clauses are left out: a screen can show
    /// part of an ending without the game being nearer to it, and a save header
    /// can be written by a failed run as well as a finished one.
    pub fn level(&self, m: &Machine) -> f64 {
        let bytes = Goal { clauses: self.clauses.iter().filter(|c| matches!(c, Clause::Ram(..) | Clause::Prg(..))).cloned().collect() };
        bytes.progress(m)
    }

    pub fn progress(&self, m: &Machine) -> f64 {
        let mut text = None;
        let (mut got, mut n) = (0.0, 0.0);
        for c in &self.clauses {
            if !c.is_state() {
                continue;
            }
            n += 1.0;
            got += if Self::clause_holds(c, m, &mut text) {
                1.0
            } else {
                // Partial credit: a counter on its way up, or some bits of a mask.
                let partial = |x: u8, op: &Op, v: u8| match op {
                    Op::Ge | Op::Gt if v > 0 => 0.5 * f64::from(x.min(v)) / f64::from(v),
                    Op::Eq if v > 1 && (v & v.wrapping_add(1)) == 0 && x & !v == 0 => 0.5 * f64::from(x.count_ones()) / f64::from(v.count_ones()),
                    _ => 0.0,
                };
                match c {
                    Clause::Ram(a, op, v) => partial(m.ram()[usize::from(*a)], op, *v),
                    Clause::Prg(a, op, v) => m.prg_ram().get(usize::from(*a)).map_or(0.0, |&x| partial(x, op, *v)),
                    _ => 0.0,
                }
            };
        }
        if n == 0.0 { 0.0 } else { got / n }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_round_trips_and_rejects() {
        let g = Goal::parse("text:CORRECTION FILED & notokens&nmi<=2273&ram:$42>=5&prgtext:0xF80=CD01&prg:3972>=30").unwrap();
        assert_eq!(g.clauses.len(), 6);
        assert_eq!(g.clauses[3], Clause::Ram(0x42, Op::Ge, 5));
        assert_eq!(g.clauses[5], Clause::Prg(3972, Op::Ge, 30));
        assert_eq!(Goal::parse(&g.spec()).unwrap(), g);
        for bad in ["", "ram:0x900==1", "ram:1=2", "prg:1>=300", "jump", "prgtext:12"] {
            assert!(Goal::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn evaluates_on_a_machine() {
        let rom = crate::nes_emu::machine::tests::mmc1_probe_rom();
        let mut m = Machine::open(&rom, None).unwrap();
        for _ in 0..5 {
            m.step(0).unwrap();
        }
        // The probe's NMI counts frames in $11.
        let frames = m.ram()[0x11];
        assert!(Goal::parse(&format!("ram:0x11=={frames}&notokens")).unwrap().holds(&m));
        assert!(!Goal::parse(&format!("ram:0x11>{frames}")).unwrap().holds(&m));
        let half = Goal::parse(&format!("ram:0x11>={}", u32::from(frames) * 2)).unwrap();
        assert!((half.progress(&m) - 0.25).abs() < 1e-9);
        assert!(!Goal::parse("nmi<=1").unwrap().holds(&m));
        assert!(Goal::parse("nmi<=1").unwrap().dead(&m));
        // The probe never starts a model job, so it never cancels one.
        assert!(Goal::parse("nocancel").unwrap().holds(&m));
    }

    #[test]
    fn never_rules_parse_and_break() {
        let g = Goal::parse("ram:0xB3==1&never(ram:0xB3==1,ram:0x200!=7)&nocancel").unwrap();
        assert_eq!(g.clauses[1], Clause::Never(vec![Clause::Ram(0xB3, Op::Eq, 1), Clause::Ram(0x200, Op::Ne, 7)]));
        assert_eq!(Goal::parse(&g.spec()).unwrap(), g);
        assert_eq!(g.spec(), "ram:0x0B3==1&never(ram:0x0B3==1,ram:0x200!=7)&nocancel");
        assert_eq!(g.path_clauses(), vec!["nocancel"]);
        for bad in ["never(notokens)", "never(ram:1==1", "never()"] {
            assert!(Goal::parse(bad).is_err(), "{bad}");
        }
        let rom = crate::nes_emu::machine::tests::mmc1_probe_rom();
        let mut m = Machine::open(&rom, None).unwrap();
        for _ in 0..5 {
            m.step(0).unwrap();
        }
        let frames = m.ram()[0x11];
        let rule = Goal::parse(&format!("never(ram:0x11=={frames})")).unwrap();
        assert_eq!(rule.broken(&m), Some(format!("never(ram:0x011=={frames})")));
        assert!(rule.dead(&m) && !rule.holds(&m));
        let fine = Goal::parse(&format!("never(ram:0x11=={frames},ram:0x11!={frames})")).unwrap();
        assert_eq!(fine.broken(&m), None);
    }
}
