//! The worked examples of section 6 and the "must pass" list of section 8.4.

use super::command;
use super::compile::{Tool, compile};
use super::examples::garden::cue;
use super::examples::{Bench, Setup};
use super::layout::*;
use super::machines::{C64, NES};
use super::policy::{Policy, Progress, RuleLine, RulePolicy, Stamp, View};
use super::replay::{cut, exact, play};
use super::runs::{self, TRIP, garden_round, look, record};
use super::save::Saves;
use super::sim::{App, Call, Kit, Live, Outcome, Refusal, State, Work};
use super::source::Source;
use std::path::Path;
use std::rc::Rc;

fn root() -> &'static Path {
    Path::new(super::machine::ROOT)
}

fn desk() -> Setup {
    Setup {
        epoch: 40,
        ..Setup::new("desk", &C64)
    }
}

fn trip(button: u8) -> Bench {
    let mut bench = desk().bench().unwrap();
    bench.request(TRIP, button);
    bench
}

fn notes(saves: &Saves) -> Vec<String> {
    saves.live().iter().map(Memory::text).collect()
}

// Section 6.1

#[test]
fn the_three_step_request_matches_the_document() {
    let bench = trip(pad::YES);
    let s = &bench.kit.s;
    assert_eq!(s.run.stop, stop::DONE);
    let values: Vec<i16> = [2, 3, 4, 5].iter().map(|at| s.slots[*at].value).collect();
    assert_eq!(
        values,
        [7, 101, 14, 3],
        "7 in slot 2, 101 in slot 3, 14 and 3 in slots 4 and 5"
    );
    assert_eq!(s.text_at(s.slots[6]), "TRIP: 14 WEEKS 3 DAYS");
    assert_eq!(notes(&s.saves), ["TRIP: 14 WEEKS 3 DAYS"]);
    let steps = &bench.kit.steps;
    let calls: Vec<(&str, [u8; 4])> = steps
        .iter()
        .map(|s| (s.tool.as_str(), s.proposal.args))
        .collect();
    assert_eq!(
        calls,
        [
            ("days", [0, 1, 0, 0]),
            ("divide", [3, 2, 0, 0]),
            ("note", [6, 0, 0, 0]),
            ("", [0; 4])
        ]
    );
    assert_eq!(steps[3].proposal.kind, proposal::DONE);
    assert_eq!(
        bench.app.shown(),
        [
            "1 COUNT DAYS ........ 101",
            "2 DIVIDE BY 7 ....... 14, 3 LEFT",
            "3 NOTE IT? TRIP: 14 WEEKS 3 DAYS  Y/N",
        ]
    );
    assert_eq!(
        bench.app.answer(s),
        "14 WEEKS AND 3 DAYS. NOTED UNDER TRIP."
    );
}

#[test]
fn the_trace_of_the_request_has_39_events_in_the_documented_groups() {
    let events = &trip(pad::YES).kit.trace.events;
    assert_eq!((events.len(), events.len() * Event::SIZE), (39, 312));
    assert_eq!(
        events.iter().filter(|e| e.kind == event::DATA).count(),
        10 + 4
    );
    let cards: Vec<usize> = (0..39)
        .filter(|at| events[*at].kind == event::CARD)
        .collect();
    assert_eq!(
        cards,
        [12, 18, 24, 34],
        "1 + 11, then 6, 6, 10 and 4, then 1 end"
    );
    assert!(events.len() > NES.events && events.len() <= C64.events);
}

#[test]
fn what_can_go_wrong_says_what_the_document_says() {
    let no = trip(pad::NO);
    assert_eq!(no.kit.s.run.stop, stop::DENIED);
    assert_eq!(
        no.app.answer(&no.kit.s),
        "Not saved. The answer is 14 weeks and 3 days."
    );
    assert!(notes(&no.kit.s.saves).is_empty());

    let mut stopped = Setup { drag: 2, ..desk() }.bench().unwrap();
    stopped.start(0, "answer-request");
    stopped.kit.read(&mut *stopped.app, TRIP);
    while (stopped.kit.s.run.step, stopped.kit.s.run.state) != (2, state::ACT) {
        stopped.step();
    }
    stopped.press(pad::CANCEL);
    assert_eq!(
        stopped.app.answer(&stopped.kit.s),
        "Stopped after step 1. 101 days."
    );
    assert_eq!(stopped.app.draft(), TRIP);

    let mut june = desk().bench().unwrap();
    june.request("HOW MANY DAYS FROM 31 JUNE TO 3 JULY", 0);
    assert_eq!(june.kit.s.run.stop, stop::ASKED);
    assert!(june.app.answer(&june.kit.s).ends_with("June has 30 days."));
}

