//! The reference kit: nine states, one tick at a time (docs/agent-kit.md, section 3).
//!
//! [`Kit::step`] is the machine's `agent_step`. The app supplies the sentence reader, the tools
//! and the world behind the [`App`] trait. The policy only suggests.

use super::board::Board;
use super::compile::{Program, Tool};
use super::layout::*;
use super::machines::Machine;
use super::policy::{Policy, Progress, Stamp, View};
use super::save::Saves;
use super::trace::Trace;
use std::rc::Rc;

/// A resolved argument: the value, and the letters when it is text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Arg {
    pub slot: Slot,
    pub text: String,
}

/// A checked call, ready for a tool.
#[derive(Clone, Debug, Default)]
pub struct Call {
    pub tool: u8,
    pub args: Vec<Arg>,
    /// Fingerprint of the tool and its exact values.
    pub print: u16,
}

impl Call {
    pub fn value(&self, at: usize) -> i16 {
        self.args.get(at).map_or(0, |arg| arg.slot.value)
    }

    pub fn text(&self, at: usize) -> &str {
        self.args.get(at).map_or("", |arg| arg.text.as_str())
    }
}

/// What a tool made in its scratch area.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub code: u8,
    pub values: Vec<i16>,
    pub text: Option<String>,
}

impl Outcome {
    pub fn values(values: &[i16]) -> Self {
        Self {
            values: values.to_vec(),
            ..Self::default()
        }
    }

    pub fn failed(code: u8) -> Self {
        Self {
            code,
            ..Self::default()
        }
    }
}

pub enum Work {
    Working,
    Ready(Outcome),
}

/// A refused call: why, and which argument, counted from 1. 0 means the call as a whole.
pub type Refusal = (u8, u8);

/// The part each game or app writes.
pub trait App {
    /// Power on.
    fn setup(&mut self, _: &mut State) {}
    /// A typed request. The app's authored rules fill slots and plan lines.
    fn read(&mut self, _: &mut State, _request: &str) {}
    /// Something happened in the world.
    fn cue(&mut self, _: &mut State, _number: u8, _value: i16) {}
    /// Called before each card, to fill slots from the world.
    fn fill(&mut self, _: &mut State) {}
    fn check(&self, s: &State, tool: &Tool, call: &Call) -> Result<(), Refusal>;
    /// One slice of work into scratch. Nothing outside may change.
    fn work(&mut self, s: &State, tool: &Tool, call: &Call, slice: u8) -> Work;
    /// Makes a finished change real. Only for session and lasting tools.
    fn commit(&mut self, _: &mut State, _: &Tool, _: &Call, _: &Outcome) -> u8 {
        result::OK
    }
    /// Drops the scratch area of an unfinished call.
    fn cancel(&mut self, _tool: &Tool) {}
    /// The bytes behind a wide value, so that a fingerprint covers what the handle stands for.
    fn wide(&self, _handle: i16) -> Vec<u8> {
        Vec::new()
    }
}

/// All shared state of section 3. Apps may read everything and change what is theirs.
pub struct State {
    pub program: Rc<Program>,
    pub machine: &'static Machine,
    pub run: Run,
    pub slots: Vec<Slot>,
    pub text: Vec<u8>,
    pub plan: Vec<PlanLine>,
    pub agents: Vec<Agent>,
    pub board: Board,
    pub consent: Consent,
    pub saves: Saves,
    pub recent: [CardStep; 4],
    /// Rises when something a card uses has changed.
    pub world: u16,
    /// Operation number of this run, stored with every lasting change.
    pub turn: u16,
    /// The player agreed to keep this game's own save.
    pub standing: bool,
    pub said: bool,
    /// The authored line the policy chose to end with. 0 is none.
    pub line: u8,
}

impl State {
    pub fn touch(&mut self) {
        self.world = self.world.wrapping_add(1);
    }

    pub fn agent(&mut self) -> &mut Agent {
        &mut self.agents[usize::from(self.run.agent)]
    }

    pub fn set(&mut self, slot: usize, kind: u8, origin: u8, value: i16) {
        if let Some(place) = self.slots.get_mut(slot) {
            *place = Slot {
                kind,
                origin,
                value,
            };
        }
    }

    /// Puts letters in the text buffer and points the slot at them. False when it is full.
    pub fn set_text(&mut self, slot: usize, origin: u8, text: &str) -> bool {
        let start = self.text.len();
        let fits =
            start + text.len() <= self.machine.text && !text.is_empty() && slot < self.slots.len();
        if fits {
            self.text.extend(text.bytes());
            self.set(
                slot,
                slot_kind::TEXT,
                origin,
                i16::from_le_bytes([start as u8, text.len() as u8]),
            );
        }
        fits
    }

    pub fn text_at(&self, slot: Slot) -> String {
        let [start, length] = slot.value.to_le_bytes().map(usize::from);
        String::from_utf8_lossy(self.text.get(start..start + length).unwrap_or(&[])).into_owned()
    }

    /// The position of a named slot of the current goal.
    pub fn named(&self, slot: &str) -> Option<usize> {
        self.program
            .goal(self.run.goal)?
            .slots
            .iter()
            .position(|name| name == slot)
    }

    /// Records for the card: most trusted first, then tool results, hearsay, own guesses.
    fn hand(&self) -> Vec<Memory> {
        let mut live = self.saves.live();
        let weight = |source| match source {
            source::CLAIM => 2,
            source::HEARD => 1,
            _ => 0,
        };
        live.sort_by_key(|m| (trust::CONFIRMED - m.trust, weight(m.source), m.key, m.scope));
        live
    }

