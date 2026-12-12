//! Standalone NES cartridge experiment. The stock inference path is untouched.
use crate::nes_emu::{run_nes_rom, RunConfig};
use std::{fmt::Write, fs, path::Path, process::Command};

const ROWS: usize = 512;

fn assemble(command: &mut Command) -> Result<(), String> {
    let output = command.output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    Ok(())
}

fn panel(
    root: &Path,
    width: usize,
    group: usize,
    mmc5: bool,
    lookup: bool,
    mesen: Option<&Path>,
) -> Result<(usize, usize, u64), String> {
    let mapper = if mmc5 { "mmc5" } else { "sxrom" };
    let mode = if lookup { "lookup" } else { "direct" };
    let scratch = crate::run_directory::RunDirectory::create(&root.join("build"))?;
    let dir = &scratch.0;
    let x: Vec<i8> = (0..width).map(|i| (i * 41 + 128) as i8).collect();
    let stride = width.div_ceil(group);
    let mut packed = Vec::new();
    let mut expected = Vec::new();
    let mut rng = 0x4b7a_50c1u32;
    for row in 0..ROWS {
        let weights: Vec<i8> = (0..width)
            .map(|_| {
                rng ^= rng << 13;
                rng ^= rng >> 17;
                rng ^= rng << 5;
                match row {
                    0 => 0,
                    1 => 1,
                    2 => -1,
                    _ => (rng % 3) as i8 - 1,
                }
            })
            .collect();
        let dot: i16 = weights
            .iter()
            .zip(&x)
            .map(|(&a, &b)| i16::from(a) * i16::from(b))
            .sum();
        expected.extend(dot.to_le_bytes());
        for chunk in weights.chunks(group) {
            let encoded = if group == 1 {
                chunk[0] as u8
            } else {
                chunk.iter().rev().fold(0u8, |acc, &w| {
                    acc * 3
                        + match w {
                            -1 => 2,
                            0 => 0,
                            _ => 1,
                        }
                })
            };
            packed.push(encoded);
        }
    }
    let save =
        |name: &str, bytes: &[u8]| fs::write(dir.join(name), bytes).map_err(|e| e.to_string());
    fs::create_dir(dir.join("tables")).map_err(|e| e.to_string())?;
    save("tables/weights.bin", &packed)?;
    save(
        "tables/activation.bin",
        &x.iter().map(|&v| v as u8).collect::<Vec<_>>(),
    )?;
    save(
        "tables/sign.bin",
        &x.iter()
            .map(|&v| if v < 0 { 255 } else { 0 })
            .collect::<Vec<_>>(),
    )?;
    let stock =
        fs::read(root.join(format!("build/tokens4nes_{mapper}.nes"))).map_err(|e| e.to_string())?;
    let header = stock.get(..16).ok_or("missing stock NES 2.0 header")?;
    save("tables/header.bin", header)?;
    let mut entry =
        String::from(".setcpu \"6502\"\n.segment \"NES2HDR\"\n.incbin \"tables/header.bin\"\n");
    let per_bank = 16384 / stride;
    let bank_count = ROWS.div_ceil(per_bank);
    for bank in 0..bank_count {
        let first = bank * per_bank;
        let count = (ROWS - first).min(per_bank);
        writeln!(
            entry,
            ".segment \"BANK{bank:02}\"\n.incbin \"tables/weights.bin\", {}, {}",
            first * stride,
            count * stride
        )
        .unwrap();
    }
    let last = ROWS - (bank_count - 1) * per_bank;
    let body = format!("WIDTH = {width}\nGROUP = {group}\nUSE_LOOKUP = {}\nMMC5_PROFILE = {}\nBANK_COUNT = {bank_count}\nBANK_ROWS = {per_bank}\nLAST_ROWS = {last}\n.include \"src/bench/packed_head.inc\"",u8::from(lookup),u8::from(mmc5));
    for fixed in if mmc5 { &["B"][..] } else { &["A", "B"][..] } {
        writeln!(
            entry,
            ".segment \"FIXED_{fixed}\"\n.scope shelf_{fixed}\n{body}\n.endscope"
        )
        .unwrap();
        let reset = if mmc5 {
            "boot".into()
        } else {
            format!("shelf_{fixed}::reset")
        };
        writeln!(
            entry,
            ".segment \"VECTORS_{fixed}\"\n.word shelf_{fixed}::irq,{reset},shelf_{fixed}::irq"
        )
        .unwrap();
    }
    if mmc5 {
        entry.push_str(".segment \"BOOT_E000\"\nboot: sei\ncld\nlda #$ff\nsta $5117\nlda #1\nsta $5100\njmp shelf_B::reset\n.segment \"CHRROM\"\n.byte 0\n");
    }
    save("head.s", entry.as_bytes())?;
    assemble(
        Command::new("ca65")
            .current_dir(dir)
            .arg("-I")
            .arg(root)
            .args(["head.s", "-o", "head.o"]),
    )?;
    assemble(
        Command::new("ld65")
            .current_dir(dir)
            .arg("-C")
            .arg(root.join(format!("cfg/{mapper}.cfg")))
            .args(["head.o", "-o", "head.nes"]),
    )?;
    let r = run_nes_rom(
        &dir.join("head.nes"),
        RunConfig {
            max_frames: 2000,
            watch_ram: Some((0x47, 0x47)),
            ..Default::default()
        },
    )?;
    if lookup {
        for (block, values) in x.as_chunks::<4>().0.iter().enumerate() {
            for code in 0..81usize {
                let mut digits = code;
                let sum: i16 = values
                    .iter()
                    .map(|&value| {
                        let digit = digits % 3;
                        digits /= 3;
                        i16::from(value) * [0, 1, -1][digit]
                    })
                    .sum();
                let offset = 1024 + block * 162 + code;
                if [r.prg_ram[offset], r.prg_ram[offset + 81]] != sum.to_le_bytes() {
                    return Err(format!("wrong native lookup entry {block}/{code}"));
                }
            }
        }
    }
    let banks: Vec<_> = r.ram_writes.iter().map(|w| w.2).collect();
    if r.cpu_ram[0x4f] != 255
        || r.prg_ram[..expected.len()] != expected
        || banks != (0..bank_count as u8).collect::<Vec<_>>()
    {
        return Err(format!("{mapper} width {width} group {group}: wrong bank path, completion or row sums ({banks:?})"));
    }
    if let Some(binary) = mesen {
        crate::mesen::check_packed_head(root, binary, &dir.join("head.nes"), width, false)?;
        if lookup && width == 172 {
            crate::mesen::check_packed_head(root, binary, &dir.join("head.nes"), width, true)?;
        }
    }
    println!("{mapper} width {width} group {group} {mode}: kernel parity PASS, 512/512 signed accumulators exact, {} weight bytes, {} bank changes, {} reset-through-completion CPU cycles", packed.len(),bank_count-1,r.total_cycles);
    Ok((packed.len(), bank_count - 1, r.total_cycles))
}

