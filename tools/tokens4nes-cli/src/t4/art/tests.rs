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
    // The rarest colour goes to the one that looks most like it.
    assert!(
        finding.fixes[0]
            .text
            .starts_with("Change 8 pixels of $26 #ec6a64, the first at 16,4, to $27 #d48820."),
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
    assert!(report.to_text().contains("Changed 8 pixels"));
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

/// Decode what the game includes, by hand, and compare it with the picture.
#[test]
fn the_include_file_holds_the_same_bytes() {
    let studio = Studio::new(SCENE);
    studio.draw("scene.png", 32, 32, spotted(&[0x07, 0x17, 0x27]));
    passes(&studio.art(&[]));
    let text = String::from_utf8(studio.read("build/art/scene/scene.inc")).unwrap();
    let bytes_of = |label: &str| -> Vec<u8> {
        let rest = text.split(&format!("{label}:\n")).nth(1).unwrap();
        let rows = rest
            .lines()
            .take_while(|row| row.trim_start().starts_with(".byte"));
        rows.flat_map(|row| row.trim_start()[5..].split(','))
            .map(|byte| u8::from_str_radix(byte.trim().trim_start_matches('$'), 16).unwrap())
            .collect()
    };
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