#[test]
fn an_edit_under_the_question_ends_the_yes_and_a_new_run_asks_again() {
    let mut bench = desk().bench().unwrap();
    bench.start(0, "answer-request");
    bench.kit.read(&mut *bench.app, TRIP);
    bench.settle(500);
    bench.step();
    assert_eq!(
        bench.kit.question().as_deref(),
        Some("Save this note? TRIP: 14 WEEKS 3 DAYS")
    );
    bench.kit.cue(&mut *bench.app, 1, 0);
    bench.kit.pad = pad::YES;
    bench.step();
    assert_eq!(
        (bench.kit.s.run.stop, bench.kit.s.consent.state),
        (stop::STALE, consent::NONE)
    );
    assert!(notes(&bench.kit.s.saves).is_empty());
    bench.kit.pad = 0;
    bench.request(TRIP, pad::YES);
    assert_eq!(notes(&bench.kit.s.saves).len(), 1);
}

// Section 6.2

#[test]
fn pim_makes_the_six_choices_of_the_document() {
    let mut bench = Setup::new("garden", &NES).bench().unwrap();
    garden_round(&mut bench);
    let calls: Vec<String> = bench
        .kit
        .steps
        .iter()
        .filter(|step| !step.tool.is_empty())
        .map(|step| {
            format!("{} {}", step.tool, step.args.join(" "))
                .trim_end()
                .to_string()
        })
        .collect();
    let wanted = [
        "think left-fence",
        "walk left-fence",
        "dig left-fence",
        "note-exit shed",
        "walk shed",
        "place-sign",
    ];
    assert_eq!(calls, wanted);
    assert_eq!(
        bench.app.shown(),
        [
            "A little drawing of the left fence over Pim's head",
            "Pim runs to the left fence, hat bouncing",
            "A hole at the left fence and a proud pose",
            "Pim stares at the shed and forgets the hole",
            "Pim heads for the shed and falls into the trap",
            "A neat warning sign beside the old hole",
        ]
    );
    assert!(bench.kit.runs.iter().all(|run| run.steps <= 2));
}

#[test]
fn the_same_facts_and_another_habit_give_another_mistake() {
    let mut bench = Setup::new("garden", &NES).bench().unwrap();
    for agent in [0, 1] {
        look(&mut bench, agent, cue::GONE, 0);
    }
    let theories = |bench: &Bench| [0, 1].map(|at| bench.kit.s.agents[at].target);
    assert_eq!(
        theories(&bench),
        [1, 1],
        "with the four exits of the document both agree"
    );
    for agent in [0, 1] {
        look(&mut bench, agent, cue::ESCAPED, 2);
    }
    look(&mut bench, 0, cue::NEXT_ROUND, 0);
    for agent in [0, 1] {
        look(&mut bench, agent, cue::GONE, 0);
    }
    assert_eq!(theories(&bench), [2, 1], "one exit later they do not");
}

#[test]
fn a_garden_is_remembered_and_an_old_theory_fades() {
    let setup = Setup::new("garden", &NES);
    let mut bench = setup.bench().unwrap();
    garden_round(&mut bench);
    look(&mut bench, 0, cue::GONE, 0);
    bench.start(0, "keep-garden");
    bench.kit.cue(&mut *bench.app, cue::NEW_GAME, 1);
    bench.settle(500);
    let mut saves = bench.kit.s.saves;
    let rules = bench.kit.s.program.rules.clone();
    for visit in 1..=4 {
        saves = Saves::start(&NES, saves.battery.bytes);
        let later = setup
            .bench_on(Box::new(RulePolicy::new(rules.clone())), saves)
            .unwrap();
        let pim = later.kit.s.agents[0];
        assert_eq!(pim.beliefs, [2, 1, 1, 2], "visit {visit}");
        assert_eq!(pim.target, if visit <= 3 { 2 } else { 0 }, "visit {visit}");
        saves = later.kit.s.saves;
        // Something else is saved each visit, so the sessions are counted.
        let other = Memory::new(200, memory_kind::BYTE, source::PLAYER, &[visit]);
        saves.write(other, 100 + u16::from(visit), 1).unwrap();
    }
}

