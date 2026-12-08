#!/usr/bin/env python3
"""Repository hygiene and policy checker (enforces AGENTS.md gates)."""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

FORBIDDEN_EXTS = {
    ".bin",
    ".pt",
    ".gguf",
    ".safetensors",
    ".nes",
    ".fds",
    ".rom",
    ".unf",
    ".dsk",
    ".sav",
    ".ppm",
}

TEXT_EXTS = {".md", ".s", ".inc", ".cfg", ".py", ".c", ".h", ".lua", ".yml", ".yaml", ".txt", ".rs", ".toml"}


def has_emoji(text: str) -> bool:
    for ch in text:
        cp = ord(ch)
        if (
            0x1F300 <= cp <= 0x1FAFF
            or 0x2600 <= cp <= 0x27BF
            or 0xFE00 <= cp <= 0xFE0F
        ):
            return True
    return False


def main() -> int:
    res = subprocess.run(
        ["git", "ls-files"],
        capture_output=True,
        text=True,
        check=True,
        cwd=ROOT,
    )
    tracked = [Path(line.strip()) for line in res.stdout.splitlines() if line.strip()]
    errors: list[str] = []

    for rel in tracked:
        if rel.suffix.lower() in FORBIDDEN_EXTS:
            errors.append(f"Forbidden binary tracked in git: {rel.as_posix()}")
            continue
        full = ROOT / rel
        if not full.exists() or rel.suffix.lower() not in TEXT_EXTS:
            continue
        # Skip self so forbidden character literals in checker do not false-positive
        if rel.as_posix() == "tools/check_hygiene.py":
            continue
        content = full.read_text(encoding="utf-8", errors="replace")
        if "\u2014" in content:
            errors.append(f"Em dash found in {rel.as_posix()}")
        if "\u2013" in content:
            errors.append(f"En dash found in {rel.as_posix()}")
        if has_emoji(content):
            errors.append(f"Emoji character found in {rel.as_posix()}")
        if rel.parts[:2] == (".github", "workflows") and "cancel-in-progress: true" in content:
            errors.append(f"Forbidden cancel-in-progress: true in {rel.as_posix()}")

    if errors:
        for e in errors:
            print(f"HYGIENE FAIL: {e}", file=sys.stderr)
        return 1

    print(f"Repository hygiene PASSED ({len(tracked)} tracked files checked).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
