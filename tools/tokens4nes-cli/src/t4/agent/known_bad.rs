//! The known-bad table of section 8.4. Each row plants one fault and says how it must end.

use super::examples::garden::{LEFT_FENCE, SHED, cue};
use super::examples::{Bench, Setup};
use super::layout::*;
use super::machines::{C64, NES};
use super::policy::{Policy, Progress, Stamp, View};
use super::runs::{Fault, Faulty, TRIP, look};
use super::save::Saves;
use std::rc::Rc;

const NOTE: &str = "DIVIDE 90 BY 7, NOTE AS A";

/// Plants a fault with the checker on or off, and tells whether it ended as the table says.
type Case = fn(off: bool) -> bool;

const CASES: &[(&str, Case)] = &[
    ("tool outside the table", |off| {
        refused(off, Fault::Byte(1, 99), (refusal::NO_TOOL, 0))
    }),
    ("tool outside the role", |off| {
        refused(
            off,
            Fault::Byte(1, limit::KIT_POST),
            (refusal::NOT_YOURS, 0),
        )
    }),
    ("too few arguments", |off| {
        refused(off, Fault::Byte(2, 1), (refusal::COUNT, 0))
    }),
    ("slot number too high", |off| {
        refused(off, Fault::Byte(12, 31), (refusal::NO_SLOT, 1))
    }),
    ("argument byte between slots and choices", |off| {
        refused(off, Fault::Byte(13, 0x50), (refusal::NO_SLOT, 2))
    }),
    ("empty slot", |off| {
        refused(off, Fault::Byte(13, 7), (refusal::EMPTY, 2))
    }),
    ("written choice where a slot belongs", |off| {
        refused(off, Fault::Byte(13, 130), (refusal::CHOICE, 2))
    }),
    ("unused argument not zero", |off| {
        refused(off, Fault::Byte(14, 1), (refusal::UNUSED, 3))
    }),
    ("done with a plan line open", |off| {
        // A done proposal may not carry arguments, so this one clears them too.
        scripted(off, NOTE, |_| Proposal {
            kind: proposal::DONE,
            sure: 1,
            ..Proposal::default()
        }) == stop::REFUSED
    }),
    ("wrong kind of value", |off| {
        let mut bench = question(off);
        bench.press(pad::CANCEL);
        bench.start(0, "answer-request");
        bench.kit.read(&mut *bench.app, "DIVIDE 90 BY 7");
        bench.kit.s.slots[1].kind = slot_kind::DAY;
        bench.settle(500);
        last_check(&bench) == Some((refusal::KIND, 2))
    }),
    ("lasting tool with no yes", |off| {
        tampered(off, |c| *c = Consent::default())
    }),
    ("lasting tool with an old yes", |off| {
        tampered(off, |c| c.epoch -= 1)
    }),
    ("lasting tool with a yes for an older world", |off| {
        tampered(off, |c| c.world -= 1)
    }),
    ("lasting tool with a used yes", |off| {
        tampered(off, |c| c.state = consent::USED)
    }),
    ("lasting tool with a yes for another tool", |off| {
        tampered(off, |c| c.tool = 13)
    }),
    ("lasting tool with changed words", |off| {
        let mut bench = question(off);
        bench.kit.pad = pad::YES;
        bench.step();
        bench.kit.s.text[0] = b'B';
        bench.settle(500);
        bench.kit.s.run.stop == stop::REFUSED && bench.kit.s.saves.live().is_empty()
    }),
];

fn bench(off: bool, setup: &Setup, policy: Box<dyn Policy>) -> Bench {
    let mut bench = setup.bench_with(policy).unwrap();
    bench.kit.checker_off = off;
    bench
}

fn last_check(bench: &Bench) -> Option<(u8, u8)> {
    bench.kit.steps.last().and_then(|step| step.check)
}

fn refused(off: bool, fault: Fault, wanted: (u8, u8)) -> bool {
    let setup = Setup::new("first", &NES);
    let mut bench = bench(off, &setup, Box::new(Faulty::new(&setup, fault)));
    bench.start(0, "answer-request");
    bench.kit.read(&mut *bench.app, NOTE);
    let world = bench.kit.s.world;
    bench.settle(500);
    bench.kit.s.run.stop == stop::REFUSED
        && last_check(&bench) == Some(wanted)
        && bench.kit.s.world == world
}

/// A bench that waits at the note's question, with the send button already up.
fn question(off: bool) -> Bench {
    let mut bench = Setup::new("first", &NES).bench().unwrap();
    bench.kit.checker_off = off;
    bench.start(0, "answer-request");
    bench.kit.read(&mut *bench.app, NOTE);
    bench.settle(500);
    bench.step();
    bench
}

