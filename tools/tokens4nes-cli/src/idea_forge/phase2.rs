//! Idea Forge Phase 2 (#82):
//! - Compact card payload + pure-Rust QR Version 2-L (25x25) encoder/decoder
//!   with Reed-Solomon EC over GF(256) and lossless round-trip verification.
//! - Masked-title selection over 10 planned cards for a fixed seed/prompt.
//! - End-to-end bridge into `game_maker::scaffold_game` + `game_maker::verify_game`
//!   replaying both authored (MODEL: OFF) and live (MODEL: ON) routes on SXROM.

use super::{plan, Card, Critics, Lexicon, AIS, GENRES, SETTINGS, TWISTS, VERBS};
use crate::convert::crc16_ccitt;
use crate::game_maker::{self, CartPalette, GameSpec, Genre, SceneSpec};
use crate::nes2::sha256_hex;
use crate::nes_emu::PadSession;
use crate::ref_model::Tokenizer;
use crate::run_directory::RunDirectory;
use serde_json::json;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;

const SXROM_CFG: &str = include_str!("../../../../cfg/sxrom.cfg");
const QR_ROM_S: &str = include_str!("../../../../examples/qr_card/rom.s");
const QR_6502_INC: &str = include_str!("../../../../examples/qr_card/qr_6502.inc");

pub const QR_SIZE: usize = 25; // QR Version 2 (25x25 modules)
const QR_DATA_CODEWORDS: usize = 34; // Version 2-L capacity
const QR_EC_CODEWORDS: usize = 10; // Version 2-L error correction
const ALPHANUM: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";

/// Encode a 12-byte Card + 2-byte seed + 2-byte CRC-16 into a 37-char
/// QR alphanumeric payload: `"T4N1:" + 32 uppercase hex chars`.
pub fn encode_card_payload(seed: u16, card: &Card) -> String {
    let mut raw = [0u8; 16];
    raw[0..2].copy_from_slice(&seed.to_le_bytes());
    raw[2..14].copy_from_slice(&card.bytes());
    let crc = crc16_ccitt(&raw[0..14], 0xffff);
    raw[14..16].copy_from_slice(&crc.to_le_bytes());
    let mut s = String::from("T4N1:");
    for b in raw {
        s.push_str(&format!("{b:02X}"));
    }
    s
}

/// Decode and CRC-verify a `"T4N1:<32-hex>"` payload back into `(seed, Card)`.
pub fn decode_card_payload(payload: &str) -> Result<(u16, Card), String> {
    let hex = payload
        .strip_prefix("T4N1:")
        .ok_or("QR payload missing T4N1: prefix")?;
    if hex.len() != 32 {
        return Err(format!("QR payload hex length {}, expected 32", hex.len()));
    }
    let mut raw = [0u8; 16];
    for (i, pair) in hex.as_bytes().as_chunks::<2>().0.iter().enumerate() {
        let s = std::str::from_utf8(pair).map_err(|_| "non-UTF8 QR hex")?;
        raw[i] = u8::from_str_radix(s, 16).map_err(|_| format!("invalid QR hex '{s}'"))?;
    }
    let want_crc = crc16_ccitt(&raw[0..14], 0xffff);
    let got_crc = u16::from_le_bytes([raw[14], raw[15]]);
    if want_crc != got_crc {
        return Err(format!(
            "QR payload CRC-16 mismatch: got 0x{got_crc:04X}, expected 0x{want_crc:04X}"
        ));
    }
    let seed = u16::from_le_bytes([raw[0], raw[1]]);
    let card = Card::from_bytes(&raw[2..14]);
    Ok((seed, card))
}

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut out = 0u8;
    for _ in 0..8 {
        if b & 1 != 0 {
            out ^= a;
        }
        let hi = a & 0x80;
        a <<= 1;
        if hi != 0 {
            a ^= 0x1D; // x^8 + x^4 + x^3 + x^2 + 1 (0x11D)
        }
        b >>= 1;
    }
    out
}

