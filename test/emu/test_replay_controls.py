#!/usr/bin/env python3
"""Wave 6 (#5): Fail-closed controller-to-ROM replay & negative controls test suite.

Verifies on BOTH SXROM (Mapper 1) and EWROM (Mapper 5, real Mode 3 power-on boot):
  1. Positive cold-boot replay with ZERO RAM preset injection (--no-inject) against
     exact (pos, token_id, crc16) tuples from tools/reference/int_ref.py.
  2. Real NES Controller 1 ($4016) replay:
     - SELECT ($20) toggles active nametable NT0 -> NT2 (Model Inspector).
     - B ($40) toggles Phosphor Green ($1A) -> Warm Amber ($17).
  3. Worst-case NMI VBlank cycle high-water <= 2,273 cycles (NTSC hardware budget).
  4. Four mandatory fail-closed negative controls that MUST fail non-zero:
     - Wrong CRC in expected tuple file
     - Swapped expected rows
     - Frame-budget timeout before completing tuples
     - Stopping early before expected tuple count
"""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BUILD = ROOT / "build"

sys.path.insert(0, str(ROOT / "test" / "emu"))
sys.path.insert(0, str(ROOT / "tools" / "reference"))
from int_ref import IntTransformer, crc16_update_token  # noqa: E402
from run_rom_parity import compile_harness  # noqa: E402

NTSC_VBLANK_BUDGET = 2273


def generate_bos_tuples(count: int = 4) -> list[tuple[int, int, int]]:
    ref = IntTransformer()
    ref.reset_cache()
    tid = 1
    crc = 0xFFFF
    rows: list[tuple[int, int, int]] = []
    for pos in range(count):
        logits = ref.forward(tid, pos)
        nxt, _ = ref.sample_next(logits, top_k=1)
        crc = crc16_update_token(crc, nxt)
        rows.append((pos, nxt, crc))
        tid = nxt
    return rows


def write_expect(path: Path, rows: list[tuple[int, int, int]]) -> None:
    lines = [f"{p} {tid} 0x{crc:04X}" for p, tid, crc in rows]
    path.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")


def parse_summary(stdout: str) -> dict[str, int]:
    for line in stdout.splitlines():
        if line.startswith("SUMMARY "):
            out: dict[str, int] = {}
            for tok in line.split()[1:]:
                k, v = tok.split("=")
                out[k] = int(v, 0)
            return out
    raise RuntimeError(f"Missing SUMMARY line in harness output:\n{stdout}")


