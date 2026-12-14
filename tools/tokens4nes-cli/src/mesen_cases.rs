//! Every MesenCE case's inputs, adaptive waits, observations and verdicts.
//!
//! Each function here replaces one former per-test Lua script and keeps its exact
//! frames, addresses, values, exit codes and receipt messages. The emulator is reached
//! only through [`Emu`], so the same logic drives MesenCE (via the one generic driver)
//! and the scripted fake used by the unit tests at the end of this file.
//!
//! Conventions kept from the scripts: `frame` counts completed frames; a write event
//! carries the frame count at the moment of the write; a pad mask chosen at the end of
//! frame `f` is what the game reads while emulating frame `f + 1`.

use crate::mesen_link::{button, Emu, Mem, WriteEvent};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;

/// Which former script a case reproduces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Script {
    Verify,
    Midnight,
    StockEditor,
    StoryCards,
    Witness,
    Roof,
    Painter,
    Museum,
    Comet,
    Guide,
    Studio,
    Music,
    Producer,
    Scenarios,
    Imagine,
    Booth,
    GameComponents,
    PackedHead,
    Gallery,
}

/// The values the old scripts received through `TOKENS4NES_*` variables.
pub struct Case {
    pub mode: String,
    pub expect: PathBuf,
    pub input: Option<PathBuf>,
    pub max_frames: u32,
    pub cap_dir: Option<PathBuf>,
    pub cap_pfx: String,
    /// Private directory for screenshots that are compared but not kept.
    pub scratch: PathBuf,
    pub midnight: Option<MidnightExpect>,
}

/// Midnight Signal expectations (formerly `TOKENS4NES_EXPECT_*`).
pub struct MidnightExpect {
    pub ending: i32,
    pub tokens: i32,
    pub crc: u16,
    pub text: String,
    pub amber: bool,
    pub cancel: bool,
    pub trace: Option<PathBuf>,
    /// Oracle answer text the listen screen must show once a token has arrived.
    pub fragment: String,
}

/// Exit code and receipt text, exactly as the old script would have written them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub code: i32,
    pub receipt: String,
}

type Outcome = Result<Verdict, String>;

fn done(code: i32, msg: impl AsRef<str>) -> Outcome {
    Ok(Verdict { code, receipt: format!("{}\n", msg.as_ref()) })
}

/// Byte at `addr` inside a write event's snapshot of `ranges`.
fn at(e: &WriteEvent, ranges: &[(u16, u16)], addr: u16) -> u8 {
    let mut offset = 0usize;
    for &(start, len) in ranges {
        if addr >= start && u32::from(addr) < u32::from(start) + u32::from(len) {
            return e.snap[offset + usize::from(addr - start)];
        }
        offset += usize::from(len);
    }
    panic!("address {addr:04X} outside the watch snapshot");
}

fn word(e: &WriteEvent, ranges: &[(u16, u16)], lo: u16, hi: u16) -> u16 {
    u16::from(at(e, ranges, lo)) | u16::from(at(e, ranges, hi)) << 8
}

fn contains(haystack: &str, needle: &str) -> bool {
    haystack.contains(needle)
}

fn keys(name: &str) -> u8 {
    button(name)
}

/// Run one case against an emulator.
pub fn run(script: Script, emu: &mut dyn Emu, case: &Case) -> Outcome {
    match script {
        Script::Verify => verify(emu, case),
        Script::Midnight => midnight(emu, case),
        Script::StockEditor => stock_editor(emu, case),
        Script::StoryCards => story_cards(emu, case),
        Script::Witness => witness(emu, case),
        Script::Roof => roof(emu, case),
        Script::Painter => painter(emu, case),
        Script::Museum => museum(emu, case),
        Script::Comet => comet(emu, case),
        Script::Guide => guide(emu, case),
        Script::Studio => studio(emu, case),
        Script::Music => music(emu, case),
        Script::Producer => producer(emu, case),
        Script::Scenarios => scenarios(emu, case),
        Script::Imagine => imagine(emu, case),
        Script::Booth => booth(emu, case),
        Script::GameComponents => game_components(emu, case),
        Script::PackedHead => packed_head(emu, case),
        Script::Gallery => gallery(emu, case),
    }
}

// ---------------------------------------------------------------------------
// Stock cartridge: token-only, controller and kit modes (formerly mesen_verify.lua)
// ---------------------------------------------------------------------------

/// Zero-page bytes read inside every diagnostic write ($4F).
const DIAG: &[(u16, u16)] = &[(0x35, 0x1D)];

struct Expected {
    pos: u64,
    id: u64,
    crc: u64,
}

struct Observed {
    pos: u8,
    id: u16,
    crc: u16,
    sat: u16,
    selftest: u8,
    frame: u32,
}

#[derive(Default)]
struct VerifyState {
    frame: u32,
    matched: usize,
    tokens: Vec<Observed>,
    phase: i32,
    term_before: i64,
    inspector: i64,
    term_after: i64,
    amber: bool,
    captures: Vec<String>,
}

impl VerifyState {
    fn receipt(&self, mode: &str, verdict: &str, reason: &str) -> String {
        if mode.starts_with("kit-") {
            let mut out = format!("kit-observation-v1\n{mode}\n{verdict}\n{reason}\n{}\n{}\n", self.frame, self.matched);
            for t in &self.tokens {
                out.push_str(&format!("{} {} {:04X} {} {}\n", t.pos, t.id, t.crc, t.selftest, t.sat));
            }
            return out;
        }
        let escape = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let tokens: Vec<_> = self.tokens.iter().map(|t| format!(
            "{{\"pos\":{},\"id\":{},\"crc\":\"0x{:04X}\",\"sat\":{},\"selftest\":{},\"frame\":{}}}",
            t.pos, t.id, t.crc, t.sat, t.selftest, t.frame)).collect();
        let captures: Vec<_> = self.captures.iter().map(|c| format!("\"{}\"", escape(c))).collect();
        format!(
            "{{\n  \"emulator\": \"MesenCE 2.2.1\",\n  \"mode\": \"{mode}\",\n  \"verdict\": \"{verdict}\",\n  \"reason\": \"{}\",\n  \"frames\": {},\n  \"matched_tokens\": {},\n  \"controller_phase\": {},\n  \"frame_terminal_before\": {},\n  \"frame_inspector\": {},\n  \"frame_terminal_after\": {},\n  \"saw_amber_palette\": {},\n  \"captures\": [{}],\n  \"tokens\": [{}]\n}}\n",
            escape(reason), self.frame, self.matched, self.phase, self.term_before, self.inspector,
            self.term_after, self.amber, captures.join(", "), tokens.join(", "))
    }
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn hex_number(s: &str) -> Option<u64> {
    let digits = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    // Over-long values cannot match a 16-bit CRC or an 8-bit mask; saturate.
    Some(u64::from_str_radix(digits, 16).unwrap_or(u64::MAX))
}

fn decimal(s: &str) -> u64 {
    s.parse().unwrap_or(u64::MAX)
}

/// Parse a verifier pad plan. `Err` carries the exit-2 receipt reason.
pub fn parse_pad_plan(text: &str) -> Result<BTreeMap<u32, u8>, String> {
    let mut events = BTreeMap::new();
    let (mut previous, mut press, mut release) = (-1i64, false, false);
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let fields: Vec<_> = trimmed.split_whitespace().collect();
        let parsed = match fields.as_slice() {
            [frame, mask] if is_digits(frame) => hex_number(mask).map(|m| (decimal(frame), m)),
            _ => None,
        };
        let Some((frame, mask)) = parsed else {
            return Err(format!("malformed pad event at line {}: {trimmed}", index + 1));
        };
        if mask > 0xFF || frame as i64 <= previous || frame > u64::from(u32::MAX) {
            return Err(format!("invalid frame order or mask at line {}", index + 1));
        }
        previous = frame as i64;
        events.insert(frame as u32, mask as u8);
        if mask != 0 {
            press = true;
        } else if press {
            release = true;
        }
    }
    if !press || !release {
        return Err("controller mode pad plan must contain at least one press and release event".into());
    }
    Ok(events)
}

fn verify(emu: &mut dyn Emu, case: &Case) -> Outcome {
    let mode = case.mode.as_str();
    let mut st = VerifyState { term_before: -1, inspector: -1, term_after: -1, ..Default::default() };
    macro_rules! fail {
        ($code:expr, $($msg:tt)+) => {{
            let msg = format!($($msg)+);
            return Ok(Verdict { code: $code, receipt: st.receipt(mode, "fail", &msg) });
        }};
    }
    let kit = matches!(mode, "kit-live" | "kit-cancel" | "kit-authored");
    if mode != "token-only" && mode != "controller" && !kit {
        fail!(2, "invalid TOKENS4NES_MODE '{mode}' (expected token-only or controller)");
    }
    let mut expected = Vec::new();
    let mut screen: Option<String> = None;
    let Ok(text) = fs::read_to_string(&case.expect) else {
        fail!(2, "cannot open TOKENS4NES_EXPECT_FILE: {}", case.expect.display());
    };
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if kit && let Some(rest) = trimmed.strip_prefix("#screen ") {
            screen = Some(rest.to_string());
        }
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let fields: Vec<_> = trimmed.split_whitespace().collect();
        let row = match fields.as_slice() {
            [p, id, crc] if is_digits(p) && is_digits(id) => hex_number(crc)
                .map(|crc| Expected { pos: decimal(p), id: decimal(id), crc }),
            _ => None,
        };
        let Some(row) = row else {
            fail!(2, "malformed expected tuple at line {}: {trimmed}", index + 1);
        };
        expected.push(row);
    }
    if (expected.is_empty() && mode != "kit-cancel" && mode != "kit-authored") || (kit && screen.is_none()) {
        fail!(2, "expected tuple file contains 0 rows: {}", case.expect.display());
    }
    let mut pads = BTreeMap::new();
    if mode == "controller" || kit {
        let Some(input) = &case.input else {
            fail!(2, "controller mode requires TOKENS4NES_INPUT_FILE");
        };
        let Ok(text) = fs::read_to_string(input) else {
            fail!(2, "controller mode cannot open TOKENS4NES_INPUT_FILE: {}", input.display());
        };
        match parse_pad_plan(&text) {
            Ok(plan) => pads = plan,
            Err(reason) => fail!(2, "{reason}"),
        }
    }
    let total = expected.len();
    emu.watch(0x4F, DIAG)?;
    let (mut busy, mut cancel) = (false, false);
    let mut pending: Option<(u32, &str)> = None;
    let (mut png_before, mut png_inspector): (Option<Vec<u8>>, Option<Vec<u8>>) = (None, None);
    let mut drain: i64 = -1;
    let capture = |emu: &mut dyn Emu, st: &mut VerifyState, tag: &str| -> Result<Option<Vec<u8>>, String> {
        let name = format!("{}_{tag}.png", case.cap_pfx);
        let path = case.cap_dir.as_ref().map(|d| d.join(&name)).unwrap_or_else(|| case.scratch.join(&name));
        let png = emu.shot(&path)?;
        if png.is_some() && case.cap_dir.is_some() {
            st.captures.push(path.display().to_string());
        }
        Ok(png)
    };
    loop {
        for e in emu.advance(1)? {
            match e.value {
                0x80 => {
                    let token = Observed {
                        pos: at(&e, DIAG, 0x42),
                        id: word(&e, DIAG, 0x4E, 0x50),
                        crc: word(&e, DIAG, 0x35, 0x36),
                        sat: word(&e, DIAG, 0x39, 0x3A),
                        selftest: at(&e, DIAG, 0x51),
                        frame: st.frame,
                    };
                    let (pos, id, crc, sat, selftest) = (token.pos, token.id, token.crc, token.sat, token.selftest);
                    st.tokens.push(token);
                    if selftest != 1 {
                        fail!(3, "cold-boot self-test failed (selftest={selftest})");
                    }
                    if sat != 0 {
                        fail!(3, "non-zero residual saturation ({sat}) at pos={pos}");
                    }
                    st.matched += 1;
                    let Some(exp) = expected.get(st.matched - 1) else {
                        fail!(3, "unexpected extra token #{} (pos={pos} id={id})", st.matched);
                    };
                    if u64::from(pos) != exp.pos || u64::from(id) != exp.id || u64::from(crc) != exp.crc {
                        fail!(3, "tuple mismatch at row #{}: got (pos={pos} id={id} crc=0x{crc:04X}) != exp (pos={} id={} crc=0x{:04X})",
                            st.matched, exp.pos, exp.id, exp.crc);
                    }
                }
                0xFF => {
                    if st.matched < total {
                        fail!(4, "premature end marker ($FF) after {}/{total} tuples", st.matched);
                    } else if mode == "controller" && st.phase < 3 {
                        fail!(5, "controller verdict failed at $FF: phase={} (expected Terminal->Inspector->Terminal)", st.phase);
                    }
                }
                _ => continue,
            }
            // check_ready_to_pass
            if st.matched >= total {
                if mode == "token-only" {
                    return Ok(Verdict { code: 0, receipt: st.receipt(mode, "pass", "all expected tuples matched") });
                } else if mode == "controller" && st.phase == 3 && drain < 0 {
                    drain = i64::from(st.frame) + 12;
                }
            }
        }
        st.frame += 1;
        let frame = st.frame;
        if let Some(&mask) = pads.get(&frame) {
            emu.pad(mask)?;
        }
        if kit {
            let state = emu.cpu(0xA0)?;
            busy |= state == 2;
            cancel |= busy && state == 5;
            if frame >= case.max_frames {
                if emu.cpu(0x51)? != 1 || st.matched != total {
                    fail!(3, "kit self-test or expected token count failed");
                }
                if (mode == "kit-cancel" && !cancel) || (mode == "kit-authored" && busy) {
                    fail!(5, "kit runtime lifecycle differed from requested route");
                }
                let screen = screen.as_deref().unwrap_or_default();
                if !contains(&emu.ppu_text(0x2000, 960)?, screen) {
                    fail!(5, "kit screen missing: {screen}");
                }
                let reason = format!("controller route and expected screen: {screen}");
                return Ok(Verdict { code: 0, receipt: st.receipt(mode, "pass", &reason) });
            }
            continue;
        }
        if mode == "controller" {
            if let Some((due, tag)) = pending
                && frame >= due
            {
                let png = capture(emu, &mut st, tag)?;
                match tag {
                    "terminal_before" => png_before = png,
                    "inspector" => png_inspector = png,
                    _ => {}
                }
                pending = None;
            }
            if emu.cpu(0x51)? == 1 {
                let view = emu.cpu(0x88)?;
                let nt2 = emu.state("ppu.tmpVideoRamAddr")?.map(|v| (v >> 10) & 3 == 2);
                let pal1 = match emu.state("ppu.paletteRam1")? {
                    Some(v) => v,
                    None => i64::from(emu.read(Mem::Palette, 1)?),
                };
                if pal1 == 0x17 || emu.cpu(0x87)? == 1 {
                    st.amber = true;
                }
                let terminal = view == 0 && nt2 != Some(true);
                let inspector = view == 1 && nt2 != Some(false);
                if st.phase == 0 && terminal && frame >= 210 {
                    st.phase = 1;
                    st.term_before = i64::from(frame);
                    pending = Some((frame + 4, "terminal_before"));
                } else if st.phase == 1 && inspector {
                    st.phase = 2;
                    st.inspector = i64::from(frame);
                    pending = Some((frame + 10, "inspector"));
                } else if st.phase == 2 && terminal && i64::from(frame) >= st.inspector + 12 {
                    st.phase = 3;
                    st.term_after = i64::from(frame);
                    if st.matched >= total && drain < 0 {
                        drain = i64::from(frame) + 12;
                    }
                }
            }
            if drain > 0 && i64::from(frame) >= drain {
                let after = capture(emu, &mut st, "terminal")?;
                if png_before.is_some() && png_inspector.is_some() && png_inspector == png_before {
                    fail!(5, "controller verdict failed: Inspector framebuffer identical to Terminal framebuffer");
                }
                if png_inspector.is_some() && after.is_some() && after == png_inspector {
                    fail!(5, "controller verdict failed: post-Select Terminal framebuffer identical to Inspector");
                }
                let reason = "all expected tuples and visible Terminal->Inspector->Terminal PPU transition verified";
                return Ok(Verdict { code: 0, receipt: st.receipt(mode, "pass", reason) });
            }
        }
        if frame >= case.max_frames {
            if mode == "controller" && st.matched >= total && st.phase < 3 {
                fail!(5, "controller verdict failed after {frame} frames: matched {}/{total} tokens but never observed Terminal->Inspector->Terminal (phase={})",
                    st.matched, st.phase);
            }
            fail!(6, "timeout after {frame} frames (matched {}/{total} tuples, phase={})", st.matched, st.phase);
        }
    }
}

