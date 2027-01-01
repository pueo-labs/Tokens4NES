//! Routes: what to press, and what should then be true.
//!
//! ```text
//! t4 route 1
//! boot memory random 7
//! wait 120
//! tap start
//! until scene = 2 within 300
//! hold right+a 90
//! expect late = 0
//! expect picture shelter
//! first-change after a within 3
//! shot shelter
//! ```
//!
//! This file reads a route. The kit plays it, because only the kit knows its
//! inputs and its memory. Steps follow each other without a gap, so two holds
//! in a row with `right` keep it down all the way through.

use super::lines::{self, Line, Problem};
use std::str::FromStr;

/// Frames a `tap` keeps its inputs down, and then up, unless it says more.
pub const TAP_FRAMES: u32 = 4;

/// The longest single step, about half a day at 50 frames a second. Every wait
/// ends, so a goal that is never reached is a failure and not a hang.
const MAX_FRAMES: u32 = 2_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    /// What memory holds when the power comes on.
    pub memory: Fill,
    pub steps: Vec<Step>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// Line in the route file, for messages.
    pub line: usize,
    pub action: Action,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Run with nothing held.
    Wait(u32),
    /// Hold `inputs` for `frames`, then hold nothing for as long again.
    Tap { inputs: Vec<String>, frames: u32 },
    /// Hold `inputs` for `frames`.
    Hold { inputs: Vec<String>, frames: u32 },
    /// Move the mouse right and down, in the machine's own steps.
    Move { right: i32, down: i32 },
    /// Run with nothing held until `check` is true. Fail after `within` frames.
    Until { check: Check, within: u32 },
    /// Fail unless `check` is true now.
    Expect(Check),
    /// Fail unless the screen equals the stored picture of this name.
    ExpectPicture(String),
    /// Hold `inputs`, and fail unless the screen changes within this many frames.
    FirstChange { inputs: Vec<String>, within: u32 },
    /// Save the screen under this name.
    Shot(String),
}

/// A named value compared with a number, such as `scene = 2`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub compare: Compare,
    pub value: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compare {
    Equal,
    NotEqual,
    Less,
    More,
    AtMost,
    AtLeast,
}

impl Check {
    pub fn holds(&self, found: i64) -> bool {
        match self.compare {
            Compare::Equal => found == self.value,
            Compare::NotEqual => found != self.value,
            Compare::Less => found < self.value,
            Compare::More => found > self.value,
            Compare::AtMost => found <= self.value,
            Compare::AtLeast => found >= self.value,
        }
    }
}

/// What memory holds before a program has written it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fill {
    #[default]
    Zeros,
    Ones,
    /// Noise. The same number always gives the same noise.
    Random(u64),
}

impl Fill {
    /// The first `count` bytes of a memory filled this way.
    pub fn bytes(self, count: usize) -> Vec<u8> {
        let mut state = match self {
            Fill::Zeros => return vec![0; count],
            Fill::Ones => return vec![0xff; count],
            Fill::Random(seed) => seed,
        };
        let mut out = Vec::with_capacity(count + 8);
        while out.len() < count {
            // SplitMix64.
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            out.extend((z ^ (z >> 31)).to_le_bytes());
        }
        out.truncate(count);
        out
    }
}

/// Read a route. `inputs` are the names this machine has, such as `start`.
/// Several inputs at once are joined with `+`.
pub fn parse(file: &str, text: &str, inputs: &[&str]) -> Result<Route, Problem> {
    let document = lines::parse(file, text, "route", 1..=1)?;
    let mut route = Route {
        memory: Fill::default(),
        steps: Vec::new(),
    };
    let mut booted = false;
    for line in &document.lines {
        line.no_children()?;
        if line.word() == "boot" {
            if booted || !route.steps.is_empty() {
                return Err(line.error("boot belongs once, at the top of the route"));
            }
            booted = true;
            route.memory = boot(line)?;
        } else {
            route.steps.push(Step {
                line: line.number,
                action: action(line, inputs)?,
            });
        }
    }
    if route.steps.is_empty() {
        return Err(Problem {
            file: file.into(),
            line: 1,
            text: "this route has no steps".into(),
        });
    }
    Ok(route)
}