    pub fn card(&self) -> Vec<u8> {
        let (run, facts) = (&self.run, self.hand());
        let agent = self.agents[usize::from(run.agent)];
        let count = self
            .program
            .role(agent.role)
            .map_or(0, |role| role.entry.tool_count);
        let large = self.machine.card == usize::from(card::LARGE);
        let room = if large { 8 } else { 4 };
        let left_out = if facts.len() > room {
            card::LEFT_OUT
        } else {
            0
        };
        let head = CardHead {
            version: card::VERSION | left_out,
            length: self.machine.card as u8,
            epoch: run.epoch,
            world: run.world,
            agent: run.agent,
            goal: run.goal,
            steps_left: (run.step_limit + 1).saturating_sub(run.step),
            tool_count: count,
            tools: ((1_u64 << count.min(32)) - 1).to_le_bytes()[..4]
                .try_into()
                .expect("four bytes"),
            last_tool: agent.last_tool,
            last_result: agent.last_result,
        };
        let slot = |at: usize| self.slots.get(at).copied().unwrap_or_default().encode();
        let fact = |at: usize| {
            facts.get(at).map_or([0; 4], |m| {
                let text = m.kind == memory_kind::TEXT;
                // The origin byte also says how far to trust the fact and how to read its value.
                let origin = m.source | m.trust << 4 | u8::from(text) << 6;
                let number = match m.kind {
                    memory_kind::TEXT => i16::from_le_bytes([at as u8, m.length]),
                    _ => i16::from_le_bytes([m.value[0], m.value[1]]),
                };
                CardFact {
                    key: m.key,
                    origin,
                    value: number,
                }
                .encode()
            })
        };
        let mut card = head.encode().to_vec();
        card.extend((0..8).flat_map(slot));
        card.extend((0..4).flat_map(fact));
        if large {
            card.extend((8..16).flat_map(slot));
            card.extend((4..8).flat_map(fact));
            card.extend(self.recent.iter().flat_map(CardStep::encode));
        }
        card
    }

    pub fn view(&self) -> View {
        let count = |line: &PlanLine| {
            self.program
                .tool(line.tool)
                .map_or(0, |tool| tool.entry.count)
        };
        View {
            card: self.card(),
            plan: self.plan.iter().map(|line| (*line, count(line))).collect(),
            agent: self.agents[usize::from(self.run.agent)],
            number: self.run.agent,
            round: self.board.head.round,
            posts: self.board.posts.clone(),
            said: self.said,
        }
    }

    fn goal_met(&self) -> bool {
        self.program
            .goal(self.run.goal)
            .is_some_and(|goal| self.view().holds(goal.entry.done))
    }
}

/// Which parts run again after the cut of a replay. The others repeat what was recorded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Live {
    pub policy: bool,
    pub checker: bool,
    pub tools: bool,
    pub memory: bool,
}

/// Recorded verdicts and results, one entry for each card of the trace.
#[derive(Clone, Debug, Default)]
pub struct Recorded {
    pub cut: usize,
    pub live: Live,
    pub checks: Vec<Option<Refusal>>,
    pub results: Vec<Option<Outcome>>,
}

/// One step as a person wants to read it. Host only.
#[derive(Clone, Debug, Default)]
pub struct Seen {
    pub run: usize,
    pub step: u8,
    pub card: Vec<u8>,
    pub proposal: Proposal,
    pub tool: String,
    pub args: Vec<String>,
    pub check: Option<Refusal>,
    pub consent: Vec<u8>,
    pub result: Option<Outcome>,
    pub saved: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Ended {
    pub epoch: u16,
    pub agent: u8,
    pub limit: u8,
    pub steps: u8,
    pub stop: u8,
    pub stale: u32,
    pub ticks: u64,
}

pub struct Kit {
    pub s: State,
    pub policy: Box<dyn Policy>,
    pub trace: Trace,
    pub steps: Vec<Seen>,
    pub runs: Vec<Ended>,
    pub pad: u8,
    pub clock: u64,
    /// Test only: lets every proposal through, to prove that the known-bad cases notice.
    pub checker_off: bool,
    pub recorded: Option<Recorded>,
    pub proposal: Proposal,
    next_turn: u16,
    pad_before: u8,
    /// Pad level the trace already knows, while a question is on screen.
    pad_told: u8,
    /// Ticks spent in OBSERVE or ASK.
    waited: u16,
    retries: u8,
    call: Call,
    outcome: Outcome,
    began: u64,
    stale: u32,
}

impl Kit {
    pub fn new(
        program: Rc<Program>,
        machine: &'static Machine,
        mut policy: Box<dyn Policy>,
        saves: Saves,
        seed: u16,
        epoch: u16,
    ) -> Self {
        let trace = Trace::new(machine.number, program.checksum(), seed);
        let agent = |role: &super::compile::RoleInfo| Agent {
            role: role.entry.number,
            last_post: post::NONE,
            ..Agent::default()
        };
        let agents = program.roles.iter().map(agent).collect();
        let next_turn = saves.next_turn();
        policy.init();
        let s = State {
            program,
            machine,
            run: Run {
                epoch,
                random: seed,
                ..Run::default()
            },
            slots: vec![Slot::default(); machine.slots],
            text: Vec::new(),
            plan: Vec::new(),
            agents,
            board: Board::new(machine.posts),
            consent: Consent::default(),
            saves,
            recent: [CardStep::default(); 4],
            world: 1,
            turn: 0,
            standing: false,
            said: false,
            line: 0,
        };
        Self {
            s,
            policy,
            trace,
            steps: Vec::new(),
            runs: Vec::new(),
            pad: 0,
            clock: 0,
            checker_off: false,
            recorded: None,
            proposal: Proposal::default(),
            next_turn,
            pad_before: 0,
            pad_told: 0,
            waited: 0,
            retries: 0,
            call: Call::default(),
            outcome: Outcome::default(),
            began: 0,
            stale: 0,
        }
    }