// ---------------------------------------------------------------------------
// Midnight Signal (formerly mesen_midnight.lua)
// ---------------------------------------------------------------------------

/// Diagnostic bytes plus the game state the receipt reports.
const MIDNIGHT: &[(u16, u16)] = &[(0x35, 0x1D), (0xB0, 0x0A)];

#[derive(Default)]
struct MidnightState {
    frame: u32,
    tokens: i32,
    last_crc: u16,
    title: i64,
    act1: i64,
    listen: i64,
    tok: i64,
    visible: i64,
    cancel: i64,
    act2: i64,
    end: i64,
    amber: bool,
}

impl MidnightState {
    fn receipt(&self, status: &str, reason: &str, gs: u8, ending: u8, cancelled: u8) -> String {
        format!(
            "{{\"status\":\"{status}\",\"reason\":\"{}\",\"frames\":{},\"tokens\":{},\"last_crc\":\"0x{:04X}\",\"first_title_frame\":{},\"first_act1_frame\":{},\"first_listen_frame\":{},\"first_tok_frame\":{},\"first_visible_frame\":{},\"first_cancel_frame\":{},\"first_act2_frame\":{},\"first_end_frame\":{},\"saw_amber\":{},\"game_state\":{gs},\"game_ending\":{ending},\"cancelled\":{cancelled}}}\n",
            reason.replace('"', "'"), self.frame, self.tokens, self.last_crc, self.title, self.act1, self.listen,
            self.tok, self.visible, self.cancel, self.act2, self.end, self.amber)
    }
}

fn nt0_ascii(emu: &mut dyn Emu) -> Result<String, String> {
    Ok(emu.bytes(Mem::Ppu, 0x2000, 960)?.into_iter()
        .map(|b| if (32..=126).contains(&b) { char::from(b) } else { ' ' }).collect())
}

