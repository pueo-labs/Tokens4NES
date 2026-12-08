#!/usr/bin/env python3
"""Bit-exact integer host reference implementing docs/math.md for ricohlm.

Every arithmetic operation mirrors the 6502 assembly kernels bit for bit:
- Per-row int8 weights + block-float scales (m_w, e_w) loaded directly from tables/
- Dynamic int8 activation quantization via 128-entry reciprocal LUT (zero division)
- Exact 24-bit dot products (verified identical across quarter-squares & MMC5)
- RMSNorm via 256-entry square table + 768-entry rsqrt LUT
- RoPE via Q1.14 cos/sin table
- Softmax via 768-entry exp(-k/64) table + uint8 normalized probabilities
- SwiGLU via 8-exponent x 256-entry sigmoid LUT
- Signed Q4.11 residual (1.0 = 2048) with mandatory saturation counter
- Q6.9 queries, keys, and logits (1.0 = 512, range [-64, +64))
- Greedy argmax + optional deterministic LFSR-16 Top-K/Temp sampler + rep penalty
- CRC-16/CCITT (poly 0x1021, init 0xFFFF) token stream receipt

Tooling only; never linked into the ROM.
"""

from __future__ import annotations

import argparse
import json
import math
import struct
import sys
from pathlib import Path
from typing import Any

import numpy as np

ROOT = Path(__file__).resolve().parents[2]
TABLES_DIR = ROOT / "tables"
sys.path.insert(0, str(ROOT / "tools" / "convert"))
sys.path.insert(0, str(ROOT / "tools" / "reference"))

from convert import (  # noqa: E402
    MODEL_FILENAME,
    TOKENIZER_FILENAME,
    crc16_ccitt,
    download_and_verify,
    load_stories260k,
)
from float_ref import FloatTransformer, Tokenizer, softmax_f32  # noqa: E402

# Fixed-point fractional bit counts
Q_RES = 11     # Residual, values, FFN activations: Q4.11 (1.0 = 2048, range [-16, +16))
Q_QK = 9       # Queries, keys, logits: Q6.9 (1.0 = 512, range [-64, +64))
Q_SCORE = 6    # Attention pre-softmax scores: Q9.6 (step 1/64 nat)
MAX_POS = 84   # Commercial 32 KiB PRG-RAM context limit (with 4 KiB work area)

# Precomputed 128-entry reciprocal & exact-scale LUT for dynamic vector quantization
# For norm_max in [128..255]:
#   recip[i] = round(127 * 256 / norm_max)  in [128..254]
#   scale_m[i] = round(128 * 256 / recip[i])  so q_val * (scale_m * 2^(-e_x)) == real_val
RECIP128 = [int(round(127 * 256 / nm)) for nm in range(128, 256)]
SCALE_M128 = [min(255, max(128, int(round(128 * 256 / r)))) for r in RECIP128]


def clamp_i16(val: int, sat_counter: list[int]) -> int:
    if val > 32767:
        sat_counter[0] += 1
        return 32767
    if val < -32768:
        sat_counter[0] += 1
        return -32768
    return val


def rshift_round_signed(val: int, shift: int) -> int:
    """Sign-magnitude round-to-nearest-half-up shift (exact match to 6502 abs+shift+neg)."""
    if shift == 0:
        return val
    if shift < 0:
        return val << (-shift)
    if val >= 0:
        return (val + (1 << (shift - 1))) >> shift
    else:
        return -(((-val) + (1 << (shift - 1))) >> shift)


def lfsr16_next(state: int) -> int:
    """16-bit Galois LFSR (polynomial 0xB400, period 65535)."""
    if state == 0:
        state = 0xACE1
    lsb = state & 1
    state >>= 1
    if lsb:
        state ^= 0xB400
    return state & 0xFFFF


def crc16_update_token(crc: int, token_id: int) -> int:
    lo = token_id & 0xFF
    hi = (token_id >> 8) & 0xFF
    return crc16_ccitt(bytes([lo, hi]), init=crc)


