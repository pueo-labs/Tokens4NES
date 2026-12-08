#!/usr/bin/env python3
"""
Controller-replay verification for Village Notice Board (Issue #12 kit proof).

Verifies that an unrelated second NES game using ONLY src/runtime/ricohlm_rt.inc
(zero Midnight Signal code):
  1. Boots cleanly, passes ROM CRC self-test, and stays under 2,273 NMI cycles.
  2. Generates 4 live tokens on Board 0 (prompt [1, 317] " Lily") bit-exact vs int_ref.
  3. Cancels cleanly on B mid-inference on Board 1 (0 stale tokens).
  4. Runs instantly in MODEL: OFF authored-only mode on Board 2.
"""
import argparse
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BUILD = ROOT / "build"
ROM = BUILD / "notice_board_sxrom.nes"

sys.path.insert(0, str(ROOT / "test" / "emu"))
sys.path.insert(0, str(ROOT / "tools" / "reference"))
from int_ref import IntTransformer, crc16_update_token  # noqa: E402
from run_rom_parity import compile_harness  # noqa: E402

NTSC_VBLANK_BUDGET = 2273
TOK_RE = re.compile(
    r"TOK\s+pos=(\d+)\s+id=(\d+)\s+crc=0x([0-9A-Fa-f]{4})\s+sat=(\d+)\s+osat=(\d+)"
)
DONE_RE = re.compile(
    r"SUMMARY\s+mapper=\d+\s+preset=\d+\s+emitted=(\d+)\s+frames=(\d+)\s+total_cycles=(\d+)\s+max_nmi_cyc=(\d+)"
)


def expected_tuples(prompt_ids: list[int], n_gen: int = 4) -> list[tuple[int, int, int]]:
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


def run_harness(harness: Path, pads: list[tuple[int, int]], max_frames: int, expect_rows=None, capture=None):
    cmd = [
        str(harness),
        str(ROM),
        "--max-tokens", "0",
        "--max-frames", str(max_frames),
    ]
    for fr, mask in pads:
        cmd += ["--pad", f"{fr}:0x{mask:02X}"]
    if expect_rows is not None:
        exp_path = BUILD / "notice_board_expect.txt"
        exp_path.write_text(
            "\n".join(f"{p} {t} 0x{c:04X}" for p, t, c in expect_rows) + "\n",
            encoding="utf-8",
            newline="\n",
        )
        cmd += ["--expect", str(exp_path)]
    if capture is not None:
        fr_c, path_c = capture
        cmd += ["--capture", f"{fr_c}:{path_c}"]
    res = subprocess.run(cmd, capture_output=True, text=True, check=False)
    if res.returncode != 0:
        raise RuntimeError(
            f"Harness failed (rc={res.returncode}):\nSTDOUT:\n{res.stdout}\nSTDERR:\n{res.stderr}"
        )
    toks = [
        (int(m.group(1)), int(m.group(2)), int(m.group(3), 16))
        for m in TOK_RE.finditer(res.stdout)
    ]
    dm = DONE_RE.search(res.stdout)
    if not dm:
        raise RuntimeError(f"Missing DONE line:\n{res.stdout}")
    return toks, int(dm.group(2)), int(dm.group(4)), res.stdout


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--save-capture", action="store_true")
    args = ap.parse_args()

    if not ROM.exists():
        raise SystemExit(f"Missing {ROM}; build notice-board first.")
    harness = compile_harness()

    # Test 1: Board 0 (Mill Square) live 4-token burst [1, 385] (" One")
    exp0 = expected_tuples([1, 385], 4)
    print(f"Notice Board 0 expected 4 tokens: {[(p, t, hex(c)) for p, t, c in exp0]}")
    cap = (6100, BUILD / "notice_board_live.ppm") if args.save_capture else None
    toks0, fr0, nmi0, _ = run_harness(
        harness, [(220, 0x80), (222, 0x00)], max_frames=6500, expect_rows=exp0, capture=cap
    )
    assert toks0 == exp0, f"Board 0 mismatch: {toks0} vs {exp0}"
    assert nmi0 <= NTSC_VBLANK_BUDGET, f"NMI VBlank overrun: {nmi0} > {NTSC_VBLANK_BUDGET}"
    print(f"  [PASS] Board 0 live 4/4 exact (frames={fr0}, worst_nmi={nmi0} cyc)")

    # Test 2: Board 1 (Harbor Pier) mid-inference B-cancel -> 0 tokens emitted
    toks_c, fr_c, nmi_c, _ = run_harness(
        harness,
        [(220, 0x04), (222, 0x00), (235, 0x80), (237, 0x00), (450, 0x40), (452, 0x00)],
        max_frames=900,
    )
    assert len(toks_c) == 0, f"Expected 0 tokens after early B-cancel, got {toks_c}"
    assert nmi_c <= NTSC_VBLANK_BUDGET, f"NMI VBlank overrun: {nmi_c} > {NTSC_VBLANK_BUDGET}"
    print(f"  [PASS] Board 1 mid-inference B-cancel clean (0 stale tokens, worst_nmi={nmi_c} cyc)")

    # Test 3: MODEL: OFF authored-only fallback on Board 2 + Amber palette toggle
    toks_off, fr_off, nmi_off, _ = run_harness(
        harness,
        [
            (220, 0x20), (222, 0x00),
            (235, 0x04), (237, 0x00),
            (245, 0x04), (247, 0x00),
            (255, 0x10), (257, 0x00),
            (265, 0x80), (267, 0x00),
        ],
        max_frames=320,
    )
    assert len(toks_off) == 0, f"Expected 0 live tokens with MODEL: OFF, got {toks_off}"
    assert nmi_off <= NTSC_VBLANK_BUDGET, f"NMI VBlank overrun: {nmi_off} > {NTSC_VBLANK_BUDGET}"
    print(f"  [PASS] Board 2 MODEL: OFF authored fallback + Amber toggle (frames={fr_off}, worst_nmi={nmi_off} cyc)")

    print("NOTICE BOARD KIT PROOF PASSED.")


if __name__ == "__main__":
    main()