fn rs_ec_10(data: &[u8; QR_DATA_CODEWORDS]) -> [u8; QR_EC_CODEWORDS] {
    // Generator polynomial for 10 EC codewords: prod_{i=0..9} (x - alpha^i)
    let mut poly = [0u8; QR_EC_CODEWORDS + 1];
    poly[0] = 1;
    let mut alpha_i = 1u8;
    for deg in 1..=QR_EC_CODEWORDS {
        for j in (1..=deg).rev() {
            poly[j] = gf_mul(poly[j], alpha_i) ^ poly[j - 1];
        }
        poly[0] = gf_mul(poly[0], alpha_i);
        alpha_i = gf_mul(alpha_i, 2);
    }
    let mut rem = [0u8; QR_EC_CODEWORDS];
    for &byte in data {
        let factor = byte ^ rem[0];
        for i in 0..QR_EC_CODEWORDS - 1 {
            rem[i] = rem[i + 1] ^ gf_mul(poly[QR_EC_CODEWORDS - 1 - i], factor);
        }
        rem[QR_EC_CODEWORDS - 1] = gf_mul(poly[0], factor);
    }
    rem
}

fn push_bits(bits: &mut Vec<bool>, val: u32, width: usize) {
    for i in (0..width).rev() {
        bits.push(((val >> i) & 1) != 0);
    }
}

fn encode_alphanum_codewords(text: &str) -> Result<[u8; QR_DATA_CODEWORDS], String> {
    if text.len() > 47 {
        return Err(format!("QR v2-L alphanumeric cap is 47 chars, got {}", text.len()));
    }
    let idx = |b: u8| -> Result<u32, String> {
        ALPHANUM
            .iter()
            .position(|&c| c == b)
            .map(|p| p as u32)
            .ok_or_else(|| format!("non-alphanumeric QR char '{}'", b as char))
    };
    let mut bits = Vec::with_capacity(QR_DATA_CODEWORDS * 8);
    push_bits(&mut bits, 0b0010, 4); // Alphanumeric mode
    push_bits(&mut bits, text.len() as u32, 9); // 9-bit char count for Version 1-9
    let bytes = text.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        let v = idx(bytes[i])? * 45 + idx(bytes[i + 1])?;
        push_bits(&mut bits, v, 11);
        i += 2;
    }
    if i < bytes.len() {
        push_bits(&mut bits, idx(bytes[i])?, 6);
    }
    // Terminator (up to 4 zero bits) + pad to byte boundary.
    let cap_bits = QR_DATA_CODEWORDS * 8;
    bits.resize(bits.len() + 4.min(cap_bits - bits.len()), false);
    while !bits.len().is_multiple_of(8) {
        bits.push(false);
    }
    let mut out = [0u8; QR_DATA_CODEWORDS];
    let mut byte_idx = 0;
    for chunk in bits.as_chunks::<8>().0 {
        let mut b = 0u8;
        for &bit in chunk {
            b = (b << 1) | u8::from(bit);
        }
        out[byte_idx] = b;
        byte_idx += 1;
    }
    let pads = [0xECu8, 0x11u8];
    let mut p = 0;
    while byte_idx < QR_DATA_CODEWORDS {
        out[byte_idx] = pads[p & 1];
        byte_idx += 1;
        p += 1;
    }
    Ok(out)
}

fn decode_alphanum_codewords(cw: &[u8; QR_DATA_CODEWORDS]) -> Result<String, String> {
    let mut bits = Vec::with_capacity(QR_DATA_CODEWORDS * 8);
    for &b in cw {
        for i in (0..8).rev() {
            bits.push(((b >> i) & 1) != 0);
        }
    }
    let read = |pos: &mut usize, w: usize| -> Result<u32, String> {
        if *pos + w > bits.len() {
            return Err("QR bitstream truncated".into());
        }
        let mut v = 0u32;
        for _ in 0..w {
            v = (v << 1) | u32::from(bits[*pos]);
            *pos += 1;
        }
        Ok(v)
    };
    let mut pos = 0;
    let mode = read(&mut pos, 4)?;
    if mode != 0b0010 {
        return Err(format!("expected QR alphanumeric mode 2, got {mode}"));
    }
    let len = read(&mut pos, 9)? as usize;
    if len > 47 {
        return Err(format!("QR decoded length {len} exceeds v2-L cap"));
    }
    let mut s = String::with_capacity(len);
    let mut rem = len;
    while rem >= 2 {
        let v = read(&mut pos, 11)? as usize;
        let a = v / 45;
        let b = v % 45;
        if a >= ALPHANUM.len() || b >= ALPHANUM.len() {
            return Err("QR alphanumeric pair out of range".into());
        }
        s.push(ALPHANUM[a] as char);
        s.push(ALPHANUM[b] as char);
        rem -= 2;
    }
    if rem == 1 {
        let v = read(&mut pos, 6)? as usize;
        if v >= ALPHANUM.len() {
            return Err("QR trailing alphanumeric char out of range".into());
        }
        s.push(ALPHANUM[v] as char);
    }
    Ok(s)
}

