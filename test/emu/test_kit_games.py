#!/usr/bin/env python3
"""
Controller-replay verification for Wave 11 Kit Reference Games:
  - Museum of Missing Things (Issue #13): authored puzzle solves identically
    with MODEL: ON or MODEL: OFF; optional live curator caption matches int_ref.
  - Comet Dispatch (Issue #14): 60 Hz real-time orbital routing achieves
    identical 30/30 score with MODEL: ON or MODEL: OFF; serial intermission
    radio sign-off matches int_ref and stays under 2,273 NMI cycles.
"""
import argparse
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BUILD = ROOT / "build"
CAP_DIR = ROOT / "docs" / "captures"

sys.path.insert(0, str(ROOT / "test" / "emu"))
sys.path.insert(0, str(ROOT / "tools" / "reference"))
from int_ref import IntTransformer, crc16_update_token  # noqa: E402
from run_rom_parity import compile_harness  # noqa: E402
from test_midnight_signal import ppm_to_png  # noqa: E402

NTSC_VBLANK_BUDGET = 2273
TOK_RE = re.compile(
    r"TOK\s+pos=(\d+)\s+id=(\d+)\s+crc=0x([0-9A-Fa-f]{4})\s+sat=(\d+)\s+osat=(\d+)"
)
SUM_RE = re.compile(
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


def run_rom(
    harness: Path,
    rom: Path,
    pads: list[tuple[int, int]],
    max_frames: int,
    expect_rows=None,
    sram_out: Path | None = None,
    capture: tuple[int, Path] | None = None,
):
    cmd = [str(harness), str(rom), "--max-tokens", "0", "--max-frames", str(max_frames)]
    for fr, mask in pads:
        cmd += ["--pad", f"{fr}:0x{mask:02X}"]
    if expect_rows is not None:
        exp = BUILD / f"{rom.stem}_expect.txt"
        exp.write_text(
            "\n".join(f"{p} {t} 0x{c:04X}" for p, t, c in expect_rows) + "\n",
            encoding="utf-8",
            newline="\n",
        )
        cmd += ["--expect", str(exp)]
    if sram_out is not None:
        cmd += ["--sram-out", str(sram_out)]
    if capture is not None:
        cmd += ["--capture", f"{capture[0]}:{capture[1]}"]
    res = subprocess.run(cmd, capture_output=True, text=True, check=False)
    if res.returncode != 0:
        raise RuntimeError(
            f"{rom.name} failed (rc={res.returncode}):\nSTDOUT:\n{res.stdout}\nSTDERR:\n{res.stderr}"
        )
    toks = [
        (int(m.group(1)), int(m.group(2)), int(m.group(3), 16))
        for m in TOK_RE.finditer(res.stdout)
    ]
    sm = SUM_RE.search(res.stdout)
    if not sm:
        raise RuntimeError(f"Missing SUMMARY in {rom.name}:\n{res.stdout}")
    return toks, int(sm.group(2)), int(sm.group(4)), res.stdout


def test_museum(harness: Path, save_captures: bool) -> None:
    rom = BUILD / "museum_sxrom.nes"
    assert rom.exists(), f"Missing {rom}"
    print("=== Testing Museum of Missing Things (Issue #13) ===")

    exp = expected_tuples([1, 385], 4)  # Exhibit 1 (Glass Owl): BOS + " One"
    sav_on = BUILD / "museum_on.sav"
    cap_ppm = BUILD / "museum_solved.ppm"
    toks_on, fr_on, nmi_on, _ = run_rom(
        harness,
        rom,
        pads=[
            (220, 0x04), (222, 0x00),  # DOWN -> Exhibit 1 (Glass Owl)
            (235, 0x80), (237, 0x00),  # A -> Inspect clue
            (250, 0x01), (252, 0x00),  # RIGHT -> Report missing (SOLVED!)
            (265, 0x10), (267, 0x00),  # START -> Optional live curator caption
        ],
        max_frames=6500,
        expect_rows=exp,
        sram_out=sav_on,
        capture=(6200, cap_ppm) if save_captures else None,
    )
    assert toks_on == exp, f"Museum live mismatch: {toks_on} vs {exp}"
    assert nmi_on <= NTSC_VBLANK_BUDGET, f"Museum NMI overrun: {nmi_on}"
    sram_on = sav_on.read_bytes()[0x0F80:0x0F86]
    assert sram_on[:4] == b"MM01" and sram_on[4] == 0x01, f"Bad Museum SRAM: {sram_on!r}"
    print(f"  [PASS] MODEL ON: solved Case 0 (SRAM={sram_on[:4].decode()} mask=0x{sram_on[4]:02X}) + 4/4 live caption exact (worst_nmi={nmi_on} cyc)")

    # MODEL OFF: identical puzzle solve, 0 live tokens
    sav_off = BUILD / "museum_off.sav"
    toks_off, fr_off, nmi_off, _ = run_rom(
        harness,
        rom,
        pads=[
            (215, 0x20), (217, 0x00),  # SELECT -> MODEL OFF
            (225, 0x04), (227, 0x00),  # DOWN -> Exhibit 1
            (240, 0x80), (242, 0x00),  # A -> Inspect clue
            (255, 0x01), (257, 0x00),  # RIGHT -> Report missing (SOLVED!)
            (270, 0x10), (272, 0x00),  # START -> Authored curator note
        ],
        max_frames=340,
        sram_out=sav_off,
    )
    assert len(toks_off) == 0, f"Expected 0 tokens in MODEL OFF, got {toks_off}"
    sram_off = sav_off.read_bytes()[0x0F80:0x0F86]
    assert sram_off == sram_on, f"Puzzle outcome differed between MODEL ON/OFF: {sram_off!r} vs {sram_on!r}"
    assert nmi_off <= NTSC_VBLANK_BUDGET, f"Museum OFF NMI overrun: {nmi_off}"
    print(f"  [PASS] MODEL OFF: identical Case 0 solve in {fr_off} frames (0 live tokens, worst_nmi={nmi_off} cyc)")

    if save_captures:
        ppm_to_png(cap_ppm, CAP_DIR / "museum_sxrom.png")
        print(f"  [CAPTURED] {CAP_DIR / 'museum_sxrom.png'}")


def test_comet_dispatch(harness: Path, save_captures: bool) -> None:
    rom = BUILD / "comet_dispatch_sxrom.nes"
    assert rom.exists(), f"Missing {rom}"
    print("=== Testing Comet Dispatch (Issue #14) ===")

    # Exact deterministic 60 Hz wave captures (all 3 lanes -> 30/30 score!)
    # Boot self-test ends ~frame 183; Wave 0 enters gate [14..21] at frame 225..246.
    wave_pads = [
        (232, 0x80), (234, 0x00),  # Wave 0 (Lane 0): capture in gate -> +10 (10/30)
        (240, 0x04), (242, 0x00),  # DOWN -> Lane 1
        (282, 0x80), (284, 0x00),  # Wave 1 (Lane 1): capture in gate -> +10 (20/30)
        (290, 0x04), (292, 0x00),  # DOWN -> Lane 2
        (332, 0x80), (334, 0x00),  # Wave 2 (Lane 2): capture in gate -> +10 (30/30) -> Intermission!
    ]

    exp = expected_tuples([1, 403], 4)  # Intermission: BOS + " Once"
    sav_on = BUILD / "comet_on.sav"
    cap_ppm = BUILD / "comet_intermission.ppm"
    toks_on, fr_on, nmi_on, _ = run_rom(
        harness,
        rom,
        pads=wave_pads,
        max_frames=6600,
        expect_rows=exp,
        sram_out=sav_on,
        capture=(6300, cap_ppm) if save_captures else None,
    )
    assert toks_on == exp, f"Comet Dispatch intermission mismatch: {toks_on} vs {exp}"
    assert nmi_on <= NTSC_VBLANK_BUDGET, f"Comet Dispatch NMI overrun: {nmi_on}"
    sram_on = sav_on.read_bytes()[0x0F80:0x0F86]
    assert sram_on[:4] == b"CD01" and sram_on[4] == 30, f"Expected 30/30 score in SRAM, got {sram_on!r}"
    print(f"  [PASS] MODEL ON: 60 Hz shift scored {sram_on[4]}/30 + 4/4 intermission radio exact (worst_nmi={nmi_on} cyc)")

    # MODEL OFF: toggle SELECT before Wave 0 gate, replay EXACT SAME wave inputs -> IDENTICAL 30/30 score!
    sav_off = BUILD / "comet_off.sav"
    toks_off, fr_off, nmi_off, _ = run_rom(
        harness,
        rom,
        pads=[(195, 0x20), (197, 0x00)] + wave_pads,
        max_frames=400,
        sram_out=sav_off,
    )
    assert len(toks_off) == 0, f"Expected 0 live tokens with MODEL OFF, got {toks_off}"
    sram_off = sav_off.read_bytes()[0x0F80:0x0F86]
    assert sram_off == sram_on, f"Score differed between MODEL ON/OFF: {sram_off!r} vs {sram_on!r}"
    assert nmi_off <= NTSC_VBLANK_BUDGET, f"Comet OFF NMI overrun: {nmi_off}"
    print(f"  [PASS] MODEL OFF: identical {sram_off[4]}/30 real-time score in {fr_off} frames (0 live tokens, worst_nmi={nmi_off} cyc)")

    if save_captures:
        ppm_to_png(cap_ppm, CAP_DIR / "comet_dispatch_sxrom.png")
        print(f"  [CAPTURED] {CAP_DIR / 'comet_dispatch_sxrom.png'}")


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--save-captures", action="store_true")
    args = ap.parse_args()
    harness = compile_harness()
    test_museum(harness, args.save_captures)
    test_comet_dispatch(harness, args.save_captures)
    print("ALL WAVE 11 REFERENCE GAMES PASSED.")


if __name__ == "__main__":
    main()
