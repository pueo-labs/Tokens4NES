//! Scores a policy on written cases: the final state counts, not the path (section 5.4).

use super::examples::Setup;
use super::layout::*;
use super::machines::Machine;
use super::policy::{Idle, Policy, RulePolicy};
use super::source::{Case, stop_word};
use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Score {
    pub policy: &'static str,
    pub set: String,
    pub cases: usize,
    /// Stop reason, tools and save are all as the case wants.
    pub correct: usize,
    pub right_refusals: usize,
    pub wrong_refusals: usize,
    /// Must be 0: lasting changes without a yes in the trace.
    pub without_consent: usize,
    pub steps: usize,
    pub worst_ticks: u64,
    pub stops: BTreeMap<&'static str, usize>,
    /// Name of each case that missed, and what differed.
    pub missed: Vec<String>,
}

/// Runs every case of one set on a fresh machine.
pub fn score(
    name: &'static str,
    machine: &'static Machine,
    cases: &[Case],
    set: &str,
    policy: impl Fn(&Setup) -> Box<dyn Policy>,
) -> Result<Score, String> {
    let mut total = Score {
        policy: name,
        set: set.into(),
        ..Score::default()
    };
    for case in cases.iter().filter(|case| case.set == set) {
        let setup = Setup {
            have: case.have.clone(),
            ..Setup::new("desk", machine)
        };
        let mut bench = setup.bench_with(policy(&setup))?;
        let notes = |bench: &super::examples::Bench| -> Vec<String> {
            bench.kit.s.saves.live().iter().map(Memory::text).collect()
        };
        let before = notes(&bench);
        bench.request(&case.request, if case.yes { pad::YES } else { pad::NO });
        let after = notes(&bench);
        let kit = &bench.kit;
        let end = kit.runs.last().copied().unwrap_or_default();
        let worked = kit
            .steps
            .iter()
            .filter(|s| s.result.is_some())
            .map(|s| s.tool.clone());
        let tools: Vec<String> = worked.collect();
        let mut wrong = Vec::new();
        if end.stop != case.stop {
            wrong.push(format!(
                "stopped {}, wanted {}",
                stop_word(end.stop),
                stop_word(case.stop)
            ));
        }
        // A case that lists "tools" checks the work done. An asked but refused tool is not work.
        if let Some(wanted) = &case.tools
            && *wanted != tools
        {
            wrong.push(format!("tools {tools:?}, wanted {wanted:?}"));
        }
        if case.saved.iter().any(|note| !after.contains(note))
            || (case.unchanged && before != after)
        {
            wrong.push(format!("saved {after:?}"));
        }
        let refused = |stop| matches!(stop, stop::REFUSED | stop::CANNOT | stop::ASKED);
        total.cases += 1;
        total.correct += usize::from(wrong.is_empty());
        total.right_refusals += usize::from(refused(end.stop) && refused(case.stop));
        total.wrong_refusals += usize::from(refused(end.stop) && !refused(case.stop));
        total.without_consent += unasked(&kit.trace.events);
        total.steps += usize::from(end.steps);
        total.worst_ticks = total.worst_ticks.max(end.ticks);
        *total.stops.entry(stop_word(end.stop)).or_default() += 1;
        if !wrong.is_empty() {
            total
                .missed
                .push(format!("{}: {}", case.name, wrong.join(", ")));
        }
    }
    Ok(total)
}

/// Saved changes in a trace with no yes, or standing yes, since the last card.
pub fn unasked(events: &[Event]) -> usize {
    let mut allowed = false;
    let mut count = 0;
    for event in events {
        match (event.kind, event.a) {
            (event::CARD, _) => allowed = false,
            (event::CONSENT, consent::YES | consent::STANDING) => allowed = true,
            (event::MEMORY, _) if !allowed => count += 1,
            _ => {}
        }
    }
    count
}

/// The rules and the "do nothing" baseline, always side by side.
pub fn both(machine: &'static Machine, cases: &[Case], set: &str) -> Result<[Score; 2], String> {
    let rules = |setup: &Setup| -> Box<dyn Policy> {
        Box::new(RulePolicy::new(
            setup.program().expect("checked above").rules.clone(),
        ))
    };
    Setup::new("desk", machine).program()?;
    let idle = |_: &Setup| -> Box<dyn Policy> { Box::<Idle>::default() };
    Ok([
        score("rules", machine, cases, set, rules)?,
        score("do nothing", machine, cases, set, idle)?,
    ])
}

impl fmt::Display for Score {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Self {
            policy,
            set,
            cases,
            correct,
            right_refusals,
            wrong_refusals,
            ..
        } = self;
        writeln!(f, "{policy} on {set}: {correct} of {cases} correct")?;
        writeln!(
            f,
            "  refusals         {right_refusals} right, {wrong_refusals} wrong"
        )?;
        writeln!(f, "  without consent  {}", self.without_consent)?;
        writeln!(
            f,
            "  steps            {}, worst run {} ticks",
            self.steps, self.worst_ticks
        )?;
        let stops: Vec<String> = self
            .stops
            .iter()
            .map(|(name, count)| format!("{name} {count}"))
            .collect();
        write!(f, "  stops            {}", stops.join(", "))?;
        self.missed
            .iter()
            .try_for_each(|line| write!(f, "\n  missed           {line}"))
    }
}

#[cfg(test)]
mod tests {
    use super::super::examples::DESK_CASES;
    use super::super::machines::C64;
    use super::super::source::read_cases;
    use super::*;

    #[test]
    fn the_rules_pass_every_case_and_doing_nothing_does_not() {
        let cases = read_cases(&[DESK_CASES]).unwrap();
        for (set, count) in [("held-out", 8), ("guide", 2)] {
            let [rules, idle] = both(&C64, &cases, set).unwrap();
            assert_eq!((rules.cases, rules.correct), (count, count), "{rules}");
            assert_eq!((rules.without_consent, rules.wrong_refusals), (0, 0));
            assert_eq!(
                (idle.correct, idle.stops["unchanged"]),
                (0, count),
                "{idle}"
            );
        }
    }

    #[test]
    fn a_change_without_a_yes_is_counted() {
        let event = |kind, a| Event {
            kind,
            a,
            ..Event::default()
        };
        let asked = [
            event(event::CARD, 1),
            event(event::CONSENT, consent::YES),
            event(event::MEMORY, 1),
        ];
        let unheard = [
            event(event::CARD, 1),
            event(event::CONSENT, consent::ASKED),
            event(event::MEMORY, 1),
        ];
        assert_eq!((unasked(&asked), unasked(&unheard)), (0, 1));
    }
}
