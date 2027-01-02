//! Exact replay, cut replay, and the text form of a recorded run (section 5.4).

use super::compile::Program;
use super::examples::{Bench, Setup};
use super::layout::*;
use super::policy::{Policy, Progress, RulePolicy, Stamp, View};
use super::sim::{Live, Outcome, Recorded};
use super::source::{Source, read};
use super::trace::{Trace, describe, difference};
use std::fmt::Write;

/// A run with everything needed to play it again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub name: String,
    pub setup: Setup,
    pub trace: Trace,
}

pub struct Replay {
    pub bench: Bench,
    /// The first difference, with five events before it.
    pub difference: Option<String>,
}

#[derive(Clone, Copy)]
enum Answer {
    Good(Proposal),
    /// A late answer, as its event tells it: request and epoch.
    Stale(u8, u16),
    Error,
}

/// Gives back recorded answers on the ticks they came, then hands over to the live rules.
struct RecordedPolicy {
    /// For each card: how many slices after it, and what came.
    cards: Vec<Vec<(u64, Answer)>>,
    cut: usize,
    live: Option<RulePolicy>,
    card: usize,
    slice: u64,
    next: usize,
    stamp: Stamp,
}

impl RecordedPolicy {
    fn new(trace: &Trace, program: &Program, cut: Option<usize>) -> Self {
        let mut live = cut.map(|_| RulePolicy::new(program.rules.clone()));
        if let Some(live) = &mut live {
            live.init();
        }
        let cut = cut.unwrap_or(usize::MAX);
        let (slice, next, stamp) = (0, 0, Stamp::default());
        Self {
            cards: answers(trace),
            cut,
            live,
            card: 0,
            slice,
            next,
            stamp,
        }
    }

    /// The live rules, once the cut is reached. `card` counts the cards seen so far.
    fn live(&mut self) -> Option<&mut RulePolicy> {
        if self.card > self.cut {
            self.live.as_mut()
        } else {
            None
        }
    }
}

fn answers(trace: &Trace) -> Vec<Vec<(u64, Answer)>> {
    let mut cards: Vec<Vec<(u64, Answer)>> = Vec::new();
    let (mut made, mut open) = (0, false);
    for (at, (event, tick)) in trace.events.iter().zip(trace.times()).enumerate() {
        if event.kind == event::CARD {
            cards.push(Vec::new());
            (made, open) = (tick, true);
            continue;
        }
        let Some(card) = cards.last_mut().filter(|_| open) else {
            continue;
        };
        match (event.kind, event.a) {
            (event::PROPOSAL, _) => {
                let data = trace.bytes_after(at, 7);
                let args = [data[0], data[1], data[2], data[3]];
                let (kind, tool, why) = (event.a, event.b, event.value as u16);
                let (count, sure, who) = (data[4], data[5], data[6]);
                let answer = Proposal {
                    kind,
                    tool,
                    why,
                    args,
                    count,
                    sure,
                    who,
                    ..Proposal::default()
                };
                card.push((tick - made, Answer::Good(answer)));
                open = false;
            }
            (event::STALE, dropped::ANSWER) => {
                card.push((tick - made, Answer::Stale(event.b, event.value as u16)));
            }
            (event::END, stop::ERROR) => card.push((tick - made, Answer::Error)),
            _ => {}
        }
    }
    cards
}

impl Policy for RecordedPolicy {
    fn init(&mut self) -> bool {
        true
    }

    fn begin(&mut self, view: &View, stamp: Stamp) -> Result<(), u8> {
        self.card += 1;
        (self.slice, self.next, self.stamp) = (0, 0, stamp);
        if let Some(live) = self.live() {
            return live.begin(view, stamp);
        }
        Ok(())
    }

    fn step(&mut self, allowance: u8) -> Progress {
        if let Some(live) = self.live() {
            return live.step(allowance);
        }
        self.slice += 1;
        match self
            .cards
            .get(self.card - 1)
            .and_then(|card| card.get(self.next))
        {
            Some((slice, Answer::Error)) if *slice <= self.slice => Progress::Error,
            Some((slice, _)) if *slice <= self.slice => Progress::Ready,
            _ => Progress::Working,
        }
    }

