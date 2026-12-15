//! Idea Forge cartridge checks in the Rust NES emulator: card text, title
//! tokens and seed replay against the host reference (T2 style), a stop
//! route, typed words, the battery gallery and a corrupted-model control.
use super::*;
use crate::nes_emu::{run_nes_rom, RunConfig, RunResult, EmittedToken};
use std::path::{Path, PathBuf};

pub const SX_ROM: &str = "build/idea_forge_sxrom.nes";
pub const MMC5_ROM: &str = "build/idea_forge_mmc5.nes";
/// NTSC vblank budget for one NMI, the same bound every kit cartridge meets.
pub const NMI_BUDGET: u64 = 2273;

pub const CARD_TABLE: usize = 0x0F80;
pub const SEED: usize = 0x9C;
pub const M_CARDS: usize = 0x14B;
pub const M_TITLE1: usize = 0x14E;
pub const M_DONE: usize = 0x151;

pub const A: u8 = 0x80;
pub const B: u8 = 0x40;
pub const SELECT: u8 = 0x20;
pub const START: u8 = 0x10;
pub const UP: u8 = 0x08;
pub const DOWN: u8 = 0x04;
pub const RIGHT: u8 = 0x01;

/// Screen rows as text: 30 rows, columns 2..29.
pub fn rows(nt: &[u8]) -> Vec<String> {
    (0..30).map(|r| String::from_utf8_lossy(&nt[r * 32 + 2..r * 32 + 30]).into_owned()).collect()
}

pub fn frame24(ram: &[u8], at: usize) -> u32 {
    u32::from(ram[at]) | u32::from(ram[at + 1]) << 8 | u32::from(ram[at + 2]) << 16
}

pub fn cards_from(prg_ram: &[u8]) -> Vec<Card> {
    (0..CARDS).map(|i| Card::from_bytes(&prg_ram[CARD_TABLE + 12 * i..CARD_TABLE + 12 * i + 12])).collect()
}

/// A press held for two frames at each listed frame.
pub fn taps(list: &[(u32, u8)]) -> Vec<(u32, u8)> {
    let mut ev = Vec::new();
    for &(f, m) in list {
        ev.push((f, m));
        ev.push((f + 2, 0));
    }
    ev
}

pub fn run(rom: &Path, pads: Vec<(u32, u8)>, frames: u32, sram: Option<Vec<u8>>) -> Result<RunResult, String> {
    run_cap(rom, pads, frames, sram, Vec::new())
}

pub fn run_cap(rom: &Path, pads: Vec<(u32, u8)>, frames: u32, sram: Option<Vec<u8>>, caps: Vec<(u32, PathBuf)>) -> Result<RunResult, String> {
    run_nes_rom(rom, RunConfig { max_frames: frames, pad_events: pads, sram_in: sram, capture_pngs: caps, ..Default::default() })
}

/// Key presses that type `text` on the cartridge keyboard from the title.
pub fn type_route(start: u32, text: &str) -> (Vec<(u32, u8)>, u32) {
    let keys = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ_<";
    let mut f = start;
    let mut ev = vec![(f, SELECT)];
    f += 40;
    let mut cur = 0usize;
    for c in text.bytes() {
        let want = keys.iter().position(|&k| k == if c == b' ' { b'_' } else { c }).expect("typable");
        while cur / 7 != want / 7 {
            ev.push((f, DOWN));
            f += 8;
            cur = (cur + 7) % 28;
        }
        while cur != want {
            ev.push((f, RIGHT));
            f += 8;
            cur = if cur % 7 == 6 { cur - 6 } else { cur + 1 };
        }
        ev.push((f, A));
        f += 8;
    }
    ev.push((f, START));
    (ev, f)
}

/// The host reference's tokens for a run, flattened in job order.
pub fn reference_tokens(f: &Forge) -> Vec<(usize, u16, u16)> {
    f.jobs.iter().flat_map(|j| j.tokens.iter().copied()).collect()
}

fn cart_tokens(t: &[EmittedToken]) -> Vec<(usize, u16, u16)> {
    t.iter().map(|e| (e.pos, e.id, e.crc)).collect()
}

pub struct Reference<'a> {
    pub cr: Critics<'a>,
    pub model: IntLogits,
}