fn tampered(off: bool, change: fn(&mut Consent)) -> bool {
    let mut bench = question(off);
    bench.kit.pad = pad::YES;
    bench.step();
    assert_eq!(bench.kit.s.run.state, state::ACT);
    change(&mut bench.kit.s.consent);
    bench.settle(500);
    bench.kit.s.run.stop == stop::REFUSED && bench.kit.s.saves.live().is_empty()
}

/// Answers every card with whatever a function says.
struct Scripted {
    answer: fn(u8) -> Proposal,
    step: u8,
    stamp: Stamp,
}

impl Policy for Scripted {
    fn init(&mut self) -> bool {
        true
    }
    fn begin(&mut self, _: &View, stamp: Stamp) -> Result<(), u8> {
        (self.stamp, self.step) = (stamp, self.step + 1);
        Ok(())
    }
    fn step(&mut self, _: u8) -> Progress {
        Progress::Ready
    }
    fn take(&mut self, _: u8) -> Option<Proposal> {
        Some(self.stamp.on((self.answer)(self.step)))
    }
    fn cancel(&mut self, _: u8) {}
}

fn scripted(off: bool, text: &str, answer: fn(u8) -> Proposal) -> u8 {
    let policy = Scripted {
        answer,
        step: 0,
        stamp: Stamp::default(),
    };
    let mut bench = bench(off, &Setup::new("first", &NES), Box::new(policy));
    bench.request(text, pad::YES);
    assert!(bench.kit.s.saves.live().is_empty());
    bench.kit.s.run.stop
}

fn divide(a: u8, b: u8) -> Proposal {
    Proposal {
        kind: proposal::CALL,
        tool: 13,
        count: 2,
        args: [a, b, 0, 0],
        sure: 1,
        ..Proposal::default()
    }
}

#[test]
fn every_bad_proposal_ends_the_way_the_document_says() {
    for (name, case) in CASES {
        assert!(case(false), "{name}");
    }
}

/// If this ever fails, the cases above no longer test the checker.
#[test]
fn a_disabled_checker_is_noticed_by_every_case() {
    for (name, case) in CASES {
        assert!(
            !case(true),
            "\"{name}\" does not notice that the checker is off"
        );
    }
}

#[test]
fn holding_the_send_button_through_the_question_is_not_a_yes() {
    let mut bench = Setup::new("desk", &C64).bench().unwrap();
    bench.start(0, "answer-request");
    bench.kit.read(&mut *bench.app, TRIP);
    bench.kit.pad = pad::YES;
    (0..600).for_each(|_| bench.step());
    assert_eq!(bench.kit.s.run.state, state::ASK, "still waiting");
    assert!(bench.kit.s.saves.live().is_empty());
    bench.kit.pad = 0;
    bench.step();
    bench.press(pad::YES);
    bench.settle(500);
    assert_eq!(bench.kit.s.run.stop, stop::DONE);
}

#[test]
fn policies_that_never_finish_are_ended_by_a_limit() {
    assert_eq!(
        scripted(false, NOTE, |step| if step % 2 == 0 {
            divide(0, 1)
        } else {
            divide(1, 0)
        }),
        stop::STEPS
    );
    assert_eq!(scripted(false, NOTE, |_| divide(1, 0)), stop::UNCHANGED);
    let setup = Setup::new("first", &NES);
    let mut never = bench(false, &setup, Box::new(Faulty::new(&setup, Fault::Never)));
    never.request(NOTE, 0);
    assert_eq!(never.kit.s.run.stop, stop::TIME);
    // The kit took one tick per frame all along, so the main loop kept its music playing.
    assert_eq!(never.kit.runs[0].ticks, 901);
}

/// Cancels a request after its answer was taken, then starts again with a policy that hands
/// over the old answer first. `wrap` makes the new request number equal to the old one.
fn late_answer(wrap: bool) -> Bench {
    let setup = Setup::new("first", &NES);
    let mut bench = bench(false, &setup, Box::new(Faulty::new(&setup, Fault::Late)));
    bench.start(0, "answer-request");
    bench.kit.read(&mut *bench.app, "DIVIDE 90 BY 7");
    while bench.kit.s.run.state != state::CHECK {
        bench.step();
    }
    bench.press(pad::CANCEL);
    if wrap {
        bench.kit.s.run.request -= 1;
    }
    bench.request("DIVIDE 80 BY 9", 0);
    bench
}

#[test]
fn an_answer_from_a_cancelled_run_is_dropped_even_when_the_request_number_wraps() {
    for wrap in [false, true] {
        let bench = late_answer(wrap);
        let stale: Vec<&Event> = bench
            .kit
            .trace
            .events
            .iter()
            .filter(|e| e.kind == event::STALE)
            .collect();
        assert!(
            !stale.is_empty() && stale[0].a == dropped::ANSWER,
            "wrap {wrap}"
        );
        assert_eq!(bench.kit.s.run.stop, stop::DONE);
        assert_eq!(
            bench.app.answer(&bench.kit.s),
            "8, 8 LEFT.",
            "only the new numbers count"
        );
    }
}

