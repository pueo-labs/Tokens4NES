//! The whole command on small projects: pictures in, files and answers out.
//! Every limit is tried at exactly the limit, and one step past it.

use super::super::shelf::paths::{Project, Scratch};
use super::super::shelf::png::{self, Color, Image, Pixels};
use super::super::shelf::report::{Exit, Level, Report};
use super::{color, run};

const SKY: u8 = 0x21;

struct Studio {
    home: Scratch,
    project: Project,
}

impl Studio {
    fn new(lines: &str) -> Self {
        let home = Scratch::new().unwrap();
        let project = Project::open(home.path()).unwrap();
        project
            .write("game.t4", format!("t4 game 1\n{lines}").as_bytes())
            .unwrap();
        Self { home, project }
    }

    fn draw(&self, name: &str, width: usize, height: usize, code: impl Fn(usize, usize) -> u8) {
        let colors = (0..width * height).map(|i| match code(i % width, i / width) {
            0xff => [0; 4],
            code => color::color(code),
        });
        self.paint(name, width, height, colors.collect());
    }

    fn paint(&self, name: &str, width: usize, height: usize, colors: Vec<Color>) {
        let image = Image {
            width,
            height,
            pixels: Pixels::Direct(colors),
        };
        self.project
            .write(name, &png::write(&image).unwrap())
            .unwrap();
    }

    fn art(&self, words: &[&str]) -> Report {
        let folder = self.home.path().to_str().unwrap();
        let all = words.iter().copied().chain(["--project", folder]);
        run(&all.map(String::from).collect::<Vec<_>>())
    }

    fn read(&self, name: &str) -> Vec<u8> {
        self.project.read(name).unwrap()
    }

    fn picture(&self, name: &str) -> Vec<Color> {
        png::read(&self.read(name)).unwrap().colors()
    }

    fn exists(&self, name: &str) -> bool {
        self.project.path(name).unwrap().exists()
    }
}

fn errors(report: &Report) -> Vec<&str> {
    let errors = report.findings.iter().filter(|f| f.level == Level::Error);
    errors.map(|f| f.rule.as_str()).collect()
}

#[track_caller]
fn passes(report: &Report) {
    assert_eq!(report.exit(), Exit::Passed, "{}", report.to_text());
}

#[track_caller]
fn breaks(report: &Report, rule: &str) {
    assert_eq!(report.exit(), Exit::Broke, "{}", report.to_text());
    assert!(!errors(report).is_empty(), "{}", report.to_text());
    assert!(
        errors(report).iter().all(|r| *r == rule),
        "{}",
        report.to_text()
    );
}

/// A 32 by 32 picture of sky with `codes` in the block at 16,0.
fn spotted(codes: &[u8]) -> impl Fn(usize, usize) -> u8 {
    move |x, y| match (x / 16, y / 16, y % 16) {
        (1, 0, row) if x % 2 == 0 => codes.get(row).copied().unwrap_or(SKY),
        _ => SKY,
    }
}

const SCENE: &str = "art scene scene.png as background\n  backdrop $21\n";

#[test]
fn a_fifth_colour_in_a_block_is_refused_and_four_are_not() {
    let studio = Studio::new(SCENE);
    studio.draw("scene.png", 32, 32, spotted(&[0x07, 0x17, 0x27]));
    passes(&studio.art(&[]));
    assert_eq!(
        studio.picture("scene.png"),
        studio.picture("build/art/scene/rebuilt.png")
    );

    studio.draw(
        "scene.png",
        32,
        32,
        spotted(&[0x07, 0x07, 0x17, 0x17, 0x26, 0x27, 0x27]),
    );
    let before = studio.read("scene.png");
    let report = studio.art(&[]);
    breaks(&report, "nes.block-colors");
    let finding = &report.findings[0];
    assert_eq!(finding.area.as_deref(), Some("block at 16,0"));
    assert!(finding.found.as_deref().unwrap().starts_with("5 colours"));
    // Two browns are easier to confuse than red and orange.
    assert!(
        finding.fixes[0]
            .text
            .starts_with("Change 16 pixels of $07 #3c1800, the first at 16,0, to $17 #783c00."),
        "{finding:?}"
    );
    assert_eq!(finding.fixes.len(), 2);
    assert_eq!(before, studio.read("scene.png"));
    assert!(studio.exists("build/art/scene/problems.png"));
    assert!(studio.exists("build/art/scene/reduced.png"));
    assert!(report.to_text().contains("older picture"));

    // What fix 1 promises is what happens, and the old picture is kept.
    let report = studio.art(&["scene", "--apply", "16,0"]);
    passes(&report);
    assert!(report.to_text().contains("Changed 16 pixels"));
    assert_ne!(before, studio.read("scene.png"));
    let folder = studio.project.path("build/art/scene").unwrap();
    let names = std::fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name());
    let kept = names
        .map(|n| n.into_string().unwrap())
        .find(|n| n.starts_with("original-"));
    assert_eq!(
        studio.read(&format!("build/art/scene/{}", kept.unwrap())),
        before
    );
    assert!(!studio.exists("build/art/scene/problems.png"));
}

#[test]
fn the_backdrop_does_not_hide_a_full_block() {
    // Four colours and none of them the backdrop: one too many.
    let studio = Studio::new(SCENE);
    let full = |codes: [u8; 4]| move |x: usize, y: usize| if x < 16 { codes[y % 4] } else { SKY };
    studio.draw("scene.png", 32, 16, full([0x07, 0x17, 0x27, 0x30]));
    let report = studio.art(&[]);
    breaks(&report, "nes.block-colors");
    assert!(
        report.findings[0]
            .limit
            .as_deref()
            .unwrap()
            .starts_with("3, and")
    );
    studio.draw("scene.png", 32, 16, full([0x07, 0x17, 0x27, 0x17]));
    passes(&studio.art(&[]));
}

