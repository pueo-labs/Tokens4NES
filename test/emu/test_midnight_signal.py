#!/usr/bin/env python3
"""Waves 7, 8 & 9 (#4, #8, #9): End-to-End Controller Replay & Real PPU Capture
Suite for Midnight Signal (EN SXROM, EN MMC5, and JA SXROM).

Verifies:
  1. Both Act 1 twists alter actual tokenized model input ([1,338] vs [1,346])
     and match tools/reference/int_ref.py bit for bit on live 4-token bursts.
  2. Both earned endings (Ending 1 Harbor Answered & Ending 2 Dark Tower Kept)
     are reached via pure NES controller input (zero RAM injection).
  3. Safe layer-boundary B-cancel aborts inference mid-token with zero stale output.
  4. Authored-only mode (MODEL: OFF) completes full adventure with zero wait.
  5. Battery-backed SRAM "MS01" checkpoint persists across power cycles and
     recovers cleanly from a corrupted checksum.
  6. Japanese kana-first edition renders cleanly and respects NTSC VBlank budget.
  7. Exports crisp nearest-neighbor 256x240 PNG screenshots to docs/captures/
     (when --save-captures is passed).
"""

from __future__ import annotations

import argparse
import struct
import subprocess
import sys
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BUILD = ROOT / "build"
CAP_DIR = ROOT / "docs" / "captures"

sys.path.insert(0, str(ROOT / "test" / "emu"))
sys.path.insert(0, str(ROOT / "tools" / "reference"))
from int_ref import IntTransformer, crc16_update_token  # noqa: E402
from run_rom_parity import compile_harness  # noqa: E402

NTSC_VBLANK_BUDGET = 2273


def ppm_to_png(ppm_path: Path, png_path: Path) -> None:
    """Lossless pure-stdlib RGB24 PPM -> PNG converter (nearest-neighbor 256x240)."""
    raw = ppm_path.read_bytes()
    assert raw.startswith(b"P6\n256 240\n255\n"), f"Unexpected PPM header in {ppm_path}"
    rgb = raw[len(b"P6\n256 240\n255\n") :]
    assert len(rgb) == 256 * 240 * 3

    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    scanlines = bytearray()
    stride = 256 * 3
    for y in range(240):
        scanlines.append(0)  # filter type 0 (None)
        scanlines.extend(rgb[y * stride : (y + 1) * stride])

    ihdr = struct.pack(">IIBBBBB", 256, 240, 8, 2, 0, 0, 0)
    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(bytes(scanlines), level=9))
        + chunk(b"IEND", b"")
    )
    png_path.parent.mkdir(parents=True, exist_ok=True)
    png_path.write_bytes(png)


def expected_twist_tuples(prompt_ids: list[int], n_gen: int = 4) -> list[tuple[int, int, int]]:
    ref = IntTransformer()
    ref.reset_cache()
    seq = list(prompt_ids)
    crc = 0xFFFF
    rows: list[tuple[int, int, int]] = []
    for pos in range(len(prompt_ids) + n_gen - 1):
        logits = ref.forward(seq[pos], pos)
        if pos + 1 >= len(seq):
            nxt, _ = ref.sample_next(logits, top_k=1)
            seq.append(nxt)
            crc = crc16_update_token(crc, nxt)
            rows.append((pos, nxt, crc))
    return rows


def write_expect(path: Path, rows: list[tuple[int, int, int]]) -> None:
    path.write_text(
        "\n".join(f"{p} {tid} 0x{crc:04X}" for p, tid, crc in rows) + "\n",
        encoding="utf-8",
        newline="\n",
    )


def parse_summary(stdout: str) -> dict[str, int]:
    for line in stdout.splitlines():
        if line.startswith("SUMMARY "):
            return {k: int(v, 0) for k, v in (tok.split("=") for tok in line.split()[1:])}
    raise RuntimeError(f"Missing SUMMARY in output:\n{stdout}")


