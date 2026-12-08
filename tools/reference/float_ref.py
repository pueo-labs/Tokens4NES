#!/usr/bin/env python3
"""Host float32 reference matching llama2.c run.c on stories260K.bin + tok512.bin.

Development-time reference for T3 model fidelity only; never linked into the ROM.
"""

from __future__ import annotations

import math
import sys
from pathlib import Path
from typing import Any

import numpy as np

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools" / "convert"))
from convert import (  # noqa: E402
    MODEL_FILENAME,
    TOKENIZER_FILENAME,
    download_and_verify,
    load_stories260k,
    load_tokenizer,
)


class Tokenizer:
    """Exact SentencePiece BPE tokenizer matching llama2.c run.c."""

    def __init__(self, tok_path: Path, vocab_size: int = 512) -> None:
        self.max_token_len, self.vocab, self.scores = load_tokenizer(tok_path, vocab_size)
        self.str_to_id: dict[bytes, int] = {b: i for i, b in enumerate(self.vocab)}

    def decode(self, prev_token: int, token: int) -> str:
        piece = self.vocab[token]
        if prev_token == 1 and piece.startswith(b" "):
            piece = piece[1:]
        # Handle byte fallback tokens like <0x0A>
        if len(piece) == 6 and piece.startswith(b"<0x") and piece.endswith(b">"):
            try:
                return bytes([int(piece[3:5], 16)]).decode("utf-8", errors="replace")
            except ValueError:
                pass
        return piece.decode("utf-8", errors="replace")

    def decode_ids(self, ids: list[int]) -> str:
        out: list[str] = []
        prev = 1
        for tid in ids:
            if tid in (1, 2):
                prev = tid
                continue
            out.append(self.decode(prev, tid))
            prev = tid
        return "".join(out)

    def encode(self, text: str, bos: bool = True, eos: bool = False) -> list[int]:
        tokens: list[int] = []
        if bos:
            tokens.append(1)
        if text:
            # llama2.c prepends a dummy space prefix if text is non-empty
            dummy_prefix = self.str_to_id.get(b" ")
            if dummy_prefix is not None:
                tokens.append(dummy_prefix)
            raw = text.encode("utf-8")
            i = 0
            while i < len(raw):
                # UTF-8 character slice
                b0 = raw[i]
                if b0 < 0x80:
                    clen = 1
                elif (b0 & 0xE0) == 0xC0:
                    clen = 2
                elif (b0 & 0xF0) == 0xE0:
                    clen = 3
                else:
                    clen = 4
                ch = raw[i : i + clen]
                i += clen
                tid = self.str_to_id.get(ch)
                if tid is not None:
                    tokens.append(tid)
                else:
                    for b in ch:
                        tokens.append(b + 3)

            # BPE merge loop
            while True:
                best_score = -1e10
                best_id = -1
                best_idx = -1
                for idx in range(len(tokens) - 1):
                    merged = self.vocab[tokens[idx]] + self.vocab[tokens[idx + 1]]
                    mid = self.str_to_id.get(merged)
                    if mid is not None and self.scores[mid] > best_score:
                        best_score = self.scores[mid]
                        best_id = mid
                        best_idx = idx
                if best_idx == -1:
                    break
                tokens[best_idx] = best_id
                del tokens[best_idx + 1]

        if eos:
            tokens.append(2)
        return tokens


def rmsnorm_f32(x: np.ndarray, weight: np.ndarray) -> np.ndarray:
    ss = float(np.dot(x.astype(np.float64), x.astype(np.float64))) / len(x)
    inv = np.float32(1.0 / math.sqrt(ss + 1e-5))
    return (x * inv) * weight


def softmax_f32(x: np.ndarray) -> np.ndarray:
    m = float(np.max(x))
    ex = np.exp((x - m).astype(np.float64))
    return (ex / np.sum(ex)).astype(np.float32)


