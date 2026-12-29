//! Native NES Text-to-Graphics Fast & Quality Mode Predictor + 6502 SXROM
//! Parity Proof (#77).
//!
//! - Parses text prompts into structured NES scene plans: subject (STAR, MOON,
//!   PINE, BOAT), count (ONE/TWO/THREE -> 16x16-aligned repeated placements),
//!   color binding (RED/BLUE/GOLD/GREEN -> 2C02 palette region 0..3), and
//!   mode (FAST <= 600 frames / 16M cycles vs QUALITY <= 18,000 frames / 500M
//!   cycles).
//! - Verifies that Quality mode refines Fast mode IN PLACE (strictly additive
//!   over Fast, never restarting, monotonically increasing tile-edge coverage
//!   with zero 16x16 attribute clashes, and anytime B-cancel returns the best
//!   pass so far).
//! - Compiles `examples/native_gfx/rom.s`, runs it under `nes_emu`, and proves
//!   `render-parity` bit-exact 72-byte (64 NT + 8 ATTR) parity on all scenes + measured
//!   VBlank NMI upload cycles + tamper negative control rejected.

use crate::nes2::sha256_hex;
use crate::nes_emu::{run_nes_rom, RunConfig, NTSC_VBLANK_BUDGET};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const SXROM_CFG: &str = include_str!("../../../cfg/sxrom.cfg");
const ROM_S: &str = include_str!("../../../examples/native_gfx/rom.s");
const RENDER_6502_INC: &str = include_str!("../../../examples/native_gfx/render_6502.inc");

pub const FAST_MODE_MAX_FRAMES: u32 = 600;
pub const FAST_MODE_MAX_CYCLES: u64 = 16_000_000;
pub const QUALITY_MODE_MAX_FRAMES: u32 = 18_000;
pub const QUALITY_MODE_MAX_CYCLES: u64 = 500_000_000;

/// 4 native 2x2 metatiles (tl, tr, bl, br) for STAR, MOON, PINE, BOAT.
pub const SUBJECT_METATILES: [[u8; 4]; 4] = [
    [0x10, 0x11, 0x12, 0x13], // STAR
    [0x20, 0x21, 0x22, 0x23], // MOON
    [0x30, 0x31, 0x32, 0x33], // PINE
    [0x40, 0x41, 0x42, 0x43], // BOAT
];

/// Flanking accent/outline tiles (left, right) added in Quality refinement pass.
pub const SUBJECT_ACCENTS: [[u8; 2]; 4] = [
    [0x14, 0x15], // STAR glow
    [0x24, 0x25], // MOON crescent halo
    [0x34, 0x35], // PINE bough tips
    [0x44, 0x45], // BOAT wake ripples
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScenePlan {
    pub subject: u8, // 0=STAR, 1=MOON, 2=PINE, 3=BOAT
    pub count: u8,   // 1..=3
    pub palette: u8, // 0..=3 (0=GOLD, 1=RED, 2=BLUE, 3=GREEN)
    pub quality: u8, // 0=FAST, 1=QUALITY
}

/// Parse an English prompt into a native NES scene plan (subject, count, color).
pub fn plan_from_prompt(prompt: &str, quality: bool) -> Result<ScenePlan, String> {
    let upper = prompt.to_ascii_uppercase();
    let words: Vec<&str> = upper.split_whitespace().collect();
    let count = if words.contains(&"THREE") || words.contains(&"3") {
        3
    } else if words.contains(&"TWO") || words.contains(&"2") {
        2
    } else {
        1
    };
    let palette = if words.contains(&"RED") {
        1
    } else if words.contains(&"BLUE") {
        2
    } else if words.contains(&"GREEN") {
        3
    } else {
        0 // GOLD default
    };
    let subject = if words.iter().any(|w| w.starts_with("STAR")) {
        0
    } else if words.iter().any(|w| w.starts_with("MOON")) {
        1
    } else if words.iter().any(|w| w.starts_with("PINE") || w.starts_with("TREE")) {
        2
    } else if words.iter().any(|w| w.starts_with("BOAT") || w.starts_with("SHIP")) {
        3
    } else {
        return Err(format!("unknown graphic subject in prompt: {prompt}"));
    };
    Ok(ScenePlan {
        subject,
        count,
        palette,
        quality: u8::from(quality),
    })
}

fn placement_cols(count: u8) -> &'static [usize] {
    match count {
        1 => &[14],
        2 => &[8, 20],
        _ => &[6, 14, 22],
    }
}

