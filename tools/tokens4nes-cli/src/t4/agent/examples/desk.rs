//! The assistant of section 6.1: an authored sentence reader and four small tools.

use super::super::compile::Tool;
use super::super::layout::*;
use super::super::save::Refused;
use super::super::sim::{App, Call, MONTHS, Outcome, Refusal, State, Work};
use super::Example;

const DAYS: u8 = 128;
const DIVIDE: u8 = 13;
const NOTE: u8 = 18;
const RECALL: u8 = 19;
const LENGTHS: [i16; 12] = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

/// One clause of a request. None is a value the sentence left out.
enum Clause {
    Days(Option<i16>, Option<i16>),
    Divide(Option<Number>, Option<i16>),
    Note(String),
    Recall(String),
}

enum Number {
    Typed(i16),
    /// The result of the clause before.
    It,
}

#[derive(Default)]
pub struct Desk {
    drag: u8,
    draft: String,
    /// What the reader noticed, such as "June has 30 days."
    remark: String,
    title: String,
    /// A count of days was divided by 7, so the answer is in weeks.
    weeks: bool,
    saved: bool,
    shown: Vec<String>,
}

impl Desk {
    pub fn new(drag: u8) -> Self {
        Self {
            drag,
            ..Self::default()
        }
    }

    /// `3 MARCH` as day and month in one value.
    fn day(&mut self, words: &[&str]) -> Option<i16> {
        let [day, month] = words else { return None };
        let at = MONTHS
            .iter()
            .position(|short| month.len() >= 3 && month.starts_with(short))?;
        let day: i16 = day.parse().ok()?;
        if !(1..=LENGTHS[at]).contains(&day) {
            let name = format!("{}{}", &month[..1], month[1..].to_lowercase());
            self.remark = format!("{name} has {} days.", LENGTHS[at]);
            return None;
        }
        Some(i16::from_le_bytes([day as u8, at as u8 + 1]))
    }

    fn clause(&mut self, text: &str) -> Option<Clause> {
        let words: Vec<&str> = text.split_whitespace().collect();
        let after = |word: &str| {
            words
                .iter()
                .position(|w| *w == word)
                .map(|at| &words[at + 1..])
        };
        match words[..] {
            ["HOW", "MANY", "DAYS", ..] => {
                let from = after("FROM").unwrap_or(&[]);
                let from = from.split(|word| *word == "TO").next().unwrap_or(&[]);
                let to = after("TO").unwrap_or(&[]);
                Some(Clause::Days(self.day(from), self.day(to)))
            }
            ["DIVIDE", "BY", ref by @ ..] => {
                let by = by.first().and_then(|word| word.parse().ok());
                Some(Clause::Divide(Some(Number::It), by))
            }
            ["DIVIDE", first, ref rest @ ..] => {
                let first = if first == "IT" {
                    Some(Number::It)
                } else {
                    first.parse().ok().map(Number::Typed)
                };
                let by = rest.iter().skip_while(|word| **word != "BY").nth(1);
                Some(Clause::Divide(first, by.and_then(|word| word.parse().ok())))
            }
            ["NOTE", .., "AS", title] => Some(Clause::Note(title.into())),
            ["WHAT", "IS", title] => Some(Clause::Recall(title.into())),
            _ => None,
        }
    }