/// 16 tiles across of blocks that each have a palette of three colours.
fn palettes_wanted(sets: &'static [[u8; 3]]) -> impl Fn(usize, usize) -> u8 {
    move |x, y| match (sets.get(x / 16), y % 16) {
        (Some(set), row @ 0..3) => set[row],
        _ => SKY,
    }
}

const FIVE: [[u8; 3]; 5] = [
    [1, 2, 0x11],
    [4, 5, 0x15],
    [7, 0x17, 0x27],
    [9, 0x19, 0x29],
    [0x0c, 0x1c, 0x2c],
];

#[test]
fn four_palettes_fit_and_a_fifth_does_not() {
    let studio = Studio::new(SCENE);
    studio.draw("scene.png", 96, 16, palettes_wanted(&FIVE[..4]));
    passes(&studio.art(&[]));
    studio.draw("scene.png", 96, 16, palettes_wanted(&FIVE));
    let report = studio.art(&[]);
    breaks(&report, "nes.palettes");
    assert_eq!(report.findings[0].found.as_deref(), Some("5 palettes"));
    passes(&studio.art(&["scene", "--apply", "all"]));
}

/// A screen with `count` different tiles, the empty one among them.
fn busy(count: usize) -> impl Fn(usize, usize) -> u8 {
    move |x, y| {
        let cell = y / 8 * 32 + x / 8;
        let number = if cell < count { cell } else { 0 };
        let bit = y % 8 * 8 + x % 8;
        if bit < 10 && number >> bit & 1 == 1 {
            0x0f
        } else {
            SKY
        }
    }
}

#[test]
fn tile_256_fits_and_tile_257_does_not() {
    let studio = Studio::new(SCENE);
    studio.draw("scene.png", 256, 240, busy(256));
    let report = studio.art(&[]);
    passes(&report);
    assert_eq!(studio.read("build/art/scene/tiles.chr").len(), 4096);
    studio.draw("scene.png", 256, 240, busy(257));
    let report = studio.art(&[]);
    breaks(&report, "nes.tiles");
    assert!(
        report.findings[0]
            .found
            .as_deref()
            .unwrap()
            .starts_with("257 ")
    );
    // Merging two tiles of one pixel difference is all it takes.
    let report = studio.art(&["scene", "--apply", "tiles"]);
    passes(&report);
    assert!(
        report.to_text().contains("Changed 1 pixels"),
        "{}",
        report.to_text()
    );
}

#[test]
fn reserved_tiles_count() {
    let studio = Studio::new("art scene scene.png as background\n  backdrop $21\n  reserve 6\n");
    studio.draw("scene.png", 256, 240, busy(250));
    passes(&studio.art(&[]));
    assert_eq!(studio.read("build/art/scene/tiles.chr").len(), 250 * 16);
    assert!(
        studio.read("build/art/scene/screen.nam")[..960]
            .iter()
            .all(|&tile| tile >= 6)
    );
    studio.draw("scene.png", 256, 240, busy(251));
    breaks(&studio.art(&[]), "nes.tiles");
}

#[test]
fn pinned_tiles_stay_where_they_are() {
    let pinned =
        "art scene scene.png as background\n  backdrop $21\n  pin 8 0 at 40\n  pin 24 8 at 41\n";
    let studio = Studio::new(pinned);
    studio.draw("scene.png", 32, 32, busy(3));
    passes(&studio.art(&[]));
    let screen = studio.read("build/art/scene/screen.nam");
    assert_eq!((screen[1], screen[32 + 3]), (40, 41));
    // The game changes pinned tiles, so nothing else may share them.
    assert!(screen[..960].iter().filter(|&&tile| tile == 41).count() == 1);
    // A pin may sit where the other tiles would have gone.
    let first = Studio::new(&format!("{SCENE}  pin 8 0 at 0\n  pin 16 0 at 2\n"));
    first.draw("scene.png", 32, 32, busy(4));
    passes(&first.art(&[]));
    let screen = first.read("build/art/scene/screen.nam");
    assert_eq!((screen[1], screen[2]), (0, 2));
    assert!(screen[..960].iter().filter(|&&tile| tile == 0).count() == 1);
    for wrong in [
        "  pin 300 0 at 4\n",
        "  pin 0 0 at 9\n  pin 0 0 at 10\n",
        "  pin 0 0 at 9\n  pin 8 0 at 9\n",
        "  reserve 10\n  pin 0 0 at 9\n",
    ] {
        let studio = Studio::new(&format!("{SCENE}{wrong}"));
        studio.draw("scene.png", 256, 240, busy(200));
        breaks(&studio.art(&[]), "nes.pin");
    }
}

#[test]
fn pinned_palettes_keep_their_colours_and_order() {
    let studio = Studio::new(&format!("{SCENE}  palette 2 $27 $07 $17\n"));
    studio.draw("scene.png", 32, 32, spotted(&[0x07, 0x17, 0x27]));
    passes(&studio.art(&[]));
    assert_eq!(
        studio.read("build/art/scene/palette.pal")[8..12],
        [0x21, 0x27, 0x07, 0x17]
    );
    assert_eq!(
        studio.picture("scene.png"),
        studio.picture("build/art/scene/rebuilt.png")
    );
}

#[test]
fn repeated_and_mirrored_tiles_are_found() {
    let studio = Studio::new(SCENE);
    // A slope, its mirror image, and the slope again.
    studio.draw("scene.png", 24, 8, |x, y| {
        let across = if x / 8 == 1 { 7 - x % 8 } else { x % 8 };
        if across <= y { 0x1a } else { SKY }
    });
    let report = studio.art(&[]);
    passes(&report);
    let text = report.to_text();
    assert!(text.contains("3 different, 0 of 3 squares"), "{text}");
    assert!(text.contains("1 pair of tiles"), "{text}");
}

const KITE: &str = "art kite kite.png as sprite";

/// One pixel in every piece, on `rows` rows of pieces.
fn dots(pieces: usize) -> impl Fn(usize, usize) -> u8 {
    move |x, y| {
        if x / 8 < pieces && y < 8 {
            0x16 + (x / 8 % 2) as u8
        } else {
            0xff
        }
    }
}