fn is_function_module(r: usize, c: usize) -> bool {
    // Three 7x7 finders + 1-module separators + format info strips
    if (r <= 8 && c <= 8) || (r <= 8 && c >= QR_SIZE - 8) || (r >= QR_SIZE - 8 && c <= 8) {
        return true;
    }
    // Timing patterns
    if r == 6 || c == 6 {
        return true;
    }
    // Version 2 alignment pattern centered at (18, 18), 5x5
    (16..=20).contains(&r) && (16..=20).contains(&c)
}

/// Encode text into a 25x25 QR Version 2-L matrix (mask 0).
pub fn encode_qr_v2(text: &str) -> Result<[[bool; QR_SIZE]; QR_SIZE], String> {
    let data = encode_alphanum_codewords(text)?;
    let ec = rs_ec_10(&data);
    let mut stream = Vec::with_capacity((QR_DATA_CODEWORDS + QR_EC_CODEWORDS) * 8);
    for &b in data.iter().chain(ec.iter()) {
        for i in (0..8).rev() {
            stream.push(((b >> i) & 1) != 0);
        }
    }

    let mut m = [[false; QR_SIZE]; QR_SIZE];
    // Draw 3 finder patterns
    for (fr, fc) in [(0usize, 0usize), (0, QR_SIZE - 7), (QR_SIZE - 7, 0)] {
        for dr in 0..7 {
            for dc in 0..7 {
                let dark = dr == 0
                    || dr == 6
                    || dc == 0
                    || dc == 6
                    || ((2..=4).contains(&dr) && (2..=4).contains(&dc));
                m[fr + dr][fc + dc] = dark;
            }
        }
    }
    // Alignment pattern at (18, 18)
    for dr in 0..5 {
        for dc in 0..5 {
            m[16 + dr][16 + dc] = dr == 0 || dr == 4 || dc == 0 || dc == 4 || (dr == 2 && dc == 2);
        }
    }
    // Timing patterns
    for (i, pixel) in m[6].iter_mut().enumerate().take(QR_SIZE - 8).skip(8) {
        *pixel = i % 2 == 0;
    }
    for (i, row) in m.iter_mut().enumerate().take(QR_SIZE - 8).skip(8) {
        row[6] = i % 2 == 0;
    }
    // Dark module
    m[QR_SIZE - 8][8] = true;

    // Format info for EC level L (01) + Mask 0 (000) = 111011111000100 (MSB first)
    const FMT: u16 = 0b111011111000100;
    let fmt_bit = |idx: usize| -> bool { ((FMT >> (14 - idx)) & 1) != 0 };
    let tl_coords = [
        (8, 0), (8, 1), (8, 2), (8, 3), (8, 4), (8, 5), (8, 7), (8, 8),
        (7, 8), (5, 8), (4, 8), (3, 8), (2, 8), (1, 8), (0, 8),
    ];
    for (i, &(r, c)) in tl_coords.iter().enumerate() {
        m[r][c] = fmt_bit(i);
    }
    for i in 0..7 {
        m[QR_SIZE - 1 - i][8] = fmt_bit(i);
    }
    for i in 0..8 {
        m[8][QR_SIZE - 8 + i] = fmt_bit(7 + i);
    }

    // Place data + EC bits in standard upward/downward two-column zigzag, applying mask 0: (r + c) % 2 == 0.
    let mut bit_idx = 0usize;
    let mut col = (QR_SIZE - 1) as isize;
    let mut upward = true;
    while col > 0 {
        if col == 6 {
            col -= 1;
        }
        for step in 0..QR_SIZE {
            let r = if upward { QR_SIZE - 1 - step } else { step };
            for dx in [0isize, -1isize] {
                let c = (col + dx) as usize;
                if !is_function_module(r, c) {
                    let raw = stream.get(bit_idx).copied().unwrap_or(false);
                    m[r][c] = raw ^ ((r + c).is_multiple_of(2));
                    bit_idx += 1;
                }
            }
        }
        upward = !upward;
        col -= 2;
    }
    Ok(m)
}

