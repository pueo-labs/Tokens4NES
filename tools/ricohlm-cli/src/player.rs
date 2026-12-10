//! Versioned local pad input and visible-frame observations for two kit games.
use crate::{nes2::sha256_hex, nes_emu::PadSession};
use serde::Deserialize;
use serde_json::{json, Value};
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
    Screen {},
    Pause {},
    Leave {},
}

struct Player {
    pad: PadSession,
    seq: u64,
    previous: String,
    paced: bool,
}

impl Player {
    fn command(&mut self, input: Input) -> Result<(Value, bool), String> {
        if self.seq != input.seq || self.pad.frame() != input.frame {
            return Err("stale frame or sequence".into());
        }
        let mut pixels = false;
        let mut leave = false;
        match input.action {
            Action::Advance { mask, frames } => {
                if !(1..=120).contains(&frames) || mask & 3 == 3 || mask & 12 == 12 {
                    return Err("use 1..120 frames and compatible pad directions".into());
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
            Action::Screen {} => pixels = true,
            Action::Pause {} => self.pad.release(),
            Action::Leave {} => {
                self.pad.release();
                leave = true;
            }
        }
        let png = self.pad.screen()?;
        let digest = sha256_hex(&png);
        let mut response = json!({"v":1,"seq":input.seq,"frame":self.pad.frame(),"screen_sha256":digest,
            "changed": self.previous!=digest,"held":0});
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
        if n > 1024 {
            player.pad.release();
            return Err("controller input exceeds 1024 bytes".into());
        }
        let parsed = serde_json::from_slice::<Input>(&line)
            .map_err(|_| "invalid controller request".to_string());
        match parsed.and_then(|q| player.command(q)) {
            Ok((reply, leave)) => {
                send(&mut output, &reply)?;
                if leave {
                    return Ok(());
                }
            }
            Err(error) => {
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

pub fn verify(root: &Path) -> Result<(), String> {
    for (cart, taps, finish, expected) in [
        (
            "notice_board",
            &[(200, 4), (212, 32), (224, 128), (236, 1)][..],
            248,
            "adac035a97035744208456938f0e21a1b631786915df61333872e053b949a4c3",
        ),
        (
            "comet_dispatch",
            &[(231, 128), (243, 4), (281, 128), (293, 4), (331, 128)][..],
            393,
            "e2d7618bee18eab2433037111a093cbdcbbdc6cee0466bde27ef1cf5ca9b0b76",
        ),
    ] {
        let path = root.join("build").join(crate::kit_rom_name(cart));
        let rom = fs::read(&path).map_err(|e| e.to_string())?;
        let mut delays = Vec::new();
        for start in 210..218 {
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
        println!("{cart} one-frame Down, eight matched no-input controls, first changed display after {delays:?} frames");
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
        for q in requests {
            stream.push_str(&format!("{q}\n"));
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
        for err in &replies[1..6] {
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
            .chunks_exact(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        if replies[6..]
            .iter()
            .any(|r| r.get("error").is_some() || r["held"] != 0)
            || last["screen_sha256"] != expected
            || sha256_hex(&bytes) != expected
            || last["frame"] != finish
            || last["changed"] != false
        {
            return Err(format!("{cart} lost the visible controller route: {last}"));
        }
        println!("{cart} frame {finish}, verified RGB screen {expected}; stale, conflicting, overlong and hidden-state requests rejected");
    }
    Ok(())
}
