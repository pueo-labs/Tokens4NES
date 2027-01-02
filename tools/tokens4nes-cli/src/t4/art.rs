//! `cargo t4 art`: turn pictures into tiles, palettes and layouts, say which
//! place breaks which limit of the console, and show what it will look like.

mod color;
mod emit;
mod fit;
mod lessen;
mod plan;
mod reduce;
mod sprite;
#[cfg(test)]
mod tests;

use super::Verb;
use super::run::game::{self, Game, Place, Stop, advice};
use super::shelf::hash::sha256_hex;
use super::shelf::json::{Value, object};
use super::shelf::png::{self, Color, Image, Pixels};
use super::shelf::report::{Evidence, Exit, Finding, Level, Report};
use color::{codes_text, distance, rgb_text};
use emit::Written;
use fit::{Background, CLEAR, Picture, Trouble};
use plan::{Change, Kind, Plan, SCREEN, Source};
use sprite::{Sheet, Sprites};
use std::collections::BTreeMap;

pub const VERB: Verb = Verb {
    name: "art",
    about: "Turn pictures into backgrounds and sprites, and show the result",
    run: Some(run),
};

const USE: &str = "write: cargo t4 art [NAME or PICTURE.png] [--as background] [--as sprite 16x16] [--reduce] [--dither on|off] [--apply WHICH] [--project FOLDER]";
/// Frames a sheet may have.
const FRAMES: usize = 256;
/// Rounds of repairs for `--apply all`: blocks, then palettes, then tiles.
const ROUNDS: usize = 6;

fn run(args: &[String]) -> Report {
    try_run(args.to_vec()).unwrap_or_else(|report| *report)
}

/// What the words on the command line ask for.
struct Wish {
    reduce: bool,
    dither: Option<bool>,
    apply: Option<String>,
}

fn usage(problem: impl Into<String>) -> Stop {
    game::stopped("art", Exit::Usage, problem)
}

fn try_run(mut args: Vec<String>) -> Result<Report, Stop> {
    let place = game::place(&mut args).map_err(usage)?;
    let reduce = game::flag(&mut args, "--reduce");
    let dither = match game::option(&mut args, "--dither", "on or off")
        .map_err(usage)?
        .as_deref()
    {
        None => None,
        Some("on") => Some(true),
        Some("off") => Some(false),
        Some(_) => return Err(usage("--dither is on or off")),
    };
    // With --reduce there is only one thing to apply, so it needs no name.
    let apply = if reduce && game::flag(&mut args, "--apply") {
        Some("all".to_string())
    } else {
        game::option(&mut args, "--apply", "a place such as 48,32, or all").map_err(usage)?
    };
    let kind = kind_words(&mut args);
    if kind.as_ref().is_some_and(Vec::is_empty) {
        return Err(usage("--as needs background, or sprite 16x16, after it"));
    }
    if args.len() > 1 || args.iter().any(|word| word.starts_with('-')) {
        return Err(usage(USE));
    }
    if dither.is_some() && !reduce {
        return Err(usage("--dither goes together with --reduce"));
    }
    let wish = Wish {
        reduce,
        dither,
        apply,
    };
    let plans = plans(&place, args.pop(), kind)?;
    if wish.apply.is_some() && plans.len() != 1 {
        return Err(usage(
            "--apply changes a picture, so name one: cargo t4 art NAME --apply ...",
        ));
    }
    let mut report = Report::new("art");
    let mut facts = Vec::new();
    for plan in plans {
        let one = One {
            place: &place,
            wish: &wish,
            plan,
        };
        facts.push(one.convert(&mut report));
    }
    report.facts.push(("art".into(), Value::List(facts)));
    report.not_checked.push(
        "how the picture looks on a television, which shows these colours a little differently and may hide the outer 8 lines".into(),
    );
    Ok(report)
}

