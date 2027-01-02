//! `run` and `test` as a maker uses them, on a tiny cartridge that is written
//! out here byte by byte. Each fault a game can have is put in on purpose.

use super::super::shelf::paths::{Project, Scratch};
use super::super::shelf::png;
use super::super::shelf::report::{Exit, Level, Report};
use super::{installed, run};

/// Start turns the screen red and sets `$11`. A is so slow that frames are
/// missed. Select runs into a byte that is no instruction. `$13` comes from
/// memory that the program never set.
#[rustfmt::skip]
const PROGRAM: [u8; 152] = [
    0x78, 0xD8, 0xA2, 0xFF, 0x9A, // C000: no interrupts, stack at the top
    0x2C, 0x02, 0x20, 0x10, 0xFB, // C005: wait for the picture chip, twice
    0x2C, 0x02, 0x20, 0x10, 0xFB,
    0xA9, 0x00, 0x85, 0x10, 0x85, 0x11, // C00F: $10 counts, $11 is the scene
    0xAD, 0x00, 0x03, 0x29, 0x01, 0x85, 0x13, // C015: $13 from unset memory
    0xA9, 0x3F, 0x8D, 0x06, 0x20, 0xA9, 0x00, 0x8D, 0x06, 0x20,
    0xA9, 0x0F, 0x8D, 0x07, 0x20, // C026: a black screen
    0xA9, 0x00, 0x8D, 0x06, 0x20, 0x8D, 0x06, 0x20, // C02B: start at the top left
    0xA9, 0x0A, 0x8D, 0x01, 0x20, // C033: picture on
    0xA9, 0x80, 0x8D, 0x00, 0x20, // C038: call C040 after every picture
    0x4C, 0x3D, 0xC0,
    0xE6, 0x10, 0xA9, 0x01, 0x8D, 0x16, 0x40, 0x85, 0x12, // C040
    0x4A, 0x8D, 0x16, 0x40,
    0xAD, 0x16, 0x40, 0x4A, 0x26, 0x12, 0x90, 0xF8, // C04D: the pad to $12
    0xA5, 0x12, 0x29, 0x10, 0xF0, 0x13, // C055: Start?
    0xA9, 0x01, 0x85, 0x11,
    0xA9, 0x3F, 0x8D, 0x06, 0x20, 0xA9, 0x00, 0x8D, 0x06, 0x20,
    0xA9, 0x16, 0x8D, 0x07, 0x20, // C069: a red screen
    0xA9, 0x00, 0x8D, 0x06, 0x20, 0x8D, 0x06, 0x20,
    0xA5, 0x12, 0x29, 0x80, 0xF0, 0x14, // C076: A?
    0xA9, 0x00, 0x8D, 0x00, 0x20, // C07C: no calls during this
    0xA2, 0x3C, 0xA0, 0x00, 0x88, 0xD0, 0xFD, 0xCA, 0xD0, 0xF8, // about 3 frames
    0xA9, 0x80, 0x8D, 0x00, 0x20,
    0xA5, 0x12, 0x29, 0x20, 0xF0, 0x01, // C090: Select?
    0x02, 0x40,
];
/// Where the picture starts, as the program tells $2006 at power on.
const START: usize = 0x2C;
/// Where the program chooses what the picture chip shows.
const PICTURE_ON: usize = 0x34;
/// The red of the second scene, and the register it is written to.
const RED: usize = 0x6A;
const RED_TO: usize = 0x6C;

fn image(change: impl Fn(&mut [u8])) -> Vec<u8> {
    let mut program = PROGRAM;
    change(&mut program);
    // Empty pictures in ROM, so that the screen is one plain colour.
    let mut image = vec![0u8; 16 + 0x4000 + 0x2000];
    image[..8].copy_from_slice(b"NES\x1a\x01\x01\x00\x08");
    image[16..16 + program.len()].copy_from_slice(&program);
    image[16 + 0x3ffa..16 + 0x4000].copy_from_slice(&[0x40, 0xc0, 0x00, 0xc0, 0x97, 0xc0]);
    image
}

struct Desk {
    home: Scratch,
    project: Project,
}

impl Desk {
    fn new(route: &str) -> Self {
        Self::with(&image(|_| ()), route)
    }

    fn with(image: &[u8], route: &str) -> Self {
        let home = Scratch::new().unwrap();
        let project = Project::open(home.path()).unwrap();
        let game = "t4 game 1\nvalue scene $0011\nvalue luck $0013\n";
        project.write("game.t4", game.as_bytes()).unwrap();
        project.write("build/game.nes", image).unwrap();
        let desk = Self { home, project };
        desk.route("first", route);
        desk
    }

