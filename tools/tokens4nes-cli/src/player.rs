//! Versioned local pad input and visible-frame observations for two kit games.
mod lanes;
use crate::{nes_emu::PadSession, nes2::sha256_hex};
use lanes::Lanes;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, BufRead, Read, Write},
    path::Path,
    time::{Duration, Instant},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    seq: u64,
    frame: u32,
    action: Action,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Advance { mask: u8, frames: u32 },
    WaitChange { frames: u32 },
    LaneView {},
    Screen {},
    Pause {},
    Leave {},
}

struct Player {
    pad: PadSession,
    seq: u64,
    previous: String,
    paced: bool,
    dispatch: bool,
}

enum CommandError {
    Rejected(&'static str),
    Stopped(String),
}

impl From<String> for CommandError {
    fn from(error: String) -> Self {
        Self::Stopped(error)
    }
}

impl Player {
    fn command(&mut self, input: Input) -> Result<(Value, bool), CommandError> {
        if self.seq != input.seq || self.pad.frame() != input.frame {
            return Err(CommandError::Rejected("stale frame or sequence"));
        }
        let mut pixels = false;
        let mut leave = false;
        let mut wait = None;
        let mut lane_view = false;
        match input.action {
            Action::Advance { mask, frames } => {
                if !(1..=120).contains(&frames) || mask & 3 == 3 || mask & 12 == 12 {
                    return Err(CommandError::Rejected(
                        "use 1..120 frames and compatible pad directions",
                    ));
                }
                if self.paced {
                    let start = Instant::now();
                    for frame in 1..=frames {
                        self.pad.advance(mask, 1)?;
                        let deadline = Duration::from_secs_f64(f64::from(frame) / 60.0988);
                        std::thread::sleep(deadline.saturating_sub(start.elapsed()));
                    }
                } else {
                    self.pad.advance(mask, frames)?;
                }
            }
            Action::WaitChange { frames } => {
                if !(1..=120).contains(&frames) {
                    return Err(CommandError::Rejected("use 1..120 frames"));
                }
                let start = Instant::now();
                let before = self.pad.pixels();
                for elapsed in 1..=frames {
                    self.pad.advance(0, 1)?;
                    if self.paced {
                        let deadline = Duration::from_secs_f64(f64::from(elapsed) / 60.0988);
                        std::thread::sleep(deadline.saturating_sub(start.elapsed()));
                    }
                    let changed = self.pad.pixels() != before;
                    if changed || elapsed == frames {
                        wait = Some(json!({"elapsed":elapsed,"visible_change":changed}));
                        break;
                    }
                }
            }
            Action::LaneView {} => {
                if !self.dispatch {
                    return Err(CommandError::Rejected(
                        "lane view is available for Comet Dispatch",
                    ));
                }
                lane_view = true;
            }
            Action::Screen {} => pixels = true,
            Action::Pause {} => self.pad.release(),
            Action::Leave {} => {
                self.pad.release();
                leave = true;
            }
        }
        let frame = self.pad.pixels();
        let png = crate::nes_emu::png_rgb24::<1>(&frame)?;
        let digest = sha256_hex(&png);
        let mut response = json!({"v":1,"seq":input.seq,"frame":self.pad.frame(),"screen_sha256":digest,
            "changed": self.previous!=digest,"held":0});
        if lane_view {
            response["lanes"] = Lanes::read(&frame).view();
        }
        if let Some(wait) = wait {
            response["wait"] = wait;
        }
        if pixels {
            use std::fmt::Write;
            let mut hex = String::with_capacity(png.len() * 2);
            for byte in png {
                write!(hex, "{byte:02x}").unwrap();
            }
            response["png_hex"] = hex.into();
        }
        self.previous = digest;
        self.seq += 1;
        Ok((response, leave))
    }
}

fn send(out: &mut impl Write, message: &Value) -> Result<(), String> {
    writeln!(out, "{message}")
        .and_then(|_| out.flush())
        .map_err(|e| e.to_string())
}

fn serve(
    path: &Path,
    cart: &str,
    paced: bool,
    mut input: impl BufRead,
    mut output: impl Write,
) -> Result<(), String> {
    let raw = fs::read(path).map_err(|e| e.to_string())?;
    let mut player = Player {
        pad: PadSession::open(&raw)?,
        seq: 1,
        previous: String::new(),
        dispatch: cart == "comet_dispatch",
        paced,
    };
    let sha = sha256_hex(&raw);
    send(
        &mut output,
        &json!({"v":1,"cart":cart,"rom_sha256":sha,"region":"NTSC","frame":0,"next_seq":1,"paced":paced}),
    )?;
    loop {
        let mut line = Vec::new();
        let n = (&mut input)
            .take(1025)
            .read_until(b'\n', &mut line)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            player.pad.release();
            return Ok(());
        }
        let parsed = if n > 1024 {
            if !line.ends_with(b"\n") {
                input.skip_until(b'\n').map_err(|e| e.to_string())?;
            }
            Err(CommandError::Rejected(
                "controller input exceeds 1024 bytes",
            ))
        } else {
            serde_json::from_slice::<Input>(&line)
                .map_err(|_| CommandError::Rejected("invalid controller request"))
        };
        match parsed.and_then(|q| player.command(q)) {
            Ok((reply, leave)) => {
                send(&mut output, &reply)?;
                if leave {
                    return Ok(());
                }
            }
            Err(CommandError::Stopped(detail)) => {
                player.pad.release();
                send(
                    &mut output,
                    &json!({"v":1,"error":"cartridge session stopped","frame":player.pad.frame(),"held":0,"terminal":true}),
                )?;
                return Err(detail);
            }
            Err(CommandError::Rejected(error)) => {
                player.pad.release();
                send(
                    &mut output,
                    &json!({"v":1,"error":error,"frame":player.pad.frame(),"next_seq":player.seq,"held":0}),
                )?;
            }
        }
    }
}