/// Take `--as background` or `--as sprite 16x16 tall` out of the words.
fn kind_words(args: &mut Vec<String>) -> Option<Vec<String>> {
    let at = args.iter().position(|word| word == "--as")?;
    args.remove(at);
    let mut out = Vec::new();
    while args.get(at).is_some_and(|word| !word.starts_with("--")) {
        let word = args.remove(at);
        let done = match out.len() {
            0 => word != "sprite",
            1 => args.get(at).is_none_or(|next| next != "tall"),
            _ => true,
        };
        out.push(word);
        if done {
            break;
        }
    }
    Some(out)
}

fn plans(
    place: &Place,
    name: Option<String>,
    kind: Option<Vec<String>>,
) -> Result<Vec<Plan>, Stop> {
    let game = Game::open("art", &place.project)?;
    let lines = game.art.iter().filter(|art| match &name {
        Some(name) => *name == art.name || *name == art.file,
        None => true,
    });
    let found: Vec<&game::ArtLine> = lines.collect();
    if let Some(words) = &kind
        && !found.is_empty()
        && name.is_some()
    {
        return Err(usage(format!(
            "{} already says what {} is, so leave out --as {}",
            game::FILE,
            found[0].name,
            words.join(" ")
        )));
    }
    if !found.is_empty() {
        let read = |art: &&game::ArtLine| {
            Plan::read(art).map_err(|problem| game::one_finding("art", game::broken_line(problem)))
        };
        return found.iter().map(read).collect();
    }
    let Some(name) = name else {
        return Err(usage(format!(
            "there is no picture to convert. Name one, such as cargo t4 art art/hill.png, or write this line in {}: art hill art/hill.png as background",
            game::FILE
        )));
    };
    if !name.ends_with(".png") && !name.ends_with(".px") {
        let known: Vec<&str> = game.art.iter().map(|art| art.name.as_str()).collect();
        let known = if known.is_empty() {
            format!("{} names no pictures", game::FILE)
        } else {
            format!("there are {}", known.join(", "))
        };
        return Err(usage(format!(
            "there is no art called {name:?}. {known}. A picture file ends in .png"
        )));
    }
    let words = kind.unwrap_or_else(|| vec!["background".into()]);
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    Ok(vec![Plan::bare(&name, &words).map_err(usage)?])
}

/// A picture that fits, of either kind.
enum Fitted {
    Background(Background),
    Sprites(Sprites),
}

/// NES colours for every pixel, and how they fit.
type Fit = Result<(Vec<u8>, Fitted), Vec<Trouble>>;

struct One<'a> {
    place: &'a Place,
    wish: &'a Wish,
    plan: Plan,
}