class FloatTransformer:
    """Exact float32 forward pass matching karpathy/llama2.c run.c."""

    def __init__(self, model_path: Path | None = None) -> None:
        if model_path is None:
            model_path = download_and_verify(MODEL_FILENAME)
        self.cfg, self.w = load_stories260k(model_path)
        self.reset_cache()

    def reset_cache(self) -> None:
        n_layers = self.cfg["n_layers"]
        seq_len = self.cfg["seq_len"]
        kv_dim = self.cfg["kv_dim"]
        self.key_cache = np.zeros((n_layers, seq_len, kv_dim), dtype=np.float32)
        self.val_cache = np.zeros((n_layers, seq_len, kv_dim), dtype=np.float32)
        self.peaks: dict[str, float] = {
            "residual": 0.0,
            "q": 0.0,
            "k": 0.0,
            "v": 0.0,
            "hb": 0.0,
            "hb2": 0.0,
            "logits": 0.0,
        }

    def forward(self, token: int, pos: int) -> np.ndarray:
        dim = self.cfg["dim"]
        kv_dim = self.cfg["kv_dim"]
        n_layers = self.cfg["n_layers"]
        n_heads = self.cfg["n_heads"]
        n_kv_heads = self.cfg["n_kv_heads"]
        kv_mul = n_heads // n_kv_heads
        head_size = self.cfg["head_size"]

        x = self.w["token_embedding_table"][token].astype(np.float32).copy()
        self.peaks["residual"] = max(self.peaks["residual"], float(np.max(np.abs(x))))

        for l in range(n_layers):
            xb = rmsnorm_f32(x, self.w["rms_att_weight"][l])
            q = (self.w["wq"][l] @ xb).astype(np.float32)
            k = (self.w["wk"][l] @ xb).astype(np.float32)
            v = (self.w["wv"][l] @ xb).astype(np.float32)

            # RoPE
            for i in range(0, dim, 2):
                head_dim = i % head_size
                freq = 1.0 / (10000.0 ** (head_dim / float(head_size)))
                val = pos * freq
                fcr = math.cos(val)
                fci = math.sin(val)
                q0, q1 = float(q[i]), float(q[i + 1])
                q[i] = np.float32(q0 * fcr - q1 * fci)
                q[i + 1] = np.float32(q0 * fci + q1 * fcr)
                if i < kv_dim:
                    k0, k1 = float(k[i]), float(k[i + 1])
                    k[i] = np.float32(k0 * fcr - k1 * fci)
                    k[i + 1] = np.float32(k0 * fci + k1 * fcr)

            self.peaks["q"] = max(self.peaks["q"], float(np.max(np.abs(q))))
            self.peaks["k"] = max(self.peaks["k"], float(np.max(np.abs(k))))
            self.peaks["v"] = max(self.peaks["v"], float(np.max(np.abs(v))))

            self.key_cache[l, pos] = k
            self.val_cache[l, pos] = v

            xb_att = np.zeros(dim, dtype=np.float32)
            scale = 1.0 / math.sqrt(float(head_size))
            for h in range(n_heads):
                qh = q[h * head_size : (h + 1) * head_size]
                kvh = (h // kv_mul) * head_size
                ks = self.key_cache[l, : pos + 1, kvh : kvh + head_size]
                att = (ks @ qh) * np.float32(scale)
                probs = softmax_f32(att)
                vs = self.val_cache[l, : pos + 1, kvh : kvh + head_size]
                xb_att[h * head_size : (h + 1) * head_size] = (probs @ vs).astype(np.float32)

            xb2 = (self.w["wo"][l] @ xb_att).astype(np.float32)
            x = (x + xb2).astype(np.float32)
            self.peaks["residual"] = max(self.peaks["residual"], float(np.max(np.abs(x))))

            # FFN
            xb = rmsnorm_f32(x, self.w["rms_ffn_weight"][l])
            hb = (self.w["w1"][l] @ xb).astype(np.float32)
            hb2 = (self.w["w3"][l] @ xb).astype(np.float32)
            self.peaks["hb"] = max(self.peaks["hb"], float(np.max(np.abs(hb))))
            self.peaks["hb2"] = max(self.peaks["hb2"], float(np.max(np.abs(hb2))))

            # SwiGLU
            sig = 1.0 / (1.0 + np.exp(-hb.astype(np.float64)))
            hb = (hb.astype(np.float64) * sig * hb2.astype(np.float64)).astype(np.float32)
            xb2 = (self.w["w2"][l] @ hb).astype(np.float32)
            x = (x + xb2).astype(np.float32)
            self.peaks["residual"] = max(self.peaks["residual"], float(np.max(np.abs(x))))

        x = rmsnorm_f32(x, self.w["rms_final_weight"])
        logits = (self.w["token_embedding_table"] @ x).astype(np.float32)
        self.peaks["logits"] = max(self.peaks["logits"], float(np.max(np.abs(logits))))
        return logits


def main() -> int:
    model_path = download_and_verify(MODEL_FILENAME)
    tok_path = download_and_verify(TOKENIZER_FILENAME)
    tok = Tokenizer(tok_path)
    model = FloatTransformer(model_path)

    prompt = "Once upon a time"
    prompt_ids = tok.encode(prompt, bos=True, eos=False)
    print(f"Prompt: {prompt!r} -> IDs {prompt_ids}")

    ids = list(prompt_ids)
    for pos in range(48):
        tid = ids[pos]
        logits = model.forward(tid, pos)
        if pos + 1 >= len(ids):
            nxt = int(np.argmax(logits))
            ids.append(nxt)
    print("Generated:", tok.decode_ids(ids))
    print("Peaks:", {k: round(v, 3) for k, v in model.peaks.items()})
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