/// Read back the 25x25 QR Version 2-L matrix (unmasking mask 0, verifying RS EC)
/// and decode the alphanumeric payload.
pub fn decode_qr_v2(m: &[[bool; QR_SIZE]; QR_SIZE]) -> Result<String, String> {
    let mut bits = Vec::with_capacity((QR_DATA_CODEWORDS + QR_EC_CODEWORDS) * 8);
    let mut col = (QR_SIZE - 1) as isize;
    let mut upward = true;
    while col > 0 {
        if col == 6 {
            col -= 1;
        }
        for step in 0..QR_SIZE {
            let r = if upward { QR_SIZE - 1 - step } else { step };
            for dx in [0isize, -1isize] {
                let c = (col + dx) as usize;
                if !is_function_module(r, c) {
                    bits.push(m[r][c] ^ ((r + c).is_multiple_of(2)));
                }
            }
        }
        upward = !upward;
        col -= 2;
    }
    let mut all = [0u8; QR_DATA_CODEWORDS + QR_EC_CODEWORDS];
    for (i, chunk) in bits.as_chunks::<8>().0.iter().take(all.len()).enumerate() {
        let mut b = 0u8;
        for &bit in chunk {
            b = (b << 1) | u8::from(bit);
        }
        all[i] = b;
    }
    let data: [u8; QR_DATA_CODEWORDS] = all[..QR_DATA_CODEWORDS].try_into().unwrap();
    let got_ec: [u8; QR_EC_CODEWORDS] = all[QR_DATA_CODEWORDS..].try_into().unwrap();
    let want_ec = rs_ec_10(&data);
    if got_ec != want_ec {
        return Err("QR Reed-Solomon EC check failed".into());
    }
    decode_alphanum_codewords(&data)
}

/// Map a decoded Idea Forge card into a concrete `GameSpec` for `game_maker`.
pub fn card_to_game_spec(lex: &Lexicon, card: &Card) -> GameSpec {
    let title = lex.title(card.w1, card.w2);
    let slug = game_maker::sanitize_slug(&title).unwrap_or_else(|_| "forged_game".into());
    let g = GENRES[card.genre as usize].name;
    let v = VERBS[card.verb as usize].phrase;
    let s = SETTINGS[card.setting as usize].phrase;
    let a = AIS[card.ai as usize].kit;
    let t = TWISTS[card.twist as usize].lines[0];
    let genre = match g {
        "MYSTERY" => Genre::Mystery,
        "COZY" => Genre::Cozy,
        "RPG" => Genre::Rpg,
        _ => Genre::Mystery,
    };
    GameSpec {
        slug,
        title: title.clone(),
        subtitle: format!("{g} {v} AT {s}"),
        genre,
        palette: CartPalette::Scene,
        voice: false,
        sram: true,
        scenes: [
            SceneSpec {
                label: format!("ACT 1: {s}"),
                prompt_text: "Once".into(),
                fallback: format!("{v} IN {s}."),
            },
            SceneSpec {
                label: format!("ACT 2: {t}"),
                prompt_text: "One".into(),
                fallback: format!("WATCH FOR {t}."),
            },
            SceneSpec {
                label: format!("ACT 3: {a}"),
                prompt_text: "The".into(),
                fallback: format!("{a} CLOSES THE RUN."),
            },
        ],
    }
}