pub fn run(root: &Path, args: &[String]) -> Result<(), String> {
    let (cart, paced) = match args {
        [cart] => (cart, false),
        [cart, flag] if flag == "--pace" => (cart, true),
        _ => return Err("player takes notice_board or comet_dispatch and optional --pace".into()),
    };
    if !matches!(cart.as_str(), "notice_board" | "comet_dispatch") {
        return Err("unknown player cartridge".into());
    }
    serve(
        &root.join("build").join(crate::kit_rom_name(cart)),
        cart,
        paced,
        io::stdin().lock(),
        io::stdout().lock(),
    )
}

/// Decode the native Screen wire format from the response, with a fixed maximum
/// scanline buffer. The protocol encoder uses one RGB24 IDAT and filter zero.
fn screen_pixels(reply: &Value) -> Result<Vec<u8>, String> {
    let hex = reply["png_hex"].as_str().ok_or("missing screen image")?;
    if hex.len() % 2 != 0 || hex.len() > 400_000 {
        return Err("invalid screen length".into());
    }
    let bytes = hex
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            std::str::from_utf8(pair)
                .ok()
                .and_then(|v| u8::from_str_radix(v, 16).ok())
                .ok_or("invalid screen hexadecimal")
        })
        .collect::<Result<Vec<_>, _>>()?;
    if bytes.len() < 57
        || sha256_hex(&bytes) != reply["screen_sha256"]
        || bytes.get(..8) != Some(b"\x89PNG\r\n\x1a\n")
        || bytes.get(8..16) != Some(b"\0\0\0\rIHDR")
        || bytes[16..29] != [0, 0, 1, 0, 0, 0, 0, 240, 8, 2, 0, 0, 0]
        || &bytes[37..41] != b"IDAT"
        || &bytes[bytes.len() - 12..bytes.len() - 4] != b"\0\0\0\0IEND"
    {
        return Err("invalid native screen or digest".into());
    }
    let size = u32::from_be_bytes(bytes[33..37].try_into().unwrap()) as usize;
    if size != bytes.len() - 57 {
        return Err("invalid image payload".into());
    }
    let mut decoder = flate2::read::ZlibDecoder::new(&bytes[41..41 + size]);
    let mut pixels = Vec::with_capacity(256 * 240 * 3);
    let mut line = [0u8; 769];
    for _ in 0..240 {
        decoder.read_exact(&mut line).map_err(|e| e.to_string())?;
        if line[0] != 0 {
            return Err("unexpected native screen filter".into());
        }
        pixels.extend_from_slice(&line[1..]);
    }
    if decoder.read(&mut line).map_err(|e| e.to_string())? != 0 {
        return Err("excess image scanlines".into());
    }
    Ok(pixels)
}

