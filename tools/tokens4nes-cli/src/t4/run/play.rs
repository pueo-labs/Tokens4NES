//! Plays a route on a machine and says what happened. Nothing here knows which
//! machine it is: the kit gives it something that is a [`Machine`].

use super::super::shelf::png::{Color, Image, Pixels};
use super::super::shelf::report::{Evidence, Finding, Level};
use super::super::shelf::route::{Action, Check, Route, TAP_FRAMES};
use super::game::advice;
use super::names::Place;
use std::collections::BTreeMap;

/// Frames a press may take to show before we remark on it.
const ANSWER: u64 = 30;
/// How often a game that has shown something is checked for an empty screen.
const LOOK: u64 = 15;
/// How a picture that could not be compared is listed, before its name.
pub const PICTURE: &str = "picture ";
/// Findings of one play that are spelled out. More would bury the first one.
const MOST: usize = 12;

/// Something that plays images, one frame at a time.
pub trait Machine {
    /// What to call it in a sentence, such as `our emulator`.
    fn name(&self) -> &str;
    /// Frames per second.
    fn rate(&self) -> f64;
    /// Run one frame with exactly these inputs held.
    fn step(&mut self, inputs: &[String]) -> Result<(), String>;
    /// The screen now.
    fn picture(&mut self) -> Result<Image, String>;
    /// Has the screen changed since this was last asked?
    fn changed(&mut self) -> Result<bool, String>;
    /// A value now. `None` means this machine cannot tell.
    fn read(&self, place: Place) -> Option<i64>;
    /// Whether two pictures of this machine may be compared colour by colour
    /// with stored ones. Another emulator has other shades for the same colours.
    fn exact_colors(&self) -> bool;
    /// Whether the pictures so far are what the console shows. A machine that
    /// cannot draw something is not asked whether a picture is right.
    fn shows_all(&self) -> bool {
        true
    }
    /// A second machine in the same state, to see what would have happened.
    fn twin(&self) -> Option<Box<dyn Machine>>;
}

/// One line of the story.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub frame: u64,
    pub text: String,
}

/// What came of a route.
#[derive(Debug, Default)]
pub struct Played {
    pub frames: u64,
    pub events: Vec<Event>,
    pub findings: Vec<Finding>,
    /// Pictures the route asked for, by name.
    pub shots: Vec<(String, Image)>,
    /// Pictures that show what went wrong, by file name without its ending.
    pub evidence: Vec<(String, Image)>,
    /// What each `expect picture` saw, by name, right or wrong.
    pub seen: Vec<(String, Image)>,
    pub checks: usize,
    pub passed: usize,
    /// Checks this machine could not make.
    pub skipped: Vec<String>,
    /// The last screen, when there was one.
    pub last: Option<Image>,
    /// Whether the route was played to its end.
    pub finished: bool,
}

/// Everything a play needs besides the machine.
pub struct Script<'a> {
    pub route: &'a Route,
    /// The route's file, or `None` for a play without one.
    pub file: Option<&'a str>,
    pub places: &'a BTreeMap<String, Place>,
    /// Stored pictures by name. A missing name is a picture nobody stored yet.
    pub pictures: &'a BTreeMap<String, Image>,
    /// Stop when this frame has been shown.
    pub until: Option<u64>,
    /// The command that plays this again, without `--until`.
    pub again: &'a str,
}

/// Why a play ended before its route did.
enum Stop {
    /// `--until` was reached.
    Here,
    /// A finding says why.
    Failed,
}

struct Player<'a> {
    script: &'a Script<'a>,
    machine: &'a mut dyn Machine,
    out: Played,
    line: usize,
    inputs: Vec<(u64, String)>,
    /// A press that has not changed the screen yet.
    waiting: Option<(u64, String)>,
    shown: bool,
    empty_since: Option<u64>,
    dropped: usize,
}

/// Play the whole route, or as much of it as makes sense.
pub fn play(machine: &mut dyn Machine, script: &Script) -> Played {
    let mut player = Player {
        script,
        machine,
        out: Played::default(),
        line: 0,
        inputs: Vec::new(),
        waiting: None,
        shown: false,
        empty_since: None,
        dropped: 0,
    };
    let mut stopped = None;
    for step in &script.route.steps {
        player.line = step.line;
        if let Err(stop) = player.step(&step.action) {
            stopped = Some(stop);
            break;
        }
    }
    player.finish(stopped)
}