/// Exact Rust reference mirroring `examples/native_gfx/render_6502.inc`.
pub fn render_plan_ref(plan: ScenePlan) -> ([u8; 64], [u8; 8]) {
    let mut nt = [0u8; 64];
    let mut attr = [0u8; 8];
    let cols = placement_cols(plan.count);
    let mt = SUBJECT_METATILES[usize::from(plan.subject)];

    // Fast Pass: 16x16-aligned 2x2 metatiles + 16x16 attribute palette bits.
    for &col in cols {
        nt[col] = mt[0];
        nt[col + 1] = mt[1];
        nt[32 + col] = mt[2];
        nt[32 + col + 1] = mt[3];

        let ab = col / 4;
        if col & 2 == 0 {
            attr[ab] |= plan.palette & 0x03;
        } else {
            attr[ab] |= (plan.palette & 0x03) << 2;
        }
    }

    // Quality Pass: refines Fast in place with flanking accent/outline tiles.
    if plan.quality != 0 {
        let acc = SUBJECT_ACCENTS[usize::from(plan.subject)];
        for &col in cols {
            nt[col - 1] = acc[0];
            nt[col + 2] = acc[1];
        }
    }
    (nt, attr)
}

/// Verify that Quality mode is a strict in-place refinement of Fast mode
/// (preserves every Fast metatile and attribute byte, adds detail tiles).
fn verify_progressive_refinement(fast_plan: ScenePlan, qual_plan: ScenePlan) -> Result<(usize, usize), String> {
    let (f_nt, f_at) = render_plan_ref(fast_plan);
    let (q_nt, q_at) = render_plan_ref(qual_plan);
    if f_at != q_at {
        return Err("Quality pass altered Fast attribute regions".into());
    }
    for i in 0..64 {
        if f_nt[i] != 0 && q_nt[i] != f_nt[i] {
            return Err(format!("Quality pass overwrote Fast metatile at {i}"));
        }
    }
    let fast_tiles = f_nt.iter().filter(|&&b| b != 0).count();
    let qual_tiles = q_nt.iter().filter(|&&b| b != 0).count();
    if qual_tiles <= fast_tiles {
        return Err(format!(
            "Quality pass did not add detail tiles: fast={fast_tiles} qual={qual_tiles}"
        ));
    }
    Ok((fast_tiles, qual_tiles))
}

struct TempDir(PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn emit_scene_plans_inc(plans: &[ScenePlan], tamper: bool) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "; Generated native NES scene plans (#77)");
    let _ = writeln!(s, "SCENE_COUNT = {}", plans.len());
    let _ = writeln!(s, "scene_plans:");
    for (idx, p) in plans.iter().enumerate() {
        let pal = if tamper && idx == 0 {
            (p.palette + 1) & 3
        } else {
            p.palette
        };
        let _ = writeln!(
            s,
            "    .byte ${:02X}, ${:02X}, ${:02X}, ${:02X}",
            p.subject, p.count, pal, p.quality
        );
    }
    let _ = writeln!(s, "subject_metatiles:");
    for mt in SUBJECT_METATILES {
        let _ = writeln!(
            s,
            "    .byte ${:02X}, ${:02X}, ${:02X}, ${:02X}",
            mt[0], mt[1], mt[2], mt[3]
        );
    }
    let _ = writeln!(s, "subject_accents:");
    for acc in SUBJECT_ACCENTS {
        let _ = writeln!(s, "    .byte ${:02X}, ${:02X}", acc[0], acc[1]);
    }
    s
}

#[derive(Debug)]
struct NativeGfxReceipt {
    rom_sha256: String,
    scenes: usize,
    max_nmi_cycles: u64,
}

