#!/usr/bin/env python3
"""Unified build & verification CLI for ricohlm.

Subcommands:
  audit        Run the pure-6502 language-rule auditor under sim65 (+5 self-tests)
  convert      Download, SHA-256 verify, and convert stories260K + tok512 (repro check)
  t0           Run T0 6502 kernel parity & cycle benchmark suite under sim65
  t3           Run T3 integer vs float fidelity gate across all 5 receipt prompts
  build        Assemble & link all 8 SXROM/MMC5 NES 2.0 ROM targets and verify headers
  t1t2         Run headless cycle-accurate NES-2.0 harness for T1 & T2 parity + timing
  replay       Run Wave 6 fail-closed controller replay & 4 negative controls
  midnight     Run Waves 7-9 Midnight Signal EN/JA + SRAM + cancel + fallback suite
  kit          Run Waves 10-11 Notice Board, Museum, and Comet Dispatch kit proofs
  rust         Run Rust CLI unit tests, 37-file convert parity vs Python, and ROM inspect
  hygiene      Run repository hygiene & policy checks
  all          Run every check end to end
"""

from __future__ import annotations

import argparse
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BUILD = ROOT / "build"

ROM_TARGETS = [
    ("src/rom_sxrom.s", "cfg/sxrom.cfg", "ricohlm_sxrom.nes", "1"),
    ("src/rom_mmc5.s", "cfg/mmc5.cfg", "ricohlm_mmc5.nes", "5"),
    ("src/rom_midnight_sxrom.s", "cfg/sxrom.cfg", "midnight_signal_sxrom.nes", "1"),
    ("src/rom_midnight_mmc5.s", "cfg/mmc5.cfg", "midnight_signal_mmc5.nes", "5"),
    ("src/rom_midnight_ja_sxrom.s", "cfg/sxrom.cfg", "midnight_signal_ja_sxrom.nes", "1"),
    ("examples/notice_board/rom_notice_sxrom.s", "cfg/sxrom.cfg", "notice_board_sxrom.nes", "1"),
    ("examples/museum/rom_museum_sxrom.s", "cfg/sxrom.cfg", "museum_sxrom.nes", "1"),
    ("examples/comet_dispatch/rom_comet_sxrom.s", "cfg/sxrom.cfg", "comet_dispatch_sxrom.nes", "1"),
]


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
    for src_s, cfg_f, rom_name, mapper_id in ROM_TARGETS:
        stem = Path(rom_name).stem
        obj_f = f"build/{stem}.o"
        rom_f = f"build/{rom_name}"
        map_f = f"build/{stem}.map"
        run(["ca65", "-t", "none", "-I", str(ROOT), src_s, "-o", obj_f])
        run(["ld65", "-C", cfg_f, obj_f, "-o", rom_f, "-m", map_f])
        run([sys.executable, "tools/verify_nes_header.py", rom_f, mapper_id])


def cmd_t1t2() -> None:
    run([sys.executable, "test/emu/run_rom_parity.py", "--tokens", "8", "--presets", "0", "1", "2", "3", "4"])


def cmd_replay() -> None:
    run([sys.executable, "test/emu/test_replay_controls.py"])


def cmd_midnight() -> None:
    run([sys.executable, "test/emu/test_midnight_signal.py"])


def cmd_kit() -> None:
    run([sys.executable, "test/emu/test_notice_board.py"])
    run([sys.executable, "test/emu/test_kit_games.py"])


def cmd_rust() -> None:
    manifest = "tools/ricohlm-cli/Cargo.toml"
    run(["cargo", "test", "--manifest-path", manifest])
    run(["cargo", "run", "--release", "--quiet", "--manifest-path", manifest, "--", "doctor"])
    rs_tables = BUILD / "rust_tables_verify"
    if rs_tables.exists():
        shutil.rmtree(rs_tables)
    run([
        "cargo", "run", "--release", "--quiet", "--manifest-path", manifest, "--",
        "convert",
        "--model", "models/stories260K.bin",
        "--tokenizer", "models/tok512.bin",
        "--out", str(rs_tables),
    ])
    py_dir = ROOT / "tables"
    rs_files = sorted(p.name for p in rs_tables.iterdir() if p.is_file())
    diffs = [
        f for f in rs_files
        if (not (py_dir / f).exists()) or (py_dir / f).read_bytes() != (rs_tables / f).read_bytes()
    ]
    if len(rs_files) != 37 or diffs:
        raise RuntimeError(f"Rust vs Python converter parity failed: files={len(rs_files)}, diffs={diffs}")
    print(f"Rust vs Python converter parity PASSED ({len(rs_files)}/37 files byte-identical).")
    shutil.rmtree(rs_tables)

    for _src, _cfg, rom_name, _mid in ROM_TARGETS:
        rom_path = BUILD / rom_name
        if rom_path.exists():
            run([
                "cargo", "run", "--release", "--quiet", "--manifest-path", manifest, "--",
                "inspect", str(rom_path), "--json",
            ])


def cmd_hygiene() -> None:
    run([sys.executable, "tools/check_hygiene.py"])


def main() -> int:
    parser = argparse.ArgumentParser(description="ricohlm build & verification driver")
    parser.add_argument(
        "target",
        choices=["audit", "convert", "t0", "t3", "build", "t1t2", "replay", "midnight", "kit", "rust", "hygiene", "all"],
        help="Pipeline stage to run",
    )
    args = parser.parse_args()

    dispatch = {
        "audit": cmd_audit,
        "convert": cmd_convert,
        "t0": cmd_t0,
        "t3": cmd_t3,
        "build": cmd_build,
        "t1t2": cmd_t1t2,
        "replay": cmd_replay,
        "midnight": cmd_midnight,
        "kit": cmd_kit,
        "rust": cmd_rust,
        "hygiene": cmd_hygiene,
    }
    if args.target == "all":
        for stage in ("audit", "convert", "t0", "t3", "build", "t1t2", "replay", "midnight", "kit", "rust", "hygiene"):
            dispatch[stage]()
    else:
        dispatch[args.target]()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