/// Compare a finished cartridge run with the reference for its seed: card
/// records, every title token with its position and running CRC, and the
/// card text on screen.
pub fn compare(r: &mut Reference, res: &RunResult, text: &str, limit: usize, label: &str) -> Result<Forge, String> {
    let seed = u16::from(res.cpu_ram[SEED]) | u16::from(res.cpu_ram[SEED + 1]) << 8;
    let f = forge(&r.cr, Some(&mut r.model), seed, text, limit);
    let got = cards_from(&res.prg_ram);
    for (i, (g, w)) in got.iter().zip(&f.run.cards).enumerate() {
        if g.bytes() != w.bytes() {
            return Err(format!("{label}: card {} differs: cart {:?} reference {:?}", i + 1, g.bytes(), w.bytes()));
        }
    }
    let want = reference_tokens(&f);
    let have = cart_tokens(&res.tokens);
    if want != have {
        let at = want.iter().zip(&have).position(|(a, b)| a != b).unwrap_or(want.len().min(have.len()));
        return Err(format!("{label}: title tokens differ at {at} of {}/{}: cart {:?} reference {:?}", have.len(), want.len(), have.get(at), want.get(at)));
    }
    if res.max_nmi_cyc > NMI_BUDGET {
        return Err(format!("{label}: NMI took {} cycles at frame {} (budget {NMI_BUDGET})", res.max_nmi_cyc, res.max_nmi_frame));
    }
    Ok(f)
}

/// Screen rows 2-24 of the card on screen must equal the reference text.
pub fn compare_screen(lex: &Lexicon, res: &RunResult, card: &Card, header: &str, seed: u16, text: &str, label: &str) -> Result<(), String> {
    let got = rows(&res.nametable);
    for (r, want) in card_rows(lex, card, header, seed, text) {
        if got[r] != want {
            return Err(format!("{label}: row {r} shows {:?}, reference {:?}", got[r], want));
        }
    }
    Ok(())
}

pub fn reference() -> Result<(Lexicon, IntLogits), String> {
    let lex = load_lexicon()?;
    let model = evidence::int_model(Path::new(evidence::TABLES_DIR))?;
    Ok((lex, model))
}


/// Debug view: run a ROM with taps and print the screen and the run state.
pub fn screen(args: &[String]) -> Result<(), String> {
    let rom = PathBuf::from(args.first().ok_or("idea-forge screen <rom> <frames> [frame:hexmask]...")?);
    let frames: u32 = args.get(1).ok_or("frames")?.parse().map_err(|_| "frames")?;
    let mut ev = Vec::new();
    for a in &args[2..] {
        let (f, m) = a.split_once(':').ok_or("frame:mask")?;
        ev.push((f.parse::<u32>().map_err(|_| "frame")?, u8::from_str_radix(m, 16).map_err(|_| "mask")?));
    }
    let res = run(&rom, taps(&ev), frames, None)?;
    for (i, r) in rows(&res.nametable).iter().enumerate() {
        println!("{i:2} |{r}|");
    }
    println!("seed {:02X}{:02X} tokens {} max_nmi {} at {} frames {}", res.cpu_ram[SEED + 1], res.cpu_ram[SEED], res.tokens.len(), res.max_nmi_cyc, res.max_nmi_frame, res.frames);
    println!("cards shown {} first title {} done {}", frame24(&res.cpu_ram, M_CARDS), frame24(&res.cpu_ram, M_TITLE1), frame24(&res.cpu_ram, M_DONE));
    for c in cards_from(&res.prg_ram) {
        println!("{:?}", c.bytes());
    }
    for t in res.tokens.iter().take(40) {
        println!("tok pos {} id {} crc {:04X} frame {}", t.pos, t.id, t.crc, t.frame);
    }
    Ok(())
}

/// Words typed in the keyboard route: a place, a hero and a verb keyword.
pub const TYPED: &str = "MOON OTTER BAKES";
/// Frame the routes press START (random seed) or SELECT (keyboard).
pub const GO: u32 = 130;
/// Every title job has ended well before this frame on both boards.
pub const FULL_FRAMES: u32 = 100_000;
/// The stop route presses B here, while a later title is being drafted.
pub const STOP_AT: u32 = 20_000;

const NTSC_FPS: f64 = 60.0988;

fn seconds(frames: u32) -> f64 {
    f64::from(frames) / NTSC_FPS
}

