//! Optional fixed scene prefill. Stock tables and baseline ROMs stay separate.
use crate::nes_emu::{NTSC_VBLANK_BUDGET, RunConfig, run_nes_image};
use crate::ref_model::{IntTransformer, MAX_POS};
use std::{fs, path::Path};

const BANK: usize = 16 + 23 * 16384;
const SLOT: usize = 340;

pub fn prompt(target: &str) -> Option<&'static [usize]> {
    match target {
        "signal-chat" | "signal-chat-mmc5" => Some(&[1, 338, 336]),
        "low-water" | "low-water-mmc5" => Some(&[1]),
        _ => None,
    }
}

fn encode(model: &mut IntTransformer, ids: &[usize]) -> Result<Vec<u8>, String> {
    if ids.is_empty() || ids.len() > 12 || ids.iter().any(|&id| id >= 512) {
        return Err("invalid bank-zero prefix".into());
    }
    model.reset_cache();
    for (pos, &id) in ids.iter().enumerate() {
        model.forward(id, pos, None);
    }
    let kv = model.snapshot_kv(ids.len());
    let mut bytes = Vec::with_capacity(SLOT * ids.len());
    for pos in 0..ids.len() {
        for layer in 0..5 {
            let row = layer * MAX_POS + pos;
            let span = row * 32..(row + 1) * 32;
            bytes.extend(kv.k_cache_q[span.clone()].iter().map(|&v| v as u8));
            bytes.extend([kv.k_cache_m[row], kv.k_cache_e[row]]);
            bytes.extend(kv.v_cache_q[span].iter().map(|&v| v as u8));
            bytes.extend([kv.v_cache_m[row], kv.v_cache_e[row]]);
        }
    }
    Ok(bytes)
}

pub fn stage(target: &str, tables: &Path, identity: u16) -> Result<Vec<u8>, String> {
    let ids = prompt(target).ok_or("unsupported prefix")?;
    let bytes = encode(&mut IntTransformer::load(tables)?, ids)?;
    let checksum = crate::convert::crc16_ccitt(&bytes, 0xffff);
    let words = ids
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let defs = format!(
        "PREFIX_MODEL = ${identity:04X}\nPREFIX_ROWS = {}\nPREFIX_CHECK = ${checksum:04X}\nprefix_words: .word {words}\n",
        ids.len()
    );
    fs::write(tables.join("prefix.inc"), defs).map_err(|e| e.to_string())?;
    fs::write(tables.join("prefix.bin"), &bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

pub fn verify_link(image: &[u8], bytes: &[u8]) -> Result<(), String> {
    if image.get(BANK..BANK + bytes.len()) != Some(bytes) {
        return Err("linked prefix differs from the generated cache".into());
    }
    Ok(())
}

pub fn check() -> Result<(), String> {
    let tmp = crate::run_directory::RunDirectory::create(&std::env::temp_dir())?;
    let mut model = IntTransformer::load(Path::new("tables"))?;
    for target in [
        "signal-chat",
        "signal-chat-mmc5",
        "low-water",
        "low-water-mmc5",
    ] {
        let (_, _, file) = crate::target_spec(target)?;
        let ids = prompt(target).unwrap();
        let cache = encode(&mut model, ids)?;
        let mut full = ids.to_vec();
        full.push(403);
        let expect = model.expected_tuples(&full, 4);
        let mut args: Vec<String> = [
            "--target",
            target,
            "--model",
            "models/stories260K.bin",
            "--tokenizer",
            "models/tok512.bin",
            "--out-dir",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        args.push(tmp.0.to_str().ok_or("invalid build path")?.into());
        args.push("--bake-prefix".into());
        crate::cmd_build(&args)?;
        let baseline = fs::read(Path::new("build").join(file)).map_err(|e| e.to_string())?;
        let mut image = fs::read(tmp.0.join(file)).map_err(|e| e.to_string())?;
        verify_link(&image, &cache)?;
        let desk = target.starts_with("signal");
        let press = if desk { 220 } else { 235 };
        let play = |rom: &[u8], max_frames: u32, cancel: bool| {
            let mut pad_events = if desk {
                vec![]
            } else {
                vec![(215, 2), (217, 0)]
            };
            pad_events.extend([(press, 128), (press + 2, 0)]);
            if cancel {
                pad_events.extend([(press + 3, 64), (press + 5, 0)]);
                pad_events.extend([(press + 400, 128), (press + 402, 0)]);
            }
            run_nes_image(
                rom,
                RunConfig {
                    max_frames,
                    pad_events,
                    ..Default::default()
                },
            )
        };
        let loaded = play(&image, press + 30, false)?;
        let range = 0x1000..0x1000 + cache.len();
        if loaded.cpu_ram[0x42] as usize != ids.len() || loaded.prg_ram[range.clone()] != cache {
            return Err(format!(
                "{target} prefill missing: position {}, first mismatch {:?}",
                loaded.cpu_ram[0x42],
                loaded.prg_ram[range.clone()]
                    .iter()
                    .zip(&cache)
                    .position(|(x, y)| x != y)
            ));
        }
        let verify = |rom: &[u8], retry: bool| -> Result<u32, String> {
            let run = play(rom, if desk { 8500 } else { 6500 }, retry)?;
            if run.saw_cancel != retry
                || !run
                    .tokens
                    .iter()
                    .map(|t| (t.pos, t.id, t.crc))
                    .eq(expect.iter().copied())
                || run.prg_ram[range.clone()] != cache
                || run.max_nmi_cyc > NTSC_VBLANK_BUDGET
            {
                return Err(format!("{target}: T1 cache, T2 token or NMI mismatch"));
            }
            run.tokens[0]
                .frame
                .checked_sub(press + if retry { 400 } else { 0 })
                .ok_or_else(|| format!("{target}: reply before request"))
        };
        let before = verify(&baseline, false)?;
        let after = verify(&image, false)?;
        if after >= before || verify(&image, true)? >= before {
            return Err(format!("{target}: no first reply improvement"));
        }
        let stopped = play(&image, press + 400, true)?;
        if !stopped.saw_cancel
            || !stopped.tokens.is_empty()
            || stopped.max_nmi_cyc > NTSC_VBLANK_BUDGET
        {
            return Err(format!("{target}: early B did not cancel the baked job"));
        }
        image[BANK + cache.len() - 1] ^= 1;
        if verify_link(&image, &cache).is_ok()
            || play(&image, press + 30, false)?.cpu_ram[0x42] != 0
            || verify(&image, false)? < before
        {
            return Err(format!(
                "{target}: broken prefix did not revert to exact prefill"
            ));
        }
        println!(
            "{target}: T1 {} cache bytes exact, T2 4/4 tokens and CRCs exact, first token {before} -> {after} frames after A, corrupted prefix rejected",
            cache.len()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn reject_unrelated_game_or_student_before_staging() {
        for flags in [
            "--target museum",
            "--target low-water --student-manifest missing",
        ] {
            let args = format!("--bake-prefix {flags} --dry-run")
                .split_whitespace()
                .map(String::from)
                .collect::<Vec<_>>();
            assert!(
                crate::cmd_build(&args)
                    .unwrap_err()
                    .contains("requires stock")
            );
        }
    }
}