// Section 6.3

#[test]
fn the_argument_has_the_scores_and_rulings_of_the_document() {
    let mut bench = Setup::new("argue", &C64).bench().unwrap();
    bench.argue();
    assert_eq!(
        bench.app.shown(),
        [
            "1 | Murk asks, heat 2. Filla asks, heat 3. Tsk asks, heat 1 | 2, 3, 1 | Filla",
            "2 | Murk asks, heat 3. Filla asks, heat 3. Tsk supports | 6, 1 | Murk",
            "3 | Filla offers a shared middle. Murk supports. Tsk claims the cymbal | offer accepted | Share",
        ]
    );
    let board = &bench.kit.s.board;
    assert_eq!((board.posts.len(), board.head.state), (12, board::AGREED));
    assert!(board.posts.len() > NES.posts && board.posts.len() <= C64.posts);
}

#[test]
fn a_murk_who_lost_twice_refuses_the_same_offer() {
    let mut bench = Setup::new("argue", &C64).bench().unwrap();
    while bench.kit.s.board.head.round < 3 {
        let agent = bench.kit.s.board.head.turn;
        let goal = bench.kit.s.program.goals[usize::from(agent)].name.clone();
        bench.start(agent, &goal);
        bench.settle(500);
    }
    bench.kit.s.agents[0].beliefs[2] = 2;
    bench.argue();
    assert!(
        bench.app.shown()[2].contains("Murk objects"),
        "{:?}",
        bench.app.shown()
    );
    assert_eq!(bench.kit.s.board.head.state, board::RULED);
}

#[test]
fn two_agents_with_different_goals_finish_what_neither_can_alone() {
    let state = |members: &[&str]| {
        let have = members.iter().map(ToString::to_string).collect();
        let mut bench = Setup {
            have,
            ..Setup::new("argue", &C64)
        }
        .bench()
        .unwrap();
        bench.argue();
        bench.kit.s.board.head.state
    };
    assert_eq!(state(&["murk", "filla"]), board::AGREED);
    assert_eq!(state(&["murk"]), board::RULED);
    assert_eq!(state(&["filla"]), board::RULED);
}

// Section 8.4

#[test]
fn the_recorded_runs_are_current_and_cover_what_the_document_asks() {
    command::recorded(root(), &[]).unwrap();
    let all = record();
    let with = |reason: u8| {
        all.iter()
            .filter(|r| {
                r.trace
                    .events
                    .iter()
                    .any(|e| (e.kind, e.a) == (event::END, reason))
            })
            .count()
    };
    let several = all.iter().filter(|run| {
        let agents: std::collections::BTreeSet<u8> = run
            .trace
            .events
            .iter()
            .filter(|e| e.kind == event::BEGIN)
            .map(|e| e.who >> 4)
            .collect();
        agents.len() >= 2
    });
    let counts = (
        all.len(),
        with(stop::CANCELLED),
        with(stop::REFUSED),
        several.count(),
    );
    assert!(
        counts.0 >= 50 && counts.1 >= 10 && counts.2 >= 10 && counts.3 >= 5,
        "{counts:?}"
    );
    for reason in 1..=11 {
        assert!(
            with(reason) > 0,
            "no run stops with {}",
            name_of(stop::ALL, reason)
        );
    }
}

#[test]
fn the_generated_layout_is_current() {
    command::layout(root(), &[]).unwrap();
}