def main() -> int:
    harness = compile_harness()
    sxrom = BUILD / "ricohlm_sxrom.nes"
    mmc5 = BUILD / "ricohlm_mmc5.nes"
    if not sxrom.exists() or not mmc5.exists():
        raise FileNotFoundError("ROMs missing. Run `python tools/build.py build` first.")

    rows = generate_bos_tuples(4)
    exp_good = BUILD / "mesen_expected.txt"
    write_expect(exp_good, rows)

    print("[Wave 6 #5] Testing strict zero-injection controller replay on SXROM & MMC5...")
    for label, rom in (("SXROM", sxrom), ("MMC5", mmc5)):
        # Real pad inputs: press SELECT at frame 60, release at 62; press B at frame 90, release at 92
        cap_term = BUILD / f"cap_{label.lower()}_term.ppm"
        cap_insp = BUILD / f"cap_{label.lower()}_insp.ppm"
        res = subprocess.run(
            [
                str(harness),
                str(rom),
                "--no-inject",
                "--max-tokens",
                "4",
                "--expect",
                str(exp_good),
                "--max-frames",
                "6000",
                "--capture",
                f"310:{cap_term}",
                "--pad",
                "320:0x20",
                "--pad",
                "322:0x00",
                "--pad",
                "340:0x40",
                "--pad",
                "342:0x00",
                "--capture",
                f"360:{cap_insp}",
            ],
            capture_output=True,
            text=True,
            check=True,
            cwd=ROOT,
        )
        summary = parse_summary(res.stdout)
        assert summary["selftest"] == 1, f"{label}: selftest failed"
        assert summary["nt"] == 2, f"{label}: SELECT button did not toggle to NT2 Inspector (nt={summary['nt']})"
        assert summary["pal1"] == 0x17, f"{label}: B button did not toggle to Warm Amber $17 (pal1=0x{summary['pal1']:02X})"
        assert summary["max_nmi_cyc"] <= NTSC_VBLANK_BUDGET, (
            f"{label}: NMI exceeded 2,273-cycle VBlank budget: {summary['max_nmi_cyc']} cycles!"
        )
        assert cap_term.exists() and cap_term.stat().st_size > 180000
        assert cap_insp.exists() and cap_insp.stat().st_size > 180000
        # Clean up temporary capture ppms
        cap_term.unlink(missing_ok=True)
        cap_insp.unlink(missing_ok=True)
        print(
            f"  [PASS] {label:<5}: 4/4 tuples exact (zero RAM inject), SELECT->NT2 OK, B->Amber OK, "
            f"worst NMI={summary['max_nmi_cyc']}/{NTSC_VBLANK_BUDGET} cyc, frames={summary['frames']}"
        )

    print("[Wave 6 #5] Running 4 mandatory fail-closed negative controls...")
    # 1. Wrong CRC
    bad_crc = BUILD / "neg_bad_crc.txt"
    bad_rows = list(rows)
    p0, id0, c0 = bad_rows[1]
    bad_rows[1] = (p0, id0, c0 ^ 0x00FF)
    write_expect(bad_crc, bad_rows)
    r1 = subprocess.run(
        [str(harness), str(sxrom), "--no-inject", "--max-tokens", "4", "--expect", str(bad_crc)],
        capture_output=True,
        text=True,
        cwd=ROOT,
    )
    assert r1.returncode != 0 and "tuple mismatch" in r1.stderr, f"Negative control 1 (wrong CRC) failed to reject!"
    print("  [OK] Negative control 1 (wrong CRC) -> REJECTED")

    # 2. Swapped expected rows
    swapped = BUILD / "neg_swapped.txt"
    write_expect(swapped, [rows[1], rows[0], rows[2], rows[3]])
    r2 = subprocess.run(
        [str(harness), str(sxrom), "--no-inject", "--max-tokens", "4", "--expect", str(swapped)],
        capture_output=True,
        text=True,
        cwd=ROOT,
    )
    assert r2.returncode != 0 and "tuple mismatch" in r2.stderr, f"Negative control 2 (swapped rows) failed to reject!"
    print("  [OK] Negative control 2 (swapped rows) -> REJECTED")

    # 3. Frame timeout before completing tuples
    r3 = subprocess.run(
        [
            str(harness),
            str(sxrom),
            "--no-inject",
            "--max-tokens",
            "4",
            "--expect",
            str(exp_good),
            "--max-frames",
            "120",
        ],
        capture_output=True,
        text=True,
        cwd=ROOT,
    )
    assert r3.returncode != 0 and "frame timeout" in r3.stderr, f"Negative control 3 (timeout) failed to reject!"
    print("  [OK] Negative control 3 (frame timeout) -> REJECTED")

    # 4. Premature stop before expected count
    r4 = subprocess.run(
        [str(harness), str(sxrom), "--no-inject", "--max-tokens", "2", "--expect", str(exp_good)],
        capture_output=True,
        text=True,
        cwd=ROOT,
    )
    assert r4.returncode != 0 and "stopped after 2/4" in r4.stderr, f"Negative control 4 (early end) failed to reject!"
    print("  [OK] Negative control 4 (early end) -> REJECTED")

    bad_crc.unlink(missing_ok=True)
    swapped.unlink(missing_ok=True)
    print("\nWAVE 6 (#5) STRICT CONTROLLER REPLAY & NEGATIVE CONTROLS PASSED!")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