fn visible_pilot(rom: &[u8], assisted: bool, start: u32) -> Result<(u32, Vec<(u32, u8)>), String> {
    let mut player = Player {
        pad: PadSession::open(rom)?,
        seq: 1,
        previous: String::new(),
        paced: false,
        dispatch: true,
    };
    player.pad.advance(0, start)?;
    let mut actions = Vec::new();
    let mut bytes = 0usize;
    let mut observations = 0;
    while player.pad.frame() < 440 {
        let frame = player.pad.frame();
        // The pixel client sees the normal screen. The companion receives only
        // geometry extracted from those same pixels with the public LaneView command.
        let input = if assisted {
            let (reply, _) = player
                .command(Input {
                    seq: player.seq,
                    frame,
                    action: Action::LaneView {},
                })
                .map_err(|_| "lane view rejected")?;
            bytes += reply.to_string().len() + 1;
            let v = &reply["lanes"];
            if v["score_matches_target"] == true {
                break;
            }
            match (
                v["selected_lane"].as_u64(),
                v["comet"]["lane"].as_u64(),
                v["comet"]["column"].as_u64(),
                v["gate_column"].as_u64(),
            ) {
                (Some(p), Some(l), Some(x), Some(g)) if p == l && x >= g => 128,
                (Some(p), Some(l), Some(_), Some(_)) if p < l => 4,
                (Some(p), Some(l), Some(_), Some(_)) if p > l => 8,
                _ => 0,
            }
        } else {
            let (reply, _) = player
                .command(Input {
                    seq: player.seq,
                    frame,
                    action: Action::Screen {},
                })
                .map_err(|_| "ordinary screen rejected")?;
            bytes += reply.to_string().len() + 1;
            let state = Lanes::read(&screen_pixels(&reply)?);
            if state.complete {
                break;
            }
            state.input()
        };
        observations += 1;
        if input != 0 {
            actions.push((frame, input));
        }
        let advance = |player: &mut Player, mask, frames| {
            player
                .command(Input {
                    seq: player.seq,
                    frame: player.pad.frame(),
                    action: Action::Advance { mask, frames },
                })
                .map(|_| ())
                .map_err(|_| "controller rejected visible pilot")
        };
        advance(&mut player, input, if input == 0 { 4 } else { 2 })?;
        if input != 0 {
            advance(&mut player, 0, 5)?;
        }
    }
    let finish = player.pad.frame();
    if finish >= 440 || actions.iter().filter(|(_, mask)| *mask == 128).count() != 3 {
        return Err(format!(
            "visible pilot missed its target, assisted {assisted}, actions {actions:?}"
        ));
    }
    if start == 0
        && (finish != 227
            || actions != [(128, 128), (135, 4), (174, 128), (181, 4), (220, 128)]
            || bytes != if assisted { 12_704 } else { 138_142 })
    {
        return Err(format!(
            "cold observation receipt changed: {finish} {actions:?} {bytes}"
        ));
    }
    println!(
        "Comet visible pilot assisted={assisted}, start {start}, target frame {finish}, {} actions, {observations} preceding observations, {bytes} observation JSON bytes",
        actions.len()
    );
    Ok((finish, actions))
}

