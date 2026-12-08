#!/usr/bin/env python3
"""Unified build & verification CLI for ricohlm.

Subcommands:
  audit        Run the pure-6502 language-rule auditor under sim65 (+5 self-tests)
  convert      Download, SHA-256 verify, and convert stories260K + tok512 (repro check)
  t0           Run T0 6502 kernel parity & cycle benchmark suite under sim65
  t3           Run T3 integer vs float fidelity gate across all 5 receipt prompts
  build        Assemble & link both SXROM and MMC5 NES 2.0 ROMs and verify headers
  t1t2         Run headless cycle-accurate NES-2.0 harness for T1 & T2 parity + timing
  all          Run every check end to end
"""

from __future__ import annotations

import argparse
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BUILD = ROOT / "build"


def run(cmd: list[str], cwd: Path = ROOT) -> None:
    print(f"$ {' '.join(cmd)}")
    subprocess.run(cmd, check=True, cwd=cwd)


def cmd_audit() -> None:
    run([sys.executable, "tools/audit/run_audit.py"])


def cmd_convert() -> None:
    run([sys.executable, "tools/convert/convert.py", "--check-repro"])


def cmd_t0() -> None:
    run([sys.executable, "test/sim65/test_kernels.py"])


def cmd_t3() -> None:
    run([sys.executable, "tools/reference/int_ref.py", "--steps", "48"])


def cmd_build() -> None:
    BUILD.mkdir(parents=True, exist_ok=True)
    # 1. SXROM (Mapper 1, MMC1, 512 KiB PRG-ROM + 32 KiB PRG-RAM + 8 KiB CHR-RAM)
    run(["ca65", "-t", "none", "-I", str(ROOT), "src/rom_sxrom.s", "-o", "build/rom_sxrom.o"])
    run(["ld65", "-C", "cfg/sxrom.cfg", "build/rom_sxrom.o", "-o", "build/ricohlm_sxrom.nes", "-m", "build/ricohlm_sxrom.map"])
    run([sys.executable, "tools/verify_nes_header.py", "build/ricohlm_sxrom.nes", "1"])

    # 2. EWROM (Mapper 5, MMC5, 512 KiB PRG-ROM + 32 KiB PRG-RAM + 8 KiB CHR-ROM)
    run(["ca65", "-t", "none", "-I", str(ROOT), "src/rom_mmc5.s", "-o", "build/rom_mmc5.o"])
    run(["ld65", "-C", "cfg/mmc5.cfg", "build/rom_mmc5.o", "-o", "build/ricohlm_mmc5.nes", "-m", "build/ricohlm_mmc5.map"])
    run([sys.executable, "tools/verify_nes_header.py", "build/ricohlm_mmc5.nes", "5"])


def cmd_t1t2() -> None:
    run([sys.executable, "test/emu/run_rom_parity.py", "--tokens", "8", "--presets", "0", "1", "2", "3", "4"])


def cmd_hygiene() -> None:
    run([sys.executable, "tools/check_hygiene.py"])


def main() -> int:
    parser = argparse.ArgumentParser(description="ricohlm build & verification driver")
    parser.add_argument(
        "target",
        choices=["audit", "convert", "t0", "t3", "build", "t1t2", "hygiene", "all"],
        help="Pipeline stage to run",
    )
    args = parser.parse_args()

    if args.target == "audit":
        cmd_audit()
    elif args.target == "convert":
        cmd_convert()
    elif args.target == "t0":
        cmd_t0()
    elif args.target == "t3":
        cmd_t3()
    elif args.target == "build":
        cmd_build()
    elif args.target == "t1t2":
        cmd_t1t2()
    elif args.target == "hygiene":
        cmd_hygiene()
    elif args.target == "all":
        cmd_audit()
        cmd_convert()
        cmd_t0()
        cmd_t3()
        cmd_build()
        cmd_t1t2()
        cmd_hygiene()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