    pub fn running(&self) -> bool {
        !matches!(self.s.run.state, state::IDLE | state::STOPPED)
    }

    fn event(&mut self, kind: u8, a: u8, b: u8, value: i16) {
        let who = self.s.run.agent << 4 | self.s.run.step;
        self.trace.push(self.clock, who, kind, a, b, value);
        self.s.run.next_event = self.trace.events.len() as u16;
    }

    /// Starts a run. False while another one is active.
    pub fn begin(&mut self, agent: u8, goal: u8) -> bool {
        let role = self
            .s
            .agents
            .get(usize::from(agent))
            .and_then(|a| self.s.program.role(a.role));
        let (false, Some(role)) = (self.running(), role.map(|role| role.entry)) else {
            return false;
        };
        let old = self.s.run;
        self.s.run = Run {
            state: state::OBSERVE,
            agent,
            flags: run_flag::FOREGROUND
                | if self.recorded.is_some() {
                    run_flag::REPLAY
                } else {
                    0
                },
            epoch: after(old.epoch),
            world: self.s.world,
            request: old.request,
            step_limit: role.steps,
            ticks_left: role.ticks,
            goal,
            random: old.random,
            next_event: old.next_event,
            ..Run::default()
        };
        self.s.turn = self.next_turn;
        self.next_turn = after(self.next_turn);
        self.s.slots.fill(Slot::default());
        self.s.text.clear();
        self.s.plan.clear();
        self.s.recent = Default::default();
        self.s.consent = Consent::default();
        (self.s.said, self.s.line) = (false, 0);
        self.s.agent().goal = goal;
        (self.waited, self.began, self.stale) = (0, self.clock, 0);
        if self.trace.events.is_empty() {
            self.trace.epoch = self.s.run.epoch;
        }
        self.event(event::BEGIN, goal, role.steps, role.ticks as i16);
        true
    }

    /// A typed request for the run that just began.
    pub fn read(&mut self, app: &mut dyn App, request: &str) {
        // The trace holds up to 255 plain letters, and the app must see what the trace holds.
        let plain = |letter: char| {
            if (' '..='~').contains(&letter) {
                letter
            } else {
                '?'
            }
        };
        let request = &request.chars().take(255).map(plain).collect::<String>();
        self.event(event::INPUT, input::TEXT, request.len() as u8, 0);
        self.trace.data(request.as_bytes());
        app.read(&mut self.s, request);
        self.s.run.plan_lines = self.s.plan.len() as u8;
    }

    /// Something the game reports from outside the kit.
    pub fn cue(&mut self, app: &mut dyn App, number: u8, value: i16) {
        self.event(event::INPUT, input::CUE, number, value);
        app.cue(&mut self.s, number, value);
    }

    /// Power on with an unfinished turn on battery: says so, and never continues by itself.
    /// A later `begin` takes the same operation number, so a saved step is not saved twice.
    pub fn wake(&mut self) -> Option<String> {
        let (turn, request) = self.s.saves.open_turn()?;
        self.next_turn = turn.number;
        self.s.run.epoch = after(self.s.run.epoch);
        self.stop(stop::POWER);
        Some(request)
    }

    /// The app has read the result.
    pub fn take(&mut self) {
        if self.s.run.state == state::STOPPED {
            self.s.run.state = state::IDLE;
        }
    }

    /// One tick. The main program calls it at most once per frame.
    pub fn step(&mut self, app: &mut dyn App) {
        let fresh = self.pad & !self.pad_before;
        if self.running() {
            if fresh & pad::CANCEL != 0 {
                self.event(event::INPUT, input::PAD, self.pad, 0);
                self.cancel(app);
            } else if self.s.run.state == state::ASK {
                self.ask(fresh);
            } else if self.s.run.ticks_left == 0 {
                self.event(event::TIME, 0, 0, 0);
                self.drop_work(app);
                self.stop(stop::TIME);
            } else {
                self.s.run.ticks_left -= 1;
                match self.s.run.state {
                    state::OBSERVE => self.observe(app),
                    state::DECIDE => self.decide(),
                    state::CHECK => self.check(app),
                    state::ACT => self.act(app),
                    state::NOTE => self.note(app),
                    _ => self.say(),
                }
            }
        }
        self.pad_before = self.pad;
        self.clock += 1;
    }

    /// Section 3.14, in its order: epoch, consent, policy, tool, scratch, then say so.
    fn cancel(&mut self, app: &mut dyn App) {
        self.s.run.flags |= run_flag::CANCEL;
        self.s.run.epoch = after(self.s.run.epoch);
        self.drop_work(app);
        self.stop(stop::CANCELLED);
    }

    fn drop_work(&mut self, app: &mut dyn App) {
        self.s.consent = Consent::default();
        self.policy.cancel(self.s.run.request);
        if matches!(self.s.run.state, state::ACT | state::NOTE)
            && let Some(tool) = self.s.program.clone().tool(self.call.tool)
        {
            app.cancel(tool);
        }
        self.outcome = Outcome::default();
    }

    fn stop(&mut self, reason: u8) {
        let agent = self.s.run.agent;
        let board = &mut self.s.board;
        // A member that ends without a post gives its turn away. The referee's end closes the
        // round, with or without a ruling, so no board can run forever.
        if board.is_open() && board.head.turn == agent {
            if agent == board.head.referee {
                board.next_round();
            } else {
                board.pass();
            }
        }
        (self.s.run.state, self.s.run.stop) = (state::STOPPED, reason);
        self.s.run.flags &= !run_flag::CONSENT;
        let (epoch, steps) = (self.s.run.epoch, self.s.run.step);
        self.event(event::END, reason, steps, epoch as i16);
        let ticks = self.clock - self.began + 1;
        let limit = self.s.run.step_limit;
        self.runs.push(Ended {
            epoch,
            agent,
            limit,
            steps,
            stop: reason,
            stale: self.stale,
            ticks,
        });
    }

