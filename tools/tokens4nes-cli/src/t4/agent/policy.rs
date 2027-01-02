//! The policy interface and the two authored policies: the rule table and "do nothing".
//!
//! A policy reads a [`View`] and writes one [`Proposal`]. It can not reach anything else.

use super::layout::*;
use std::rc::Rc;

/// What a policy may read: the card, and the three small records a rule can test that the
/// card has no room for.
#[derive(Clone, Debug, Default)]
pub struct View {
    pub card: Vec<u8>,
    /// Each line with the number of arguments its tool takes.
    pub plan: Vec<(PlanLine, u8)>,
    pub agent: Agent,
    pub number: u8,
    pub round: u8,
    pub posts: Vec<Post>,
    /// This run already showed its words.
    pub said: bool,
}

impl View {
    pub fn head(&self) -> CardHead {
        CardHead::decode(self.card.get(..CardHead::SIZE).unwrap_or(&[])).unwrap_or_default()
    }

    /// An empty slot when the number is past the end of this card.
    pub fn slot(&self, number: u8) -> Slot {
        let large = self.card.len() > usize::from(card::SMALL);
        let at = match number {
            0..8 => 16 + usize::from(number) * Slot::SIZE,
            8..16 if large => 64 + usize::from(number - 8) * Slot::SIZE,
            _ => return Slot::default(),
        };
        self.card
            .get(at..at + Slot::SIZE)
            .and_then(Slot::decode)
            .unwrap_or_default()
    }

    fn missing(&self, (line, count): &(PlanLine, u8)) -> usize {
        let empty = |arg: &&u8| **arg < 32 && self.slot(**arg).kind == slot_kind::EMPTY;
        line.args
            .iter()
            .take(usize::from(*count))
            .filter(empty)
            .count()
    }

    /// Waiting lines whose earlier line is done.
    fn open_lines(&self) -> impl Iterator<Item = (usize, &(PlanLine, u8))> {
        let done = |line: u8| {
            self.plan
                .get(usize::from(line))
                .is_some_and(|l| l.0.state == plan::DONE)
        };
        self.plan.iter().enumerate().filter(move |(_, (line, _))| {
            line.state == plan::WAITING && (line.needs == plan::NO_LINE || done(line.needs))
        })
    }

    /// The next plan line whose inputs are all there.
    pub fn ready_line(&self) -> Option<usize> {
        self.open_lines()
            .find(|(_, line)| self.missing(line) == 0)
            .map(|(at, _)| at)
    }

    fn plan_is(&self) -> u8 {
        let any = |state| self.plan.iter().any(|(line, _)| line.state == state);
        if self.plan.is_empty() {
            plan_is::NONE
        } else if any(plan::FAILED) {
            plan_is::FAILED
        } else if self.plan.iter().all(|(line, _)| line.state == plan::DONE) {
            plan_is::FINISHED
        } else {
            plan_is::WAITING
        }
    }

    /// The number behind a rule's field. None when it looks at an empty slot.
    fn field(&self, field: u8) -> Option<i16> {
        let this_round = || self.posts.iter().filter(|post| post.round == self.round);
        Some(match field {
            field::PLAN => self.plan_is().into(),
            field::INPUTS => self.ready_line().is_some().into(),
            field::MISSING => self
                .open_lines()
                .map(|(_, line)| self.missing(line))
                .sum::<usize>() as i16,
            field::ROUND => self.round.into(),
            field::POSTED => this_round().any(|post| post.author == self.number).into(),
            field::RULED => this_round().any(|post| post.kind == post::RULING).into(),
            field::LAST_TOOL => self.head().last_tool.into(),
            field::LAST_RESULT => self.head().last_result.into(),
            field::MOOD => self.agent.mood.into(),
            field::POSE => self.agent.pose.into(),
            field::TARGET => self.agent.target.into(),
            field::PATIENCE => self.agent.patience.into(),
            field::FLAGS => self.agent.flags.into(),
            field::SAID => self.said.into(),
            field::BELIEF..field::SLOT => {
                (*self.agent.beliefs.get(usize::from(field - field::BELIEF))?).into()
            }
            field::SLOT..field::POSTS => {
                let slot = self.slot(field - field::SLOT);
                (slot.kind != slot_kind::EMPTY).then_some(slot.value)?
            }
            _ => this_round()
                .filter(|post| post.kind == field.wrapping_sub(field::POSTS))
                .count() as i16,
        })
    }

    /// Does one condition of 3 bytes (field, comparison, value) hold?
    pub fn holds(&self, [field, comparison, value]: [u8; 3]) -> bool {
        if field == field::ALWAYS {
            return true;
        }
        // Mood is the one signed byte.
        let value = if field == field::MOOD {
            i16::from(value as i8)
        } else {
            value.into()
        };
        self.field(field).is_some_and(|found| match comparison {
            compare::IS => found == value,
            compare::NOT => found != value,
            compare::BELOW => found < value,
            _ => found >= value,
        })
    }
}

/// The three numbers that must all still match when an answer comes back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stamp {
    pub request: u8,
    pub epoch: u16,
    pub world: u16,
}

impl Stamp {
    pub fn of(answer: &Proposal) -> Self {
        Self {
            request: answer.request,
            epoch: answer.epoch,
            world: answer.world,
        }
    }

