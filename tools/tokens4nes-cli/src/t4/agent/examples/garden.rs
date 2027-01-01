//! Turnip Larceny, section 6.2: Pim believes the newest exit, Ode counts all four.

use super::super::compile::Tool;
use super::super::layout::*;
use super::super::save::Refused;
use super::super::sim::{App, Call, Outcome, Refusal, State, Work};
use super::Example;

const THINK: u8 = 129;
const WALK: u8 = 130;
const DIG: u8 = 131;
const NOTE_EXIT: u8 = 132;
const PLACE_SIGN: u8 = 133;
const SAVE: u8 = 134;
const ERASE: u8 = 135;

pub const LEFT_FENCE: u8 = 1;
pub const SHED: u8 = 2;
pub const GATE: u8 = 3;
const PLACES: [&str; 4] = ["nowhere", "left fence", "shed", "gate"];

/// What the game tells the kit. The first seven are also the values of the `scene` slot.
pub mod cue {
    pub const GONE: u8 = 1;
    pub const ARRIVED: u8 = 2;
    pub const ESCAPED: u8 = 3;
    pub const BACK: u8 = 4;
    pub const NEXT_ROUND: u8 = 5;
    pub const QUIET: u8 = 6;
    pub const CAUGHT: u8 = 7;
    /// The player picked "New game" and agreed that it may keep its own save.
    pub const NEW_GAME: u8 = 20;
    /// Somebody closed the way to this place.
    pub const LOCKED: u8 = 21;
}
const KEPT: u8 = 8;
const CLEARED: u8 = 9;

/// Agent flag 1: fell into a trap.
const FELL: u8 = 1;
const EXITS: u8 = 1;
const SIGN: u8 = 2;
const THEORY: u8 = 3;

#[derive(Default)]
pub struct Garden {
    drag: u8,
    scene: u8,
    here: u8,
    hole: u8,
    sign: u8,
    locked: u8,
    /// Where the thief was just seen leaving.
    seen: u8,
    dug_this_round: bool,
    /// Ode's last count, which also settles a tie.
    usual: u8,
    shown: Vec<String>,
}

impl Garden {
    pub fn new(drag: u8) -> Self {
        Self {
            drag,
            ..Self::default()
        }
    }

    fn show(&mut self, line: String) {
        self.shown.push(line);
    }

    /// The most common of four exits. A tie keeps the older opinion.
    fn count(&mut self, exits: [u8; 4]) -> u8 {
        let times = |place: u8| exits.iter().filter(|exit| **exit == place).count();
        let best = exits.iter().map(|exit| times(*exit)).max().unwrap_or(0);
        if times(self.usual) < best {
            self.usual = exits
                .into_iter()
                .find(|exit| times(*exit) == best)
                .unwrap_or(0);
        }
        self.usual
    }

    fn keep(&self, s: &mut State) -> Result<bool, Refused> {
        let (agent, scope) = (s.run.agent, s.run.agent + 1);
        let Agent {
            beliefs,
            target,
            role,
            ..
        } = *s.agent();
        let (turn, step) = (s.turn, s.run.step);
        let sessions = s
            .program
            .role(role)
            .map_or(3, |role| role.entry.claim_sessions);
        let last = s.saves.session + u16::from(sessions);
        let letters = beliefs.map(|place| b'0' + place);
        let rule = |key, kind, value: &[u8]| Memory {
            scope,
            trust: trust::CHECKED,
            ..Memory::new(key, kind, source::RULE, value)
        };
        let mut wrote = s
            .saves
            .write(rule(EXITS, memory_kind::TEXT, &letters), turn, step)?;
        if self.sign != 0 {
            wrote |= s
                .saves
                .write(rule(SIGN, memory_kind::BYTE, &[self.sign]), turn, step)?;
        }
        if target != 0 {
            let theory = Memory::claim(THEORY, memory_kind::BYTE, &[target], agent, last);
            wrote |= s.saves.write(Memory { scope, ..theory }, turn, step)?;
        }
        Ok(wrote)
    }
}

impl App for Garden {
    /// Four true exits the gardeners saw, newest first, unless the save remembers others.
    fn setup(&mut self, s: &mut State) {
        for at in 0..s.agents.len() {
            let scope = at as u8 + 1;
            let agent = &mut s.agents[at];
            agent.beliefs = [LEFT_FENCE, LEFT_FENCE, SHED, LEFT_FENCE];
            if let Some(exits) = s.saves.find(EXITS, scope) {
                for (belief, letter) in agent.beliefs.iter_mut().zip(exits.bytes()) {
                    *belief = letter.wrapping_sub(b'0').min(GATE);
                }
            }
            agent.target = s
                .saves
                .find(THEORY, scope)
                .map_or(0, |memory| memory.value[0]);
        }
        self.sign = s.saves.find(SIGN, 1).map_or(0, |memory| memory.value[0]);
    }