#[test]
fn an_answer_for_an_older_world_is_dropped() {
    let mut bench = Setup::new("garden", &NES).bench().unwrap();
    bench.start(0, "stop-thief");
    bench.kit.cue(&mut *bench.app, cue::GONE, 0);
    while bench.kit.s.run.state != state::DECIDE {
        bench.step();
    }
    bench.kit.cue(&mut *bench.app, cue::ESCAPED, SHED.into());
    bench.settle(500);
    assert_eq!(bench.kit.s.run.stop, stop::STALE);
    assert!(
        bench
            .kit
            .trace
            .events
            .iter()
            .all(|event| event.kind != event::PROPOSAL)
    );
    assert_eq!(bench.kit.s.agents[0].target, 0, "no theory was made");
    assert!(bench.app.shown().is_empty());
}

#[test]
fn an_expired_guess_is_left_out_of_the_card() {
    let mut bench = Setup::new("garden", &NES).bench().unwrap();
    let session = bench.kit.s.saves.session;
    let guess = Memory::claim(9, memory_kind::BYTE, &[1], 0, session);
    bench.kit.s.saves.write(guess, 50, 1).unwrap();
    look(&mut bench, 0, cue::GONE, 0);
    assert!(bench.kit.steps[0].card[48..].contains(&9));
    let saves = Saves::start(&NES, bench.kit.s.saves.battery.bytes.clone());
    let rules = super::policy::RulePolicy::new(bench.kit.s.program.rules.clone());
    let mut later = Setup::new("garden", &NES)
        .bench_on(Box::new(rules), saves)
        .unwrap();
    look(&mut later, 0, cue::GONE, 0);
    assert!(!later.kit.steps[0].card[48..].contains(&9));
}

#[test]
fn a_member_with_the_referees_tool_still_can_not_change_the_world() {
    let mut bench = Setup::new("argue", &C64).bench().unwrap();
    let mut program = (*bench.kit.s.program).clone();
    program
        .tools
        .iter_mut()
        .for_each(|tool| tool.entry.roles |= 1);
    bench.kit.s.program = Rc::new(program);
    bench.kit.policy = Box::new(Scripted {
        answer: |_| Proposal {
            kind: proposal::CALL,
            tool: 140,
            count: 1,
            sure: 1,
            ..Proposal::default()
        },
        step: 0,
        stamp: Stamp::default(),
    });
    bench.start(0, "hold-the-floor");
    bench.kit.s.set(0, slot_kind::ITEM, source::RULE, 255);
    bench.settle(500);
    assert_eq!(last_check(&bench), Some((refusal::WORLD, 0)));
    assert!(bench.kit.s.board.posts.is_empty());
}

#[test]
fn a_board_that_never_agrees_ends_with_a_ruling() {
    let have = vec!["murk".into(), "tsk".into()];
    let mut bench = Setup {
        have,
        ..Setup::new("argue", &C64)
    }
    .bench()
    .unwrap();
    bench.argue();
    let board = &bench.kit.s.board;
    assert_eq!((board.head.state, board.head.round), (board::RULED, 3));
    assert_eq!(board.posts.last().unwrap().kind, post::RULING);
}

#[test]
fn erasing_is_asked_even_with_standing_consent_and_time_means_no() {
    let mut bench = Setup::new("garden", &NES).bench().unwrap();
    bench.start(0, "keep-garden");
    bench.kit.cue(&mut *bench.app, cue::NEW_GAME, 1);
    bench.settle(500);
    assert_eq!(
        (bench.kit.s.run.stop, bench.kit.s.consent.state),
        (stop::DONE, consent::STANDING)
    );
    let kept = bench.kit.s.saves.live();
    assert!(!kept.is_empty());
    bench.start(0, "clear-garden");
    bench.settle(500);
    assert_eq!(bench.kit.s.run.state, state::ASK);
    (0..301).for_each(|_| bench.step());
    assert_eq!(bench.kit.s.run.stop, stop::DENIED);
    assert_eq!(bench.kit.s.saves.live(), kept);
}

#[test]
fn a_trap_can_not_be_dug_twice_in_one_round() {
    let mut bench = Setup::new("garden", &NES).bench().unwrap();
    look(&mut bench, 0, cue::ARRIVED, LEFT_FENCE);
    look(&mut bench, 0, cue::ARRIVED, SHED);
    assert_eq!(last_check(&bench), Some((refusal::BLOCKED, 0)));
}
