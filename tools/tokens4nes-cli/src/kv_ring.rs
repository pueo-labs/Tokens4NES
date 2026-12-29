//! Attention-Sink + KV-Ring Multi-Wrap Verification on Both SXROM & MMC5 (#108).
//!
//! Proves the #108 ring-buffer layout fixture: advance past 84 positions (220 positions =
//! 2 full cache wraps + 56 steps) with 4 pinned attention sinks [0..3] and an
//! 80-slot circular ring [4..83], verifying bit-exact `synthetic-fixture` parity across:
//!   - Rust integer reference
//!   - Pure-6502 SXROM (MMC1) cartridge
//!   - Pure-6502 MMC5 (EWROM) cartridge
//!
//! Includes a planted sink-overwrite negative control caught fail-closed.

use crate::nes2::sha256_hex;
use crate::nes_emu::{run_nes_rom, RunConfig};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const SXROM_CFG: &str = include_str!("../../../cfg/sxrom.cfg");
const MMC5_CFG: &str = include_str!("../../../cfg/mmc5.cfg");
const ROM_SXROM_S: &str = include_str!("../../../examples/kv_ring/rom_sxrom.s");
const ROM_MMC5_S: &str = include_str!("../../../examples/kv_ring/rom_mmc5.s");
const RING_6502_INC: &str = include_str!("../../../examples/kv_ring/ring_6502.inc");

pub const SINK_SLOTS: usize = 4;
pub const TOTAL_SLOTS: usize = 84;
pub const RING_SLOTS: usize = TOTAL_SLOTS - SINK_SLOTS; // 80
pub const NUM_STEPS: usize = 220; // 4 + 80 + 80 + 56 = 2 full wraps + 56

#[derive(Debug, PartialEq, Eq)]
pub struct RingRefState {
    pub keys: [u8; TOTAL_SLOTS],
    pub vals: [u8; TOTAL_SLOTS],
    pub milestones: [u16; 6],
    pub wraps: u8,
    pub head: u8,
    pub active: u8,
}

/// Exact Rust integer reference mirroring `examples/kv_ring/ring_6502.inc`.
pub fn run_ring_reference() -> RingRefState {
    let mut keys = [0u8; TOTAL_SLOTS];
    let mut vals = [0u8; TOTAL_SLOTS];
    let mut milestones = [0u16; 6];
    let mut m_idx = 0usize;
    let mut head = 0usize;
    let mut active = 0usize;
    let mut wraps = 0u8;

    for pos in 0..NUM_STEPS {
        let p = pos as u8;
        let k = p.wrapping_mul(3).wrapping_add(7);
        let v = p ^ 0x5A;
        keys[head] = k;
        vals[head] = v;
        if active < TOTAL_SLOTS {
            active += 1;
        }
        head += 1;
        if head >= TOTAL_SLOTS {
            head = SINK_SLOTS;
            wraps += 1;
        }
        if matches!(pos, 3 | 83 | 84 | 163 | 164 | 219) {
            let mut acc = 0u16;
            for i in 0..active {
                acc = acc
                    .wrapping_add(u16::from(keys[i] ^ vals[i]))
                    .wrapping_add(i as u16);
            }
            milestones[m_idx] = acc;
            m_idx += 1;
        }
    }
    RingRefState {
        keys,
        vals,
        milestones,
        wraps,
        head: head as u8,
        active: active as u8,
    }
}