    fn route(&self, name: &str, steps: &str) {
        let text = format!("t4 route 1\n{steps}");
        self.project
            .write(&format!("tests/{name}.route"), text.as_bytes())
            .unwrap();
    }

    fn words(&self, words: &[&str]) -> Vec<String> {
        let folder = self.home.path().to_str().unwrap();
        words
            .iter()
            .copied()
            .chain(["--project", folder])
            .map(String::from)
            .collect()
    }

    fn run(&self, words: &[&str]) -> Report {
        run(&self.words(&[words, &["--core", "none"]].concat()))
    }

    fn test(&self) -> Report {
        super::super::test::VERB.run.unwrap()(&self.words(&["--core", "none"]))
    }

    fn exists(&self, name: &str) -> bool {
        self.project.path(name).unwrap().exists()
    }
}

#[track_caller]
fn broke(report: &Report, rule: &str) {
    assert_eq!(report.exit(), Exit::Broke, "{}", report.to_text());
    let errors = report.findings.iter().filter(|f| f.level == Level::Error);
    let rules: Vec<&str> = errors.map(|f| f.rule.as_str()).collect();
    assert!(
        !rules.is_empty() && rules.iter().all(|r| *r == rule),
        "{}",
        report.to_text()
    );
}

#[track_caller]
fn passed(report: &Report) {
    assert_eq!(report.exit(), Exit::Passed, "{}", report.to_text());
}

const GOOD: &str =
    "wait 30\nshot before\ntap start\nuntil scene = 1 within 10\nexpect late = 0\nshot after\n";

#[test]
fn a_good_route_passes_and_leaves_everything_behind() {
    let desk = Desk::new(GOOD);
    let report = desk.run(&[]);
    passed(&report);
    let text = report.to_text();
    assert!(text.contains("2 of 2 checks passed"), "{text}");
    assert!(text.contains("frame 30     tap start"), "{text}");
    for name in [
        "before.png",
        "after.png",
        "last.png",
        "sound.wav",
        "end.state",
    ] {
        assert!(desk.exists(&format!("build/run/first/{name}")), "{name}");
    }
    let read = |name: &str| {
        desk.project
            .read(&format!("build/run/first/{name}"))
            .unwrap()
    };
    assert_ne!(read("before.png"), read("after.png"));
    // The same route leaves the same bytes.
    let first = ["after.png", "sound.wav", "end.state"].map(read);
    passed(&desk.run(&[]));
    assert_eq!(first, ["after.png", "sound.wav", "end.state"].map(read));
    passed(&desk.test());
}

#[test]
fn a_press_left_out_is_noticed() {
    let desk = Desk::new("wait 30\nuntil scene = 1 within 10\n");
    broke(&desk.run(&[]), "route.until");
    let report = desk.test();
    broke(&report, "route.until");
    assert!(report.to_text().contains("0 of 1 route passed"));
}

#[test]
fn a_wrong_expectation_names_its_line() {
    let desk = Desk::new("wait 30\nexpect scene = 1\n");
    let report = desk.run(&[]);
    broke(&report, "route.expect");
    assert_eq!(report.findings[0].line, Some(3));
    assert_eq!(report.findings[0].frame, Some(30));
}

#[test]
fn a_dark_screen_is_not_a_pass() {
    let dark = image(|program| program[PICTURE_ON] = 0);
    let desk = Desk::with(&dark, "wait 90\nexpect scene = 0\n");
    broke(&desk.run(&[]), "run.no-picture");
    broke(&desk.test(), "run.no-picture");
}

#[test]
fn a_crash_says_where() {
    let desk = Desk::new("wait 30\ntap select\nwait 10\n");
    let report = desk.run(&[]);
    broke(&report, "run.stopped");
    assert!(
        report.to_text().contains("$02 at $C096"),
        "{}",
        report.to_text()
    );
}

#[test]
fn late_frames_are_counted_and_shown() {
    let desk = Desk::new("wait 30\nhold a 30\nexpect late = 0\n");
    let report = desk.run(&[]);
    broke(&report, "route.expect");
    let late = report
        .findings
        .iter()
        .find(|f| f.rule == "nes.late-frame")
        .unwrap();
    assert!((31..34).contains(&late.frame.unwrap()), "{late:?}");
}