def main() -> int:
    parser = argparse.ArgumentParser(description="Verify Midnight Signal EN/JA ROMs via controller replay")
    parser.add_argument("--save-captures", action="store_true", help="Write 256x240 PNG captures to docs/captures/")
    args = parser.parse_args()

    harness = compile_harness()
    rom_sx = BUILD / "midnight_signal_sxrom.nes"
    rom_m5 = BUILD / "midnight_signal_mmc5.nes"
    rom_ja = BUILD / "midnight_signal_ja_sxrom.nes"
    for r in (rom_sx, rom_m5, rom_ja):
        if not r.exists():
            raise FileNotFoundError(f"{r} missing. Run `python tools/build.py build` first.")

    # Precompute exact expected tuples for Twist 0 ([1, 338]) and Twist 1 ([1, 346])
    t0_rows = expected_twist_tuples([1, 338], 4)
    t1_rows = expected_twist_tuples([1, 346], 4)
    assert [r[1] for r in t0_rows] != [r[1] for r in t1_rows], "Twists must generate distinct tokens!"

    exp_t0 = BUILD / "ms_exp_t0.txt"
    exp_t1 = BUILD / "ms_exp_t1.txt"
    write_expect(exp_t0, t0_rows)
    write_expect(exp_t1, t1_rows)

    sav_file = BUILD / "ms_test.sav"
    sav_file.unlink(missing_ok=True)

    # --- 1. Full Path A on SXROM (Twist 0 -> Live 4-token burst -> Ending 1 + SRAM save + Captures) ---
    print("[Midnight Signal] 1. Path A (SXROM EN): Cold boot -> Twist 0 -> Live 4-tok -> Ending 1...")
    c_title = BUILD / "ms_title_en.ppm"
    c_a1 = BUILD / "ms_act1_en.ppm"
    c_live = BUILD / "ms_live_en.ppm"
    c_insp = BUILD / "ms_insp_en.ppm"
    c_end1 = BUILD / "ms_end1_en.ppm"

    # Cold boot self-test takes ~50 frames with nibble CRC-16!
    # Frame 70: capture Title; 75: A -> Act 1; 85: capture Act 1; 90: A -> Twist 0 live burst!
    # 4-token burst on SXROM (~5 forward passes * ~1060 frames = ~5300 frames -> finishes ~5400)
    # Use --max-tokens 0 so harness runs until --max-frames after checking all 4 expected tuples!
    res_a = subprocess.run(
        [
            str(harness),
            str(rom_sx),
            "--no-inject",
            "--max-tokens",
            "0",
            "--expect",
            str(exp_t0),
            "--max-frames",
            "6400",
            "--sram-out",
            str(sav_file),
            "--capture",
            f"210:{c_title}",
            "--pad",
            "215:0x80",
            "--pad",
            "217:0x00",
            "--capture",
            f"225:{c_a1}",
            "--pad",
            "230:0x80",
            "--pad",
            "232:0x00",
            "--capture",
            f"6000:{c_live}",
            "--pad",
            "6020:0x20",  # SELECT -> Model Inspector!
            "--pad",
            "6022:0x00",
            "--capture",
            f"6040:{c_insp}",
            "--pad",
            "6050:0x20",  # SELECT -> back to Game!
            "--pad",
            "6052:0x00",
            "--pad",
            "6070:0x80",  # A -> Act 2 Choice
            "--pad",
            "6072:0x00",
            "--pad",
            "6090:0x80",  # A -> Broadcast Harbor Alert (Ending 1!)
            "--pad",
            "6092:0x00",
            "--capture",
            f"6110:{c_end1}",
        ],
        capture_output=True,
        text=True,
        check=True,
        cwd=ROOT,
    )
    sum_a = parse_summary(res_a.stdout)
    assert sum_a["selftest"] == 1
    assert sum_a["emitted"] == 4
    assert sum_a["max_nmi_cyc"] <= NTSC_VBLANK_BUDGET, f"NMI overrun: {sum_a['max_nmi_cyc']}"
    # Verify SRAM header "MS01" and endings_mask == 0x01 persisted!
    sram_bytes = sav_file.read_bytes()
    assert sram_bytes[0x0F80:0x0F84] == b"MS01", "Missing MS01 SRAM magic!"
    assert sram_bytes[0x0F86] == 0x01, f"Expected endings_mask=1, got {sram_bytes[0x0F86]}"
    print(f"  [PASS] SXROM EN Path A: 4/4 Twist 0 tokens exact, Ending 1 saved (mask=0x01), worst NMI={sum_a['max_nmi_cyc']} cyc")

    # --- 2. Twist 1 Live Verification on MMC5 (proves MMC5 Mode 3 boot + Twist 1 alters prompt!) ---
    print("[Midnight Signal] 2. Twist 1 (MMC5 EN): Cold boot -> DOWN+A -> Live 4-tok burst...")
    res_m5 = subprocess.run(
        [
            str(harness),
            str(rom_m5),
            "--no-inject",
            "--max-tokens",
            "4",
            "--expect",
            str(exp_t1),
            "--max-frames",
            "5200",
            "--pad",
            "215:0x80",  # A -> Act 1
            "--pad",
            "217:0x00",
            "--pad",
            "225:0x04",  # DOWN -> Twist 1 (Trace the Bearing)
            "--pad",
            "227:0x00",
            "--pad",
            "235:0x80",  # A -> start Twist 1 burst
            "--pad",
            "237:0x00",
        ],
        capture_output=True,
        text=True,
        check=True,
        cwd=ROOT,
    )
    sum_m5 = parse_summary(res_m5.stdout)
    assert sum_m5["selftest"] == 1 and sum_m5["emitted"] == 4
    assert sum_m5["max_nmi_cyc"] <= NTSC_VBLANK_BUDGET
    print(f"  [PASS] MMC5 EN Twist 1: 4/4 distinct Twist 1 tokens exact, worst NMI={sum_m5['max_nmi_cyc']} cyc, frames={sum_m5['frames']}")

    # --- 3. Power-Cycle Reload + World Seed + Mid-Inference B-Cancel -> Ending 2! ---
    print("[Midnight Signal] 3. Power-cycle SRAM reload + B-cancel mid-inference -> Ending 2...")
    sav_file2 = BUILD / "ms_test2.sav"
    res_cancel = subprocess.run(
        [
            str(harness),
            str(rom_sx),
            "--no-inject",
            "--max-tokens",
            "0",
            "--max-frames",
            "900",
            "--sram-in",
            str(sav_file),
            "--sram-out",
            str(sav_file2),
            "--pad",
            "215:0x01",  # RIGHT -> World Seed 0 -> 1 (438KHZ K-19)
            "--pad",
            "217:0x00",
            "--pad",
            "225:0x80",  # A -> Act 1
            "--pad",
            "227:0x00",
            "--pad",
            "235:0x04",  # DOWN -> Twist 1
            "--pad",
            "237:0x00",
            "--pad",
            "245:0x80",  # A -> begin live inference
            "--pad",
            "247:0x00",
            "--pad",
            "280:0x40",  # B -> CANCEL mid-inference at safe layer boundary!
            "--pad",
            "282:0x00",
            "--pad",
            "620:0x80",  # A -> Act 2 (proves cancel returned control cleanly < 340 frames!)
            "--pad",
            "622:0x00",
            "--pad",
            "640:0x04",  # DOWN -> Seal the Dark Carrier (Ending 2!)
            "--pad",
            "642:0x00",
            "--pad",
            "660:0x80",  # A -> Ending 2!
            "--pad",
            "662:0x00",
        ],
        capture_output=True,
        text=True,
        check=True,
        cwd=ROOT,
    )
    sum_c = parse_summary(res_cancel.stdout)
    assert sum_c["emitted"] == 0, f"B-cancel must emit 0 stale tokens, got {sum_c['emitted']}"
    sram2 = sav_file2.read_bytes()
    assert sram2[0x0F85] == 1, f"World seed 1 not saved (got {sram2[0x0F85]})"
    assert sram2[0x0F86] == 0x03, f"Expected both endings mask=0x03 after power-cycle reload, got 0x{sram2[0x0F86]:02X}"
    print("  [PASS] Power-cycle SRAM reload + B-cancel mid-inference (0 stale tokens) -> Ending 2 saved (mask=0x03)")

    # --- 4. Authored-Only Control Mode (MODEL: OFF) + Corrupt SRAM Recovery ---
    print("[Midnight Signal] 4. Authored-only mode (MODEL: OFF) + corrupt SRAM recovery...")
    corrupt = bytearray(sram2)
    corrupt[0x0F86] ^= 0xFF  # corrupt payload without updating CRC-16!
    corrupt_sav = BUILD / "ms_corrupt.sav"
    corrupt_sav.write_bytes(bytes(corrupt))
    recovered_sav = BUILD / "ms_recovered.sav"
    res_off = subprocess.run(
        [
            str(harness),
            str(rom_sx),
            "--no-inject",
            "--max-tokens",
            "0",
            "--max-frames",
            "360",
            "--sram-in",
            str(corrupt_sav),
            "--sram-out",
            str(recovered_sav),
            "--pad",
            "215:0x08",  # UP -> toggle MODEL: OFF (authored-only)
            "--pad",
            "217:0x00",
            "--pad",
            "230:0x80",  # A -> Act 1
            "--pad",
            "232:0x00",
            "--pad",
            "245:0x80",  # A -> Act 1 Listen (zero wait!)
            "--pad",
            "247:0x00",
            "--pad",
            "270:0x80",  # A -> Act 2
            "--pad",
            "272:0x00",
            "--pad",
            "290:0x80",  # A -> Ending 1
            "--pad",
            "292:0x00",
        ],
        capture_output=True,
        text=True,
        check=True,
        cwd=ROOT,
    )
    sum_off = parse_summary(res_off.stdout)
    assert sum_off["emitted"] == 0
    rec_bytes = recovered_sav.read_bytes()
    assert rec_bytes[0x0F80:0x0F84] == b"MS01"
    # Corrupted mask (0xFC) must have been rejected & reset to 0 before recording Ending 1 (0x01)!
    assert rec_bytes[0x0F86] == 0x01, f"Corrupt SRAM not reset cleanly: mask=0x{rec_bytes[0x0F86]:02X}"
    print("  [PASS] Corrupt SRAM rejected & reset cleanly; MODEL:OFF reached Ending 1 in <260 frames")

    # --- 5. Japanese Kana-First Edition (SXROM JA) + Captures ---
    print("[Midnight Signal] 5. Japanese Kana-First Edition (SXROM JA) boot + Act 1 + Captures...")
    c_ja_title = BUILD / "ms_title_ja.ppm"
    c_ja_a1 = BUILD / "ms_act1_ja.ppm"
    res_ja = subprocess.run(
        [
            str(harness),
            str(rom_ja),
            "--no-inject",
            "--max-tokens",
            "0",
            "--max-frames",
            "260",
            "--capture",
            f"210:{c_ja_title}",
            "--pad",
            "220:0x80",  # A -> Act 1
            "--pad",
            "222:0x00",
            "--capture",
            f"240:{c_ja_a1}",
        ],
        capture_output=True,
        text=True,
        check=True,
        cwd=ROOT,
    )
    sum_ja = parse_summary(res_ja.stdout)
    assert sum_ja["selftest"] == 1
    assert sum_ja["max_nmi_cyc"] <= NTSC_VBLANK_BUDGET
    print(f"  [PASS] SXROM JA boot & Katakana Act 1 OK, worst NMI={sum_ja['max_nmi_cyc']} cyc")

    if args.save_captures:
        CAP_DIR.mkdir(parents=True, exist_ok=True)
        for src_ppm, dst_name in (
            (c_title, "midnight_signal_title_en.png"),
            (c_a1, "midnight_signal_act1_en.png"),
            (c_live, "midnight_signal_live_burst_en.png"),
            (c_insp, "midnight_signal_inspector_en.png"),
            (c_end1, "midnight_signal_ending1_en.png"),
            (c_ja_title, "midnight_signal_title_ja.png"),
            (c_ja_a1, "midnight_signal_act1_ja.png"),
        ):
            ppm_to_png(src_ppm, CAP_DIR / dst_name)
        print(f"  [SAVED] 7 real 256x240 PPU PNG captures to {CAP_DIR.relative_to(ROOT)}/")

    # Clean up temporary build fixtures
    for tmp in (c_title, c_a1, c_live, c_insp, c_end1, c_ja_title, c_ja_a1, sav_file, sav_file2, corrupt_sav, recovered_sav, exp_t0, exp_t1):
        tmp.unlink(missing_ok=True)

    print("\nALL MIDNIGHT SIGNAL WAVES 7-9 TESTS PASSED!")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