    /// Input values take the first slots, in the order typed. Results follow, then the note text.
    fn plan(&mut self, s: &mut State, clauses: &[Clause]) {
        let mut next = 0;
        let mut input = |s: &mut State, kind, value: Option<i16>| {
            if let Some(value) = value {
                s.set(next.into(), kind, source::PLAYER, value);
            }
            next += 1;
            next - 1
        };
        // Arguments per clause. None is "the result before this".
        let mut args: Vec<[Option<u8>; 2]> = Vec::new();
        for clause in clauses {
            args.push(match clause {
                Clause::Days(from, to) => [
                    Some(input(s, slot_kind::DAY, *from)),
                    Some(input(s, slot_kind::DAY, *to)),
                ],
                Clause::Divide(Some(Number::It), by) => {
                    [None, Some(input(s, slot_kind::NUMBER, *by))]
                }
                Clause::Divide(first, by) => {
                    let first = first
                        .as_ref()
                        .map(|n| if let Number::Typed(n) = n { *n } else { 0 });
                    [
                        Some(input(s, slot_kind::NUMBER, first)),
                        Some(input(s, slot_kind::NUMBER, *by)),
                    ]
                }
                Clause::Recall(title) => {
                    let key = find_note(s, title).map(|m| m.key.into());
                    [Some(input(s, slot_kind::FACT, key)), Some(0)]
                }
                Clause::Note(_) => [None, Some(0)],
            });
        }
        let mut before = None;
        for (at, (clause, args)) in (0_u8..).zip(clauses.iter().zip(args)) {
            let (tool, results) = match clause {
                Clause::Days(..) => (DAYS, 1),
                Clause::Divide(..) => (DIVIDE, 2),
                Clause::Note(_) => (NOTE, 0),
                Clause::Recall(_) => (RECALL, 1),
            };
            // A note points at the slot its words will be written to.
            let first = match (tool, before) {
                (NOTE, _) | (_, None) => args[0].unwrap_or(next),
                (_, Some(result)) => args[0].unwrap_or(result),
            };
            let result_slot = if results == 0 { plan::NO_LINE } else { next };
            if results > 0 {
                before = Some(next);
            }
            next += results.max(u8::from(tool == NOTE));
            let needs = if at == 0 || (args[0].is_some() && tool != NOTE) {
                plan::NO_LINE
            } else {
                at - 1
            };
            let args = [first, args[1].unwrap_or(0), 0, 0];
            s.plan.push(PlanLine {
                state: plan::WAITING,
                tool,
                args,
                result_slot,
                needs,
            });
        }
        if usize::from(next) > s.slots.len() {
            self.remark = "That is too much at once.".into();
            s.plan.clear();
        }
    }

    /// The newest finished result in words: once for a note, once for a sentence.
    fn finding(&self, s: &State) -> Option<(String, String)> {
        let line = s
            .plan
            .iter()
            .rev()
            .find(|line| line.state == plan::DONE && line.result_slot < 16)?;
        let slot = |at: u8| s.slots.get(usize::from(at)).copied().unwrap_or_default();
        let (first, second) = (slot(line.result_slot), slot(line.result_slot + 1).value);
        let same = |text: String| Some((text.clone(), text));
        match line.tool {
            DAYS => same(format!("{} DAYS", first.value)),
            DIVIDE if self.weeks => {
                let weeks = first.value;
                Some((
                    format!("{weeks} WEEKS {second} DAYS"),
                    format!("{weeks} WEEKS AND {second} DAYS"),
                ))
            }
            DIVIDE if second == 0 => same(first.value.to_string()),
            DIVIDE => same(format!("{}, {second} LEFT", first.value)),
            _ => same(s.text_at(first)),
        }
    }

    fn save_turn(&self, s: &mut State, flags: u8, answer: &str) {
        let steps = s
            .plan
            .iter()
            .filter(|line| line.state == plan::DONE)
            .count() as u8;
        let turn = Turn {
            number: s.turn,
            flags,
            steps,
            ..Turn::default()
        };
        let draft = &self.draft[..self.draft.len().min(s.machine.request)];
        s.saves
            .save_turn(turn, draft, &answer[..answer.len().min(s.machine.answer)]);
    }
}

fn find_note(s: &State, title: &str) -> Option<Memory> {
    let named =
        |m: &Memory| m.kind == memory_kind::TEXT && m.text().split(':').next() == Some(title);
    s.saves.live().into_iter().find(named)
}

/// Days since 1 January. February never lies between the two days, so its length does not matter.
fn day_of_year(value: i16) -> i16 {
    let [day, month] = value.to_le_bytes();
    LENGTHS
        .iter()
        .take(usize::from(month).saturating_sub(1))
        .sum::<i16>()
        + i16::from(day)
}

