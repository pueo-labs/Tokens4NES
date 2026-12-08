#!/usr/bin/env python3
"""T0 Kernel Parity & Cycle Benchmark Suite under sim65.

Tests every 6502 assembly kernel in src/kernels/ bit-for-bit against
tools/reference/int_ref.py on edge-case and randomized vectors, and measures
exact CPU cycles per MAC with `sim65 -c`.
"""

from __future__ import annotations

import re
import struct
import subprocess
import sys
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[2]
BUILD = ROOT / "build" / "t0"
TABLES = ROOT / "tables"
sys.path.insert(0, str(ROOT / "tools" / "reference"))
sys.path.insert(0, str(ROOT / "tools" / "convert"))

from convert import crc16_ccitt  # noqa: E402
from int_ref import IntTransformer, crc16_update_token, lfsr16_next  # noqa: E402


SIM65_PV_PREAMBLE = """
.setcpu "6502"
PV_OPEN  = $FFF4
PV_CLOSE = $FFF5
PV_READ  = $FFF6
PV_WRITE = $FFF7
PV_EXIT  = $FFF9
PV_SP    = $FE

.include "src/zp_defs.inc"
.include "src/nes_hw.inc"
.include "tables/table_defs.inc"

QSQ_B_LO = LUT_QSQ_BIASED_LO
QSQ_B_HI = LUT_QSQ_BIASED_HI
QSQ_P_LO = LUT_QSQ_PLAIN_LO
QSQ_P_HI = LUT_QSQ_PLAIN_HI

.segment "SIMHDR"
    .byte $73, $69, $6D, $36, $35
    .byte $02
    .byte $00
    .byte PV_SP
    .word $6000
    .word test_start

.segment "BANK19"
    .incbin "tables/bank_19.bin"
"""

SIM65_PV_IO = """
pv_push_ax:
    pha
    sec
    lda PV_SP
    sbc #2
    sta PV_SP
    bcs :+
    dec PV_SP+1
:
    pla
    ldy #0
    sta (PV_SP),y
    txa
    iny
    sta (PV_SP),y
    rts

; Write `count` bytes from `buf` to file `out_path` and exit(0)
; Inputs: ZP_A0:A1 = buf, ZP_B0:B1 = count
write_out_and_exit:
    lda #<out_path
    ldx #>out_path
    jsr pv_push_ax
    lda #$32                        ; O_WRONLY | O_CREAT | O_TRUNC
    ldx #$00
    jsr pv_push_ax
    ldy #4
    jsr PV_OPEN
    sta ZP_T2
    stx ZP_T3

    lda ZP_T2
    ldx ZP_T3
    jsr pv_push_ax
    lda ZP_A0
    ldx ZP_A1
    jsr pv_push_ax
    lda ZP_B0
    ldx ZP_B1
    jsr PV_WRITE

    lda ZP_T2
    ldx ZP_T3
    jsr PV_CLOSE
    lda #0
    jsr PV_EXIT
"""


def assemble_and_run(name: str, asm_src: str, testdata: bytes) -> tuple[bytes, int]:
    BUILD.mkdir(parents=True, exist_ok=True)
    data_bin = BUILD / f"{name}_in.bin"
    out_bin = BUILD / f"{name}_out.bin"
    s_file = BUILD / f"{name}.s"
    o_file = BUILD / f"{name}.o"
    sim_file = BUILD / f"{name}.sim"

    if out_bin.exists():
        out_bin.unlink()
    data_bin.write_bytes(testdata)
    s_file.write_text(asm_src, encoding="utf-8", newline="\n")

    subprocess.run(
        ["ca65", "-t", "none", "-I", str(ROOT), str(s_file), "-o", str(o_file)],
        check=True,
        cwd=ROOT,
    )
    subprocess.run(
        ["ld65", "-C", str(ROOT / "cfg" / "sim65_test.cfg"), str(o_file), "-o", str(sim_file)],
        check=True,
        cwd=ROOT,
    )
    res = subprocess.run(
        ["sim65", "-c", str(sim_file)],
        capture_output=True,
        text=True,
        check=True,
        cwd=ROOT,
    )
    m = re.search(r"(\d+)\s+cycles", res.stdout)
    cycles = int(m.group(1)) if m else 0
    return out_bin.read_bytes(), cycles


