//! Standalone NES cartridge experiment. The stock inference path is untouched.
use crate::nes_emu::{RunConfig, run_nes_rom};
use std::{fmt::Write, fs, path::Path, process::Command};

const HEAD_ROWS: usize = 512;
const PRG_RAM_LUT_BUDGET: usize = 0x2000 - 0x0400; // $6400..$7FFF = 7,168 bytes

const NES2_SXROM_HEADER: [u8; 16] = [
    0x4E, 0x45, 0x53, 0x1A, 0x20, 0x00, 0x12, 0x08, 0x00, 0x00, 0x90, 0x07, 0x00, 0x00, 0x00, 0x00,
];
const NES2_MMC5_HEADER: [u8; 16] = [
    0x4E, 0x45, 0x53, 0x1A, 0x20, 0x01, 0x52, 0x08, 0x00, 0x00, 0x90, 0x00, 0x00, 0x00, 0x00, 0x00,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TernaryMeasure {
    pub rows: usize,
    pub cols: usize,
    pub group: usize,
    pub mmc5: bool,
    pub weight_bytes: usize,
    pub bank_changes: usize,
    pub build_cycles: u64,
    pub dot_cycles: u64,
    pub total_cycles: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlantedFault {
    None,
    WeightBitFlip,
    LutCorruptByte,
    SignSwap,
}

/// Exact worst-case signed 16-bit ternary accumulator magnitude for `width` int8 inputs.
/// Fails closed if `width * 128` could overflow `i16::MAX` (32,767).
pub fn max_abs_ternary_sum(width: usize) -> Result<i16, String> {
    let bound = width
        .checked_mul(128)
        .ok_or_else(|| format!("ternary width {width} overflows bound calculation"))?;
    if bound > i16::MAX as usize {
        return Err(format!(
            "ternary width {width} max |sum| = {bound} exceeds signed 16-bit accumulator limit {}",
            i16::MAX
        ));
    }
    Ok(bound as i16)
}

#[derive(Clone, Copy)]
struct PanelSpec {
    rows: usize,
    width: usize,
    group: usize,
    mmc5: bool,
    lookup: bool,
    group_major: bool,
    measure_phases: bool,
    quiet: bool,
    fault: PlantedFault,
}

#[derive(Clone, Copy)]
struct PanelResult {
    weight_bytes: usize,
    bank_changes: usize,
    total_cycles: u64,
    build_cycles: u64,
    dot_cycles: u64,
}

fn assemble(command: &mut Command) -> Result<(), String> {
    let output = command.output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    Ok(())
}

fn encode_group(chunk: &[i8], group: usize, swap_sign: bool) -> u8 {
    if group == 1 {
        chunk[0] as u8
    } else {
        chunk.iter().rev().fold(0u8, |acc, &w| {
            acc * 3
                + match w {
                    -1 => {
                        if swap_sign {
                            1
                        } else {
                            2
                        }
                    }
                    0 => 0,
                    _ => {
                        if swap_sign {
                            2
                        } else {
                            1
                        }
                    }
                }
        })
    }
}

fn panel(root: &Path, spec: PanelSpec, mesen: Option<&Path>) -> Result<PanelResult, String> {
    let PanelSpec {
        rows,
        width,
        group,
        mmc5,
        lookup,
        group_major,
        measure_phases,
        quiet,
        fault,
    } = spec;
    max_abs_ternary_sum(width)?;
    if rows == 0 || rows > HEAD_ROWS {
        return Err(format!("ternary rows {rows} must be in 1..={HEAD_ROWS}"));
    }
    let mapper = if mmc5 { "mmc5" } else { "sxrom" };
    let mode = if group_major {
        "group-major"
    } else if lookup {
        "lookup"
    } else {
        "direct"
    };
    let scratch = crate::run_directory::RunDirectory::create(&root.join("build"))?;
    let dir = &scratch.0;
    let x: Vec<i8> = (0..width).map(|i| (i * 41 + 128) as i8).collect();
    let stride = width.div_ceil(group);
    if lookup {
        let lut_n = if group == 3 { 27usize } else { 81usize };
        let lut_bytes = stride * lut_n * 2;
        if lut_bytes > PRG_RAM_LUT_BUDGET {
            return Err(format!(
                "ternary {group}-trit LUT at width {width} needs {lut_bytes} B > {PRG_RAM_LUT_BUDGET} B PRG-RAM"
            ));
        }
    }
    let mut row_codes = Vec::with_capacity(rows * stride);
    let mut expected = Vec::with_capacity(rows * 2);
    let mut rng = 0x4b7a_50c1u32;
    let swap_sign = fault == PlantedFault::SignSwap;
    for row in 0..rows {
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
            row_codes.push(encode_group(chunk, group, swap_sign));
        }
    }

    let (mut packed, bank_count, per_bank, last, chunk_rows, chunk_count, chunk_bytes) =
        if group_major {
            let chunk_rows = rows.min(256);
            if !rows.is_multiple_of(chunk_rows) {
                return Err(format!(
                    "group-major rows {rows} must divide evenly into chunks"
                ));
            }
            let chunk_count = rows / chunk_rows;
            let chunk_bytes = stride * chunk_rows;
            if chunk_bytes > 16384 {
                return Err(format!("chunk {chunk_bytes} bytes exceeds 16 KiB bank"));
            }
            let mut gm = Vec::with_capacity(rows * stride);
            for chunk in 0..chunk_count {
                let base = chunk * chunk_rows;
                for g in 0..stride {
                    for r in 0..chunk_rows {
                        gm.push(row_codes[(base + r) * stride + g]);
                    }
                }
            }
            let chunks_per_bank = 16384 / chunk_bytes;
            let bank_count = chunk_count.div_ceil(chunks_per_bank);
            (
                gm,
                bank_count,
                chunk_rows,
                chunk_rows,
                chunk_rows,
                chunk_count,
                chunk_bytes,
            )
        } else {
            let per_bank = 16384 / stride;
            let bank_count = rows.div_ceil(per_bank);
            let last = rows - (bank_count - 1) * per_bank;
            (row_codes, bank_count, per_bank, last, 0, 0, 0)
        };
    if fault == PlantedFault::WeightBitFlip && !packed.is_empty() {
        packed[0] ^= 0x01;
    }

    let act_len = if lookup { stride * group } else { width };
    let mut act_padded = x.clone();
    act_padded.resize(act_len, 0);

    let save =
        |name: &str, bytes: &[u8]| fs::write(dir.join(name), bytes).map_err(|e| e.to_string());
    fs::create_dir(dir.join("tables")).map_err(|e| e.to_string())?;
    save("tables/weights.bin", &packed)?;
    save(
        "tables/activation.bin",
        &act_padded.iter().map(|&v| v as u8).collect::<Vec<_>>(),
    )?;
    save(
        "tables/sign.bin",
        &act_padded
            .iter()
            .map(|&v| if v < 0 { 255 } else { 0 })
            .collect::<Vec<_>>(),
    )?;
    let stock_path = root.join(format!("build/tokens4nes_{mapper}.nes"));
    let header_buf: Vec<u8> = if let Ok(stock) = fs::read(&stock_path) {
        stock
            .get(..16)
            .ok_or("missing stock NES 2.0 header")?
            .to_vec()
    } else if mmc5 {
        NES2_MMC5_HEADER.to_vec()
    } else {
        NES2_SXROM_HEADER.to_vec()
    };
    save("tables/header.bin", &header_buf)?;
    let mut entry =
        String::from(".setcpu \"6502\"\n.segment \"NES2HDR\"\n.incbin \"tables/header.bin\"\n");
    if group_major {
        let chunks_per_bank = 16384 / chunk_bytes;
        for bank in 0..bank_count {
            let first_chunk = bank * chunks_per_bank;
            let count_chunks = (chunk_count - first_chunk).min(chunks_per_bank);
            writeln!(
                entry,
                ".segment \"BANK{bank:02}\"\n.incbin \"tables/weights.bin\", {}, {}",
                first_chunk * chunk_bytes,
                count_chunks * chunk_bytes
            )
            .unwrap();
        }
    } else {
        for bank in 0..bank_count {
            let first = bank * per_bank;
            let count = (rows - first).min(per_bank);
            writeln!(
                entry,
                ".segment \"BANK{bank:02}\"\n.incbin \"tables/weights.bin\", {}, {}",
                first * stride,
                count * stride
            )
            .unwrap();
        }
    }
    let body = format!(
        "WIDTH = {width}\nGROUP = {group}\nUSE_LOOKUP = {}\nGROUP_MAJOR = {}\nMEASURE_PHASES = {}\nMMC5_PROFILE = {}\nBANK_COUNT = {bank_count}\nBANK_ROWS = {per_bank}\nLAST_ROWS = {last}\nCHUNK_ROWS = {chunk_rows}\nCHUNK_COUNT = {chunk_count}\nCHUNK_BYTES = {chunk_bytes}\n.include \"src/bench/packed_head.inc\"",
        u8::from(lookup),
        u8::from(group_major),
        u8::from(measure_phases),
        u8::from(mmc5)
    );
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
    let mut r = run_nes_rom(
        &dir.join("head.nes"),
        RunConfig {
            max_frames: 2000,
            watch_ram: Some((0x47, 0x47)),
            ..Default::default()
        },
    )?;
    if fault == PlantedFault::LutCorruptByte {
        r.prg_ram[1024 + 1] ^= 0x01;
    }
    if lookup {
        let lut_n = if group == 3 { 27usize } else { 81usize };
        let lut_stride = lut_n * 2;
        for (block, values) in act_padded.chunks_exact(group).enumerate() {
            for code in 0..lut_n {
                let mut digits = code;
                let sum: i16 = values
                    .iter()
                    .map(|&value| {
                        let digit = digits % 3;
                        digits /= 3;
                        i16::from(value) * [0, 1, -1][digit]
                    })
                    .sum();
                let offset = 1024 + block * lut_stride + code;
                if [r.prg_ram[offset], r.prg_ram[offset + lut_n]] != sum.to_le_bytes() {
                    return Err(format!("wrong native lookup entry {block}/{code}"));
                }
            }
        }
    }
    let banks: Vec<_> = r
        .ram_writes
        .iter()
        .filter(|w| w.1 == 0x47)
        .map(|w| w.2)
        .collect();
    if r.cpu_ram[0x4f] != 255
        || r.prg_ram[..expected.len()] != expected
        || banks != (0..bank_count as u8).collect::<Vec<_>>()
    {
        return Err(format!(
            "{mapper} {rows}x{width} group {group} {mode}: wrong bank path, completion or row sums ({banks:?})"
        ));
    }
    let (build_cycles, dot_cycles) = if measure_phases {
        (r.phase_cycles[1], r.phase_cycles[2])
    } else {
        (0, 0)
    };
    if let Some(binary) = mesen
        && rows == HEAD_ROWS
    {
        crate::mesen::check_packed_head(root, binary, &dir.join("head.nes"), width, false)?;
        if lookup && width == 172 && !group_major && !measure_phases {
            crate::mesen::check_packed_head(root, binary, &dir.join("head.nes"), width, true)?;
        }
    }
    if !quiet {
        if measure_phases {
            let cpw = r.total_cycles as f64 / (rows * width) as f64;
            println!(
                "{mapper} {rows}x{width} group {group} {mode}: kernel parity PASS ({rows}/{rows} exact), {} B, {} bank changes, build {build_cycles}, dot {dot_cycles}, total {} ({cpw:.2} cyc/w)",
                packed.len(),
                bank_count - 1,
                r.total_cycles,
            );
        } else {
            println!(
                "{mapper} width {width} group {group} {mode}: kernel parity PASS, {rows}/{rows} signed accumulators exact, {} weight bytes, {} bank changes, {} reset-through-completion CPU cycles",
                packed.len(),
                bank_count - 1,
                r.total_cycles
            );
        }
    }
    Ok(PanelResult {
        weight_bytes: packed.len(),
        bank_changes: bank_count - 1,
        total_cycles: r.total_cycles,
        build_cycles,
        dot_cycles,
    })
}

/// Canonicalize `root` without Windows `\\?\` prefix so ca65/ld65 resolve include paths cleanly.
pub(crate) fn clean_root(root: &Path) -> Result<std::path::PathBuf, String> {
    let canon = root.canonicalize().map_err(|e| e.to_string())?;
    Ok(match canon.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(stripped) => std::path::PathBuf::from(stripped),
        None => canon,
    })
}