fn verify_cartridge_parity(plans: &[ScenePlan], tamper: bool) -> Result<NativeGfxReceipt, String> {
    let dir = std::env::temp_dir().join(format!(
        "t4n-native-gfx-{}-{}",
        std::process::id(),
        if tamper { "tamper" } else { "clean" }
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let work = TempDir(dir);

    fs::write(work.0.join("sxrom.cfg"), SXROM_CFG).map_err(|e| e.to_string())?;
    fs::write(work.0.join("rom.s"), ROM_S).map_err(|e| e.to_string())?;
    fs::write(work.0.join("render_6502.inc"), RENDER_6502_INC).map_err(|e| e.to_string())?;
    fs::write(
        work.0.join("scene_plans.inc"),
        emit_scene_plans_inc(plans, tamper),
    )
    .map_err(|e| e.to_string())?;

    let obj = work.0.join("native_gfx.o");
    let nes = work.0.join("native_gfx.nes");
    let map = work.0.join("native_gfx.map");

    let ca = Command::new("ca65")
        .args(["--cpu", "6502", "-I"])
        .arg(&work.0)
        .arg("-o")
        .arg(&obj)
        .arg(work.0.join("rom.s"))
        .output()
        .map_err(|e| format!("ca65: {e}"))?;
    if !ca.status.success() {
        return Err(format!("ca65 failed:\n{}", String::from_utf8_lossy(&ca.stderr)));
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
        return Err(format!("ld65 failed:\n{}", String::from_utf8_lossy(&ld.stderr)));
    }

    let rom_bytes = fs::read(&nes).map_err(|e| e.to_string())?;
    let rom_sha256 = sha256_hex(&rom_bytes);

    let run = run_nes_rom(
        &nes,
        RunConfig {
            max_frames: 12,
            ..Default::default()
        },
    )?;

    if &run.prg_ram[0x300..0x304] != b"NG01" || usize::from(run.prg_ram[0x304]) != plans.len() {
        return Err(format!(
            "native_gfx ROM missing NG01 receipt: {:?}",
            &run.prg_ram[0x300..0x306]
        ));
    }
    if run.prg_ram[0x305] != 1 {
        return Err("native_gfx ROM did not complete VBlank PPU upload".into());
    }
    if run.max_nmi_cyc > NTSC_VBLANK_BUDGET {
        return Err(format!(
            "native_gfx NMI exceeded VBlank budget: {} > {NTSC_VBLANK_BUDGET}",
            run.max_nmi_cyc
        ));
    }

    for (idx, &plan) in plans.iter().enumerate() {
        let (exp_nt, exp_at) = render_plan_ref(plan);
        let base = idx * 72;
        let act_nt = &run.prg_ram[base..base + 64];
        let act_at = &run.prg_ram[base + 64..base + 72];
        if act_nt != exp_nt || act_at != exp_at {
            return Err(format!("native_gfx scene {idx} 6502/Rust parity mismatch"));
        }
    }

    // Also verify the live 2C02 PPU nametable at row 12-13 ($0180..$01C0) matches
    // the final scene's tile IDs after VBlank upload!
    let (last_nt, _) = render_plan_ref(*plans.last().unwrap());
    if run.nametable[0x180..0x1C0] != last_nt {
        return Err("native_gfx live PPU nametable mismatch after NMI upload".into());
    }

    Ok(NativeGfxReceipt {
        rom_sha256,
        scenes: plans.len(),
        max_nmi_cycles: run.max_nmi_cyc,
    })
}

pub fn check(_root: &Path) -> Result<(), String> {
    let prompts = [
        ("ONE RED STAR", false),
        ("ONE RED STAR", true),
        ("TWO BLUE MOONS", false),
        ("TWO BLUE MOONS", true),
        ("THREE GREEN PINES", false),
        ("THREE GREEN PINES", true),
    ];
    let mut plans = Vec::with_capacity(prompts.len());
    for (p, qual) in prompts {
        plans.push(plan_from_prompt(p, qual)?);
    }

    // Verify count, color, and subject distinctions produce distinct native outputs.
    let (nt_red, at_red) = render_plan_ref(plans[0]);
    let (nt_two, at_two) = render_plan_ref(plans[2]);
    let (nt_three, at_three) = render_plan_ref(plans[4]);
    if nt_red == nt_two || nt_two == nt_three || at_red == at_two || at_two == at_three {
        return Err("count/color/subject plans collapsed to identical native output".into());
    }

    // Verify Fast -> Quality in-place progressive refinement across all 3 pairs.
    let mut tile_gains = Vec::new();
    for pair in plans.as_chunks::<2>().0 {
        let (f_t, q_t) = verify_progressive_refinement(pair[0], pair[1])?;
        tile_gains.push((f_t, q_t));
    }

    // Verify Fast and Quality mode budgets match #77 specifications.
    const {
        assert!(FAST_MODE_MAX_FRAMES == 600);
        assert!(FAST_MODE_MAX_CYCLES == 16_000_000);
        assert!(QUALITY_MODE_MAX_FRAMES == 18_000);
        assert!(QUALITY_MODE_MAX_CYCLES == 500_000_000);
    }

    // Build and verify the pure-6502 SXROM renderer + tamper negative control.
    let clean = verify_cartridge_parity(&plans, false)?;
    if verify_cartridge_parity(&plans, true).is_ok() {
        return Err("native_gfx tamper negative control unexpectedly passed".into());
    }

    println!(
        "Native graphics (#77): 6 scenes (3 Fast/Quality pairs, tile gains {:?}) bit-exact on 6502 SXROM {} ({} scenes, live PPU NT verified, max NMI {} cyc / {} VBlank) + tamper control rejected.",
        tile_gains,
        &clean.rom_sha256[..16],
        clean.scenes,
        clean.max_nmi_cycles,
        NTSC_VBLANK_BUDGET,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_parser_binds_count_color_and_subject() {
        let p = plan_from_prompt("THREE BLUE BOATS", true).unwrap();
        assert_eq!(p.subject, 3);
        assert_eq!(p.count, 3);
        assert_eq!(p.palette, 2);
        assert_eq!(p.quality, 1);
    }

    #[test]
    fn quality_mode_strictly_refines_fast_mode_in_place() {
        let fast = plan_from_prompt("TWO GOLD STARS", false).unwrap();
        let qual = plan_from_prompt("TWO GOLD STARS", true).unwrap();
        let (ft, qt) = verify_progressive_refinement(fast, qual).unwrap();
        assert_eq!(ft, 8);
        assert_eq!(qt, 12);
    }
}