def test_matvec_qsq(ref: IntTransformer) -> float:
    print("[T0] Testing matvec_qsq + matvec_rescale_rows...")
    rng = np.random.default_rng(42)

    # Edge cases + randomized test matrix: n_in=16, n_out=172
    n_in, n_out = 16, 172
    cases = [
        ("all_127", np.full((n_in, n_out), 127 + 128, dtype=np.uint8), [127] * n_in),
        ("all_m127", np.full((n_in, n_out), -127 + 128, dtype=np.uint8), [-127] * n_in),
        ("zeros", rng.integers(1, 256, size=(n_in, n_out), dtype=np.uint8), [0] * n_in),
        (
            "single_nz",
            rng.integers(1, 256, size=(n_in, n_out), dtype=np.uint8),
            [0, 0, 0, -93] + [0] * (n_in - 4),
        ),
        (
            "random_sparse",
            rng.integers(1, 256, size=(n_in, n_out), dtype=np.uint8),
            [int(v) if i % 3 != 0 else 0 for i, v in enumerate(rng.integers(-127, 128, size=n_in))],
        ),
    ]

    for cname, w_col, x_q in cases:
        # Layout at $6000: x_q (16 B), w_col (16 * 172 = 2752 B), scales_m (172 B), scales_e (172 B)
        scales_m = rng.integers(128, 256, size=n_out, dtype=np.uint8)
        scales_e = rng.integers(14, 21, size=n_out, dtype=np.uint8)
        row_sums = np.zeros(n_out, dtype="<u2")
        m_x, e_x, out_q = 197, 15, 11

        blob = (
            bytes([v & 0xFF for v in x_q])
            + w_col.tobytes()
            + scales_m.tobytes()
            + scales_e.tobytes()
        )
        # Expected raw 24-bit accumulators + rescaled Q4.11 int16 outputs
        exp_acc = ref.matvec_qsq_kernel(w_col, x_q)
        sat = [0]
        exp_out = ref.matvec_rescale(
            w_col, (scales_m, scales_e, row_sums), x_q, m_x, e_x, out_q, sat
        )

        off_w = 0x6000 + n_in
        off_sm = off_w + n_in * n_out
        off_se = off_sm + n_out
        off_res = 0x7400  # 172*2 = 344 B for int16 rescaled, + 172*3 = 516 B for raw acc24

        asm = f"""{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
    .incbin "build/t0/qsq_{cname}_in.bin"
.segment "CODE"
.include "src/kernels/math_util.inc"
.include "src/kernels/matvec_qsq.inc"
.include "src/kernels/rescale.inc"
{SIM65_PV_IO}
test_start:
    ldx #$FF
    txs
    lda #$00
    sta PV_SP
    lda #$EE
    sta PV_SP+1

    jsr matvec_qsq_init_stub
    lda #{n_out}
    sta ZP_NOUT
    jsr matvec_zero_acc

    lda #<{off_w}
    sta ZP_WPTR
    lda #>{off_w}
    sta ZP_WPTR+1
    lda #$00
    sta ZP_XPTR
    lda #$60
    sta ZP_XPTR+1
    lda #{n_in}
    sta ZP_NIN
    jsr matvec_qsq_accum_pass
    jsr matvec_qsq_finish_bias

    ; Copy raw 24-bit accumulators to $7600 (172*3 bytes) before rescale
    ldx #0
    ldy #0
@cp_acc:
    lda RAM_ACC0,x
    sta $7600,x
    lda RAM_ACC1,x
    sta $7700,x
    lda RAM_ACC2,x
    sta $7800,x
    inx
    cpx #{n_out}
    bne @cp_acc

    ; Rescale to $7400
    lda #{m_x}
    sta ZP_MX
    lda #{e_x}
    sta ZP_EX
    lda #{out_q}
    sta ZP_OUTQ
    lda #<{off_sm}
    sta ZP_MPTR
    lda #>{off_sm}
    sta ZP_MPTR+1
    lda #<{off_se}
    sta ZP_PLO
    lda #>{off_se}
    sta ZP_PLO+1
    lda #<{off_res}
    sta ZP_YPTR
    lda #>{off_res}
    sta ZP_YPTR+1
    jsr matvec_rescale_rows

    ; Dump $7400..$78FF (1280 bytes)
    lda #$00
    sta ZP_A0
    lda #$74
    sta ZP_A1
    lda #<1280
    sta ZP_B0
    lda #>1280
    sta ZP_B1
    jmp write_out_and_exit

.segment "RODATA"
out_path: .asciiz "build/t0/qsq_{cname}_out.bin"
"""
        raw, _ = assemble_and_run(f"qsq_{cname}", asm, blob)
        got_out = list(struct.unpack_from(f"<{n_out}h", raw, 0))
        a0 = raw[0x200 : 0x200 + n_out]
        a1 = raw[0x300 : 0x300 + n_out]
        a2 = raw[0x400 : 0x400 + n_out]
        got_acc = []
        for i in range(n_out):
            v = a0[i] | (a1[i] << 8) | (a2[i] << 16)
            if v >= 0x800000:
                v -= 0x1000000
            got_acc.append(v)

        assert got_acc == exp_acc, f"matvec_qsq acc mismatch on {cname}: {got_acc[:5]} != {exp_acc[:5]}"
        assert got_out == exp_out, f"matvec_rescale mismatch on {cname}: {got_out[:5]} != {exp_out[:5]}"
        print(f"  [PASS] matvec_qsq + rescale ({cname}): 172/172 exact")

    # Cycle benchmark: 1 column vs 17 non-zero columns of 172 MACs (steady-state cycles/MAC)
    def run_bench(cols: int) -> int:
        w = rng.integers(1, 256, size=(cols, 172), dtype=np.uint8)
        xv = [((i * 17) % 120) + 1 for i in range(cols)]  # all non-zero!
        blob = bytes(xv) + w.tobytes()
        off_w = 0x6000 + cols
        asm = f"""{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
    .incbin "build/t0/qsq_bench_{cols}_in.bin"
.segment "CODE"
.include "src/kernels/math_util.inc"
.include "src/kernels/matvec_qsq.inc"
{SIM65_PV_IO}
test_start:
    ldx #$FF
    txs
    lda #$00
    sta PV_SP
    lda #$EE
    sta PV_SP+1
    jsr matvec_qsq_init_stub
    lda #172
    sta ZP_NOUT
    jsr matvec_zero_acc
    lda #<{off_w}
    sta ZP_WPTR
    lda #>{off_w}
    sta ZP_WPTR+1
    lda #$00
    sta ZP_XPTR
    lda #$60
    sta ZP_XPTR+1
    lda #{cols}
    sta ZP_NIN
    jsr matvec_qsq_accum_pass
    jsr matvec_qsq_finish_bias
    lda #0
    jsr PV_EXIT
.segment "RODATA"
out_path: .asciiz "build/t0/qsq_bench_{cols}_out.bin"
"""
        # Override assemble_and_run since we exit without writing out_bin
        BUILD.mkdir(parents=True, exist_ok=True)
        (BUILD / f"qsq_bench_{cols}_in.bin").write_bytes(blob)
        s_file = BUILD / f"qsq_bench_{cols}.s"
        o_file = BUILD / f"qsq_bench_{cols}.o"
        sim_file = BUILD / f"qsq_bench_{cols}.sim"
        s_file.write_text(asm, encoding="utf-8", newline="\n")
        subprocess.run(["ca65", "-t", "none", "-I", str(ROOT), str(s_file), "-o", str(o_file)], check=True, cwd=ROOT)
        subprocess.run(["ld65", "-C", str(ROOT / "cfg" / "sim65_test.cfg"), str(o_file), "-o", str(sim_file)], check=True, cwd=ROOT)
        res = subprocess.run(["sim65", "-c", str(sim_file)], capture_output=True, text=True, check=True, cwd=ROOT)
        return int(re.search(r"(\d+)\s+cycles", res.stdout).group(1))

    c1 = run_bench(1)
    c17 = run_bench(17)
    cyc_per_mac = (c17 - c1) / (16 * 172)
    print(f"  [MEASURED] matvec_qsq steady-state: {cyc_per_mac:.2f} cycles/MAC (baseline spike was 103.8)")
    return cyc_per_mac