impl App for Desk {
    fn read(&mut self, s: &mut State, request: &str) {
        *self = Self {
            drag: self.drag,
            draft: request.into(),
            ..Self::default()
        };
        let role = s.agents[usize::from(s.run.agent)].role;
        let upper = request.to_uppercase();
        let clauses: Option<Vec<Clause>> = upper
            .split(',')
            .map(|part| self.clause(part.trim()))
            .collect();
        if request.len() > s.machine.request {
            self.remark = "That line is too long for me.".into();
        } else if let Some(clauses) = clauses.filter(|clauses| clauses.len() <= s.machine.plan) {
            for clause in &clauses {
                if let Clause::Note(title) = clause {
                    self.title = title.clone();
                }
                if let Clause::Recall(title) = clause
                    && find_note(s, title).is_none()
                {
                    self.remark = format!("I do not know {title}.");
                }
            }
            let days_first = matches!(clauses.first(), Some(Clause::Days(..)));
            let by_seven = matches!(
                clauses.get(1),
                Some(Clause::Divide(Some(Number::It), Some(7)))
            );
            self.weeks = days_first && by_seven;
            self.plan(s, &clauses);
            let owned = |line: &PlanLine| {
                s.program
                    .tool(line.tool)
                    .is_some_and(|t| t.entry.roles & 1 << role != 0)
            };
            if !s.plan.iter().all(owned) {
                s.plan.clear();
            }
        }
        self.save_turn(s, turn_flag::OPEN, "");
    }

    /// The player changed the line while the kit was busy.
    fn cue(&mut self, s: &mut State, _: u8, _: i16) {
        s.touch();
    }

    /// Writes the words of the note as soon as the answer before it is there.
    fn fill(&mut self, s: &mut State) {
        let Some(line) = s
            .plan
            .iter()
            .find(|line| line.tool == NOTE && line.state == plan::WAITING)
            .copied()
        else {
            return;
        };
        let slot = usize::from(line.args[0]);
        let ready =
            line.needs == plan::NO_LINE || s.plan[usize::from(line.needs)].state == plan::DONE;
        if ready
            && s.slots
                .get(slot)
                .is_some_and(|slot| slot.kind == slot_kind::EMPTY)
        {
            match self.finding(s) {
                Some((words, _)) => {
                    s.set_text(slot, source::TOOL, &format!("{}: {words}", self.title))
                }
                None => s.set_text(slot, source::PLAYER, &self.title),
            };
        }
    }

    fn check(&self, s: &State, tool: &Tool, call: &Call) -> Result<(), Refusal> {
        let (first, second) = (call.value(0), call.value(1));
        match tool.entry.number {
            DAYS => {
                let month = |value: i16| value.to_le_bytes()[1];
                if day_of_year(second) < day_of_year(first) {
                    Err((refusal::ORDER, 2))
                } else if month(first) <= 2 && month(second) > 2 {
                    Err((refusal::YEAR, 1))
                } else {
                    Ok(())
                }
            }
            DIVIDE if !(0..=s.machine.operand).contains(&first) => Err((refusal::RANGE, 1)),
            DIVIDE if !(1..=s.machine.operand).contains(&second) => Err((refusal::RANGE, 2)),
            NOTE if !(1..=22).contains(&call.text(0).len()) => Err((refusal::RANGE, 1)),
            RECALL if s.saves.find(first as u8, 0).is_none() => Err((refusal::UNKNOWN, 1)),
            _ => Ok(()),
        }
    }

    fn work(&mut self, s: &State, tool: &Tool, call: &Call, slice: u8) -> Work {
        if slice < self.drag {
            return Work::Working;
        }
        let (first, second) = (call.value(0), call.value(1));
        Work::Ready(match tool.entry.number {
            DAYS => Outcome::values(&[day_of_year(second) - day_of_year(first)]),
            DIVIDE if second == 0 => Outcome::failed(result::FAILED),
            DIVIDE => Outcome::values(&[first / second, first % second]),
            RECALL => match s.saves.find(first as u8, 0) {
                Some(memory) => Outcome {
                    text: Some(memory.text()),
                    ..Outcome::default()
                },
                None => Outcome::failed(result::MISSING),
            },
            _ => Outcome::default(),
        })
    }