/// Assemble, execute, and bit-exact verify a group-major 3-trit or 4-trit ternary
/// lookup ROM on SXROM or MMC5 for arbitrary shape `(rows, width)`.
pub fn measure_group_major(
    root: &Path,
    rows: usize,
    width: usize,
    group: usize,
    mmc5: bool,
) -> Result<TernaryMeasure, String> {
    if group != 3 && group != 4 {
        return Err(format!(
            "group-major ternary lookup requires group 3 or 4, got {group}"
        ));
    }
    let root = clean_root(root)?;
    let res = panel(
        &root,
        PanelSpec {
            rows,
            width,
            group,
            mmc5,
            lookup: true,
            group_major: true,
            measure_phases: true,
            quiet: true,
            fault: PlantedFault::None,
        },
        None,
    )?;
    Ok(TernaryMeasure {
        rows,
        cols: width,
        group,
        mmc5,
        weight_bytes: res.weight_bytes,
        bank_changes: res.bank_changes,
        build_cycles: res.build_cycles,
        dot_cycles: res.dot_cycles,
        total_cycles: res.total_cycles,
    })
}

/// Run 4 fail-closed planted negative controls on real 6502 group-major ternary verification:
///   NC1: weight table single-bit flip caught by exact row-sum parity
///   NC2: PRG-RAM LUT single-byte corruption caught by native LUT verification
///   NC3: sign/group encoding swap (+1 <-> -1) caught by exact row-sum parity
///   NC4: accumulator overflow guard rejects width 257 (32,896 > 32,767)
pub fn verify_planted_negative_controls(root: &Path) -> Result<usize, String> {
    let root = clean_root(root)?;
    for (name, fault) in [
        ("NC1 weight bit-flip", PlantedFault::WeightBitFlip),
        ("NC2 LUT byte corruption", PlantedFault::LutCorruptByte),
        ("NC3 sign/group encoding swap", PlantedFault::SignSwap),
    ] {
        let res = panel(
            &root,
            PanelSpec {
                rows: 32,
                width: 64,
                group: 4,
                mmc5: false,
                lookup: true,
                group_major: true,
                measure_phases: true,
                quiet: true,
                fault,
            },
            None,
        );
        if res.is_ok() {
            return Err(format!(
                "planted negative control {name} was unexpectedly accepted"
            ));
        }
    }
    if max_abs_ternary_sum(257).is_ok() {
        return Err(
            "planted negative control NC4 accumulator overflow (width 257) was accepted".into(),
        );
    }
    Ok(4)
}