    fn stale(&mut self, what: u8, answer: Stamp) {
        self.stale += 1;
        self.event(event::STALE, what, answer.request, answer.epoch as i16);
    }

    fn stamp(&self) -> Stamp {
        Stamp {
            request: self.s.run.request,
            epoch: self.s.run.epoch,
            world: self.s.run.world,
        }
    }

    fn observe(&mut self, app: &mut dyn App) {
        self.waited += 1;
        if self.waited < self.s.machine.observe_ticks.into() {
            return;
        }
        self.waited = 0;
        app.fill(&mut self.s);
        let run = self.s.run;
        let out_of_steps = run.step >= run.step_limit;
        if self.s.goal_met() {
            let goal = self.s.program.goal(run.goal);
            let last_word = goal.is_some_and(|goal| goal.entry.flags & goal_flag::LAST_WORD != 0);
            if !last_word || out_of_steps {
                return self.stop(stop::DONE);
            }
        } else if out_of_steps {
            return self.stop(stop::STEPS);
        } else if run.no_change >= limit::NO_CHANGE {
            return self.stop(stop::UNCHANGED);
        }
        self.s.run.step += 1;
        self.s.run.world = self.s.world;
        self.s.run.request = if run.request == 255 {
            1
        } else {
            run.request + 1
        };
        let view = self.s.view();
        let print = crc16(&view.card);
        self.event(event::CARD, view.card[0], self.s.run.request, print as i16);
        let step = self.s.run.step;
        self.steps.push(Seen {
            run: self.runs.len(),
            step,
            card: view.card.clone(),
            ..Seen::default()
        });
        match self.policy.begin(&view, self.stamp()) {
            Ok(()) => self.s.run.state = state::DECIDE,
            Err(_) => self.stop(stop::ERROR),
        }
    }

    fn decide(&mut self) {
        match self.policy.step(self.s.machine.rows_per_tick) {
            Progress::Working => return,
            Progress::Error => return self.stop(stop::ERROR),
            Progress::Ready => {}
        }
        let Some(answer) = self.policy.take(self.s.run.request) else {
            return;
        };
        let (found, wanted) = (Stamp::of(&answer), self.stamp());
        if (found.request, found.epoch) != (wanted.request, wanted.epoch) {
            // An answer for somebody else. Ours may still come, until the time limit.
            return self.stale(dropped::ANSWER, found);
        }
        if found.world != wanted.world || self.s.world != wanted.world {
            self.stale(dropped::ANSWER, found);
            return self.stop(stop::STALE);
        }
        self.proposal = answer;
        self.event(event::PROPOSAL, answer.kind, answer.tool, answer.why as i16);
        let [a, b, c, d] = answer.args;
        self.trace
            .data(&[a, b, c, d, answer.count, answer.sure, answer.who]);
        self.seen().proposal = answer;
        self.s.run.state = state::CHECK;
    }

    fn seen(&mut self) -> &mut Seen {
        self.steps.last_mut().expect("a card was made")
    }

    /// What was recorded for this step, when that part of a replay is not live.
    fn repeat<T: Clone>(
        &self,
        live: fn(&Live) -> bool,
        from: fn(&Recorded) -> &Vec<Option<T>>,
    ) -> Option<T> {
        let recorded = self.recorded.as_ref()?;
        let at = self.steps.len() - 1;
        let again = at < recorded.cut || !live(&recorded.live);
        if again {
            from(recorded).get(at).cloned().flatten()
        } else {
            None
        }
    }

    /// Looks up every argument. Wrong ones become empty values, so a bad call can not crash us.
    fn resolve(&self, app: &dyn App) -> Call {
        let p = &self.proposal;
        let mut bytes = vec![p.tool, p.count];
        let mut args = Vec::new();
        for raw in p.args.iter().take(p.count.into()) {
            let slot = match raw {
                128.. => Slot {
                    kind: slot_kind::CHOICE,
                    origin: source::RULE,
                    value: (raw & 127).into(),
                },
                at => self
                    .s
                    .slots
                    .get(usize::from(*at))
                    .copied()
                    .unwrap_or_default(),
            };
            let text = if slot.kind == slot_kind::TEXT {
                self.s.text_at(slot)
            } else {
                String::new()
            };
            bytes.push(slot.kind);
            match slot.kind {
                // Exact letters count. Where they sit in the buffer does not.
                slot_kind::TEXT => {
                    bytes.push(text.len() as u8);
                    bytes.extend(text.bytes());
                }
                _ => bytes.extend(slot.value.to_le_bytes()),
            }
            if slot.kind == slot_kind::WIDE {
                bytes.extend(app.wide(slot.value));
            }
            args.push(Arg { slot, text });
        }
        Call {
            tool: p.tool,
            args,
            print: crc16(&bytes),
        }
    }

