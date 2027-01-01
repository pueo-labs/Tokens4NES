//! A line-based trace viewer: type a letter and press Enter (section 5.5).

use super::examples::Bench;
use super::layout::*;
use super::replay::{Run, cut, exact};
use super::sim::{Ended, Live, Seen};
use super::source::stop_word;
use super::trace::describe;
use std::fmt::Write;
use std::io::{BufRead, Write as Output};

/// Every run of a trace, one line for each step.
pub fn page(bench: &Bench) -> String {
    let runs = bench
        .kit
        .runs
        .iter()
        .enumerate()
        .map(|(at, _)| summary(bench, at));
    runs.collect::<Vec<_>>().join("\n")
}

fn summary(bench: &Bench, at: usize) -> String {
    let kit = &bench.kit;
    let end: Ended = kit.runs[at];
    let role = &kit.s.program.roles[usize::from(end.agent)];
    let steps: Vec<&Seen> = kit.steps.iter().filter(|step| step.run == at).collect();
    let who = match steps.first().map_or(0, |step| step.proposal.who) {
        chosen_by::MODEL => "MODEL",
        chosen_by::PLAYER => "YOUR PICK",
        _ => "RULES",
    };
    let mut out = format!(
        "run {}   {}   {who}   {} steps allowed\n",
        end.epoch, role.name, end.limit
    );
    for step in steps.iter().filter(|step| !step.tool.is_empty()) {
        let _ = writeln!(out, "{}", line(step));
    }
    let checks = steps.iter().filter(|step| step.check.is_some()).count();
    let passed = steps
        .iter()
        .filter(|step| step.check.is_some_and(|check| check.0 == 0))
        .count();
    let _ = writeln!(
        out,
        " stop: {:<8} checks {passed}/{checks}   refused {}   stale {}",
        stop_word(end.stop),
        checks - passed,
        end.stale
    );
    out
}

fn line(step: &Seen) -> String {
    let args = step.args.join(", ");
    let (mut result, mut note) = (String::new(), Vec::new());
    match (&step.result, step.check) {
        (_, Some((why, argument))) if why != refusal::OK => {
            let place = if argument == 0 {
                String::new()
            } else {
                format!(", value {argument}")
            };
            note.push(format!(
                "refused: {}{place}",
                name_of(refusal::ALL, why).to_lowercase().replace('_', " ")
            ));
        }
        (Some(outcome), _) => {
            result = match (&outcome.text, outcome.values[..].split_first()) {
                (Some(text), _) => format!("-> \"{text}\""),
                (_, Some((first, [left]))) => format!("-> {first} left {left}"),
                (_, Some((first, _))) => format!("-> {first}"),
                _ => String::new(),
            };
        }
        _ => {}
    }
    for state in &step.consent {
        note.push(name_of(consent::ALL, *state).to_lowercase());
    }
    if step.saved {
        note.push("saved".into());
    } else if let Some(outcome) = &step.result {
        note.push(name_of(result::ALL, outcome.code).to_lowercase());
    }
    // A long argument may use the room of a result that is not there.
    let middle = format!("{args:<17} {result}");
    let text = format!(
        "{:>2}  {:<11} {middle:<34}{}",
        step.step,
        step.tool,
        note.join(", ")
    );
    text.trim_end().to_string()
}

/// The card a policy saw at one step.
pub fn card(step: &Seen) -> String {
    let view = super::policy::View {
        card: step.card.clone(),
        ..Default::default()
    };
    let head = view.head();
    let mut out = format!(
        "card of step {}   {} bytes   epoch {}   world {}\n  goal {}   steps left {}   tools {}   last tool {} {}\n",
        step.step,
        head.length,
        head.epoch,
        head.world,
        head.goal,
        head.steps_left,
        head.tool_count,
        head.last_tool,
        name_of(result::ALL, head.last_result)
    );
    for at in 0..16 {
        let slot = view.slot(at);
        if slot.kind != slot_kind::EMPTY {
            let (kind, from) = (
                name_of(slot_kind::ALL, slot.kind),
                name_of(source::ALL, slot.origin),
            );
            let _ = writeln!(out, "  slot {at}   {kind} {}   from {from}", slot.value);
        }
    }
    if head.version & card::LEFT_OUT != 0 {
        let _ = writeln!(out, "  more facts were left out");
    }
    out
}

const KEYS: &str = "n next   p previous   Enter card   c cut and replay from here   d differences   e events   q leave";

/// Reads letters until `q` or the end of the input.
pub fn browse(run: &Run, keys: impl BufRead, mut out: impl Output) -> Result<(), String> {
    let replay = exact(&run.setup, &run.trace)?;
    let steps = &replay.bench.kit.steps;
    let io = |error: std::io::Error| error.to_string();
    writeln!(out, "{}\n{KEYS}", page(&replay.bench)).map_err(io)?;
    let same = || "no difference".to_string();
    let mut at = 0;
    for key in keys.lines() {
        let text = match key.map_err(io)?.trim() {
            "q" => return Ok(()),
            "n" | "p" if steps.is_empty() => "no steps".into(),
            key @ ("n" | "p") => {
                at = if key == "n" {
                    (at + 1).min(steps.len() - 1)
                } else {
                    at.saturating_sub(1)
                };
                line(&steps[at])
            }
            "" => steps.get(at).map_or("no steps".into(), card),
            "c" => {
                let live = Live {
                    policy: true,
                    checker: true,
                    tools: true,
                    memory: true,
                };
                let again = cut(&run.setup, &run.trace, at, live)?;
                format!(
                    "{}{}",
                    page(&again.bench),
                    again.difference.unwrap_or_else(same)
                )
            }
            "d" => replay.difference.clone().unwrap_or_else(same),
            "e" => run
                .trace
                .events
                .iter()
                .map(describe)
                .collect::<Vec<_>>()
                .join("\n"),
            _ => KEYS.into(),
        };
        writeln!(out, "{text}").map_err(io)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::examples::Setup;
    use super::super::machines::C64;
    use super::super::runs::TRIP;
    use super::*;

    fn trip() -> Run {
        let setup = Setup {
            epoch: 40,
            ..Setup::new("desk", &C64)
        };
        let mut bench = setup.bench().unwrap();
        bench.request(TRIP, pad::YES);
        Run {
            name: "trip".into(),
            setup,
            trace: bench.kit.trace,
        }
    }

    /// The sample of section 5.5, letter for letter.
    #[test]
    fn the_page_matches_the_document() {
        let run = trip();
        let page = page(&exact(&run.setup, &run.trace).unwrap().bench);
        let wanted = "run 41   Dot   RULES   8 steps allowed
 1  days        3 MAR, 12 JUN     -> 101          ok
 2  divide      101, 7            -> 14 left 3    ok
 3  note        \"TRIP: 14 WEEKS 3 DAYS\"           asked, yes, saved
 stop: done     checks 4/4   refused 0   stale 0
";
        assert_eq!(page, wanted);
    }

    #[test]
    fn letters_move_through_the_steps() {
        let mut out = Vec::new();
        browse(&trip(), "n\n\nc\nd\nx\nq\nn\n".as_bytes(), &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("card of step 2"), "{text}");
        assert!(text.contains("slot 3   NUMBER 101   from TOOL"), "{text}");
        assert_eq!(text.matches("no difference").count(), 2, "{text}");
        assert_eq!(text.matches(KEYS).count(), 2);
    }
}