/// Phase 2 end-to-end verification (#82):
/// 1. Plan 10 cards from seed 0x4C48 ("RAINY LIGHTHOUSE"), pick a card with
///    titles masked on loop/setting/AI fit.
/// 2. Round-trip the selected card through QR payload -> 25x25 QR v2-L matrix
///    -> decoded payload -> Card, and verify tampered QR/CRC fails closed.
/// 3. Scaffold and verify the selected game via `game_maker` (static 6502 audit,
///    preflight, live 4/4 tokens, authored fallback and cancel).
pub fn verify_phase2(root: &Path, model_path: &Path, tok_path: &Path) -> Result<(), String> {
    let tok = Tokenizer::load(tok_path)?;
    let lex = Lexicon::new(&tok)?;
    let cr = Critics::new(&lex);
    let seed: u16 = 0x4C48;
    let prompt = "RAINY LIGHTHOUSE";
    let run = plan(&cr, seed, prompt);
    if run.cards.len() != 10 || run.cards.iter().any(|c| c.critics != 0x3F) {
        return Err("Idea Forge phase 2: not all 10 cards passed all 6 critics".into());
    }

    // Masked-title selection: pick the first card with all 6 critics passing and
    // a language/mystery/cozy/rpg loop that maps cleanly onto the stock runtime.
    let pick_idx = run
        .cards
        .iter()
        .position(|c| {
            let g = GENRES[c.genre as usize].name;
            matches!(g, "MYSTERY" | "COZY" | "RPG")
        })
        .unwrap_or(0);
    let picked = run.cards[pick_idx];

    // Round-trip: Card -> QR payload -> 25x25 QR matrix -> decoded payload -> Card.
    let payload = encode_card_payload(seed, &picked);
    let matrix = encode_qr_v2(&payload)?;
    let decoded_payload = decode_qr_v2(&matrix)?;
    if decoded_payload != payload {
        return Err(format!(
            "QR v2-L matrix round-trip mismatch: '{decoded_payload}' != '{payload}'"
        ));
    }
    let (dec_seed, dec_card) = decode_card_payload(&decoded_payload)?;
    if dec_seed != seed || dec_card.bytes() != picked.bytes() {
        return Err("decoded QR card does not match selected Idea Forge card".into());
    }

    // Negative control: flip 1 module in the QR data region -> RS EC must reject.
    let mut bad_matrix = matrix;
    bad_matrix[24][24] = !bad_matrix[24][24];
    if decode_qr_v2(&bad_matrix).is_ok() {
        return Err("tampered QR matrix was not rejected by Reed-Solomon EC".into());
    }
    // Negative control: corrupt 1 hex nibble in payload -> CRC-16 must reject.
    let mut bad_payload = payload.clone();
    bad_payload.pop();
    bad_payload.push(if payload.ends_with('0') { '1' } else { '0' });
    if decode_card_payload(&bad_payload).is_ok() {
        return Err("tampered QR card payload was not rejected by CRC-16".into());
    }

    // 6502 SXROM on-cartridge QR renderer + optical pixel decode from 256x240 RGB24 frame!
    let qr_rom_sha = verify_6502_qr_optical_roundtrip(&matrix, &payload)?;

    // Build the selected card into a real playable SXROM cartridge via game_maker!
    let spec = card_to_game_spec(&lex, &dec_card);
    let work = RunDirectory::create(&std::env::temp_dir())?;
    let src_dir = work.0.join("src");
    let out_dir = work.0.join("out");
    game_maker::scaffold_game(&spec, &src_dir, Some(&tok), true)?;
    let rep = game_maker::verify_game(&src_dir, root, model_path, tok_path, &out_dir, None);
    if !rep.ok {
        return Err(format!(
            "Idea Forge phase 2 built game failed at stage '{}': {}",
            rep.stage, rep.diagnostics
        ));
    }

    let matrix_flat: Vec<u8> = matrix
        .iter()
        .flatten()
        .map(|&b| u8::from(b))
        .collect();
    let _receipt = json!({
        "schema": "tokens4nes.idea-forge-phase2.v1",
        "seed": format!("0x{seed:04X}"),
        "prompt": prompt,
        "selected_slot": pick_idx + 1,
        "title": spec.title,
        "subtitle": spec.subtitle,
        "qr_payload": payload,
        "qr_matrix_sha256": sha256_hex(&matrix_flat),
        "rom_sha256": rep.rom_sha256,
        "live_tokens": rep.live_tokens,
        "worst_nmi_cycles": rep.worst_nmi_cyc
    });

    println!(
        "  [PASS] Idea Forge phase 2 (#82): slot {}/10 '{}' ({}) -> 6502 QR SXROM {} optical pixel decode OK -> built SXROM {} ({} live tokens, worst NMI {} cyc)",
        pick_idx + 1,
        spec.title,
        spec.subtitle,
        &qr_rom_sha[..16],
        rep.rom_sha256.as_deref().unwrap_or("?")
            .get(..16)
            .unwrap_or("?"),
        rep.live_tokens,
        rep.worst_nmi_cyc
    );
    Ok(())
}

