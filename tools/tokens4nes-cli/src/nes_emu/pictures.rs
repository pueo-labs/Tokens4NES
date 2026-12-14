use super::{NesState, RunConfig, write_png_rgb24};
use crate::{imagine, nes2::sha256_hex};
use serde_json::json;
use std::{fs, path::Path};

pub(super) fn step(n: &mut NesState, mask: u8, frames: u32) -> Result<(), String> {
    n.pad_state = mask;
    let end = n.frame_count + frames;
    while n.frame_count < end && !n.done {
        n.step_cpu();
    }
    if let Some(e) = &n.fail_msg {
        return Err(e.clone());
    }
    if n.done {
        return Err("Imagine cartridge stopped".into());
    }
    Ok(())
}
pub(super) fn tap(n: &mut NesState, button: u8) -> Result<(), String> {
    step(n, button, 2)?;
    step(n, 0, 3)
}
pub(super) fn type_text(n: &mut NesState, text: &str) -> Result<(), String> {
    let keys = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 !?.";
    let (mut x, mut y) = (0usize, 0usize);
    for c in text.bytes() {
        let k = keys
            .iter()
            .position(|&v| v == c)
            .ok_or("unavailable keyboard character")?;
        let (nx, ny) = (k % 8, k / 8);
        while x != nx {
            let right = (nx + 8 - x) % 8 <= 4;
            tap(n, if right { 1 } else { 2 })?;
            x = (x + if right { 1 } else { 7 }) % 8;
        }
        while y != ny {
            let down = (ny + 5 - y) % 5 <= 2;
            tap(n, if down { 4 } else { 8 })?;
            y = (y + if down { 1 } else { 4 }) % 5;
        }
        tap(n, 128)?;
    }
    if &n.nametable[0x103..0x103 + text.len()] != text.as_bytes() {
        return Err(format!("editor did not show {text}"));
    }
    Ok(())
}
pub(super) fn check_picture(n: &NesState, img: &imagine::learn::Picture) -> Result<(), String> {
    let pixels = &img.pixels;
    if usize::from(n.ram[0x3f]) != img.first
        || img.second.is_some_and(|h| usize::from(n.ram[0x2c]) != h)
    {
        return Err("cartridge chose another ink".into());
    }
    // Physical PPU palette bytes are independent of the CPU's selected ink.
    const INKS: [[u8; 16]; 4] = [
        [15, 6, 22, 54, 15, 7, 22, 38, 15, 6, 38, 55, 15, 22, 39, 48],
        [15, 7, 23, 39, 15, 8, 24, 40, 15, 7, 39, 56, 15, 23, 40, 48],
        [15, 9, 25, 41, 15, 10, 26, 42, 15, 9, 41, 57, 15, 25, 42, 48],
        [15, 1, 17, 33, 15, 2, 18, 34, 15, 12, 44, 49, 15, 17, 33, 48],
    ];
    let inks = if img.layered {
        [
            [15, 6, 22, 54, 15, 6, 38, 54, 15, 6, 38, 55, 15, 6, 38, 48],
            [15, 7, 39, 55, 15, 7, 39, 56, 15, 7, 39, 55, 15, 7, 39, 48],
            [15, 9, 41, 57, 15, 9, 41, 58, 15, 9, 42, 57, 15, 9, 42, 48],
            [15, 2, 33, 49, 15, 2, 33, 50, 15, 2, 44, 49, 15, 2, 33, 48],
        ]
    } else {
        INKS
    };
    for index in 0..16 {
        let color = match (index >= 8, img.second) {
            (true, Some(second)) => inks[second][index - 8],
            _ => inks[img.first][index],
        };
        if n.palette[index] != color {
            return Err(format!("wrong PPU ink at {index}"));
        }
    }
    for y in 0..16 {
        for x in 0..16 {
            let i = y * 64 + x * 2;
            let want = pixels[i] | pixels[i + 1] << 2 | pixels[i + 32] << 4 | pixels[i + 33] << 6;
            let got = n.nametable[0x108 + y * 32 + x];
            if got != want {
                return Err(format!("visible picture tile {x},{y}: {got} != {want}"));
            }
        }
    }
    for y in 0..8 {
        for x in 0..8 {
            let amount: u16 = (0..4)
                .flat_map(|dy| {
                    (0..4).map(move |dx| u16::from(pixels[(4 * y + dy) * 32 + 4 * x + dx]))
                })
                .sum();
            let pal = u8::from(amount >= 8) + u8::from(amount >= 17) + u8::from(amount >= 31);
            let attr = n.nametable[0x3d2 + (y / 2) * 8 + x / 2];
            if (attr >> (2 * (x % 2) + 4 * (y % 2))) & 3 != img.palette(x * 4, y * 4, pal) {
                return Err("displayed quadrant color differs from reference".into());
            }
        }
    }
    // Check both actual bitplanes for every atlas tile. This detects a wrong
    // upload even when all output tile indices agree.
    for t in 0..256 {
        for plane in 0..2 {
            for y in 0..8 {
                let shift = plane + if y >= 4 { 4 } else { 0 };
                let want = if (t >> shift) & 1 != 0 { 0xf0 } else { 0 }
                    | if (t >> (shift + 2)) & 1 != 0 { 15 } else { 0 };
                if usize::from(n.chr_mem[4096 + t * 16 + plane * 8 + y]) != want {
                    return Err("2bpp expansion atlas differs".into());
                }
            }
        }
    }
    Ok(())
}
pub(super) fn wait(n: &mut NesState) -> Result<(), String> {
    let start = n.frame_count;
    while n.ram[0x10] != 2 || n.ppuctrl & 0x10 == 0 {
        step(n, 0, 1)?;
        if n.frame_count - start > 350 {
            return Err("picture did not appear".into());
        }
    }
    step(n, 0, 1)
}
pub fn verify(root: &Path, model: &Path, dest: Option<&Path>) -> Result<(), String> {
    let bytes = imagine::load(model)?;
    let rom = imagine::bounded_file(&root.join("build/imagine_sxrom.nes"), 16 + 512 * 1024)?;
    crate::nes2::verify_sxrom_bytes("imagine", &rom)?;
    if rom.get(16..16 + bytes.len()) != Some(bytes.as_slice()) {
        return Err("ROM and selected Imagine model differ".into());
    }
    if let Some(d) = dest {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let staged = dest
        .map(crate::run_directory::RunDirectory::create)
        .transpose()?;
    let mut cases = Vec::new();
    if imagine::layered(&bytes) {
        check_passes(&rom, &bytes)?;
    }
    let examples = examples(&rom, &bytes, staged.as_ref().map(|s| s.0.as_path()))?;
    let routes = book_routes(&rom, &bytes, staged.as_ref().map(|s| s.0.as_path()))?;
    let magic = magic_route(&rom, &bytes, staged.as_ref().map(|s| s.0.as_path()))?;
    let mut remix_distance = 0;
    let mut pair_pixels = None;
    let extra = if imagine::layered(&bytes) {
        include_str!("../../../../test/imagine/layers.txt")
    } else {
        ""
    };
    for prompt in include_str!("../../../../test/imagine/panel.txt").lines().chain(extra.lines()) {
        let mut n = NesState::from_bytes(&rom, RunConfig::default())?;
        step(&mut n, 0, 40)?;
        type_text(&mut n, prompt)?;
        if prompt.len() == 24 {
            // The next key press must preserve the full visible draft.
            tap(&mut n, 128)?;
            if &n.nametable[0x103..0x11b] != prompt.as_bytes() {
                return Err("full draft changed on a 25th key press".into());
            }
        }
        let start = n.frame_count;
        tap(&mut n, 16)?;
        wait(&mut n)?;
        let mut painting = imagine::learn::picture(&bytes, prompt, 0);
        check_scene(&bytes, prompt, 0, &painting)?;
        let pixels = painting.pixels;
        if prompt == "SUN AND MOON" {
            pair_pixels = Some(pixels);
        }
        if prompt == "SUN BESIDE MOON" && pair_pixels != Some(pixels) {
            return Err("equivalent spatial captions changed generated pixels".into());
        }
        let hue = painting.first;
        check_picture(&n, &painting)?;
        let image = n.render_rgb24();
        if let Some(d) = staged.as_ref().map(|run| &run.0) {
            write_png_rgb24(
                &d.join(format!(
                    "{}.png",
                    prompt.replace(' ', "-").to_ascii_lowercase()
                )),
                &image,
            )?;
        }
        cases.push(json!({"prompt":prompt,"seed":0,"frames":n.frame_count-start,"hue":hue,"pixels_sha256":sha256_hex(&pixels),"rgb_sha256":sha256_hex(&image)}));
        if prompt == "CAT" {
            painting.pixels[21] ^= 1;
            if !check_picture(&n, &painting).is_err_and(|e| e.starts_with("visible picture tile")) {
                return Err("bad picture accepted".into());
            }
            tap(&mut n, 16)?;
            wait(&mut n)?;
            if n.render_rgb24() != image {
                return Err("repeat seed picture changed".into());
            }
            tap(&mut n, 128)?;
            wait(&mut n)?;
            let remix = imagine::learn::picture(&bytes, prompt, 1);
            let next = remix.pixels;
            check_picture(&n, &remix)?;
            remix_distance = next.iter().zip(pixels).filter(|(a, b)| **a != *b).count();
            if remix_distance == 0 {
                return Err("style seed failed to vary pixels".into());
            }
            tap(&mut n, 64)?;
            tap(&mut n, 16)?;
            tap(&mut n, 64)?;
            if n.ram[0x10] != 0 || &n.nametable[0x103..0x106] != b"CAT" {
                return Err("cancel lost caption".into());
            }
            if let Some(d) = staged.as_ref().map(|run| &run.0) {
                write_png_rgb24(&d.join("keyboard.png"), &n.render_rgb24())?;
            }
        }
    }
    if let (Some(staged), Some(dest)) = (&staged, dest) {
        let files = fs::read_dir(&staged.0)
            .map_err(|e| e.to_string())?
            .map(|entry| entry.map(|e| (e.path(), dest.join(e.file_name()))))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let pairs = files
            .iter()
            .map(|(a, b)| (a.as_path(), b.as_path()))
            .collect::<Vec<_>>();
        crate::run_directory::publish(&pairs, true, Some(model))?;
    }
    println!(
        "{}",
        json!({"schema":3,"magic":magic,"story_routes":routes,"examples":examples,"rom_sha256":sha256_hex(&rom),"model_sha256":sha256_hex(&bytes),"width":32,"height":32,"cat_remix_changed_pixels":remix_distance,"cases":cases})
    );
    Ok(())
}

pub(crate) fn transfer_frame(
    rom: &[u8], prompt: &str, expected: &imagine::learn::Picture,
) -> Result<Vec<u8>, String> {
    let mut n = NesState::from_bytes(rom, RunConfig::default())?;
    step(&mut n, 0, 40)?;
    type_text(&mut n, prompt)?;
    tap(&mut n, 16)?;
    wait(&mut n)?;
    check_picture(&n, expected)?;
    super::png_rgb24::<1>(&n.render_rgb24())
}
// Independent scene targets. Compose each from the bare noun response,
// without calling the caption parser or the production shrink routine.
fn check_scene(
    weights: &[u8],
    prompt: &str,
    seed: u8,
    p: &imagine::learn::Picture,
) -> Result<(), String> {
    let mut target = [0u8; 1024];
    let mut add = |noun: &str, left: usize, top: usize| -> Result<(), String> {
        let raw = imagine::learn::render(weights, noun, seed).0;
        let mut mass = [0u8; 256];
        for (i, pixel) in raw.into_iter().enumerate() {
            mass[(i / 64) * 16 + (i % 32) / 2] += pixel;
        }
        if !mass.iter().any(|&n| n >= 2) {
            return Err(format!("{noun} disappeared during reduction"));
        }
        for (i, v) in mass.into_iter().enumerate() {
            target[(top + i / 16) * 32 + left + i % 16] = if p.layered { v.div_ceil(4) } else { (v + 2) >> 2 };
        }
        Ok(())
    };
    let inks = match prompt {
        "TWO BLUE CATS" | "2 BLUE CATS" => {
            add("CAT", 0, 8)?;
            add("CAT", 16, 8)?;
            (3, None)
        }
        "THREE RED BIRDS" | "3 RED BIRDS" | "THREE RED HOUSES" | "3 RED HOUSES" => {
            let noun = if prompt.ends_with("HOUSES") { "HOUSE" } else { "BIRD" };
            add(noun, 8, 0)?;
            add(noun, 0, 16)?;
            add(noun, 16, 16)?;
            (0, None)
        }
        "FOUR GREEN TREES" | "4 GREEN TREES" | "FOUR GREEN FROGS" | "4 GREEN FROGS" => {
            let noun = if prompt.ends_with("FROGS") { "FROG" } else { "TREE" };
            for y in [0, 16] {
                for x in [0, 16] {
                    add(noun, x, y)?;
                }
            }
            (2, None)
        }
        "GOLD MOON OVER BLUE CAT"
        | "GOLD MOON ABOVE BLUE CAT"
        | "BLUE CAT BELOW GOLD MOON"
        | "BLUE CAT UNDER GOLD MOON" => {
            add("MOON", 8, 0)?;
            add("CAT", 8, 16)?;
            if prompt.starts_with("GOLD") {
                (1, Some(3))
            } else {
                (3, Some(1))
            }
        }
        "RED CAT NEXT TO BLUE CAT" | "BLUE CAT BESIDE RED CAT" => {
            add("CAT", 0, 8)?;
            add("CAT", 16, 8)?;
            if prompt.starts_with("RED") {
                (0, Some(3))
            } else {
                (3, Some(0))
            }
        }
        "LEFT CAT" | "RIGHT CAT" => {
            add("CAT", if prompt.starts_with("LEFT") { 0 } else { 16 }, 8)?;
            (imagine::learn::render(weights, "CAT", seed).1, None)
        }
        "RED CAT" | "BLUE CAT" => {
            target = imagine::learn::render(weights, "CAT", seed).0;
            (if prompt.starts_with("RED") { 0 } else { 3 }, None)
        }
        _ => return Ok(()),
    };
    if p.pixels != target || (p.first, p.second) != inks {
        return Err(format!("wrong shape, placement or ink for {prompt}"));
    }
    if let Some(second) = inks.1 {
        for y in (0..32).step_by(4) {
            for x in (0..32).step_by(4) {
                let expected = if prompt.contains("MOON") {
                    if y < 16 { 1 } else { 3 }
                } else if x < 16 {
                    inks.0
                } else {
                    second
                };
                let actual = if p.palette(x, y, 0) < 2 {
                    p.first
                } else {
                    second
                };
                if actual != expected {
                    return Err(format!("wrong color binding at {x},{y} for {prompt}"));
                }
            }
        }
    }
    Ok(())
}

fn examples(
    rom: &[u8],
    weights: &[u8],
    dest: Option<&Path>,
) -> Result<Vec<serde_json::Value>, String> {
    let mut results = Vec::new();
    for (seed, prompt) in SAMPLES.into_iter().enumerate() {
        let mut n = NesState::from_bytes(rom, RunConfig::default())?;
        step(&mut n, 0, 40)?;
        for _ in 0..seed {
            tap(&mut n, 32)?;
        }
        tap(&mut n, 64)?;
        if &n.nametable[0x103..0x103 + prompt.len()] != prompt.as_bytes() {
            return Err(format!("missing example {prompt}"));
        }
        tap(&mut n, 16)?;
        wait(&mut n)?;
        let img = imagine::learn::picture(weights, prompt, seed as u8);
        check_scene(weights, prompt, seed as u8, &img)?;
        check_picture(&n, &img)?;
        let frame = n.render_rgb24();
        if let Some(d) = dest {
            write_png_rgb24(&d.join(format!("sample-{}.png", seed + 1)), &frame)?;
        }
        results.push(json!({"prompt":prompt,"seed":seed,"rgb_sha256":sha256_hex(&frame)}));
        tap(&mut n, 64)?;
        step(&mut n, 0, 10)?;
        tap(&mut n, 64)?;
        if n.ram[0x13] as usize != prompt.len() - 1 || n.nametable[0x102 + prompt.len()] != b' ' {
            return Err("example did not allow editing".into());
        }
    }
    Ok(results)
}

const SAMPLES: [&str; 4] = [
    "TWO BLUE CATS",
    "GOLD MOON OVER BLUE CAT",
    "THREE RED HOUSES",
    "FOUR GREEN FROGS",
];

fn book_routes(
    rom: &[u8],
    weights: &[u8],
    dest: Option<&Path>,
) -> Result<Vec<serde_json::Value>, String> {
    let expected = [
        ("PIPANDDOTPLAYHIDEANDSEEK!DNEXTBEDIT", &[213, 169][..]),
        ("SPLASH!THENAMEOW...WHERE?UTOWNDPOND", &[142, 169][..]),
        ("3HOUSESNODOT.WETPAWPRINTS!DPONDBEDIT", &[213, 213, 213][..]),
        (
            "4FROGSMEOWINAROW....DOT?DNEXTBEDIT",
            &[213, 169, 142, 106][..],
        ),
        (
            "DOTSAYSMYCLASSCANMEOWNOW!DAGAINUMAGIC",
            &[106, 142, 169, 213][..],
        ),
    ];
    let mut routes = Vec::new();
    for (name, route) in [
        ("town", &[0usize, 1, 2, 3, 4, 0][..]),
        ("pond", &[0usize, 1, 3, 4, 0][..]),
    ] {
        let mut n = NesState::from_bytes(
            rom,
            RunConfig {
                record_apu: true,
                ..Default::default()
            },
        )?;
        step(&mut n, 0, 40)?;
        tap(&mut n, 64)?;
        let mut ending = None;
        for (i, &page) in route.iter().enumerate() {
            n.apu_writes.clear();
            tap(
                &mut n,
                if i == 0 {
                    16
                } else if page == 2 {
                    8
                } else {
                    4
                },
            )?;
            wait(&mut n)?;
            let seed = page % 4;
            let img = imagine::learn::picture(weights, SAMPLES[seed], seed as u8);
            check_picture(&n, &img)?;
            step(&mut n, 0, 40)?;
            let caption: Vec<u8> = n.oam[..38 * 4]
                .as_chunks::<4>().0.iter()
                .filter(|s| s[0] != 255)
                .map(|s| s[1])
                .collect();
            let notes: Vec<_> = n
                .apu_writes
                .iter()
                .filter_map(|&(_, a, v)| (a == 0x4002).then_some(v))
                .collect();
            if caption != expected[page].0.as_bytes() || notes != expected[page].1 {
                return Err(format!(
                    "{name} page {page}: {:?} notes {notes:?}",
                    String::from_utf8_lossy(&caption)
                ));
            }
            for line in 0..240 {
                if n.oam
                    .as_chunks::<4>().0.iter()
                    .filter(|s| (i32::from(s[0]) + 1..=i32::from(s[0]) + 8).contains(&line))
                    .count()
                    > 8
                {
                    return Err(format!("story sprite overflow at row {line}"));
                }
            }
            if page == 4 {
                let frame = n.render_rgb24();
                ending = Some(sha256_hex(&frame));
                if name == "town"
                    && let Some(d) = dest
                {
                    write_png_rgb24(&d.join("reunion.png"), &frame)?;
                }
            }
        }
        routes.push(json!({"choice":name,"pages":route,"ending_sha256":ending}));
    }
    Ok(routes)
}

// Enter the bonus scene through the pond ending. Check body and part
// separately so a changed caption, hue or unrelated pixel cannot pass.
fn magic_route(
    rom: &[u8],
    weights: &[u8],
    dest: Option<&Path>,
) -> Result<Vec<serde_json::Value>, String> {
    let mut n = NesState::from_bytes(rom, RunConfig::default())?;
    step(&mut n, 0, 40)?;
    tap(&mut n, 64)?;
    for key in [16, 4, 4, 4, 8] {
        tap(&mut n, key)?;
        wait(&mut n)?;
    }
    let mut result = Vec::new();
    for seed in 0..4 {
        if seed != 0 {
            tap(&mut n, 128)?;
            wait(&mut n)?;
        }
        let mut bodies = Vec::new();
        for (i, (key, prompt, noun, tail, count)) in [
            (0, "CAT WITH FISH TAIL", "CAT", "FISH", 1),
            (8, "FISH WITH CAT TAIL", "FISH", "CAT", 1),
            (4, "FISH WITH TWO CAT TAILS", "FISH", "CAT", 2),
            (8, "CAT WITH TWO FISH TAILS", "CAT", "FISH", 2),
            (4, "CAT WITH FISH TAIL", "CAT", "FISH", 1),
        ]
        .into_iter()
        .enumerate()
        {
            if key != 0 {
                tap(&mut n, key)?;
                wait(&mut n)?;
            }
            let p = imagine::learn::picture(weights, prompt, seed);
            check_picture(&n, &p)?;
            let raw = imagine::learn::render(weights, noun, seed);
            if p.first != raw.1 || p.second.is_some() {
                return Err(format!("wrong body ink for {prompt}"));
            }
            let mut body = [0u8; 256];
            for (j, v) in raw.0.into_iter().enumerate() {
                body[j / 64 * 16 + j % 32 / 2] += v;
            }
            for v in &mut body {
                *v = if p.layered { v.div_ceil(4) } else { (*v + 2) / 4 };
            }
            let anchor = (0..16)
                .rev()
                .find(|x| body[112 + x] != 0)
                .ok_or("no attachment point")?;
            for (j, &v) in body.iter().enumerate() {
                let want = if j / 16 == 7 && j % 16 > anchor { 3 } else { v };
                if p.pixels[(8 + j / 16) * 32 + 4 + j % 16] != want {
                    return Err(format!("body changed at {j} for {prompt}"));
                }
            }
            let shape = |top| {
                (top..top + 8)
                    .map(|y: usize| {
                        p.pixels[y * 32 + 21..y * 32 + 29]
                            .iter()
                            .filter(|&&v| v != 0)
                            .count()
                    })
                    .collect::<Vec<_>>()
            };
            let profile = if tail == "CAT" {
                [3, 4, 2, 4, 6, 0, 0, 0]
            } else {
                [2, 4, 5, 6, 4, 4, 4, 2]
            };
            if (count == 1 && shape(12) != profile)
                || (count == 2 && (shape(7) != profile || shape(17) != profile))
            {
                return Err(format!("wrong tail for {prompt}"));
            }
            let caption: Vec<_> = n.oam[..38 * 4]
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|s| s[0] != 255)
                .map(|s| s[1])
                .collect();
            let shown: Vec<_> = caption.into_iter().filter(|&b| b != b' ').collect();
            if shown != format!("{}USWAPDCOUNT", prompt.replace(' ', "")).as_bytes() {
                return Err(format!(
                    "bad controls for {prompt}: {}",
                    String::from_utf8_lossy(&shown)
                ));
            }
            bodies.push(body);
            let frame = n.render_rgb24();
            if i < 4 {
                result.push(json!({"seed":seed,"prompt":prompt,"body_sha256":sha256_hex(&body),"pixels_sha256":sha256_hex(&p.pixels),"rgb_sha256":sha256_hex(&frame)}));
                if seed == 0
                    && let Some(d) = dest
                {
                    write_png_rgb24(&d.join(format!("magic-{i}.png")), &frame)?;
                }
            }
        }
        if bodies[0] == bodies[1]
            || bodies[1] != bodies[2]
            || bodies[0] != bodies[3]
            || bodies[0] != bodies[4]
        {
            return Err("magic body swap or count isolation failed".into());
        }
    }
    tap(&mut n, 8)?;
    tap(&mut n, 64)?;
    step(&mut n, 0, 12)?;
    if n.ram[0x10] != 0 || !n.nametable[0x103..].starts_with(b"FISH WITH CAT TAIL ") {
        return Err("cancel lost the magic draft".into());
    }
    tap(&mut n, 16)?;
    wait(&mut n)?;
    tap(&mut n, 4)?;
    check_picture(
        &n,
        &imagine::learn::picture(weights, "FISH WITH CAT TAIL", 3),
    )?;
    if n.ram[0x10] != 2 {
        return Err("bonus controls leaked into free draw".into());
    }
    Ok(result)
}

