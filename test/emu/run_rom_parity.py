#!/usr/bin/env python3
"""Compile and run the headless cycle-accurate NES 2.0 verification harness
against both ricohlm_sxrom.nes (Mapper 1) and ricohlm_mmc5.nes (Mapper 5).

Verifies:
  - Cold-boot ROM CRC-16 self-test (selftest == 1)
  - Zero residual saturation (sat == 0)
  - T1 per-layer activation parity (128 B/layer x 5 layers x every step) BIT FOR BIT
    against tools/reference/int_ref.py
  - T2 emitted token IDs & running CRC-16/CCITT BIT FOR BIT against int_ref.py
  - Exact CPU cycles/token, seconds/token (NTSC 1.789773 MHz), and measured
    MMC5-vs-SXROM speedup!
"""

from __future__ import annotations

import argparse
import os
import re
import shutil
import struct
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BUILD = ROOT / "build"
HARNESS_C = ROOT / "test" / "emu" / "nes_harness.c"

sys.path.insert(0, str(ROOT / "tools" / "reference"))
sys.path.insert(0, str(ROOT / "tools" / "convert"))
from convert import TOKENIZER_FILENAME, download_and_verify  # noqa: E402
from float_ref import Tokenizer  # noqa: E402
from int_ref import (  # noqa: E402
    IntTransformer,
    RECEIPT_PROMPTS,
    crc16_update_token,
)


def compile_harness() -> Path:
    BUILD.mkdir(parents=True, exist_ok=True)
    if os.name == "nt":
        exe = BUILD / "nes_harness.exe"
        # Prefer gcc/clang if present, otherwise MSVC cl.exe via vcvarsall/direct
        if shutil.which("gcc"):
            subprocess.run(["gcc", "-O3", "-std=c99", str(HARNESS_C), "-o", str(exe)], check=True, cwd=ROOT)
            return exe
        # Locate vcvars64.bat if cl needs environment
        cl_path = shutil.which("cl")
        if cl_path:
            if os.environ.get("INCLUDE") and os.environ.get("LIB"):
                subprocess.run(
                    ["cl", "/nologo", "/O2", f"/Fe:{exe}", f"/Fo:{BUILD / 'nes_harness.obj'}", str(HARNESS_C)],
                    check=True,
                    cwd=ROOT,
                )
                return exe
            for parent in Path(cl_path).parents:
                vcvars = parent / "VC" / "Auxiliary" / "Build" / "vcvars64.bat"
                if vcvars.exists():
                    cmd = f'call "{vcvars}" >nul && cl /nologo /O2 /Fe:"{exe}" /Fo:"{BUILD / "nes_harness.obj"}" "{HARNESS_C}"'
                    subprocess.run(cmd, shell=True, check=True, cwd=ROOT)
                    return exe
        raise RuntimeError("No C compiler (gcc or cl) found to build test/emu/nes_harness.c")
    else:
        exe = BUILD / "nes_harness"
        cc = shutil.which("gcc") or shutil.which("clang") or shutil.which("cc")
        if not cc:
            raise RuntimeError("No C compiler found to build test/emu/nes_harness.c")
        subprocess.run([cc, "-O3", "-std=c99", str(HARNESS_C), "-o", str(exe)], check=True, cwd=ROOT)
        return exe