#[test]
fn eight_sprites_on_a_line_fit_and_nine_do_not() {
    let studio = Studio::new(&format!("{KITE} 80x16\n"));
    studio.draw("kite.png", 80, 32, dots(8));
    passes(&studio.art(&[]));
    studio.draw("kite.png", 80, 32, move |x, y| match y {
        16.. => dots(9)(x, y - 16),
        _ => dots(8)(x, y),
    });
    let report = studio.art(&[]);
    breaks(&report, "nes.sprite-line");
    let finding = &report.findings[0];
    assert_eq!(finding.found.as_deref(), Some("9 sprites"));
    assert!(
        finding
            .area
            .as_deref()
            .unwrap()
            .starts_with("frame 1, lines 0 to 7"),
        "{finding:?}"
    );
}

#[test]
fn three_colours_in_a_sprite_fit_and_four_do_not() {
    let studio = Studio::new(&format!("{KITE} 8x8\n"));
    let rows =
        |codes: &'static [u8]| move |_: usize, y: usize| codes.get(y).copied().unwrap_or(0xff);
    studio.draw("kite.png", 8, 8, rows(&[0x16, 0x27, 0x30]));
    passes(&studio.art(&[]));
    assert_eq!(
        studio.picture("kite.png"),
        studio.picture("build/art/kite/rebuilt.png")
    );
    studio.draw(
        "kite.png",
        8,
        8,
        rows(&[0x16, 0x16, 0x26, 0x27, 0x30, 0x30, 0x27]),
    );
    let report = studio.art(&[]);
    breaks(&report, "nes.sprite-colors");
    assert_eq!(
        report.findings[0].area.as_deref(),
        Some("sprite at 0,0, in frame 0")
    );
    passes(&studio.art(&["kite", "--apply", "0,0"]));
}

#[test]
fn flipped_pieces_share_a_tile() {
    for (size, height) in [("16x16", 16), ("16x32 tall", 32)] {
        let studio = Studio::new(&format!("{KITE} {size}\n"));
        // A lozenge: all four quarters are mirror images.
        studio.draw("kite.png", 16, height, |x, y| {
            let (x, y) = (x.min(15 - x), y.min(height - 1 - y));
            if x + y >= 7 { 0x16 } else { 0xff }
        });
        let report = studio.art(&[]);
        passes(&report);
        let tiles = studio.read("build/art/kite/tiles.chr").len() / 16;
        assert_eq!(tiles, height / 16, "{size}");
        assert!(
            report
                .to_text()
                .contains("3 of 4 sprites repeat one, 3 of them flipped")
        );
        assert_eq!(
            studio.picture("kite.png"),
            studio.picture("build/art/kite/rebuilt.png")
        );
    }
}

#[test]
fn a_sheet_without_clear_pixels_uses_its_corner() {
    let studio = Studio::new(&format!("{KITE} 8x8\n"));
    studio.draw(
        "kite.png",
        8,
        8,
        |x, y| if x == y && x > 0 { 0x16 } else { 0x2a },
    );
    let report = studio.art(&[]);
    passes(&report);
    assert!(report.findings.iter().any(|f| f.rule == "nes.clear"));
    assert_eq!(studio.picture("build/art/kite/rebuilt.png")[0][3], 0);
}

#[test]
fn durations_and_hit_boxes_have_to_fit_the_frames() {
    for (line, good) in [
        ("frame 1 ticks 8", true),
        ("frame 2 ticks 8", false),
        ("hit 0 0 8 8", true),
        ("hit 1 0 8 8", false),
        ("hit 1 1 0 4", false),
    ] {
        let studio = Studio::new(&format!("{KITE} 8x8\n  {line}\n"));
        studio.draw(
            "kite.png",
            16,
            8,
            |x, y| if x % 8 > y { 0x16 } else { 0xff },
        );
        let report = studio.art(&[]);
        if good {
            passes(&report)
        } else {
            breaks(&report, "nes.frame")
        }
    }
}

/// A smooth painting that no exact conversion can take.
fn painting(studio: &Studio) {
    let colors = (0..256 * 240).map(|i| {
        let (x, y) = (i % 256, i / 256);
        [x as u8, y as u8, ((x * y) >> 8) as u8, 255]
    });
    studio.paint("scene.png", 256, 240, colors.collect());
}

#[test]
fn reduce_fits_a_painting_and_leaves_the_source_alone() {
    let studio = Studio::new(SCENE);
    painting(&studio);
    let before = studio.read("scene.png");
    breaks(&studio.art(&[]), "nes.color");
    let report = studio.art(&["scene", "--reduce"]);
    passes(&report);
    assert_eq!(before, studio.read("scene.png"));
    for name in ["before.png", "rebuilt.png", "difference.png"] {
        assert!(studio.exists(&format!("build/art/scene/{name}")), "{name}");
    }
    // The same picture gives the same bytes.
    let all = ["scene.inc", "tiles.chr", "screen.nam", "rebuilt.png"];
    let first = all.map(|name| studio.read(&format!("build/art/scene/{name}")));
    passes(&studio.art(&["scene", "--reduce"]));
    assert_eq!(
        first,
        all.map(|name| studio.read(&format!("build/art/scene/{name}")))
    );
    // What it made needs no further help.
    passes(&studio.art(&["scene", "--reduce", "--apply"]));
    assert_ne!(before, studio.read("scene.png"));
    passes(&studio.art(&["scene"]));
}

#[test]
fn reduce_leaves_a_picture_that_fits_as_it_is() {
    let studio = Studio::new(SCENE);
    studio.draw("scene.png", 96, 16, palettes_wanted(&FIVE[..4]));
    passes(&studio.art(&["scene", "--reduce"]));
    assert_eq!(
        studio.picture("scene.png"),
        studio.picture("build/art/scene/rebuilt.png")
    );
    let studio = Studio::new(&format!("{KITE} 8x8\n"));
    studio.draw("kite.png", 32, 8, |x, y| {
        if y < 4 { FIVE[x / 8][y % 3] } else { 0xff }
    });
    passes(&studio.art(&["kite", "--reduce"]));
    assert_eq!(
        studio.picture("kite.png"),
        studio.picture("build/art/kite/rebuilt.png")
    );
}