    /// The whole check of section 3.5 to 3.7. Nothing is changed here.
    fn verdict(&self, app: &dyn App, call: &Call) -> Result<(), Refusal> {
        let (p, s) = (&self.proposal, &self.s);
        let words = matches!(p.kind, proposal::SAY | proposal::ASK | proposal::CANNOT);
        if p.kind != proposal::CALL {
            let unused = p.count != 0 || p.args != [0; 4];
            return match p.kind {
                _ if unused => Err((refusal::UNUSED, 0)),
                proposal::DONE if !s.goal_met() => Err((refusal::NOT_DONE, 0)),
                _ if words && p.tool != 0 && s.program.line(p.tool).is_none() => {
                    Err((refusal::LINE, 0))
                }
                proposal::PASS..=proposal::CANNOT => Ok(()),
                _ => Err((refusal::PROPOSAL, 0)),
            };
        }
        if s.goal_met() {
            return Err((refusal::ALREADY_DONE, 0));
        }
        let tool = s.program.tool(p.tool).ok_or((refusal::NO_TOOL, 0))?;
        let role = s.agents[usize::from(s.run.agent)].role;
        if tool.entry.roles & 1 << role == 0 {
            return Err((refusal::NOT_YOURS, 0));
        }
        if p.count != tool.entry.count {
            return Err((refusal::COUNT, 0));
        }
        for (number, (raw, wanted)) in (1..).zip(p.args.into_iter().zip(tool.entry.takes)) {
            if number > p.count {
                if raw != 0 {
                    return Err((refusal::UNUSED, number));
                }
                continue;
            }
            let slot = s.slots.get(usize::from(raw));
            match raw {
                128.. if wanted != slot_kind::CHOICE => return Err((refusal::CHOICE, number)),
                128.. => {}
                _ => match slot {
                    None => return Err((refusal::NO_SLOT, number)),
                    Some(slot) if slot.kind == slot_kind::EMPTY => {
                        return Err((refusal::EMPTY, number));
                    }
                    Some(slot) if slot.kind != wanted => return Err((refusal::KIND, number)),
                    Some(_) => {}
                },
            }
        }
        // While a board is open, only its referee may change anything.
        let outsider = s.board.is_open() && s.run.agent != s.board.head.referee;
        if outsider && tool.class() >= effect::SESSION && tool.entry.number != limit::KIT_POST {
            return Err((refusal::WORLD, 0));
        }
        self.ask_tool(app, tool, call)
    }

    /// The tool's own check. Posting belongs to the kit, so the board answers for it.
    fn ask_tool(&self, app: &dyn App, tool: &Tool, call: &Call) -> Result<(), Refusal> {
        if tool.entry.number == limit::KIT_POST {
            return self
                .s
                .board
                .check(&self.board_post(call))
                .map_err(|why| (why, 0));
        }
        app.check(&self.s, tool, call)
    }

    /// The post a call describes: kind, subject, heat, and whose newest post it answers.
    fn board_post(&self, call: &Call) -> Post {
        let board = &self.s.board;
        let byte = |at| call.value(at) as u8;
        let answers = match byte(3) {
            limit::NOBODY => post::NONE,
            // A named speaker who has not posted is a place past the end, which is refused.
            who => board.newest_of(who).unwrap_or(post::NONE - 1),
        };
        let (author, round) = (self.s.run.agent, board.head.round);
        Post {
            author,
            kind: byte(0),
            subject: byte(1),
            heat: byte(2),
            value: 0,
            round,
            answers,
        }
    }

    fn refuse(&mut self, (why, argument): Refusal) {
        self.seen().check = Some((why, argument));
        self.event(event::CHECK, why, argument, self.call.print as i16);
        self.stop(stop::REFUSED);
    }

    fn check(&mut self, app: &mut dyn App) {
        if self.s.world != self.proposal.world {
            self.stale(dropped::ANSWER, Stamp::of(&self.proposal));
            return self.stop(stop::STALE);
        }
        let is_call = self.proposal.kind == proposal::CALL;
        self.call = if is_call {
            self.resolve(app)
        } else {
            Call::default()
        };
        let verdict = match self.repeat(|live| live.checker, |r| &r.checks) {
            Some(recorded) => recorded,
            None if self.checker_off => (refusal::OK, 0),
            None => self
                .verdict(app, &self.call)
                .err()
                .unwrap_or((refusal::OK, 0)),
        };
        let program = self.s.program.clone();
        let tool = program.tool(self.call.tool).filter(|_| is_call);
        let args = self
            .call
            .args
            .iter()
            .map(|arg| words(&program, arg))
            .collect();
        let name = tool.map_or(String::new(), |tool| tool.name.clone());
        (self.seen().tool, self.seen().args) = (name, args);
        if verdict.0 != refusal::OK {
            return self.refuse(verdict);
        }
        self.seen().check = Some(verdict);
        self.event(event::CHECK, refusal::OK, 0, self.call.print as i16);
        if !is_call {
            (self.s.run.state, self.s.line) = (state::SAY, self.proposal.tool);
            return;
        }
        self.s.run.tool = self.call.tool;
        let line = self.s.view().ready_line().filter(|at| {
            (self.s.plan[*at].tool, self.s.plan[*at].args)
                == (self.proposal.tool, self.proposal.args)
        });
        self.s.run.plan_line = line.map_or(plan::NO_LINE, |at| at as u8);
        (self.s.run.slices, self.retries) = (0, tool.map_or(0, |tool| tool.entry.retries));
        self.s.run.state = state::ACT;
        if let Some(tool) = tool.filter(|tool| tool.class() == effect::LASTING) {
            self.need_consent(&program, tool);
        }
    }

    fn need_consent(&mut self, program: &Program, tool: &Tool) {
        let role = program.role(self.s.agent().role);
        let standing = role.is_some_and(|role| {
            let bit = role
                .tools
                .iter()
                .position(|at| program.tools[*at].entry.number == tool.entry.number);
            bit.is_some_and(|bit| role.entry.standing[bit / 8] & 1 << (bit % 8) != 0)
        });
        let covered = standing && self.s.standing && tool.entry.flags & tool_flag::ERASES == 0;
        self.s.consent = Consent {
            state: if covered {
                consent::STANDING
            } else {
                consent::ASKED
            },
            tool: tool.entry.number,
            epoch: self.s.run.epoch,
            world: self.s.run.world,
            print: self.call.print,
            ticks_left: role.map_or(0, |role| role.entry.question_ticks),
            step: self.s.run.step,
            zero: 0,
        };
        self.consent_event();
        if !covered {
            (self.waited, self.pad_told) = (0, 0);
            self.s.run.state = state::ASK;
        }
    }