struct TempDir(PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn verify_board(
    work: &Path,
    board: &str,
    mmc5: bool,
    bug_overwrite_sink: bool,
    expected: &RingRefState,
) -> Result<String, String> {
    let dir = work.join(format!(
        "{board}-{}",
        if bug_overwrite_sink { "bug" } else { "clean" }
    ));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::write(dir.join("board.cfg"), if mmc5 { MMC5_CFG } else { SXROM_CFG })
        .map_err(|e| e.to_string())?;
    fs::write(dir.join("rom.s"), if mmc5 { ROM_MMC5_S } else { ROM_SXROM_S })
        .map_err(|e| e.to_string())?;
    fs::write(dir.join("ring_6502.inc"), RING_6502_INC).map_err(|e| e.to_string())?;
    fs::write(
        dir.join("ring_cfg.inc"),
        format!("BUG_OVERWRITE_SINK = {}\n", u8::from(bug_overwrite_sink)),
    )
    .map_err(|e| e.to_string())?;

    let obj = dir.join("ring.o");
    let nes = dir.join("ring.nes");
    let map = dir.join("ring.map");
    let ca = Command::new("ca65")
        .args(["--cpu", "6502", "-I"])
        .arg(&dir)
        .arg("-o")
        .arg(&obj)
        .arg(dir.join("rom.s"))
        .output()
        .map_err(|e| format!("ca65: {e}"))?;
    if !ca.status.success() {
        return Err(format!("ca65 ({board}) failed:\n{}", String::from_utf8_lossy(&ca.stderr)));
    }
    let ld = Command::new("ld65")
        .arg("-C")
        .arg(dir.join("board.cfg"))
        .arg("-m")
        .arg(&map)
        .arg("-o")
        .arg(&nes)
        .arg(&obj)
        .output()
        .map_err(|e| format!("ld65: {e}"))?;
    if !ld.status.success() {
        return Err(format!("ld65 ({board}) failed:\n{}", String::from_utf8_lossy(&ld.stderr)));
    }

    let sha = sha256_hex(&fs::read(&nes).map_err(|e| e.to_string())?);
    let run = run_nes_rom(
        &nes,
        RunConfig {
            max_frames: 15,
            ..Default::default()
        },
    )?;

    if &run.prg_ram[0x200..0x204] != b"KR01" {
        return Err(format!("{board}: missing KR01 receipt"));
    }
    let wraps = run.prg_ram[0x204];
    let head = run.prg_ram[0x205];
    let active = run.prg_ram[0x206];
    let steps = run.prg_ram[0x207];
    if wraps != expected.wraps
        || head != expected.head
        || active != expected.active
        || usize::from(steps) != NUM_STEPS
    {
        return Err(format!(
            "{board}: receipt mismatch wraps={wraps}/{} head={head}/{} active={active}/{} steps={steps}/{NUM_STEPS}",
            expected.wraps, expected.head, expected.active
        ));
    }

    // Verify all 84 K/V cache slots (including pinned sinks 0..3) and all 6 wrap milestones.
    let act_keys = &run.prg_ram[0..TOTAL_SLOTS];
    let act_vals = &run.prg_ram[0x80..0x80 + TOTAL_SLOTS];
    if act_keys != expected.keys || act_vals != expected.vals {
        return Err(format!("{board}: 84-slot KV ring/sink cache mismatch"));
    }
    for (i, &exp_m) in expected.milestones.iter().enumerate() {
        let lo = run.prg_ram[0x100 + i * 2];
        let hi = run.prg_ram[0x100 + i * 2 + 1];
        let act_m = u16::from_le_bytes([lo, hi]);
        if act_m != exp_m {
            return Err(format!(
                "{board}: milestone {i} mismatch actual={act_m:#06x} expected={exp_m:#06x}"
            ));
        }
    }
    Ok(sha)
}

pub fn check() -> Result<(), String> {
    let expected = run_ring_reference();
    if expected.wraps != 2 || expected.head != 60 || expected.active != TOTAL_SLOTS as u8 {
        return Err(format!(
            "unexpected ring reference state: wraps={} head={} active={}",
            expected.wraps, expected.head, expected.active
        ));
    }
    // Verify pinned attention sinks [0..3] still hold original tokens 0..3.
    for i in 0..SINK_SLOTS {
        let p = i as u8;
        if expected.keys[i] != p.wrapping_mul(3).wrapping_add(7)
            || expected.vals[i] != (p ^ 0x5A)
        {
            return Err(format!("attention sink slot {i} was corrupted"));
        }
    }

    let dir = std::env::temp_dir().join(format!("t4n-kv-ring-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let work = TempDir(dir);

    let sx_sha = verify_board(&work.0, "sxrom", false, false, &expected)?;
    let m5_sha = verify_board(&work.0, "mmc5", true, false, &expected)?;

    // Negative control: planted wrap-to-0 bug overwrites attention sinks and MUST fail.
    if verify_board(&work.0, "sxrom", false, true, &expected).is_ok() {
        return Err("KV-ring sink-overwrite negative control unexpectedly passed".into());
    }

    println!(
        "KV ring + attention sinks (#108): {NUM_STEPS} positions ({} wraps, {SINK_SLOTS} pinned sinks + {RING_SLOTS} ring slots, final head {}) bit-exact on SXROM {} and MMC5 {} (6 wrap milestones matched) + sink-overwrite control rejected.",
        expected.wraps,
        expected.head,
        &sx_sha[..16],
        &m5_sha[..16],
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_reference_preserves_sinks_across_two_full_wraps() {
        let st = run_ring_reference();
        assert_eq!(st.wraps, 2);
        assert_eq!(st.head, 60);
        assert_eq!(st.active, 84);
        // Sinks 0..3 remain tokens 0..3
        for i in 0..4 {
            assert_eq!(st.keys[i], (i as u8).wrapping_mul(3).wrapping_add(7));
            assert_eq!(st.vals[i], (i as u8) ^ 0x5A);
        }
        // Slot 59 holds the last token (pos=219)
        assert_eq!(st.keys[59], 219u8.wrapping_mul(3).wrapping_add(7));
        assert_eq!(st.vals[59], 219u8 ^ 0x5A);
    }
}