    pub fn on(self, answer: Proposal) -> Proposal {
        Proposal {
            request: self.request,
            epoch: self.epoch,
            world: self.world,
            ..answer
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Working,
    Ready,
    Error,
}

/// The five calls of section 3.15: `pol_init`, `pol_begin`, `pol_step`, `pol_take`, `pol_cancel`.
pub trait Policy {
    fn init(&mut self) -> bool;
    /// Refuses with a `policy_refusal` code and leaves a running request alone.
    fn begin(&mut self, view: &View, stamp: Stamp) -> Result<(), u8>;
    /// Looks at no more than `allowance` rules.
    fn step(&mut self, allowance: u8) -> Progress;
    /// Gives each answer once, and only to the request that asked for it.
    fn take(&mut self, request: u8) -> Option<Proposal>;
    fn cancel(&mut self, request: u8);
}

/// A rule row, the source line it came from, and how many arguments its tool takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuleLine {
    pub rule: Rule,
    pub why: u16,
    pub count: u8,
}

enum Phase {
    NotReady,
    Ready,
    Busy,
    Answered(Proposal),
}

/// First matching row wins.
pub struct RulePolicy {
    rules: Rc<[RuleLine]>,
    phase: Phase,
    view: View,
    stamp: Stamp,
    next: usize,
}

impl RulePolicy {
    pub fn new(rules: Rc<[RuleLine]>) -> Self {
        let (view, stamp) = (View::default(), Stamp::default());
        Self {
            rules,
            phase: Phase::NotReady,
            view,
            stamp,
            next: 0,
        }
    }

    fn answer(&self, line: &RuleLine) -> Proposal {
        let args = line.rule.args;
        let words = |kind| Proposal {
            kind,
            tool: args[0],
            ..Proposal::default()
        };
        let call = |tool, args: [u8; 4], count| Proposal {
            kind: proposal::CALL,
            tool,
            args,
            count,
            ..Proposal::default()
        };
        let answer = match line.rule.tool {
            row::PASS => words(proposal::PASS),
            row::SAY => words(proposal::SAY),
            row::ASK => words(proposal::ASK),
            row::DONE => words(proposal::DONE),
            row::CANNOT => words(proposal::CANNOT),
            row::PLAN => match self.view.ready_line().map(|at| self.view.plan[at]) {
                Some((next, count)) => call(next.tool, next.args, count),
                None => words(proposal::CANNOT),
            },
            tool => call(tool, args, line.count),
        };
        self.stamp.on(Proposal {
            sure: 1,
            why: line.why,
            ..answer
        })
    }
}

impl Policy for RulePolicy {
    fn init(&mut self) -> bool {
        self.phase = Phase::Ready;
        true
    }

    fn begin(&mut self, view: &View, stamp: Stamp) -> Result<(), u8> {
        match self.phase {
            Phase::NotReady => return Err(policy_refusal::NOT_READY),
            Phase::Busy => return Err(policy_refusal::BUSY),
            _ => {}
        }
        let head = view.head();
        if view.card.len() > usize::from(card::LARGE) {
            return Err(policy_refusal::TOO_LARGE);
        }
        let whole = usize::from(head.length) == view.card.len();
        if stamp.request == 0 || !whole || head.version & !card::LEFT_OUT != card::VERSION {
            return Err(policy_refusal::BAD_CARD);
        }
        (self.view, self.stamp, self.next) = (view.clone(), stamp, 0);
        self.phase = Phase::Busy;
        Ok(())
    }

    fn step(&mut self, allowance: u8) -> Progress {
        match self.phase {
            Phase::Busy => {}
            Phase::Answered(_) => return Progress::Ready,
            _ => return Progress::Error,
        }
        for _ in 0..allowance {
            let Some(line) = self.rules.get(self.next) else {
                return Progress::Error;
            };
            let rule = &line.rule;
            if rule.goal == self.view.head().goal
                && self.view.holds(rule.first)
                && self.view.holds(rule.second)
            {
                self.phase = Phase::Answered(self.answer(line));
                return Progress::Ready;
            }
            self.next += 1;
        }
        Progress::Working
    }

    fn take(&mut self, request: u8) -> Option<Proposal> {
        match self.phase {
            Phase::Answered(answer) if answer.request == request => {
                self.phase = Phase::Ready;
                Some(answer)
            }
            _ => None,
        }
    }

    fn cancel(&mut self, request: u8) {
        if request == self.stamp.request && !matches!(self.phase, Phase::NotReady) {
            self.phase = Phase::Ready;
        }
    }
}

/// The "do nothing" baseline for scores.
#[derive(Default)]
pub struct Idle(Stamp);

impl Policy for Idle {
    fn init(&mut self) -> bool {
        true
    }
    fn begin(&mut self, _: &View, stamp: Stamp) -> Result<(), u8> {
        self.0 = stamp;
        Ok(())
    }
    fn step(&mut self, _: u8) -> Progress {
        Progress::Ready
    }
    fn take(&mut self, _: u8) -> Option<Proposal> {
        Some(self.0.on(Proposal {
            sure: 1,
            ..Proposal::default()
        }))
    }
    fn cancel(&mut self, _: u8) {}
}