    fn consent_event(&mut self) {
        let Consent {
            state, tool, print, ..
        } = self.s.consent;
        self.seen().consent.push(state);
        self.event(event::CONSENT, state, tool, print as i16);
    }

    /// The exact words on screen while the kit waits for a yes.
    pub fn question(&self) -> Option<String> {
        let tool = self
            .s
            .program
            .tool(self.call.tool)
            .filter(|_| self.s.run.state == state::ASK)?;
        let words: Vec<&str> = self.call.args.iter().map(|arg| arg.text.as_str()).collect();
        Some(
            format!("{} {}", tool.asks, words.join(" "))
                .trim_end()
                .to_string(),
        )
    }

    fn ask(&mut self, fresh: u8) {
        if self.pad != self.pad_told {
            self.pad_told = self.pad;
            self.event(event::INPUT, input::PAD, self.pad, 0);
        }
        if self.s.world != self.s.run.world {
            // The world moved under the question, so no answer to it can count.
            self.s.consent = Consent::default();
            self.stale(dropped::QUESTION, self.stamp());
            return self.stop(stop::STALE);
        }
        let first = self.waited == 0;
        self.waited = self.waited.saturating_add(1);
        let out_of_time = self.s.consent.ticks_left == 1;
        self.s.consent.ticks_left = self.s.consent.ticks_left.saturating_sub(1);
        // Only a new press counts, and not one from before the question could be read. So the
        // button that sent the request must come up once before it can say yes.
        let fresh = if first { 0 } else { fresh };
        if fresh & pad::NO != 0 {
            self.s.consent.state = consent::NO;
        } else if fresh & pad::YES != 0 {
            self.s.consent.state = consent::YES;
            self.s.run.flags |= run_flag::CONSENT;
            self.s.run.approved_print = self.s.consent.print;
        } else if out_of_time {
            self.event(event::TIME, 1, 0, 0);
            self.s.consent.state = consent::NO;
        }
        match self.s.consent.state {
            consent::YES => {
                self.consent_event();
                self.s.run.state = state::ACT;
            }
            consent::NO => {
                self.consent_event();
                self.stop(stop::DENIED);
            }
            _ => {}
        }
    }

    /// A lasting call needs a yes, or a standing yes, for this run, world, tool and exact words.
    fn consent_holds(&self, tool: &Tool, call: &Call) -> bool {
        let c = &self.s.consent;
        let answered = match c.state {
            consent::YES => true,
            consent::STANDING => tool.entry.flags & tool_flag::ERASES == 0,
            _ => false,
        };
        let stamp = (c.epoch, c.world) == (self.s.run.epoch, self.s.run.world);
        answered && stamp && (c.tool, c.print) == (tool.entry.number, call.print)
    }

    /// The checks that come right before a tool starts and right before it changes anything.
    fn may_act(&self, app: &dyn App, tool: &Tool) -> Result<(), Refusal> {
        let call = self.resolve(app);
        if self.checker_off {
            Ok(())
        } else if tool.class() == effect::LASTING && !self.consent_holds(tool, &call) {
            Err((refusal::CONSENT, 0))
        } else {
            self.ask_tool(app, tool, &call)
        }
    }

    fn act(&mut self, app: &mut dyn App) {
        let program = self.s.program.clone();
        // Only a disabled checker lets an unknown tool come this far. It does nothing.
        let Some(tool) = program.tool(self.call.tool) else {
            self.outcome = Outcome::failed(result::MISSING);
            self.s.run.state = state::NOTE;
            return;
        };
        if self.s.run.slices == 0 {
            if let Err(refused) = self.may_act(app, tool) {
                return self.refuse(refused);
            }
            if let Some(line) = self.s.plan.get_mut(usize::from(self.s.run.plan_line)) {
                line.state = plan::WORKING;
            }
            self.event(
                event::TOOL,
                self.call.tool,
                tool.entry.flags,
                self.call.print as i16,
            );
        }
        let quiet = tool.class() <= effect::READ;
        let recorded = self.repeat(|live| live.tools, |r| &r.results);
        let work = match recorded {
            // Only answers are repeated. A tool that changes something always runs.
            Some(outcome) if quiet => Work::Ready(outcome),
            _ if tool.entry.number == limit::KIT_POST => Work::Ready(Outcome::default()),
            _ => app.work(&self.s, tool, &self.call, self.s.run.slices),
        };
        self.s.run.slices += 1;
        let outcome = match work {
            Work::Ready(outcome) => outcome,
            Work::Working if self.s.run.slices < tool.entry.slices => return,
            Work::Working => {
                app.cancel(tool);
                Outcome::failed(result::SLOW)
            }
        };
        if outcome.code != result::OK && quiet && self.retries > 0 {
            (self.retries, self.s.run.slices) = (self.retries - 1, 0);
            return;
        }
        self.outcome = outcome;
        self.s.run.state = state::NOTE;
    }

