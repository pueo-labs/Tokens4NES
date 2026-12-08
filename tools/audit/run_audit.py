#!/usr/bin/env python3
"""Build and run the 6502 language-rule auditor under sim65.

Also runs a 5-case planted-violation self-test proving every rule fires.
"""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BUILD_DIR = ROOT / "build"
AUDITOR_S = ROOT / "tools" / "audit" / "auditor.s"
AUDITOR_CFG = ROOT / "cfg" / "sim65_raw.cfg"
AUDITOR_O = BUILD_DIR / "auditor.o"
AUDITOR_SIM = BUILD_DIR / "auditor.sim"


def build_auditor() -> None:
    BUILD_DIR.mkdir(parents=True, exist_ok=True)
    subprocess.run(
        ["ca65", "-t", "none", str(AUDITOR_S), "-o", str(AUDITOR_O)],
        check=True,
        cwd=ROOT,
    )
    subprocess.run(
        ["ld65", "-C", str(AUDITOR_CFG), str(AUDITOR_O), "-o", str(AUDITOR_SIM)],
        check=True,
        cwd=ROOT,
    )


def run_sim65(manifest_path: Path) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["sim65", "-c", str(AUDITOR_SIM), str(manifest_path)],
        capture_output=True,
        text=True,
        cwd=ROOT,
    )


def gather_repo_manifest(manifest_path: Path) -> tuple[int, int]:
    src_files: list[str] = []
    for scan_root in (ROOT / "src", ROOT / "examples"):
        if scan_root.exists():
            for p in sorted(scan_root.rglob("*")):
                if p.is_file():
                    src_files.append(p.relative_to(ROOT).as_posix())

    git_res = subprocess.run(
        ["git", "ls-files"],
        capture_output=True,
        text=True,
        check=True,
        cwd=ROOT,
    )
    git_files = [line.strip() for line in git_res.stdout.splitlines() if line.strip()]

    lines = [f"SRC {p}" for p in src_files] + [f"GIT {p}" for p in git_files]
    manifest_path.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    return len(src_files), len(git_files)


def run_planted_selftests() -> None:
    tmp_dir = BUILD_DIR / "audit_selftest"
    if tmp_dir.exists():
        shutil.rmtree(tmp_dir)
    tmp_dir.mkdir(parents=True, exist_ok=True)

    cases = [
        (
            "R1_non_asm",
            "evil.c",
            "int main() { return 0; }\n",
            "SRC {path}\n",
            "[R1]",
        ),
        (
            "R2_cc65_runtime",
            "bad_rt.s",
            ".import pushax\nlda #0\nrts\n",
            "SRC {path}\n",
            "[R2]",
        ),
        (
            "R3_bad_incbin",
            "bad_inc.s",
            '.incbin "thirdparty/stolen_kernel.bin"\n',
            "SRC {path}\n",
            "[R3]",
        ),
        (
            "R4_fpga_reg",
            "bad_hw.s",
            "; comment mentioning $5500 is fine\nlda $5500\nrts\n",
            "SRC {path}\n",
            "[R4]",
        ),
        (
            "R5_tracked_bin",
            "dummy.s",
            "lda #0\n",
            "GIT models/stories260K.bin\n",
            "[R5]",
        ),
    ]

    try:
        for name, fname, content, manifest_tpl, expected_tag in cases:
            fpath = tmp_dir / fname
            fpath.write_text(content, encoding="utf-8", newline="\n")
            rel = fpath.relative_to(ROOT).as_posix()
            mpath = tmp_dir / f"{name}.manifest"
            mpath.write_text(manifest_tpl.format(path=rel), encoding="utf-8", newline="\n")
            res = run_sim65(mpath)
            if res.returncode == 0:
                raise RuntimeError(
                    f"Planted violation {name} unexpectedly PASSED!\nstdout={res.stdout}\nstderr={res.stderr}"
                )
            if expected_tag not in res.stderr:
                raise RuntimeError(
                    f"Planted violation {name} failed without expected tag {expected_tag}.\nstderr={res.stderr}"
                )
            print(f"  [OK] planted violation caught: {name} -> {expected_tag}")
    finally:
        shutil.rmtree(tmp_dir, ignore_errors=True)


def main() -> int:
    parser = argparse.ArgumentParser(description="Run ricohlm 6502 language-rule auditor")
    parser.add_argument("--no-selftest", action="store_true", help="Skip planted violation self-tests")
    args = parser.parse_args()

    build_auditor()
    manifest = BUILD_DIR / "audit_manifest.txt"
    n_src, n_git = gather_repo_manifest(manifest)

    res = run_sim65(manifest)
    sys.stdout.write(res.stdout)
    if res.stderr:
        sys.stderr.write(res.stderr)
    if res.returncode != 0:
        print(f"Repository audit FAILED (scanned {n_src} src files, {n_git} git files).", file=sys.stderr)
        return 1

    print(f"Repository audit PASSED (scanned {n_src} src files, {n_git} git files).")

    if not args.no_selftest:
        print("Running 5 planted-violation self-tests under sim65...")
        run_planted_selftests()
        print("All 5 planted-violation self-tests PASSED.")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