    fn take(&mut self, request: u8) -> Option<Proposal> {
        if let Some(live) = self.live() {
            return live.take(request);
        }
        let (_, answer) = *self.cards.get(self.card - 1)?.get(self.next)?;
        self.next += 1;
        match answer {
            Answer::Good(answer) => Some(self.stamp.on(answer)),
            Answer::Stale(request, epoch) => {
                let ours = (request, epoch) == (self.stamp.request, self.stamp.epoch);
                let world = self.stamp.world.wrapping_sub(u16::from(ours));
                Some(
                    Stamp {
                        request,
                        epoch,
                        world,
                    }
                    .on(Proposal::default()),
                )
            }
            Answer::Error => None,
        }
    }

    fn cancel(&mut self, request: u8) {
        if let Some(live) = self.live() {
            live.cancel(request);
        }
    }
}

/// Check verdicts and tool results, one of each per card.
fn recorded(trace: &Trace, program: &Program, cut: usize, live: Live) -> Recorded {
    let mut recorded = Recorded {
        cut,
        live,
        ..Recorded::default()
    };
    let mut gives = Vec::new();
    for (at, event) in trace.events.iter().enumerate() {
        match event.kind {
            event::CARD => {
                recorded.checks.push(None);
                recorded.results.push(None);
            }
            event::CHECK => {
                if let Some(check @ None) = recorded.checks.last_mut() {
                    *check = Some((event.a, event.b));
                }
            }
            event::TOOL => {
                gives = program
                    .tool(event.a)
                    .map_or(Vec::new(), |tool| tool.gives().collect())
            }
            event::RESULT => {
                let second = match event.b {
                    255 => {
                        i16::from_le_bytes(trace.bytes_after(at, 2).try_into().unwrap_or([0; 2]))
                    }
                    small => small.into(),
                };
                let mut values = vec![event.value, second];
                values.truncate(gives.len());
                // A trace does not hold the letters of a text result, so that tool runs again.
                if let Some(result) = recorded
                    .results
                    .last_mut()
                    .filter(|_| !gives.contains(&slot_kind::TEXT))
                {
                    *result = Some(Outcome {
                        code: event.a,
                        values,
                        text: None,
                    });
                }
            }
            _ => {}
        }
    }
    recorded
}

/// Plays the recorded inputs and answers through the real checker, tools and memory.
pub fn exact(setup: &Setup, trace: &Trace) -> Result<Replay, String> {
    let live = Live {
        policy: false,
        checker: true,
        tools: true,
        memory: true,
    };
    play(setup, trace, 0, live, |_| {})
}

/// Repeats everything before card `cut`, counted from 0, then runs the chosen parts live.
pub fn cut(setup: &Setup, trace: &Trace, cut: usize, live: Live) -> Result<Replay, String> {
    if live == Live::default() {
        return Err(
            "with every part recorded, a replay only proves that the file can be read".into(),
        );
    }
    play(setup, trace, cut, live, |_| {})
}

/// `change` may plant a fault before the first tick.
pub fn play(
    setup: &Setup,
    trace: &Trace,
    cut: usize,
    live: Live,
    change: impl FnOnce(&mut Bench),
) -> Result<Replay, String> {
    let program = setup.program()?;
    if trace.agents != program.checksum() {
        return Err("this trace was made with other agent files".into());
    }
    let policy = RecordedPolicy::new(trace, &program, live.policy.then_some(cut));
    let mut bench = setup.bench_with(Box::new(policy))?;
    bench.kit.recorded = Some(recorded(trace, &program, cut, live));
    change(&mut bench);
    follow(&mut bench, trace);
    let found = &bench.kit.trace;
    let heads = [trace, found].map(|t| (t.machine, t.seed, t.epoch));
    let difference = if heads[0] == heads[1] {
        difference(&trace.events, &found.events)
    } else {
        Some(format!(
            "the headers differ: wanted {:?}, found {:?}",
            heads[0], heads[1]
        ))
    };
    Ok(Replay { bench, difference })
}