    fn note(&mut self, app: &mut dyn App) {
        let program = self.s.program.clone();
        let tool = program.tool(self.call.tool);
        if self.s.world != self.s.run.world {
            self.drop_work(app);
            self.stale(dropped::RESULT, self.stamp());
            return self.stop(stop::STALE);
        }
        let mut outcome = std::mem::take(&mut self.outcome);
        if let Some(tool) = tool.filter(|tool| tool.class() >= effect::SESSION)
            && outcome.code == result::OK
        {
            if let Err(refused) = self.may_act(app, tool) {
                app.cancel(tool);
                return self.refuse(refused);
            }
            let recorded = self.repeat(|live| live.memory, |r| &r.results);
            outcome.code = match recorded.map(|old| old.code) {
                Some(code) if code != result::OK && tool.class() == effect::LASTING => code,
                _ => self.commit(app, tool, &outcome),
            };
            if self.s.consent.state == consent::YES {
                self.s.consent.state = consent::USED;
                self.s.run.flags &= !run_flag::CONSENT;
            }
            if outcome.code == result::OK {
                self.s.touch();
            }
        }
        self.keep(tool, outcome);
        self.s.run.state = state::OBSERVE;
    }

    fn commit(&mut self, app: &mut dyn App, tool: &Tool, outcome: &Outcome) -> u8 {
        if tool.entry.number != limit::KIT_POST {
            return app.commit(&mut self.s, tool, &self.call, outcome);
        }
        let post = self.board_post(&self.call);
        if self.s.board.post(post).is_err() {
            return result::FAILED;
        }
        self.s.agent().last_post = self.s.board.head.posts - 1;
        result::OK
    }

    /// Writes the result where the next card, the plan and the trace can see it.
    fn keep(&mut self, tool: Option<&Tool>, outcome: Outcome) {
        let worked = matches!(outcome.code, result::OK | result::REPEAT);
        let line = self.s.plan.get(usize::from(self.s.run.plan_line)).copied();
        let empty = self
            .s
            .slots
            .iter()
            .position(|slot| slot.kind == slot_kind::EMPTY);
        let first = match line {
            Some(line) if line.result_slot != plan::NO_LINE => Some(usize::from(line.result_slot)),
            _ => empty,
        };
        // A result is worth no more than the weakest thing it was made from.
        let weak = self.call.args.iter().map(|arg| arg.slot.origin);
        let origin = weak
            .filter(|o| matches!(*o, source::CLAIM | source::HEARD))
            .min()
            .unwrap_or(source::TOOL);
        let mut values = outcome.values.clone();
        let kinds: Vec<u8> = tool.map(|tool| tool.gives().collect()).unwrap_or_default();
        let mut code = outcome.code;
        if let (true, Some(first)) = (worked, first) {
            for (at, kind) in kinds.iter().enumerate() {
                match (&outcome.text, values.get(at)) {
                    (Some(text), _) if *kind == slot_kind::TEXT => {
                        if !self.s.set_text(first + at, origin, text) {
                            code = result::NO_ROOM;
                        }
                        values.insert(
                            at,
                            self.s.slots.get(first + at).map_or(0, |slot| slot.value),
                        );
                    }
                    (_, Some(value)) => self.s.set(first + at, *kind, origin, *value),
                    _ => {}
                }
            }
        }
        if let Some(line) = self.s.plan.get_mut(usize::from(self.s.run.plan_line)) {
            line.state = if worked { plan::DONE } else { plan::FAILED };
        }
        if !worked {
            self.skip_after_failure();
        }
        let value = values.first().copied().unwrap_or(0);
        let mut print = self.call.print.to_le_bytes().to_vec();
        print.push(code);
        print.extend(values.iter().flat_map(|value| value.to_le_bytes()));
        let print = crc16(&print);
        let run = &mut self.s.run;
        run.no_change = if print == run.last_print {
            run.no_change + 1
        } else {
            0
        };
        (run.last_print, run.result, run.value) = (print, code, value);
        let number = self.call.tool;
        let agent = self.s.agent();
        (agent.last_tool, agent.last_result) = (number, code);
        self.s.recent.rotate_right(1);
        self.s.recent[0] = CardStep {
            tool: number,
            result: code,
            value,
        };
        // Byte b holds a small second result. A larger one follows as data.
        let second = values.get(1).copied();
        let small = second.map_or(Some(0), |v| u8::try_from(v).ok().filter(|v| *v < 255));
        self.event(event::RESULT, code, small.unwrap_or(255), value);
        if let (None, Some(second)) = (small, second) {
            self.trace.data(&second.to_le_bytes());
        }
        for change in std::mem::take(&mut self.s.saves.changes) {
            self.seen().saved = true;
            self.event(event::MEMORY, change.key, change.source, change.crc as i16);
        }
        self.tell_posts();
        self.seen().result = Some(Outcome {
            code,
            values,
            text: outcome.text,
        });
    }

    /// A line that depends on a failed or skipped line is skipped.
    fn skip_after_failure(&mut self) {
        for at in 0..self.s.plan.len() {
            let needs = self
                .s
                .plan
                .get(usize::from(self.s.plan[at].needs))
                .map(|line| line.state);
            if self.s.plan[at].state == plan::WAITING
                && matches!(needs, Some(plan::FAILED | plan::SKIPPED))
            {
                self.s.plan[at].state = plan::SKIPPED;
            }
        }
    }

    /// Two events for a post: what, where and value, then the seven bytes after the author.
    fn tell_posts(&mut self) {
        if !matches!(self.call.tool, limit::KIT_POST)
            && self.s.run.agent != self.s.board.head.referee
        {
            return;
        }
        let Some(post) = self.s.board.posts.last().copied() else {
            return;
        };
        if post.author == self.s.run.agent && self.s.run.result == result::OK {
            self.event(
                event::POST,
                post.kind,
                self.s.board.head.posts - 1,
                post.value,
            );
            self.trace.data(&post.encode()[1..]);
        }
    }