#[test]
fn one_changed_byte_in_a_shared_file_is_named() {
    command::sums(root(), &[]).unwrap();
    let files = command::shared_files(root()).unwrap();
    let good = command::sum_list(&files);
    for at in 0..files.len() {
        let mut changed = files.clone();
        let middle = changed[at].1.len() / 2;
        changed[at].1[middle] ^= 1;
        let bad: Vec<(&str, String)> = good
            .lines()
            .zip(command::sum_list(&changed).lines().map(String::from))
            .filter(|(old, new)| old != new)
            .collect();
        assert_eq!(bad.len(), 1);
        assert!(bad[0].0.ends_with(&files[at].0));
    }
}

/// The eight cases of test/abi/lifecycle-v1.txt, seen through the five policy calls.
#[test]
fn the_rule_policy_passes_the_lifecycle_cases() {
    let rule = Rule {
        tool: row::CANNOT,
        ..Rule::default()
    };
    let mut policy = RulePolicy::new(Rc::new([RuleLine {
        rule,
        why: 1,
        count: 0,
    }]));
    let head = CardHead {
        version: card::VERSION,
        length: 64,
        ..CardHead::default()
    };
    let sized = |length: usize| {
        let mut card = head.encode().to_vec();
        card.resize(length, 0);
        View {
            card,
            ..View::default()
        }
    };
    let good = sized(64);
    let stamp = |request| Stamp {
        request,
        epoch: 0x1234,
        world: 2,
    };
    // State as the ABI counts it: 0 not ready, 1 ready, 2 busy. Seen from outside by asking again.
    let refused = |result: Result<(), u8>, state: u8| vec![1, result.unwrap_err(), state];
    // A proposal has one size, so its kind stands for the length of a text piece. Cannot is 5.
    let read = |answer: Option<Proposal>| answer.map_or(0, |answer| answer.kind);

    let mut found = vec![("not-ready", refused(policy.begin(&good, stamp(1)), 0))];
    assert!(policy.init());
    found.push(("bad-argument", refused(policy.begin(&good, stamp(0)), 1)));
    found.push((
        "context-full",
        refused(policy.begin(&sized(129), stamp(1)), 1),
    ));
    let admitted = policy.begin(&good, stamp(1)).is_err();
    found.push(("admit", vec![u8::from(admitted), 1]));
    let mut busy = refused(
        policy.begin(
            &good,
            Stamp {
                request: 9,
                epoch: 0x9999,
                world: 9,
            },
        ),
        2,
    );
    assert_eq!(policy.step(8), Progress::Ready);
    let other = read(policy.take(2));
    let kept = policy.take(1);
    // The running request kept its own numbers: low epoch byte $34 and world 2.
    let [low, _] = kept.unwrap().epoch.to_le_bytes();
    let state = busy.pop().unwrap();
    busy.extend([low, kept.unwrap().world as u8, state]);
    found.push(("busy-preserved", busy));
    found.push(("read-once", vec![other, read(kept), read(policy.take(1))]));
    policy.begin(&good, stamp(1)).unwrap();
    policy.step(8);
    policy.cancel(1);
    found.push(("cancel", vec![read(policy.take(1))]));
    let (mut request, mut least) = (1_u8, u8::MAX);
    for _ in 0..256 {
        request = if request == 255 { 1 } else { request + 1 };
        policy.begin(&good, stamp(request)).unwrap();
        least = least.min(request);
        policy.cancel(request);
    }
    found.push(("epoch-wrap", vec![least, request]));

    let fixture = std::fs::read_to_string(root().join(super::machine::LIFECYCLE)).unwrap();
    let rows: Vec<&str> = fixture
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    assert_eq!((rows[0], rows.len()), ("lifecycle 1 8", 9));
    for (row, (name, bytes)) in rows[1..].iter().zip(found) {
        let hex: Vec<String> = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        let row: Vec<&str> = row.split_whitespace().collect();
        assert_eq!((row[0], row[1..].join(" ")), (name, hex.join(" ")));
    }
}

/// Request numbers in the kit wrap from 255 to 1 as well.
#[test]
fn request_and_epoch_numbers_never_become_zero() {
    let mut bench = Setup::new("first", &NES).bench().unwrap();
    (bench.kit.s.run.request, bench.kit.s.run.epoch) = (255, u16::MAX);
    bench.request("DIVIDE 90 BY 7", 0);
    let run = bench.kit.s.run;
    assert_eq!((run.stop, run.epoch, run.request), (stop::DONE, 1, 2));
}