#[test]
fn pictures_are_stored_when_asked_and_compared_after() {
    let desk = Desk::new("wait 30\ntap start\nwait 5\nexpect picture red\n");
    broke(&desk.run(&[]), "route.no-picture");
    assert!(!desk.exists("tests/pictures/red.png"));
    broke(&desk.test(), "route.no-picture");
    passed(&desk.run(&["--accept"]));
    assert!(desk.exists("tests/pictures/red.png"));
    passed(&desk.test());
    // Another colour in the game, and the stored picture no longer fits.
    let blue = image(|program| program[RED] = 0x12);
    desk.project.write("build/game.nes", &blue).unwrap();
    broke(&desk.test(), "route.picture");
    broke(&desk.run(&[]), "route.picture");
    assert!(desk.exists("build/run/first/red-difference.png"));
}

/// A picture our emulator cannot draw is not compared, and says so.
#[test]
fn a_picture_that_scrolls_is_left_to_the_other_emulator() {
    let route = "expect picture moved\n";
    // Write the color to the scroll register instead of the palette.
    let scrolls = image(|program| program[RED_TO] = 0x05);
    let desk = Desk::with(&scrolls, &format!("wait 30\ntap start\n{route}"));
    for report in [desk.run(&[]), desk.run(&["--accept"]), desk.test()] {
        assert_eq!(report.exit(), Exit::Missing, "{}", report.to_text());
        assert!(
            report.to_text().contains("this game scrolls"),
            "{}",
            report.to_text()
        );
    }
    assert!(!desk.exists("tests/pictures/moved.png"));
    let Some(name) = installed() else { return };
    let words = |more: &[&str]| desk.words(&[more, &["--core", name]].concat());
    broke(&run(&words(&[])), "route.no-picture");
    passed(&run(&words(&["--accept"])));
    passed(&run(&words(&[])));
    passed(&super::super::test::VERB.run.unwrap()(&words(&[])));
}

/// The same when the picture changes while it is being shown.
#[test]
fn a_picture_that_changes_half_way_is_noticed() {
    let route = "wait 30\nhold a 8\nexpect picture half\n";
    // While A is held, the slow part ends somewhere inside the next picture.
    // Switch the display off and on there.
    let splits = image(|program| program[0x8E] = 0x01);
    let report = Desk::with(&splits, route).run(&[]);
    assert_eq!(report.exit(), Exit::Missing, "{}", report.to_text());
    assert!(
        report.to_text().contains("part of the way down"),
        "{}",
        report.to_text()
    );
}

#[test]
fn a_game_that_counts_on_empty_memory_is_caught() {
    let desk = Desk::new("wait 30\nexpect luck = 0\n");
    passed(&desk.run(&[]));
    let report = desk.test();
    broke(&report, "route.expect");
    assert!(
        report.to_text().contains("when memory holds noise"),
        "{}",
        report.to_text()
    );
}

#[test]
fn first_change_measures_the_answer() {
    let desk = Desk::new("wait 30\nfirst-change after start within 3\n");
    passed(&desk.run(&[]));
    desk.route("first", "wait 30\nfirst-change after b within 3\n");
    broke(&desk.run(&[]), "route.first-change");
}

#[test]
fn a_missing_emulator_is_never_a_pass() {
    // A board our emulator does not know, and no other one to ask.
    let mut odd = image(|_| ());
    odd[6] = 0x70;
    let desk = Desk::with(&odd, GOOD);
    assert_eq!(desk.run(&[]).exit(), Exit::Missing);
    let report = desk.test();
    assert_eq!(report.exit(), Exit::Missing);
    assert!(
        report.to_text().contains("0 of 1 route passed"),
        "{}",
        report.to_text()
    );
}

#[test]
fn without_routes_run_watches_and_test_fails() {
    let desk = Desk::new(GOOD);
    std::fs::remove_file(desk.project.path("tests/first.route").unwrap()).unwrap();
    passed(&desk.run(&["--until", "60"]));
    broke(&desk.test(), "test.no-routes");
}

#[test]
fn a_route_that_expects_nothing_gets_a_remark() {
    let desk = Desk::new("wait 30\n");
    let report = desk.test();
    passed(&report);
    assert!(report.findings.iter().any(|f| f.rule == "test.no-checks"));
}