    fn say(&mut self) {
        let reason = match self.proposal.kind {
            proposal::DONE => stop::DONE,
            proposal::ASK => stop::ASKED,
            proposal::CANNOT => stop::CANNOT,
            proposal::SAY => {
                self.s.said = true;
                if self.s.goal_met() {
                    stop::DONE
                } else {
                    stop::UNCHANGED
                }
            }
            _ => stop::UNCHANGED,
        };
        self.stop(reason);
    }
}

/// The next number in a 16-bit count that skips zero.
fn after(number: u16) -> u16 {
    number.checked_add(1).unwrap_or(1)
}

pub const MONTHS: [&str; 12] = [
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];

/// A value as a person reads it. A day is the day number, then the month number.
pub fn words(program: &Program, arg: &Arg) -> String {
    let value = arg.slot.value;
    match arg.slot.kind {
        slot_kind::EMPTY => "?".into(),
        slot_kind::TEXT => format!("\"{}\"", arg.text),
        slot_kind::DAY => {
            let [day, month] = value.to_le_bytes();
            let month = MONTHS
                .get(usize::from(month).wrapping_sub(1))
                .unwrap_or(&"?");
            format!("{day} {month}")
        }
        slot_kind::CHOICE | slot_kind::ITEM => {
            let name = u8::try_from(value)
                .ok()
                .and_then(|value| program.word_for(value));
            name.map_or(value.to_string(), str::to_string)
        }
        _ => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::examples::garden::{GATE, SHED, cue};
    use super::super::examples::{Bench, Setup};
    use super::super::machines::{C64, NES};
    use super::*;

    fn run_to(bench: &mut Bench, state: u8) {
        while bench.kit.s.run.state != state {
            assert!(bench.kit.running(), "never reached state {state}");
            bench.step();
        }
    }

    #[test]
    fn a_result_for_an_older_world_is_dropped_before_it_changes_anything() {
        let setup = Setup {
            drag: 2,
            ..Setup::new("garden", &NES)
        };
        let mut bench = setup.bench().unwrap();
        bench.start(0, "stop-thief");
        bench.kit.cue(&mut *bench.app, cue::GONE, 0);
        run_to(&mut bench, state::ACT);
        bench.step();
        bench.kit.cue(&mut *bench.app, cue::ESCAPED, SHED.into());
        bench.settle(100);
        let last = bench.kit.trace.events[bench.kit.trace.events.len() - 2];
        assert_eq!((last.kind, last.a), (event::STALE, dropped::RESULT));
        assert_eq!(
            (bench.kit.s.run.stop, bench.kit.s.agents[0].target),
            (stop::STALE, 0)
        );
    }

    #[test]
    fn standing_consent_never_covers_erasing_even_in_a_bad_table() {
        let mut bench = Setup::new("garden", &NES).bench().unwrap();
        let mut program = (*bench.kit.s.program).clone();
        program.roles[0].entry.standing = [0xFF; 4];
        bench.kit.s.program = Rc::new(program);
        bench.kit.s.standing = true;
        bench.start(0, "clear-garden");
        bench.settle(100);
        assert_eq!(bench.kit.s.run.state, state::ASK);
    }

    #[test]
    fn a_card_drops_guesses_first_then_hearsay_and_says_so() {
        let mut bench = Setup::new("garden", &NES).bench().unwrap();
        let byte = |key, source, trust| {
            let guess = matches!(source, source::CLAIM | source::HEARD);
            let agent = if guess { 0 } else { limit::NO_AGENT };
            let last_session = if guess { 9 } else { 0 };
            Memory {
                agent,
                trust,
                last_session,
                ..Memory::new(key, memory_kind::BYTE, source, &[key])
            }
        };
        let records = [
            byte(1, source::CLAIM, trust::CLAIM),
            byte(2, source::HEARD, trust::CLAIM),
            byte(3, source::RULE, trust::CHECKED),
            byte(4, source::PLAYER, trust::CONFIRMED),
            byte(5, source::PLAYER, trust::CONFIRMED),
        ];
        let keys = |card: &[u8]| [48, 52, 56, 60].map(|at| card[at]);
        for (at, record) in (1..).zip(records) {
            assert_eq!(bench.kit.s.card()[0], card::VERSION);
            bench.kit.s.saves.write(record, at, 1).unwrap();
        }
        let card = bench.kit.s.card();
        assert_eq!(
            (card[0], keys(&card)),
            (card::VERSION | card::LEFT_OUT, [4, 5, 3, 2])
        );
        assert_eq!(card[49], source::PLAYER | trust::CONFIRMED << 4);
    }

    #[test]
    fn a_result_is_worth_no_more_than_its_weakest_input() {
        let mut bench = Setup::new("first", &C64).bench().unwrap();
        bench.start(0, "answer-request");
        bench.kit.read(&mut *bench.app, "DIVIDE 90 BY 7");
        bench.kit.s.slots[1].origin = source::CLAIM;
        bench.settle(100);
        assert_eq!(
            bench.kit.s.slots[2],
            Slot {
                kind: slot_kind::NUMBER,
                origin: source::CLAIM,
                value: 12
            }
        );
    }

    #[test]
    fn every_place_on_the_card_follows_the_layout() {
        let mut bench = Setup::new("garden", &NES).bench().unwrap();
        super::super::runs::look(&mut bench, 0, cue::ARRIVED, GATE);
        let card = &bench.kit.steps[0].card;
        let head = CardHead::decode(&card[..16]).unwrap();
        assert_eq!(
            (card.len(), head.length, head.goal, head.steps_left),
            (64, 64, 1, 2)
        );
        assert_eq!((head.tool_count, head.tools), (7, [0x7F, 0, 0, 0]));
        assert_eq!(card[20..24], [slot_kind::ITEM, source::RULE, GATE, 0]);
    }
}