def test_rmsnorm(ref: IntTransformer) -> None:
    print("[T0] Testing rmsnorm_quant + quantize_vec_i16...")
    rng = np.random.default_rng(101)
    gain = ref.layers[0]["rms_att"]
    cases = [
        ("random", rng.integers(-12000, 12000, size=64, dtype=np.int16).tolist()),
        ("small", rng.integers(-40, 40, size=64, dtype=np.int16).tolist()),
        ("all_zero", [0] * 64),
        ("single_nz", [0] * 17 + [5120] + [0] * 46),
        ("max_edge", [16384 if i % 2 == 0 else -16384 for i in range(64)]),
    ]
    for cname, x_q11 in cases:
        exp_q, exp_m, exp_e = ref.rmsnorm_quant(x_q11, gain)
        blob = struct.pack("<64h", *x_q11) + gain.tobytes()
        asm = f"""{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
    .incbin "build/t0/rms_{cname}_in.bin"
.segment "CODE"
.include "src/kernels/math_util.inc"
.include "src/kernels/rmsnorm.inc"
{SIM65_PV_IO}
test_start:
    ldx #$FF
    txs
    lda #$00
    sta PV_SP
    lda #$EE
    sta PV_SP+1

    lda #$00
    sta ZP_XPTR
    lda #$60
    sta ZP_XPTR+1
    lda #$80
    sta ZP_MPTR
    lda #$60
    sta ZP_MPTR+1
    lda #$00
    sta ZP_YPTR
    lda #$62
    sta ZP_YPTR+1
    jsr rmsnorm_quant

    ; Pack RAM_XQ[0..63] + ZP_MX + ZP_EX at $6400 (66 bytes)
    ldx #0
@cp:
    lda RAM_XQ,x
    sta $6400,x
    inx
    cpx #64
    bne @cp
    lda ZP_MX
    sta $6440
    lda ZP_EX
    sta $6441

    lda #$00
    sta ZP_A0
    lda #$64
    sta ZP_A1
    lda #66
    sta ZP_B0
    lda #0
    sta ZP_B1
    jmp write_out_and_exit
.segment "RODATA"
out_path: .asciiz "build/t0/rms_{cname}_out.bin"
"""
        raw, _ = assemble_and_run(f"rms_{cname}", asm, blob)
        got_q = list(struct.unpack_from("<64b", raw, 0))
        got_m, got_e = raw[64], raw[65]
        assert (got_q, got_m, got_e) == (exp_q, exp_m, exp_e), (
            f"rmsnorm mismatch on {cname}: got (m={got_m},e={got_e},q[:6]={got_q[:6]}) "
            f"!= exp (m={exp_m},e={exp_e},q[:6]={exp_q[:6]})"
        )
        print(f"  [PASS] rmsnorm_quant ({cname}): 64/64 + scale exact")