/// A kana string must fit on one title-safe row (columns 2 through 29).
fn contains_safe_tiles(emu: &mut dyn Emu, hex: &str) -> Result<bool, String> {
    if hex.is_empty() || !hex.len().is_multiple_of(2) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(false);
    }
    let wanted: Vec<u8> = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
    for row in 2..=27u16 {
        let tiles = emu.bytes(Mem::Ppu, 0x2000 + row * 32 + 2, 28)?;
        if tiles.windows(wanted.len()).any(|w| w == wanted.as_slice()) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn midnight(emu: &mut dyn Emu, case: &Case) -> Outcome {
    let exp = case.midnight.as_ref().ok_or("midnight case without expectations")?;
    let mut st = MidnightState { title: -1, act1: -1, listen: -1, tok: -1, visible: -1, cancel: -1, act2: -1, end: -1, ..Default::default() };
    macro_rules! fail_now {
        ($code:expr, $($msg:tt)+) => {{
            let msg = format!($($msg)+);
            let (gs, ending, cancelled) = (emu.cpu(0xB0)?, emu.cpu(0xB3)?, emu.cpu(0xB9)?);
            return Ok(Verdict { code: $code, receipt: st.receipt("fail", &msg, gs, ending, cancelled) });
        }};
    }
    let mut trace: Vec<Option<(u64, u64, u64)>> = Vec::new();
    if let Some(path) = &exp.trace {
        let text = fs::read_to_string(path).map_err(|e| format!("answer trace {}: {e}", path.display()))?;
        for row in text.lines() {
            let fields: Vec<_> = row.split(' ').collect();
            trace.push(match fields.as_slice() {
                [p, i, c] if is_digits(p) && is_digits(i) && is_digits(c) => Some((decimal(p), decimal(i), decimal(c))),
                _ => None,
            });
        }
    }
    let Some(input) = &case.input else { fail_now!(2, "missing TOKENS4NES_INPUT_FILE") };
    let Ok(text) = fs::read_to_string(input) else {
        fail_now!(2, "cannot open pad file: {}", input.display());
    };
    let mut pads = HashMap::new();
    for line in text.lines() {
        let s = line.trim();
        if s.is_empty() || s.starts_with('#') {
            continue;
        }
        let fields: Vec<_> = s.split_whitespace().collect();
        let row = match fields.as_slice() {
            [f, m] if is_digits(f) && m.starts_with("0x") => hex_number(m).map(|m| (decimal(f), m)),
            _ => None,
        };
        let Some((frame, mask)) = row else { fail_now!(2, "malformed pad row: {s}") };
        pads.insert(frame, mask);
    }
    if pads.is_empty() {
        fail_now!(2, "empty pad plan");
    }
    emu.watch(0x4F, MIDNIGHT)?;
    let shot = |emu: &mut dyn Emu, tag: &str| -> Result<(), String> {
        if let Some(dir) = &case.cap_dir {
            emu.shot(&dir.join(format!("{}_{tag}.png", case.cap_pfx)))?;
        }
        Ok(())
    };
    let (mut cap_title, mut cap_act1, mut cap_listen, mut cap_end) = (false, false, false, false);
    loop {
        for e in emu.advance(1)? {
            if e.value != 0x80 {
                continue;
            }
            let fail = |st: &MidnightState, code: i32, msg: String| Verdict {
                code,
                receipt: st.receipt("fail", &msg, at(&e, MIDNIGHT, 0xB0), at(&e, MIDNIGHT, 0xB3), at(&e, MIDNIGHT, 0xB9)),
            };
            if at(&e, MIDNIGHT, 0x51) != 1 {
                return Ok(fail(&st, 3, "selftest != 1 on token emit".into()));
            }
            let sat = word(&e, MIDNIGHT, 0x39, 0x3A);
            if sat != 0 {
                return Ok(fail(&st, 3, format!("non-zero residual saturation: {sat}")));
            }
            st.tokens += 1;
            if st.tok < 0 {
                st.tok = i64::from(st.frame);
            }
            st.last_crc = word(&e, MIDNIGHT, 0x35, 0x36);
            let id = word(&e, MIDNIGHT, 0x4E, 0x50);
            let pos = at(&e, MIDNIGHT, 0x42);
            let row = trace.get(st.tokens as usize - 1).copied().flatten();
            if row != Some((u64::from(pos), u64::from(id), u64::from(st.last_crc))) {
                return Ok(fail(&st, 3, format!("unexpected position, token or CRC at emission {}", st.tokens)));
            }
        }
        st.frame += 1;
        let frame = st.frame;
        if let Some(&mask) = pads.get(&u64::from(frame)) {
            emu.pad(mask as u8)?;
        }
        if emu.cpu(0x51)? == 1 {
            let gs = emu.cpu(0xB0)?;
            if emu.state("ppu.paletteRam1")? == Some(0x17) || emu.cpu(0x87)? == 1 {
                st.amber = true;
            }
            let f = i64::from(frame);
            if gs == 0 && st.title < 0 && emu.cpu(0x80)? >= 2 {
                st.title = f;
            } else if gs == 1 && st.act1 < 0 {
                st.act1 = f;
            } else if gs == 2 && st.listen < 0 {
                st.listen = f;
            } else if gs == 3 && st.act2 < 0 {
                st.act2 = f;
            } else if gs == 4 && st.end < 0 {
                st.end = f;
            }
            if st.tok >= 0 && st.visible < 0 && gs == 2 && !exp.fragment.is_empty() && contains(&nt0_ascii(emu)?, &exp.fragment) {
                st.visible = f;
            }
            if emu.cpu(0xB9)? == 1 && st.cancel < 0 {
                st.cancel = f;
            }
            if st.title > 0 && !cap_title && f >= st.title + 4 {
                cap_title = true;
                shot(emu, "title")?;
            }
            if st.act1 > 0 && !cap_act1 && f >= st.act1 + 4 {
                cap_act1 = true;
                shot(emu, "act1")?;
            }
            if st.listen > 0 && !cap_listen && f >= st.listen + 12 {
                cap_listen = true;
                shot(emu, "listen")?;
            }
            if st.end > 0 && !cap_end && f >= st.end + 6 {
                cap_end = true;
                shot(emu, "ending")?;
            }
        }
        if frame < case.max_frames {
            continue;
        }
        let selftest = emu.cpu(0x51)?;
        if selftest != 1 {
            fail_now!(3, "cold-boot selftest did not pass (st={selftest})");
        }
        if exp.amber && !st.amber {
            fail_now!(5, "expected Amber palette ($17) not observed");
        }
        if exp.cancel {
            if emu.cpu(0xB9)? != 1 {
                fail_now!(5, "expected B-cancel flag ($B9==1) not set");
            }
            if st.tokens != 0 {
                fail_now!(5, "stale tokens emitted after B-cancel: {}", st.tokens);
            }
        }
        if exp.tokens > 0 && st.visible < 0 {
            fail_now!(4, "first generated fragment {:?} missing on listen screen", exp.fragment);
        }
        if exp.tokens >= 0 && st.tokens != exp.tokens {
            fail_now!(3, "token count mismatch: got {} expected {}", st.tokens, exp.tokens);
        }
        if exp.crc > 0 && st.last_crc != exp.crc {
            fail_now!(3, "final CRC mismatch: got 0x{:04X} expected 0x{:04X}", st.last_crc, exp.crc);
        }
        if exp.ending >= 0 {
            let (gs, ending) = (emu.cpu(0xB0)?, emu.cpu(0xB3)?);
            if gs != 4 || i32::from(ending) != exp.ending {
                fail_now!(4, "ending mismatch: gs={gs} ending={ending} expected gs=4 ending={}", exp.ending);
            }
        }
        if let Some(hex) = exp.text.strip_prefix("tiles:") {
            if !contains_safe_tiles(emu, hex)? {
                fail_now!(4, "required kana absent from title-safe rows");
            }
            // Independently sampled rows of the two ending glyphs, Mi and Shi.
            // Each uses both bitplanes of the currently displayed pattern table.
            let glyphs: [(u16, [u8; 8]); 2] = [(0x9F, [60, 0, 56, 0, 0, 126, 0, 0]), (0x8B, [96, 16, 96, 2, 4, 24, 96, 0])];
            for (tile, rows) in glyphs {
                for byte in 0..16u16 {
                    if emu.ppu(tile * 16 + byte)? != rows[usize::from(byte % 8)] {
                        fail_now!(4, "wrong kana glyph pattern in PPU");
                    }
                }
            }
        } else if !exp.text.is_empty() && !contains(&nt0_ascii(emu)?, &exp.text) {
            fail_now!(4, "expected rendered NT0 text not found: {}", exp.text);
        }
        let (gs, ending, cancelled) = (emu.cpu(0xB0)?, emu.cpu(0xB3)?, emu.cpu(0xB9)?);
        let msg = format!("verified gs={gs} end={ending} toks={} crc=0x{:04X}", st.tokens, st.last_crc);
        return Ok(Verdict { code: 0, receipt: st.receipt("pass", &msg, gs, ending, cancelled) });
    }
}

// ---------------------------------------------------------------------------
// Stock prompt editor (formerly mesen_stock_editor.lua)
// ---------------------------------------------------------------------------

const EDITOR: &[(u16, u16)] = &[(0x35, 0x1D), (0x67D0, 0x201)];

struct EditorCase {
    prompt: String,
    ids: String,
    token: u64,
    crc: u64,
    visible: String,
}

fn stock_editor(emu: &mut dyn Emu, case: &Case) -> Outcome {
    let text = fs::read_to_string(&case.expect).map_err(|e| format!("stock editor fixture: {e}"))?;
    let mut cases = Vec::new();
    for line in text.lines() {
        let fields: Vec<_> = line.splitn(5, '|').collect();
        let [prompt, ids, token, crc, visible] = fields.as_slice() else {
            return Err(format!("malformed stock editor fixture: {line}"));
        };
        if prompt.is_empty() || ids.is_empty() || ids.contains('|') || !is_digits(token) || !is_digits(crc) || visible.is_empty() {
            return Err(format!("malformed stock editor fixture: {line}"));
        }
        cases.push(EditorCase { prompt: prompt.to_string(), ids: ids.to_string(), token: decimal(token),
            crc: decimal(crc), visible: visible.to_string() });
    }
    let moves: [&[&str]; 3] = [&["a"], &["right", "a"], &["up", "right", "right", "right", "a"]];
    let (mut frame, mut step, mut next_frame, mut press_frame) = (0u32, 0usize, 0u32, 0u32);
    let (mut phase, mut index) = ("boot", 0usize);
    let (mut submitted, mut cancelled, mut typed, mut first_token) = (0u32, 0u32, 0u32, false);
    let mut receipts: Vec<String> = Vec::new();
    let finish = |code: i32, reason: String, receipts: &[String]| -> Outcome {
        Ok(Verdict { code, receipt: format!("{reason}\n{}\n", receipts.join("\n")) })
    };
    emu.watch(0x4F, EDITOR)?;
    loop {
        for e in emu.advance(1)? {
            if e.value != 0x80 {
                continue;
            }
            if phase == "return" {
                return finish(4, "stale generated fragment after cancel".into(), &receipts);
            }
            if phase != "live" || first_token {
                continue;
            }
            let count = at(&e, EDITOR, 0x67D0);
            let ids: Vec<String> = (0..u16::from(count))
                .map(|i| word(&e, EDITOR, 0x67D1 + 2 * i, 0x67D2 + 2 * i).to_string()).collect();
            let c = &cases[index];
            if ids.join(" ") != c.ids {
                return finish(3, format!("prompt ID mismatch: {}", c.prompt), &receipts);
            }
            if u64::from(word(&e, EDITOR, 0x4E, 0x50)) != c.token || u64::from(word(&e, EDITOR, 0x35, 0x36)) != c.crc {
                return finish(3, format!("generated token mismatch: {}", c.prompt), &receipts);
            }
            first_token = true;
        }
        frame += 1;
        if frame > 18000 {
            return finish(6, format!("frame limit: {phase} case {}", index + 1), &receipts);
        }
        if frame == press_frame + 2 {
            emu.pad(0)?;
        }
        let mut tap = |emu: &mut dyn Emu, key: &str| -> Result<(), String> {
            press_frame = frame;
            emu.pad(keys(key))
        };
        if phase == "boot" && frame == 220 {
            tap(emu, "right")?;
            phase = "open";
        } else if phase == "open" && emu.ppu_text(0x20A2, 13)? == "PROMPT EDITOR" {
            phase = "type";
            next_frame = frame + 8;
        } else if phase == "type" && frame >= next_frame {
            if let Some(key) = moves[index].get(step) {
                tap(emu, key)?;
                step += 1;
                next_frame = frame + 8;
                if *key == "a" {
                    typed = frame;
                    phase = "feedback";
                }
            }
        } else if phase == "feedback" {
            let c = &cases[index];
            if emu.ppu_text(0x20E2, c.prompt.len())? == c.prompt {
                receipts.push(format!("{} type_to_visible={}", c.prompt, frame - typed));
                phase = "submit";
                next_frame = frame + 5;
            }
        } else if phase == "submit" && frame >= next_frame {
            tap(emu, "start")?;
            phase = "live";
            submitted = frame;
            first_token = false;
        } else if phase == "live" && first_token {
            let c = &cases[index];
            if emu.ppu_text(0x2082, c.visible.len())? == c.visible {
                if let Some(last) = receipts.last_mut() {
                    last.push_str(&format!(" send_to_fragment={}", frame - submitted));
                }
                tap(emu, "b")?;
                phase = "return";
                cancelled = frame;
            }
        } else if phase == "return" && emu.ppu_text(0x20A2, 13)? == "PROMPT EDITOR" {
            let c = &cases[index];
            if emu.ppu_text(0x20E2, c.prompt.len())? == c.prompt {
                if let Some(last) = receipts.last_mut() {
                    last.push_str(&format!(" cancel_to_draft={}", frame - cancelled));
                }
                if index + 1 == cases.len() {
                    return finish(0, "stock editor passed".into(), &receipts);
                }
                index += 1;
                step = 0;
                phase = "type";
                next_frame = frame + 8;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Story cards (formerly mesen_story_cards.lua)
// ---------------------------------------------------------------------------

const CARD: &[(u16, u16)] = &[(0x35, 0x1C)];

fn story_cards(emu: &mut dyn Emu, case: &Case) -> Outcome {
    let text = fs::read_to_string(&case.expect).map_err(|e| format!("story card fixture: {e}"))?;
    let mut lines = text.lines();
    let prompt = lines.next().ok_or("empty story card fixture")?.to_string();
    let (mut ids, mut crcs, mut recall) = (Vec::new(), Vec::new(), Vec::new());
    let (mut phrase, mut next) = (String::new(), None);
    let pair = |l: &str| -> Option<(u64, u64)> {
        let mut digits = l.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty());
        Some((decimal(digits.next()?), decimal(digits.next()?)))
    };
    for l in lines {
        if let Some(rest) = l.strip_prefix("TEXT") {
            phrase = rest.to_string();
        } else if let Some(rest) = l.strip_prefix("RECALL") {
            recall = rest.split_whitespace().map(decimal).collect();
        } else if let Some(rest) = l.strip_prefix("NEXT ") {
            next = pair(rest);
        } else {
            let (id, crc) = pair(l).ok_or_else(|| format!("malformed story card row: {l}"))?;
            ids.push(id);
            crcs.push(crc);
        }
    }
    let (next_id, next_crc) = next.ok_or("story card fixture without NEXT")?;
    let (mut frame, mut after, mut count, mut until) = (0u32, 0u32, 0usize, 0u32);
    let mut phase = "boot";
    let (mut submitted, mut cancelled, mut first, mut wait, mut menu, mut kept, mut ack) =
        (0u32, 0u32, 0u32, 0u32, 0u32, 0u32, None::<u32>);
    emu.watch(0x4F, CARD)?;
    let finish = |code: i32, why: &str, t: [u32; 7], ack: Option<u32>| -> Outcome {
        let [menu, first, submitted, wait, kept, cancelled, _] = t;
        let mut receipt = format!("{why}\n");
        if code == 0 {
            receipt.push_str(&format!(
                "boot choice to visible feedback {}, menu {}, submit to first token {}, submit to visible phrase {wait}, cancel to menu {} frames\n",
                i64::from(ack.unwrap_or(0)) - 220, i64::from(menu) - 220, i64::from(first) - i64::from(submitted),
                i64::from(kept) - i64::from(cancelled)));
        }
        Ok(Verdict { code, receipt })
    };
    loop {
        for e in emu.advance(1)? {
            if e.value != 0x80 {
                continue;
            }
            let (id, crc) = (u64::from(word(&e, CARD, 0x4E, 0x50)), u64::from(word(&e, CARD, 0x35, 0x36)));
            let times = [menu, first, submitted, wait, kept, cancelled, 0];
            if phase == "live" {
                count += 1;
                if count == 1 {
                    first = e.frame;
                }
                if ids.get(count - 1) != Some(&id) || crcs.get(count - 1) != Some(&crc) {
                    return finish(3, &format!("wrong generated card token {count}"), times, ack);
                }
            } else if phase == "resume" {
                let times = [menu, first, submitted, wait, kept, cancelled, 0];
                return if id != next_id || crc != next_crc {
                    finish(3, "wrong continuation", times, ack)
                } else {
                    finish(0, "postcard kept and continued", times, ack)
                };
            } else if phase == "cancel" || phase == "keep" {
                return finish(3, "late token after returning to cards", times, ack);
            }
        }
        frame += 1;
        let times = [menu, first, submitted, wait, kept, cancelled, 0];
        if frame == until {
            emu.pad(0)?;
        }
        if frame > 41000 {
            return finish(6, &format!("timeout in {phase}"), times, ack);
        }
        if phase == "menu" && ack.is_none() && emu.ppu_text(0x22C2, 13)? == "OPENING CARDS" {
            ack = Some(frame);
        }
        if frame < after {
            continue;
        }
        let current = phase;
        let mut tap = |emu: &mut dyn Emu, key: &str, step: &'static str| -> Result<(), String> {
            until = frame + 3;
            phase = step;
            after = frame + 9;
            emu.pad(keys(key))
        };
        if current == "boot" && frame == 220 {
            tap(emu, "left", "menu")?;
        } else if current == "menu" && emu.ppu_text(0x2082, 14)? == "TINY POSTCARDS" {
            menu = frame;
            if ack.is_none_or(|a| i64::from(a) - 220 > 3) {
                return finish(3, "missing immediate card feedback", [menu, first, submitted, wait, kept, cancelled, 0], ack);
            }
            if case.mode == "card-sea" { tap(emu, "right", "twist")? } else { tap(emu, "down", "untwist")? }
        } else if current == "twist" {
            tap(emu, "down", "untwist")?;
        } else if current == "untwist" && contains(&emu.ppu_text(0x21A2, 13)?, "fell") {
            tap(emu, "up", "choose")?;
        } else if current == "choose" && emu.ppu_text(0x21A2, prompt.len())? == prompt {
            tap(emu, "a", "editor")?;
        } else if current == "editor" && emu.ppu_text(0x20E2, prompt.len())? == prompt {
            tap(emu, "a", "edited")?;
        } else if current == "edited" && emu.ppu_text(0x20E2, prompt.len() + 1)? == format!("{prompt}a") {
            tap(emu, "left", "upkey")?;
        } else if current == "upkey" {
            tap(emu, "up", "erase")?;
        } else if current == "erase" {
            tap(emu, "a", "ready")?;
        } else if current == "ready" && emu.ppu_text(0x20E2, prompt.len() + 1)? == format!("{prompt} ") {
            tap(emu, "start", "live")?;
            submitted = frame;
        } else if current == "live" && count == ids.len() {
            let visible = emu.ppu_text(0x2082, 28)? + &emu.ppu_text(0x20A2, 28)?;
            if contains(&visible, &format!("{prompt}{phrase}")) {
                wait = frame - submitted;
                cancelled = frame;
                tap(emu, "left", "cancel")?;
            }
        } else if current == "cancel" && emu.ppu_text(0x2082, 14)? == "TINY POSTCARDS" {
            let times = [menu, first, submitted, wait, kept, cancelled, 0];
            if u64::from(emu.cpu(0x6FD0)?) != recall.len() as u64 {
                return finish(3, "wrong retained context length", times, ack);
            }
            for (i, &id) in recall.iter().enumerate() {
                let i = i as u16 + 1;
                if u64::from(emu.cpu_word(0x6FCF + 2 * i, 0x6FD0 + 2 * i)?) != id {
                    return finish(3, "wrong retained token", times, ack);
                }
            }
            kept = frame;
            tap(emu, "select", "keep")?;
        } else if current == "keep" && phrase.len() <= 28
            && emu.ppu_text(0x2282, 28)? == format!("{phrase}{}", " ".repeat(28 - phrase.len()))
        {
            tap(emu, "start", "resume")?;
        }
    }
}

// ---------------------------------------------------------------------------
// Fixed-route cartridges
// ---------------------------------------------------------------------------

/// Midnight Signal's station witness (formerly mesen_witness.lua).
fn witness(emu: &mut dyn Emu, case: &Case) -> Outcome {
    let mode = case.mode.as_str();
    let (japanese, retune, wrong) = (mode.contains("ja"), mode.contains("retune"), mode.contains("wrong"));
    let mut taps: HashMap<u32, &str> = [(210, "down"), (230, "a"), (270, "a"), (315, "a"), (345, "a"),
        (400, "b"), (455, "a"), (510, "a"), (560, "a")].into_iter().collect();
    taps.insert(if japanese { 250 } else { 480 }, "down");
    if retune {
        taps.insert(435, "right");
    }
    loop {
        emu.advance(1)?;
        let frame = emu.frame();
        let key = taps.get(&frame).or_else(|| taps.get(&(frame - 1)));
        emu.pad(key.map_or(0, |k| keys(k)))?;
        if frame != 610 {
            continue;
        }
        if emu.cpu(0xB0)? != 3 || emu.cpu(0x9D)? != 1 || emu.cpu(0x9C)? != if japanese { 2 } else { 1 } {
            return done(4, "incomplete two-call route");
        }
        let mut wanted: Vec<u8> = if japanese {
            vec![0x9F, 0xA6, 58, 32, 0x86, 0x8F, 32, 0x98, 32, 0x89, 0x83, 32, 0x99, 32, 0xAB, 0x8F, 0x8B, 0xB4]
        } else {
            b"MIRA: 3 TAPS CUED MY TAPE.".to_vec()
        };
        if retune {
            wanted.clear();
        }
        if wrong {
            wanted = b"UNRELATED STATION".to_vec();
        }
        wanted.resize(28, b' ');
        if emu.bytes(Mem::Ppu, 0x22C2, 28)? != wanted {
            return done(3, "witness mismatch");
        }
        return done(0, "station row exact");
    }
}

fn ppu_is(emu: &mut dyn Emu, addr: u16, text: &str) -> Result<bool, String> {
    Ok(emu.bytes(Mem::Ppu, addr, text.len())? == text.as_bytes())
}

/// Tin Roof Rally title, hands-off match and restart (formerly mesen_roof.lua).
fn roof(emu: &mut dyn Emu, case: &Case) -> Outcome {
    let text = fs::read_to_string(&case.expect).map_err(|e| format!("roof fixture: {e}"))?;
    let outcome = text.lines().next().ok_or("empty roof fixture")?.to_string();
    let mut phase = "title";
    loop {
        emu.advance(1)?;
        let frame = emu.frame();
        let mut tap = false;
        if frame > 2300 {
            return done(6, "match timed out");
        }
        if phase == "title" && frame > 50 && ppu_is(emu, 0x2046, "TIN ROOF RALLY")? {
            tap = true;
            phase = "match";
        } else if phase == "match" && ppu_is(emu, 0x2166, "VISITORS WIN")? {
            if !ppu_is(emu, 0x2166, &outcome)? {
                return done(3, "wrong match outcome");
            }
            phase = "restart";
        } else if phase == "restart" && ppu_is(emu, 0x2206, "START  PLAY AGAIN")? {
            tap = true;
            phase = "court";
        } else if phase == "court" && ppu_is(emu, 0x2083, "HOME:0")? {
            return done(0, "completed match and restarted");
        }
        emu.pad(if tap { keys("start") } else { 0 })?;
    }
}

/// Prompt Painter's nine postcards (formerly mesen_painter.lua).
fn painter(emu: &mut dyn Emu, case: &Case) -> Outcome {
    let text = fs::read_to_string(&case.expect).map_err(|e| format!("painter fixture: {e}"))?;
    let mut expected = Vec::new();
    for row in text.lines() {
        let f: Vec<_> = row.split(' ').collect();
        let ok = matches!(f.as_slice(), [s, w, c] if s.len() == 1 && w.len() == 1 && c.len() == 4
            && is_digits(s) && is_digits(w) && c.bytes().all(|b| b.is_ascii_hexdigit())
            && decimal(s) * 3 + decimal(w) == expected.len() as u64);
        if !ok {
            return Err(format!("malformed painter fixture row: {row}"));
        }
        expected.push(u16::from_str_radix(f[2], 16).unwrap());
    }
    if expected.len() != 9 {
        return Err("painter fixture needs nine scenes".into());
    }
    let (mut index, mut start, mut emits, mut last_emit) = (1usize, 220u32, 0usize, 0u32);
    let mut tap = 0u8;
    emu.watch(0x4F, &[])?;
    loop {
        for e in emu.advance(1)? {
            if e.value == 0x80 {
                emits += 1;
                last_emit = e.frame;
            }
        }
        let frame = emu.frame();
        let age = i64::from(frame) - i64::from(start);
        if age == 0 && index > 1 {
            tap = keys("right");
        } else if age == 6 && index > 1 && (index - 1) % 3 == 0 {
            tap = keys("down");
        } else if age == 12 {
            tap = keys("a");
        } else if age == 2 || age == 8 || age == 14 {
            tap = 0;
        }
        emu.pad(tap)?;
        if age > 6500 {
            return done(5, "postcard timeout");
        }
        if age < 200 || frame - last_emit < 40 || emits != 4 * index || emu.cpu(0xB4)? != 0 || emu.cpu(0xB7)? & 4 != 0 {
            continue;
        }
        if usize::from(emu.cpu(0xB0)?) != (index - 1) / 3 || usize::from(emu.cpu(0xB1)?) != (index - 1) % 3 {
            return done(5, "draft selection mismatch");
        }
        if emu.ppu(0x800)? != 0 || emu.ppu(0x803)? != 0 || emu.ppu(0x873)? != 0xFF {
            return done(5, "wrong sky or lighthouse pattern");
        }
        let mut crc = 0xFFFFu16;
        for y in 0..10u16 {
            crc = crate::convert::crc16_ccitt(&emu.bytes(Mem::Ppu, 0x2104 + y * 32, 24)?, crc);
        }
        if crc != expected[index - 1] {
            return done(5, format!("postcard CRC mismatch at scene {index}"));
        }
        index += 1;
        if index == 10 {
            return done(0, "nine completed scene CRCs match");
        }
        start = frame + 12;
    }
}

enum MuseumCheck {
    Cursor(u8),
    ModelToggle,
    WrongAccusation,
    Clue { case: usize, exhibit: usize, seen: [bool; 3] },
    Hint { exhibit: usize, fact: usize },
    HintCancel,
    Solved { case: usize },
    Reset { case: usize },
}

const FACTS: [&str; 6] = ["L: LATCH STILL WIRED SHUT.", "D: OUTLINE IN VELVET DUST.",
        "W: WAX SEAL STILL UNBROKEN.", "T: FRESH DRAG TRACK IN FELT.",
        "S: SILK TIE STILL KNOTTED.", "P: PRINT INSIDE EMPTY STAND."];
    const CASES: [[usize; 3]; 6] = [[1, 2, 3], [3, 1, 4], [2, 5, 1], [5, 3, 6], [4, 1, 5], [3, 6, 5]];
const ANSWERS: [usize; 6] = [1, 2, 0, 2, 0, 1];

/// The museum walk: one button and one check per step, in order.
fn museum_steps(off: bool) -> Vec<(&'static str, MuseumCheck)> {
    let mut steps: Vec<(&'static str, MuseumCheck)> = Vec::new();
    let mut cursor = 0usize;
    let go = |steps: &mut Vec<(&str, MuseumCheck)>, cursor: &mut usize, target: usize| {
        while *cursor != target {
            *cursor = (*cursor + 1) % 3;
            steps.push(("down", MuseumCheck::Cursor(*cursor as u8)));
        }
    };
    if off {
        steps.push(("select", MuseumCheck::ModelToggle));
    }
    for c in 1..=6 {
        let mut seen = [false; 3];
        go(&mut steps, &mut cursor, (ANSWERS[c - 1] + 1) % 3);
        steps.push(("right", MuseumCheck::WrongAccusation));
        let order = if off { [2, 0, 1] } else { [0, 1, 2] };
        for &exhibit in &order {
            let fact = CASES[c - 1][exhibit];
            go(&mut steps, &mut cursor, exhibit);
            seen[exhibit] = true;
            steps.push(("a", MuseumCheck::Clue { case: c, exhibit, seen }));
            if c == 1 && exhibit == order[0] {
                go(&mut steps, &mut cursor, (exhibit + 1) % 3);
                steps.push(("start", MuseumCheck::Hint { exhibit, fact }));
                if !off {
                    steps.push(("b", MuseumCheck::HintCancel));
                }
            }
        }
        go(&mut steps, &mut cursor, ANSWERS[c - 1]);
        steps.push(("right", MuseumCheck::Solved { case: c }));
        steps.push(("b", MuseumCheck::Reset { case: c }));
    }
    steps
}

/// Museum clues, tray, hints and accusations (formerly mesen_museum.lua).
fn museum(emu: &mut dyn Emu, case: &Case) -> Outcome {
    let mode = case.mode.as_str();
    let (off, corrupt) = (mode == "museum-off", mode == "museum-wrong-clue");
    let steps = museum_steps(off);
    let line = |emu: &mut dyn Emu, addr: u16| emu.ppu_text(addr, 28);
    let check = |emu: &mut dyn Emu, check: &MuseumCheck| -> Result<(bool, &'static str), String> {
        Ok(match *check {
            MuseumCheck::Cursor(wanted) => (emu.cpu(0xB1)? == wanted, "cursor"),
            MuseumCheck::ModelToggle => (emu.cpu(0xB2)? == 0, "model toggle"),
            MuseumCheck::WrongAccusation => (contains(&line(emu, 0x21A2)?, "WRONG CASE") && emu.cpu(0xB3)? == 0, "wrong accusation"),
            MuseumCheck::Clue { case, exhibit, seen } => {
                let mut expected = FACTS[CASES[case - 1][exhibit] - 1];
                if corrupt && case == 1 && exhibit == 1 {
                    expected = FACTS[0];
                }
                if !line(emu, 0x21A2)?.starts_with(expected) {
                    return Ok((false, "clue mismatch"));
                }
                for item in 0..3u16 {
                    let mark = if seen[usize::from(item)] { FACTS[CASES[case - 1][usize::from(item)] - 1].as_bytes()[0] } else { b'?' };
                    if emu.ppu(0x20C5 + item * 64)? != mark {
                        return Ok((false, "tray mismatch"));
                    }
                }
                (true, "")
            }
            MuseumCheck::Hint { exhibit, fact } => {
                let ptr = emu.cpu_word(0xAB, 0xAC)?;
                let mut marks = ["-"; 3];
                let letter = &FACTS[fact - 1][..1];
                marks[exhibit] = letter;
                if !contains(&line(emu, 0x2282)?, &format!("COMPARE MARKS: {}", marks.join(" "))) {
                    return Ok((false, "unseen or stale hint"));
                }
                if off {
                    (emu.cpu(0xB6)? == 0, "authored request")
                } else {
                    let prompt = emu.cpu_word(ptr.wrapping_add(2), ptr.wrapping_add(3))?;
                    (emu.cpu(0xB6)? == 1 && prompt == [403, 385, 291][exhibit], "inspected prompt")
                }
            }
            MuseumCheck::HintCancel => (emu.cpu(0xB6)? == 0, "hint cancellation"),
            MuseumCheck::Solved { case } => {
                let mask = (1u8 << case) - 1;
                let reveal = [
                    "THE OWL WAITS BY THE VAULT.", "THE KEY TURNS. A FAINT PEEP.",
                    "THE DIAL POINTS TO A HATCH.", "THE KEY FITS THE HATCH!",
                    "THE DIAL PROPS IT OPEN.", "MAMA OWL AND CHICK FLY HOME.",
                ][case - 1];
                (emu.cpu(0xB3)? == 1 && emu.cpu(0x6F84)? == mask
                    && emu.cpu(0x6F85)? == (mask ^ 0x5a)
                    && contains(&line(emu, 0x21A2)?, "SOLVED!")
                    && contains(&line(emu, 0x2302)?, reveal), "verdict")
            }
            MuseumCheck::Reset { case } => (usize::from(emu.cpu(0xB0)?) == case % 6 && emu.cpu(0x200)? == 0
                && contains(&line(emu, 0x21A2)?, "WHICH CASE LOST ITS OBJECT?"), "case reset"),
        })
    };
    let (mut start, mut step) = (220u32, 0usize);
    loop {
        emu.advance(1)?;
        let frame = emu.frame();
        let settle = if step >= 1 && steps[step - 1].0 == "b" { 220 } else { 10 };
        if frame == start {
            step += 1;
            if step > steps.len() {
                return done(0, "six cases, eighteen clues and six wrong accusations passed");
            }
            emu.pad(keys(steps[step - 1].0))?;
        } else if frame == start + 2 {
            emu.pad(0)?;
        } else if frame == start + settle {
            let (ok, reason) = check(emu, &steps[step - 1].1)?;
            if !ok {
                return done(5, format!("{reason} at step {step}"));
            }
            start = frame + 3;
        }
    }
}

/// Comet Dispatch gameplay edges and shift fact (formerly mesen_comet.lua).
fn comet(emu: &mut dyn Emu, case: &Case) -> Outcome {
    let mode = case.mode.as_str();
    let drops = mode == "comet-dropped-input";
    let rescue = mode == "comet-rescue" || mode == "comet-rescue-off";
    let off = mode == "comet-off" || mode == "comet-rescue-off";
    let missed = mode == "comet-missed";
    let mut pads: HashMap<u32, &str> = [(132, "a"), (140, "down"), (182, "a"), (190, "down"), (232, "a")].into_iter().collect();
    if rescue || missed {
        pads.remove(&232);
    }
    if off {
        pads.insert(95, "select");
    }
    if drops {
        pads.remove(&140);
    }
    let mut rescued = false;
    let mut emits = 0u32;
    let observations: HashMap<u32, (u8, u8)> = [(136, (0, 10)), (144, (1, 10)), (186, (1, 20)), (194, (2, 20))].into_iter().collect();
    emu.watch(0x4F, &[])?;
    loop {
        emits += emu.advance(1)?.iter().filter(|e| e.value == 0x80).count() as u32;
        let frame = emu.frame();
        if rescue && !rescued && emu.cpu(0xB0)? == 0 && emu.cpu(0xB2)? == 2 && emu.cpu(0xB3)? == 21 {
            pads.insert(frame, "a");
            rescued = true;
        }
        let tap = pads.get(&frame).or_else(|| pads.get(&(frame - 1)));
        emu.pad(tap.map_or(0, |k| keys(k)))?;
        if let Some(&(lane, score)) = observations.get(&frame)
            && (emu.cpu(0xB1)? != lane || emu.cpu(0xB5)? != score || emits != 0 || emu.cpu(0xB7)? != 0)
        {
            return done(5, format!("gameplay edge mismatch at frame {frame}"));
        }
        if frame < 300 {
            continue;
        }
        let goal = if missed { 20 } else { 30 };
        if emu.cpu(0xB5)? != goal || (emu.cpu(0x46)? == 0 && emu.cpu(0x6F84)? != goal) || emu.cpu(0x02C3)? != if missed { 3 } else { 0 } {
            return done(5, "shift score or missed lane mismatch");
        }
        let shown = emu.ppu_text(0x2000, 960)?;
        let fact = if missed { "LOST LOW." } else { "ALL HOME." };
        if contains(&shown, fact) && contains(&shown, "LAST GATE!") == rescue && emits == if off { 0 } else { 4 } {
            let ending = if missed { "TWO HOME. ONE STAR TO GO." } else { "ALL THREE ASLEEP BY DAWN." };
            if !contains(&shown, ending) {
                return done(5, "basket ending does not match the score");
            }
            return done(0, "all gameplay edges and shift fact verified");
        }
        if frame > 6500 {
            return done(5, "sign-off missing");
        }
    }
}

/// Notice Board guide lookups (formerly mesen_guide.lua).
fn guide(emu: &mut dyn Emu, case: &Case) -> Outcome {
    let wrong = case.mode == "guide-wrong-fact";
    let routes: [(&str, &str, u8, u8, bool); 10] = [
        ("right+b", "POSTS: LIVE TOWN CRIER", 1, 0, false),
        ("right", "M1: MILL OPENS AT DAWN.", 1, 1, true),
        ("down", "HARBOR PIER", 2, 0, false),
        ("left", if wrong { "M2: ADA TENDS THE MILL." } else { "P2: JO MENDS THE NETS." }, 2, 2, true),
        ("right", "CRIER: WRITING", 2, 0, false),
        ("down", "PINE TRAIL", 3, 0, false),
        ("right", "NO MATCH IN THIS GUIDE.", 3, 0, false),
        ("up", "HARBOR PIER", 2, 0, false),
        ("select", "POSTS: ARCHIVE BOARD", 2, 0, false),
        ("right", "P1: NETS DRY BY NOON.", 2, 1, false),
    ];
    let (mut idx, mut start, mut delay, mut emits, mut baseline) = (0usize, 0u32, 220u32, 0u32, 0u32);
    emu.watch(0x4F, &[])?;
    loop {
        emits += emu.advance(1)?.iter().filter(|e| e.value == 0x80).count() as u32;
        let frame = emu.frame();
        if frame == delay {
            idx += 1;
            if idx > routes.len() {
                return done(0, "two current facts, revoked query, no match and authored lookup passed");
            }
            let tap = routes[idx - 1].0;
            emu.pad(if tap == "right+b" { keys("right") | keys("b") } else { keys(tap) })?;
            start = frame;
            baseline = emits;
        } else if idx > 0 && frame == start + 2 {
            emu.pad(0)?;
        }
        if idx == 0 || frame <= start + 4 || delay > frame {
            continue;
        }
        if frame - start > 7000 {
            return done(5, format!("missing guide result at step {idx}"));
        }
        if !frame.is_multiple_of(4) {
            continue;
        }
        let (_, text, board, action, model) = routes[idx - 1];
        if u16::from(emu.cpu(0xB0)?) + 1 != u16::from(board) {
            continue;
        }
        let screen = emu.ppu_text(0x2000, 960)?;
        if (6..=7).contains(&idx) && contains(&screen, "P1: NETS DRY BY NOON.") {
            return done(4, "stale pier fact");
        }
        if model && emits == baseline + 1 && wrong && idx == 4 && contains(&screen, "P2: JO MENDS THE NETS.") {
            return done(5, "wrong source passage at step 4");
        }
        if !contains(&screen, text) {
            continue;
        }
        if idx == 1 && (emu.cpu(0xB5)? != 0 || emu.cpu(0x205)? != 0) {
            return done(4, "admitted cancelled request");
        }
        if action != 0 && emu.cpu(0x202)? != action {
            return done(4, "unexpected proposed action");
        }
        if emits - baseline != u32::from(model) {
            return done(4, format!("unexpected model emissions at step {idx}"));
        }
        delay = frame + 10;
    }
}

#[derive(Clone)]
enum Field {
    Num(u8),
    Text(String),
}

impl std::fmt::Display for Field {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Field::Num(n) => write!(f, "{n}"),
            Field::Text(t) => write!(f, "{t}"),
        }
    }
}

/// Pi Harness SYS editor and chat presets (formerly mesen_studio.lua).
fn studio(emu: &mut dyn Emu, case: &Case) -> Outcome {
    let mode = case.mode.as_str();
    let mut actions: Vec<&str> = Vec::new();
    let mut checks: HashMap<usize, Vec<Field>> = HashMap::new();
    let mut token_checks: HashMap<usize, String> = HashMap::new();
    let press = |actions: &mut Vec<&str>, b: &'static str, times: usize| actions.extend(std::iter::repeat_n(b, times));
    let expect = |checks: &mut HashMap<usize, Vec<Field>>, at: usize, tab: u8, editing: u8, live: u8, user: &str, sys: &str, visible: &str, saved: &str| {
        checks.insert(at, vec![Field::Num(tab), Field::Num(editing), Field::Num(live), Field::Text(user.into()),
            Field::Text(sys.into()), Field::Text(visible.into()), Field::Text(saved.into())]);
    };
    if mode == "studio-tokens" || mode == "studio-wrong-token" {
        let text = fs::read_to_string(&case.expect).map_err(|e| format!("studio fixture: {e}"))?;
        let mut expected = HashMap::new();
        for line in text.lines() {
            let (prompt, ids) = line.split_once('|').filter(|(p, i)| !p.is_empty() && !i.is_empty())
                .ok_or_else(|| format!("malformed studio fixture: {line}"))?;
            expected.insert(prompt.to_string(), ids.to_string());
        }
        let mut prompt_check = |actions: &Vec<&str>, checks: &mut HashMap<usize, Vec<Field>>, prompt: &str| -> Result<(), String> {
            expect(checks, actions.len(), 0, 0, 0, prompt, "", &format!("YOU:{prompt}_"), "");
            token_checks.insert(actions.len(), expected.get(prompt).cloned().ok_or("missing studio prompt")?);
            Ok(())
        };
        press(&mut actions, "up", 1);
        press(&mut actions, "left", 3);
        press(&mut actions, "a", 1);
        prompt_check(&actions, &mut checks, "Hi!")?;
        press(&mut actions, "a", 1);
        prompt_check(&actions, &mut checks, "The moon")?;
        press(&mut actions, "right", 1);
        press(&mut actions, "a", 1);
        prompt_check(&actions, &mut checks, "The moon#")?;
    } else {
        press(&mut actions, "a", 1); // Make the user's draft distinct from the boot prompt.
        press(&mut actions, "select", 1);
        press(&mut actions, "right", 3);
        press(&mut actions, "a", 1);
        press(&mut actions, "a", 1);
        expect(&mut checks, actions.len(), 0, 1, 0, "Oncea", "She A", "SYS:She A_", "She ");
        press(&mut actions, "up", 1);
        press(&mut actions, "left", 3);
        press(&mut actions, "a", 1); // Former NXT position is blank in SYS mode.
        expect(&mut checks, actions.len(), 0, if mode == "studio-wrong-mode" { 0 } else { 1 }, 0, "Oncea", "She A", "SYS:She A_", "She ");
        press(&mut actions, "start", 1);
        expect(&mut checks, actions.len(), 0, 1, 0, "Oncea", "She A", "EDIT SYS  OK:SAVE SEL:CANCEL", "She ");
        press(&mut actions, "select", 1);
        expect(&mut checks, actions.len(), 1, 0, 0, "Oncea", "She ", "[AGENT]", "She ");
        press(&mut actions, "a", 1);
        press(&mut actions, "right", 1);
        press(&mut actions, "a", 1);
        expect(&mut checks, actions.len(), 0, 1, 0, "Oncea", "She B", "SYS:She B_", "She ");
        press(&mut actions, "up", 1);
        press(&mut actions, "right", 5);
        press(&mut actions, "a", 1); // OK saves and returns to Agent.
        expect(&mut checks, actions.len(), 1, 0, 0, "Oncea", "She B", "[AGENT]", "She B");
        press(&mut actions, "a", 1);
        expect(&mut checks, actions.len(), 0, 1, 0, "Oncea", "She B", "SYS:She B_", "She B");
        press(&mut actions, "select", 1);
        press(&mut actions, "select", 3);
        expect(&mut checks, actions.len(), 0, 0, 0, "Oncea", "She B", "YOU:Oncea_", "She B");
        press(&mut actions, "up", 1);
        press(&mut actions, "left", 3);
        for prompt in ["Hi!", "The moon", "One day,", "Hello,", "Once"] {
            press(&mut actions, "a", 1);
            expect(&mut checks, actions.len(), 0, 0, 0, prompt, "She B", &format!("YOU:{prompt}_"), "She B");
        }
        press(&mut actions, "start", 1);
        expect(&mut checks, actions.len(), 0, 0, 1, "Once", "She B", "[AI]", "She B");
    }
    let mut step = 0usize;
    loop {
        emu.advance(1)?;
        let frame = emu.frame();
        if frame < 220 {
            continue;
        }
        let phase = (frame - 220) % 30;
        if phase == 2 {
            emu.pad(0)?;
        }
        if phase != 0 {
            continue;
        }
        if let Some(expected) = checks.get(&step) {
            let visible = emu.ppu_text(0x2000, 960)?;
            let user_len = emu.cpu(0x241)?;
            let sys_len = emu.cpu(0x252)?;
            let saved_len = emu.cpu(0x6F89)?;
            let actual = [Field::Num(emu.cpu(0xB0)?), Field::Num(emu.cpu(0x279)?), Field::Num(emu.cpu(0xB3)?),
                Field::Text(emu.cpu_text(0x231, usize::from(user_len))?), Field::Text(emu.cpu_text(0x242, usize::from(sys_len))?),
                Field::Text(visible.clone()), Field::Text(emu.cpu_text(0x6F8A, usize::from(saved_len))?)];
            for (index, wanted) in expected.iter().enumerate() {
                let ok = match (wanted, &actual[index]) {
                    (Field::Text(w), _) if index == 5 => contains(&visible, w),
                    (Field::Num(w), Field::Num(a)) => w == a,
                    (Field::Text(w), Field::Text(a)) => w == a,
                    _ => false,
                };
                if !ok {
                    return done(5, format!("step {step} field {} expected {wanted}", index + 1));
                }
            }
        }
        if let Some(wanted) = token_checks.get(&step) {
            let count = emu.cpu(0x230)?;
            let mut ids = Vec::new();
            for i in 0..u16::from(count) {
                ids.push(emu.cpu_word(0x200 + 2 * i, 0x201 + 2 * i)?.to_string());
            }
            if &ids.join(" ") != wanted {
                return done(3, format!("token mismatch at step {step}"));
            }
        }
        step += 1;
        match actions.get(step - 1) {
            Some(b) => emu.pad(keys(b))?,
            None => return done(0, "SYS save/cancel and Chat presets passed"),
        }
    }
}

/// Pulse Deck score edits on downbeats (formerly mesen_music.lua).
fn music(emu: &mut dyn Emu, case: &Case) -> Outcome {
    let text = fs::read_to_string(&case.expect).map_err(|e| format!("music fixture: {e}"))?;
    let mut expected = Vec::new();
    for line in text.lines() {
        let f: Vec<_> = line.split(' ').collect();
        match f.as_slice() {
            [a, b, c] if is_digits(a) && is_digits(b) && is_digits(c) => expected.push((decimal(a), decimal(b), decimal(c))),
            _ => return Err(format!("malformed music fixture: {line}")),
        }
    }
    const SCORE: &[(u16, u16)] = &[(0xB1, 1), (0x210, 0x100)];
    emu.watch(0x264, &[])?;
    emu.watch(0x263, SCORE)?;
    let (mut accepted, mut bar_frame) = (0u8, -1i64);
    loop {
        for e in emu.advance(1)? {
            if e.addr == 0x264 {
                if e.value > 0 {
                    bar_frame = i64::from(e.frame);
                }
                continue;
            }
            let val = e.value;
            if val == 0 || e.frame < 200 || val == accepted {
                continue;
            }
            let row = expected.get(usize::from(accepted));
            let slot = at(&e, SCORE, 0x25A);
            let good = row.is_some_and(|&(id, step, note)| val == accepted.wrapping_add(1)
                && bar_frame == i64::from(e.frame) && at(&e, SCORE, 0xB1) == 0
                && u64::from(word(&e, SCORE, 0x25F, 0x260)) == id && u64::from(slot) == step
                && u64::from(at(&e, SCORE, 0x210 + u16::from(slot))) == note);
            if !good {
                return done(5, format!("music score mismatch at revision {val}"));
            }
            accepted = val;
        }
        // Judge 100 frames before the run window closes, as the old 6,250 / 6,150 pair did. The
        // window covers the first phrase only, so a later phrase cannot add a fifth revision.
        if emu.frame() == case.max_frames.saturating_sub(100) {
            return if accepted != 4 {
                done(5, "missing score revision")
            } else {
                done(0, "four token edits matched on their downbeats")
            };
        }
    }
}

/// Second Shift producer floor, edits and cancel (formerly mesen_producer.lua).
fn producer(emu: &mut dyn Emu, case: &Case) -> Outcome {
    let mode = case.mode.as_str();
    let floor = mode == "producer-floor" || mode == "producer-floor-gap";
    let lift = mode != "producer-space";
    let cancel = mode == "producer-cancel" || mode == "producer-missing-cancel";
    let expected: [u16; 2] = if lift { [269, 353] } else { [353, 353] };
    const RETURN: &[(u16, u16)] = &[(0xB1, 1), (0x210, 0x60)];
    emu.watch(0xA0, &[(0xA1, 1)])?;
    emu.watch(0x4F, &[(0x4E, 3)])?;
    emu.watch(0x279, RETURN)?;
    emu.watch(0x265, &[])?;
    emu.watch(0x4015, &[])?;
    emu.watch(0x264, &[])?;
    let (mut handle, mut canceled, mut silent) = (None::<u8>, false, false);
    let (mut emitted, mut stops, mut edits) = (0usize, 0u32, 0u32);
    let mut last_bar: Option<u32> = None;
    let pad_for = |frame: u32| -> u8 {
        let mut mask = 0;
        if (230..233).contains(&frame) {
            mask |= keys(if lift { "right" } else { "left" });
            if mode == "producer-floor" {
                mask |= keys("select");
            }
        }
        if mode == "producer-cancel" && (800..803).contains(&frame) {
            mask |= keys("b");
        }
        mask
    };
    loop {
        for e in emu.advance(1)? {
            let (frame, value) = (e.frame, e.value);
            match e.addr {
                0xA0 => {
                    if value == 2 && frame >= 230 && handle.is_none() {
                        handle = Some(e.snap[0]);
                    }
                    if value == 5 && frame >= 800 && handle.is_some() && Some(e.snap[0]) == handle {
                        canceled = true;
                    }
                }
                0x4F => {
                    if value != 0x80 {
                        continue;
                    }
                    emitted += 1;
                    if expected.get(emitted - 1) != Some(&e.word(0, 2)) {
                        return done(3, "draft token mismatch");
                    }
                }
                0x279 => {
                    if value != 1 || frame < 200 {
                        continue;
                    }
                    edits += 1;
                    if floor && (emitted != 2 || stops != 0 || frame < 1976) {
                        return done(5, "floor broke before admission");
                    }
                    let onset = if lift { 9 } else { 11 };
                    let mut pitch = if lift { 9 } else { 8 };
                    if mode == "producer-bad-note" {
                        pitch += 1;
                    }
                    if at(&e, RETURN, 0x264) != 9 || at(&e, RETURN, 0xB1) != 0
                        || at(&e, RETURN, 0x210 + onset) != pitch || at(&e, RETURN, 0x21F) != 10
                    {
                        return done(5, "producer return score mismatch");
                    }
                }
                0x265 => {
                    if value == 1 && frame > 200 {
                        stops += 1;
                    }
                }
                0x4015 => {
                    if floor && value == 0 && frame > 230 && edits == 0 {
                        silent = true;
                    }
                }
                0x264 => {
                    if !floor || frame < 230 || stops > 0 {
                        continue;
                    }
                    if let Some(last) = last_bar
                        && frame != last && !(111..=113).contains(&(frame - last))
                    {
                        return done(5, "floor broke before admission");
                    }
                    last_bar = Some(frame);
                }
                _ => {}
            }
        }
        let frame = emu.frame();
        emu.pad(pad_for(frame))?;
        if frame == 6300 {
            return if floor {
                if stops == 1 && edits == 1 && emitted == 2 && !silent {
                    done(0, "continuous floor with exact two-operation return")
                } else {
                    done(5, "floor broke before admission")
                }
            } else if cancel && !canceled {
                done(5, "admitted request never canceled")
            } else if cancel && stops == 1 && edits == 0 && emitted == 0 {
                done(0, "cancel returned only the rules take")
            } else if !cancel && stops == 2 && edits == 1 && emitted == 2 {
                done(0, "two exact operations and a finished model take")
            } else {
                done(5, "incomplete draft or performance")
            };
        }
    }
}

/// Turtle, Intermission Club and Nowhere AM scenarios (formerly mesen_scenarios.lua).
fn scenarios(emu: &mut dyn Emu, case: &Case) -> Outcome {
    let mode = case.mode.as_str();
    let turtle = matches!(mode, "turtle-walk" | "turtle-dropped" | "turtle-untucked");
    let visiting = matches!(mode, "turtle-visit" | "turtle-no-call");
    let hopping = matches!(mode, "turtle-hop" | "turtle-no-hop");
    let club = matches!(mode, "club-isolation" | "club-stale");
    let boot: Option<u8> = mode.strip_prefix("radio-boot-").and_then(|n| n.parse().ok());
    let mut pads: HashMap<u32, &str> = HashMap::new();
    if turtle {
        pads.extend([(120, "a"), (300, "right"), (350, "right"), (400, "up"), (450, "left"), (500, "up"), (550, "down")]);
        if mode == "turtle-dropped" {
            pads.remove(&400);
        }
        if mode == "turtle-untucked" {
            pads.remove(&550);
        }
    } else if visiting {
        pads.insert(120, "a");
        if mode == "turtle-visit" {
            pads.insert(360, "select");
        }
    } else if hopping {
        pads.extend([(120, "a"), (200, "start")]);
        if mode == "turtle-hop" {
            pads.insert(285, "a");
        }
    } else if mode == "club-live-switch" {
        pads.extend([(215, "select"), (245, "a"), (360, "select")]);
    } else if club {
        pads.extend([(215, "select"), (230, "start"), (245, "a"), (360, "select")]);
        if mode == "club-stale" {
            pads.remove(&360);
        }
    } else if boot == Some(18) {
        pads.extend([(325, "up"), (355, "a")]);
    } else if mode == "radio-code" {
        // Fresh edition 01. Select opens the fixed edition 00. Enter octal R22.
        pads.extend([(220, "select"), (235, "b"), (250, "up"), (264, "up"), (278, "right"), (292, "right"), (306, "a"), (325, "up"), (355, "a")]);
    }
    let reference = || -> Result<String, String> {
        let text = fs::read_to_string(&case.expect).map_err(|e| format!("scenario fixture: {e}"))?;
        Ok(text.lines().next().unwrap_or("").to_string())
    };
    emu.watch(0x4F, &[(0x4E, 3)])?;
    emu.watch(0x4011, &[])?;
    let (mut emits, mut dac) = (0u32, 0u32);
    let mut ids: Vec<String> = Vec::new();
    let (mut perching, mut flaps, mut last_pose, mut hovered) = (0u32, 0u32, None::<u8>, false);
    let motion: HashMap<u32, (u8, u8, u8)> = [(305, (4, 0, 1)), (355, (5, 0, 2)), (405, (5, 1, 2)), (455, (4, 1, 2)), (505, (4, 2, 2)), (555, (4, 2, 2))].into_iter().collect();
    loop {
        for e in emu.advance(1)? {
            if e.addr == 0x4F && e.value == 0x80 {
                emits += 1;
                ids.push(e.word(0, 2).to_string());
            } else if e.addr == 0x4011 && e.frame > 210 {
                dac += 1;
            }
        }
        let frame = emu.frame();
        let tap = pads.get(&frame).or_else(|| pads.get(&(frame - 1)));
        emu.pad(tap.map_or(0, |k| keys(k)))?;
        if turtle {
            if let Some(&(x, y, z)) = motion.get(&frame)
                && (emu.cpu(0xB5)? != 1 || emu.cpu(0xB0)? != x || emu.cpu(0xB2)? != y || emu.cpu(0xBF)? != z
                    || emu.cpu(0xB3)? != u8::from(frame == 555))
            {
                return done(5, format!("motion mismatch at frame {frame}"));
            }
            if frame == 6400 {
                return if emits != 4 || ids.join(",") != reference()? || emu.cpu(0xB3)? != 1 || emu.cpu(0x6F85)? != 4 || emu.cpu(0x6F87)? != 2 {
                    done(5, "journal or saved walk mismatch")
                } else {
                    done(0, "all six live inputs and four journal tokens observed")
                };
            }
        } else if visiting {
            if (380..=950).contains(&frame) {
                let tile = emu.ppu(0x2107)?;
                let wing = emu.ppu(0x2108)?;
                if (tile == 0xD4 || tile == 0xD6) && u16::from(wing) == u16::from(tile) + 1 {
                    perching += 1;
                    if last_pose.is_some_and(|p| p != tile) {
                        flaps += 1;
                    }
                    last_pose = Some(tile);
                    if perching >= 40 && flaps >= 4 {
                        hovered = true;
                    }
                } else {
                    (perching, flaps, last_pose) = (0, 0, None);
                }
            }
            if frame == 1000 {
                return if !hovered {
                    done(5, "missing sustained two-pose visit")
                } else {
                    done(0, "firefly approached and hovered over the turtle")
                };
            }
        } else if hopping {
            if frame == 313 {
                let lane = emu.bytes(Mem::Ppu, 0x22C2, 27)?;
                if &lane[..8] != b"REED HOP" || &lane[25..27] != b"01" {
                    return done(5, "missed visible crossing");
                }
            }
            if frame == 6400 {
                return if emits != 4 || ids.join(",") != reference()? || emu.ppu_text(0x22C2, 27)? != " ".repeat(27) {
                    done(5, "journal or landing cleanup mismatch")
                } else {
                    done(0, "visible crossing and four exact journal tokens")
                };
            }
        } else if mode == "club-live-switch" {
            if frame == 340 && (emu.cpu(0xB4)? != 1 || emu.cpu(0xB2)? != 1) {
                return done(5, "missing active after-hours request");
            }
            if frame == 2500 {
                let nt = emu.ppu_text(0x2000, 960)?;
                return if emu.cpu(0xA0)? != 5 || emu.cpu(0xB4)? != 0 || emits != 0 || !contains(&nt, "ALL-AGES")
                    || contains(&nt, "COMIC:") || contains(&nt, "FILED TAXES")
                {
                    done(5, "room retained the live request")
                } else {
                    done(0, "live room switch cancelled before emission and cleared the stage")
                };
            }
        } else if club {
            if frame == 340 && !contains(&emu.ppu_text(0x2000, 960)?, "HECKLER") {
                return done(5, "missing source room tag");
            }
            if frame == 390 {
                let nt = emu.ppu_text(0x2000, 960)?;
                return if contains(&nt, "HECKLER") || contains(&nt, "FILED TAXES") {
                    done(5, "previous room tag survived")
                } else if !contains(&nt, "ALL-AGES") {
                    done(5, "wrong room")
                } else {
                    done(0, "after-hours setup and tag cleared in all-ages room")
                };
            }
        } else if let Some(edition) = boot
            && frame == 225
        {
            let code = format!("EDITION #{edition:02} R{edition:02o}");
            if emu.cpu(0xB0)? != edition || !contains(&emu.ppu_text(0x2042, 28)?, &code) {
                return done(5, "wrong cold edition");
            } else if edition != 18 {
                return done(0, format!("cold edition {edition}"));
            }
        } else if (mode == "radio-code" || boot == Some(18)) && frame == 6500 {
            return if emu.cpu(0xB0)? != 18 || emu.cpu(0xB1)? != 2 || emu.cpu(0xB2)? != 0 || emu.cpu(0xB3)? != 1
                || !contains(&emu.ppu_text(0x2042, 28)?, "EDITION #18 R22") || dac != 0 || emits != 4 || ids.join(",") != reference()?
            {
                done(5, "muted edition replay mismatch")
            } else if boot == Some(18) {
                done(0, "cold edition 18 with four tokens and zero DAC writes")
            } else {
                done(0, "entered edition 18 with four tokens and zero DAC writes")
            };
        }
        // The old script ran on with no verdict after its last check; keep a hard bound.
        if frame > case.max_frames {
            return done(6, format!("no verdict by frame {frame}"));
        }
    }
}

// ---------------------------------------------------------------------------
// Native model cartridges
// ---------------------------------------------------------------------------

/// Imagine: type CAT and inspect all 256 nametable cells (formerly mesen_imagine.lua).
fn imagine(emu: &mut dyn Emu, case: &Case) -> Outcome {
    let pixels = fs::read(&case.expect).map_err(|e| format!("imagine fixture: {e}"))?;
    if pixels.len() != 256 {
        return Err("imagine fixture must hold 256 tiles".into());
    }
    let (buttons, draft): (&[&str], &str) = match case.mode.as_str() {
        "imagine" => (&["right", "right", "a", "left", "left", "a", "down", "down", "right", "right", "right", "a", "start"], "CAT"),
        "example-pair" => (&["b"], "TWO BLUE CATS"),
        "example-night" => (&["select", "b"], "GOLD MOON OVER BLUE CAT"),
        "example-trio" => (&["select", "select", "b"], "THREE RED HOUSES"),
        "example-four" => (&["select", "select", "select", "b"], "FOUR GREEN FROGS"),
        "book-magic" | "paint-magic" => (&["b"], "TWO BLUE CATS"),
        _ => return Err("unknown Imagine case".into()),
    };
    loop {
        emu.advance(1)?;
        let frame = emu.frame();
        let mut mask = 0;
        if frame >= 45 && (frame - 45) % 6 < 3
            && let Some(k) = buttons.get(((frame - 45) / 6) as usize)
        {
            mask = keys(k);
        }
        if draft != "CAT" && (117..120).contains(&frame) {
            mask = keys("start");
        }
        let magic = case.mode.ends_with("-magic");
        // A two-subject page adds two 24-step passes. Keep the original
        // schedule for the ink-only builds. Assert readiness before each tap.
        let delay = if case.mode == "paint-magic" { 48 } else { 0 };
        if magic {
            for (i, button) in ["down", "down", "down", "up", "up", "down"].iter().enumerate() {
                let start = 220 + 100 * i as u32 + if i == 0 { 0 } else { delay };
                if frame == start && emu.cpu(0x10)? != 2 {
                    return done(4, "story page not ready");
                }
                if (start..start + 3).contains(&frame) {
                    mask = keys(button);
                }
            }
        }
        emu.pad(mask)?;
        if frame == 115 && emu.bytes(Mem::Ppu, 0x2103, draft.len())? != draft.as_bytes() {
            return done(4, "incorrect visible draft");
        }
        let final_frame = if magic { 820 + delay } else { 240 };
        if frame == final_frame {
            if emu.cpu(0x10)? != 2 {
                return done(4, "missing picture");
            }
            for y in 0..16u16 {
                if emu.bytes(Mem::Ppu, 0x2108 + 32 * y, 16)? != pixels[usize::from(16 * y)..usize::from(16 * y + 16)] {
                    return done(3, "wrong visible tile");
                }
            }
            return done(0, "256 exact visible tiles");
        }
    }
}

/// Voice Booth: phone and mouth tile on the same frame (formerly mesen_voice_booth.lua).
fn booth(emu: &mut dyn Emu, case: &Case) -> Outcome {
    let text = fs::read_to_string(&case.expect).map_err(|e| format!("booth fixture: {e}"))?;
    let mut expected = Vec::new();
    for line in text.lines() {
        match line.split(' ').collect::<Vec<_>>().as_slice() {
            [a, b] if is_digits(a) && is_digits(b) => expected.push((decimal(a), decimal(b))),
            _ => return Err(format!("malformed booth fixture: {line}")),
        }
    }
    let mut events = 0usize;
    loop {
        emu.advance(1)?;
        let frame = emu.frame();
        emu.pad(if (60..=62).contains(&frame) { keys("start") } else { 0 })?;
        if frame < 60 {
            continue;
        }
        let count = usize::from(emu.cpu(0x19)?);
        if count != events {
            if count != events + 1 || count == 0 || count > expected.len() {
                return done(4, "unexpected event count");
            }
            let (phone, tile) = expected[count - 1];
            if u64::from(emu.cpu(0x17)?) != phone || u64::from(emu.ppu(0x214F)?) != tile || u64::from(emu.ppu(0x2150)?) != tile + 1 {
                return done(3, "phone or pose mismatch");
            }
            events = count;
        }
        if events == expected.len() && emu.cpu(0x13)? == 0 && emu.ppu(0x214F)? == 0xC5 {
            return done(0, "complete spoken portrait");
        }
        if frame >= 240 {
            return done(5, "portrait timed out");
        }
    }
}

/// Image and speech game callers (formerly mesen_game_components.lua).
fn game_components(emu: &mut dyn Emu, case: &Case) -> Outcome {
    let expected = fs::read(&case.expect).map_err(|e| format!("game component fixture: {e}"))?;
    loop {
        emu.advance(1)?;
        let f = emu.frame();
        emu.pad(if (60..63).contains(&f) { keys("a") } else { 0 })?;
        if f < 65 {
            continue;
        }
        if f > 700 {
            return done(5, "game timeout");
        }
        if case.mode == "speech-game" && emu.cpu(0x46)? == 2 {
            if usize::from(emu.cpu(0x47)?) != expected.len() {
                return done(4, "wrong length");
            }
            if emu.bytes(Mem::Cpu, 0x500, expected.len())? != expected {
                return done(3, "wrong game output");
            }
            if emu.bytes(Mem::Ppu, 0x20C5, 9)? != b"DELIVERED" {
                return done(4, "missing delivery");
            }
            return done(0, "game output verified");
        } else if case.mode == "image-game" && emu.cpu(0x43)? == 1 {
            for y in 0..64u16 {
                for x in 0..64u16 {
                    let tile = u16::from(emu.ppu(0x214C + 32 * (y / 8) + x / 8)?);
                    let start = tile * 16 + y % 8;
                    let bit = 7 - (x % 8);
                    let color = ((emu.ppu(start)? >> bit) & 1) | (((emu.ppu(start + 8)? >> bit) & 1) << 1);
                    if Some(&color) != expected.get(usize::from(32 * (y / 2) + x / 2)) {
                        return done(3, "wrong game output");
                    }
                }
            }
            return done(0, "game output verified");
        }
    }
}

/// Packed-head benchmark: recompute every signed row (formerly mesen_packed_head.lua).
fn packed_head(emu: &mut dyn Emu, case: &Case) -> Outcome {
    let mode = case.mode.as_str();
    let width: u32 = mode.strip_prefix("head-").and_then(|r| r.split('-').next()).and_then(|w| w.parse().ok())
        .filter(|w| *w == 64 || *w == 172).ok_or_else(|| format!("invalid packed head mode {mode}"))?;
    let bad = mode.ends_with("-wrong");
    let mut busy = false;
    loop {
        emu.advance(1)?;
        if emu.frame() > 2000 {
            return done(4, "timeout");
        }
        let flag = emu.cpu(0x4F)?;
        if flag == 0 {
            busy = true;
        }
        if flag != 255 {
            continue;
        }
        if !busy {
            return done(4, "no working frame");
        }
        let expected = packed_head_rows(width, bad);
        for (row, dot) in expected.iter().enumerate() {
            let addr = 0x6000 + row as u16 * 2;
            if *dot != emu.cpu_word(addr, addr + 1)? {
                return done(3, format!("wrong accumulator {row}"));
            }
        }
        return done(0, "512 exact accumulators");
    }
}

/// The 512 expected 16-bit accumulators of the packed-head benchmark.
pub fn packed_head_rows(width: u32, bad: bool) -> Vec<u16> {
    let mut state: u64 = 0x4b7a50c1;
    let mut rows = Vec::with_capacity(512);
    for row in 0..512 {
        let mut dot: i64 = 0;
        for col in 0..i64::from(width) {
            state = (state ^ (state << 13)) & 0xffff_ffff;
            state ^= state >> 17;
            state = (state ^ (state << 5)) & 0xffff_ffff;
            let weight = match row {
                0 => 0,
                1 => 1,
                2 => -1,
                _ => (state % 3) as i64 - 1,
            };
            let activation = (col * 41) % 256 - 128;
            dot += activation * weight;
        }
        if bad && row == 511 {
            dot += 1;
        }
        rows.push((dot & 0xffff) as u16);
    }
    rows
}

// ---------------------------------------------------------------------------
// Battery save gallery (docs/save-format.md): save, power-cycle, load
// ---------------------------------------------------------------------------

/// Imagine's visible note: row 26 in the editor, eight sprites under a picture.
fn imagine_note(emu: &mut dyn Emu) -> Result<String, String> {
    let text = if emu.cpu(0x10)? == 0 {
        emu.ppu_text(0x2343, 11)?
    } else {
        (0..8u16).map(|i| emu.cpu(0x2D1 + 4 * i).map(char::from)).collect::<Result<String, _>>()?
    };
    Ok(text.trim_end().to_string())
}

/// APU registers the Pulse Deck engine writes.
const APU_REGS: [u16; 21] = [
    0x4000, 0x4001, 0x4002, 0x4003, 0x4004, 0x4005, 0x4006, 0x4007, 0x4008, 0x4009, 0x400A, 0x400B, 0x400C,
    0x400D, 0x400E, 0x400F, 0x4010, 0x4011, 0x4012, 0x4013, 0x4015,
];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// Gallery modes. Imagine: `imagine-save` draws CAT and saves it; `imagine-open`
/// opens the newest picture from the battery and compares tiles, palette and
/// attributes with the expect file (256 + 16 + 16 bytes). Pulse Deck: `song-save`
/// saves the playing song and reloads it; `song-load` loads from the battery.
/// Both song modes report the restored song and the APU stream from the load on.
fn gallery(emu: &mut dyn Emu, case: &Case) -> Outcome {
    match case.mode.as_str() {
        "imagine-save" | "imagine-open" => gallery_imagine(emu, case),
        "song-save" | "song-load" => gallery_song(emu, case),
        m => Err(format!("unknown gallery mode {m}")),
    }
}

fn gallery_imagine(emu: &mut dyn Emu, case: &Case) -> Outcome {
    let save = case.mode == "imagine-save";
    let expect = if save { Vec::new() } else { fs::read(&case.expect).map_err(|e| format!("gallery fixture: {e}"))? };
    if !save && expect.len() != 288 {
        return Err("gallery fixture must hold 256 tiles, 16 palette and 16 attribute bytes".into());
    }
    let typing = ["right", "right", "a", "left", "left", "a", "down", "down", "right", "right", "right", "a", "start"];
    let presses: &[&str] = if save { &typing } else { &["start"] };
    let mut asked = 0u32;
    loop {
        emu.advance(1)?;
        let frame = emu.frame();
        let mut mask = 0;
        if frame >= 45 && (frame - 45) % 6 < 3
            && let Some(k) = presses.get(((frame - 45) / 6) as usize)
        {
            mask = keys(k);
        }
        if save && (250..253).contains(&frame) {
            mask = keys("select");
        }
        emu.pad(mask)?;
        if frame >= case.max_frames {
            return done(4, format!("no gallery note by frame {frame}"));
        }
        if frame < 60 || (save && frame < 253) {
            continue;
        }
        let note = imagine_note(emu)?;
        if save && note == "SAVED 01" {
            return done(0, "saved picture slot 01");
        }
        if !save && note.starts_with("DAMAGED") && emu.cpu(0x10)? == 0 {
            return done(5, format!("refused damaged picture ({note})"));
        }
        if !save && note == "SLOT 01" {
            // The note is printed once the gallery is drawn; give the PPU one more frame.
            asked += 1;
            if asked < 2 {
                continue;
            }
            for y in 0..16u16 {
                if emu.bytes(Mem::Ppu, 0x2108 + 32 * y, 16)? != expect[usize::from(16 * y)..usize::from(16 * y + 16)] {
                    return done(3, "wrong restored tile");
                }
            }
            let palette: Vec<u8> = emu.bytes(Mem::Palette, 0, 16)?.iter().map(|c| c & 0x3F).collect();
            if palette != expect[256..272] {
                return done(3, "wrong restored palette");
            }
            let mut attrs = Vec::new();
            for row in [0x23D2u16, 0x23DA, 0x23E2, 0x23EA] {
                attrs.extend(emu.bytes(Mem::Ppu, row, 4)?);
            }
            if attrs != expect[272..288] {
                return done(3, "wrong restored attributes");
            }
            return done(0, "restored picture slot 01 exactly");
        }
    }
}

fn gallery_song(emu: &mut dyn Emu, case: &Case) -> Outcome {
    let save = case.mode == "song-save";
    for reg in APU_REGS {
        emu.watch(reg, &[])?;
    }
    // Phase 0: build (save mode), 1: save requested, 2: load requested, 3: recording.
    let (mut phase, mut loaded_at, mut stream) = (if save { 0 } else { 2 }, 0u32, Vec::new());
    let mut song = Vec::new();
    let mut press_at = 200u32;
    loop {
        let events = emu.advance(1)?;
        let frame = emu.frame();
        if phase >= 2 && frame > press_at {
            stream.extend(events.iter().map(|e| (e.frame, e.addr, e.value)));
        }
        let mut mask = 0;
        match (phase, frame) {
            (0, 200..=202) => mask = keys("right"),
            (0, 220..=222) => mask = keys("a"),
            (0, 240..=242) => mask = keys("select") | keys("left"),
            (2, f) if (press_at..press_at + 3).contains(&f) => mask = keys("select") | keys("b"),
            _ => {}
        }
        emu.pad(mask)?;
        if frame >= case.max_frames {
            return done(4, format!("gallery phase {phase} unfinished by frame {frame} (press {press_at}, note {}, request {})", emu.cpu(0x2EA)?, emu.cpu(0x2E8)?));
        }
        let (req, note) = (emu.cpu(0x2E8)?, emu.cpu(0x2EA)?);
        match phase {
            0 if frame > 242 => phase = 1,
            1 if req == 0 && note == 3 && emu.ppu_text(0x22A2, 13)? == "SAVED SONG 01" => {
                phase = 2;
                press_at = frame + 30;
            }
            2 if req == 0 && frame > press_at + 3 && matches!(note, 4..=6) => {
                if note == 5 && emu.ppu_text(0x22A2, 15)? == "DAMAGED SONG 01" {
                    return done(5, "refused damaged song 01");
                }
                if note != 4 {
                    continue;
                }
                song = vec![emu.cpu(0xB0)?, emu.cpu(0xB3)?];
                song.extend(emu.bytes(Mem::Cpu, 0x200, 68)?);
                // The load ends with $4015 = $0F; the stream is every write after it, timed
                // from the next write (the music NMI), so it does not depend on where the
                // emulator puts its frame boundary.
                let Some(at) = stream.iter().position(|e| e.1 == 0x4015) else {
                    return done(3, "load wrote no $4015");
                };
                stream.drain(..=at);
                loaded_at = u32::MAX;
                phase = 3;
            }
            3 if loaded_at == u32::MAX => {
                if let Some(e) = stream.first() {
                    loaded_at = e.0;
                }
            }
            3 if frame - loaded_at > 2 * 64 * u32::from(song[1]) => {
                let window = 2 * 64 * u32::from(song[1]);
                stream.retain(|e| e.0 < loaded_at + window);
                for e in &mut stream {
                    e.0 -= loaded_at;
                }
                if emu.ppu_text(0x22A2, 14)? != "LOADED SONG 01" {
                    return done(3, "load note not shown");
                }
                let flat: Vec<u8> = stream
                    .iter()
                    .flat_map(|&(f, a, v): &(u32, u16, u8)| {
                        let mut b = f.to_le_bytes().to_vec();
                        b.extend_from_slice(&a.to_le_bytes());
                        b.push(v);
                        b
                    })
                    .collect();
                return done(0, format!(
                    "song slot 01 loaded\n{}\n{} {} {}",
                    hex(&song),
                    stream.len(),
                    window,
                    crate::nes2::sha256_hex(&flat)
                ));
            }
            _ => {}
        }
    }
}


#[cfg(test)]
mod tests {
    //! Synthetic emulators that reproduce each negative-control style, so the Rust
    //! judges are shown to fail closed with the same messages the scripts used.
    use super::*;
    use crate::mesen_link::Fake;
    use crate::run_directory::RunDirectory;

    struct Fixture {
        dir: RunDirectory,
    }

    impl Fixture {
        fn new() -> Self {
            Fixture { dir: RunDirectory::create(&std::env::temp_dir()).unwrap() }
        }
        fn file(&self, name: &str, body: &[u8]) -> PathBuf {
            let path = self.dir.0.join(name);
            fs::write(&path, body).unwrap();
            path
        }
        fn case(&self, mode: &str, expect: &[u8], input: Option<&str>, max_frames: u32) -> Case {
            Case {
                mode: mode.into(),
                expect: self.file("expect", expect),
                input: input.map(|text| self.file("pads", text.as_bytes())),
                max_frames,
                cap_dir: None,
                cap_pfx: mode.into(),
                scratch: self.dir.0.clone(),
                midnight: None,
            }
        }
    }

    fn event(frame: u32, addr: u16, value: u8, ranges: &[(u16, u16)], mem: &HashMap<(Mem, u16), u8>) -> WriteEvent {
        let mut snap = Vec::new();
        for &(start, len) in ranges {
            for a in start..start + len {
                snap.push(*mem.get(&(Mem::Cpu, a)).unwrap_or(&0));
            }
        }
        WriteEvent { frame, addr, value, snap }
    }

    fn put(mem: &mut HashMap<(Mem, u16), u8>, kind: Mem, addr: u16, bytes: &[u8]) {
        for (i, b) in bytes.iter().enumerate() {
            mem.insert((kind, addr + i as u16), *b);
        }
    }

    fn put_word(mem: &mut HashMap<(Mem, u16), u8>, lo: u16, hi: u16, value: u16) {
        mem.insert((Mem::Cpu, lo), value as u8);
        mem.insert((Mem::Cpu, hi), (value >> 8) as u8);
    }

    /// Store one emitted token in the diagnostic zero page and return its $4F event.
    fn emit(frame: u32, mem: &mut HashMap<(Mem, u16), u8>, ranges: &[(u16, u16)], pos: u8, id: u16, crc: u16) -> WriteEvent {
        put_word(mem, 0x4E, 0x50, id);
        put_word(mem, 0x35, 0x36, crc);
        mem.insert((Mem::Cpu, 0x42), pos);
        mem.insert((Mem::Cpu, 0x51), 1);
        event(frame, 0x4F, 0x80, ranges, mem)
    }

    const STOCK: [(u8, u16, u16); 4] = [(0, 403, 0x4096), (1, 407, 0x7FEE), (2, 261, 0xEB53), (3, 378, 0x516D)];
    const EXPECT4: &[u8] = b"0 403 0x4096\n1 407 0x7FEE\n2 261 0xEB53\n3 378 0x516D\n";

    /// The stock cartridge: a token every 100 frames, Select toggles the Inspector.
    fn stock() -> Fake {
        let mut last = 0u8;
        Fake::new(Box::new(move |frame, mem, pad| {
            mem.insert((Mem::Cpu, 0x51), 1);
            if pad & 0x20 != 0 && last & 0x20 == 0 {
                let view = mem.get(&(Mem::Cpu, 0x88)).copied().unwrap_or(0);
                mem.insert((Mem::Cpu, 0x88), view ^ 1);
            }
            last = pad;
            match frame {
                f @ (100 | 200 | 300 | 400) => {
                    let (pos, id, crc) = STOCK[(f / 100 - 1) as usize];
                    vec![emit(f - 1, mem, DIAG, pos, id, crc)]
                }
                _ => Vec::new(),
            }
        }))
    }

    fn judge(script: Script, emu: &mut dyn Emu, case: &Case) -> (i32, String) {
        let v = run(script, emu, case).unwrap();
        (v.code, v.receipt)
    }

    fn reason(receipt: &str) -> String {
        receipt.lines().find_map(|l| l.trim().strip_prefix("\"reason\": \"")).unwrap_or("").trim_end_matches("\",").to_string()
    }

    #[test]
    fn stock_token_only_and_its_controls() {
        let fx = Fixture::new();
        let (code, receipt) = judge(Script::Verify, &mut stock(), &fx.case("token-only", EXPECT4, None, 6000));
        assert_eq!((code, reason(&receipt).as_str()), (0, "all expected tuples matched"));
        let bad = b"0 403 0x4097\n1 407 0x7FEE\n2 261 0xEB53\n3 378 0x516D\n";
        let (code, receipt) = judge(Script::Verify, &mut stock(), &fx.case("token-only", bad, None, 6000));
        assert_eq!(code, 3);
        assert!(reason(&receipt).starts_with("tuple mismatch at row #1: got (pos=0 id=403 crc=0x4096)"));
        let swapped = b"1 407 0x7FEE\n0 403 0x4096\n2 261 0xEB53\n3 378 0x516D\n";
        assert_eq!(judge(Script::Verify, &mut stock(), &fx.case("token-only", swapped, None, 6000)).0, 3);
        let (code, receipt) = judge(Script::Verify, &mut stock(), &fx.case("token-only", EXPECT4, None, 350));
        assert_eq!((code, reason(&receipt).as_str()), (6, "timeout after 350 frames (matched 3/4 tuples, phase=0)"));
        let (code, receipt) = judge(Script::Verify, &mut stock(), &fx.case("token-only", b"", None, 6000));
        assert_eq!(code, 2);
        assert!(reason(&receipt).starts_with("expected tuple file contains 0 rows"));
    }

    #[test]
    fn stock_controller_and_its_controls() {
        let fx = Fixture::new();
        let plan = "1250 0x20\n1254 0x00\n1280 0x40\n1284 0x00\n1310 0x20\n1314 0x00\n";
        let mut emu = stock();
        let (code, receipt) = judge(Script::Verify, &mut emu, &fx.case("controller", EXPECT4, Some(plan), 6000));
        assert_eq!(code, 0, "{receipt}");
        assert!(receipt.contains("\"frame_terminal_before\": 210,") && receipt.contains("\"frame_inspector\": 1251,"));
        assert_eq!(emu.pads, vec![(1250, 0x20), (1254, 0), (1280, 0x40), (1284, 0), (1310, 0x20), (1314, 0)]);
        assert_eq!(emu.shots, 3);
        // A valid plan without Select still matches every token but fails the controller verdict.
        let (code, receipt) = judge(Script::Verify, &mut stock(), &fx.case("controller", EXPECT4, Some("250 0x08\n254 0x00\n"), 4600));
        assert_eq!(code, 5);
        assert!(reason(&receipt).starts_with("controller verdict failed after 4600 frames: matched 4/4 tokens"));
        let mut missing = fx.case("controller", EXPECT4, None, 6000);
        missing.input = Some(fx.dir.0.join("does_not_exist.txt"));
        let (code, receipt) = judge(Script::Verify, &mut stock(), &missing);
        assert_eq!(code, 2);
        assert!(reason(&receipt).starts_with("controller mode cannot open TOKENS4NES_INPUT_FILE"));
        let (code, receipt) = judge(Script::Verify, &mut stock(), &fx.case("controller", EXPECT4, Some("not_a_frame garbage\n"), 6000));
        assert_eq!((code, reason(&receipt).as_str()), (2, "malformed pad event at line 1: not_a_frame garbage"));
    }

    #[test]
    fn pad_plans_fail_closed() {
        assert_eq!(parse_pad_plan("# c\n10 0x80\n12 0x00\n").unwrap().into_iter().collect::<Vec<_>>(), vec![(10, 0x80), (12, 0)]);
        assert!(parse_pad_plan("10 0x80\n").unwrap_err().contains("at least one press and release"));
        assert!(parse_pad_plan("10 0x80\n10 0x00\n").unwrap_err().contains("invalid frame order"));
        assert!(parse_pad_plan("10 0x180\n12 0x00\n").unwrap_err().contains("invalid frame order or mask at line 1"));
        assert!(parse_pad_plan("10 80\n").unwrap_err().contains("malformed pad event at line 1"));
    }

    #[test]
    fn kit_routes_and_wrong_screen() {
        let fx = Fixture::new();
        let kit = |screen: &str| {
            let screen = screen.to_string();
            Fake::new(Box::new(move |frame, mem, _| {
                mem.insert((Mem::Cpu, 0x51), 1);
                mem.insert((Mem::Cpu, 0xA0), if frame > 230 { 2 } else { 0 });
                put(mem, Mem::Ppu, 0x2100, screen.as_bytes());
                if frame == 300 { vec![emit(299, mem, DIAG, 2, 385, 0x1234)] } else { Vec::new() }
            }))
        };
        let pads = Some("220 0x80\n222 0x00\n");
        let (code, receipt) = judge(Script::Verify, &mut kit("MILL SQUARE"), &fx.case("kit-live", b"#screen MILL SQUARE\n2 385 0x1234\n", pads, 900));
        assert_eq!(code, 0);
        assert!(receipt.starts_with("kit-observation-v1\nkit-live\npass\ncontroller route and expected screen: MILL SQUARE\n900\n1\n2 385 1234 1 0\n"));
        let (code, receipt) = judge(Script::Verify, &mut kit("MILL SQUARE"), &fx.case("kit-live", b"#screen ABSENT ROUTE CONTROL\n2 385 0x1234\n", pads, 900));
        assert_eq!((code, receipt.lines().nth(3)), (5, Some("kit screen missing: ABSENT ROUTE CONTROL")));
        let (code, receipt) = judge(Script::Verify, &mut kit("MILL SQUARE"), &fx.case("kit-live", b"#screen MILL SQUARE\n2 385 0x1235\n", pads, 900));
        assert_eq!(code, 3);
        assert!(receipt.lines().nth(3).unwrap().starts_with("tuple mismatch at row #1:"));
        let (code, receipt) = judge(Script::Verify, &mut kit("MILL SQUARE"), &fx.case("kit-authored", b"#screen MILL SQUARE\n", pads, 900));
        assert_eq!((code, receipt.lines().nth(3)), (3, Some("unexpected extra token #1 (pos=2 id=385)")));
        // An authored route must never enter the busy state.
        let mut busy = kit("MILL SQUARE");
        busy.step = Box::new(|frame, mem, _| { mem.insert((Mem::Cpu, 0x51), 1); mem.insert((Mem::Cpu, 0xA0), if frame > 230 { 2 } else { 0 }); Vec::new() });
        let (code, receipt) = judge(Script::Verify, &mut busy, &fx.case("kit-authored", b"#screen MILL SQUARE\n", pads, 900));
        assert_eq!((code, receipt.lines().nth(3)), (5, Some("kit runtime lifecycle differed from requested route")));
    }

    /// A turtle that moves on pad edges: Right steps east, Up steps north, Down tucks.
    fn turtle() -> Fake {
        let (mut last, mut x, mut y, mut rights, mut tucked) = (0u8, 3u8, 0u8, 0u8, 0u8);
        Fake::new(Box::new(move |_, mem, pad| {
            let pressed = pad & !last;
            last = pad;
            if pressed & 0x01 != 0 { x += 1; rights += 1; }
            if pressed & 0x02 != 0 { x -= 1; }
            if pressed & 0x08 != 0 { y += 1; }
            if pressed & 0x04 != 0 { tucked = 1; }
            put(mem, Mem::Cpu, 0xB0, &[x, 0, y, tucked]);
            mem.insert((Mem::Cpu, 0xB5), 1);
            mem.insert((Mem::Cpu, 0xBF), rights.min(2));
            Vec::new()
        }))
    }

    #[test]
    fn turtle_motion_controls_name_their_frames() {
        let fx = Fixture::new();
        for (mode, frame) in [("turtle-dropped", 405), ("turtle-untucked", 555)] {
            let (code, receipt) = judge(Script::Scenarios, &mut turtle(), &fx.case(mode, b"1,2,3,4", None, 7000));
            assert_eq!((code, receipt), (5, format!("motion mismatch at frame {frame}\n")));
        }
        // The full walk passes every motion edge and then needs the journal.
        let (code, receipt) = judge(Script::Scenarios, &mut turtle(), &fx.case("turtle-walk", b"1,2,3,4", None, 7000));
        assert_eq!((code, receipt.as_str()), (5, "journal or saved walk mismatch\n"));
    }

    #[test]
    fn club_stale_tag_fails() {
        let fx = Fixture::new();
        let mut emu = Fake::new(Box::new(|_, mem, _| {
            put(mem, Mem::Ppu, 0x2100, b"HECKLER ALL-AGES");
            Vec::new()
        }));
        let (code, receipt) = judge(Script::Scenarios, &mut emu, &fx.case("club-stale", b"", None, 7000));
        assert_eq!((code, receipt.as_str()), (5, "previous room tag survived\n"));
    }

    /// Comet lanes: Down moves to the next lane, A scores ten.
    fn comet_game(drop_score: bool) -> Fake {
        let (mut last, mut lane, mut score) = (0u8, 0u8, 0u8);
        Fake::new(Box::new(move |_, mem, pad| {
            let pressed = pad & !last;
            last = pad;
            if pressed & 0x04 != 0 { lane += 1; }
            if pressed & 0x80 != 0 && !drop_score { score += 10; }
            put(mem, Mem::Cpu, 0xB1, &[lane]);
            mem.insert((Mem::Cpu, 0xB5), score);
            mem.insert((Mem::Cpu, 0x46), 1);
            Vec::new()
        }))
    }

    #[test]
    fn comet_dropped_input_names_frame_144() {
        let fx = Fixture::new();
        let (code, receipt) = judge(Script::Comet, &mut comet_game(false), &fx.case("comet-dropped-input", b"", None, 7000));
        assert_eq!((code, receipt.as_str()), (5, "gameplay edge mismatch at frame 144\n"));
        let (code, receipt) = judge(Script::Comet, &mut comet_game(true), &fx.case("comet-on", b"", None, 7000));
        assert_eq!((code, receipt.as_str()), (5, "gameplay edge mismatch at frame 136\n"));
        // All four edges hold; the shift then reaches thirty with no sign-off on screen.
        let (code, receipt) = judge(Script::Comet, &mut comet_game(false), &fx.case("comet-on", b"", None, 7000));
        assert_eq!((code, receipt.as_str()), (5, "sign-off missing\n"));
    }

    #[test]
    fn museum_wrong_clue_is_step_nine() {
        let steps = museum_steps(false);
        assert!(matches!(steps[8], ("a", MuseumCheck::Clue { case: 1, exhibit: 1, seen: [true, true, false] })));
        assert!(matches!(steps[6], ("start", MuseumCheck::Hint { exhibit: 0, fact: 1 })));
        assert_eq!(steps.iter().filter(|s| matches!(s.1, MuseumCheck::Clue { .. })).count(), 18);
        assert_eq!(steps.iter().filter(|s| matches!(s.1, MuseumCheck::WrongAccusation)).count(), 6);
        assert!(matches!(museum_steps(true)[0], ("select", MuseumCheck::ModelToggle)));
        // A screen that never shows the first wrong accusation fails at step 3.
        let fx = Fixture::new();
        let mut emu = Fake::new(Box::new(|frame, mem, _| {
            mem.insert((Mem::Cpu, 0xB1), if frame < 240 { 1 } else { 2 });
            Vec::new()
        }));
        let (code, receipt) = judge(Script::Museum, &mut emu, &fx.case("museum-wrong-clue", b"", None, 7000));
        assert_eq!((code, receipt.as_str()), (5, "wrong accusation at step 3\n"));
    }

    #[test]
    fn studio_wrong_mode_and_wrong_token() {
        let fx = Fixture::new();
        // Shows exactly what each token-mode check wants; IDs for "The moon" differ.
        let tokens = |frame: u32, mem: &mut HashMap<(Mem, u16), u8>| {
            let step = frame.saturating_sub(220) / 30;
            let prompt: &[u8] = if step >= 6 { b"The moon" } else { b"Hi!" };
            put(mem, Mem::Cpu, 0x231, prompt);
            mem.insert((Mem::Cpu, 0x241), prompt.len() as u8);
            put(mem, Mem::Ppu, 0x2000, &[b"YOU:", prompt, b"_"].concat());
            mem.insert((Mem::Cpu, 0x230), 2);
            put(mem, Mem::Cpu, 0x200, &[1, 0, if step >= 6 { 7 } else { 9 }, 0]);
        };
        let mut emu = Fake::new(Box::new(move |frame, mem, _| { tokens(frame, mem); Vec::new() }));
        let fixture = b"Hi!|1 9\nThe moon|1 8\nThe moon#|1 8 3\n";
        let (code, receipt) = judge(Script::Studio, &mut emu, &fx.case("studio-wrong-token", fixture, None, 2500));
        assert_eq!((code, receipt.as_str()), (3, "token mismatch at step 6\n"));
        let mut blank = Fake::new(Box::new(|_, _, _| Vec::new()));
        let (code, receipt) = judge(Script::Studio, &mut blank, &fx.case("studio-editor", b"", None, 2500));
        assert_eq!((code, receipt.as_str()), (5, "step 7 field 2 expected 1\n"));
    }

    #[test]
    fn packed_head_rows_and_wrong_control() {
        let fx = Fixture::new();
        let rows = packed_head_rows(64, false);
        assert_eq!(packed_head_rows(64, true)[511], rows[511].wrapping_add(1));
        assert_eq!(&rows[..3], &[0, (0..64).map(|c| (c * 41) % 256 - 128).sum::<i64>() as u16,
            (-(0..64).map(|c| (c * 41) % 256 - 128).sum::<i64>()) as u16]);
        let make = move || {
            let rows = rows.clone();
            Fake::new(Box::new(move |frame, mem, _| {
                mem.insert((Mem::Cpu, 0x4F), if frame < 50 { 0 } else { 255 });
                for (i, r) in rows.iter().enumerate() {
                    put(mem, Mem::Cpu, 0x6000 + 2 * i as u16, &r.to_le_bytes());
                }
                Vec::new()
            }))
        };
        assert_eq!(judge(Script::PackedHead, &mut make(), &fx.case("head-64-exact", b"", None, 2000)).1, "512 exact accumulators\n");
        assert_eq!(judge(Script::PackedHead, &mut make(), &fx.case("head-64-wrong", b"", None, 2000)), (3, "wrong accumulator 511\n".into()));
    }

    #[test]
    fn witness_roof_imagine_booth_and_components_fail_closed() {
        let fx = Fixture::new();
        let mut station = Fake::new(Box::new(|_, mem, _| {
            put(mem, Mem::Cpu, 0x9C, &[1, 1]);
            mem.insert((Mem::Cpu, 0xB0), 3);
            put(mem, Mem::Ppu, 0x22C2, b"MIRA: 3 TAPS CUED MY TAPE.  ");
            Vec::new()
        }));
        assert_eq!(judge(Script::Witness, &mut station, &fx.case("witness-en", b"", None, 700)).1, "station row exact\n");
        station.frame = 0;
        assert_eq!(judge(Script::Witness, &mut station, &fx.case("witness-ja-wrong", b"", None, 700)), (4, "incomplete two-call route\n".into()));

        let mut court = Fake::new(Box::new(|frame, mem, _| {
            put(mem, Mem::Ppu, 0x2046, b"TIN ROOF RALLY");
            if frame > 100 { put(mem, Mem::Ppu, 0x2166, b"VISITORS WIN"); }
            Vec::new()
        }));
        let roof = fx.case("roof", b"ROOF CHAMPIONS!", None, 2300);
        assert_eq!(judge(Script::Roof, &mut court, &roof), (3, "wrong match outcome\n".into()));

        let tiles: Vec<u8> = (0..=255).collect();
        let picture = tiles.clone();
        let mut canvas = Fake::new(Box::new(move |_, mem, _| {
            put(mem, Mem::Ppu, 0x2103, b"CAT");
            mem.insert((Mem::Cpu, 0x10), 2);
            for y in 0..16u16 {
                put(mem, Mem::Ppu, 0x2108 + 32 * y, &picture[usize::from(16 * y)..usize::from(16 * y + 16)]);
            }
            Vec::new()
        }));
        let mut wrong = tiles.clone();
        wrong[0] ^= 1;
        assert_eq!(judge(Script::Imagine, &mut canvas, &fx.case("imagine", &wrong, None, 420)), (3, "wrong visible tile\n".into()));
        canvas.frame = 0;
        assert_eq!(judge(Script::Imagine, &mut canvas, &fx.case("imagine", &tiles, None, 420)), (0, "256 exact visible tiles\n".into()));

        let mut mouth = Fake::new(Box::new(|frame, mem, _| {
            if frame >= 70 { mem.insert((Mem::Cpu, 0x19), 1); mem.insert((Mem::Cpu, 0x17), 4); put(mem, Mem::Ppu, 0x214F, &[0xC7, 0xC8]); }
            Vec::new()
        }));
        assert_eq!(judge(Script::Booth, &mut mouth, &fx.case("booth", b"4 200\n", None, 300)), (3, "phone or pose mismatch\n".into()));

        let mut game = Fake::new(Box::new(|_, mem, _| {
            mem.insert((Mem::Cpu, 0x46), 2);
            mem.insert((Mem::Cpu, 0x47), 2);
            put(mem, Mem::Cpu, 0x500, &[5, 6]);
            put(mem, Mem::Ppu, 0x20C5, b"DELIVERED");
            Vec::new()
        }));
        assert_eq!(judge(Script::GameComponents, &mut game, &fx.case("speech-game", &[5, 7], None, 720)), (3, "wrong game output\n".into()));
        game.frame = 0;
        assert_eq!(judge(Script::GameComponents, &mut game, &fx.case("speech-game", &[5, 6], None, 720)), (0, "game output verified\n".into()));
    }

    #[test]
    fn music_and_producer_controls() {
        let fx = Fixture::new();
        const SCORE: &[(u16, u16)] = &[(0xB1, 1), (0x210, 0x100)];
        let mut deck = Fake::new(Box::new(|frame, mem, _| {
            if frame != 300 { return Vec::new(); }
            put_word(mem, 0x25F, 0x260, 400);
            mem.insert((Mem::Cpu, 0x25A), 15);
            mem.insert((Mem::Cpu, 0x21F), 7);
            vec![event(299, 0x264, 1, &[], mem), event(299, 0x263, 1, SCORE, mem)]
        }));
        let fixture = b"400 15 6\n401 11 7\n402 13 9\n403 9 3\n";
        assert_eq!(judge(Script::Music, &mut deck, &fx.case("music-bad-note", fixture, None, 6250)), (5, "music score mismatch at revision 1\n".into()));

        let mut idle = Fake::new(Box::new(|_, _, _| Vec::new()));
        assert_eq!(judge(Script::Producer, &mut idle, &fx.case("producer-missing-cancel", b"", None, 6500)),
            (5, "admitted request never canceled\n".into()));
        assert!(idle.pads.contains(&(230, 0x01)) && idle.pads.contains(&(233, 0)));
    }

    #[test]
    fn stock_editor_and_story_card_identity_controls() {
        let fx = Fixture::new();
        let editor = || {
            let mut screen_open = false;
            Fake::new(Box::new(move |frame, mem, pad| {
                if pad == 0x01 { screen_open = true; }
                if screen_open { put(mem, Mem::Ppu, 0x20A2, b"PROMPT EDITOR"); }
                if pad == 0x80 { put(mem, Mem::Ppu, 0x20E2, b"A"); }
                if pad == 0x10 {
                    put(mem, Mem::Cpu, 0x67D0, &[2, 1, 0, 65, 0]);
                    return vec![emit(frame - 1, mem, EDITOR, 1, 300, 77)];
                }
                Vec::new()
            }))
        };
        let good = b"A|1 65|300|77|A dog\nAb|1 66|1|1|Ab\nAb#|1|1|1|Ab#\n";
        let bad = b"A|1 64|300|77|A dog\nAb|1 66|1|1|Ab\nAb#|1|1|1|Ab#\n";
        let (code, receipt) = judge(Script::StockEditor, &mut editor(), &fx.case("stock-editor", bad, None, 18000));
        assert_eq!((code, receipt.lines().next()), (3, Some("prompt ID mismatch: A")));
        assert!(receipt.contains("A type_to_visible="));
        let (code, receipt) = judge(Script::StockEditor, &mut editor(), &fx.case("stock-editor", good, None, 18000));
        assert_eq!((code, receipt.lines().next()), (6, Some("frame limit: live case 1")));

        // Story cards: the menu appears with feedback, then the first live token is wrong.
        let mut cards = Fake::new(Box::new(|frame, mem, _| {
            if frame >= 221 { put(mem, Mem::Ppu, 0x22C2, b"OPENING CARDS"); }
            if frame >= 222 { put(mem, Mem::Ppu, 0x2082, b"TINY POSTCARDS"); }
            Vec::new()
        }));
        let fixture = b"The bird flew\n12 34\nTEXT away.\nRECALL 1 2\nNEXT 5 6\n";
        let (code, receipt) = judge(Script::StoryCards, &mut cards, &fx.case("card-wrong", fixture, None, 42000));
        // With no further screens the walk stalls in the untwist phase and times out.
        assert_eq!((code, receipt.as_str()), (6, "timeout in untwist\n"));
        let mut late = Fake::new(Box::new(|frame, mem, _| {
            if frame >= 225 { put(mem, Mem::Ppu, 0x22C2, b"OPENING CARDS"); }
            if frame >= 230 { put(mem, Mem::Ppu, 0x2082, b"TINY POSTCARDS"); }
            Vec::new()
        }));
        let (code, receipt) = judge(Script::StoryCards, &mut late, &fx.case("card-sky", fixture, None, 42000));
        assert_eq!((code, receipt.as_str()), (3, "missing immediate card feedback\n"));
    }

    fn midnight_case(fx: &Fixture, text: &str, crc: u16, ending: i32) -> Case {
        let mut case = fx.case("midnight", b"", Some("1 0x80\n3 0x00\n"), 100);
        let trace = fx.file("answer", b"2 10 100\n3 11 101\n4 12 102\n5 13 51744\n");
        case.midnight = Some(MidnightExpect { ending, tokens: 4, crc, text: text.into(), amber: false, cancel: false, trace: Some(trace), fragment: "was".into() });
        case
    }

    fn midnight_game(glyph_damage: bool) -> Fake {
        Fake::new(Box::new(move |frame, mem, _| {
            mem.insert((Mem::Cpu, 0x51), 1);
            mem.insert((Mem::Cpu, 0xB0), if frame < 20 { 0 } else if frame < 60 { 2 } else { 4 });
            put(mem, Mem::Ppu, 0x2000 + 5 * 32 + 4, &[0x9F, 0x94, 0x93]);
            put(mem, Mem::Ppu, 0x2300, b"it was");
            for (tile, rows) in [(0x9Fu16, [60u8, 0, 56, 0, 0, 126, 0, 0]), (0x8B, [96, 16, 96, 2, 4, 24, 96, 0])] {
                put(mem, Mem::Ppu, tile * 16, &rows);
                put(mem, Mem::Ppu, tile * 16 + 8, &rows);
            }
            if glyph_damage { mem.insert((Mem::Ppu, 0x9F * 16), 61); }
            match frame {
                f @ 30..=33 => {
                    let n = (f - 30) as u16;
                    vec![emit(f - 1, mem, MIDNIGHT, 2 + n as u8, 10 + n, if n == 3 { 0xCA20 } else { 100 + n })]
                }
                _ => Vec::new(),
            }
        }))
    }

    #[test]
    fn midnight_controls() {
        let fx = Fixture::new();
        let run_case = |emu: &mut Fake, case: &Case| -> (i32, String) {
            let v = run(Script::Midnight, emu, case).unwrap();
            let reason = v.receipt.split("\"reason\":\"").nth(1).unwrap().split('"').next().unwrap().to_string();
            (v.code, reason)
        };
        assert_eq!(run_case(&mut midnight_game(false), &midnight_case(&fx, "tiles:9F9493", 0xCA20, 0)),
            (0, "verified gs=4 end=0 toks=4 crc=0xCA20".into()));
        assert_eq!(run_case(&mut midnight_game(false), &midnight_case(&fx, "tiles:9F9493", 0xCA21, 0)),
            (3, "final CRC mismatch: got 0xCA20 expected 0xCA21".into()));
        assert_eq!(run_case(&mut midnight_game(false), &midnight_case(&fx, "tiles:FFFFFFFFFFFF", 0xCA20, 0)),
            (4, "required kana absent from title-safe rows".into()));
        assert_eq!(run_case(&mut midnight_game(true), &midnight_case(&fx, "tiles:9F9493", 0xCA20, 0)),
            (4, "wrong kana glyph pattern in PPU".into()));
        assert_eq!(run_case(&mut midnight_game(false), &midnight_case(&fx, "tiles:9F9493", 0xCA20, 1)),
            (4, "ending mismatch: gs=4 ending=0 expected gs=4 ending=1".into()));
        let mut cancel = midnight_case(&fx, "", 0, 1);
        cancel.midnight.as_mut().unwrap().trace = None;
        assert_eq!(run_case(&mut midnight_game(false), &cancel), (3, "unexpected position, token or CRC at emission 1".into()));
    }

    #[test]
    fn painter_and_guide_controls() {
        let fx = Fixture::new();
        let scenes: String = (0..9).map(|i| format!("{} {} {:04X}\n", i / 3, i % 3, 0x1234)).collect();
        let mut canvas = Fake::new(Box::new(|frame, mem, _| {
            mem.insert((Mem::Ppu, 0x873), 0xFF);
            if (300..=303).contains(&frame) { vec![event(frame - 1, 0x4F, 0x80, &[], mem)] } else { Vec::new() }
        }));
        assert_eq!(judge(Script::Painter, &mut canvas, &fx.case("painter-wrong-crc", scenes.as_bytes(), None, 60000)),
            (5, "postcard CRC mismatch at scene 1\n".into()));

        // The wrong-fact guide sees the true pier fact after one model emission.
        let mut board = Fake::new(Box::new(|frame, mem, _| {
            let step = if frame < 230 { 0 } else if frame < 300 { 1 } else if frame < 400 { 2 } else if frame < 500 { 3 } else { 4 };
            mem.insert((Mem::Cpu, 0xB0), [0, 0, 0, 1, 1][step]);
            mem.insert((Mem::Cpu, 0x202), [0, 0, 1, 0, 2][step]);
            let text: &[u8] = [&b"POSTS: LIVE TOWN CRIER"[..], b"POSTS: LIVE TOWN CRIER", b"M1: MILL OPENS AT DAWN.",
                b"HARBOR PIER", b"P2: JO MENDS THE NETS."][step];
            for a in 0x2000..0x2400 { mem.insert((Mem::Ppu, a), b' '); }
            put(mem, Mem::Ppu, 0x2100, text);
            if frame == 260 || frame == 460 { vec![event(frame - 1, 0x4F, 0x80, &[], mem)] } else { Vec::new() }
        }));
        assert_eq!(judge(Script::Guide, &mut board, &fx.case("guide-wrong-fact", b"", None, 20000)),
            (5, "wrong source passage at step 4\n".into()));
    }
}