fn check_doc_table(doc: &str, tag: &str, actual: &str) -> Result<(), String> {
    let open = format!("<!-- {tag} -->");
    let close = format!("<!-- /{tag} -->");
    let (_, table) = doc
        .split_once(&open)
        .ok_or_else(|| format!("missing {tag} table in docs/math.md"))?;
    let (stored, _) = table
        .split_once(&close)
        .ok_or_else(|| format!("unterminated {tag} table in docs/math.md"))?;
    if stored.trim().lines().skip(2).collect::<Vec<_>>().join("\n") != actual {
        return Err(format!(
            "{tag} measurements differ from docs/math.md\n{actual}"
        ));
    }
    Ok(())
}

pub fn run(root: &Path, mesen: Option<&Path>) -> Result<(), String> {
    let root = clean_root(root)?;
    let mut rows = Vec::new();
    for width in [64, 172] {
        for (group, lookup) in [(1, false), (2, false), (4, false), (4, true), (5, false)] {
            let sx = panel(
                &root,
                PanelSpec {
                    rows: HEAD_ROWS,
                    width,
                    group,
                    mmc5: false,
                    lookup,
                    group_major: false,
                    measure_phases: false,
                    quiet: false,
                    fault: PlantedFault::None,
                },
                mesen,
            )?;
            let mm = panel(
                &root,
                PanelSpec {
                    rows: HEAD_ROWS,
                    width,
                    group,
                    mmc5: true,
                    lookup,
                    group_major: false,
                    measure_phases: false,
                    quiet: false,
                    fault: PlantedFault::None,
                },
                mesen,
            )?;
            if (sx.weight_bytes, sx.bank_changes) != (mm.weight_bytes, mm.bank_changes) {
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
                "| {width} | {label} | {} | {} | {} | {} |",
                sx.weight_bytes, sx.bank_changes, sx.total_cycles, mm.total_cycles
            ));
        }
    }

    // Issue #149: compare row-major 4-trit, group-major 4-trit, and group-major 3-trit
    // across 512x64, 512x172, 172x64 (FFN up), and 64x172 (FFN down) on both mappers.
    let mut gm_rows = Vec::new();
    for (shape_rows, width) in [(512, 64), (512, 172), (172, 64), (64, 172)] {
        let mut row_major_sx = 0u64;
        let mut row_major_mm = 0u64;
        let mut best_gm_sx = u64::MAX;
        let mut best_gm_mm = u64::MAX;
        for (label, group, group_major) in [
            ("Row-major, 4 trits", 4usize, false),
            ("Group-major, 4 trits", 4usize, true),
            ("Group-major, 3 trits", 3usize, true),
        ] {
            // Only send the new group-major 512-row ROMs to MesenCE here (row-major 512-row was checked above).
            let mesen_opt = if group_major { mesen } else { None };
            let sx = panel(
                &root,
                PanelSpec {
                    rows: shape_rows,
                    width,
                    group,
                    mmc5: false,
                    lookup: true,
                    group_major,
                    measure_phases: true,
                    quiet: false,
                    fault: PlantedFault::None,
                },
                mesen_opt,
            )?;
            let mm = panel(
                &root,
                PanelSpec {
                    rows: shape_rows,
                    width,
                    group,
                    mmc5: true,
                    lookup: true,
                    group_major,
                    measure_phases: true,
                    quiet: false,
                    fault: PlantedFault::None,
                },
                mesen_opt,
            )?;
            if (sx.weight_bytes, sx.bank_changes) != (mm.weight_bytes, mm.bank_changes) {
                return Err("group-major mapper weight layout differs".into());
            }
            if !group_major {
                row_major_sx = sx.total_cycles;
                row_major_mm = mm.total_cycles;
            } else {
                best_gm_sx = best_gm_sx.min(sx.total_cycles);
                best_gm_mm = best_gm_mm.min(mm.total_cycles);
            }
            let cpw_sx = sx.total_cycles as f64 / (shape_rows * width) as f64;
            let cpw_mm = mm.total_cycles as f64 / (shape_rows * width) as f64;
            gm_rows.push(format!(
                "| {shape_rows}x{width} | {label} | {} | {} | {} | {} | {} ({cpw_sx:.2}/w) | {} | {} | {} ({cpw_mm:.2}/w) |",
                sx.weight_bytes,
                sx.bank_changes,
                sx.build_cycles,
                sx.dot_cycles,
                sx.total_cycles,
                mm.build_cycles,
                mm.dot_cycles,
                mm.total_cycles,
            ));
        }
        // Issue #149 gate: best group-major layout must be >= 1.5x cheaper at both FFN shapes.
        if ((shape_rows, width) == (172, 64) || (shape_rows, width) == (64, 172))
            && (best_gm_sx * 3 > row_major_sx * 2 || best_gm_mm * 3 > row_major_mm * 2)
        {
            return Err(format!(
                "shape {shape_rows}x{width} missed 1.5x speedup gate: SXROM {row_major_sx}->{best_gm_sx}, MMC5 {row_major_mm}->{best_gm_mm}"
            ));
        }
    }

    let doc = fs::read_to_string(root.join("docs/math.md")).map_err(|e| e.to_string())?;
    check_doc_table(&doc, "packed-head-results", &rows.join("\n"))?;
    check_doc_table(&doc, "ternary-group-major-results", &gm_rows.join("\n"))?;
    let nc = verify_planted_negative_controls(&root)?;
    println!("packed-head-check planted negative controls: {nc}/{nc} caught");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ternary_accumulator_overflow_guard_enforces_i16_bound() {
        assert_eq!(max_abs_ternary_sum(64).unwrap(), 8_192);
        assert_eq!(max_abs_ternary_sum(172).unwrap(), 22_016);
        assert_eq!(max_abs_ternary_sum(255).unwrap(), 32_640);
        assert!(max_abs_ternary_sum(256).is_err());
        assert!(max_abs_ternary_sum(257).is_err());
    }
}