def test_rope(ref: IntTransformer) -> None:
    print("[T0] Testing rope_inplace...")
    rng = np.random.default_rng(202)
    for pos in (0, 1, 17, 83):
        vec = rng.integers(-16000, 16000, size=64, dtype=np.int16).tolist()
        exp = list(vec)
        ref.rope_inplace(exp, 8, pos)
        blob = struct.pack("<64h", *vec)
        asm = f"""{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
    .incbin "build/t0/rope_{pos}_in.bin"
.segment "CODE"
.include "src/kernels/math_util.inc"
.include "src/kernels/rope.inc"
{SIM65_PV_IO}
test_start:
    ldx #$FF
    txs
    lda #$00
    sta PV_SP
    lda #$EE
    sta PV_SP+1

    lda #$00
    sta ZP_XPTR
    lda #$60
    sta ZP_XPTR+1
    lda #8
    sta ZP_LEN
    lda #{pos}
    sta ZP_POS
    jsr rope_inplace

    lda #$00
    sta ZP_A0
    lda #$60
    sta ZP_A1
    lda #128
    sta ZP_B0
    lda #0
    sta ZP_B1
    jmp write_out_and_exit
.segment "RODATA"
out_path: .asciiz "build/t0/rope_{pos}_out.bin"
"""
        raw, _ = assemble_and_run(f"rope_{pos}", asm, blob)
        got = list(struct.unpack_from("<64h", raw, 0))
        assert got == exp, f"rope mismatch at pos={pos}: {got[:6]} != {exp[:6]}"
        print(f"  [PASS] rope_inplace (pos={pos}): 64/64 exact")