/// Seconds as people read them.
pub fn seconds(frame: u64, rate: f64) -> String {
    format!("{:.1} s", frame as f64 / rate.max(1.0))
}

fn check_text(check: &Check) -> String {
    use super::super::shelf::route::Compare;
    let sign = match check.compare {
        Compare::Equal => "=",
        Compare::NotEqual => "!=",
        Compare::Less => "<",
        Compare::More => ">",
        Compare::AtMost => "<=",
        Compare::AtLeast => ">=",
    };
    format!("{} {sign} {}", check.name, check.value)
}

impl Player<'_> {
    fn note(&mut self, text: impl Into<String>) {
        self.out.events.push(Event {
            frame: self.out.frames,
            text: text.into(),
        });
    }

    fn step(&mut self, action: &Action) -> Result<(), Stop> {
        match action {
            Action::Wait(frames) => self.run(&[], *frames),
            Action::Tap { inputs, frames } => {
                let name = inputs.join("+");
                let more = if *frames == TAP_FRAMES {
                    String::new()
                } else {
                    format!(" for {frames} frames")
                };
                self.press(format!("tap {name}{more}"))?;
                self.run(inputs, *frames)?;
                self.run(&[], *frames)
            }
            Action::Hold { inputs, frames } => {
                self.press(format!("hold {} for {frames} frames", inputs.join("+")))?;
                self.run(inputs, *frames)
            }
            // The kit refuses these before it starts.
            Action::Move { .. } => Ok(()),
            Action::Until { check, within } => self.until(check, *within),
            Action::Expect(check) => {
                self.expect(check);
                Ok(())
            }
            Action::ExpectPicture(name) => self.expect_picture(name),
            Action::FirstChange { inputs, within } => self.first_change(inputs, *within),
            Action::Shot(name) => {
                let picture = self.picture()?;
                self.note(format!("picture {name}"));
                self.out.shots.push((name.clone(), picture));
                Ok(())
            }
        }
    }

    fn changed(&mut self) -> Result<bool, Stop> {
        let changed = self.machine.changed();
        changed.map_err(|problem| self.broke(problem))
    }

    fn press(&mut self, text: String) -> Result<(), Stop> {
        // From here on, a change is news.
        if self.out.frames > 0 {
            self.changed()?;
        }
        self.note(&text);
        self.waiting = Some((self.out.frames, text.clone()));
        self.inputs.push((self.out.frames, text));
        Ok(())
    }

    fn run(&mut self, inputs: &[String], frames: u32) -> Result<(), Stop> {
        (0..frames).try_for_each(|_| self.frame(inputs))
    }

    fn picture(&mut self) -> Result<Image, Stop> {
        let picture = self.machine.picture();
        picture.map_err(|problem| self.broke(problem))
    }

    /// The machine itself gave up.
    fn broke(&mut self, problem: String) -> Stop {
        let mut finding = self.finding("run.stopped", "The game stopped");
        finding.found = Some(problem);
        finding.why = Some("Nothing moves any more. A player has to switch off and on.".into());
        finding.fixes = vec![advice(
            "Look at the code that runs just before this frame. A jump into data, a wrong bank or a broken stack are the usual reasons.",
        )];
        self.fail(finding);
        Stop::Failed
    }

    /// One frame, and a look at everything that is odd without being asked.
    fn frame(&mut self, inputs: &[String]) -> Result<(), Stop> {
        if self.script.until == Some(self.out.frames) {
            return Err(Stop::Here);
        }
        if let Err(problem) = self.machine.step(inputs) {
            return Err(self.broke(problem));
        }
        self.out.frames += 1;
        // Comparing screens costs more than playing, so only ask when it matters.
        let changed = (self.waiting.is_some() || !self.shown) && self.changed()?;
        if changed {
            self.waiting = None;
        }
        if let Some((frame, press)) = &self.waiting
            && self.out.frames >= frame + ANSWER
        {
            let text =
                format!("nothing on the screen changed in the {ANSWER} frames after: {press}");
            self.note(text);
            self.waiting = None;
        }
        // The first picture is announced at once. After that an empty screen
        // is worth a look now and then.
        if (changed && !self.shown) || (self.shown && self.out.frames.is_multiple_of(LOOK)) {
            let empty = one_color(&self.picture()?);
            self.watch_screen(empty);
        }
        Ok(())
    }

    fn watch_screen(&mut self, empty: bool) {
        if !empty && !self.shown {
            self.shown = true;
            self.note("first picture on the screen");
        } else if empty && self.shown {
            self.empty_since.get_or_insert(self.out.frames);
        } else if let Some(since) = self.empty_since.take() {
            self.empty_ended(since);
        }
    }

    fn empty_ended(&mut self, since: u64) {
        let long = self.out.frames - since;
        // Two looks or more. One could be a fade between two rooms.
        if long >= LOOK * 2 {
            let text = format!("the screen was one colour for about {long} frames until here");
            self.note(text);
        }
    }

    fn until(&mut self, check: &Check, within: u32) -> Result<(), Stop> {
        let place = self.script.places[&check.name];
        let start = self.out.frames;
        self.out.checks += 1;
        loop {
            let Some(found) = self.machine.read(place) else {
                self.out.checks -= 1;
                self.out
                    .skipped
                    .push(format!("{}, and all after it", check_text(check)));
                return Err(Stop::Failed);
            };
            let waited = self.out.frames - start;
            if check.holds(found) {
                self.out.passed += 1;
                let text = match waited {
                    0 => format!("{} already", check_text(check)),
                    _ => format!("{} after {waited} frames", check_text(check)),
                };
                self.note(text);
                return Ok(());
            }
            if waited >= u64::from(within) {
                let title = format!("The game never reached {}", check_text(check));
                let mut finding = self.finding("route.until", title);
                finding.found = Some(format!("{} is {found}", check.name));
                finding.limit = Some(format!("{within} frames, from frame {start}"));
                finding.fixes = vec![
                    advice(format!(
                        "Look at the picture saved here. Is {} what the route waits for?",
                        check.name
                    )),
                    advice("If the game is right and only slower, allow more frames in the route."),
                ];
                self.fail(finding);
                return Err(Stop::Failed);
            }
            self.frame(&[])?;
        }
    }

    fn expect(&mut self, check: &Check) {
        let Some(found) = self.machine.read(self.script.places[&check.name]) else {
            self.out.skipped.push(check_text(check));
            return;
        };
        self.out.checks += 1;
        if check.holds(found) {
            self.out.passed += 1;
            self.note(format!("{} as expected", check_text(check)));
            return;
        }
        let title = format!("Expected {}, and it is {found}", check_text(check));
        let mut finding = self.finding("route.expect", title);
        finding.found = Some(format!("{} is {found}", check.name));
        finding.limit = Some(check_text(check));
        finding.fixes = vec![
            advice("If the game is wrong, look at what changes this value before this frame."),
            advice(format!(
                "If the game is right, change line {} of the route.",
                self.line
            )),
        ];
        self.fail(finding);
    }

    fn expect_picture(&mut self, name: &str) -> Result<(), Stop> {
        let seen = self.picture()?;
        if !self.machine.shows_all() {
            self.note(format!("picture {name} not compared"));
            self.out.skipped.push(format!("{PICTURE}{name}"));
            return Ok(());
        }
        self.out.seen.push((name.into(), seen.clone()));
        let Some(stored) = self.script.pictures.get(name) else {
            // A missing picture is for the kit to report, once.
            return Ok(());
        };
        self.out.checks += 1;
        let difference = difference(stored, &seen, self.machine.exact_colors());
        if difference.pixels == 0 {
            self.out.passed += 1;
            self.note(format!("picture {name} as expected"));
            return Ok(());
        }
        let title = format!("The screen is not the picture {name}");
        let mut finding = self.finding("route.picture", title);
        finding.found = Some(difference.words.clone());
        finding.limit = Some("0 pixels".into());
        finding.area = difference.area.clone();
        finding.why = Some(format!(
            "{name}-difference.png marks the pixels in red.{}",
            self.last_inputs()
        ));
        finding.fixes = vec![
            advice("If the new picture is wrong, look for what moved or changed colour."),
            advice(format!(
                "If it is right, store it: {} --accept",
                self.script.again
            )),
        ];
        self.out.evidence.push((name.to_string(), seen));
        if let Some(image) = difference.image {
            self.out
                .evidence
                .push((format!("{name}-difference"), image));
        }
        self.fail(finding);
        Ok(())
    }

    /// Hold the inputs and wait for the screen to answer. Where the machine
    /// can be copied, the copy plays on without the press, so that a game that
    /// moves by itself does not count as an answer.
    fn first_change(&mut self, inputs: &[String], within: u32) -> Result<(), Stop> {
        let mut twin = self.machine.twin();
        let before = match twin {
            None if self.out.frames > 0 => Some(self.picture()?),
            _ => None,
        };
        let name = inputs.join("+");
        let start = self.out.frames;
        self.press(format!("hold {name}, waiting for an answer"))?;
        self.waiting = None;
        self.out.checks += 1;
        for _ in 0..within {
            self.frame(inputs)?;
            let other = match &mut twin {
                Some(twin) => match twin.step(&[]).and_then(|()| twin.picture()) {
                    Ok(other) => Some(other),
                    Err(problem) => return Err(self.broke(problem)),
                },
                None => before.clone(),
            };
            let answered = other != Some(self.picture()?);
            if answered {
                self.out.passed += 1;
                let after = self.out.frames - start;
                self.note(format!("the screen answers {name} after {after} frames"));
                return Ok(());
            }
        }
        let title = format!("The screen does not answer {name} in time");
        let mut finding = self.finding("route.first-change", title);
        finding.found = Some(format!("no change in {within} frames"));
        finding.limit = Some(format!("{within} frames"));
        finding.why = Some("A late answer makes a game feel heavy.".into());
        finding.fixes = vec![
            advice("Read the pad at the start of the frame, and move things in that same frame."),
            advice("If nothing should happen here, take this line out of the route."),
        ];
        self.fail(finding);
        Ok(())
    }

    fn last_inputs(&self) -> String {
        let last: Vec<String> = self
            .inputs
            .iter()
            .rev()
            .take(3)
            .rev()
            .map(|(frame, text)| format!("{text} at frame {frame}"))
            .collect();
        if last.is_empty() {
            return String::new();
        }
        format!(" Before it: {}.", last.join(", "))
    }

    fn finding(&self, rule: &str, title: impl Into<String>) -> Finding {
        let frame = self.out.frames;
        Finding {
            rule: rule.into(),
            title: title.into(),
            file: self.script.file.map(Into::into),
            line: self.script.file.map(|_| self.line),
            frame: Some(frame),
            evidence: Some(Evidence::Measured(self.machine.name().into())),
            why: Some(self.last_inputs().trim().to_string()).filter(|text| !text.is_empty()),
            again: Some(format!("{} --until {frame}", self.script.again)),
            ..Finding::default()
        }
    }

    fn fail(&mut self, finding: Finding) {
        self.note(format!("WRONG: {}", finding.title));
        let errors = |f: &&Finding| f.level == Level::Error;
        if self.out.findings.iter().filter(errors).count() >= MOST {
            self.dropped += 1;
            return;
        }
        // One picture of the first thing that went wrong.
        if !self.out.evidence.iter().any(|(name, _)| name == "wrong")
            && let Ok(picture) = self.machine.picture()
        {
            self.out.evidence.push(("wrong".into(), picture));
        }
        self.out.findings.push(finding);
    }

    fn finish(mut self, stopped: Option<Stop>) -> Played {
        self.out.finished = stopped.is_none();
        self.out.last = self.machine.picture().ok();
        if let Some(since) = self.empty_since.take() {
            self.empty_ended(since);
        }
        let stopped_itself = self.out.findings.iter().any(|f| f.rule == "run.stopped");
        let text = match stopped {
            Some(Stop::Here) => "stopped here, as asked",
            Some(Stop::Failed) => "the rest of the route was not played",
            None => "end",
        };
        self.note(text);
        // One second is enough for a game to show something.
        if !self.shown && !stopped_itself && self.out.frames as f64 >= self.machine.rate() {
            let mut finding = self.finding("run.no-picture", "The screen never showed a picture");
            finding.found = Some(format!("one colour for {} frames", self.out.frames));
            finding.why = Some("A player sees an empty screen.".into());
            finding.fixes = vec![
                advice("Check that the game switches the display on after it has loaded its art."),
                advice(
                    "Check that the palette is loaded. With every colour the same there is nothing to see.",
                ),
            ];
            self.fail(finding);
        }
        if self.dropped > 0 {
            let text = format!("{} more checks failed after these", self.dropped);
            self.out.findings.push(Finding {
                rule: "route.more".into(),
                title: text,
                ..Finding::default()
            });
        }
        self.out
    }
}

