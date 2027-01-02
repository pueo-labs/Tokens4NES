//! One project with its image, its names and its routes, ready to be played.
//! `run` plays one route and keeps everything. `test` plays them all.

use super::super::shelf::host::Error;
use super::super::shelf::json::{Value, object};
use super::super::shelf::lines::quoted;
use super::super::shelf::paths::Scratch;
use super::super::shelf::png::{self, Image};
use super::super::shelf::report::{Exit, Finding, Level};
use super::super::shelf::route::{self, Action, Fill, Route, Step};
use super::super::shelf::wav::Sound;
use super::core::Core;
use super::game::{self, Game, Place as Home, Stop, advice, broken_line};
use super::names::{Names, Place};
use super::nes::{self, Ours};
use super::play::{self, Machine, Played, Script, seconds};
use super::stale;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Where `expect picture NAME` looks.
const PICTURES: &str = "tests/pictures";
const ROUTES: &str = "tests";
/// The longest route, one hour. A longer one is a slip of the finger.
const MAX_FRAMES: u64 = 216_000;
/// A play without a route: five seconds without a press.
const IDLE: u32 = 300;

pub struct Session {
    pub home: Home,
    pub game: Game,
    /// ` --image FILE` when it is not the one the project names.
    image_words: String,
    image: String,
    path: PathBuf,
    bytes: Vec<u8>,
    names: Names,
    /// Why our own emulator cannot play this image, if it cannot.
    pub unplayable: Option<String>,
}

/// A route that has been read and whose names all mean something.
pub struct RouteFile {
    /// Its path, or `None` for a play without a route.
    pub file: Option<String>,
    pub name: String,
    pub route: Route,
    places: BTreeMap<String, Place>,
    pub pictures: BTreeMap<String, Image>,
    /// Pictures the route expects that nobody has stored.
    pub missing: Vec<(usize, String)>,
    /// What is odd about the file, though it can be played.
    pub remarks: Vec<Finding>,
}

/// Who plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who<'a> {
    Ours,
    Core(&'a str),
}

/// What is left of a play.
pub struct Outcome {
    pub who: String,
    pub fill: Fill,
    pub rate: f64,
    pub played: Played,
    pub warnings: Vec<Finding>,
    pub not_checked: Vec<String>,
    /// Whether its pictures are what the console shows.
    pub shows_all: bool,
    pub sound: Option<Sound>,
    pub state: Option<Vec<u8>>,
    pub battery: Option<Vec<u8>>,
    pub values: Vec<(String, i64)>,
}

impl Session {
    /// A picture this route expects, which was played past and yet compared by
    /// nobody. That is not a pass, whatever else was right.
    pub fn nobody_saw(skipped: &[String], seen: &[String]) -> Option<String> {
        let blind = |text: &&String| {
            let name = text.strip_prefix(play::PICTURE).unwrap_or_default();
            !name.is_empty() && !seen.iter().any(|seen| seen == name)
        };
        let picture = skipped.iter().find(blind)?;
        Some(format!(
            "nobody could compare the {picture}, because our emulator does not draw everything this game does. Install the libretro core of mesen or nestopia"
        ))
    }

    pub fn open(command: &str, home: Home, image: Option<String>) -> Result<Self, Stop> {
        let stop = |exit, text: String| game::stopped(command, exit, text);
        let game = Game::open(command, &home.project)?;
        let named = image.is_some();
        let image_words = image
            .as_ref()
            .map_or(String::new(), |image| format!(" --image {}", quoted(image)));
        let image = image.unwrap_or_else(|| game.image.clone());
        let path = home
            .project
            .path(&image)
            .map_err(|problem| stop(Exit::Usage, problem))?;
        if !path.is_file() {
            let text = if named {
                format!("there is no file {image} in this project")
            } else {
                format!(
                    "there is no game at {image}. Build it first, or name another with --image FILE"
                )
            };
            return Err(stop(Exit::Usage, text));
        }
        let bytes = home
            .project
            .read(&image)
            .map_err(|problem| stop(Exit::Broke, problem))?;
        if !bytes.starts_with(b"NES\x1a") {
            let text = format!("{image} is not a NES image. It should start with the letters NES");
            return Err(stop(Exit::Broke, text));
        }
        let names = Names::load(&home.project, &game, &image)
            .map_err(|problem| stop(Exit::Broke, problem))?;
        Ok(Self {
            unplayable: nes::can_play(&bytes).err(),
            home,
            game,
            image_words,
            image,
            path,
            bytes,
            names,
        })
    }