pub fn run(root: &Path, mesen: Option<&Path>) -> Result<(), String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let mut rows = Vec::new();
    for width in [64, 172] {
        for (group, lookup) in [(1, false), (2, false), (4, false), (4, true), (5, false)] {
            let (bytes, banks, sx) = panel(&root, width, group, false, lookup, mesen)?;
            let (mbytes, mbanks, mm) = panel(&root, width, group, true, lookup, mesen)?;
            if (bytes, banks) != (mbytes, mbanks) {
                return Err("mapper weight layout differs".into());
            }
            let label = if group == 1 {
                "Signed byte".to_owned()
            } else {
                format!(
                    "{group} trits, {}",
                    if lookup { "lookup" } else { "direct" }
                )
            };
            rows.push(format!(
                "| {width} | {label} | {bytes} | {banks} | {sx} | {mm} |"
            ));
        }
    }
    let doc = fs::read_to_string(root.join("docs/math.md")).map_err(|e| e.to_string())?;
    let (_, table) = doc
        .split_once("<!-- packed-head-results -->")
        .ok_or("missing packed-head table")?;
    let (stored, _) = table
        .split_once("<!-- /packed-head-results -->")
        .ok_or("unterminated packed-head table")?;
    let actual = rows.join("\n");
    if stored.trim().lines().skip(2).collect::<Vec<_>>().join("\n") != actual {
        return Err(format!(
            "packed-head measurements differ from docs/math.md\n{actual}"
        ));
    }
    Ok(())
}