fn timing(res: &RunResult) -> serde_json::Value {
    let start = frame24(&res.cpu_ram, 0x154);
    let at = |m| frame24(&res.cpu_ram, m).saturating_sub(start);
    serde_json::json!({
        "cards_frames": at(M_CARDS), "cards_s": (seconds(at(M_CARDS)) * 100.0).round() / 100.0,
        "first_model_title_frames": at(M_TITLE1), "first_model_title_s": (seconds(at(M_TITLE1)) * 10.0).round() / 10.0,
        "ten_titles_frames": at(M_DONE), "ten_titles_s": (seconds(at(M_DONE)) * 10.0).round() / 10.0,
    })
}

fn status_row(res: &RunResult) -> String {
    rows(&res.nametable)[26].trim().to_string()
}

/// Run every Idea Forge route on both boards and compare with the reference.
/// `--write` refreshes docs/idea-forge-cart.json; `--captures DIR` writes PNGs.
pub fn check(args: &[String]) -> Result<(), String> {
    let write = args.iter().any(|a| a == "--write");
    let captures = args.iter().position(|a| a == "--captures").and_then(|i| args.get(i + 1)).map(PathBuf::from);
    if let Some(d) = &captures {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let cap = |name: &str, frame: u32| -> Vec<(u32, PathBuf)> {
        captures.as_ref().map(|d| vec![(frame, d.join(format!("{name}.png")))]).unwrap_or_default()
    };
    let (lex, model) = reference()?;
    let mut r = Reference { cr: Critics::new(&lex), model };
    let mut receipt = serde_json::Map::new();

    // 1. Typed words on both boards, every title job, then flip to card 5 and
    //    mark it. Same text, same seed: both boards must agree byte for byte.
    let (mut route, end) = type_route(GO, TYPED);
    let flip = FULL_FRAMES - 200;
    route.extend([(flip, RIGHT), (flip + 30, RIGHT), (flip + 60, RIGHT), (flip + 90, RIGHT), (flip + 120, UP)]);
    let mut boards = Vec::new();
    for (rom, board) in [(SX_ROM, "sxrom"), (MMC5_ROM, "mmc5")] {
        let mut caps = cap(&format!("{board}-card-5"), FULL_FRAMES - 2);
        caps.extend(cap(&format!("{board}-keyboard"), end - 2));
        caps.extend(cap(&format!("{board}-drafting"), end + 3000));
        let res = run_cap(Path::new(rom), taps(&route), FULL_FRAMES, None, caps)?;
        let label = format!("{board} typed");
        let done = frame24(&res.cpu_ram, M_DONE);
        if done == 0 || res.tokens.is_empty() {
            return Err(format!("{label}: the title jobs did not finish (status {:?})", status_row(&res)));
        }
        let seed = u16::from(res.cpu_ram[SEED]) | u16::from(res.cpu_ram[SEED + 1]) << 8;
        if seed != text_seed(TYPED) {
            return Err(format!("{label}: seed {seed:04X}, the typed words give {:04X}", text_seed(TYPED)));
        }
        let f = compare(&mut r, &res, TYPED, CARDS, &label)?;
        compare_screen(&lex, &res, &f.run.cards[4], &header_card(4, true), seed, TYPED, &label)?;
        let titles = f.run.cards.iter().filter(|c| c.flags & F_MODEL != 0).count();
        let want_status = format!("DONE, MODEL TITLES {titles}/10");
        if status_row(&res) != want_status {
            return Err(format!("{label}: status {:?}, expected {want_status:?}", status_row(&res)));
        }
        let mut t = timing(&res);
        t["passes"] = serde_json::json!(f.jobs.iter().map(|j| j.passes).sum::<usize>());
        t["title_tokens"] = serde_json::json!(res.tokens.len());
        t["final_crc"] = serde_json::json!(format!("{:04X}", res.tokens.last().map(|t| t.crc).unwrap_or(0)));
        t["model_titles"] = serde_json::json!(titles);
        t["max_nmi_cycles"] = serde_json::json!(res.max_nmi_cyc);
        t["parity"] = serde_json::json!("T2 pass: every title token, position and running CRC equals the integer reference");
        receipt.insert(format!("typed_{board}"), t);
        println!("Idea Forge {label}: seed {seed:04X}, {titles}/10 model titles, {} tokens T2-identical, cards {:.2} s, ten titles {:.1} s, NMI peak {} cycles",
            res.tokens.len(), seconds(frame24(&res.cpu_ram, M_CARDS) - frame24(&res.cpu_ram, 0x154)), seconds(done - frame24(&res.cpu_ram, 0x154)), res.max_nmi_cyc);
        boards.push((cards_from(&res.prg_ram), cart_tokens(&res.tokens), rows(&res.nametable)));
    }
    if boards[0] != boards[1] {
        return Err("SXROM and MMC5 differ on the same typed words".into());
    }
    receipt.insert("typed_words".into(), serde_json::json!(TYPED));
    receipt.insert("cards_typed".into(), serde_json::json!(boards[0].0.iter().map(|c| lex.title(c.w1, c.w2)).collect::<Vec<_>>()));

    // 2. Random seed, stopped with B while a later title is drafted; open the
    //    first card full screen and save it.
    let route = vec![(GO, START), (STOP_AT, B), (STOP_AT + 200, A), (STOP_AT + 300, SELECT)];
    let mut caps = cap("sxrom-chosen", STOP_AT + 590);
    caps.extend(cap("sxrom-planned", GO + 200));
    let res = run_cap(Path::new(SX_ROM), taps(&route), STOP_AT + 600, None, caps)?;
    let tried = cards_from(&res.prg_ram).iter().filter(|c| c.flags & F_TRIED != 0).count();
    if tried == 0 || tried == CARDS {
        return Err(format!("stop route: {tried} cards drafted; the stop should land mid-run"));
    }
    let seed = u16::from(res.cpu_ram[SEED]) | u16::from(res.cpu_ram[SEED + 1]) << 8;
    let full = forge(&r.cr, Some(&mut r.model), seed, "", tried + 1);
    let f = forge(&r.cr, Some(&mut r.model), seed, "", tried);
    for (i, (g, w)) in cards_from(&res.prg_ram).iter().zip(&f.run.cards).enumerate() {
        if g.bytes() != w.bytes() {
            return Err(format!("stop route: card {} differs: cart {:?} reference {:?}", i + 1, g.bytes(), w.bytes()));
        }
    }
    let have = cart_tokens(&res.tokens);
    let want = reference_tokens(&full);
    if have.len() < reference_tokens(&f).len() || !want.starts_with(&have) {
        return Err(format!("stop route: {} cart tokens are not the reference run cut inside card {}", have.len(), tried + 1));
    }
    compare_screen(&lex, &res, &f.run.cards[0], "CHOSEN CARD 01", seed, "", "stop route")?;
    if status_row(&res) != "SAVED TO SLOT 1" || res.max_nmi_cyc > NMI_BUDGET {
        return Err(format!("stop route: status {:?}, NMI peak {}", status_row(&res), res.max_nmi_cyc));
    }
    let slot = match crate::save::read_slot(&res.prg_ram, &crate::save::IDEA_FORGE, 0) {
        crate::save::Slot::Valid { payload, .. } => crate::save::SavedCard::decode(&payload)?,
        other => return Err(format!("stop route: slot 1 is {other:?}")),
    };
    if slot.card != f.run.cards[0].bytes() || slot.seed != seed || !slot.words.is_empty() {
        return Err("stop route: the saved card is not the card on screen".into());
    }
    println!("Idea Forge sxrom stop: seed {seed:04X}, B after {tried} titles, {} tokens are the reference cut mid-card, card 1 saved to slot 1", have.len());
    receipt.insert("stop_sxrom".into(), serde_json::json!({"seed": format!("{seed:04X}"), "drafted_cards": tried, "tokens": have.len()}));

    // 2b. Live on-cartridge 6502 QR v2-L screen (A in MODE_FULL -> optical RGB24 decode -> B returns).
    for (board_name, board_path) in [("sxrom", SX_ROM), ("mmc5", MMC5_ROM)] {
        let decoded_payload = verify_live_qr_screen(Path::new(board_path))?;
        println!(
            "Idea Forge {board_name} live QR v2-L (#82): optically decoded {decoded_payload} from NES PPU RGB24 pixels and returned on B"
        );
    }

    // 3. Power cycle with the battery image: B on the title opens the gallery.
    let mut sav = res.prg_ram.clone();
    sav.resize(crate::save::SAV_BYTES, 0);
    let mut damaged = sav.clone();
    let res = run_cap(Path::new(SX_ROM), taps(&[(GO, B)]), GO + 120, Some(sav), cap("sxrom-gallery", GO + 118))?;
    compare_screen(&lex, &res, &f.run.cards[0], "SAVED CARD    SLOT 01", seed, "", "gallery")?;
    for board in [SX_ROM, MMC5_ROM] {
        let cold = crate::game_checks::saved_boot(Path::new(board), &damaged, taps(&[(GO, B)]), GO + 120)?;
        compare_screen(&lex, &cold, &f.run.cards[0], "SAVED CARD    SLOT 01", seed, "", "seeded gallery")?;
    }
    damaged[crate::save::IDEA_FORGE.offset(0) + crate::save::HEADER + 3] ^= 1;
    let res = run(Path::new(SX_ROM), taps(&[(GO, B)]), GO + 120, Some(damaged))?;
    if status_row(&res) != "NO SAVED CARDS" {
        return Err(format!("gallery: a slot with a flipped payload bit was not refused (status {:?})", status_row(&res)));
    }
    println!("Idea Forge sxrom gallery: the saved card reads back after a power cycle and a flipped payload bit is refused");

    // 4. Negative control: the same cartridge on a corrupted model must not
    //    reproduce the reference title tokens.
    let bad = Path::new("build/idea-forge-control");
    let tables = bad.join("tables");
    std::fs::create_dir_all(&tables).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(evidence::TABLES_DIR).map_err(|e| e.to_string())? {
        let p = e.map_err(|e| e.to_string())?.path();
        let mut bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        if ["bank_00.bin", "bank_01.bin"].contains(&name.as_str()) {
            for b in &mut bytes {
                *b = (*b as i8).wrapping_neg() as u8; // flip every tied embedding and classifier weight
            }
        }
        std::fs::write(tables.join(&name), bytes).map_err(|e| e.to_string())?;
    }
    let root = std::env::current_dir().map_err(|e| e.to_string())?;
    crate::assemble_target_in(&root, "idea-forge", &root.join(bad), &root.join(bad))?;
    let (route, end) = type_route(GO, TYPED);
    let res = run(&bad.join("idea_forge_sxrom.nes"), taps(&route), end + 12_000, None)?;
    let first = forge(&r.cr, Some(&mut r.model), text_seed(TYPED), TYPED, 1);
    let want = first.jobs[0].tokens.clone();
    let have: Vec<_> = cart_tokens(&res.tokens).into_iter().take(want.len()).collect();
    if have == want {
        return Err("negative control: a corrupted model reproduced the reference title tokens".into());
    }
    println!("Idea Forge negative control: corrupted classifier gives {} first-job tokens that differ from the reference ({} expected)", have.len(), want.len());
    receipt.insert("negative_control".into(), serde_json::json!({"corrupted": "bank_00.bin and bank_01.bin negated", "reference_tokens": want.len(), "cart_tokens": have.len(), "matched": false}));

    let text = serde_json::to_string_pretty(&serde_json::Value::Object(receipt)).map_err(|e| e.to_string())? + "\n";
    let path = Path::new(evidence::CART_RECEIPT);
    if write {
        std::fs::write(path, &text).map_err(|e| e.to_string())?;
        println!("wrote {}", path.display());
    } else {
        let old = std::fs::read_to_string(path).map_err(|e| format!("{}: {e} (run idea-forge check --write)", path.display()))?;
        if old != text {
            return Err(format!("{} differs from this run; review and run idea-forge check --write", path.display()));
        }
        println!("Idea Forge cartridge receipt matches {}", path.display());
    }
    Ok(())
}

/// Expected title tokens of the first card for the MesenCE live kit route:
/// the prompt field of `test/emu/kit-routes.txt` holds the typed words.
pub fn live_tokens(words: &str) -> Result<Vec<(usize, u16, u16)>, String> {
    let (lex, mut model) = reference()?;
    let cr = Critics::new(&lex);
    let f = forge(&cr, Some(&mut model), text_seed(words), words, 1);
    Ok(reference_tokens(&f))
}

#[cfg(test)]
/// The live kit route's taps: the words typed from frame 220, as `frame:hex`.
pub fn live_taps(words: &str) -> String {
    type_route(220, words).0.iter().map(|(f, m)| format!("{f}:{m:02X}")).collect::<Vec<_>>().join(" ")
}

/// Boot an Idea Forge ROM (SXROM or MMC5), forge cards, open card 0 (MODE_FULL),
/// press A to run the live 6502 QR v2-L encoder + PPU renderer, optically sample
/// the 25x25 modules from the rendered RGB24 frame, decode & verify RS EC + CRC-16
/// against the live forged card in PRG-RAM, and press B to return to MODE_FULL.
fn verify_live_qr_screen(rom_path: &Path) -> Result<String, String> {
    let raw = std::fs::read(rom_path).map_err(|e| format!("{}: {e}", rom_path.display()))?;
    let mut pad = crate::nes_emu::PadSession::open(&raw)?;
    pad.advance(0, GO)?;
    pad.advance(START, 2)?;
    pad.advance(0, STOP_AT - GO - 2)?;
    pad.advance(B, 2)?;
    let mut waited = 0u32;
    while (pad.cpu_ram()[0x60] != 2 || pad.cpu_ram()[0x66] != 0) && waited < 600 {
        pad.advance(0, 2)?;
        waited += 2;
    }
    if pad.cpu_ram()[0x60] != 2 || pad.cpu_ram()[0x66] != 0 {
        return Err(format!(
            "Idea Forge live QR did not reach idle MODE_CARDS after B (mode={}, work={})",
            pad.cpu_ram()[0x60],
            pad.cpu_ram()[0x66]
        ));
    }
    pad.advance(0, 16)?;
    pad.advance(A, 2)?; // enter MODE_FULL for card 0
    pad.advance(0, 58)?;
    if pad.cpu_ram()[0x60] != 3 {
        return Err(format!(
            "Idea Forge live QR did not reach MODE_FULL on A (mode={})",
            pad.cpu_ram()[0x60]
        ));
    }
    // Capture expected live seed + card 0 from RAM before entering QR screen.
    let expected_seed = u16::from(pad.cpu_ram()[SEED]) | u16::from(pad.cpu_ram()[SEED + 1]) << 8;
    let expected_card = cards_from(pad.prg_ram())[0];
    let expected_payload = phase2::encode_card_payload(expected_seed, &expected_card);

    pad.advance(A, 2)?; // enter live 6502 QR screen (if_qr_screen)
    pad.advance(0, 30)?;

    let rgb = pad.pixels();
    let sample_luma = |px: usize, py: usize| -> u32 {
        let off = (py * 256 + px) * 3;
        u32::from(rgb[off]) + u32::from(rgb[off + 1]) + u32::from(rgb[off + 2])
    };
    // Verify 2-tile light quiet zone around the 25x25 QR (cols 1..2, rows 1..27).
    for q_px in [(12, 12), (29 * 8 + 4, 27 * 8 + 4), (15 * 8 + 4, 12)] {
        if sample_luma(q_px.0, q_px.1) < 300 {
            return Err(format!(
                "Idea Forge live QR quiet zone at {:?} was dark (luma={})",
                q_px,
                sample_luma(q_px.0, q_px.1)
            ));
        }
    }
    // Sample 25x25 modules at tile centers (cols 3..27, rows 2..26).
    let mut sampled = [[false; phase2::QR_SIZE]; phase2::QR_SIZE];
    for (r, row) in sampled.iter_mut().enumerate() {
        for (c, cell) in row.iter_mut().enumerate() {
            *cell = sample_luma((3 + c) * 8 + 4, (2 + r) * 8 + 4) < 128;
        }
    }
    let decoded = phase2::decode_qr_v2(&sampled)?;
    if decoded != expected_payload {
        return Err(format!(
            "Idea Forge live QR optical payload mismatch: got {decoded}, expected {expected_payload}"
        ));
    }
    let (dec_seed, dec_card) = phase2::decode_card_payload(&decoded)?;
    if dec_seed != expected_seed || dec_card.bytes() != expected_card.bytes() {
        return Err("Idea Forge live QR decoded card/seed mismatch".into());
    }

    // Press B and verify clean return to MODE_FULL (mode == 3).
    pad.advance(B, 2)?;
    pad.advance(0, 40)?;
    if pad.cpu_ram()[0x60] != 3 {
        return Err(format!(
            "Idea Forge live QR did not return to MODE_FULL on B (mode={})",
            pad.cpu_ram()[0x60]
        ));
    }
    Ok(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_kit_routes_type_their_words() {
        let rows: Vec<_> = include_str!("../../../../test/emu/kit-routes.txt")
            .lines()
            .filter(|r| r.starts_with("idea_forge") && r.contains("|live|"))
            .collect();
        assert_eq!(rows.len(), 2);
        for row in rows {
            let f: Vec<_> = row.split('|').collect();
            assert_eq!(f[4], live_taps(f[3]), "{row}");
        }
    }

    #[test]
    fn typed_route_reaches_every_key() {
        let (ev, end) = type_route(GO, "AZ_<");
        assert_eq!(ev.last(), Some(&(end, START)));
        assert_eq!(ev.iter().filter(|e| e.1 == A).count(), 4);
    }
}