def test_softmax(ref: IntTransformer) -> None:
    print("[T0] Testing softmax_u8...")
    rng = np.random.default_rng(303)
    cases = [
        ("len1", [123]),
        ("uniform", [-50] * 16),
        ("extreme_spread", [1000, -2000, 990, 500, 0, -500, 1000, 950]),
        ("len84_random", rng.integers(-400, 400, size=84, dtype=np.int16).tolist()),
    ]
    for cname, scores in cases:
        exp = ref.softmax_u8(scores)
        n = len(scores)
        blob = struct.pack(f"<{n}h", *scores)
        asm = f"""{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
    .incbin "build/t0/sm_{cname}_in.bin"
.segment "CODE"
.include "src/kernels/math_util.inc"
.include "src/kernels/softmax.inc"
{SIM65_PV_IO}
test_start:
    ldx #$FF
    txs
    lda #$00
    sta PV_SP
    lda #$EE
    sta PV_SP+1

    lda #$00
    sta ZP_XPTR
    lda #$60
    sta ZP_XPTR+1
    lda #$00
    sta ZP_YPTR
    lda #$62
    sta ZP_YPTR+1
    lda #{n}
    sta ZP_LEN
    jsr softmax_u8

    lda #$00
    sta ZP_A0
    lda #$62
    sta ZP_A1
    lda #{n}
    sta ZP_B0
    lda #0
    sta ZP_B1
    jmp write_out_and_exit
.segment "RODATA"
out_path: .asciiz "build/t0/sm_{cname}_out.bin"
"""
        raw, _ = assemble_and_run(f"sm_{cname}", asm, blob)
        got = list(raw)
        assert got == exp, f"softmax mismatch on {cname}: {got[:10]} != {exp[:10]}"
        print(f"  [PASS] softmax_u8 ({cname}, n={n}): {n}/{n} exact")