    fn commit(&mut self, s: &mut State, _: &Tool, call: &Call, _: &Outcome) -> u8 {
        let text = call.text(0);
        let title = text.split(':').next().unwrap_or(text);
        let used: Vec<u8> = s.saves.live().iter().map(|memory| memory.key).collect();
        let free = || (1..=254).find(|key| !used.contains(key)).unwrap_or(254);
        let key = find_note(s, title).map_or_else(free, |memory| memory.key);
        // The player said yes to these exact words, so they are confirmed.
        let computed = call
            .args
            .first()
            .is_some_and(|arg| arg.slot.origin == source::TOOL);
        let (source, agent) = if computed {
            (source::TOOL, s.run.agent)
        } else {
            (source::PLAYER, limit::NO_AGENT)
        };
        let note = Memory::new(key, memory_kind::TEXT, source, text.as_bytes());
        let note = Memory {
            agent,
            trust: trust::CONFIRMED,
            ..note
        };
        match s.saves.write(note, s.turn, s.run.step) {
            Ok(wrote) => {
                self.saved = true;
                if wrote { result::OK } else { result::REPEAT }
            }
            Err(Refused::Full) => result::FULL,
            Err(Refused::Malformed(_)) => result::FAILED,
        }
    }
}

impl Example for Desk {
    fn shown(&self) -> &[String] {
        &self.shown
    }

    fn draft(&self) -> &str {
        &self.draft
    }

    fn ended(&mut self, s: &mut State) {
        self.shown = self.screen(s);
        let flags = if s.run.stop == stop::DONE {
            turn_flag::DONE
        } else {
            turn_flag::STOPPED
        };
        let from = if s.run.stop == stop::CANNOT {
            turn_flag::AUTHORED
        } else {
            turn_flag::TOOL
        };
        let answer = self.answer(s);
        self.save_turn(s, flags | from, &answer);
    }

    fn answer(&self, s: &State) -> String {
        let found = self.finding(s).map(|(_, sentence)| sentence);
        let done = s
            .plan
            .iter()
            .filter(|line| line.state == plan::DONE)
            .count();
        let said = s.program.line(s.line).unwrap_or("").to_string();
        let plain = |text: &Option<String>| text.as_ref().map(|text| text.to_lowercase());
        match s.run.stop {
            stop::DONE if self.saved => match found {
                Some(found) => format!("{found}. NOTED UNDER {}.", self.title),
                None => format!("NOTED UNDER {}.", self.title),
            },
            stop::DONE => format!("{}.", found.unwrap_or_default()),
            stop::ASKED | stop::CANNOT => format!("{said} {}", self.remark).trim().to_string(),
            stop::DENIED => match plain(&found) {
                Some(found) => format!("Not saved. The answer is {found}."),
                None => "Not saved.".into(),
            },
            stop::CANCELLED if self.saved => "Stopped. The note was already saved.".into(),
            stop::CANCELLED => match plain(&found) {
                Some(found) => format!("Stopped after step {done}. {found}."),
                None => "Stopped.".into(),
            },
            stop::REFUSED => "I can not do that with these values.".into(),
            stop::STALE => "The line changed, so I stopped. Send it again.".into(),
            _ => "That took too long, so I stopped.".into(),
        }
    }
}

impl Desk {
    /// The page the player watches, one line for each plan line.
    fn screen(&self, s: &State) -> Vec<String> {
        let slot = |at: u8| s.slots.get(usize::from(at)).copied().unwrap_or_default();
        let draw = |(number, line): (usize, &PlanLine)| {
            let value = |at: usize| slot(line.args[at]).value;
            let title = match line.tool {
                DAYS => format!("{number} COUNT DAYS "),
                DIVIDE => format!("{number} DIVIDE BY {} ", value(1)),
                NOTE => return format!("{number} NOTE IT? {}  Y/N", s.text_at(slot(line.args[0]))),
                _ => format!("{number} READ A NOTE "),
            };
            let result = match (line.state, line.tool) {
                (plan::DONE, DIVIDE) => {
                    format!(
                        "{}, {} LEFT",
                        slot(line.result_slot).value,
                        slot(line.result_slot + 1).value
                    )
                }
                (plan::DONE, DAYS) => slot(line.result_slot).value.to_string(),
                (plan::DONE, _) => s.text_at(slot(line.result_slot)),
                _ => "[ ]".into(),
            };
            format!("{title:.<21} {result}")
        };
        (1..).zip(&s.plan).map(draw).collect()
    }
}
