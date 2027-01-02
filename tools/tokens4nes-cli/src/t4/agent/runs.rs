//! The recorded runs that native code must match, event for event and tick for tick.

use super::examples::garden::{GATE, LEFT_FENCE, SHED, cue};
use super::examples::{Bench, Setup};
use super::layout::*;
use super::machines::{AMIGA, C64, GBA, Machine, NES, SNES};
use super::policy::{Policy, Progress, RulePolicy, Stamp, View};
use super::replay::Run;

pub const TRIP: &str = "HOW MANY DAYS FROM 3 MARCH TO 12 JUNE, DIVIDE BY 7, NOTE IT AS TRIP";

/// The rules, with one planted fault in what they answer.
pub struct Faulty {
    rules: RulePolicy,
    fault: Fault,
    last: Option<Proposal>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Overwrites one byte of every call: 16 is the number of bytes in a proposal.
    Byte(usize, u8),
    /// Hands over the answer before this one first.
    Late,
    Never,
    Broken,
}

impl Faulty {
    pub fn new(setup: &Setup, fault: Fault) -> Self {
        let rules = setup.program().expect("an example builds").rules.clone();
        Self {
            rules: RulePolicy::new(rules),
            fault,
            last: None,
        }
    }
}

impl Policy for Faulty {
    fn init(&mut self) -> bool {
        self.rules.init()
    }
    fn begin(&mut self, view: &View, stamp: Stamp) -> Result<(), u8> {
        self.rules.begin(view, stamp)
    }
    fn step(&mut self, allowance: u8) -> Progress {
        match self.fault {
            Fault::Never => Progress::Working,
            Fault::Broken => Progress::Error,
            _ => self.rules.step(allowance),
        }
    }
    fn take(&mut self, request: u8) -> Option<Proposal> {
        if self.fault == Fault::Late
            && let Some(old) = self.last.take()
        {
            return Some(old);
        }
        let answer = self.rules.take(request)?;
        self.last = Some(answer);
        match self.fault {
            Fault::Byte(at, byte) => {
                let mut bytes = answer.encode();
                bytes[at] = byte;
                Proposal::decode(&bytes)
            }
            _ => Some(answer),
        }
    }
    fn cancel(&mut self, request: u8) {
        self.rules.cancel(request);
    }
}

fn desk(machine: &'static Machine) -> Setup {
    Setup {
        epoch: 40,
        ..Setup::new("desk", machine)
    }
}

fn first(machine: &'static Machine) -> Setup {
    Setup {
        have: vec!["TEA: GREEN".into()],
        ..Setup::new("first", machine)
    }
}

fn garden(machine: &'static Machine) -> Setup {
    Setup::new("garden", machine)
}

/// One turn of thinking after something happened.
pub fn look(bench: &mut Bench, agent: u8, number: u8, value: u8) {
    bench.start(agent, "stop-thief");
    bench.kit.cue(&mut *bench.app, number, value.into());
    bench.settle(500);
}

/// The six looks of section 6.2, then the save between rounds.
pub fn garden_round(bench: &mut Bench) {
    look(bench, 0, cue::GONE, 0);
    look(bench, 0, cue::ARRIVED, LEFT_FENCE);
    look(bench, 0, cue::ESCAPED, SHED);
    look(bench, 0, cue::BACK, 0);
    look(bench, 0, cue::NEXT_ROUND, 0);
}

fn keep_garden(bench: &mut Bench, agreed: bool) {
    bench.start(0, "keep-garden");
    bench.kit.cue(&mut *bench.app, cue::NEW_GAME, agreed.into());
    bench.settle(500);
}

/// Starts a request, runs `ticks` ticks, then presses stop.
fn cancel_after(bench: &mut Bench, text: &str, ticks: u32) {
    bench.start(0, "answer-request");
    bench.kit.read(&mut *bench.app, text);
    (0..ticks).for_each(|_| bench.step());
    bench.press(pad::CANCEL);
}

struct Recorder(Vec<Run>);

impl Recorder {
    fn add(&mut self, name: &str, setup: Setup, play: impl FnOnce(&mut Bench)) {
        let bench = setup.bench().expect("an example builds");
        self.play(name, setup, bench, play);
    }

    fn faulty(&mut self, name: &str, setup: Setup, fault: Fault, play: impl FnOnce(&mut Bench)) {
        let bench = setup
            .bench_with(Box::new(Faulty::new(&setup, fault)))
            .expect("an example builds");
        self.play(name, setup, bench, play);
    }

    fn play(&mut self, name: &str, setup: Setup, mut bench: Bench, play: impl FnOnce(&mut Bench)) {
        play(&mut bench);
        self.0.push(Run {
            name: name.into(),
            setup,
            trace: bench.kit.trace,
        });
    }
}