#[test]
fn hostile_projects_are_answered() {
    for (route, rule) in [
        ("press start\n", "t4.line"),
        ("expect scor = 1\n", "t4.line"),
        ("expect $3000 = 1\n", "t4.line"),
        ("expect $07ff = 300\n", "route.expect"),
        ("hold left+right 4\n", "t4.line"),
        ("expect picture ../../a\n", "t4.line"),
    ] {
        let desk = Desk::new(route);
        let report = desk.run(&[]);
        assert_eq!(report.exit(), Exit::Broke, "{route}{}", report.to_text());
        let found: Vec<&str> = report.findings.iter().map(|f| f.rule.as_str()).collect();
        assert!(found.contains(&rule), "{route}{found:?}");
    }
    for bytes in [&b""[..], b"NES", b"NES\x1a\x01\x00\x00\x00", &[0xff; 4000]] {
        let desk = Desk::with(bytes, GOOD);
        assert_ne!(desk.run(&[]).exit(), Exit::Passed);
        assert_ne!(desk.run(&[]).exit(), Exit::Fault);
        assert_ne!(desk.test().exit(), Exit::Passed);
    }
    let desk = Desk::new(GOOD);
    for words in [
        &["--until", "soon"][..],
        &["--image", "../game.nes"],
        &["../first.route"],
    ] {
        let exit = desk.run(words).exit();
        assert!(exit == Exit::Usage || exit == Exit::Broke, "{words:?}");
    }
}

#[test]
fn another_emulator_sees_the_same() {
    let Some(name) = installed() else {
        eprintln!("not checked: no libretro core is installed");
        return;
    };
    let desk = Desk::new(GOOD);
    let words = desk.words(&["--core", name]);
    let report = run(&words);
    passed(&report);
    assert!(
        report
            .to_text()
            .contains("2 of its pictures show the same as ours"),
        "{}",
        report.to_text()
    );
    passed(&super::super::test::VERB.run.unwrap()(&words));
}