def test_swiglu(ref: IntTransformer) -> None:
    print("[T0] Testing swiglu_q11...")
    rng = np.random.default_rng(404)
    cases = [
        ("typical", rng.integers(-6000, 6000, size=172, dtype=np.int16).tolist(), rng.integers(-6000, 6000, size=172, dtype=np.int16).tolist()),
        ("large", rng.integers(-28000, 28000, size=172, dtype=np.int16).tolist(), rng.integers(-4000, 4000, size=172, dtype=np.int16).tolist()),
        ("zeros", [0] * 172, rng.integers(-5000, 5000, size=172, dtype=np.int16).tolist()),
    ]
    for cname, hb, hb2 in cases:
        exp = ref.swiglu_q11(hb, hb2)
        blob = struct.pack("<172h", *hb) + struct.pack("<172h", *hb2)
        off_hb2 = 0x6000 + 344
        asm = f"""{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
    .incbin "build/t0/sw_{cname}_in.bin"
.segment "CODE"
.include "src/kernels/math_util.inc"
.include "src/kernels/rmsnorm.inc"
.include "src/kernels/silu.inc"
{SIM65_PV_IO}
test_start:
    ldx #$FF
    txs
    lda #$00
    sta PV_SP
    lda #$EE
    sta PV_SP+1

    lda #$00
    sta ZP_XPTR
    lda #$60
    sta ZP_XPTR+1
    lda #<{off_hb2}
    sta ZP_YPTR
    lda #>{off_hb2}
    sta ZP_YPTR+1
    lda #172
    sta ZP_LEN
    jsr swiglu_q11

    lda #$00
    sta ZP_A0
    lda #$60
    sta ZP_A1
    lda #<344
    sta ZP_B0
    lda #>344
    sta ZP_B1
    jmp write_out_and_exit
.segment "RODATA"
out_path: .asciiz "build/t0/sw_{cname}_out.bin"
"""
        raw, _ = assemble_and_run(f"sw_{cname}", asm, blob)
        got = list(struct.unpack_from("<172h", raw, 0))
        assert got == exp, f"swiglu mismatch on {cname}: {got[:8]} != {exp[:8]}"
        print(f"  [PASS] swiglu_q11 ({cname}): 172/172 exact")


def test_sampler_and_crc(ref: IntTransformer) -> None:
    print("[T0] Testing argmax_512, sample_top4_temp, and crc16...")
    rng = np.random.default_rng(505)
    logits = rng.integers(-12000, 12000, size=512, dtype=np.int16).tolist()
    # Plant a tie above the random range to test lowest-ID tie-breaking!
    logits[42] = 12500
    logits[300] = 12500
    exp_greedy, _ = ref.sample_next(logits, top_k=1)
    exp_sampled, exp_lfsr = ref.sample_next(logits, top_k=4, inv_temp_q4=16, lfsr_state=0x1337)
    exp_crc = 0xFFFF
    for tid in (1, 278, 511, 0, exp_greedy, exp_sampled):
        exp_crc = crc16_update_token(exp_crc, tid)

    blob = struct.pack("<512h", *logits)
    asm = f"""{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
    .incbin "build/t0/samp_in.bin"
.segment "CODE"
.include "src/kernels/math_util.inc"
.include "src/kernels/sampler.inc"
.include "src/kernels/crc16.inc"
{SIM65_PV_IO}
test_start:
    ldx #$FF
    txs
    lda #$00
    sta PV_SP
    lda #$EE
    sta PV_SP+1

    lda #$00
    sta ZP_XPTR
    lda #$60
    sta ZP_XPTR+1
    jsr argmax_512
    lda ZP_BEST_ID_L
    sta $6500
    lda ZP_BEST_ID_H
    sta $6501

    lda #$37
    sta ZP_LFSR_LO
    lda #$13
    sta ZP_LFSR_HI
    lda #16
    sta ZP_INV_TEMP
    jsr sample_top4_temp
    lda ZP_BEST_ID_L
    sta $6502
    lda ZP_BEST_ID_H
    sta $6503
    lda ZP_LFSR_LO
    sta $6504
    lda ZP_LFSR_HI
    sta $6505

    jsr crc16_init
    lda #<1
    ldy #>1
    jsr crc16_update_token
    lda #<278
    ldy #>278
    jsr crc16_update_token
    lda #<511
    ldy #>511
    jsr crc16_update_token
    lda #<0
    ldy #>0
    jsr crc16_update_token
    lda $6500
    ldy $6501
    jsr crc16_update_token
    lda $6502
    ldy $6503
    jsr crc16_update_token
    lda ZP_CRC_LO
    sta $6506
    lda ZP_CRC_HI
    sta $6507

    lda #$00
    sta ZP_A0
    lda #$65
    sta ZP_A1
    lda #8
    sta ZP_B0
    lda #0
    sta ZP_B1
    jmp write_out_and_exit
.segment "RODATA"
out_path: .asciiz "build/t0/samp_out.bin"
"""
    raw, _ = assemble_and_run("samp", asm, blob)
    got_greedy, got_sampled, got_lfsr, got_crc = struct.unpack("<4H", raw)
    assert got_greedy == exp_greedy == 42, f"argmax mismatch: {got_greedy} != {exp_greedy}"
    assert got_sampled == exp_sampled, f"sample_top4 mismatch: {got_sampled} != {exp_sampled}"
    assert got_lfsr == exp_lfsr, f"lfsr mismatch: 0x{got_lfsr:04X} != 0x{exp_lfsr:04X}"
    assert got_crc == exp_crc, f"crc16 mismatch: 0x{got_crc:04X} != 0x{exp_crc:04X}"
    print(
        f"  [PASS] argmax_512 (tie->42), sample_top4_temp ({got_sampled}, LFSR=0x{got_lfsr:04X}), "
        f"crc16 (0x{got_crc:04X}): exact"
    )


