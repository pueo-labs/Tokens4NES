//! Controller-only input with read-only diagnostics for the comparative bench.
use super::{NesState, RunConfig};
use serde_json::{Value, json};

fn advance(nes: &mut NesState, mask: u8, frames: u32) -> Result<(), String> {
    nes.pad_state = mask;
    let end = nes.frame_count + frames;
    while nes.frame_count < end && !nes.done {
        nes.step_cpu();
    }
    nes.pad_state = 0;
    if let Some(e) = &nes.fail_msg {
        return Err(e.clone());
    }
    if nes.frame_count < end {
        return Err("terminal stopped before requested frame".into());
    }
    Ok(())
}
fn tap(nes: &mut NesState, key: u8) -> Result<(), String> {
    advance(nes, key, 2)?;
    advance(nes, 0, 6)
}

pub(crate) fn run(
    rom: &[u8],
    prompt: &str,
    ids: &[usize],
    expected: &[(usize, u16, u16)],
    tok: &crate::ref_model::Tokenizer,
) -> Result<Value, String> {
    let keys = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ #?!.";
    let mut nes = NesState::from_bytes(rom, RunConfig::default())?;
    advance(&mut nes, 0, 220)?;
    tap(&mut nes, 1)?;
    while &nes.nametable[0xa2..0xaf] != b"PROMPT EDITOR" && nes.frame_count < 2400 {
        advance(&mut nes, 0, 1)?;
    }
    if &nes.nametable[0xa2..0xaf] != b"PROMPT EDITOR" {
        return Err("controller could not open prompt editor".into());
    }
    let mut x = 0;
    let mut y = 0;
    for letter in prompt.bytes() {
        let index = keys
            .iter()
            .position(|&c| c == letter.to_ascii_uppercase())
            .ok_or("character unavailable on keyboard")?;
        let (nx, ny) = (index % 8, index / 8);
        while x != nx {
            let right = (nx + 8 - x) % 8 <= 4;
            tap(&mut nes, if right { 1 } else { 2 })?;
            x = (x + if right { 1 } else { 7 }) % 8;
        }
        while y != ny {
            let down = (ny + 4 - y) % 4 <= 2;
            tap(&mut nes, if down { 4 } else { 8 })?;
            y = (y + if down { 1 } else { 3 }) % 4;
        }
        tap(&mut nes, 128)?;
    }
    if &nes.nametable[0xe2..0xe2 + prompt.len()] != prompt.as_bytes() {
        return Err(format!("draft disagrees with requested text {prompt:?}"));
    }
    let submit = nes.frame_count;
    nes.tokens.clear();
    tap(&mut nes, 16)?;
    let mut visible = None;
    let mut fragment = String::new();
    let mut seen = 0;
    loop {
        while seen < nes.tokens.len() && !fragment.bytes().any(|c| c.is_ascii_graphic()) {
            let prev = if seen == 0 {
                *ids.last().unwrap()
            } else {
                nes.tokens[seen - 1].id as usize
            };
            let next = nes.tokens[seen].id as usize;
            if next != 2 {
                fragment.push_str(&tok.decode(prev, next));
            }
            seen += 1;
        }
        if visible.is_none() {
            if let Some(last) = fragment.bytes().position(|c| c.is_ascii_graphic()) {
                let start = 0x82 + prompt.len();
                if nes.nametable[start..start + last + 1] == fragment.as_bytes()[..=last] {
                    visible = Some(nes.frame_count - submit);
                }
            }
        }
        if nes.tokens.len() >= expected.len() {
            break;
        }
        if nes.frame_count - submit > 25000 {
            return Err(format!("terminal timed out on {prompt}"));
        }
        advance(&mut nes, 0, 1)?;
    }
    let actual: Vec<_> = nes.tokens.iter().map(|t| (t.pos, t.id, t.crc)).collect();
    if actual != expected {
        return Err(format!(
            "terminal {prompt:?}: got {actual:?}, expected {expected:?}"
        ));
    }
    let buffer = &nes.prg_ram[0x7d0..];
    if usize::from(buffer[0]) != ids.len()
        || ids.iter().enumerate().any(|(i, &id)| {
            u16::from_le_bytes([buffer[1 + 2 * i], buffer[2 + 2 * i]]) as usize != id
        })
    {
        return Err("on-cart encoder disagrees with prompt IDs".into());
    }
    let generated: Vec<usize> = nes
        .tokens
        .iter()
        .take_while(|t| t.id != 2)
        .map(|t| usize::from(t.id))
        .collect();
    Ok(
        json!({"prompt":prompt,"input_ids":ids,"tokens":actual,"text":tok.decode_ids(&generated),"eos":actual.last().is_some_and(|t|t.1==2),"submit_frame":submit,"first_token_frames":nes.tokens[0].frame-submit,"first_glyph_frames":visible,"last_token_frames":nes.tokens.last().unwrap().frame-submit,"parity":"T2 pass"}),
    )
}