/// Cancels at every tick of a slow three-step run, which meets every state and every slice.
#[test]
fn cancel_works_in_every_state_and_slice_without_losing_the_draft() {
    let setup = Setup { drag: 3, ..desk() };
    let mut met = std::collections::BTreeSet::new();
    for ticks in 0.. {
        let mut bench = setup.bench().unwrap();
        bench.start(0, "answer-request");
        bench.kit.read(&mut *bench.app, TRIP);
        for _ in 0..ticks {
            if bench.kit.s.run.state == state::ASK && bench.kit.clock.is_multiple_of(2) {
                bench.kit.pad = pad::YES;
            }
            bench.step();
            bench.kit.pad = 0;
        }
        if !bench.kit.running() {
            break;
        }
        let (state, slices, epoch) = (
            bench.kit.s.run.state,
            bench.kit.s.run.slices,
            bench.kit.s.run.epoch,
        );
        met.insert((state, if state == state::ACT { slices } else { 0 }));
        let saved = notes(&bench.kit.s.saves);
        bench.kit.pad = pad::CANCEL;
        bench.step();
        let run = bench.kit.s.run;
        assert_eq!(
            (run.state, run.stop, run.epoch),
            (state::STOPPED, stop::CANCELLED, epoch + 1)
        );
        assert_eq!(bench.kit.s.consent, Consent::default());
        assert_eq!(bench.app.draft(), TRIP, "after {ticks} ticks");
        assert_eq!(notes(&bench.kit.s.saves), saved);
        if !saved.is_empty() {
            assert_eq!(
                bench.app.answer(&bench.kit.s),
                "Stopped. The note was already saved."
            );
        }
        // The key that comes next is not lost either.
        bench.kit.pad = 0;
        bench.step();
        bench.request("DIVIDE 9 BY 3", 0);
        assert_eq!(bench.kit.s.run.stop, stop::DONE);
    }
    let states: Vec<u8> = met.iter().map(|(state, _)| *state).collect();
    assert!(
        (state::OBSERVE..=state::SAY).all(|state| states.contains(&state)),
        "{met:?}"
    );
    assert!(
        (0..=3).all(|slice| met.contains(&(state::ACT, slice))),
        "{met:?}"
    );
}

/// Cuts the power after every byte the whole request writes, then goes on after power on.
#[test]
fn a_power_cut_after_every_write_leaves_the_old_or_the_new_note_and_never_two() {
    let setup = Setup {
        have: vec!["TRIP: OLD".into()],
        ..desk()
    };
    let mut whole = setup.bench().unwrap();
    whole.request(TRIP, pad::YES);
    let writes = whole.kit.s.saves.battery.writes;
    let (mut old, mut new, mut resumed) = (0, 0, 0);
    for cut in 0..writes {
        let mut bench = setup.bench().unwrap();
        bench.kit.s.saves.battery.cut_after = Some(cut);
        bench.request(TRIP, pad::YES);
        let saves = Saves::start(&C64, bench.kit.s.saves.battery.bytes);
        match notes(&saves)[..] {
            [ref note] if note == "TRIP: OLD" => old += 1,
            [ref note] if note == "TRIP: 14 WEEKS 3 DAYS" => new += 1,
            ref other => panic!("cut after {cut}: {other:?}"),
        }
        let rules = Box::new(RulePolicy::new(bench.kit.s.program.rules.clone()));
        let mut again = setup.bench_on(rules, saves).unwrap();
        let Some(request) = again.kit.wake() else {
            continue;
        };
        assert_eq!(
            (again.kit.s.run.stop, request.as_str()),
            (stop::POWER, TRIP)
        );
        assert!(!again.kit.running(), "it never goes on by itself");
        again.request(&request, pad::YES);
        assert!(
            again
                .kit
                .steps
                .iter()
                .any(|step| step.consent == [consent::ASKED, consent::YES])
        );
        assert_eq!(again.kit.s.run.stop, stop::DONE);
        assert_eq!(notes(&again.kit.s.saves), ["TRIP: 14 WEEKS 3 DAYS"]);
        assert!(again.kit.s.saves.open_turn().is_none());
        resumed += 1;
    }
    assert!(
        old > 0 && new > 0 && resumed > 0,
        "{old} old, {new} new, {resumed} resumed"
    );
}