def test_rep_penalty(ref: IntTransformer) -> None:
    print("[T0] Testing apply_rep_penalty (positive, negative, duplicate history)...")
    rng = np.random.default_rng(606)
    logits = rng.integers(-10000, 10000, size=512, dtype=np.int16).tolist()
    # Include both positive and negative logits, duplicates, and IDs > 255
    logits[10] = 4096
    logits[300] = -4096
    logits[511] = 2000
    history = [10, 300, 10, 511, 300, 1, 261]

    # Reference behavior matching int_ref.py
    exp = list(logits)
    for tid in set(history):
        v = exp[tid]
        if v > 0:
            exp[tid] = (v * 213) >> 8
        elif v < 0:
            exp[tid] = -(((-v) * 307) >> 8)

    # Put logits directly at PRG_LOGITS ($6800) and history at PRG_HIST_L/H ($6700/$6760)
    pad = bytearray(0x0C00)
    for idx, tid in enumerate(history):
        pad[0x0700 + idx] = tid & 0xFF
        pad[0x0760 + idx] = (tid >> 8) & 0xFF
    struct.pack_into("<512h", pad, 0x0800, *logits)

    asm = f"""{SIM65_PV_PREAMBLE}
.segment "TESTDATA"
    .incbin "build/t0/reppen_in.bin"
.segment "CODE"
.include "src/kernels/math_util.inc"
.include "src/kernels/sampler.inc"
{SIM65_PV_IO}
test_start:
    ldx #$FF
    txs
    lda #$00
    sta PV_SP
    lda #$EE
    sta PV_SP+1

    lda #1
    sta ZP_REP_PEN
    lda #{len(history)}
    sta ZP_GEN_CNT
    jsr apply_rep_penalty

    lda #<PRG_LOGITS
    sta ZP_A0
    lda #>PRG_LOGITS
    sta ZP_A1
    lda #<1024
    sta ZP_B0
    lda #>1024
    sta ZP_B1
    jmp write_out_and_exit
.segment "RODATA"
out_path: .asciiz "build/t0/reppen_out.bin"
"""
    raw, _ = assemble_and_run("reppen", asm, bytes(pad))
    got = list(struct.unpack_from("<512h", raw, 0))
    assert got == exp, f"rep_penalty mismatch: got[10]={got[10]}, got[300]={got[300]} != exp {exp[10]}, {exp[300]}"
    print("  [PASS] apply_rep_penalty (512 logits, pos/neg/dups/ID>255): 512/512 exact")


def main() -> int:
    ref = IntTransformer()
    cyc = test_matvec_qsq(ref)
    test_rmsnorm(ref)
    test_rope(ref)
    test_softmax(ref)
    test_swiglu(ref)
    test_sampler_and_crc(ref)
    test_rep_penalty(ref)
    print(f"\nALL T0 6502 KERNEL PARITY TESTS PASSED! (matvec_qsq = {cyc:.2f} cycles/MAC)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