// Read back the actual scratch planes. The final nametable alone cannot
// tell whether the contour or the fill pass first lost a feature.
fn check_passes(rom: &[u8], weights: &[u8]) -> Result<(), String> {
    use imagine::learn::{render, sketch};
    for text in [
        "CAT",
        "SOFT FUR CAT",
        "WIDE FOX",
        "TALL FOX",
        "STRIPED CAT",
        "SPOTTED ZXQ VORTEX",
        "CAT  ",
        "   ",
    ] {
        let mut n = NesState::from_bytes(rom, RunConfig::default())?;
        step(&mut n, 0, 40)?;
        type_text(&mut n, text)?;
        tap(&mut n, 16)?;
        let start = n.frame_count;
        let (raw, _) = sketch(weights, text, 0);
        let mut extents = [0u8; 128];
        extents[..32].fill(32);
        extents[64..96].fill(32);
        for (i, &v) in raw.iter().enumerate() {
            if v < 2 {
                continue;
            }
            let (x, y) = (i % 32, i / 32);
            extents[x] = extents[x].min(y as u8);
            extents[32 + x] = y as u8;
            extents[64 + y] = extents[64 + y].min(x as u8);
            extents[96 + y] = x as u8;
        }
        for page in [4, 12, 20] {
            while n.ram[0x17] != page {
                if n.frame_count - start > 350 || n.ram[0x10] != 1 {
                    return Err(format!("{text} missed paint pass {page}"));
                }
                step(&mut n, 0, 1)?;
            }
            let ok = match page {
                4 => n.prg_ram[0x800..0xc00] == raw,
                12 => n.prg_ram[..128] == extents,
                _ => {
                    let unscaled = text
                        .strip_prefix("TALL ")
                        .or_else(|| text.strip_prefix("WIDE "))
                        .unwrap_or(text);
                    n.prg_ram[0x400..0x800] == render(weights, unscaled, 0).0
                }
            };
            if !ok {
                return Err(format!("{text} diverged at paint pass {page}"));
            }
        }
        wait(&mut n)?;
        check_picture(&n, &imagine::learn::picture(weights, text, 0))?;
    }
    Ok(())
}