#[test]
fn colours_the_console_lacks_are_named() {
    let studio = Studio::new(SCENE);
    let two = |a: Color, b: Color| {
        let colors = (0..64).map(|i| {
            if i < 20 {
                a
            } else if i < 40 {
                b
            } else {
                color::color(SKY)
            }
        });
        studio.paint("scene.png", 8, 8, colors.collect());
    };
    // One colour off the table is a remark. Two that fall together are not.
    two([250, 20, 20, 255], [250, 20, 20, 255]);
    let report = studio.art(&[]);
    passes(&report);
    assert!(report.findings.iter().any(|f| f.rule == "nes.color"));
    two([250, 20, 20, 255], [225, 0, 40, 255]);
    let report = studio.art(&[]);
    breaks(&report, "nes.color");
    assert!(report.findings[0].fixes[0].text.contains("color #"));
}

#[test]
fn sizes_are_checked() {
    let studio = Studio::new(SCENE);
    for (width, height) in [(257, 240), (256, 241), (12, 8), (264, 8)] {
        studio.draw("scene.png", width, height, |_, _| SKY);
        breaks(&studio.art(&[]), "nes.size");
    }
    let studio = Studio::new(&format!("{KITE} 16x16\n"));
    studio.draw("kite.png", 24, 16, |_, _| 0xff);
    breaks(&studio.art(&[]), "nes.size");
}