pub fn one_color(image: &Image) -> bool {
    match &image.pixels {
        Pixels::Indexed { palette, indexes } => {
            let first = indexes.first().map(|&i| palette[usize::from(i)]);
            indexes
                .iter()
                .all(|&i| Some(palette[usize::from(i)]) == first)
        }
        Pixels::Direct(colors) => colors.iter().all(|color| Some(color) == colors.first()),
    }
}

/// How two pictures differ.
#[derive(Debug, Default)]
pub struct Difference {
    pub pixels: usize,
    /// The rectangle around every different pixel.
    pub area: Option<String>,
    pub words: String,
    /// The wanted picture, darker, with different pixels in red.
    pub image: Option<Image>,
}

/// Compare the picture we want with the one we have. Without `exact`, shades
/// may differ as long as every colour of one picture always stands for the
/// same colour of the other.
pub fn difference(want: &Image, have: &Image, exact: bool) -> Difference {
    if (want.width, want.height) != (have.width, have.height) {
        return Difference {
            pixels: want.width * want.height,
            words: format!(
                "the screen is {} by {} and the picture {} by {}",
                have.width, have.height, want.width, want.height
            ),
            ..Difference::default()
        };
    }
    let (want_colors, have_colors) = (want.colors(), have.colors());
    let wrong: Vec<bool> = if exact {
        let pairs = want_colors.iter().zip(&have_colors);
        pairs.map(|(a, b)| a != b).collect()
    } else {
        let forth = partners(&want_colors, &have_colors);
        let back = partners(&have_colors, &want_colors);
        let pairs = want_colors.iter().zip(&have_colors);
        pairs
            .map(|(a, b)| distinct(&forth[a], b) || distinct(a, &back[b]))
            .collect()
    };
    let pixels = wrong.iter().filter(|wrong| **wrong).count();
    if pixels == 0 {
        return Difference::default();
    }
    let (mut left, mut top, mut right, mut bottom) = (usize::MAX, usize::MAX, 0, 0);
    let mut shown: Vec<Color> = Vec::with_capacity(wrong.len());
    for (at, wrong) in wrong.iter().enumerate() {
        let (x, y) = (at % want.width, at / want.width);
        if *wrong {
            (left, top) = (left.min(x), top.min(y));
            (right, bottom) = (right.max(x), bottom.max(y));
            shown.push([255, 0, 64, 255]);
        } else {
            let [r, g, b, _] = want_colors[at];
            shown.push([r / 3, g / 3, b / 3, 255]);
        }
    }
    Difference {
        pixels,
        area: Some(format!("x {left} to {right}, y {top} to {bottom}")),
        words: format!("{pixels} pixels differ"),
        image: Some(Image {
            width: want.width,
            height: want.height,
            pixels: Pixels::Direct(shown),
        }),
    }
}

/// For each colour of `from`, the colour of `to` it stands on most often.
fn partners(from: &[Color], to: &[Color]) -> BTreeMap<Color, Color> {
    let mut counts: BTreeMap<Color, BTreeMap<Color, usize>> = BTreeMap::new();
    for (a, b) in from.iter().zip(to) {
        *counts.entry(*a).or_default().entry(*b).or_default() += 1;
    }
    let most = |found: BTreeMap<Color, usize>| {
        let best = found.into_iter().max_by_key(|(_, count)| *count);
        best.map_or([0; 4], |(color, _)| color)
    };
    counts
        .into_iter()
        .map(|(color, found)| (color, most(found)))
        .collect()
}

/// More apart than two tellings of one colour.
fn distinct(a: &Color, b: &Color) -> bool {
    let apart = |i: usize| a[i].abs_diff(b[i]);
    apart(0).max(apart(1)).max(apart(2)) > 8
}
