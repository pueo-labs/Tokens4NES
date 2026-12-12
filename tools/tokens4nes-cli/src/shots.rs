//! Scripted controller sessions that save native frames for visual review.
//!
//! Script lines (blank lines and `#` comments ignored):
//!   wait <frames>            advance with the pad released
//!   hold <buttons> <frames>  advance with buttons held (A B s=Select S=Start U D L R)
//!   tap <buttons>            hold for 2 frames, then release for 8
//!   shot <name>              write <out-dir>/<name>.png at native 256x240
use crate::nes_emu::PadSession;
use std::{fs, path::Path};

fn mask(buttons: &str) -> Result<u8, String> {
    let mut m = 0u8;
    for c in buttons.chars() {
        m |= match c {
            'A' => 0x80,
            'B' => 0x40,
            's' => 0x20,
            'S' => 0x10,
            'U' => 0x08,
            'D' => 0x04,
            'L' => 0x02,
            'R' => 0x01,
            _ => return Err(format!("unknown button '{c}' (use A B s S U D L R)")),
        };
    }
    if m & 0x03 == 0x03 || m & 0x0C == 0x0C {
        return Err("opposing directions cannot be held together".into());
    }
    Ok(m)
}

fn frames(word: Option<&str>) -> Result<u32, String> {
    let n: u32 = word
        .ok_or("missing frame count")?
        .parse()
        .map_err(|_| "frame count must be a whole number".to_string())?;
    if n == 0 || n > 216_000 {
        return Err("frame count must be 1..216000".into());
    }
    Ok(n)
}

/// Run one script line. Returns the shot name for `shot`, after which the caller
/// saves `pad.screen()`; every other operation advances the session.
pub fn step(pad: &mut PadSession, line: &str) -> Result<Option<String>, String> {
    let line = line.split('#').next().unwrap_or("").trim();
    let mut w = line.split_whitespace();
    match w.next().unwrap_or("") {
        "" => Ok(None),
        "wait" => frames(w.next()).and_then(|f| pad.advance(0, f)).map(|_| None),
        "hold" => {
            let m = mask(w.next().unwrap_or(""))?;
            frames(w.next()).and_then(|f| pad.advance(m, f)).map(|_| None)
        }
        "tap" => {
            let m = mask(w.next().unwrap_or(""))?;
            pad.advance(m, 2).and_then(|_| pad.advance(0, 8)).map(|_| None)
        }
        "shot" => {
            let name = w.next().ok_or("shot needs a name")?;
            if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return Err("shot names use letters, digits, - and _".into());
            }
            Ok(Some(name.to_string()))
        }
        op => Err(format!("unknown op '{op}'")),
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    let [rom, script, out] = args else {
        return Err("usage: shots <rom.nes> <script.txt> <out-dir>".into());
    };
    let size = fs::metadata(rom).map_err(|e| format!("{rom}: {e}"))?.len();
    if size > 4 << 20 {
        return Err(format!("{rom}: {size} bytes is larger than any supported cartridge image"));
    }
    let raw = fs::read(rom).map_err(|e| format!("{rom}: {e}"))?;
    let text = fs::read_to_string(script).map_err(|e| format!("{script}: {e}"))?;
    let out = Path::new(out);
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut pad = PadSession::open(&raw)?;
    for (n, line) in text.lines().enumerate() {
        let shot = step(&mut pad, line).map_err(|e| format!("line {}: {e}", n + 1))?;
        if let Some(name) = shot {
            let png = pad.screen()?;
            let p = out.join(format!("{name}.png"));
            fs::write(&p, png).map_err(|e| format!("{}: {e}", p.display()))?;
            println!("{} frame {}", p.display(), pad.frame());
        }
    }
    let (nmi, at) = pad.max_nmi_cycles();
    println!("frames {}, peak NMI {nmi} cycles at frame {at}", pad.frame());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn masks_follow_controller_order() {
        assert_eq!(mask("A").unwrap(), 0x80);
        assert_eq!(mask("sS").unwrap(), 0x30);
        assert_eq!(mask("UR").unwrap(), 0x09);
        assert!(mask("LR").is_err());
        assert!(mask("UD").is_err());
        assert!(mask("x").is_err());
    }
    #[test]
    fn frame_counts_are_bounded() {
        assert!(frames(Some("0")).is_err());
        assert!(frames(Some("216001")).is_err());
        assert_eq!(frames(Some("60")).unwrap(), 60);
        assert!(frames(None).is_err());
    }
}