impl One<'_> {
    fn folder(&self) -> String {
        format!("build/art/{}", self.plan.name)
    }

    fn again(&self, more: &str) -> String {
        let plan = &self.plan;
        format!("cargo t4 art {}{more}{}", plan.name, self.place.suffix)
    }

    fn convert(mut self, report: &mut Report) -> Value {
        let (before, text) = (report.findings.len(), report.text.len());
        let fact = self.try_convert(report).unwrap_or_else(|troubles| {
            report.findings.extend(troubles);
            report
                .text
                .insert(text, format!("{}: not converted.", self.plan.name));
            if self.exists(&format!("{}.inc", self.plan.name)) {
                report.text.push(format!(
                    "  Careful: {} still holds the files of an older picture.",
                    self.folder()
                ));
            }
            object([
                ("name", self.plan.name.clone().into()),
                ("converted", false.into()),
            ])
        });
        let again = self.again("");
        for finding in &mut report.findings[before..] {
            finding.again.get_or_insert_with(|| again.clone());
        }
        fact
    }

    fn exists(&self, name: &str) -> bool {
        let path = self
            .place
            .project
            .path(&format!("{}/{name}", self.folder()));
        path.is_ok_and(|path| path.exists())
    }

    fn try_convert(&mut self, report: &mut Report) -> Result<Value, Vec<Finding>> {
        let project = &self.place.project;
        let broken = |title: String, file: &str| Finding {
            rule: "t4.picture".into(),
            title,
            file: Some(file.into()),
            ..Finding::default()
        };
        let file = self.plan.file.clone();
        let bytes = project
            .read(&file)
            .map_err(|problem| vec![broken(problem, &file)])?;
        let mut source =
            Source::read(&mut self.plan, &bytes).map_err(|problem| vec![broken(problem, &file)])?;
        let size = self.size(&source);
        if !size.is_empty() {
            return Err(size);
        }
        if self.plan.kind != Kind::Background && !source.has_clear() {
            // Most sheets without transparency are drawn on one colour.
            let corner = source.rgb[0];
            self.plan.clear = Some(corner);
            source = Source::of(&self.plan, source.image, source.grid);
            report.findings.push(Finding {
                rule: "nes.clear".into(),
                level: Level::Note,
                title: format!(
                    "Nothing is clear here, so {} counts as clear",
                    rgb_text(corner)
                ),
                file: Some(file.clone()),
                why: Some("That is the colour of the top left pixel.".into()),
                fixes: vec![advice(format!(
                    "Say so in {}: clear {}",
                    game::FILE,
                    rgb_text(corner)
                ))],
                ..Finding::default()
            });
        }
        let reduce = self.wish.reduce || self.plan.reduce;
        self.plan.dither = self.wish.dither.or(self.plan.dither);
        if let Some(which) = self.wish.apply.clone().filter(|_| !reduce) {
            source = self.repair(report, source, &which, &bytes)?;
        }
        if !reduce {
            let colors = self.colors(&source);
            let stop = colors.iter().any(|f| f.level == Level::Error);
            if stop {
                self.try_reduced(report, &source, &[]);
                return Err(colors);
            }
            report.findings.extend(colors);
        }
        let result = if reduce {
            self.reduce(&source)
        } else {
            self.exact(&source)
        };
        let (codes, fitted) = match result {
            Ok(result) => result,
            Err(troubles) => {
                self.try_reduced(report, &source, &troubles);
                return Err(fit::shorten(&troubles));
            }
        };
        let written = self.emit(&source, &codes, &fitted);
        let written = match written {
            Ok(written) => written,
            Err(problem) => {
                report.stop(
                    Exit::Fault,
                    format!("{}: {problem}. Nothing was written", self.plan.name),
                );
                return Ok(object([
                    ("name", self.plan.name.clone().into()),
                    ("converted", false.into()),
                ]));
            }
        };
        self.keep(report, &source, &codes, &fitted, written, reduce, &bytes)
            .map_err(|problem| vec![broken(problem, &file)])
    }

    fn size(&self, source: &Source) -> Vec<Finding> {
        let (width, height) = (source.width, source.height);
        let found = Some(format!("{width} by {height} pixels"));
        let base = Finding {
            rule: "nes.size".into(),
            file: Some(self.plan.file.clone()),
            found,
            evidence: Some(Evidence::Calculated),
            ..Finding::default()
        };
        let up = |value: usize, step: usize| value.next_multiple_of(step);
        let mut out = Vec::new();
        match self.plan.kind {
            Kind::Background => {
                if width > SCREEN.0 || height > SCREEN.1 {
                    out.push(Finding {
                        title: "The picture is larger than the screen".into(),
                        limit: Some(format!("{} by {}", SCREEN.0, SCREEN.1)),
                        fixes: vec![advice("Scale it down or cut it in a paint program. This tool does not choose what to lose.")],
                        ..base
                    });
                } else if width % 8 != 0 || height % 8 != 0 {
                    out.push(Finding {
                        title: "The picture does not end on a whole tile".into(),
                        limit: Some("sides that are multiples of 8".into()),
                        fixes: vec![advice(format!(
                            "Make it {} by {} pixels.",
                            up(width, 8),
                            up(height, 8)
                        ))],
                        ..base
                    });
                }
            }
            Kind::Sprite {
                width: w,
                height: h,
                ..
            } => {
                let frames = width / w * (height / h);
                if width % w != 0 || height % h != 0 {
                    out.push(Finding {
                        title: format!("The sheet does not hold whole frames of {w} by {h}"),
                        limit: Some(format!(
                            "a width in steps of {w} and a height in steps of {h}"
                        )),
                        fixes: vec![
                            advice(format!(
                                "Make it {} by {} pixels.",
                                up(width, w),
                                up(height, h)
                            )),
                            advice("Or write the real frame size after sprite."),
                        ],
                        ..base
                    });
                } else if frames > FRAMES {
                    out.push(Finding {
                        title: "The sheet has too many frames".into(),
                        found: Some(format!("{frames} frames")),
                        limit: Some(FRAMES.to_string()),
                        fixes: vec![advice("Split the sheet in two.")],
                        ..base
                    });
                } else {
                    out.extend(self.extras(frames, (w, h)));
                }
            }
        }
        out
    }

    /// Durations and hit boxes have to be about frames that are there.
    fn extras(&self, frames: usize, (w, h): (usize, usize)) -> Vec<Finding> {
        let wrong = |title: String, limit: String| Finding {
            rule: "nes.frame".into(),
            title,
            file: Some(game::FILE.into()),
            line: None,
            area: Some(format!("art {}", self.plan.name)),
            limit: Some(limit),
            ..Finding::default()
        };
        let mut out = Vec::new();
        for frame in self.plan.ticks.keys().filter(|frame| **frame >= frames) {
            out.push(wrong(
                format!("There is no frame {frame}"),
                format!("frames 0 to {}", frames - 1),
            ));
        }
        for [x, y, wide, high] in self.plan.hits.iter().map(|hit| hit.map(usize::from)) {
            if wide == 0 || high == 0 || x + wide > w || y + high > h {
                out.push(wrong(
                    format!("The hit box {x} {y} {wide} {high} is not inside the frame"),
                    format!("{w} by {h} pixels"),
                ));
            }
        }
        out
    }

    /// Colours the console does not have, and colours that would become one.
    fn colors(&self, source: &Source) -> Vec<Finding> {
        let base = Finding {
            rule: "nes.color".into(),
            file: Some(self.plan.file.clone()),
            evidence: Some(Evidence::Calculated),
            ..Finding::default()
        };
        if lessen::is_painting(source) {
            return vec![Finding {
                title: "This is a painting or a photo, not a drawing in NES colours".into(),
                found: Some(format!("{} colours", source.used.len())),
                limit: Some("13 on a screen, from a table of 52".into()),
                fixes: vec![advice(format!(
                    "Let the tool choose the nearest picture that fits, and look at it: {}",
                    self.again(" --reduce")
                ))],
                ..base
            }];
        }
        let mut of_code: BTreeMap<u8, Vec<(color::Rgb, plan::Used)>> = BTreeMap::new();
        for (&rgb, &used) in &source.used {
            of_code.entry(used.code).or_default().push((rgb, used));
        }
        let mut out = Vec::new();
        for (code, users) in &of_code {
            let said = |rgb: &color::Rgb| self.plan.colors.contains_key(rgb);
            let Some((first, rest)) = users.split_first() else {
                continue;
            };
            // One exact colour may have a few others near it. Name each that
            // the eye can tell from the first.
            for (rgb, used) in rest {
                if distance(first.0, *rgb) <= color::SAME || said(&first.0) && said(rgb) {
                    continue;
                }
                let (loser, at) = if used.off >= first.1.off && !said(rgb) {
                    (*rgb, used.at)
                } else {
                    (first.0, first.1.at)
                };
                let other = color::choices()
                    .filter(|choice| !of_code.contains_key(choice))
                    .min_by_key(|&choice| (distance(color::rgb(choice), loser), choice));
                let other = other.unwrap_or(color::BLACK);
                out.push(Finding {
                    title: format!(
                        "Two colours, {} and {}, both become {}",
                        rgb_text(first.0), rgb_text(*rgb), color::code_text(*code)
                    ),
                    area: Some(format!("{} first at {},{}", rgb_text(loser), at.0, at.1)),
                    why: Some("They look different in your picture and would be one colour on the console.".into()),
                    fixes: vec![
                        advice(format!(
                            "Under the art line in {}, choose another: color {} {}",
                            game::FILE, rgb_text(loser), color::code_text(other)
                        )),
                        advice(format!(
                            "Or say that one colour is right: color {} {}",
                            rgb_text(loser), color::code_text(*code)
                        )),
                    ],
                    ..base.clone()
                });
            }
        }
        out.truncate(8);
        let off: Vec<(&color::Rgb, &plan::Used)> = source
            .used
            .iter()
            .filter(|(_, used)| used.off > color::SAME)
            .collect();
        if out.is_empty() && !off.is_empty() {
            let names = off.iter().take(8).map(|(rgb, used)| {
                format!(
                    "{} becomes {} {}",
                    rgb_text(**rgb),
                    color::code_text(used.code),
                    rgb_text(color::rgb(used.code))
                )
            });
            out.push(Finding {
                level: Level::Warning,
                title: "Some colours are not ones the NES has".into(),
                found: Some(names.collect::<Vec<_>>().join(", ")),
                why: Some(
                    "The console shows its nearest colour instead. The rebuilt picture has it."
                        .into(),
                ),
                fixes: vec![advice(format!(
                    "If you want another one, say so under the art line in {}: color {} $17",
                    game::FILE,
                    rgb_text(*off[0].0)
                ))],
                ..base
            });
        }
        out
    }

    fn exact(&self, source: &Source) -> Fit {
        let codes: Vec<u8> = source
            .codes
            .iter()
            .map(|code| code.map_or(CLEAR, fit::plain))
            .collect();
        let picture = Picture {
            width: source.width,
            height: source.height,
            codes: &codes,
        };
        let fitted = match self.plan.kind {
            Kind::Background => Fitted::Background(fit::background(&self.plan, &picture, None)?),
            Kind::Sprite {
                width,
                height,
                tall,
            } => {
                let sheet = Sheet {
                    picture,
                    frame: (width, height),
                    tall,
                };
                Fitted::Sprites(sprite::sprites(&self.plan, &sheet)?)
            }
        };
        Ok((codes, fitted))
    }

    fn reduce(&self, source: &Source) -> Fit {
        match self.plan.kind {
            Kind::Background => {
                let (codes, fitted) = lessen::background(&self.plan, source)?;
                Ok((codes, Fitted::Background(fitted)))
            }
            Kind::Sprite {
                width,
                height,
                tall,
            } => {
                let (codes, fitted) = lessen::sprites(&self.plan, source, (width, height), tall)?;
                Ok((codes, Fitted::Sprites(fitted)))
            }
        }
    }

    fn emit(&self, source: &Source, codes: &[u8], fitted: &Fitted) -> Result<Written, String> {
        match (fitted, self.plan.kind) {
            (Fitted::Sprites(fitted), Kind::Sprite { width, height, .. }) => {
                let size = (source.width, source.height);
                emit::sprites(&self.plan, codes, size, (width, height), fitted)
            }
            (Fitted::Background(fitted), _) => emit::background(&self.plan, codes, fitted),
            (Fitted::Sprites(_), Kind::Background) => Err("a background became sprites".into()),
        }
    }

    /// After a failure: mark the places, and show what `--reduce` would give.
    fn try_reduced(&self, report: &mut Report, source: &Source, troubles: &[Trouble]) {
        let folder = self.folder();
        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        let side = if self.plan.kind == Kind::Background {
            16
        } else {
            8
        };
        let places: Vec<(usize, usize)> = troubles
            .iter()
            .filter_map(|trouble| {
                let (x, y) = trouble.name.split_once(',')?;
                Some((x.parse().ok()?, y.parse().ok()?))
            })
            .collect();
        if !places.is_empty()
            && let Ok(bytes) = png::write(&marked(&source.image, &places, side))
        {
            files.push((format!("{folder}/problems.png"), bytes));
            report
                .text
                .push(format!("  {folder}/problems.png marks the places"));
        }
        let reduced = self.reduce(source).ok();
        let reduced = reduced.and_then(|(codes, fitted)| self.emit(source, &codes, &fitted).ok());
        if let Some(Ok(bytes)) = reduced.map(|written| png::write(&written.rebuilt)) {
            files.push((format!("{folder}/reduced.png"), bytes));
            report.text.push(format!(
                "  {folder}/reduced.png shows what the tool can make of it. To get that: {}",
                self.again(" --reduce")
            ));
        }
        if let Err(problem) = self.write(&files) {
            report.stop(Exit::Broke, problem);
        }
    }

    fn write(&self, files: &[(String, Vec<u8>)]) -> Result<(), String> {
        let files: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
            .collect();
        self.place.project.write_all(&files)
    }

    /// Change the person's own picture, as they asked with `--apply`.
    fn repair(
        &self,
        report: &mut Report,
        mut source: Source,
        which: &str,
        bytes: &[u8],
    ) -> Result<Source, Vec<Finding>> {
        let wrong = |title: String| {
            vec![Finding {
                rule: "t4.apply".into(),
                title,
                file: Some(self.plan.file.clone()),
                ..Finding::default()
            }]
        };
        let colors = self.colors(&source);
        if colors.iter().any(|f| f.level == Level::Error) {
            return Err(colors);
        }
        let mut pixels = 0;
        for _ in 0..ROUNDS {
            let Err(troubles) = self.exact(&source) else {
                break;
            };
            let chosen = troubles
                .iter()
                .filter(|t| which == "all" || t.name == which);
            let changes: Vec<Change> = chosen.flat_map(|t| t.changes.iter().cloned()).collect();
            if changes.is_empty() {
                if pixels == 0 {
                    let mut names: Vec<&str> = troubles
                        .iter()
                        .filter(|t| !t.changes.is_empty())
                        .map(|t| t.name.as_str())
                        .collect();
                    names.truncate(12);
                    let names = if names.is_empty() {
                        "None of these places can be mended by changing colours".to_string()
                    } else {
                        format!("There are: all, {}", names.join(", "))
                    };
                    let mut out = wrong(format!("There is nothing to apply at {which:?}. {names}"));
                    out.extend(fit::shorten(&troubles));
                    return Err(out);
                }
                break;
            }
            pixels += changes
                .iter()
                .map(|change| change.pixels.len())
                .sum::<usize>();
            let image = source.repaint(&changes).map_err(wrong)?;
            source = Source::of(&self.plan, image, source.grid);
            if which != "all" {
                break;
            }
        }
        if pixels == 0 {
            report.text.push(format!(
                "{}: nothing to apply, the picture already fits.",
                self.plan.name
            ));
            return Ok(source);
        }
        let new = png::write(&source.image).map_err(wrong)?;
        self.replace(report, bytes, new, pixels).map_err(wrong)?;
        Ok(source)
    }

    /// Put `new` in the place of the picture, and keep the old one.
    fn replace(
        &self,
        report: &mut Report,
        old: &[u8],
        new: Vec<u8>,
        pixels: usize,
    ) -> Result<(), String> {
        let backup = format!("{}/original-{}.png", self.folder(), &sha256_hex(old)[..8]);
        // The old one is safe on the disk before the new one is written.
        self.write(&[(backup.clone(), old.to_vec())])?;
        self.write(&[(self.plan.file.clone(), new)])?;
        report.text.push(format!(
            "Changed {pixels} pixels of {}. The picture as it was is in {backup}",
            self.plan.file
        ));
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn keep(
        &self,
        report: &mut Report,
        source: &Source,
        codes: &[u8],
        fitted: &Fitted,
        written: Written,
        reduced: bool,
        bytes: &[u8],
    ) -> Result<Value, String> {
        let folder = self.folder();
        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        for (name, bytes) in written.files {
            files.push((format!("{folder}/{name}"), bytes));
        }
        let rebuilt = png::write(&written.rebuilt)?;
        files.push((format!("{folder}/rebuilt.png"), rebuilt.clone()));
        let large = png::write(&emit::enlarge(&written.rebuilt, 4))?;
        files.push((format!("{folder}/rebuilt-4x.png"), large));
        let changed = changed(source, codes);
        if reduced {
            files.push((format!("{folder}/before.png"), png::write(&source.image)?));
            files.push((
                format!("{folder}/difference.png"),
                png::write(&difference(source, codes))?,
            ));
        }
        self.write(&files)?;
        for old in [
            "problems.png",
            "reduced.png",
            "before.png",
            "difference.png",
        ] {
            let name = format!("{folder}/{old}");
            if !files.iter().any(|(new, _)| *new == name)
                && let Ok(path) = self.place.project.path(&name)
            {
                let _ = std::fs::remove_file(path);
            }
        }

        let name = &self.plan.name;
        let size = format!("{} by {} pixels", source.width, source.height);
        let (facts, lines) = match fitted {
            Fitted::Background(fitted) => describe_background(fitted),
            Fitted::Sprites(fitted) => describe_sprites(fitted),
        };
        report
            .text
            .push(format!("{name}: {} fits, {size}", self.plan.file));
        report.text.extend(
            lines
                .into_iter()
                .map(|(what, text)| format!("  {what:<9} {text}")),
        );
        if reduced {
            let all = source.width * source.height;
            let share = (changed * 1000).div_ceil(all);
            let mixing = if lessen::mixes(&self.plan, source) {
                ", with mixed dots"
            } else {
                ""
            };
            report.text.push(format!(
                "  {:<9} {changed} of {all} pixels look different now ({}.{}%){mixing}. Compare {folder}/before.png and difference.png",
                "Reduced", share / 10, share % 10
            ));
        }
        report.text.push(format!(
            "  {:<9} {folder}/rebuilt.png, and 4 times as large in rebuilt-4x.png",
            "Look at"
        ));
        report
            .text
            .push(format!("  {:<9} {folder}/{name}.inc", "Include"));
        if reduced && self.wish.apply.is_some() {
            if source.grid {
                return Err("a .px grid has to be changed by hand".into());
            }
            self.replace(report, bytes, rebuilt, changed)?;
        } else if reduced && !self.plan.reduce {
            report.text.push(format!(
                "  {:<9} your picture is unchanged. Write reduce under its line in {}, or change the picture with {}",
                "Keep it", game::FILE, self.again(" --reduce --apply")
            ));
        }
        let names: Vec<Value> = files.into_iter().map(|(name, _)| name.into()).collect();
        Ok(object([
            ("name", name.clone().into()),
            ("converted", true.into()),
            ("source", self.plan.file.clone().into()),
            ("reduced", reduced.into()),
            ("pixels_changed", if reduced { changed } else { 0 }.into()),
            ("fit", facts),
            ("files", names.into()),
        ]))
    }
}