def verify_rom_on_preset(
    harness: Path,
    rom_path: Path,
    ref: IntTransformer,
    tok: Tokenizer,
    preset_idx: int,
    max_tokens: int,
    label: str,
) -> dict[str, float]:
    name, prompt_text = RECEIPT_PROMPTS[preset_idx]
    prompt_ids = tok.encode(prompt_text, bos=True, eos=False)

    # 1. Compute reference T1 layer dumps + T2 token stream + CRC-16 in int_ref.py
    ref.reset_cache()
    ids = list(prompt_ids)
    expected_layers: list[tuple[int, int, bytes]] = []
    expected_tokens: list[tuple[int, int, int]] = []  # (pos, tok_id, crc16)
    crc = 0xFFFF
    pos = 0
    while len(expected_tokens) < max_tokens:
        tid = ids[pos]
        layer_dumps: list[list[int]] = []
        logits = ref.forward(tid, pos, dump_layers=layer_dumps)
        for l_idx, res_vec in enumerate(layer_dumps):
            expected_layers.append((pos, l_idx + 1, struct.pack("<64h", *res_vec)))
        if pos + 1 >= len(ids):
            nxt, _ = ref.sample_next(logits, top_k=1)
            ids.append(nxt)
            crc = crc16_update_token(crc, nxt)
            expected_tokens.append((pos, nxt, crc))
        pos += 1

    # 2. Run ACTUAL compiled .nes ROM on headless cycle-accurate NES harness!
    t1_file = BUILD / f"t1_{label}_p{preset_idx}.bin"
    if t1_file.exists():
        t1_file.unlink()
    res = subprocess.run(
        [
            str(harness),
            str(rom_path),
            "--preset",
            str(preset_idx),
            "--max-tokens",
            str(max_tokens),
            "--dump-t1",
            str(t1_file),
        ],
        capture_output=True,
        text=True,
        check=True,
        cwd=ROOT,
    )

    # 3. Parse T2 lines and check bit-for-bit parity!
    got_tokens: list[tuple[int, int, int]] = []
    cycles_list: list[int] = []
    secs_list: list[float] = []
    for line in res.stdout.splitlines():
        m = re.match(
            r"TOK pos=(\d+) id=(\d+) crc=0x([0-9A-F]+) sat=(\d+) osat=(\d+) cycles=(\d+) sec=([\d.]+) (?:frame=\d+ )?selftest=(\d+)",
            line.strip(),
        )
        if m:
            p, tid, crc_hex, sat, osat, cyc, sec, st = (
                int(m.group(1)),
                int(m.group(2)),
                int(m.group(3), 16),
                int(m.group(4)),
                int(m.group(5)),
                int(m.group(6)),
                float(m.group(7)),
                int(m.group(8)),
            )
            assert st == 1, f"{label}: Cold-boot ROM self-test failed (selftest={st})!"
            assert sat == 0, f"{label}: Residual saturation non-zero ({sat}) at pos={p}!"
            got_tokens.append((p, tid, crc_hex))
            cycles_list.append(cyc)
            secs_list.append(sec)

    assert len(got_tokens) == len(expected_tokens), (
        f"{label} preset {name}: expected {len(expected_tokens)} tokens, got {len(got_tokens)}"
    )
    for i, (g, e) in enumerate(zip(got_tokens, expected_tokens)):
        assert g == e, (
            f"{label} T2 MISMATCH at token {i} (preset {name}):\n"
            f"  ROM got: pos={g[0]} id={g[1]} crc=0x{g[2]:04X}\n"
            f"  Ref exp: pos={e[0]} id={e[1]} crc=0x{e[2]:04X}"
        )

    # 4. Verify T1 per-layer dumps (every single byte of every single layer!)
    raw_t1 = t1_file.read_bytes()
    rec_size = 130  # 2-byte (pos, layer) + 128-byte residual
    assert len(raw_t1) == len(expected_layers) * rec_size, (
        f"{label} T1 dump size mismatch: {len(raw_t1)} != {len(expected_layers) * rec_size}"
    )
    for idx, (epos, elayer, ebytes) in enumerate(expected_layers):
        chunk = raw_t1[idx * rec_size : (idx + 1) * rec_size]
        gpos, glayer = chunk[0], chunk[1]
        gbytes = chunk[2:]
        if (gpos, glayer) != (epos, elayer) or gbytes != ebytes:
            gvec = struct.unpack("<64h", gbytes)
            evec = struct.unpack("<64h", ebytes)
            raise AssertionError(
                f"{label} T1 LAYER MISMATCH at pos={epos} layer={elayer} (got pos={gpos} layer={glayer}):\n"
                f"  ROM[:8] = {gvec[:8]}\n"
                f"  Ref[:8] = {evec[:8]}"
            )

    t1_file.unlink(missing_ok=True)

    # Exclude token 0 if prompt had multiple tokens (so per-token avg measures single forward pass!)
    single_tok_secs = secs_list[1:] if len(prompt_ids) > 1 and len(secs_list) > 1 else secs_list
    single_tok_cycs = cycles_list[1:] if len(prompt_ids) > 1 and len(cycles_list) > 1 else cycles_list
    avg_sec = sum(single_tok_secs) / len(single_tok_secs)
    avg_cyc = sum(single_tok_cycs) / len(single_tok_cycs)
    gen_text = tok.decode_ids(ids)
    print(
        f"  [PASS T1+T2] {label:<6} preset={name:<10} tokens={max_tokens:2d} "
        f"layers={len(expected_layers):3d} CRC=0x{crc:04X} "
        f"avg={avg_cyc/1e6:.2f}M cyc ({avg_sec:.2f}s/tok) | {gen_text[:55]!r}"
    )
    return {"avg_sec": avg_sec, "avg_cyc": avg_cyc, "crc": crc}


def main() -> int:
    parser = argparse.ArgumentParser(description="Verify T1 & T2 ROM parity on SXROM and MMC5")
    parser.add_argument("--tokens", type=int, default=8, help="Generated tokens per preset")
    parser.add_argument("--presets", type=int, nargs="+", default=[0, 1, 2], help="Preset indices to verify")
    args = parser.parse_args()

    harness = compile_harness()
    tok = Tokenizer(download_and_verify(TOKENIZER_FILENAME))
    ref = IntTransformer()

    sxrom = BUILD / "ricohlm_sxrom.nes"
    mmc5 = BUILD / "ricohlm_mmc5.nes"
    if not sxrom.exists() or not mmc5.exists():
        raise FileNotFoundError("ROMs missing. Run `python tools/build.py build` first.")

    print(f"Running T1 (per-layer) & T2 (per-token + CRC-16) parity on compiled NES 2.0 ROMs:")
    sx_secs: list[float] = []
    m5_secs: list[float] = []
    for p in args.presets:
        r_sx = verify_rom_on_preset(harness, sxrom, ref, tok, p, args.tokens, "SXROM")
        r_m5 = verify_rom_on_preset(harness, mmc5, ref, tok, p, args.tokens, "MMC5")
        assert r_sx["crc"] == r_m5["crc"], "SXROM and MMC5 CRCs diverged!"
        sx_secs.append(r_sx["avg_sec"])
        m5_secs.append(r_m5["avg_sec"])

    mean_sx = sum(sx_secs) / len(sx_secs)
    mean_m5 = sum(m5_secs) / len(m5_secs)
    speedup = mean_sx / mean_m5
    print(
        f"\nALL T1 + T2 ROM PARITY CHECKS PASSED! "
        f"SXROM={mean_sx:.2f}s/tok, MMC5={mean_m5:.2f}s/tok, MMC5 speedup={speedup:.2f}x "
        f"[measured, headless NES-2.0 harness]"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