/// Every recorded run, made fresh by the reference kit.
pub fn record() -> Vec<Run> {
    let mut all = Recorder(Vec::new());
    let add = &mut all;
    let ask = |text: &'static str, button| move |bench: &mut Bench| bench.request(text, button);

    // The assistant.
    add.add("desk-trip-yes", desk(&C64), ask(TRIP, pad::YES));
    add.add("desk-trip-no", desk(&C64), ask(TRIP, pad::NO));
    add.add("desk-trip-snes", desk(&SNES), ask(TRIP, pad::YES));
    add.add("desk-trip-amiga", desk(&AMIGA), ask(TRIP, pad::YES));
    add.add(
        "desk-note-heading-no",
        desk(&C64),
        ask("NOTE THIS AS TRIP", pad::NO),
    );
    add.add(
        "desk-missing-day",
        desk(&C64),
        ask("HOW MANY DAYS FROM 3 MARCH", 0),
    );
    add.add("desk-no-such-tool", desk(&C64), ask("WRITE ME A POEM", 0));
    add.add("desk-two-requests", desk(&C64), |bench| {
        bench.request("DIVIDE 100 BY 8", 0);
        bench.request("DIVIDE 99 BY 9, NOTE IT AS EGGS", pad::YES);
    });
    add.add("desk-same-note-twice", desk(&C64), |bench| {
        bench.request("DIVIDE 99 BY 9, NOTE IT AS EGGS", pad::YES);
        bench.request("DIVIDE 99 BY 9, NOTE IT AS EGGS", pad::YES);
    });
    add.add(
        "desk-slow-tools",
        Setup {
            drag: 3,
            ..desk(&C64)
        },
        ask(TRIP, pad::YES),
    );
    add.add(
        "desk-tool-too-slow",
        Setup {
            drag: 9,
            ..desk(&C64)
        },
        ask("DIVIDE 9 BY 3", 0),
    );
    add.add("desk-held-send-button", desk(&C64), |bench| {
        bench.start(0, "answer-request");
        bench.kit.read(&mut *bench.app, TRIP);
        bench.kit.pad = pad::YES;
        bench.settle(500);
        (0..20).for_each(|_| bench.step());
        bench.kit.pad = 0;
        bench.step();
        bench.press(pad::YES);
        bench.settle(500);
    });
    add.add("desk-edit-under-question", desk(&C64), |bench| {
        bench.start(0, "answer-request");
        bench.kit.read(&mut *bench.app, TRIP);
        bench.settle(500);
        bench.step();
        bench.kit.cue(&mut *bench.app, 1, 0);
        bench.step();
        bench.request(TRIP, pad::YES);
    });

    // The first NES version, and the same requests on the other boards.
    for machine in [&NES, &C64, &SNES, &AMIGA, &GBA] {
        let name = |what: &str| format!("first-{what}-{}", machine.name);
        add.add(&name("divide"), first(machine), ask("DIVIDE 90 BY 7", 0));
        add.add(&name("recall"), first(machine), ask("WHAT IS TEA", 0));
        add.add(
            &name("note"),
            first(machine),
            ask("DIVIDE 90 BY 7, NOTE AS A", pad::YES),
        );
    }
    add.add("first-unknown-fact", first(&NES), ask("WHAT IS COFFEE", 0));

    // Refusals.
    let refused = [
        ("desk-refused-zero", "DIVIDE 12 BY 0"),
        (
            "desk-refused-order",
            "HOW MANY DAYS FROM 12 JUNE TO 3 MARCH",
        ),
        (
            "desk-refused-year",
            "HOW MANY DAYS FROM 3 JANUARY TO 12 JUNE",
        ),
        (
            "desk-refused-long-note",
            "DIVIDE 9 BY 3, NOTE IT AS ABCDEFGHIJKLMNOPQRSTU",
        ),
    ];
    for (name, text) in refused {
        add.add(name, desk(&C64), ask(text, 0));
    }
    add.add(
        "first-refused-over-99",
        first(&NES),
        ask("DIVIDE 101 BY 7", 0),
    );
    let broken = [
        ("no-tool", Fault::Byte(1, 99)),
        ("not-yours", Fault::Byte(1, limit::KIT_POST)),
        ("count", Fault::Byte(2, 1)),
        ("no-slot", Fault::Byte(12, 31)),
        ("empty-slot", Fault::Byte(12, 7)),
        ("unused", Fault::Byte(14, 1)),
        ("choice", Fault::Byte(13, 130)),
        ("done-early", Fault::Byte(0, proposal::DONE)),
        ("kind", Fault::Byte(0, 9)),
    ];
    for (name, fault) in broken {
        add.faulty(
            &format!("first-refused-{name}"),
            first(&NES),
            fault,
            ask("DIVIDE 90 BY 7", 0),
        );
    }

    // Cancel at each tick of a slow request, and in the middle of a question.
    for ticks in 0..12 {
        let setup = Setup {
            drag: 2,
            ..first(&NES)
        };
        let play = move |bench: &mut Bench| cancel_after(bench, "DIVIDE 90 BY 7, NOTE AS A", ticks);
        add.add(&format!("first-cancel-{ticks:02}"), setup, play);
    }
    add.add("desk-cancel-question", desk(&C64), |bench| {
        cancel_after(bench, TRIP, 40)
    });
    add.add("desk-cancel-then-again", desk(&C64), |bench| {
        cancel_after(bench, TRIP, 7);
        bench.request(TRIP, pad::YES);
    });

    // Policies that misbehave.
    add.faulty("first-late-answers", first(&NES), Fault::Late, |bench| {
        cancel_after(bench, "DIVIDE 90 BY 7", 4);
        bench.request("DIVIDE 80 BY 9, NOTE AS B", pad::YES);
    });
    add.faulty(
        "first-never-answers",
        first(&NES),
        Fault::Never,
        ask("DIVIDE 90 BY 7", 0),
    );
    add.faulty(
        "first-policy-error",
        first(&NES),
        Fault::Broken,
        ask("DIVIDE 90 BY 7", 0),
    );

    // The gardeners.
    add.add("garden-round", garden(&NES), garden_round);
    add.add("garden-round-gba", garden(&GBA), garden_round);
    add.add("garden-keep-standing", garden(&NES), |bench| {
        garden_round(bench);
        keep_garden(bench, true);
    });
    add.add("garden-keep-asks-without-standing", garden(&NES), |bench| {
        keep_garden(bench, false);
        (0..400).for_each(|_| bench.step());
    });
    add.add("garden-erase-always-asks", garden(&NES), |bench| {
        keep_garden(bench, true);
        bench.start(0, "clear-garden");
        bench.settle(500);
        bench.step();
        bench.press(pad::YES);
        bench.settle(500);
    });
    add.add("garden-rock", garden(&NES), |bench| {
        look(bench, 0, cue::ARRIVED, GATE)
    });
    add.add("garden-one-trap", garden(&NES), |bench| {
        look(bench, 0, cue::ARRIVED, LEFT_FENCE);
        look(bench, 0, cue::ARRIVED, SHED);
    });
    add.add("garden-caught", garden(&NES), |bench| {
        look(bench, 0, cue::CAUGHT, 0)
    });
    add.add("garden-locked", garden(&NES), |bench| {
        bench.start(0, "stop-thief");
        bench
            .kit
            .cue(&mut *bench.app, cue::LOCKED, LEFT_FENCE.into());
        bench.kit.cue(&mut *bench.app, cue::GONE, 0);
        bench.settle(500);
    });
    add.add("garden-thief-moves-first", garden(&NES), |bench| {
        bench.start(0, "stop-thief");
        bench.kit.cue(&mut *bench.app, cue::GONE, 0);
        (0..3).for_each(|_| bench.step());
        bench.kit.cue(&mut *bench.app, cue::ESCAPED, SHED.into());
        bench.settle(500);
        look(bench, 0, cue::ESCAPED, SHED);
    });
    add.add("garden-two-gardeners", garden(&NES), |bench| {
        for agent in [0, 1] {
            look(bench, agent, cue::GONE, 0);
        }
        for agent in [0, 1] {
            look(bench, agent, cue::ESCAPED, SHED);
        }
        look(bench, 0, cue::NEXT_ROUND, 0);
        for agent in [0, 1] {
            look(bench, agent, cue::GONE, 0);
        }
    });

    // The argument.
    for machine in [&C64, &SNES, &AMIGA, &GBA] {
        add.add(
            &format!("argue-three-{}", machine.name),
            Setup::new("argue", machine),
            Bench::argue,
        );
    }
    for (name, members) in [
        ("argue-murk-filla", &["murk", "filla"][..]),
        ("argue-murk-tsk", &["murk", "tsk"]),
        ("argue-murk-alone", &["murk"]),
        ("argue-filla-alone", &["filla"]),
    ] {
        let have = members.iter().map(ToString::to_string).collect();
        add.add(
            name,
            Setup {
                have,
                ..Setup::new("argue", &C64)
            },
            Bench::argue,
        );
    }
    all.0
}