#[test]
fn hostile_files_are_answered_not_followed() {
    for (line, file) in [
        ("art a ../a.png as background\n", None),
        ("art a /etc/hostname as background\n", None),
        ("art a a.png as background\n", None),
        ("art a a.png as background\n", Some(&b"not a picture"[..])),
        (
            "art a a.png as background\n",
            Some(b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR"),
        ),
        ("art a a.px as sprite 8x8\n", Some(b"12\n1")),
        ("art a a.px as sprite 8x8\n", Some("é2\n11".as_bytes())),
        ("art a a.px as sprite 8x8\n", Some(b"\xff\xfe")),
    ] {
        let studio = Studio::new(line);
        if let Some(bytes) = file {
            let name = line.split(' ').nth(2).unwrap();
            studio.project.write(name, bytes).unwrap();
        }
        breaks(&studio.art(&[]), "t4.picture");
        assert!(!studio.exists("build/art/a/a.inc"));
    }
}

#[test]
fn words_it_does_not_know_are_wrong_use() {
    let studio = Studio::new(SCENE);
    studio.draw("scene.png", 8, 8, |_, _| SKY);
    for words in [
        &["--as"][..],
        &["scene", "--as", "background"],
        &["nothing"],
        &["a", "b"],
        &["--fast"],
        &["scene", "--dither", "on"],
        &["scene", "--reduce", "--dither", "maybe"],
        &["scene", "--apply"],
    ] {
        assert_eq!(studio.art(words).exit(), Exit::Usage, "{words:?}");
    }
    studio.draw("other.png", 16, 16, |x, _| if x > 8 { 0x16 } else { 0xff });
    passes(&studio.art(&["other.png", "--as", "sprite", "16x16", "tall"]));
    passes(&studio.art(&["other.png"]));
    passes(&studio.art(&["scene", "--apply", "1,1"]));
    studio.draw("scene.png", 32, 32, spotted(&[0x07, 0x17, 0x26, 0x30]));
    let report = studio.art(&["scene", "--apply", "1,1"]);
    assert_eq!(errors(&report), ["t4.apply", "nes.block-colors"]);
    assert!(report.to_text().contains("There are: all, 16,0"));
}

/// The command in `Again` is one that works, for a picture without a line too.
#[test]
fn commands_it_suggests_can_be_typed() {
    let studio = Studio::new(SCENE);
    studio.draw("art/other kite.png", 8, 8, |_, y| {
        if y < 4 { FIVE[y][0] } else { 0xff }
    });
    let report = studio.art(&["art/other kite.png", "--as", "sprite", "8x8"]);
    breaks(&report, "nes.sprite-colors");
    let again = report.findings[0].again.as_deref().unwrap();
    let start = "cargo t4 art \"art/other kite.png\" --as sprite 8x8 --project ";
    assert!(again.starts_with(start), "{again}");
}

#[test]
fn a_grid_of_digits_is_a_picture_too() {
    let studio = Studio::new("art tip tip.px as sprite 8x8\n  palette 0 $07 $17 $27\n");
    studio.project.write("tip.px", b"# a tip\n...11...\n..1221..\n.123321.\n12333321\n12333321\n.123321.\n..1221..\n...11...\n").unwrap();
    passes(&studio.art(&[]));
    assert_eq!(studio.read("build/art/tip/tiles.chr").len(), 16);
    assert_eq!(
        studio.read("build/art/tip/palette.pal")[1..4],
        [0x07, 0x17, 0x27]
    );
}

/// The bytes below a label of an include file.
fn bytes_of(text: &str, label: &str) -> Vec<u8> {
    let rest = text.split(&format!("{label}:\n")).nth(1).unwrap();
    let rows = rest
        .lines()
        .take_while(|row| row.trim_start().starts_with(".byte"));
    rows.flat_map(|row| row.trim_start()[5..].split(','))
        .map(|byte| u8::from_str_radix(byte.trim().trim_start_matches('$'), 16).unwrap())
        .collect()
}

/// Decode what the game includes, by hand, and compare it with the picture.
#[test]
fn the_include_file_holds_the_same_bytes() {
    let studio = Studio::new(SCENE);
    studio.draw("scene.png", 32, 32, spotted(&[0x07, 0x17, 0x27]));
    passes(&studio.art(&[]));
    let text = String::from_utf8(studio.read("build/art/scene/scene.inc")).unwrap();
    let bytes_of = |label: &str| bytes_of(&text, label);
    assert_eq!(
        bytes_of("scene_palette"),
        studio.read("build/art/scene/palette.pal")
    );
    assert_eq!(
        bytes_of("scene_tiles"),
        studio.read("build/art/scene/tiles.chr")
    );
    assert_eq!(bytes_of("scene_map").len(), 16);
    assert_eq!(bytes_of("scene_colors").len(), 64);
}

/// Draw frame 0 as the console does, from the include file and nothing else.
/// Small sprites come from $1000, as in most games.
fn on_the_console(studio: &Studio, name: &str, size: (usize, usize)) -> Vec<Color> {
    let text = String::from_utf8(studio.read(&format!("build/art/{name}/{name}.inc"))).unwrap();
    let upper = name.to_uppercase();
    let constant = |what: &str| {
        let line = text
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{upper}_{what} = ")));
        line.map(|value| match value.strip_prefix('$') {
            Some(hex) => usize::from_str_radix(hex, 16).unwrap(),
            None => value.parse().unwrap(),
        })
    };
    let tall = constant("SPRITE_HEIGHT") == Some(16);
    let table = constant("TABLE").unwrap_or(0x1000);
    let mut memory = vec![0xff; 0x2000];
    let tiles = bytes_of(&text, &format!("{name}_tiles"));
    let start = table + constant("TILE_BASE").unwrap() * 16;
    memory[start..start + tiles.len()].copy_from_slice(&tiles);
    let palette = bytes_of(&text, &format!("{name}_palette"));
    let frame = bytes_of(&text, &format!("{name}_frame0"));
    let mut screen = vec![[0; 4]; size.0 * size.1];
    for sprite in frame[1..].chunks(4) {
        let &[top, tile, attributes, left] = sprite else {
            panic!()
        };
        let rows = if tall { 16 } else { 8 };
        for (row, column) in (0..rows).flat_map(|row| (0..8).map(move |column| (row, column))) {
            let y = if attributes & 0x80 != 0 {
                rows - 1 - row
            } else {
                row
            };
            let x = if attributes & 0x40 != 0 {
                7 - column
            } else {
                column
            };
            let from = match tall {
                true => usize::from(tile & 1) * 0x1000 + usize::from(tile & 0xfe) * 16 + y / 8 * 16,
                false => 0x1000 + usize::from(tile) * 16,
            };
            let plane = |at: usize| usize::from(memory[at + y % 8] >> (7 - x) & 1);
            let index = plane(from) + 2 * plane(from + 8);
            if index > 0 {
                let code = palette[usize::from(attributes & 3) * 4 + index];
                let at = (usize::from(top) + row) * size.0 + usize::from(left) + column;
                screen[at] = color::color(code);
            }
        }
    }
    screen
}

/// A shape without any symmetry.
fn flag(x: usize, y: usize) -> bool {
    x == 0 || (y < 3 && x < 6 - y)
}

/// Bit 6 mirrors left and right, bit 7 top and bottom. Our own preview could
/// make the same mistake twice, so look at the bytes.
#[test]
fn flips_use_the_bits_the_console_reads() {
    let studio = Studio::new(&format!("{KITE} 32x8\n"));
    studio.draw("kite.png", 32, 8, |x, y| {
        let (x, y) = match x / 8 {
            0 => (x, y),
            1 => (15 - x, y),
            2 => (x - 16, 7 - y),
            _ => (31 - x, 7 - y),
        };
        if flag(x, y) { 0x16 } else { 0xff }
    });
    passes(&studio.art(&[]));
    assert_eq!(studio.read("build/art/kite/tiles.chr").len(), 16);
    let text = String::from_utf8(studio.read("build/art/kite/kite.inc")).unwrap();
    let frame = bytes_of(&text, "kite_frame0");
    let mut flips: Vec<(u8, u8)> = frame[1..].chunks(4).map(|s| (s[3], s[2] & 0xc0)).collect();
    flips.sort_unstable();
    let first = flips[0].1;
    let wanted = [(0, 0), (8, 0x40), (16, 0x80), (24, 0xc0)];
    assert_eq!(flips, wanted.map(|(x, bits)| (x, bits ^ first)));
    assert_eq!(
        on_the_console(&studio, "kite", (32, 8)),
        studio.picture("kite.png")
    );
}

#[test]
fn tall_sprites_name_the_table_they_are_in() {
    for (lines, table) in [
        ("", "$1000"),
        ("  reserve 3\n", "$1000"),
        ("  reserve 4\n  table $0000\n", "$0000"),
        ("  reserve 7\n  table $0000\n", "$0000"),
    ] {
        let studio = Studio::new(&format!("{KITE} 16x16 tall\n{lines}"));
        studio.draw("kite.png", 16, 16, |x, y| match x {
            0..8 if flag(x, y / 2) => 0x16,
            8.. if flag(x - 8, 7 - y / 2) => 0x16,
            8.. if y == 9 => 0x27,
            _ => 0xff,
        });
        passes(&studio.art(&[]));
        let text = String::from_utf8(studio.read("build/art/kite/kite.inc")).unwrap();
        assert!(text.contains(&format!("KITE_TABLE = {table}\n")), "{text}");
        assert_eq!(
            on_the_console(&studio, "kite", (16, 16)),
            studio.picture("kite.png"),
            "{lines:?}"
        );
    }
    // Small sprites have no such choice.
    let studio = Studio::new(&format!("{KITE} 8x8\n  table $1000\n"));
    studio.draw(
        "kite.png",
        8,
        8,
        |x, y| if flag(x, y) { 0x16 } else { 0xff },
    );
    breaks(&studio.art(&[]), "t4.line");
}

/// 69 sets of three colours on a whole screen: more than can be tried out.
#[test]
fn any_number_of_palettes_gets_an_answer() {
    let studio = Studio::new(SCENE);
    let colors: Vec<u8> = (1..=0x0c).chain(0x11..=0x1c).collect();
    let sets: Vec<[u8; 3]> = (0..200)
        .map(|i| [colors[i % 24], colors[(i % 24 + 1 + i / 24) % 24], 0x30])
        .collect();
    for count in [63, 64, 65, 69, 120, 200] {
        let sets = sets.clone();
        studio.draw("scene.png", 256, 240, move |x, y| {
            let set = sets[(y / 16 * 16 + x / 16) % count];
            if y % 16 < 12 { set[y % 16 / 4] } else { SKY }
        });
        let report = studio.art(&[]);
        breaks(&report, "nes.palettes");
        let found = report.findings[0].found.as_deref();
        assert_eq!(found, Some(format!("{count} palettes").as_str()));
    }
}

#[test]
fn the_black_that_harms_a_television_is_refused() {
    for lines in [
        "  backdrop $0d\n",
        "  backdrop $21\n  palette 1 $0D $38 $30\n",
    ] {
        let studio = Studio::new(&format!("art scene scene.png as background\n{lines}"));
        studio.draw("scene.png", 32, 32, |_, _| SKY);
        let report = studio.art(&[]);
        breaks(&report, "t4.line");
        assert!(report.to_text().contains("$0F"), "{}", report.to_text());
        assert!(!studio.exists("build/art/scene/scene.inc"));
    }
    // Dark greys become a colour that every television shows alike.
    let studio = Studio::new("art scene scene.png as background\n");
    let dark = (0..32 * 32).map(|i| {
        [
            (i / 32 * 2) as u8,
            (i / 32 * 2) as u8,
            (i / 32 * 2) as u8,
            255,
        ]
    });
    studio.paint("scene.png", 32, 32, dark.collect());
    studio.art(&["scene", "--reduce"]);
    let palette = studio.read("build/art/scene/palette.pal");
    assert!(
        palette
            .iter()
            .all(|code| ![0x0d, 0x1d, 0x2d, 0x3d].contains(code)),
        "{palette:02x?}"
    );
}

#[test]
fn apply_takes_only_words_it_knows_and_checks_them_first() {
    let studio = Studio::new(&format!("{SCENE}  reduce\n"));
    painting(&studio);
    let before = studio.read("scene.png");
    for words in [
        &["scene", "--apply", "banana"][..],
        &["scene", "--apply", "16"],
        &["scene", "--apply", "16,x"],
        &["scene", "--apply", "tiles"],
        &["scene", "--apply", "16,0"],
        &["scene", "--reduce", "--apply", "banana"],
        &["scene", "--apply"],
    ] {
        let report = studio.art(words);
        assert_eq!(
            report.exit(),
            Exit::Usage,
            "{words:?}: {}",
            report.to_text()
        );
        assert!(!studio.exists("build"), "{words:?}");
    }
    // Without reduce in the project file a strange word is no better.
    let plain = Studio::new(SCENE);
    plain.draw("scene.png", 32, 32, |_, _| SKY);
    let report = plain.art(&["scene", "--apply", "banana"]);
    assert_eq!(report.exit(), Exit::Usage, "{}", report.to_text());
    // The word in the project file changes what is built, never the source.
    passes(&studio.art(&[]));
    assert_eq!(studio.read("scene.png"), before);
    passes(&studio.art(&["scene", "--apply", "all"]));
    assert_ne!(studio.read("scene.png"), before);
}

const TWO: &str = "art kite kite.png as sprite 8x8\n";

fn two_sprites(bird: &str) -> Studio {
    let studio = Studio::new(&format!("{TWO}art bird bird.png as sprite 8x8{bird}"));
    studio.draw("kite.png", 16, 8, |x, y| {
        if flag(x % 8, y + x / 8) { 0x16 } else { 0xff }
    });
    studio.draw(
        "bird.png",
        8,
        8,
        |x, y| if flag(y, x) { 0x2a } else { 0xff },
    );
    studio
}

#[test]
fn a_second_sprite_gets_a_place_of_its_own() {
    let studio = two_sprites("\n");
    let report = studio.art(&[]);
    breaks(&report, "nes.sprites-together");
    let finding = &report.findings[0];
    assert_eq!(
        finding.found.as_deref(),
        Some("both use tile 0 and palette 0")
    );
    assert_eq!(finding.line, Some(3));
    assert!(!studio.exists("build/art/bird/bird.inc"));
    assert!(studio.exists("build/art/kite/kite.inc"));
    // Alone it is told the same, whatever is named first.
    breaks(&studio.art(&["bird"]), "nes.sprites-together");
    passes(&studio.art(&["kite"]));

    // The lines it prints, put where it says, are all that is needed.
    let text = &finding.fixes[0].text;
    let lines: Vec<&str> = text
        .lines()
        .filter_map(|l| l.strip_prefix("          "))
        .collect();
    let lines: Vec<&str> = lines.into_iter().filter(|l| l.starts_with("  ")).collect();
    assert_eq!(lines[0], "  reserve 2");
    assert!(lines[1].starts_with("  palette 1 $"), "{text}");
    let studio = two_sprites(&format!("\n{}\n", lines.join("\n")));
    let report = studio.art(&[]);
    passes(&report);
    let text = String::from_utf8(studio.read("build/art/bird/bird.inc")).unwrap();
    let frame = bytes_of(&text, "bird_frame0");
    assert_eq!((frame[2], frame[3] & 3), (2, 1));
    for name in ["kite", "bird"] {
        assert_eq!(
            studio.picture(&format!("{name}.png")),
            studio.picture(&format!("build/art/{name}/rebuilt.png"))
        );
    }
}

#[test]
fn sprites_share_a_palette_but_never_a_tile_or_a_height() {
    let same = |lines: &str| {
        let studio = two_sprites(lines);
        studio.draw(
            "bird.png",
            8,
            16,
            |x, y| if flag(y, x) { 0x16 } else { 0xff },
        );
        studio
    };
    // The same colours in the same palette are no clash.
    passes(&same("\n  reserve 2\n").art(&[]));
    breaks(&same("\n  reserve 1\n").art(&[]), "nes.sprites-together");
    // Never on the screen together, so they may use the same place.
    passes(&same("\n  apart kite\n").art(&[]));
    breaks(&same("\n  apart kit\n").art(&[]), "t4.line");
    let tall = Studio::new(&format!(
        "{TWO}art bird bird.png as sprite 8x16 tall\n  reserve 2\n"
    ));
    tall.draw(
        "kite.png",
        8,
        8,
        |x, y| if flag(x, y) { 0x16 } else { 0xff },
    );
    tall.draw(
        "bird.png",
        8,
        16,
        |x, y| if flag(x, y) { 0x16 } else { 0xff },
    );
    let report = tall.art(&[]);
    breaks(&report, "nes.sprites-together");
    assert!(report.findings[0].title.contains("8 by 16"));
}

#[test]
fn the_lines_for_the_program_are_printed_until_it_has_them() {
    let studio = two_sprites("\n  reserve 2\n  palette 1 $2a $0f $0f\n");
    let program = ".segment \"CODE\"\n.include \"build/art/kite/kite.inc\"\n";
    studio.project.write("main.s", program.as_bytes()).unwrap();
    let text = studio.art(&[]).to_text();
    for line in [
        "main.s does not use it yet. Add these lines.",
        ".include \"build/art/bird/bird.inc\"",
        "from bird_tiles to $1000 + BIRD_TILE_BASE * 16",
        "4 bytes from bird_palette + 4 to $3F14",
    ] {
        assert_eq!(text.matches(line).count(), 1, "{line}\n{text}");
    }
    let program = format!("{program}.include \"build/art/bird/bird.inc\"\n");
    studio.project.write("main.s", program.as_bytes()).unwrap();
    assert!(!studio.art(&[]).to_text().contains("does not use it yet"));
}

#[test]
fn another_picture_of_the_same_name_keeps_its_hands_off() {
    let studio = Studio::new("art hill art/hill.png as background\n");
    studio.draw("art/hill.png", 32, 32, |_, _| SKY);
    studio.draw("art/old/hill.png", 32, 32, |_, _| 0x16);
    passes(&studio.art(&[]));
    let before = studio.read("build/art/hill/hill.inc");
    let report = studio.art(&["art/old/hill.png"]);
    assert_eq!(report.exit(), Exit::Usage, "{}", report.to_text());
    let text = report.to_json().to_string();
    assert!(
        text.contains("art hill-2 art/old/hill.png as background"),
        "{text}"
    );
    assert_eq!(studio.read("build/art/hill/hill.inc"), before);
    // By its own file name it is still the picture of the project.
    passes(&studio.art(&["art/hill.png"]));
}

#[test]
fn large_sheets_work_and_huge_pictures_are_refused_by_their_size() {
    let studio = Studio::new(&format!("{KITE} 48x48\n"));
    let sheet = |x: usize, y: usize| match (x % 48 / 8, y % 48 / 8) {
        (1..5, 1..5) if (x + y).is_multiple_of(3) => 0x16,
        _ => 0xff,
    };
    studio.draw("kite.png", 768, 768, sheet);
    passes(&studio.art(&[]));
    // Only the start of the file is there, so nothing was unpacked.
    let mut header = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    header.extend([0, 0, 0x40, 0, 0, 0, 0x40, 0, 8, 6, 0, 0, 0]);
    studio.project.write("kite.png", &header).unwrap();
    let report = studio.art(&[]);
    assert_eq!(report.exit(), Exit::Broke);
    assert!(
        report.to_text().contains("16384 by 16384"),
        "{}",
        report.to_text()
    );
}

/// Every tile differs, which once took more than a minute.
#[test]
fn a_sheet_with_far_too_many_tiles_is_answered_soon() {
    let studio = Studio::new(&format!("{KITE} 64x64\n"));
    let noise = |x: usize, y: usize| {
        let cell = (y / 8 * 128 + x / 8 + 1) as u64;
        let bits = cell.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        if bits >> (y % 8 * 8 + x % 8) & 1 == 1 {
            0x16
        } else {
            0xff
        }
    };
    studio.draw("kite.png", 1024, 1024, noise);
    let start = std::time::Instant::now();
    let report = studio.art(&[]);
    assert_eq!(report.exit(), Exit::Broke);
    assert!(
        errors(&report).contains(&"nes.tiles"),
        "{}",
        report.to_text()
    );
    assert!(start.elapsed().as_secs() < 30, "{:?}", start.elapsed());
}

#[test]
fn blocks_and_palettes_are_reported_together() {
    let studio = Studio::new(SCENE);
    studio.draw("scene.png", 112, 16, |x, y| match (x / 16, y) {
        (6, 0..5) => 0x12 + y as u8,
        _ => palettes_wanted(&FIVE)(x, y),
    });
    let report = studio.art(&[]);
    assert_eq!(report.exit(), Exit::Broke);
    let all = errors(&report);
    assert!(
        all.contains(&"nes.block-colors") && all.contains(&"nes.palettes"),
        "{}",
        report.to_text()
    );
}

/// A fifth palette is the fault of what was painted last.
#[test]
fn new_art_is_blamed_and_old_art_is_not() {
    let studio = Studio::new(SCENE);
    // The newcomer stands at the left, before all the others.
    let moved = |with: bool| {
        move |x: usize, y: usize| match x / 16 {
            0 if with => palettes_wanted(&FIVE[4..])(x, y),
            0 => SKY,
            _ => palettes_wanted(&FIVE[..4])(x - 16, y),
        }
    };
    studio.draw("scene.png", 96, 16, moved(false));
    passes(&studio.art(&[]));
    studio.draw("scene.png", 96, 16, moved(true));
    let report = studio.art(&[]);
    breaks(&report, "nes.palettes");
    let area = report.findings[0].area.as_deref().unwrap();
    assert!(area.contains("0,0"), "{}", report.to_text());
}

/// Green walls once became grey, and a violet evening too.
#[test]
fn reduce_keeps_green_green_and_red_red() {
    let studio = Studio::new("art scene scene.png as background\n");
    let wall = |x: usize, y: usize| (80..176).contains(&x) && (120..200).contains(&y);
    let roof = |x: usize, y: usize| (80..176).contains(&x) && (80..120).contains(&y);
    let colors = (0..256 * 240).map(|i| {
        let (x, y) = (i % 256, i / 256);
        let [r, g, b] = match () {
            () if wall(x, y) && y % 8 == 0 => [0x3c, 0x78, 0x3c],
            () if wall(x, y) => [0x46, 0x8c, 0x46],
            () if roof(x, y) => [0x96, 0x3c, 0x32],
            () => [(40 + y / 4) as u8, (16 + y / 16) as u8, (64 + y / 4) as u8],
        };
        [r, g, b, 255]
    });
    studio.paint("scene.png", 256, 240, colors.collect());
    passes(&studio.art(&["scene", "--reduce"]));
    let shown = studio.picture("build/art/scene/rebuilt.png");
    let mean = |place: &dyn Fn(usize, usize) -> bool| -> [usize; 3] {
        let inside: Vec<&Color> = (0..256 * 240)
            .filter(|i| place(i % 256, i / 256))
            .map(|i| &shown[i])
            .collect();
        std::array::from_fn(|c| {
            inside.iter().map(|p| usize::from(p[c])).sum::<usize>() / inside.len()
        })
    };
    let [r, g, b] = mean(&wall);
    assert!(g > r + 40 && g > b + 40, "the wall is {r} {g} {b}");
    let [r, g, b] = mean(&roof);
    assert!(r > g + 40 && r > b + 40, "the roof is {r} {g} {b}");
    let [r, g, b] = mean(&|x, y| !wall(x, y) && !roof(x, y));
    assert!(r > g + 20 && b > g + 20, "the sky is {r} {g} {b}");
}

/// Tall sprites count in pairs of tiles, so the place offered has to be even.
#[test]
fn a_second_tall_sprite_gets_an_even_place() {
    let studio = |lines: &str| {
        let game = format!("{KITE} 16x16 tall\nart bird bird.png as sprite 8x16 tall\n{lines}");
        let studio = Studio::new(&game);
        studio.draw("kite.png", 16, 16, |x, y| {
            match flag(x % 8, y / (1 + x / 8)) {
                true => 0x16,
                false => 0xff,
            }
        });
        studio.draw(
            "bird.png",
            8,
            16,
            |x, y| {
                if flag(y / 2, x) { 0x16 } else { 0xff }
            },
        );
        studio
    };
    let report = studio("").art(&[]);
    breaks(&report, "nes.sprites-together");
    let text = &report.findings[0].fixes[0].text;
    let offer = text.lines().nth(1).unwrap().trim();
    assert_eq!(offer, "reserve 4", "{text}");
    let studio = studio(&format!("  {offer}\n"));
    passes(&studio.art(&[]));
    for (name, size) in [("kite", (16, 16)), ("bird", (8, 16))] {
        assert_eq!(
            on_the_console(&studio, name, size),
            studio.picture(&format!("{name}.png"))
        );
    }
}

/// Either of the two may say that they are never loaded together.
#[test]
fn apart_counts_from_both_sides() {
    for (kite, bird) in [("  apart bird\n", ""), ("", "  apart kite\n")] {
        let studio = Studio::new(&format!(
            "{TWO}{kite}art bird bird.png as sprite 8x8\n{bird}"
        ));
        studio.draw(
            "kite.png",
            8,
            8,
            |x, y| if flag(x, y) { 0x16 } else { 0xff },
        );
        studio.draw(
            "bird.png",
            8,
            8,
            |x, y| if flag(y, x) { 0x2a } else { 0xff },
        );
        passes(&studio.art(&[]));
    }
}

#[cfg(unix)]
#[test]
fn apply_changes_the_picture_behind_a_link() {
    let studio = Studio::new(SCENE);
    let crowd = spotted(&[0x07, 0x07, 0x17, 0x17, 0x26, 0x27, 0x27]);
    studio.draw("art/real.png", 32, 32, crowd);
    let link = studio.home.path().join("scene.png");
    std::os::unix::fs::symlink("art/real.png", &link).unwrap();
    let before = studio.read("art/real.png");
    passes(&studio.art(&["scene", "--apply", "all"]));
    assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_ne!(studio.read("art/real.png"), before);
}

/// A torch on a brick wall once painted the wall bright red, with grey rings.
#[test]
fn reduce_keeps_a_dark_wall_dark() {
    let studio = Studio::new("art scene scene.png as background\n");
    let far = |x: usize, y: usize| x.abs_diff(80).pow(2) + y.abs_diff(90).pow(2);
    let colors = (0..256 * 240).map(|i| {
        let (x, y) = (i % 256, i / 256);
        let light = 1000_usize.saturating_sub(far(x, y).isqrt() * 5);
        let brick = y % 16 != 0 && (x + y / 16 * 16) % 32 != 0;
        let wall = if brick { [190, 110, 96] } else { [50, 34, 40] };
        let [r, g, b] = wall.map(|part| (part * light / 1000) as u8);
        [r, g, b, 255]
    });
    studio.paint("scene.png", 256, 240, colors.collect());
    passes(&studio.art(&["scene", "--reduce"]));
    let shown = studio.picture("build/art/scene/rebuilt.png");
    // Away from the torch, and not yet in the dark.
    let ring = (0..256 * 240).filter(|i| (80 * 80..100 * 100).contains(&far(i % 256, i / 256)));
    let paint = |i: &usize| shown[*i][0] > 120 && shown[*i][1] < 60;
    let (all, red) = (ring.clone().count(), ring.filter(paint).count());
    // The joints between the bricks may be.
    assert!(red * 3 < all, "{red} of {all} pixels are bright red");
}