/// The project of the guide page, from its pictures to its last route.
#[test]
fn the_example_of_the_guide_works() {
    use std::process::Command;
    let kit =
        Project::open(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap();
    let desk = Desk::new(GOOD);
    std::fs::remove_file(desk.project.path("tests/first.route").unwrap()).unwrap();
    for name in [
        "game.t4",
        "game.cfg",
        "main.s",
        "art/hill.png",
        "art/kite.png",
        "art/star.png",
        "tests/first-star.route",
        "tests/evening.route",
        "tests/pictures/evening.png",
    ] {
        let bytes = kit.read(&format!("starters/kite_hill/{name}")).unwrap();
        desk.project.write(name, &bytes).unwrap();
    }
    let report = super::super::art::VERB.run.unwrap()(&desk.words(&[]));
    passed(&report);
    // Exact, so the console shows what was drawn.
    let colors = |name: &str| {
        png::read(&desk.project.read(name).unwrap())
            .unwrap()
            .colors()
    };
    assert_eq!(colors("art/hill.png"), colors("build/art/hill/rebuilt.png"));
    let tool = |name: &str, words: &str| {
        let words = words.split(' ');
        match Command::new(name)
            .args(words)
            .current_dir(desk.home.path())
            .status()
        {
            Ok(status) => assert!(status.success(), "{name}"),
            Err(problem) => {
                panic!("this test builds the example, and {name} does not start: {problem}")
            }
        }
    };
    let build = || {
        tool("ca65", "-g main.s -o build/main.o");
        tool(
            "ld65",
            "-C game.cfg build/main.o -o build/game.nes -Ln build/game.labels",
        );
    };
    build();
    let report = desk.test();
    passed(&report);
    assert!(report.to_text().contains("2 of 2 routes passed"));
    // Below the sky there are no sprites, so the console shows the drawing.
    let report = desk.run(&["tests/first-star.route"]);
    passed(&report);
    // The bell of the first star, and nothing before it.
    assert!(
        report.to_text().contains("Sound from 1."),
        "{}",
        report.to_text()
    );
    let rows = 150 * 256..;
    let console = &colors("build/run/first-star/start.png")[rows.clone()];
    assert_eq!(console, &colors("art/hill.png")[rows]);
    // Nothing is late, crowded or drawn at the wrong moment.
    assert!(report.findings.is_empty(), "{}", report.to_text());

    // A second sprite, with the lines the tool prints and nothing else.
    let bird = (0..256).map(|i| match (i % 16_usize, i / 16_usize) {
        (x, y) if x.abs_diff(8) + y.abs_diff(8) > 6 => [0; 4],
        (x, _) if x < 8 => [0x98, 0x96, 0x98, 255],
        _ => [0x08, 0x10, 0x90, 255],
    });
    let bird = png::Pixels::Direct(bird.collect());
    let image = png::Image {
        width: 16,
        height: 16,
        pixels: bird,
    };
    desk.project
        .write("art/bird.png", &png::write(&image).unwrap())
        .unwrap();
    let game = desk.project.read_text("game.t4").unwrap();
    let line = "art bird art/bird.png as sprite 16x16";
    let add = |more: &str| {
        let game = game.replace(
            "\nroute tests/first",
            &format!("{line}\n{more}\nroute tests/first"),
        );
        desk.project.write("game.t4", game.as_bytes()).unwrap();
        super::super::art::VERB.run.unwrap()(&desk.words(&["bird"]))
    };
    let report = add("");
    broke(&report, "nes.sprites-together");
    let lines: Vec<&str> = report.findings[0].fixes[0].text.lines().collect();
    let lines = &lines[1..lines.len() - 1];
    let report = add(&format!("{}\n", lines.join("\n").replace("          ", "")));
    passed(&report);
    let text = report.to_text();
    let (_, next) = text.split_once("Add these lines.\n").unwrap();
    let mut program = desk.project.read_text("main.s").unwrap();
    let mut blocks = next.split("            Below ").skip(1).peekable();
    assert!(blocks.peek().is_some());
    for block in blocks {
        let (place, lines) = block.split_once('\n').unwrap();
        let (lines, _) = lines.split_once("\n\n").unwrap_or((lines, ""));
        assert_eq!(program.matches(place).count(), 1, "{place}");
        program = program.replace(place, &format!("{place}\n{lines}\n"));
    }
    desk.project.write("main.s", program.as_bytes()).unwrap();
    broke(&desk.test(), "t4.old-build");
    build();
    passed(&desk.run(&["tests/first-star.route"]));
    let shown = colors("build/run/first-star/caught.png");
    let drawn = colors("art/bird.png");
    for (i, color) in drawn.iter().enumerate().filter(|(_, color)| color[3] > 0) {
        assert_eq!(shown[(80 + i / 16) * 256 + 100 + i % 16], *color, "{i}");
    }
}

/// $2006 moves the picture as much as $2005 does. The screen is one colour, so
/// nothing but the start of the picture can tell.
#[test]
fn a_picture_moved_by_the_address_register_is_noticed() {
    let moved = image(|program| program[START] = 0x05);
    let desk = Desk::with(&moved, "wait 30\nexpect picture moved\n");
    for report in [desk.run(&[]), desk.run(&["--accept"]), desk.test()] {
        assert_eq!(report.exit(), Exit::Missing, "{}", report.to_text());
    }
    assert!(!desk.exists("tests/pictures/moved.png"));
}

/// Bit 0 of $2001 leaves only greys, and bits 5 to 7 tint the picture.
#[test]
fn grey_and_tinted_pictures_are_drawn_and_stored_as_shown() {
    let red = [0x98, 0x22, 0x20];
    for (bits, wanted) in [
        (0x0A, red),
        (0x0B, [0x98, 0x96, 0x98]),
        (0x2A, [red[0], 0x1C, 0x1B]),
        (0x4A, [0x80, red[1], 0x1B]),
        (0x8A, [0x80, 0x1C, red[2]]),
    ] {
        let desk = Desk::with(
            &image(|program| program[PICTURE_ON] = bits),
            "wait 30\ntap start\nwait 5\nexpect picture red\n",
        );
        passed(&desk.run(&["--accept"]));
        let stored = png::read(&desk.project.read("tests/pictures/red.png").unwrap()).unwrap();
        let [r, g, b, _] = stored.colors()[0];
        let near = [r, g, b].iter().zip(wanted).all(|(a, b)| a.abs_diff(b) < 4);
        assert!(
            near,
            "${bits:02X}: {r:02x} {g:02x} {b:02x}, not {wanted:02x?}"
        );
        if let Some(name) = installed() {
            passed(&run(&desk.words(&["--core", name])));
        }
    }
}

#[test]
fn nothing_is_stored_while_something_else_is_wrong() {
    let desk = Desk::new("wait 30\nexpect scene = 1\nexpect picture dark\n");
    let report = desk.run(&["--accept"]);
    broke(&report, "route.expect");
    assert!(
        report.to_text().contains("Nothing was stored"),
        "{}",
        report.to_text()
    );
    assert!(!desk.exists("tests/pictures/dark.png"));
    // Stored means passed, even where an older picture was wrong.
    desk.route("first", "wait 30\nexpect scene = 0\nexpect picture dark\n");
    passed(&desk.run(&["--accept"]));
    let red = image(|program| program[RED - 0x43] = 0x16);
    desk.project.write("build/game.nes", &red).unwrap();
    broke(&desk.run(&[]), "route.picture");
    let report = desk.run(&["--accept"]);
    passed(&report);
    assert!(
        report.to_text().contains("passes now"),
        "{}",
        report.to_text()
    );
    passed(&desk.test());
    assert_eq!(desk.run(&["--accept", "--until", "40"]).exit(), Exit::Usage);
}

/// Set back the date of a file.
fn age(desk: &Desk, name: &str, seconds: u64) {
    let path = desk.project.path(name).unwrap();
    let file = std::fs::File::options().write(true).open(path).unwrap();
    let then = std::time::SystemTime::now() - std::time::Duration::from_secs(seconds);
    file.set_modified(then).unwrap();
}

/// A project whose files are all older than its game.
fn built(files: &[(&str, &str)]) -> Desk {
    let desk = Desk::new(GOOD);
    for (name, text) in files {
        desk.project.write(name, text.as_bytes()).unwrap();
        age(&desk, name, 100);
    }
    age(&desk, "build/game.nes", 50);
    desk
}

#[track_caller]
fn old(report: &Report, name: &str) {
    broke(report, "t4.old-build");
    assert!(report.to_text().contains(name), "{}", report.to_text());
}

/// Whatever goes into a game counts, and what it is called does not matter.
#[test]
fn an_old_build_does_not_pass() {
    let files = [
        ("main.s", ".include \"src/more.inc\"\n"),
        (
            "src/more.inc",
            ".incbin \"../gfx/font.txt\" ; words, but a source names it\n",
        ),
        ("gfx/font.txt", "a"),
        ("game.cfg", "MEMORY {}"),
        ("map.bin", "a"),
        ("hit.dmc", "a"),
        ("sky.pal", "a"),
        ("copy.mac", "a"),
        ("talk.s65", "a"),
        ("level.what", "a"),
        ("Makefile", "a"),
    ];
    for (name, text) in files {
        // First seen with a newer file: the date is all there is.
        let desk = built(&files);
        age(&desk, name, 20);
        old(&desk.test(), name);
        // Playing it is fine, but not without a word, and nothing is stored.
        let report = desk.run(&[]);
        passed(&report);
        assert!(report.findings.iter().any(|f| f.rule == "t4.old-build"));
        broke(&desk.run(&["--accept"]), "t4.old-build");

        // Seen before, so what it holds counts, with any date.
        age(&desk, name, 100);
        passed(&desk.test());
        age(&desk, name, 20);
        passed(&desk.test());
        desk.project
            .write(name, format!("{text} ").as_bytes())
            .unwrap();
        age(&desk, name, 200);
        old(&desk.test(), name);
        old(&desk.test(), name);
        desk.project.write(name, text.as_bytes()).unwrap();
        passed(&desk.test());
        std::fs::remove_file(desk.project.path(name).unwrap()).unwrap();
        old(&desk.test(), name);
        // A new build, and all is well again.
        desk.project.write(name, text.as_bytes()).unwrap();
        desk.project
            .write("build/game.nes", &image(|_| ()))
            .unwrap();
        passed(&desk.test());
    }
}

#[test]
fn what_never_goes_into_a_game_may_change() {
    let desk = built(&[("main.s", "; the game\n")]);
    passed(&desk.test());
    for name in [
        "notes.txt",
        "README",
        "art/idea.png",
        "main.o",
        "main.s~",
        "build/other.s",
        ".git/index",
        "tests/pictures/old.png",
    ] {
        desk.project.write(name, b"later").unwrap();
        passed(&desk.test());
    }
}

#[test]
fn what_nobody_looked_at_is_said() {
    let desk = built(&[(
        "main.s",
        "  .include \"nes.inc\"\n  .incbin \"../../up.bin\"\n  .incbin name\n; .include \"no.inc\"\n",
    )]);
    let text = desk.test().to_text();
    for what in [
        "nes.inc has changed",
        "../../up.bin has changed",
        "what main.s:3 includes",
        "a file with an older date",
    ] {
        assert!(text.contains(what), "{what}\n{text}");
    }
    assert!(!text.contains("no.inc"), "{text}");
    // From now on its contents are known.
    let text = desk.test().to_text();
    assert!(!text.contains("a file with an older date"), "{text}");
}

#[cfg(unix)]
#[test]
fn links_are_followed_inside_the_project_and_named_outside() {
    use std::os::unix::fs::symlink;
    let desk = built(&[("main.s", "; the game\n"), ("build/real.bin", "a")]);
    let inside = |name: &str| desk.home.path().join(name);
    symlink("build/real.bin", inside("map.bin")).unwrap();
    symlink(".", inside("round")).unwrap();
    let away = Scratch::new().unwrap();
    std::fs::write(away.path().join("x"), "x").unwrap();
    symlink(away.path().join("x"), inside("away.bin")).unwrap();
    let report = desk.test();
    passed(&report);
    let text = report.to_text();
    assert!(text.contains("away.bin has changed"), "{text}");
    desk.project.write("build/real.bin", b"b").unwrap();
    old(&desk.test(), "map.bin");
}

/// A picture bank that changes while the screen is drawn, on a CNROM board.
#[test]
fn a_bank_switched_half_way_is_noticed() {
    let route = "wait 30\nhold a 8\nexpect picture half\n";
    for (bank, splits) in [(0x80, false), (0x81, true)] {
        let mut image = image(|program| {
            program[0x8C] = bank;
            program[0x8E..0x90].copy_from_slice(&[0x00, 0x80]);
        });
        image[5] = 2;
        image[6] = 0x30;
        image.extend([0xff; 0x2000]);
        let desk = Desk::with(&image, route);
        let report = desk.run(&["--accept"]);
        let wanted = if splits { Exit::Missing } else { Exit::Passed };
        assert_eq!(report.exit(), wanted, "{}", report.to_text());
        assert_eq!(desk.exists("tests/pictures/half.png"), !splits);
    }
}

/// Two emulators that see different pictures: nobody knows which is right.
#[test]
fn nothing_is_stored_when_the_emulators_differ() {
    let desk = Desk::new("wait 30\nexpect picture dark\n");
    let (session, _) = super::session::common("run", &mut desk.words(&[])).unwrap();
    let route = session.read_route("tests/first.route").unwrap();
    let play = || {
        let ours = super::Who::Ours;
        session
            .play(&route, ours, route.route.memory, None)
            .unwrap()
    };
    let (ours, mut other) = (play(), play());
    let keep = super::Keep {
        session: &session,
        route: &route,
        until: None,
        accept: true,
    };
    let (_, picture) = &mut other.played.seen[0];
    let mut colors = picture.colors();
    colors[0] = [255; 4];
    picture.pixels = png::Pixels::Direct(colors);
    let mut report = Report::new("run");
    keep.store(&mut report, &ours, Some(&other), true);
    broke(&report, "route.picture");
    assert!(!desk.exists("tests/pictures/dark.png"));
    let mut report = Report::new("run");
    keep.store(&mut report, &ours, Some(&play()), true);
    passed(&report);
    assert!(desk.exists("tests/pictures/dark.png"));
}

#[test]
fn a_picture_changed_after_it_was_converted_is_noticed() {
    let desk = Desk::new(GOOD);
    let art = |color: u8| {
        let pixels = png::Pixels::Direct(vec![[color, 0, 0, 255]; 64]);
        let image = png::Image {
            width: 8,
            height: 8,
            pixels,
        };
        desk.project
            .write("dot.png", &png::write(&image).unwrap())
            .unwrap();
    };
    let game = "t4 game 1\nvalue scene $0011\nart dot dot.png as background\n";
    desk.project.write("game.t4", game.as_bytes()).unwrap();
    let convert = || super::super::art::VERB.run.unwrap()(&desk.words(&["--reduce"]));
    let build = || {
        desk.project
            .write("build/game.nes", &image(|_| ()))
            .unwrap()
    };
    art(0);
    // Never converted, so the game cannot know it.
    passed(&desk.test());
    passed(&convert());
    build();
    passed(&desk.test());
    art(152);
    broke(&desk.test(), "t4.old-build");
    passed(&convert());
    broke(&desk.test(), "t4.old-build");
    build();
    passed(&desk.test());
    // What the project file says about the picture counts too.
    desk.project
        .write("game.t4", format!("{game}  reserve 4\n").as_bytes())
        .unwrap();
    broke(&desk.test(), "t4.old-build");

    // A file made by hand or by an older tool has no stamp.
    desk.project.write("game.t4", game.as_bytes()).unwrap();
    passed(&desk.test());
    let text = desk.project.read_text("build/art/dot/dot.inc").unwrap();
    let bare: Vec<&str> = text.lines().filter(|l| !l.contains("Stamp")).collect();
    desk.project
        .write("build/art/dot/dot.inc", bare.join("\n").as_bytes())
        .unwrap();
    build();
    let report = desk.test();
    broke(&report, "t4.old-build");
    assert!(report.to_text().contains("has no stamp"));
    // Nothing is there any more, and the program needs it.
    std::fs::remove_dir_all(desk.project.path("build/art").unwrap()).unwrap();
    passed(&desk.test());
    desk.project
        .write("main.s", b".include \"build/art/dot/dot.inc\"\n")
        .unwrap();
    build();
    let report = desk.test();
    broke(&report, "t4.old-build");
    assert!(report.to_text().contains("has not been converted"));
}

/// What `--apply` writes into the picture is what was converted.
#[test]
fn a_picture_mended_by_the_tool_is_not_called_old() {
    let desk = Desk::new(GOOD);
    let game = "t4 game 1\nvalue scene $0011\nart dot dot.png as background\n";
    desk.project.write("game.t4", game.as_bytes()).unwrap();
    // Five of the console's colours in one block.
    let codes = [0x0f_usize, 0x16, 0x27, 0x30, 0x21];
    for words in [
        &["dot", "--apply", "all"][..],
        &["dot", "--reduce", "--apply"],
    ] {
        let colors = (0..256).map(|i| {
            let [r, g, b] = crate::nes_emu::NES_PAL_RGB[codes[i / 16 % 5]];
            [r, g, b, 255]
        });
        let image = png::Image {
            width: 16,
            height: 16,
            pixels: png::Pixels::Direct(colors.collect()),
        };
        let before = png::write(&image).unwrap();
        desk.project.write("dot.png", &before).unwrap();
        passed(&super::super::art::VERB.run.unwrap()(&desk.words(words)));
        assert_ne!(desk.project.read("dot.png").unwrap(), before);
        desk.project
            .write("build/game.nes", &super::tests::image(|_| ()))
            .unwrap();
        passed(&desk.test());
    }
}

#[test]
fn the_ninth_sprite_on_a_line_is_reported() {
    #[rustfmt::skip]
    let place = |count: u8| [
        0xA2, 0x00, 0xA9, 0xFF, 0x9D, 0x00, 0x02, 0xE8, 0xD0, 0xFA, // all below the screen
        0xA9, 0x32, 0xA2, (count - 1) * 4, // the first ones at line 50
        0x9D, 0x00, 0x02, 0xCA, 0xCA, 0xCA, 0xCA, 0x10, 0xF7,
        0xA9, 0x02, 0x8D, 0x14, 0x40, 0xAD, 0x00, 0x03, 0x60,
    ];
    for (count, crowded) in [(8, false), (9, true)] {
        let mut image = image(|program| {
            program[0x15..0x18].copy_from_slice(&[0x20, 0x00, 0xC1]);
            program[PICTURE_ON] = 0x1A;
        });
        let code = place(count);
        image[16 + 0x100..][..code.len()].copy_from_slice(&code);
        let report = Desk::with(&image, "wait 30\nexpect scene = 0\n").run(&[]);
        passed(&report);
        let found = report.findings.iter().find(|f| f.rule == "nes.sprite-line");
        assert_eq!(found.is_some(), crowded, "{}", report.to_text());
        if let Some(finding) = found {
            assert!(finding.found.as_deref().unwrap().starts_with("9 sprites"));
            assert!(
                finding.area.as_deref().unwrap().starts_with("line 51,"),
                "{finding:?}"
            );
        }
    }
}

#[test]
fn a_name_with_two_meanings_gets_a_remark() {
    let desk = Desk::new("wait 30\nexpect frame = 30\n");
    let remarks = |report: &Report| {
        let found = report
            .findings
            .iter()
            .filter(|f| f.rule == "route.two-meanings");
        found.count()
    };
    assert_eq!(remarks(&desk.run(&[])), 0);
    let game = "t4 game 1\nvalue scene $0011\nvalue frame $0010\n";
    desk.project.write("game.t4", game.as_bytes()).unwrap();
    desk.project
        .write("build/game.nes", &image(|_| ()))
        .unwrap();
    let report = desk.run(&[]);
    passed(&report);
    assert_eq!(remarks(&report), 1, "{}", report.to_text());
}