    fn cue(&mut self, s: &mut State, number: u8, value: i16) {
        let place = u8::try_from(value).unwrap_or(0);
        s.touch();
        match number {
            cue::NEW_GAME => return s.standing = value == 1,
            cue::LOCKED => return self.locked = place,
            cue::ARRIVED => self.here = place,
            cue::ESCAPED => self.seen = place,
            cue::NEXT_ROUND => {
                self.dug_this_round = false;
                s.agents.iter_mut().for_each(|agent| agent.target = 0);
            }
            _ => {}
        }
        self.scene = number;
    }

    fn fill(&mut self, s: &mut State) {
        let Agent {
            beliefs, target, ..
        } = *s.agent();
        let usual = self.count(beliefs);
        // While the thief is leaving, the newest exit is the one being watched right now.
        let newest = if self.scene == cue::ESCAPED {
            self.seen
        } else {
            beliefs[0]
        };
        let values = [
            ("scene", slot_kind::CHOICE, source::RULE, self.scene),
            ("here", slot_kind::ITEM, source::RULE, self.here),
            ("theory", slot_kind::ITEM, source::CLAIM, target),
            ("newest", slot_kind::ITEM, source::RULE, newest),
            ("usual", slot_kind::ITEM, source::RULE, usual),
        ];
        for (name, kind, origin, value) in values {
            if let Some(slot) = s.named(name) {
                let kind = if value == 0 { slot_kind::EMPTY } else { kind };
                s.set(
                    slot,
                    kind,
                    if value == 0 { source::NONE } else { origin },
                    value.into(),
                );
            }
        }
    }

    fn check(&self, s: &State, tool: &Tool, call: &Call) -> Result<(), Refusal> {
        let place = call.value(0);
        let known = (LEFT_FENCE.into()..=GATE.into()).contains(&place);
        let agent = s.agents[usize::from(s.run.agent)];
        match tool.entry.number {
            THINK | WALK | DIG | NOTE_EXIT if !known => Err((refusal::RANGE, 1)),
            WALK if place == i16::from(self.locked) => Err((refusal::BLOCKED, 1)),
            // The gate stands on rock.
            DIG if place == i16::from(GATE) => Err((refusal::BLOCKED, 1)),
            DIG if self.dug_this_round => Err((refusal::BLOCKED, 0)),
            NOTE_EXIT if place != i16::from(self.seen) => Err((refusal::UNKNOWN, 1)),
            PLACE_SIGN if agent.flags & FELL == 0 => Err((refusal::BLOCKED, 0)),
            _ => Ok(()),
        }
    }

    fn work(&mut self, _: &State, _: &Tool, _: &Call, slice: u8) -> Work {
        if slice < self.drag {
            Work::Working
        } else {
            Work::Ready(Outcome::default())
        }
    }

    fn commit(&mut self, s: &mut State, tool: &Tool, call: &Call, _: &Outcome) -> u8 {
        let place = call.value(0) as u8;
        let name = PLACES.get(usize::from(place)).unwrap_or(&"nowhere");
        let role = s.agent().role;
        let who = s
            .program
            .role(role)
            .map_or(String::new(), |role| role.name.clone());
        match tool.entry.number {
            THINK => {
                s.agent().target = place;
                self.show(format!("A little drawing of the {name} over {who}'s head"));
            }
            WALK => {
                self.scene = cue::QUIET;
                // The way back leads past the hole, and a gardener who stares forgets it.
                if self.hole != 0 && self.hole == self.here && self.here != place {
                    s.agent().flags |= FELL;
                    self.show(format!(
                        "{who} heads for the {name} and falls into the trap"
                    ));
                } else {
                    self.show(format!("{who} runs to the {name}, hat bouncing"));
                }
                self.here = place;
            }
            DIG => {
                (self.hole, self.dug_this_round, self.scene) = (place, true, cue::QUIET);
                self.show(format!("A hole at the {name} and a proud pose"));
            }
            NOTE_EXIT => {
                s.agent().beliefs.rotate_right(1);
                s.agent().beliefs[0] = place;
                self.scene = cue::QUIET;
                self.show(format!("{who} stares at the {name} and forgets the hole"));
            }
            PLACE_SIGN => {
                s.agent().flags &= !FELL;
                (self.sign, self.scene) = (self.hole, cue::QUIET);
                self.show("A neat warning sign beside the old hole".into());
            }
            SAVE => match self.keep(s) {
                Ok(wrote) => {
                    self.scene = KEPT;
                    return if wrote { result::OK } else { result::REPEAT };
                }
                Err(Refused::Full) => return result::FULL,
                Err(Refused::Malformed(_)) => return result::FAILED,
            },
            ERASE => {
                let (turn, step) = (s.turn, s.run.step);
                for memory in s.saves.live() {
                    if s.saves.erase(memory.key, memory.scope, turn, step).is_err() {
                        return result::FAILED;
                    }
                }
                self.scene = CLEARED;
            }
            _ => return result::MISSING,
        }
        result::OK
    }
}

impl Example for Garden {
    fn shown(&self) -> &[String] {
        &self.shown
    }
}