/// Block the next request after a visible frame, just as a slow client would.
/// The command loop reads one line at a time, so the pause starts after the
/// previous reply has been flushed, including in paced mode.
fn delayed_client(path: &Path, paced: bool) -> Result<(), String> {
    struct Delayed(&'static [u8]);
    impl Read for Delayed {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if !self.0.is_empty() {
                std::thread::sleep(Duration::from_secs(2));
            }
            self.0.read(buf)
        }
    }
    let start = b"{\"seq\":1,\"frame\":0,\"action\":{\"op\":\"advance\",\"mask\":0,\"frames\":120}}\n";
    let later = Delayed(b"{\"seq\":2,\"frame\":120,\"action\":{\"op\":\"screen\"}}\n");
    let mut out = Vec::new();
    serve(path, "comet_dispatch", paced, io::BufReader::new(start.as_slice().chain(later)), &mut out)?;
    let replies = out.lines().map(|line| {
        serde_json::from_str::<Value>(&line.map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }).collect::<Result<Vec<_>, _>>()?;
    let [_, before, after] = replies.as_slice() else {
        return Err("missing delayed client reply".into());
    };
    if before["frame"] != 120 || after["frame"] != 120 || after["changed"] != false
        || before["screen_sha256"] != after["screen_sha256"] || after["seq"] != 2
        || screen_pixels(after)?.is_empty()
    {
        return Err(format!("delayed client lost frame 120 (paced={paced})"));
    }
    println!("Comet Dispatch: frame and screen digest held across two seconds without input (paced={paced})");
    Ok(())
}

pub fn verify(root: &Path) -> Result<(), String> {
    for (cart, taps, finish, expected) in [
        (
            "notice_board",
            &[(100, 4), (112, 32), (124, 128), (136, 1)][..],
            148,
            "fea1981069624c38e2c865352a3e2d9c2a493e3c66180ef8a57c587cd648f73d",
        ),
        ("comet_dispatch",
            &[(131, 128), (143, 4), (181, 128), (193, 4), (231, 128)][..],
            293,
            "c9593ee6a061725b2664f5531a77b7ec902d91ffd83ebedf57848cc4d6377f56",
        ),
    ] {
        let path = root.join("build").join(crate::kit_rom_name(cart));
        let fixtures = root.join("test/player");
        let requests = fs::read(fixtures.join(format!("{cart}.jsonl"))).map_err(|e| e.to_string())?;
        let expected_wire = fs::read(fixtures.join(format!("{cart}.expected.jsonl")))
            .map_err(|e| e.to_string())?;
        let mut actual = Vec::new();
        serve(&path, cart, false, requests.as_slice(), &mut actual)?;
        if actual != expected_wire {
            return Err(format!("{cart} public replay differs from its versioned fixture"));
        }
        let rom = fs::read(&path).map_err(|e| e.to_string())?;
        if cart == "comet_dispatch" {
            delayed_client(&path, false)?;
            delayed_client(&path, true)?;
            let mut sample = PadSession::open(&rom)?;
            sample.advance(0, 120)?;
            let mut pixels = sample.pixels();
            let (lane, column) = Lanes::read(&pixels)
                .comet
                .ok_or("no visible comet for ambiguity test")?;
            let rows = [8usize, 11, 14];
            for dy in 0..8 {
                let begin = ((rows[lane] * 8 + dy) * 256 + (column + 4) * 8) * 3;
                let other = ((rows[(lane + 1) % 3] * 8 + dy) * 256 + (column + 4) * 8) * 3;
                pixels.copy_within(begin..begin + 24, other);
            }
            if Lanes::read(&pixels).comet.is_some() {
                return Err("ambiguous visible comets produced a companion target".into());
            }
            for start in [0, 75, 108] {
                let ordinary = visible_pilot(&rom, false, start)?;
                if visible_pilot(&rom, true, start)? != ordinary {
                    return Err("companion changed controller choices or target frame".into());
                }
            }
        }
        let mut delays = Vec::new();
        for start in 110..118 {
            let mut pressed = PadSession::open(&rom)?;
            let mut idle = PadSession::open(&rom)?;
            pressed.advance(0, start)?;
            idle.advance(0, start)?;
            let mut found = false;
            for delay in 1..=8 {
                pressed.advance(if delay == 1 { 4 } else { 0 }, 1)?;
                idle.advance(0, 1)?;
                if pressed.screen()? != idle.screen()? {
                    delays.push(delay);
                    found = true;
                    break;
                }
            }
            if !found {
                return Err(format!(
                    "{cart} Down at {start} produced no visible response within eight frames"
                ));
            }
        }
        delays.sort_unstable();
        let expected_delays = if cart == "notice_board" {
            [3, 3, 3, 3, 3, 3, 3, 3]
        } else {
            [2, 2, 2, 2, 2, 2, 3, 3]
        };
        if delays != expected_delays {
            return Err(format!("{cart} changed visible response times: {delays:?}"));
        }
        println!(
            "{cart} one-frame Down, eight matched no-input controls, first changed display after {delays:?} frames"
        );
        if cart == "notice_board" {
            let mut held = PadSession::open(&rom)?;
            let mut tapped = PadSession::open(&rom)?;
            for session in [&mut held, &mut tapped] {
                session.advance(0, 205)?;
                session.advance(4, 4)?;
                session.release();
            }
            held.advance(4, 3)?;
            tapped.advance(0, 3)?;
            for session in [&mut held, &mut tapped] {
                session.advance(4, 4)?;
                session.advance(0, 10)?;
            }
            if held.screen()? == tapped.screen()? {
                return Err("missing second tap after release".into());
            }
        }
        // Compare the assisted stop with an ordinary one-frame polling client.
        let mut watched = Player {
            pad: PadSession::open(&rom)?,
            seq: 1,
            previous: String::new(),
            paced: false,
            dispatch: cart == "comet_dispatch",
        };
        let mut baseline = PadSession::open(&rom)?;
        for session in [&mut watched.pad, &mut baseline] {
            session.advance(0, 210)?;
            session.advance(4, 1)?;
        }
        let before = baseline.screen()?;
        let mut elapsed = 0;
        while elapsed < 8 && baseline.screen()? == before {
            baseline.advance(0, 1)?;
            elapsed += 1;
        }
        let (reply, _) = watched
            .command(Input {
                seq: 1,
                frame: 211,
                action: Action::WaitChange { frames: 8 },
            })
            .map_err(|_| "visible wait rejected")?;
        if reply["wait"]["elapsed"] != elapsed
            || reply["wait"]["visible_change"] != true
            || reply["frame"] != baseline.frame()
            || reply["screen_sha256"] != sha256_hex(&baseline.screen()?)
        {
            return Err(format!(
                "{cart} assisted wait failed to stop on the first visible change"
            ));
        }
        // Check one-frame timeouts and autonomous animation without a button press.
        let mut idle = Player {
            pad: PadSession::open(&rom)?,
            seq: 1,
            previous: String::new(),
            paced: false,
            dispatch: cart == "comet_dispatch",
        };
        idle.pad.advance(0, 210)?;
        for (seq, frame) in [(1, 210), (2, 211)] {
            let before = idle.pad.pixels();
            let (reply, _) = idle
                .command(Input { seq, frame, action: Action::WaitChange { frames: 1 } })
                .map_err(|_| "idle wait rejected")?;
            // Comet moves at 211 with no input. Both games hold still at 212.
            let changed = cart == "comet_dispatch" && frame == 210;
            if (idle.pad.pixels() != before) != changed
                || reply["wait"]["visible_change"] != changed
                || reply["wait"]["elapsed"] != 1
                || reply["frame"] != frame + 1
            {
                return Err(format!("{cart} idle wait disagrees with pixels after frame {frame}"));
            }
        }
        let mut requests = Vec::new();
        let (mut seq, mut frame) = (1, 0);
        let mut push = |action: Value, frame: u32| {
            requests.push(json!({"seq":seq,"frame":frame,"action":action}));
            seq += 1;
        };
        for &(at, mask) in taps.iter().chain(std::iter::once(&(finish, 0))) {
            while frame < at {
                let n = (at - frame).min(120);
                push(json!({"op":"advance","mask":0,"frames":n}), frame);
                frame += n;
            }
            if at != finish {
                push(json!({"op":"advance","mask":mask,"frames":2}), frame);
                frame += 2;
            }
        }
        push(json!({"op":"screen"}), frame);
        push(json!({"op":"leave"}), frame);
        let mut stream = String::new();
        for invalid in [
            json!({"seq":1,"frame":1,"action":{"op":"pause"}}),
            json!({"seq":0,"frame":0,"action":{"op":"advance","mask":0,"frames":1}}),
            json!({"seq":1,"frame":0,"action":{"op":"advance","mask":12,"frames":1}}),
            json!({"seq":1,"frame":0,"action":{"op":"advance","mask":0,"frames":121}}),
            json!({"seq":1,"frame":0,"action":{"op":"screen","ram":0}}),
        ] {
            stream.push_str(&format!("{invalid}\n"));
        }
        stream.push_str(&format!("{:1024}\n", ""));
        stream.push_str(&format!("{:8192}\n", ""));
        for (i, q) in requests.into_iter().enumerate() {
            if i == 0 {
                stream.push_str(&format!("{:1023}\n", q.to_string()));
            } else {
                stream.push_str(&format!("{q}\n"));
            }
        }
        let mut output = vec![];
        serve(
            &root.join("build").join(crate::kit_rom_name(cart)),
            cart,
            false,
            stream.as_bytes(),
            &mut output,
        )?;
        let replies = output
            .split(|&b| b == b'\n')
            .filter(|line| !line.is_empty())
            .map(serde_json::from_slice::<Value>)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        for err in replies.get(1..8).ok_or("missing invalid-input receipts")? {
            if err["error"].as_str().is_none()
                || err["next_seq"] != 1
                || err["frame"] != 0
                || err["held"] != 0
            {
                return Err(format!("{cart} accepted invalid controller input"));
            }
        }
        let last = replies.last().ok_or("missing termination receipt")?;
        let screen = &replies[replies.len() - 2];
        let hex = screen["png_hex"].as_str().ok_or("missing visible frame")?;
        let bytes = hex
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        if replies[8..]
            .iter()
            .any(|r| r.get("error").is_some() || r["held"] != 0)
            || last["screen_sha256"] != expected
            || sha256_hex(&bytes) != expected
            || last["frame"] != finish
            || last["changed"] != false
        {
            return Err(format!("{cart} lost the visible controller route: {last}"));
        }
        println!(
            "{cart} frame {finish}, verified RGB screen {expected}; stale, conflicting, overlong and hidden-state requests rejected"
        );
    }
    Ok(())
}