class IntTransformer:
    """Bit-exact integer transformer matching the 6502 ROM bank layout in tables/."""

    def __init__(self, tables_dir: Path = TABLES_DIR) -> None:
        self.tables_dir = tables_dir
        manifest_path = tables_dir / "manifest.json"
        if not manifest_path.exists():
            raise FileNotFoundError(
                f"{manifest_path} missing. Run `python tools/convert/convert.py` first."
            )
        self.manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
        self.banks: dict[int, bytes] = {}
        for fname, info in self.manifest["banks"].items():
            self.banks[int(info["bank"])] = (tables_dir / fname).read_bytes()

        # Load LUTs directly from Bank 19 (exact bytes the 6502 reads!)
        b19 = self.banks[19]
        lut_offs = {k: int(v, 16) - 0x8000 for k, v in self.manifest["lut_offsets"].items()}

        def read_u16_split(name_lo: str, name_hi: str, count: int) -> list[int]:
            lo = b19[lut_offs[name_lo] : lut_offs[name_lo] + count]
            hi = b19[lut_offs[name_hi] : lut_offs[name_hi] + count]
            return [lo[i] | (hi[i] << 8) for i in range(count)]

        self.qsq_b = read_u16_split("qsq_biased_lo", "qsq_biased_hi", 512)
        self.qsq_p = read_u16_split("qsq_plain_lo", "qsq_plain_hi", 512)
        self.sq256 = read_u16_split("sq256_lo", "sq256_hi", 256)
        self.rsqrt = read_u16_split("rsqrt_lo", "rsqrt_hi", 768)
        self.exp_lut = read_u16_split("exp_lo", "exp_hi", 768)
        self.sig_lut = list(b19[lut_offs["sig_lut"] : lut_offs["sig_lut"] + 2048])
        rc_off = lut_offs["rope_cos"]
        rs_off = lut_offs["rope_sin"]
        self.rope_cos = list(struct.unpack_from("<512h", b19, rc_off))
        self.rope_sin = list(struct.unpack_from("<512h", b19, rs_off))

        # Parse matrices straight out of the packed PRG-ROM banks
        self.layer_offs = {
            k: int(v, 16) - 0x8000 for k, v in self.manifest["layer_offsets"].items()
        }
        self._unpack_weights()
        self.reset_cache()

    def _unpack_meta(self, bank_bytes: bytes, off: int, n_out: int) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
        sm = np.frombuffer(bank_bytes, dtype=np.uint8, count=n_out, offset=off).copy()
        se = np.frombuffer(bank_bytes, dtype=np.uint8, count=n_out, offset=off + n_out).copy()
        rs = np.frombuffer(bank_bytes, dtype="<u2", count=n_out, offset=off + 2 * n_out).copy()
        return sm, se, rs

    def _unpack_weights(self) -> None:
        # Tied embedding / classifier: banks 00 & 01 (col-major [64, 512]), bank 02 meta
        emb_raw = self.banks[0] + self.banks[1]
        self.emb_w_col = np.frombuffer(emb_raw, dtype=np.uint8).reshape(64, 512).copy()
        self.emb_meta = self._unpack_meta(self.banks[2], 0, 512)

        layer_bases = [3, 6, 9, 12, 16]
        self.layers: list[dict[str, Any]] = []
        lo = self.layer_offs
        for l, base in enumerate(layer_bases):
            ba, bb, bc = self.banks[base], self.banks[base + 1], self.banks[base + 2]
            wq = np.frombuffer(ba, dtype=np.uint8, count=4096, offset=lo["wq_col"]).reshape(64, 64).copy()
            wk = np.frombuffer(ba, dtype=np.uint8, count=2048, offset=lo["wk_col"]).reshape(64, 32).copy()
            wv = np.frombuffer(ba, dtype=np.uint8, count=2048, offset=lo["wv_col"]).reshape(64, 32).copy()
            wo = np.frombuffer(ba, dtype=np.uint8, count=4096, offset=lo["wo_col"]).reshape(64, 64).copy()
            w1 = np.frombuffer(bb, dtype=np.uint8, count=11008, offset=lo["w1_col"]).reshape(64, 172).copy()
            w3 = np.frombuffer(bc, dtype=np.uint8, count=11008, offset=lo["w3_col"]).reshape(64, 172).copy()
            w2_p0 = np.frombuffer(ba, dtype=np.uint8, count=1024, offset=lo["w2_part0"]).reshape(16, 64)
            w2_p1 = np.frombuffer(bb, dtype=np.uint8, count=5376, offset=lo["w2_part1"]).reshape(84, 64)
            w2_p2 = np.frombuffer(bc, dtype=np.uint8, count=4608, offset=lo["w2_part2"]).reshape(72, 64)
            w2 = np.concatenate([w2_p0, w2_p1, w2_p2], axis=0).copy()

            rms_att = np.frombuffer(ba, dtype="<i2", count=64, offset=lo["rms_att_gain"]).copy()
            rms_ffn = np.frombuffer(ba, dtype="<i2", count=64, offset=lo["rms_ffn_gain"]).copy()
            if l == 4:
                self.rms_final = np.frombuffer(
                    ba, dtype="<i2", count=64, offset=lo["rms_final_gain"]
                ).copy()

            self.layers.append(
                {
                    "wq": (wq, self._unpack_meta(ba, lo["wq_meta"], 64)),
                    "wk": (wk, self._unpack_meta(ba, lo["wk_meta"], 32)),
                    "wv": (wv, self._unpack_meta(ba, lo["wv_meta"], 32)),
                    "wo": (wo, self._unpack_meta(ba, lo["wo_meta"], 64)),
                    "w1": (w1, self._unpack_meta(ba, lo["w1_meta"], 172)),
                    "w3": (w3, self._unpack_meta(ba, lo["w3_meta"], 172)),
                    "w2": (w2, self._unpack_meta(ba, lo["w2_meta"], 64)),
                    "rms_att": rms_att,
                    "rms_ffn": rms_ffn,
                }
            )

    def reset_cache(self) -> None:
        self.k_cache_q = np.zeros((5, MAX_POS, 32), dtype=np.int8)
        self.k_cache_m = np.zeros((5, MAX_POS), dtype=np.uint8)
        self.k_cache_e = np.zeros((5, MAX_POS), dtype=np.uint8)
        self.v_cache_q = np.zeros((5, MAX_POS, 32), dtype=np.int8)
        self.v_cache_m = np.zeros((5, MAX_POS), dtype=np.uint8)
        self.v_cache_e = np.zeros((5, MAX_POS), dtype=np.uint8)
        self.residual_sat = [0]
        self.other_sat = [0]
        self.max_abs_res_q11 = 0
        self.max_abs_qk_q9 = 0

    # -------------------------------------------------------------------------
    # Exact 6502 Kernel Equivalents (T0 reference implementations)
    # -------------------------------------------------------------------------

    def quantize_vec_i16(self, vec: list[int], q_bits: int) -> tuple[list[int], int, int]:
        """Quantize signed 16-bit Q-format vector to int8 [-127, 127] + block-float (m_x, e_x).
        Uses only shifts and the 128-entry RECIP128 / SCALE_M128 tables (zero division!).
        Real value ~= q[i] * m_x * 2^(-e_x).
        """
        max_abs = 0
        for v in vec:
            av = -v if v < 0 else v
            if av > max_abs:
                max_abs = av
        if max_abs == 0:
            return [0] * len(vec), 0, 0

        # Normalize max_abs into [128, 255] via shift sh (right if >255, left if <128)
        sh = 0
        nm = max_abs
        while nm >= 256:
            nm >>= 1
            sh += 1
        while nm < 128:
            nm <<= 1
            sh -= 1

        idx = nm - 128
        recip = RECIP128[idx]
        m_x = SCALE_M128[idx]
        # v_real = v * 2^(-q_bits)
        # v_norm = v * 2^(-sh)  (has |v_norm| <= 255)
        # q = (v_norm * recip) / 256 ~= v * 2^(-sh) * (127 / nm)
        # => v_real ~= q * (256 / recip) * 2^(sh - q_bits)
        #           = q * (scale_m / 128) * 2^(sh - q_bits)
        #           = q * scale_m * 2^(-(q_bits + 7 - sh))
        e_x = q_bits + 7 - sh

        out: list[int] = []
        for v in vec:
            vn = rshift_round_signed(v, sh)
            qv = rshift_round_signed(vn * recip, 8)
            if qv > 127:
                qv = 127
            elif qv < -127:
                qv = -127
            out.append(qv)
        return out, m_x, e_x

    def matvec_qsq_kernel(self, w_col: np.ndarray, x_q: list[int]) -> list[int]:
        """Exact even-symmetry biased quarter-squares column-major matvec (24-bit)."""
        n_in, n_out = w_col.shape
        acc = [0] * n_out
        nz = 0
        for j in range(n_in):
            xj = x_q[j]
            if xj == 0:
                continue
            nz += 1
            xp = xj + 128
            xm = 256 - xp
            col = w_col[j]
            for i in range(n_out):
                wp = int(col[i])
                diff = self.qsq_b[xp + wp] - self.qsq_p[xm + wp]
                acc[i] = (acc[i] + diff) & 0xFFFFFF
        bias = 16384 * nz
        res: list[int] = []
        for i in range(n_out):
            v = acc[i] - bias
            # Sign-extend 24-bit
            if v >= 0x800000:
                v -= 0x1000000
            res.append(v)
        return res

    def matvec_mmc5_kernel(
        self, w_col: np.ndarray, row_sums: np.ndarray, x_q: list[int]
    ) -> list[int]:
        """Exact MMC5 $5205/$5206 unsigned 8x8 offset-binary matvec (24-bit)."""
        n_in, n_out = w_col.shape
        acc = [0] * n_out
        sum_xp = 0
        for j in range(n_in):
            xp = x_q[j] + 128
            sum_xp += xp
            col = w_col[j]
            for i in range(n_out):
                acc[i] = (acc[i] + xp * int(col[i])) & 0xFFFFFF
        c_term = 16384 * n_in
        res: list[int] = []
        for i in range(n_out):
            corr = acc[i] - 128 * (sum_xp + int(row_sums[i])) + c_term
            res.append(corr)
        return res

    def matvec_rescale(
        self,
        w_col: np.ndarray,
        meta: tuple[np.ndarray, np.ndarray, np.ndarray],
        x_q: list[int],
        m_x: int,
        e_x: int,
        out_q: int,
        sat_counter: list[int],
        verify_mmc5: bool = False,
    ) -> list[int]:
        """Fast numpy-accelerated bit-exact matvec + 6502 rescale.
        Note: exact integer dot product equals both matvec_qsq_kernel and matvec_mmc5_kernel!
        """
        sm, se, rs = meta
        if m_x == 0:
            return [0] * len(sm)

        # Exact 24-bit integer dot product: sum_j x_q[j] * (w_col[j, i] - 128)
        x_arr = np.asarray(x_q, dtype=np.int32)
        w_signed = w_col.astype(np.int32) - 128
        acc = (x_arr @ w_signed).tolist()

        if verify_mmc5:
            qsq_acc = self.matvec_qsq_kernel(w_col, x_q)
            mmc5_acc = self.matvec_mmc5_kernel(w_col, rs, x_q)
            assert acc == qsq_acc == mmc5_acc

        out: list[int] = []
        for i, a in enumerate(acc):
            mw = int(sm[i])
            if mw == 0 or a == 0:
                out.append(0)
                continue
            ew = int(se[i])
            # Combined 8-bit mantissa: m_comb = (m_x * m_w + 128) >> 8
            m_comb = (m_x * mw + 128) >> 8
            # Value = a * m_comb * 2^(-(e_x + e_w - 8))
            # Desired Q-format = Value * 2^out_q = a * m_comb >> (e_x + e_w - 8 - out_q)
            shift = e_x + ew - 8 - out_q
            neg = a < 0
            mag = -a if neg else a
            prod = mag * m_comb
            if shift > 0:
                val = (prod + (1 << (shift - 1))) >> shift
            elif shift < 0:
                val = prod << (-shift)
            else:
                val = prod
            if neg:
                val = -val
            out.append(clamp_i16(val, sat_counter))
        return out

    def rmsnorm_quant(self, x_q11: list[int], gain_q11: np.ndarray) -> tuple[list[int], int, int]:
        """Exact 6502 RMSNorm returning quantized int8 activation + (m_x, e_x)."""
        n = len(x_q11)
        max_abs = 0
        for v in x_q11:
            av = -v if v < 0 else v
            if av > max_abs:
                max_abs = av
        if max_abs == 0:
            return [0] * n, 0, 0

        # Scale x into u in [-127, 127] by shift sh_u (so max |u| in [64, 127])
        sh_u = 0
        t = max_abs
        while t > 127:
            t >>= 1
            sh_u += 1
        while t < 64 and sh_u > -8:
            t <<= 1
            sh_u -= 1

        u: list[int] = []
        ss = 0
        for v in x_q11:
            uv = rshift_round_signed(v, sh_u)
            if uv > 127:
                uv = 127
            elif uv < -127:
                uv = -127
            u.append(uv)
            au = -uv if uv < 0 else uv
            ss += self.sq256[au]

        # Add scaled epsilon (1e-5 * 64 in u^2 domain, at least 1)
        if ss == 0:
            return [0] * n, 0, 0

        # Normalize ss with even shift 2*k so M in [256, 1023]
        k = 0
        m = ss
        while m >= 1024:
            m >>= 2
            k += 1
        while m < 256:
            m <<= 2
            k -= 1

        r = self.rsqrt[m - 256]  # round(32768 / sqrt(M))
        # Exact identity:
        # 1 / sqrt(mean(u^2)) = 8 / sqrt(ss) = 8 * (r / 32768) * 2^(-k) = r * 2^(-(k + 12))
        # y_q11[i] = u[i] * (r * 2^(-(k + 12))) * gain_q11[i]
        #          = ((u[i] * r) >> (k + 1)) * gain_q11[i] >> 11
        y_q11: list[int] = []
        for i in range(n):
            # normed_q11 = (u[i] * r) >> (k + 1)
            norm_q11 = rshift_round_signed(u[i] * r, k + 1)
            yv = rshift_round_signed(norm_q11 * int(gain_q11[i]), 11)
            y_q11.append(clamp_i16(yv, self.other_sat))

        return self.quantize_vec_i16(y_q11, Q_RES)

    def rope_inplace(self, vec: list[int], n_heads: int, pos: int) -> None:
        """Exact Q1.14 RoPE for n_heads x 8-dim vector at position pos."""
        base = pos * 4
        for h in range(n_heads):
            hb = h * 8
            for p in range(4):
                c = self.rope_cos[base + p]
                s = self.rope_sin[base + p]
                v0 = vec[hb + 2 * p]
                v1 = vec[hb + 2 * p + 1]
                n0 = rshift_round_signed(v0 * c - v1 * s, 14)
                n1 = rshift_round_signed(v0 * s + v1 * c, 14)
                vec[hb + 2 * p] = clamp_i16(n0, self.other_sat)
                vec[hb + 2 * p + 1] = clamp_i16(n1, self.other_sat)

    def softmax_u8(self, scores_q6: list[int]) -> list[int]:
        """Exact 6502 softmax over Q6 scores -> uint8 probabilities [0..255]."""
        max_s = max(scores_q6)
        weights: list[int] = []
        z = 0
        for s in scores_q6:
            delta = max_s - s
            if delta >= 768:
                w = 0
            else:
                w = self.exp_lut[delta]
            weights.append(w)
            z += w
        if z == 0:
            return [255 if i == 0 else 0 for i in range(len(scores_q6))]
        probs: list[int] = []
        half_z = z >> 1
        for w in weights:
            p = (w * 255 + half_z) // z
            if p > 255:
                p = 255
            probs.append(p)
        return probs

    def swiglu_q11(self, hb_q11: list[int], hb2_q11: list[int]) -> list[int]:
        """Exact 6502 SwiGLU using 8-exponent x 256-entry sig_lut."""
        max_abs = 0
        for v in hb_q11:
            av = -v if v < 0 else v
            if av > max_abs:
                max_abs = av
        # Pick exponent e in [0..7] such that max |hb_real| <= 127 * 2^(e - 7)
        # In Q4.11: hb_real = hb_q11 * 2^(-11).
        # LUT index byte b = hb_q11 >> (e + 4) represents z = sb * 2^(e - 7) = (hb_q11 >> (e+4)) * 2^(e-7)
        # Wait: (hb_q11 * 2^(-(e+4))) * 2^(e-7) = hb_q11 * 2^(-11) = hb_real EXACTLY!
        # Find smallest e in 0..7 so (max_abs >> (e + 4)) <= 127:
        e = 0
        while e < 7 and (max_abs >> (e + 4)) > 127:
            e += 1
        sh = e + 4
        lut_base = e * 256

        out: list[int] = []
        for i in range(len(hb_q11)):
            h1 = hb_q11[i]
            idx_s = rshift_round_signed(h1, sh)
            if idx_s > 127:
                idx_s = 127
            elif idx_s < -128:
                idx_s = -128
            sig = self.sig_lut[lut_base + (idx_s & 0xFF)]
            silu_q11 = rshift_round_signed(h1 * sig, 8)
            gated = rshift_round_signed(silu_q11 * hb2_q11[i], Q_RES)
            out.append(clamp_i16(gated, self.other_sat))
        return out

    def forward(
        self,
        token: int,
        pos: int,
        dump_layers: list[list[int]] | None = None,
    ) -> list[int]:
        """Run one complete bit-exact 5-layer integer forward pass.
        Returns 512 logits in signed Q6.9 (1.0 = 512).
        """
        assert 0 <= pos < MAX_POS, f"Position {pos} exceeds 32 KiB PRG-RAM limit {MAX_POS}"

        # 1. Token embedding lookup -> signed Q4.11 residual x[0..63]
        sm_e, se_e, _ = self.emb_meta
        mw = int(sm_e[token])
        ew = int(se_e[token])
        shift = ew - Q_RES
        x: list[int] = []
        for j in range(64):
            qij = int(self.emb_w_col[j, token]) - 128
            val = rshift_round_signed(qij * mw, shift)
            x.append(clamp_i16(val, self.residual_sat))
        self.max_abs_res_q11 = max(self.max_abs_res_q11, max(abs(v) for v in x))

        # 2. Five transformer layers
        for l in range(5):
            ly = self.layers[l]

            # Attention RMSNorm -> int8 xb_q
            xb_q, mx, ex = self.rmsnorm_quant(x, ly["rms_att"])

            # Q, K, V projections
            q = self.matvec_rescale(ly["wq"][0], ly["wq"][1], xb_q, mx, ex, Q_QK, self.other_sat)
            k = self.matvec_rescale(ly["wk"][0], ly["wk"][1], xb_q, mx, ex, Q_QK, self.other_sat)
            v = self.matvec_rescale(ly["wv"][0], ly["wv"][1], xb_q, mx, ex, Q_RES, self.other_sat)

            # RoPE on Q (8 heads) and K (4 KV heads)
            self.rope_inplace(q, 8, pos)
            self.rope_inplace(k, 4, pos)
            self.max_abs_qk_q9 = max(
                self.max_abs_qk_q9, max(abs(z) for z in q), max(abs(z) for z in k)
            )

            # Quantize K and V and store into 32 KiB PRG-RAM KV cache
            k_q, mk, ek = self.quantize_vec_i16(k, Q_QK)
            v_q, mv, ev = self.quantize_vec_i16(v, Q_RES)
            self.k_cache_q[l, pos] = np.asarray(k_q, dtype=np.int8)
            self.k_cache_m[l, pos] = mk
            self.k_cache_e[l, pos] = ek
            self.v_cache_q[l, pos] = np.asarray(v_q, dtype=np.int8)
            self.v_cache_m[l, pos] = mv
            self.v_cache_e[l, pos] = ev

            # Quantize Q for integer attention dot products
            q_q, mq, eq = self.quantize_vec_i16(q, Q_QK)

            # Grouped-query attention (8 Q heads -> 4 KV heads, head_size = 8)
            att_out_q11 = [0] * 64
            # Precompute min value exponent across t=0..pos for fast unified scaling
            min_ev = 255
            for t in range(pos + 1):
                if self.v_cache_m[l, t] != 0 and int(self.v_cache_e[l, t]) < min_ev:
                    min_ev = int(self.v_cache_e[l, t])

            for h in range(8):
                kvh = (h >> 1) * 8
                qh_off = h * 8
                scores_q6: list[int] = []
                for t in range(pos + 1):
                    mkt = int(self.k_cache_m[l, t])
                    if mq == 0 or mkt == 0:
                        scores_q6.append(0)
                        continue
                    ekt = int(self.k_cache_e[l, t])
                    dot = 0
                    kc = self.k_cache_q[l, t]
                    for d in range(8):
                        dot += q_q[qh_off + d] * int(kc[kvh + d])
                    # Scale: dot * (1/sqrt(8)) * (mq * mkt * 2^(-(eq+ekt))) * 2^6
                    # 1/sqrt(8) ~= 181 / 512 (0.01% error)
                    # m_qk = (mq * mkt + 128) >> 8   (in [64..254])
                    # m_sc = (m_qk * 181 + 128) >> 8 (in [45..180])
                    # total scale = m_sc * 2^(-(eq + ekt - 16 + 9)) = m_sc * 2^(-(eq + ekt - 7))
                    # In Q6: shift = eq + ekt - 7 - 6 = eq + ekt - 13
                    m_qk = (mq * mkt + 128) >> 8
                    m_sc = (m_qk * 181 + 128) >> 8
                    sh_sc = eq + ekt - 13
                    sc_val = rshift_round_signed(dot * m_sc, sh_sc)
                    scores_q6.append(clamp_i16(sc_val, self.other_sat))

                probs = self.softmax_u8(scores_q6)

                # Weighted sum of cached V vectors (folding per-position s_v into pw[t])
                if min_ev < 255:
                    acc_v = [0] * 8
                    for t in range(pos + 1):
                        pt = probs[t]
                        mvt = int(self.v_cache_m[l, t])
                        if pt == 0 or mvt == 0:
                            continue
                        evt = int(self.v_cache_e[l, t])
                        ediff = evt - min_ev
                        # pw_t = round(pt * mvt * 2^(-ediff) / 256) in [0..255]
                        # Real weight = (pt/255) * mvt * 2^(-evt) ~= (pw_t * 256 / 255) * 2^(-min_ev)
                        pw = ((pt * mvt) + (1 << (ediff + 7))) >> (ediff + 8) if ediff < 16 else 0
                        if pw == 0:
                            continue
                        vc = self.v_cache_q[l, t]
                        for d in range(8):
                            acc_v[d] += pw * int(vc[kvh + d])
                    # Convert acc_v to Q4.11: value = acc_v * 2^(-min_ev) -> shift = min_ev - 11
                    sh_v = min_ev - Q_RES
                    for d in range(8):
                        att_out_q11[qh_off + d] = clamp_i16(
                            rshift_round_signed(acc_v[d], sh_v), self.other_sat
                        )

            # Wo projection + residual add
            att_q, ma, ea = self.quantize_vec_i16(att_out_q11, Q_RES)
            wo_out = self.matvec_rescale(ly["wo"][0], ly["wo"][1], att_q, ma, ea, Q_RES, self.other_sat)
            for i in range(64):
                x[i] = clamp_i16(x[i] + wo_out[i], self.residual_sat)
            self.max_abs_res_q11 = max(self.max_abs_res_q11, max(abs(v) for v in x))

            # FFN RMSNorm -> w1, w3 -> SwiGLU -> w2 -> residual add
            xb_q, mx, ex = self.rmsnorm_quant(x, ly["rms_ffn"])
            hb = self.matvec_rescale(ly["w1"][0], ly["w1"][1], xb_q, mx, ex, Q_RES, self.other_sat)
            hb2 = self.matvec_rescale(ly["w3"][0], ly["w3"][1], xb_q, mx, ex, Q_RES, self.other_sat)
            gated_q11 = self.swiglu_q11(hb, hb2)
            g_q, mg, eg = self.quantize_vec_i16(gated_q11, Q_RES)
            w2_out = self.matvec_rescale(ly["w2"][0], ly["w2"][1], g_q, mg, eg, Q_RES, self.other_sat)
            for i in range(64):
                x[i] = clamp_i16(x[i] + w2_out[i], self.residual_sat)
            self.max_abs_res_q11 = max(self.max_abs_res_q11, max(abs(v) for v in x))

            if dump_layers is not None:
                dump_layers.append(list(x))

        # 3. Final RMSNorm + Tied 512x64 Classifier -> Q6.9 logits
        xf_q, mxf, exf = self.rmsnorm_quant(x, self.rms_final)
        logits_q9 = self.matvec_rescale(
            self.emb_w_col, self.emb_meta, xf_q, mxf, exf, Q_QK, self.other_sat
        )
        return logits_q9

    def sample_next(
        self,
        logits_q9: list[int],
        top_k: int = 1,
        inv_temp_q4: int = 16,
        lfsr_state: int = 0x1234,
        recent_tokens: list[int] | None = None,
        rep_penalty: bool = False,
    ) -> tuple[int, int]:
        """Deterministic decoding matching src/kernels/sampler.s bit for bit.
        - top_k == 1: exact greedy argmax (tie-break: lowest token ID).
        - top_k > 1: top-K selection + integer exp(-k/64) softmax + LFSR-16 draw.
        - rep_penalty: scales logits of recent tokens by 213/256 (pos) or 307/256 (neg).
        """
        work = list(logits_q9)
        if rep_penalty and recent_tokens:
            seen = set(recent_tokens)
            for tid in seen:
                if 0 <= tid < len(work):
                    v = work[tid]
                    if v > 0:
                        work[tid] = (v * 213) >> 8
                    elif v < 0:
                        work[tid] = -(((-v) * 307) >> 8)

        if top_k <= 1:
            best_i = 0
            best_v = work[0]
            for i in range(1, len(work)):
                if work[i] > best_v:
                    best_v = work[i]
                    best_i = i
            return best_i, lfsr_state

        # Top-K candidates (deterministic tie-break: lower ID first)
        k = min(top_k, len(work))
        top_ids: list[int] = []
        top_vals: list[int] = []
        for i, v in enumerate(work):
            if len(top_ids) < k:
                top_ids.append(i)
                top_vals.append(v)
            else:
                # Find minimum in current top-K
                min_pos = 0
                for j in range(1, k):
                    if top_vals[j] < top_vals[min_pos] or (
                        top_vals[j] == top_vals[min_pos] and top_ids[j] > top_ids[min_pos]
                    ):
                        min_pos = j
                if v > top_vals[min_pos]:
                    top_ids[min_pos] = i
                    top_vals[min_pos] = v

        # Sort descending by value, ascending by ID
        pairs = sorted(zip(top_vals, top_ids), key=lambda p: (-p[0], p[1]))
        max_v = pairs[0][0]
        # Convert delta from Q6.9 to Q6 (shift right 3) scaled by inv_temp_q4 (16 = 1.0)
        weights: list[int] = []
        z = 0
        for v, _ in pairs:
            diff_q9 = max_v - v
            delta_q6 = (diff_q9 * inv_temp_q4 + 64) >> 7
            w = 0 if delta_q6 >= 768 else self.exp_lut[delta_q6]
            weights.append(w)
            z += w

        lfsr_state = lfsr16_next(lfsr_state)
        if z == 0:
            return pairs[0][1], lfsr_state
        # Draw threshold in [0, z - 1] via 16-bit LFSR * z >> 16
        thresh = (lfsr_state * z) >> 16
        cdf = 0
        for (_, tid), w in zip(pairs, weights):
            cdf += w
            if thresh < cdf:
                return tid, lfsr_state
        return pairs[-1][1], lfsr_state