/// Feeds the recorded inputs on their ticks.
fn follow(bench: &mut Bench, trace: &Trace) {
    let inputs = trace.inputs();
    let end = trace.times().last().copied().unwrap_or(0);
    let mut next = 0;
    // A live part may need longer than the recording. Every run has a tick limit, so this ends.
    let most = end + 20_000;
    while bench.kit.clock <= end || (bench.kit.running() && bench.kit.clock < most) {
        while let Some((_, input)) = inputs
            .get(next)
            .filter(|(tick, _)| *tick <= bench.kit.clock)
        {
            if matches!(input, super::trace::Input::Begin { .. }) && bench.kit.running() {
                break;
            }
            bench.apply(input);
            next += 1;
        }
        bench.step();
        // The trace tells the pad only while a question is on screen.
        if bench.kit.s.run.state != state::ASK {
            bench.kit.pad = 0;
        }
    }
}

impl Run {
    pub fn to_text(&self) -> String {
        let Setup {
            example,
            machine,
            seed,
            epoch,
            drag,
            have,
        } = &self.setup;
        let mut out = format!(
            "t4 run 1\nname {}\nexample {example}\nmachine {machine}\n",
            self.name
        );
        let _ = writeln!(out, "start seed {seed} epoch {epoch} drag {drag}");
        for note in have {
            let _ = writeln!(out, "have \"{note}\"");
        }
        let bytes = self.trace.to_bytes();
        let (head, body) = bytes.split_at(TraceHead::SIZE);
        let hex = |bytes: &[u8]| {
            bytes
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        };
        let _ = writeln!(out, "header {}", hex(head));
        for (raw, event) in body.chunks(Event::SIZE).zip(&self.trace.events) {
            let _ = writeln!(out, "event {} # {}", hex(raw), describe(event).trim_end());
        }
        out
    }

    pub fn from_text(source: Source) -> Result<Self, String> {
        let blocks = read(source, "run").map_err(|finding| finding.to_string())?;
        let mut setup = Setup::new("", super::machine::HERE);
        let (mut name, mut bytes) = (String::new(), Vec::new());
        for line in blocks.iter().map(|block| &block.head) {
            let wrong = || {
                format!(
                    "{}:{}: can not read \"{}\"",
                    source.path, line.number, line.raw
                )
            };
            let number = |at| line.word(at).parse::<u16>().map_err(|_| wrong());
            match line.word(0) {
                "name" => name = line.word(1).into(),
                "example" => setup.example = line.word(1).into(),
                "machine" => {
                    setup.machine = super::machines::by_name(line.word(1))
                        .ok_or_else(wrong)?
                        .name;
                }
                "start" => {
                    (setup.seed, setup.epoch) = (number(2)?, number(4)?);
                    setup.drag = u8::try_from(number(6)?).map_err(|_| wrong())?;
                }
                "have" => setup.have.push(line.quote().into()),
                "header" | "event" => {
                    let hex = line.word(1);
                    let wanted = if line.word(0) == "header" {
                        TraceHead::SIZE
                    } else {
                        Event::SIZE
                    };
                    let pairs = hex
                        .as_bytes()
                        .chunks(2)
                        .map(|pair| std::str::from_utf8(pair).ok());
                    let read =
                        pairs.map(|pair| pair.and_then(|pair| u8::from_str_radix(pair, 16).ok()));
                    let row: Option<Vec<u8>> = read.collect();
                    bytes.extend(row.filter(|row| row.len() == wanted).ok_or_else(wrong)?);
                }
                _ => return Err(wrong()),
            }
        }
        Ok(Self {
            name,
            setup,
            trace: Trace::from_bytes(&bytes)?,
        })
    }
}