    /// Say when the game is older than the files it is made from. An image
    /// that was asked for by name may be an old one on purpose.
    pub fn old_build(&self, level: Level) -> stale::Verdict {
        let level = if self.image_words.is_empty() {
            level
        } else {
            Level::Warning
        };
        let suffix = &self.home.suffix;
        stale::look(&self.home.project, &self.game, &self.image, suffix, level)
    }

    /// Every route of the project: those in `game.t4`, then the rest in `tests/`.
    pub fn routes(&self) -> Result<Vec<String>, String> {
        let mut routes = self.game.routes.clone();
        let folder = self.home.project.path(ROUTES)?;
        if folder.is_dir() {
            let problem = |e: std::io::Error| format!("cannot look into {ROUTES}: {e}");
            let mut found = Vec::new();
            for entry in std::fs::read_dir(folder).map_err(problem)? {
                let name = entry.map_err(problem)?.file_name();
                if let Some(name) = name.to_str().filter(|name| name.ends_with(".route")) {
                    found.push(format!("{ROUTES}/{name}"));
                }
            }
            found.sort();
            routes.extend(found);
        }
        let mut seen = std::collections::BTreeSet::new();
        routes.retain(|route| seen.insert(route.clone()));
        Ok(routes)
    }

    /// Read a route, its names and its pictures. Everything that can be wrong
    /// with the file is found here, before anything is played.
    pub fn read_route(&self, file: &str) -> Result<RouteFile, Box<Finding>> {
        let broken = |line, text: String| {
            Box::new(Finding {
                rule: "t4.line".into(),
                title: text,
                file: Some(file.into()),
                line,
                ..Finding::default()
            })
        };
        let text = self
            .home
            .project
            .read_text(file)
            .map_err(|problem| broken(None, problem))?;
        let route =
            route::parse(file, &text, &nes::INPUTS).map_err(|p| Box::new(broken_line(p)))?;
        let mut places = BTreeMap::new();
        let mut pictures = BTreeMap::new();
        let mut missing = Vec::new();
        let mut remarks: Vec<Finding> = Vec::new();
        let mut frames = 0u64;
        for Step { line, action } in &route.steps {
            let broken = |text| broken(Some(*line), text);
            frames += match action {
                Action::Wait(frames) => u64::from(*frames),
                Action::Tap { frames, .. } => 2 * u64::from(*frames),
                Action::Hold { frames, .. } => u64::from(*frames),
                Action::Until { within, .. } | Action::FirstChange { within, .. } => {
                    u64::from(*within)
                }
                _ => 0,
            };
            match action {
                Action::Tap { inputs, .. }
                | Action::Hold { inputs, .. }
                | Action::FirstChange { inputs, .. } => {
                    nes::check_inputs(inputs).map_err(broken)?
                }
                Action::Until { check, .. } | Action::Expect(check) => {
                    let place = self.names.find(&check.name).map_err(broken)?;
                    if let Some(address) = self.names.hidden(&check.name)
                        && !places.contains_key(&check.name)
                    {
                        remarks.push(two_meanings(file, *line, &check.name, address));
                    }
                    places.insert(check.name.clone(), place);
                }
                Action::ExpectPicture(name) => match self.stored(name).map_err(broken)? {
                    Some(image) => {
                        pictures.insert(name.clone(), image);
                    }
                    None => missing.push((*line, name.clone())),
                },
                Action::Move { .. } => {
                    return Err(broken("this machine has no mouse to move".into()));
                }
                Action::Wait(_) | Action::Shot(_) => {}
            }
        }
        if frames > MAX_FRAMES {
            return Err(broken(
                None,
                format!("this route can take {frames} frames. The limit is {MAX_FRAMES}, one hour"),
            ));
        }
        let name = file
            .strip_suffix(".route")
            .unwrap_or(file)
            .strip_prefix("tests/")
            .unwrap_or(file)
            .replace('/', "-");
        Ok(RouteFile {
            file: Some(file.into()),
            name,
            route,
            places,
            pictures,
            missing,
            remarks,
        })
    }