#[test]
fn a_repeated_lasting_step_makes_one_record() {
    let bench = trip(pad::YES);
    let mut saves = bench.kit.s.saves.clone();
    // The same operation again, as after a cut between the save and the finished turn.
    let note = saves.live()[0];
    let writes = saves.battery.writes;
    assert_eq!(saves.write(note, bench.kit.s.turn, 3), Ok(false));
    assert_eq!((saves.live().len(), saves.battery.writes), (1, writes));
}

const ALL_LIVE: Live = Live {
    policy: true,
    checker: true,
    tools: true,
    memory: true,
};

#[test]
fn a_replay_cut_at_any_step_comes_out_the_same() {
    let run = record()
        .into_iter()
        .find(|run| run.name == "desk-trip-yes")
        .unwrap();
    for at in 0..=4 {
        for live in [
            ALL_LIVE,
            Live {
                policy: true,
                ..Live::default()
            },
            Live {
                checker: true,
                ..Live::default()
            },
            Live {
                tools: true,
                ..Live::default()
            },
            Live {
                memory: true,
                ..Live::default()
            },
        ] {
            let replay = cut(&run.setup, &run.trace, at, live).unwrap();
            assert!(
                replay.difference.is_none(),
                "cut at {at}, {live:?}: {:?}",
                replay.difference
            );
        }
    }
    assert!(
        cut(&run.setup, &run.trace, 0, Live::default()).is_err(),
        "all recorded is not a test"
    );
}

/// A planted fault is seen when its part is live, and hidden when its part is recorded.
#[test]
fn a_cut_replay_finds_a_fault_only_in_a_live_part() {
    let run = record()
        .into_iter()
        .find(|run| run.name == "desk-refused-zero")
        .unwrap();
    let differs = |live| {
        let replay = play(&run.setup, &run.trace, 0, live, |bench| {
            bench.kit.checker_off = true
        });
        replay.unwrap().difference.is_some()
    };
    assert!(differs(ALL_LIVE));
    assert!(differs(Live {
        checker: true,
        ..Live::default()
    }));
    assert!(!differs(Live {
        policy: true,
        ..Live::default()
    }));
}

#[test]
fn a_replay_names_the_first_event_that_differs() {
    let mut run = record()
        .into_iter()
        .find(|run| run.name == "desk-trip-yes")
        .unwrap();
    let at = run
        .trace
        .events
        .iter()
        .position(|e| e.kind == event::RESULT)
        .unwrap();
    run.trace.events[at].value = 100;
    let difference = exact(&run.setup, &run.trace).unwrap().difference.unwrap();
    assert!(
        difference.starts_with(&format!("first difference at event {at}")),
        "{difference}"
    );
    assert_eq!(difference.matches("same").count(), 5);
}

#[test]
fn a_trace_from_other_agent_files_is_refused() {
    let run = runs::record().remove(0);
    let other = Setup {
        example: "first".into(),
        ..run.setup
    };
    assert!(exact(&other, &run.trace).is_err());
}

/// Any sixteen bytes may come out of a policy. None may crash the kit, with the checker on or
/// off, and with it on none may save anything without a yes.
#[test]
fn random_proposals_never_crash_the_kit_or_save_without_a_yes() {
    let mut seed = 7_u32;
    let mut random = move || {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as u8
    };
    let tools = [
        0,
        13,
        18,
        19,
        128,
        130,
        131,
        132,
        134,
        135,
        140,
        limit::KIT_POST,
    ];
    for round in 0..600 {
        let (example, machine) = [("desk", &C64), ("garden", &NES), ("argue", &C64)][round % 3];
        let setup = Setup::new(example, machine);
        let at = [12, 13, 14, 15, 2, 0][usize::from(random()) % 6];
        let (byte, tool) = (random(), tools[usize::from(random()) % tools.len()]);
        let first = runs::Faulty::new(&setup, runs::Fault::Byte(at, byte));
        let mut bench = setup
            .bench_with(Box::new(Retool { inner: first, tool }))
            .unwrap();
        bench.kit.checker_off = random() & 1 == 0;
        match example {
            "desk" => bench.request(TRIP, if random() & 1 == 0 { pad::YES } else { pad::NO }),
            "garden" => look(&mut bench, 0, random() % 8, random() % 4),
            _ => bench.argue(),
        }
        bench.settle(2000);
        if !bench.kit.checker_off {
            assert_eq!(super::score::unasked(&bench.kit.trace.events), 0);
        }
    }
}