fn count(number: usize, one: &str) -> String {
    format!("{number} {one}{}", if number == 1 { "" } else { "s" })
}

fn palettes_text(palettes: &[[u8; 3]; 4], used: &[bool; 4]) -> String {
    let used: Vec<String> = (0..4)
        .filter(|&i| used[i])
        .map(|i| format!("{i}: {}", codes_text(&palettes[i])))
        .collect();
    if used.is_empty() {
        "none needed".into()
    } else {
        used.join("   ")
    }
}

fn describe_background(fitted: &Background) -> (Value, Vec<(&'static str, String)>) {
    let squares = fitted.map.len();
    let repeats = squares.saturating_sub(fitted.count);
    let mut lines = vec![
        ("Backdrop", color::code_text(fitted.backdrop)),
        ("Palettes", palettes_text(&fitted.palettes, &fitted.used)),
        (
            "Tiles",
            format!(
                "{} different, {repeats} of {squares} squares repeat one",
                fitted.count
            ),
        ),
        ("Bytes", format!("{} for tiles", fitted.tiles.len() * 16)),
    ];
    if let Some(((ax, ay), (bx, by))) = fitted.mirrored.first() {
        lines.push((
            "Mirrors",
            format!(
                "{} of tiles mirror each other, such as {ax},{ay} and {bx},{by}. The background cannot flip a tile, so each needs its own. Sprites can.",
                count(fitted.mirrored.len(), "pair")
            ),
        ));
    }
    let facts = object([
        ("tiles", fitted.count.into()),
        ("limit", plan::TABLE.into()),
        ("repeats", repeats.into()),
        ("mirrored", fitted.mirrored.len().into()),
        ("backdrop", color::code_text(fitted.backdrop).into()),
        (
            "palettes",
            palettes_text(&fitted.palettes, &fitted.used).into(),
        ),
    ]);
    (facts, lines)
}

fn describe_sprites(fitted: &Sprites) -> (Value, Vec<(&'static str, String)>) {
    let pieces: usize = fitted.frames.iter().map(Vec::len).sum();
    let most = fitted.frames.iter().map(Vec::len).max().unwrap_or(0);
    let lines = vec![
        ("Palettes", palettes_text(&fitted.palettes, &fitted.used)),
        (
            "Frames",
            format!(
                "{}, with up to {}",
                count(fitted.frames.len(), "frame"),
                count(most, "sprite")
            ),
        ),
        (
            "Tiles",
            format!(
                "{} different. {} of {pieces} sprites repeat one, {} of them flipped",
                fitted.tiles.len(),
                fitted.repeats,
                fitted.flips
            ),
        ),
        (
            "Line",
            format!(
                "{} of 8 sprites on the fullest line, line {} of frame {}",
                fitted.peak, fitted.peak_at.1, fitted.peak_at.0
            ),
        ),
        ("Bytes", format!("{} for tiles", fitted.tiles.len() * 16)),
    ];
    let facts = object([
        ("tiles", fitted.tiles.len().into()),
        ("frames", fitted.frames.len().into()),
        ("most_sprites", most.into()),
        ("most_on_a_line", fitted.peak.into()),
        ("repeats", fitted.repeats.into()),
        ("flipped", fitted.flips.into()),
        (
            "palettes",
            palettes_text(&fitted.palettes, &fitted.used).into(),
        ),
    ]);
    (facts, lines)
}

/// Pixels that look different from the source on the console.
fn changed(source: &Source, codes: &[u8]) -> usize {
    let pairs = source.codes.iter().zip(codes);
    pairs
        .filter(|(old, new)| old.is_some_and(|old| fit::plain(old) != **new))
        .count()
}

/// Dark where nothing changed, and brighter the more a pixel changed.
fn difference(source: &Source, codes: &[u8]) -> Image {
    let pixels = source
        .rgb
        .iter()
        .zip(&source.codes)
        .zip(codes)
        .map(|((&own, old), &new)| {
            if old.is_none() || new == CLEAR {
                return [0, 0, 0, 255];
            }
            let off = distance(own, color::rgb(new)).isqrt().min(255) as u8;
            [off, off / 2, 0, 255]
        });
    Image {
        width: source.width,
        height: source.height,
        pixels: Pixels::Direct(pixels.collect()),
    }
}

/// The picture three times as large, with a frame around each place.
fn marked(image: &Image, places: &[(usize, usize)], side: usize) -> Image {
    const TIMES: usize = 3;
    const MARK: Color = [255, 0, 255, 255];
    let mut large = emit::enlarge(image, TIMES);
    let (width, height) = (large.width, large.height);
    if let Pixels::Direct(pixels) = &mut large.pixels {
        for &(x, y) in places {
            let (left, top) = (x * TIMES, y * TIMES);
            let (right, bottom) = (
                (left + side * TIMES).min(width),
                (top + side * TIMES).min(height),
            );
            for py in top..bottom {
                for px in left..right {
                    let edge = px < left + 2 || py < top + 2 || px + 2 >= right || py + 2 >= bottom;
                    if edge {
                        pixels[py * width + px] = MARK;
                    }
                }
            }
        }
    }
    large
}