fn boot(line: &Line) -> Result<Fill, Problem> {
    match line.values().iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["memory", "zeros"] => Ok(Fill::Zeros),
        ["memory", "ones"] => Ok(Fill::Ones),
        ["memory", "random", seed] => seed
            .parse()
            .map(Fill::Random)
            .map_err(|_| line.error(format!("random needs a whole number, not {seed:?}"))),
        _ => Err(line.error("write this line as: boot memory zeros, ones or random NUMBER")),
    }
}

fn action(line: &Line, known: &[&str]) -> Result<Action, Problem> {
    let words: Vec<&str> = line.words.iter().map(String::as_str).collect();
    Ok(match words[..] {
        ["wait", count] => Action::Wait(frames(line, count)?),
        ["tap", names] => Action::Tap {
            inputs: inputs(line, names, known)?,
            frames: TAP_FRAMES,
        },
        ["tap", names, count] => Action::Tap {
            inputs: inputs(line, names, known)?,
            frames: frames(line, count)?,
        },
        ["hold", names, count] => Action::Hold {
            inputs: inputs(line, names, known)?,
            frames: frames(line, count)?,
        },
        ["move", right, down] => Action::Move {
            right: number(line, right)?,
            down: number(line, down)?,
        },
        ["until", name, sign, value, "within", count] => Action::Until {
            check: check(line, name, sign, value)?,
            within: frames(line, count)?,
        },
        ["expect", "picture", name] => Action::ExpectPicture(file_name(line, name)?),
        ["expect", name, sign, value] => Action::Expect(check(line, name, sign, value)?),
        ["first-change", "after", names, "within", count] => Action::FirstChange {
            inputs: inputs(line, names, known)?,
            within: frames(line, count)?,
        },
        ["shot", name] => Action::Shot(file_name(line, name)?),
        [word, ..] => {
            let form = match word {
                "wait" => "wait FRAMES",
                "tap" => "tap INPUTS, or tap INPUTS FRAMES",
                "hold" => "hold INPUTS FRAMES",
                "move" => "move RIGHT DOWN",
                "until" => "until NAME = VALUE within FRAMES",
                "expect" => "expect NAME = VALUE, or expect picture NAME",
                "first-change" => "first-change after INPUTS within FRAMES",
                "shot" => "shot NAME",
                _ => {
                    return Err(line.unknown(&[
                        "boot",
                        "wait",
                        "tap",
                        "hold",
                        "move",
                        "until",
                        "expect",
                        "first-change",
                        "shot",
                    ]));
                }
            };
            return Err(line.error(format!("write this line as: {form}")));
        }
        [] => unreachable!("a line has at least one word"),
    })
}

fn number<T: FromStr>(line: &Line, text: &str) -> Result<T, Problem> {
    text.parse()
        .map_err(|_| line.error(format!("expected a whole number, not {text:?}")))
}

fn frames(line: &Line, text: &str) -> Result<u32, Problem> {
    let count = number(line, text)?;
    if !(1..=MAX_FRAMES).contains(&count) {
        return Err(line.error(format!("frames go from 1 to {MAX_FRAMES}, not {count}")));
    }
    Ok(count)
}

fn inputs(line: &Line, names: &str, known: &[&str]) -> Result<Vec<String>, Problem> {
    let names: Vec<String> = names.split('+').map(Into::into).collect();
    match names.iter().find(|name| !known.contains(&name.as_str())) {
        Some(name) => Err(line.error(format!(
            "unknown input {name:?}. This machine has: {}",
            known.join(", ")
        ))),
        None => Ok(names),
    }
}

fn check(line: &Line, name: &str, sign: &str, value: &str) -> Result<Check, Problem> {
    let compare = match sign {
        "=" => Compare::Equal,
        "!=" => Compare::NotEqual,
        "<" => Compare::Less,
        ">" => Compare::More,
        "<=" => Compare::AtMost,
        ">=" => Compare::AtLeast,
        _ => {
            return Err(line.error(format!("compare with =, !=, <, >, <= or >=, not {sign:?}")));
        }
    };
    Ok(Check {
        name: name.into(),
        compare,
        value: number(line, value)?,
    })
}