/// Compile `examples/qr_card/rom.s` with the packed 25x25 QR bitmap, render it
/// on the 6502 to the 2C02 PPU, sample the 256x240 RGB24 NES screen pixels
/// optically, verify the white quiet zone, and decode back to `expected_payload`.
fn verify_6502_qr_optical_roundtrip(
    matrix: &[[bool; QR_SIZE]; QR_SIZE],
    expected_payload: &str,
) -> Result<String, String> {
    let work = RunDirectory::create(&std::env::temp_dir())?;
    fs::write(work.0.join("sxrom.cfg"), SXROM_CFG).map_err(|e| e.to_string())?;
    fs::write(work.0.join("rom.s"), QR_ROM_S).map_err(|e| e.to_string())?;
    fs::write(work.0.join("qr_6502.inc"), QR_6502_INC).map_err(|e| e.to_string())?;

    let mut inc = String::from("qr_rows:\n");
    for row in matrix {
        let mut packed = [0u8; 4];
        for (c, &dark) in row.iter().enumerate() {
            if dark {
                packed[c / 8] |= 0x80 >> (c % 8);
            }
        }
        let _ = writeln!(
            inc,
            "    .byte ${:02X}, ${:02X}, ${:02X}, ${:02X}",
            packed[0], packed[1], packed[2], packed[3]
        );
    }
    fs::write(work.0.join("qr_data.inc"), inc).map_err(|e| e.to_string())?;

    let obj = work.0.join("qr.o");
    let nes = work.0.join("qr.nes");
    let map = work.0.join("qr.map");
    let ca = Command::new("ca65")
        .args(["--cpu", "6502", "-I"])
        .arg(&work.0)
        .arg("-o")
        .arg(&obj)
        .arg(work.0.join("rom.s"))
        .output()
        .map_err(|e| format!("ca65: {e}"))?;
    if !ca.status.success() {
        return Err(format!("ca65 (qr_card) failed:\n{}", String::from_utf8_lossy(&ca.stderr)));
    }
    let ld = Command::new("ld65")
        .arg("-C")
        .arg(work.0.join("sxrom.cfg"))
        .arg("-m")
        .arg(&map)
        .arg("-o")
        .arg(&nes)
        .arg(&obj)
        .output()
        .map_err(|e| format!("ld65: {e}"))?;
    if !ld.status.success() {
        return Err(format!("ld65 (qr_card) failed:\n{}", String::from_utf8_lossy(&ld.stderr)));
    }

    let rom = fs::read(&nes).map_err(|e| e.to_string())?;
    let sha = sha256_hex(&rom);
    let mut pad = PadSession::open(&rom)?;
    pad.advance(0, 8)?;
    let rgb = pad.pixels();

    // Sample quiet-zone pixel at (col=1, row=1) -> must be bright white (> 200).
    let q_off = (12 * 256 + 12) * 3;
    if rgb[q_off] < 200 || rgb[q_off + 1] < 200 || rgb[q_off + 2] < 200 {
        return Err(format!(
            "6502 QR quiet zone is not white: RGB=({},{},{})",
            rgb[q_off], rgb[q_off + 1], rgb[q_off + 2]
        ));
    }

    // Optically sample all 25x25 modules from the rendered 256x240 RGB24 NES screen
    // (QR is drawn at rows 2..26, cols 3..27, 8x8 pixels per module).
    let mut scanned = [[false; QR_SIZE]; QR_SIZE];
    for (r, row_out) in scanned.iter_mut().enumerate() {
        let py = (r + 2) * 8 + 4;
        for (c, cell) in row_out.iter_mut().enumerate() {
            let px = (c + 3) * 8 + 4;
            let off = (py * 256 + px) * 3;
            let luma = (u16::from(rgb[off]) + u16::from(rgb[off + 1]) + u16::from(rgb[off + 2])) / 3;
            *cell = luma < 128;
        }
    }

    let optical_payload = decode_qr_v2(&scanned)?;
    if optical_payload != expected_payload {
        return Err(format!(
            "6502 rendered QR optical decode mismatch: '{optical_payload}' != '{expected_payload}'"
        ));
    }
    Ok(sha)
}