RECEIPT_PROMPTS = [
    ("bos_only", ""),
    ("once_upon", "Once upon a time"),
    ("one_day", "One day, a little"),
    ("lily_had", "Lily had a"),
    ("tim_went", "Tim went to the"),
]


def run_t3_fidelity_suite(steps_per_prompt: int = 48) -> dict[str, Any]:
    """Run T3 model fidelity gate: IntTransformer vs FloatTransformer."""
    tok_path = download_and_verify(TOKENIZER_FILENAME)
    tok = Tokenizer(tok_path)
    f_model = FloatTransformer()
    i_model = IntTransformer()

    total_pos = 0
    top1_matches = 0
    kl_vals: list[float] = []
    max_logit_diff = 0.0
    prompt_receipts: list[dict[str, Any]] = []

    for name, text in RECEIPT_PROMPTS:
        # 1. Teacher-forced T3 comparison on float greedy trajectory
        f_model.reset_cache()
        i_model.reset_cache()
        prompt_ids = tok.encode(text, bos=True, eos=False)

        tf_ids = list(prompt_ids)
        for pos in range(steps_per_prompt):
            tid = tf_ids[pos]
            f_logits = f_model.forward(tid, pos)
            i_logits_q9 = i_model.forward(tid, pos)
            i_logits_f = np.asarray(i_logits_q9, dtype=np.float64) / float(1 << Q_QK)

            f_top1 = int(np.argmax(f_logits))
            i_top1 = int(np.argmax(i_logits_q9))
            total_pos += 1
            if f_top1 == i_top1:
                top1_matches += 1

            diff = float(np.max(np.abs(f_logits.astype(np.float64) - i_logits_f)))
            if diff > max_logit_diff:
                max_logit_diff = diff

            p_f = softmax_f32(f_logits).astype(np.float64)
            p_i = softmax_f32(i_logits_f.astype(np.float32)).astype(np.float64)
            kl = float(np.sum(p_f * np.log((p_f + 1e-12) / (p_i + 1e-12))))
            kl_vals.append(max(0.0, kl))

            if pos + 1 >= len(tf_ids):
                tf_ids.append(f_top1)

        # 2. Free-running greedy receipt for integer model (for T2 ROM parity!)
        i_model.reset_cache()
        f_model.reset_cache()
        free_i = list(prompt_ids)
        free_f = list(prompt_ids)
        crc = 0xFFFF
        for pos in range(steps_per_prompt):
            tid_i = free_i[pos]
            i_logits_q9 = i_model.forward(tid_i, pos)
            if pos + 1 >= len(free_i):
                nxt_i, _ = i_model.sample_next(i_logits_q9, top_k=1)
                free_i.append(nxt_i)
                crc = crc16_update_token(crc, nxt_i)

            tid_f = free_f[pos]
            f_logits = f_model.forward(tid_f, pos)
            if pos + 1 >= len(free_f):
                free_f.append(int(np.argmax(f_logits)))

        prefix_match = 0
        for a, b in zip(free_i[len(prompt_ids) :], free_f[len(prompt_ids) :]):
            if a == b:
                prefix_match += 1
            else:
                break

        prompt_receipts.append(
            {
                "name": name,
                "prompt": text,
                "prompt_ids": prompt_ids,
                "generated_ids": free_i[len(prompt_ids) :],
                "crc16": f"0x{crc:04X}",
                "free_prefix_match": prefix_match,
                "free_total_gen": len(free_i) - len(prompt_ids),
                "text": tok.decode_ids(free_i),
            }
        )

    top1_rate = top1_matches / total_pos
    kl_mean = float(np.mean(kl_vals))
    kl_max = float(np.max(kl_vals))

    # Declared T3 gates from docs/math.md
    gate_pass = (
        i_model.residual_sat[0] == 0
        and top1_rate >= 0.92
        and kl_mean <= 0.05
        and kl_max <= 0.50
    )

    return {
        "total_positions": total_pos,
        "top1_matches": top1_matches,
        "top1_agreement": round(top1_rate, 6),
        "kl_mean": round(kl_mean, 6),
        "kl_max": round(kl_max, 6),
        "max_logit_diff": round(max_logit_diff, 4),
        "residual_saturation_count": i_model.residual_sat[0],
        "other_saturation_count": i_model.other_sat[0],
        "peak_residual_real": round(i_model.max_abs_res_q11 / float(1 << Q_RES), 4),
        "peak_qk_real": round(i_model.max_abs_qk_q9 / float(1 << Q_QK), 4),
        "gate_pass": gate_pass,
        "receipts": prompt_receipts,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Run ricohlm bit-exact integer reference & T3 fidelity gate")
    parser.add_argument("--steps", type=int, default=48, help="Positions per receipt prompt")
    parser.add_argument("--dump-json", type=Path, default=None, help="Optional JSON output path")
    args = parser.parse_args()

    res = run_t3_fidelity_suite(steps_per_prompt=args.steps)
    print(f"T3 Fidelity Results ({res['total_positions']} teacher-forced positions across 5 prompts):")
    print(f"  Top-1 agreement:   {res['top1_matches']}/{res['total_positions']} ({res['top1_agreement']*100:.2f}%)  [gate >= 92.0%]")
    print(f"  KL mean:           {res['kl_mean']:.6f} nats  [gate <= 0.050]")
    print(f"  KL max:            {res['kl_max']:.6f} nats  [gate <= 0.500]")
    print(f"  Max logit diff:    {res['max_logit_diff']:.4f}")
    print(f"  Residual sat cnt:  {res['residual_saturation_count']}  [gate == 0]")
    print(f"  Other sat cnt:     {res['other_saturation_count']}")
    print(f"  Peak residual:     {res['peak_residual_real']} (Q4.11 max 16.0)")
    print(f"  Peak Q/K:          {res['peak_qk_real']} (Q6.9 max 64.0)")
    print("")
    for r in res["receipts"]:
        print(
            f"  [{r['name']}] CRC={r['crc16']} free-match={r['free_prefix_match']}/{r['free_total_gen']} | "
            f"{r['text'][:90]!r}"
        )

    if args.dump_json:
        args.dump_json.write_text(json.dumps(res, indent=2) + "\n", encoding="utf-8")

    if not res["gate_pass"]:
        print("T3 FIDELITY GATE FAILED!", file=sys.stderr)
        return 1
    print("\nT3 FIDELITY GATE PASSED!")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