    /// A play without a route: switch on and watch.
    pub fn no_route(until: Option<u64>) -> RouteFile {
        let frames = until.map_or(IDLE, |until| until.clamp(1, MAX_FRAMES) as u32);
        let action = Action::Wait(frames);
        RouteFile {
            file: None,
            name: "no-route".into(),
            route: Route {
                memory: Fill::Zeros,
                steps: vec![Step { line: 0, action }],
            },
            places: BTreeMap::new(),
            pictures: BTreeMap::new(),
            missing: Vec::new(),
            remarks: Vec::new(),
        }
    }

    pub fn stored_name(name: &str) -> String {
        format!("{PICTURES}/{name}.png")
    }

    fn stored(&self, name: &str) -> Result<Option<Image>, String> {
        let file = Self::stored_name(name);
        if !self.home.project.path(&file)?.exists() {
            return Ok(None);
        }
        let image = png::read(&self.home.project.read(&file)?);
        image
            .map(Some)
            .map_err(|problem| format!("{file}: {problem}"))
    }

    /// The command that plays this route again.
    pub fn again(&self, route: &RouteFile) -> String {
        let route = route
            .file
            .as_ref()
            .map_or(String::new(), |file| format!(" --route {}", quoted(file)));
        format!(
            "cargo t4 run{route}{}{}",
            self.image_words, self.home.suffix
        )
    }

    /// Play `route`. `Error::Missing` means this emulator is not installed or
    /// cannot play the image, which is never a pass.
    pub fn play(
        &self,
        route: &RouteFile,
        who: Who,
        fill: Fill,
        until: Option<u64>,
    ) -> Result<Outcome, Error> {
        let again = self.again(route);
        let script = Script {
            route: &route.route,
            file: route.file.as_deref(),
            places: &route.places,
            pictures: &route.pictures,
            until,
            again: &again,
        };
        let battery = self.bytes[6] & 2 != 0;
        Ok(match who {
            Who::Ours => {
                if let Some(problem) = &self.unplayable {
                    return Err(Error::Missing(problem.clone()));
                }
                let mut machine = Ours::start(&self.bytes, fill).map_err(Error::Failed)?;
                let played = play::play(&mut machine, &script);
                let (state, save) = machine.state();
                Outcome {
                    who: nes::NAME.into(),
                    fill,
                    rate: machine.rate(),
                    warnings: machine.oddities(script.file, &again),
                    shows_all: machine.shows_all(),
                    not_checked: machine.not_drawn().into_iter().collect(),
                    values: self.values(&machine),
                    played,
                    sound: Some(machine.sound()),
                    state: Some(state),
                    battery: battery.then_some(save),
                }
            }
            Who::Core(name) => {
                let folder = Scratch::new().map_err(Error::Failed)?;
                let mut machine = Core::start(name, &self.path, folder.path(), fill)?;
                let played = play::play(&mut machine, &script);
                Outcome {
                    who: machine.version().to_string(),
                    fill,
                    rate: machine.rate(),
                    warnings: Vec::new(),
                    shows_all: true,
                    not_checked: machine.remark.iter().cloned().collect(),
                    values: self.values(&machine),
                    played,
                    sound: Some(machine.sound()),
                    state: None,
                    battery: machine.save().filter(|_| battery),
                }
            }
        })
    }

    /// The values that `game.t4` names, as they are now.
    fn values(&self, machine: &dyn Machine) -> Vec<(String, i64)> {
        let named = self.game.values.iter();
        named
            .filter_map(|value| {
                let place = self.names.find(&value.name).ok()?;
                Some((value.name.clone(), machine.read(place)?))
            })
            .collect()
    }

    /// What to say about a picture that a route expects and nobody stored.
    pub fn missing_picture(
        &self,
        route: &RouteFile,
        line: usize,
        name: &str,
        seen: &str,
    ) -> Finding {
        Finding {
            rule: "route.no-picture".into(),
            title: format!("Nobody has stored the picture {name} yet"),
            file: route.file.clone(),
            line: Some(line),
            fixes: vec![advice(format!(
                "Look at {seen}. If it is what you want, store it: {} --accept",
                self.again(route)
            ))],
            ..Finding::default()
        }
    }
}