/// Names another tool in every call of the policy inside.
struct Retool {
    inner: runs::Faulty,
    tool: u8,
}

impl Policy for Retool {
    fn init(&mut self) -> bool {
        self.inner.init()
    }
    fn begin(&mut self, view: &View, stamp: Stamp) -> Result<(), u8> {
        self.inner.begin(view, stamp)
    }
    fn step(&mut self, allowance: u8) -> Progress {
        self.inner.step(allowance)
    }
    fn take(&mut self, request: u8) -> Option<Proposal> {
        let tool = self.tool;
        self.inner.take(request).map(|answer| {
            if tool == 0 {
                answer
            } else {
                Proposal { tool, ..answer }
            }
        })
    }
    fn cancel(&mut self, request: u8) {
        self.inner.cancel(request);
    }
}

// A maker adds one tool and one character without touching the kit.

const BELL_TOOLS: &str = "t4 tools 1
tool ring 150 \"Ring the bell\"
  takes number
  gives number
  effect session sound
  runs tool_ring
tool listen 151 \"Listen\"
  effect read
  retries 2
  runs tool_listen
";
const BELL_AGENT: &str = "t4 agent 1
role porter \"Mo\"
  says \"Somebody wants in.\"
  tools ring listen
  limit steps 3 ticks 60
goal wake-them
  slots times
  done when last-tool is ring
  rule last-tool is listen and last-result is 0 -> call ring times
  rule else -> call listen
";

#[derive(Default)]
struct Bell {
    rung: i16,
    heard: u8,
}

impl App for Bell {
    fn fill(&mut self, s: &mut State) {
        s.set(0, slot_kind::NUMBER, source::PLAYER, 3);
    }
    fn check(&self, _: &State, _: &Tool, call: &Call) -> Result<(), Refusal> {
        if call.tool == 151 || call.value(0) > 0 {
            Ok(())
        } else {
            Err((refusal::RANGE, 1))
        }
    }
    fn work(&mut self, _: &State, _: &Tool, call: &Call, _: u8) -> Work {
        if call.tool == 151 {
            self.heard += 1;
            return Work::Ready(Outcome::failed(if self.heard < 3 {
                result::FAILED
            } else {
                result::OK
            }));
        }
        Work::Ready(Outcome::values(&[call.value(0)]))
    }
    fn commit(&mut self, _: &mut State, _: &Tool, call: &Call, _: &Outcome) -> u8 {
        self.rung += call.value(0);
        result::OK
    }
}

#[test]
fn a_maker_adds_a_tool_and_a_character_without_editing_the_kit() {
    let tools = Source {
        path: "bell.tools",
        text: BELL_TOOLS,
    };
    let program = compile(
        &NES,
        tools,
        &[Source {
            path: "mo.agent",
            text: BELL_AGENT,
        }],
    )
    .unwrap();
    let policy = Box::new(RulePolicy::new(program.rules.clone()));
    let mut kit = Kit::new(Rc::new(program), &NES, policy, Saves::new(&NES), 1, 0);
    let mut bell = Bell::default();
    assert!(kit.begin(0, 1));
    while kit.running() {
        kit.step(&mut bell);
    }
    // Two retries were allowed, so the third try of one step was heard.
    assert_eq!(
        (kit.s.run.stop, bell.rung, bell.heard, kit.s.run.step),
        (stop::DONE, 3, 3, 2)
    );
    kit.take();
    assert_eq!(kit.s.run.state, state::IDLE);
}
