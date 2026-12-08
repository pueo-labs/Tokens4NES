#!/usr/bin/env python3
"""Download, verify, and convert stories260K.bin and tok512.bin into deterministic
NES PRG-ROM banks and lookup tables for ricohlm.

Tooling only: never linked into the ROM except via generated binary tables under tables/.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import struct
import sys
import urllib.request
from pathlib import Path
from typing import Any

import numpy as np

ROOT = Path(__file__).resolve().parents[2]
MODELS_DIR = ROOT / "models"
TABLES_DIR = ROOT / "tables"

HF_BASE = "https://huggingface.co/karpathy/tinyllamas/resolve/main/stories260K"
MODEL_FILENAME = "stories260K.bin"
TOKENIZER_FILENAME = "tok512.bin"

EXPECTED_SHA256 = {
    MODEL_FILENAME: "b0a507e7ad0f626624f17112325e66691f9076d622e1d3274d103d00299f2696",
    # tok512.bin SHA-256 pinned after first verified download from karpathy/tinyllamas
    TOKENIZER_FILENAME: "037cb335abb25d1fa9e8ecae30ed2a3a8ace9302862ebcdc05d51a6bbb10c312",
}

BANK_SIZE = 16384


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def crc16_ccitt(data: bytes, init: int = 0xFFFF) -> int:
    crc = init
    for b in data:
        crc ^= b << 8
        for _ in range(8):
            if crc & 0x8000:
                crc = ((crc << 1) ^ 0x1021) & 0xFFFF
            else:
                crc = (crc << 1) & 0xFFFF
    return crc


def download_and_verify(filename: str, allow_pin_check: bool = False) -> Path:
    MODELS_DIR.mkdir(parents=True, exist_ok=True)
    dest = MODELS_DIR / filename
    expected = EXPECTED_SHA256.get(filename)
    if not dest.exists():
        url = f"{HF_BASE}/{filename}"
        print(f"Downloading {url} -> {dest.relative_to(ROOT)} ...")
        tmp = dest.with_suffix(dest.suffix + ".tmp")
        try:
            urllib.request.urlretrieve(url, tmp)
            actual_tmp = sha256_file(tmp)
            if expected and actual_tmp != expected and not allow_pin_check:
                tmp.unlink(missing_ok=True)
                raise RuntimeError(
                    f"SHA-256 mismatch on download for {filename}!\n"
                    f"  expected: {expected}\n"
                    f"  actual:   {actual_tmp}"
                )
            tmp.replace(dest)
        except Exception:
            tmp.unlink(missing_ok=True)
            raise

    actual = sha256_file(dest)
    if expected and actual != expected:
        if allow_pin_check:
            print(f"NOTE: {filename} actual SHA-256 = {actual} (expected {expected})")
        else:
            raise RuntimeError(
                f"SHA-256 mismatch for {filename}!\n"
                f"  expected: {expected}\n"
                f"  actual:   {actual}"
            )
    return dest


def load_stories260k(path: Path) -> tuple[dict[str, int], dict[str, np.ndarray]]:
    raw = path.read_bytes()
    dim, hidden_dim, n_layers, n_heads, n_kv_heads, vocab_size, seq_len = struct.unpack_from(
        "<7i", raw, 0
    )
    shared_weights = vocab_size > 0
    vocab_size = abs(vocab_size)
    cfg = {
        "dim": dim,
        "hidden_dim": hidden_dim,
        "n_layers": n_layers,
        "n_heads": n_heads,
        "n_kv_heads": n_kv_heads,
        "vocab_size": vocab_size,
        "seq_len": seq_len,
        "shared_weights": int(shared_weights),
        "head_size": dim // n_heads,
        "kv_dim": (dim * n_kv_heads) // n_heads,
    }
    assert (dim, hidden_dim, n_layers, n_heads, n_kv_heads, vocab_size) == (
        64,
        172,
        5,
        8,
        4,
        512,
    ), f"Unexpected model config: {cfg}"

    floats = np.frombuffer(raw, dtype="<f4", offset=28)
    pos = 0

    def take(shape: tuple[int, ...]) -> np.ndarray:
        nonlocal pos
        n = 1
        for d in shape:
            n *= d
        arr = floats[pos : pos + n].reshape(shape).copy()
        pos += n
        return arr

    kv_dim = cfg["kv_dim"]
    head_size = cfg["head_size"]
    weights: dict[str, np.ndarray] = {}
    weights["token_embedding_table"] = take((vocab_size, dim))
    weights["rms_att_weight"] = take((n_layers, dim))
    weights["wq"] = take((n_layers, dim, dim))
    weights["wk"] = take((n_layers, kv_dim, dim))
    weights["wv"] = take((n_layers, kv_dim, dim))
    weights["wo"] = take((n_layers, dim, dim))
    weights["rms_ffn_weight"] = take((n_layers, dim))
    weights["w1"] = take((n_layers, hidden_dim, dim))
    weights["w2"] = take((n_layers, dim, hidden_dim))
    weights["w3"] = take((n_layers, hidden_dim, dim))
    weights["rms_final_weight"] = take((dim,))
    # llama2.c stores freq_cis_real and freq_cis_imag [seq_len, head_size // 2]
    if pos + 2 * seq_len * (head_size // 2) <= len(floats):
        weights["freq_cis_real"] = take((seq_len, head_size // 2))
        weights["freq_cis_imag"] = take((seq_len, head_size // 2))
    assert pos == len(floats), f"Unconsumed floats: {len(floats) - pos}"
    return cfg, weights


def load_tokenizer(path: Path, vocab_size: int = 512) -> tuple[int, list[bytes], list[float]]:
    raw = path.read_bytes()
    (max_token_len,) = struct.unpack_from("<i", raw, 0)
    off = 4
    tokens: list[bytes] = []
    scores: list[float] = []
    for _ in range(vocab_size):
        score, slen = struct.unpack_from("<fi", raw, off)
        off += 8
        tok_bytes = raw[off : off + slen]
        off += slen
        tokens.append(tok_bytes)
        scores.append(score)
    assert off == len(raw), f"Unconsumed tokenizer bytes: {len(raw) - off}"
    return max_token_len, tokens, scores


def encode_block_float_scale(scale: float) -> tuple[int, int]:
    """Encode positive scale ~= m * 2^(-e) with m in [128, 255] and e in [0, 31].
    Zero scale encodes as (0, 0).
    """
    if scale <= 0.0:
        return 0, 0
    # Find e such that 128 <= scale * 2^e < 256  <=>  7 <= log2(scale) + e < 8
    e = int(math.floor(8.0 - math.log2(scale)))
    e = max(0, min(31, e))
    m = int(round(scale * (2**e)))
    if m >= 256:
        m = 128
        e -= 1
    elif m < 128 and e < 31:
        e += 1
        m = int(round(scale * (2**e)))
    m = max(128, min(255, m))
    assert 0 <= e <= 31, f"Scale exponent out of range: scale={scale}, m={m}, e={e}"
    return m, e


def quantize_matrix_per_row(w: np.ndarray) -> dict[str, Any]:
    """Quantize [n_out, n_in] float32 matrix per output row to int8 [-127, 127].

    Returns column-major offset-binary weights (w' = q + 128, shape [n_in, n_out]),
    per-row block-float scales (m, e), per-row uint16 sum(w'), and relative Frobenius error.
    """
    n_out, n_in = w.shape
    q = np.zeros((n_out, n_in), dtype=np.int16)
    scales_m = np.zeros(n_out, dtype=np.uint8)
    scales_e = np.zeros(n_out, dtype=np.uint8)
    w_hat = np.zeros_like(w, dtype=np.float64)

    for i in range(n_out):
        row = w[i].astype(np.float64)
        max_abs = float(np.max(np.abs(row)))
        if max_abs == 0.0:
            scales_m[i] = 0
            scales_e[i] = 0
            continue
        s = max_abs / 127.0
        m, e = encode_block_float_scale(s)
        scales_m[i] = m
        scales_e[i] = e
        s_eff = m * (2.0 ** (-e))
        qi = np.rint(row / s_eff).astype(np.int16)
        qi = np.clip(qi, -127, 127)
        q[i] = qi
        w_hat[i] = qi.astype(np.float64) * s_eff

    # Offset-binary w' = q + 128 in [1, 255]
    w_off = (q + 128).astype(np.uint8)
    # Column-major [n_in, n_out] for fast 6502 column loop
    w_col_major = np.ascontiguousarray(w_off.T)
    # Row sums of w' for MMC5 offset-binary correction (uint16)
    row_sums = np.sum(w_off.astype(np.uint32), axis=1).astype("<u2")

    frob_num = float(np.linalg.norm(w.astype(np.float64) - w_hat))
    frob_den = float(np.linalg.norm(w.astype(np.float64)))
    rel_frob = frob_num / frob_den if frob_den > 0 else 0.0

    return {
        "n_out": n_out,
        "n_in": n_in,
        "w_col": w_col_major,  # uint8 [n_in, n_out]
        "q_row": q.astype(np.int8),  # int8 [n_out, n_in] for host reference
        "scales_m": scales_m,  # uint8 [n_out]
        "scales_e": scales_e,  # uint8 [n_out]
        "row_sums": row_sums,  # uint16 [n_out]
        "rel_frob": rel_frob,
    }


def quantize_norm_gain_q4_11(g: np.ndarray) -> np.ndarray:
    """Quantize RMSNorm gain vector to signed Q4.11 int16 (1.0 = 2048)."""
    scaled = np.rint(g.astype(np.float64) * 2048.0).astype(np.int32)
    assert np.all((scaled >= -32768) & (scaled <= 32767)), (
        f"RMSNorm gain overflowed Q4.11: min={g.min()}, max={g.max()}"
    )
    return scaled.astype("<i2")


def pack_matrix_meta(qm: dict[str, Any]) -> bytes:
    """Pack per-row scales_m, scales_e, and uint16 row_sums."""
    return (
        qm["scales_m"].tobytes()
        + qm["scales_e"].tobytes()
        + qm["row_sums"].tobytes()
    )


def build_luts() -> dict[str, bytes]:
    """Generate all closed-form lookup tables specified in docs/math.md."""
    # 1. Quarter-square tables (512 entries each, k in 0..511 representing u = k - 256)
    qsq_b_lo = bytearray(512)
    qsq_b_hi = bytearray(512)
    qsq_p_lo = bytearray(512)
    qsq_p_hi = bytearray(512)
    for k in range(512):
        u = k - 256
        sq = (u * u) // 4
        sq_b = sq + 16384
        qsq_p_lo[k] = sq & 0xFF
        qsq_p_hi[k] = (sq >> 8) & 0xFF
        qsq_b_lo[k] = sq_b & 0xFF
        qsq_b_hi[k] = (sq_b >> 8) & 0xFF

    # 2. Unsigned 8-bit square table (256 entries, split lo/hi for fast indexed load)
    sq256_lo = bytearray(256)
    sq256_hi = bytearray(256)
    for k in range(256):
        v = k * k
        sq256_lo[k] = v & 0xFF
        sq256_hi[k] = (v >> 8) & 0xFF

    # 3. rsqrt table: M in [256, 1023] -> round(32768 / sqrt(M)) (768 entries, lo/hi split)
    rsqrt_lo = bytearray(768)
    rsqrt_hi = bytearray(768)
    for i in range(768):
        m = 256 + i
        val = int(round(32768.0 / math.sqrt(float(m))))
        rsqrt_lo[i] = val & 0xFF
        rsqrt_hi[i] = (val >> 8) & 0xFF

    # 4. exp(-k/64) table: k in [0, 767] -> round(65535 * exp(-k/64)) (768 entries, lo/hi split)
    exp_lo = bytearray(768)
    exp_hi = bytearray(768)
    for k in range(768):
        val = int(round(65535.0 * math.exp(-float(k) / 64.0)))
        val = max(0, min(65535, val))
        exp_lo[k] = val & 0xFF
        exp_hi[k] = (val >> 8) & 0xFF

    # 5. SiLU exponent-banked LUT: 8 exponents (scale_shift = 0..7 -> range 2^(s-3) at q=127)
    # Specifically for exponent index e in 0..7, real value z = (int8(i) / 128.0) * 2^(e - 2)
    # covers peak |z| from 0.25 up to 32.0; outputs sigmoid(z) in Q0.8 (0..255) so
    # silu(z) = z * sigmoid(z) stays full precision!
    # Wait: storing sigmoid(z) as uint8 (0..255 representing [0, 255/256]) OR storing
    # silu(z) / max_range directly as signed int8!
    # Storing sigmoid(z) as uint8 (0..255 = round(255 / (1 + exp(-z)))) for z = signed_byte * 2^(e - 6):
    # At e=0: z in [-2, +2), step 1/64; e=1: [-4, +4); e=2: [-8, +8); e=3: [-16, +16);
    # e=4: [-32, +32); e=5..7: extra fine/coarse ranges.
    # Even simpler and exact for Q4.11 / Q5.10 inputs:
    # Let's cover z in [-8, +8) directly with 1024-entry sigmoid table or 8-exponent 256-entry SiLU!
    # With 8 exponents e in 0..7: z = signed_i8 * 2^(e - 7) -> max |z| = 127 * 2^(e-7) = 1, 2, 4, 8, 16, 32, 64, 128!
    # Output: sig_u8 = round(255 / (1 + exp(-z))) in [0, 255].
    # Then silu(x_q11) = (x_q11 * sig_u8 + 128) >> 8 with ZERO extra loss near 0!
    sig_lut = bytearray(8 * 256)
    for e in range(8):
        scale = 2.0 ** (e - 7)
        for b in range(256):
            sb = b if b < 128 else b - 256
            z = sb * scale
            if z >= 20.0:
                s = 255
            elif z <= -20.0:
                s = 0
            else:
                s = int(round(255.0 / (1.0 + math.exp(-z))))
            sig_lut[e * 256 + b] = s

    # 6. RoPE cos/sin tables for positions 0..127, 4 frequency pairs, Q1.14 signed int16
    rope_cos = bytearray()
    rope_sin = bytearray()
    for pos in range(128):
        for p in range(4):
            freq = 1.0 / (10000.0 ** ((2.0 * p) / 8.0))
            angle = pos * freq
            c = int(round(math.cos(angle) * 16384.0))
            s = int(round(math.sin(angle) * 16384.0))
            c = max(-32768, min(32767, c))
            s = max(-32768, min(32767, s))
            rope_cos += struct.pack("<h", c)
            rope_sin += struct.pack("<h", s)

    # 7. Dynamic activation quantization reciprocal & scale tables (128 bytes each)
    recip128 = bytearray(128)
    scale_m128 = bytearray(128)
    for i in range(128):
        nm = 128 + i
        r = int(round(127.0 * 256.0 / nm))
        sm = min(255, max(128, int(round(128.0 * 256.0 / r))))
        recip128[i] = r
        scale_m128[i] = sm

    return {
        "qsq_biased_lo": bytes(qsq_b_lo),
        "qsq_biased_hi": bytes(qsq_b_hi),
        "qsq_plain_lo": bytes(qsq_p_lo),
        "qsq_plain_hi": bytes(qsq_p_hi),
        "sq256_lo": bytes(sq256_lo),
        "sq256_hi": bytes(sq256_hi),
        "rsqrt_lo": bytes(rsqrt_lo),
        "rsqrt_hi": bytes(rsqrt_hi),
        "exp_lo": bytes(exp_lo),
        "exp_hi": bytes(exp_hi),
        "sig_lut": bytes(sig_lut),
        "rope_cos": bytes(rope_cos),
        "rope_sin": bytes(rope_sin),
        "recip128": bytes(recip128),
        "scale_m128": bytes(scale_m128),
    }


def pack_tokenizer_bank(tokens: list[bytes], scores: list[float]) -> bytes:
    """Pack 512 SentencePiece tokens into a compact 6502-friendly table:
    - offsets_lo[512], offsets_hi[512] (relative to string pool start)
    - lengths[512] (uint8)
    - scores_q8[512] (int16 little-endian, round(score * 16) clamped to int16, for BPE merge priority)
    - string_pool (raw concatenated token bytes)
    """
    assert len(tokens) == 512
    pool = bytearray()
    off_lo = bytearray(512)
    off_hi = bytearray(512)
    lens = bytearray(512)
    sc_bytes = bytearray()

    for i, (tb, sc) in enumerate(zip(tokens, scores)):
        off = len(pool)
        assert off < 65536
        off_lo[i] = off & 0xFF
        off_hi[i] = (off >> 8) & 0xFF
        assert len(tb) < 256
        lens[i] = len(tb)
        pool.extend(tb)
        # BPE merge scores in tok512 are in [-512, 0]; scale by 16 for exact ordering
        sc_i16 = max(-32768, min(32767, int(round(sc * 16.0))))
        sc_bytes += struct.pack("<h", sc_i16)

    return bytes(off_lo) + bytes(off_hi) + bytes(lens) + bytes(sc_bytes) + bytes(pool)


def pad_bank(data: bytes, name: str) -> bytes:
    if len(data) > BANK_SIZE:
        raise ValueError(f"Bank {name} overflowed 16 KiB: {len(data)} > {BANK_SIZE}")
    return data + bytes(BANK_SIZE - len(data))


def build_layer_banks(
    layer_idx: int,
    q_wq: dict[str, Any],
    q_wk: dict[str, Any],
    q_wv: dict[str, Any],
    q_wo: dict[str, Any],
    q_w1: dict[str, Any],
    q_w3: dict[str, Any],
    q_w2: dict[str, Any],
    rms_att: np.ndarray,
    rms_ffn: np.ndarray,
    rms_final: np.ndarray | None = None,
) -> tuple[bytes, bytes, bytes, dict[str, int]]:
    """Pack one transformer layer into exactly three 16 KiB banks (48 KiB).

    Bank A (16,384 B):
      - wq_col:  4,096 B  (offset $0000)
      - wk_col:  2,048 B  (offset $1000)
      - wv_col:  2,048 B  (offset $1800)
      - wo_col:  4,096 B  (offset $2000)
      - metadata for wq, wk, wv, wo, w1, w3, w2:
          wq meta: 64*4 = 256 B  ($3000)
          wk meta: 32*4 = 128 B  ($3100)
          wv meta: 32*4 = 128 B  ($3180)
          wo meta: 64*4 = 256 B  ($3200)
          w1 meta: 172*4 = 688 B ($3300)
          w3 meta: 172*4 = 688 B ($35B0)
          w2 meta: 64*4 = 256 B  ($3860)
      - rms_att_gain: 64*2 = 128 B ($3960)
      - rms_ffn_gain: 64*2 = 128 B ($39E0)
      - rms_final_gain (layer 4 only): 64*2 = 128 B ($3A60)
      Total Bank A = 15,072 B <= 16,384 B!

    Bank B (16,384 B):
      - w1_col: 11,008 B (64 cols x 172 rows, offset $0000)
      - w2_col_part0: first 84 cols x 64 rows = 5,376 B (offset $2B00)
      Total Bank B = 16,384 B EXACT!

    Bank C (16,384 B):
      - w3_col: 11,008 B (64 cols x 172 rows, offset $0000)
      - w2_col_part1: remaining 88 cols x 64 rows = 5,632 B -> 11008+5632 = 16640 > 16384!
      Aha! Check that arithmetic: 11008 + 11008 + 11008 = 33,024 B > 32,768 B by 256 bytes!
      So w2's first 4 columns (256 B) go into Bank A at $3B00 (15,072 + 256 = 15,328 <= 16,384!),
      OR even cleaner: split w2 as:
        Bank A ($3B00): w2 cols 0..15   (16 * 64 = 1,024 B -> Bank A ends at $3F00!)
        Bank B ($2B00): w2 cols 16..99  (84 * 64 = 5,376 B -> Bank B ends at $4000!)
        Bank C ($2B00): w2 cols 100..171 (72 * 64 = 4,608 B -> Bank C ends at $3D00!)
      16 + 84 + 72 = 172 columns EXACT!
    """
    bank_a = bytearray()
    offsets: dict[str, int] = {}

    def put_a(label: str, blob: bytes) -> None:
        offsets[label] = 0x8000 + len(bank_a)
        bank_a.extend(blob)

    put_a("wq_col", q_wq["w_col"].tobytes())
    put_a("wk_col", q_wk["w_col"].tobytes())
    put_a("wv_col", q_wv["w_col"].tobytes())
    put_a("wo_col", q_wo["w_col"].tobytes())
    put_a("wq_meta", pack_matrix_meta(q_wq))
    put_a("wk_meta", pack_matrix_meta(q_wk))
    put_a("wv_meta", pack_matrix_meta(q_wv))
    put_a("wo_meta", pack_matrix_meta(q_wo))
    put_a("w1_meta", pack_matrix_meta(q_w1))
    put_a("w3_meta", pack_matrix_meta(q_w3))
    put_a("w2_meta", pack_matrix_meta(q_w2))
    put_a("rms_att_gain", rms_att.tobytes())
    put_a("rms_ffn_gain", rms_ffn.tobytes())
    put_a("rms_final_gain", rms_final.tobytes() if rms_final is not None else bytes(128))
    # Align w2_part0 to $BB00 (offset $3B00)
    assert len(bank_a) <= 0x3B00, f"Layer {layer_idx} Bank A meta exceeded $3B00: {len(bank_a)}"
    bank_a.extend(bytes(0x3B00 - len(bank_a)))
    w2_col = q_w2["w_col"]  # shape [172, 64]
    put_a("w2_part0", w2_col[0:16].tobytes())  # 16 * 64 = 1024 B -> $3F00

    bank_b = bytearray()
    offsets["w1_col"] = 0x8000
    bank_b.extend(q_w1["w_col"].tobytes())  # 11,008 B = $2B00
    offsets["w2_part1"] = 0x8000 + len(bank_b)
    bank_b.extend(w2_col[16:100].tobytes())  # 84 * 64 = 5,376 B -> $4000

    bank_c = bytearray()
    offsets["w3_col"] = 0x8000
    bank_c.extend(q_w3["w_col"].tobytes())  # 11,008 B = $2B00
    offsets["w2_part2"] = 0x8000 + len(bank_c)
    bank_c.extend(w2_col[100:172].tobytes())  # 72 * 64 = 4,608 B -> $3D00

    return (
        pad_bank(bytes(bank_a), f"layer{layer_idx}_A"),
        pad_bank(bytes(bank_b), f"layer{layer_idx}_B"),
        pad_bank(bytes(bank_c), f"layer{layer_idx}_C"),
        offsets,
    )


def convert_all(verify_only_pin: bool = False) -> dict[str, Any]:
    model_path = download_and_verify(MODEL_FILENAME, allow_pin_check=verify_only_pin)
    tok_path = download_and_verify(TOKENIZER_FILENAME, allow_pin_check=verify_only_pin)

    cfg, weights = load_stories260k(model_path)
    max_tok_len, tokens, scores = load_tokenizer(tok_path, cfg["vocab_size"])

    TABLES_DIR.mkdir(parents=True, exist_ok=True)

    frob_errors: list[float] = []

    # Quantize tied embedding / classifier [512, 64]
    q_emb = quantize_matrix_per_row(weights["token_embedding_table"])
    frob_errors.append(q_emb["rel_frob"])

    # Banks 00 and 01: embedding column-major [64, 512] = 32,768 B exact
    emb_col_bytes = q_emb["w_col"].tobytes()
    assert len(emb_col_bytes) == 32768
    banks: dict[int, bytes] = {}
    banks[0] = emb_col_bytes[0:16384]
    banks[1] = emb_col_bytes[16384:32768]

    # Bank 02: embedding metadata (512 * 4 = 2048 B) + LUTs or padding
    emb_meta = pack_matrix_meta(q_emb)
    banks[2] = pad_bank(emb_meta, "bank_02_emb_meta")

    # Quantize 5 layers into banks:
    # Layer 0 -> 03, 04, 05
    # Layer 1 -> 06, 07, 08
    # Layer 2 -> 09, 10, 11
    # Layer 3 -> 12, 13, 14
    # (Bank 15 is SXROM fixed bank copy A)
    # Layer 4 -> 16, 17, 18
    layer_bank_bases = [3, 6, 9, 12, 16]
    layer_offsets: dict[str, int] = {}
    rms_final_q = quantize_norm_gain_q4_11(weights["rms_final_weight"])

    for l in range(5):
        q_wq = quantize_matrix_per_row(weights["wq"][l])
        q_wk = quantize_matrix_per_row(weights["wk"][l])
        q_wv = quantize_matrix_per_row(weights["wv"][l])
        q_wo = quantize_matrix_per_row(weights["wo"][l])
        q_w1 = quantize_matrix_per_row(weights["w1"][l])
        q_w3 = quantize_matrix_per_row(weights["w3"][l])
        q_w2 = quantize_matrix_per_row(weights["w2"][l])
        for qm in (q_wq, q_wk, q_wv, q_wo, q_w1, q_w3, q_w2):
            frob_errors.append(qm["rel_frob"])

        rms_att_q = quantize_norm_gain_q4_11(weights["rms_att_weight"][l])
        rms_ffn_q = quantize_norm_gain_q4_11(weights["rms_ffn_weight"][l])
        ba, bb, bc, offs = build_layer_banks(
            l,
            q_wq,
            q_wk,
            q_wv,
            q_wo,
            q_w1,
            q_w3,
            q_w2,
            rms_att_q,
            rms_ffn_q,
            rms_final=rms_final_q if l == 4 else None,
        )
        base = layer_bank_bases[l]
        banks[base] = ba
        banks[base + 1] = bb
        banks[base + 2] = bc
        if l == 0:
            layer_offsets = offs

    # Bank 19: Lookup tables (page-aligned layout)
    luts = build_luts()
    bank19 = bytearray()
    lut_offsets: dict[str, int] = {}

    def put_lut(name: str, data: bytes) -> None:
        # Align to 256-byte page boundary for zero page-crossing penalty
        rem = len(bank19) & 0xFF
        if rem:
            bank19.extend(bytes(256 - rem))
        lut_offsets[name] = 0x8000 + len(bank19)
        bank19.extend(data)

    for lut_name in (
        "qsq_biased_lo",
        "qsq_biased_hi",
        "qsq_plain_lo",
        "qsq_plain_hi",
        "sq256_lo",
        "sq256_hi",
        "rsqrt_lo",
        "rsqrt_hi",
        "exp_lo",
        "exp_hi",
        "sig_lut",
        "rope_cos",
        "rope_sin",
        "recip128",
        "scale_m128",
    ):
        put_lut(lut_name, luts[lut_name])
    banks[19] = pad_bank(bytes(bank19), "bank_19_luts")

    # Also write raw quarter-square tables individually for fixed-bank inclusion & sim65 tests
    for lut_name, blob in luts.items():
        (TABLES_DIR / f"lut_{lut_name}.bin").write_bytes(blob)

    # Bank 20: Packed tok512 vocabulary
    tok_blob = pack_tokenizer_bank(tokens, scores)
    banks[20] = pad_bank(tok_blob, "bank_20_tokenizer")
    (TABLES_DIR / "tokenizer_packed.bin").write_bytes(tok_blob)

    # Write all switchable banks to tables/bank_XX.bin
    bank_manifest: dict[str, dict[str, Any]] = {}
    all_crc_data = bytearray()
    for bank_id in sorted(banks.keys()):
        bdata = banks[bank_id]
        fname = f"bank_{bank_id:02d}.bin"
        (TABLES_DIR / fname).write_bytes(bdata)
        bcrc = crc16_ccitt(bdata)
        bank_manifest[fname] = {
            "bank": bank_id,
            "size": len(bdata),
            "sha256": sha256_bytes(bdata),
            "crc16": f"0x{bcrc:04X}",
        }
        all_crc_data.extend(struct.pack("<H", bcrc))

    # Overall table manifest CRC-16 (checked by ROM cold-boot self-test!)
    master_crc16 = crc16_ccitt(bytes(all_crc_data))
    # Also compute Bank 19 LUT CRC-16 for fast on-NES boot self-test (< 15 ms!)
    bank19_crc16 = crc16_ccitt(banks[19])
    bank20_crc16 = crc16_ccitt(banks[20])

    # Write ca65 include file with table offsets & expected boot CRCs
    inc_lines = [
        "; Auto-generated by tools/convert/convert.py - do not edit by hand",
        f"TABLE_MASTER_CRC16 = ${master_crc16:04X}",
        f"BANK19_LUT_CRC16   = ${bank19_crc16:04X}",
        f"BANK20_TOK_CRC16   = ${bank20_crc16:04X}",
        f"TOK_POOL_OFFSET    = ${512 * 5:04X}",
        "",
        "; Layer Bank A / B / C fixed offsets (shared across all 5 layers)",
    ]
    for k, v in layer_offsets.items():
        inc_lines.append(f"OFF_{k.upper():<16} = ${v:04X}")
    inc_lines.append("")
    inc_lines.append("; Bank 19 page-aligned LUT offsets")
    for k, v in lut_offsets.items():
        inc_lines.append(f"LUT_{k.upper():<16} = ${v:04X}")
    inc_lines.append("")
    (TABLES_DIR / "table_defs.inc").write_text("\n".join(inc_lines), encoding="utf-8", newline="\n")

    manifest = {
        "converter_version": "1.0.0",
        "model_file": MODEL_FILENAME,
        "model_sha256": sha256_file(model_path),
        "tokenizer_file": TOKENIZER_FILENAME,
        "tokenizer_sha256": sha256_file(tok_path),
        "config": cfg,
        "max_token_length": max_tok_len,
        "quantization": {
            "scheme": "per_row_int8_block_float",
            "matrices_count": len(frob_errors),
            "frob_rel_error_mean": round(float(np.mean(frob_errors)), 6),
            "frob_rel_error_max": round(float(np.max(frob_errors)), 6),
        },
        "master_crc16": f"0x{master_crc16:04X}",
        "bank19_crc16": f"0x{bank19_crc16:04X}",
        "bank20_crc16": f"0x{bank20_crc16:04X}",
        "layer_offsets": {k: f"0x{v:04X}" for k, v in layer_offsets.items()},
        "lut_offsets": {k: f"0x{v:04X}" for k, v in lut_offsets.items()},
        "banks": bank_manifest,
    }
    manifest_json = json.dumps(manifest, indent=2, sort_keys=True) + "\n"
    (TABLES_DIR / "manifest.json").write_text(manifest_json, encoding="utf-8", newline="\n")
    return manifest


def main() -> int:
    parser = argparse.ArgumentParser(description="Convert stories260K checkpoint to NES int8 tables")
    parser.add_argument(
        "--check-repro",
        action="store_true",
        help="Run conversion twice and verify byte-for-byte reproducibility",
    )
    parser.add_argument(
        "--print-pins",
        action="store_true",
        help="Allow printing actual SHA-256 hashes without aborting on unpinned tok512.bin",
    )
    args = parser.parse_args()

    m1 = convert_all(verify_only_pin=args.print_pins)
    print(f"Model SHA-256:     {m1['model_sha256']}")
    print(f"Tokenizer SHA-256: {m1['tokenizer_sha256']}")
    print(
        f"Quantized {m1['quantization']['matrices_count']} matrices: "
        f"rel Frobenius error mean={m1['quantization']['frob_rel_error_mean']*100:.3f}%, "
        f"max={m1['quantization']['frob_rel_error_max']*100:.3f}%"
    )
    print(
        f"Generated {len(m1['banks'])} PRG-ROM banks ({len(m1['banks'])*16} KiB), "
        f"master CRC-16={m1['master_crc16']}, bank19 CRC-16={m1['bank19_crc16']}"
    )

    if args.check_repro:
        snap1 = (TABLES_DIR / "manifest.json").read_bytes()
        m2 = convert_all(verify_only_pin=args.print_pins)
        snap2 = (TABLES_DIR / "manifest.json").read_bytes()
        if snap1 != snap2 or m1 != m2:
            print("REPRODUCIBILITY FAILURE: two runs produced different manifests!", file=sys.stderr)
            return 1
        print("Reproducibility check PASSED: manifest and all banks are byte-for-byte identical across 2 runs.")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