/// A name that means one thing in a route and another in the game.
fn two_meanings(file: &str, line: usize, name: &str, address: u16) -> Finding {
    let means = match name {
        "frame" => "the number of pictures since power on",
        "late" => "the number of pictures the game was late for",
        _ => "the number of pictures it drew too late in",
    };
    Finding {
        rule: "route.two-meanings".into(),
        level: Level::Warning,
        title: format!("{name} in a route is {means}, not the {name} of your game"),
        file: Some(file.into()),
        line: Some(line),
        fixes: vec![advice(format!(
            "To look at your own, give it another name in {}, such as: value my-{name} ${address:04X}",
            game::FILE
        ))],
        ..Finding::default()
    }
}

impl Outcome {
    pub fn passed(&self) -> bool {
        self.played.finished && self.played.findings.is_empty()
    }

    /// `20.0 s, 1202 frames`
    pub fn length(&self) -> String {
        let frames = self.played.frames;
        format!("{}, {frames} frames", seconds(frames, self.rate))
    }

    pub fn checks(&self) -> String {
        match (self.played.passed, self.played.checks) {
            (0, 0) => "no checks".into(),
            (passed, 1) => format!("{passed} of 1 check passed"),
            (passed, all) => format!("{passed} of {all} checks passed"),
        }
    }

    pub fn story(&self) -> Vec<String> {
        let events = self.played.events.iter();
        events
            .map(|event| {
                let time = seconds(event.frame, self.rate);
                format!("  {time:>8}  frame {:<6} {}", event.frame, event.text)
            })
            .collect()
    }

    pub fn json(&self, files: &[String]) -> Value {
        let events = self.played.events.iter().map(|event| {
            object([
                ("frame", (event.frame as f64).into()),
                ("text", event.text.clone().into()),
            ])
        });
        let values = self
            .values
            .iter()
            .map(|(name, value)| (name.clone(), (*value as f64).into()));
        object([
            ("emulator", self.who.clone().into()),
            ("memory", fill_words(self.fill).into()),
            ("frames", (self.played.frames as f64).into()),
            ("frame_rate", self.rate.into()),
            ("finished", self.played.finished.into()),
            ("checks", self.played.checks.into()),
            ("passed", self.played.passed.into()),
            ("skipped", self.played.skipped.clone().into()),
            ("events", Value::List(events.collect())),
            ("values", Value::Object(values.collect())),
            ("files", files.to_vec().into()),
        ])
    }
}

pub fn fill_words(fill: Fill) -> String {
    match fill {
        Fill::Zeros => "zeros".into(),
        Fill::Ones => "ones".into(),
        Fill::Random(seed) => format!("noise {seed}"),
    }
}

/// When there was something to hear, in seconds from the start. The click of
/// the power switch, in the first tenth of a second, does not count.
pub fn heard(sound: &Sound) -> Option<(f64, f64)> {
    let click = (sound.rate / 10 * u32::from(sound.channels)) as usize;
    let loud = |sample: &i16| sample.unsigned_abs() > 200;
    let first = click + sound.samples.iter().skip(click).position(loud)?;
    let last = sound.samples.iter().rposition(loud)?;
    let time = |at: usize| at as f64 / f64::from(sound.channels) / f64::from(sound.rate);
    Some((time(first), time(last)))
}

/// Read the words every playing verb shares.
pub fn common(command: &str, args: &mut Vec<String>) -> Result<(Session, Option<String>), Stop> {
    let usage = |problem| game::stopped(command, Exit::Usage, problem);
    let core = game::option(args, "--core", "an emulator's name").map_err(usage)?;
    let image = game::option(args, "--image", "a file").map_err(usage)?;
    let home = game::place(args).map_err(usage)?;
    if let Some(core) = &core
        && core != "none"
        && !super::core::names().contains(&core.as_str())
    {
        let known = super::core::names().join(", ");
        return Err(usage(format!(
            "this kit knows the emulators {known}, and none for no second one, not {core:?}"
        )));
    }
    Ok((Session::open(command, home, image)?, core))
}