/// Names of pictures become file names, so they stay simple.
fn file_name(line: &Line, name: &str) -> Result<String, Problem> {
    let simple = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if name.is_empty() || !name.chars().all(simple) {
        return Err(line.error(format!(
            "picture names use a to z, 0 to 9 and -, not {name:?}"
        )));
    }
    Ok(name.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const INPUTS: [&str; 3] = ["start", "right", "a"];

    fn read(body: &str) -> Result<Route, Problem> {
        parse("a.route", &format!("t4 route 1\n{body}"), &INPUTS)
    }

    #[test]
    fn reads_the_route_from_the_plan() {
        let route = read(
            "boot memory random 7
wait 120
tap start
until scene = 2 within 300
hold right+a 90
expect late = 0
expect picture shelter
first-change after a within 3
move -4 10
shot shelter
",
        )
        .unwrap();
        assert_eq!(route.memory, Fill::Random(7));
        let actions: Vec<Action> = route.steps.iter().map(|s| s.action.clone()).collect();
        let check = |name: &str, value| Check {
            name: name.into(),
            compare: Compare::Equal,
            value,
        };
        assert_eq!(
            actions,
            [
                Action::Wait(120),
                Action::Tap {
                    inputs: vec!["start".into()],
                    frames: TAP_FRAMES
                },
                Action::Until {
                    check: check("scene", 2),
                    within: 300
                },
                Action::Hold {
                    inputs: vec!["right".into(), "a".into()],
                    frames: 90
                },
                Action::Expect(check("late", 0)),
                Action::ExpectPicture("shelter".into()),
                Action::FirstChange {
                    inputs: vec!["a".into()],
                    within: 3
                },
                Action::Move {
                    right: -4,
                    down: 10
                },
                Action::Shot("shelter".into()),
            ]
        );
        assert_eq!(route.steps[2].line, 5);
    }

    #[test]
    fn mistakes_name_the_line_and_the_cure() {
        for (body, says) in [
            ("", "no steps"),
            ("wait", "wait FRAMES"),
            ("wait 0", "from 1 to"),
            ("wait 9999999", "from 1 to"),
            ("wait -1", "whole number"),
            ("tap fire", "This machine has: start, right, a"),
            ("tap right+", "unknown input"),
            ("until scene = 2", "within FRAMES"),
            ("until scene is 2 within 5", "compare with"),
            ("expect scene=2", "NAME = VALUE"),
            ("expect scene = two", "whole number"),
            ("expect picture ../a", "picture names"),
            ("shot A", "picture names"),
            ("dance", "Known here"),
            ("wait 1\n  wait 2", "takes no indented lines"),
            ("wait 1\nboot memory ones", "at the top"),
            ("boot memory", "zeros, ones or random"),
            ("boot memory random x", "whole number"),
        ] {
            let problem = read(body).unwrap_err();
            assert!(problem.text.contains(says), "{body:?}: {problem}");
        }
        assert_eq!(read("wait 1\nwait x").unwrap_err().line, 3);
    }

    #[test]
    fn checks_compare() {
        for (sign, results) in [
            ("=", [false, true, false]),
            ("!=", [true, false, true]),
            ("<", [true, false, false]),
            (">", [false, false, true]),
            ("<=", [true, true, false]),
            (">=", [false, true, true]),
        ] {
            let route = read(&format!("expect x {sign} 5")).unwrap();
            let Action::Expect(check) = &route.steps[0].action else {
                panic!("not an expectation");
            };
            assert_eq!([4, 5, 6].map(|found| check.holds(found)), results, "{sign}");
        }
    }

    #[test]
    fn noise_repeats_and_differs_by_seed() {
        let noise = Fill::Random(7).bytes(1000);
        assert_eq!(noise.len(), 1000);
        assert_eq!(noise, Fill::Random(7).bytes(1000));
        assert_ne!(noise, Fill::Random(8).bytes(1000));
        assert_eq!(noise[..13], Fill::Random(7).bytes(13));
        assert_eq!(Fill::Ones.bytes(2), [255, 255]);
        assert_eq!(Fill::Zeros.bytes(2), [0, 0]);
    }
}
