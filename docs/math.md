# Math on a 6502

This document specifies the exact integer forward pass Tokens4NES runs, derives every bound it relies on, and records measured parity and cycle counts alongside their assumptions. Each figure carries one of these tags:

- **[source]** read from a primary source, linked.
- **[measured]** measured directly by committed tooling (`sim65 -c`, `tools/tokens4nes-cli/src/ref_model.rs`, or the headless NES harness) or recorded pre-repo spikes (Appendix B).
- **[derived]** follows from the algebra on this page.
- **[estimate]** arithmetic on stated assumptions, not a measurement.

## 1. The model

`stories260K` from [karpathy/tinyllamas](https://huggingface.co/karpathy/tinyllamas/tree/main/stories260K) (MIT). Header of `stories260K.bin`, read from the file itself **[measured]**:

| field | value |
|---|---|
| dim | 64 |
| hidden_dim (FFN) | 172 |
| n_layers | 5 |
| n_heads | 8 |
| n_kv_heads | 4 (grouped-query attention, 2 query heads per KV head) |
| vocab_size | 512, positive, so the classifier is tied to the token embedding (llama2.c convention, [run.c](https://github.com/karpathy/llama2.c/blob/master/run.c)) |
| seq_len | 512 (capped to 84 in 32 KiB PRG-RAM with 4 KiB work area) |

Training settings in the checkpoint's own readme match (`--dim=64 --n_layers=5 --n_heads=8 --n_kv_heads=4 --vocab_size=512`) **[source]**.

Parameter count **[measured]**: 260,032 total, of which 259,328 are matrix weights (embedding 32,768 plus 5 x 45,312 per layer) and 704 are RMSNorm gains. Head size is 64 / 8 = 8, KV width is 4 x 8 = 32.

### Multiply-accumulates per token **[derived]**

Per layer: `wq` 64x64 = 4,096, `wk` and `wv` 32x64 = 2,048 each, `wo` 4,096, and `w1`, `w3`, `w2` 172x64 = 11,008 each. Total 45,312 per layer, 226,560 for five layers, plus the classifier 512x64 = 32,768:

    MACs_weights = 259,328 per token

Attention at position t (t+1 keys cached, indices 0..t): scores take n_heads x head_size x (t + 1) = 64(t + 1), and the weighted sum of values another 64(t + 1), so 128(t + 1) per layer and

    MACs_attention = 640 (t + 1) per token

At t = 50 the total is 291,968 MACs.

## 2. Number formats

### 2.1 Weights: int8 with one scale per row

For weight row i (one output), with entries w_ij:

    s_i = max_j |w_ij| / 127,    q_ij = round(w_ij / s_i),    q_ij in [-127, 127]

Reconstruction error per entry is at most half a step **[derived]**:

    |w_ij - s_i q_ij| <= s_i / 2

The value -128 is never produced, so negation never overflows.

Measured over all 36 matrices of the checkpoint (the tied embedding counted once) **[measured]**: relative Frobenius error `||W - W_hat|| / ||W||` has mean 0.61% and maximum 0.71% with per-row scales; with one scale per 32 inputs (GGUF Q8_0) it is 0.53% mean, 0.62% max.

**Why per-row and not per-32.** A per-32 group needs a rescale multiply every 32 MACs (about 10% extra work on a CPU without a multiplier) and a 6% scale table overhead. A per-row scale needs one rescale per output row. Per-row is the baseline; per-32 is the documented fallback if T3 misses its gate.

**Scale encoding.** `s_i` is stored as block floating point: an unsigned 8-bit mantissa `m_i in [128, 255]` (or `0` for an all-zero row) and a signed 8-bit right-shift exponent `e_i`, representing `s_i ~= m_i * 2^(-e_i)`. Relative representation error is at most `1/256` **[derived]** (half a step of `1/128` relative to `m >= 128`).

ROM size with per-row scales **[measured]**: 266,352 bytes of int8 weights and 2-byte scales, plus 1,408 bytes of norm gains, plus ~7,024 bytes of precomputed 16-bit row sums `sum_j(w'_ij)` for the MMC5 offset-binary correction (total ~274,784 bytes). Fits easily in 18 of the 30 switchable 16 KiB PRG-ROM banks on a 512 KiB cartridge.

### 2.2 Activations: int8 with one scale per vector

Each vector entering a matrix multiply (normalized hidden state, attention output, gated FFN activation) is quantized dynamically:

1. Compute `max_abs = max_j |v_j|` (in the current fixed-point Q format).
2. If `max_abs == 0`, output all zeros and scale `(m=0, e=0)`.
3. Otherwise normalize `max_abs` to determine a block-float scale `t = m_x * 2^(-e_x)` and set `q_j = clamp(round(v_j / t), -127, 127)`, rounding once, ties away from zero.

**Scale.** Shift `max_abs` by `sh` so that `nm = max_abs >> sh` (or `max_abs << -sh`) lies in [128, 255]. Since `max_abs <= 32,768`, `sh` is in -7..8. The mantissa comes from the 128-entry table `m_x = clamp(round(32,768 / r), 128, 255)` with `r = round(32,512 / nm)`, and `e_x = Q + 7 - sh` for input format Q (11 or 9). In real units `t = m_x * 2^(sh - Q - 7)`.

**Rounding.** For an element `v` (an integer in format Q) with `a = |v|` **[derived]**:

    v / t = a * 2^(7 - sh) / m_x
    q     = sign(v) * min(127, floor((a * 2^(8 - sh) + m_x) / (2 m_x)))

This is exactly `round(v / t)` with ties away from zero: the numerator `a * 2^(8 - sh)` is an integer because `sh <= 8`. `max_abs < 256 * 2^sh` gives `w = a * 2^(8 - sh) < 2^16`. The cart forms `Z = floor((w + m_x) / 2) < 2^16` (17-bit add, one rotate), and `floor(Z / m_x)` equals the line above. It divides with a restoring division: the first quotient bit tests `Z >= 128 m_x` (equivalently `2 Z_hi + bit 7 of Z_lo >= m_x`, which also catches `Z_hi >= m_x`) and clamps to 127, and seven more unrolled steps give the quotient bits 6..0. There is no reciprocal and no second rounding. `quantize_vec_i16` on the host computes the same integer formula, and T0 compares the cart against an independent exact rational evaluation of `round(v / t)` from the emitted `(m_x, e_x)` (`tokens4nes-cli t0`, every block shift, every rounding boundary and tie, clamps and both signs), and `cargo test` checks the host formula against the same rule for every block maximum 1..32,768 and every magnitude up to it.

**Bounds [derived].** An element that does not clamp has `|v - q t| <= t / 2`, ties included. The block maximum maps to `max_abs / t` in [126.3, 128.502) over the 128 table entries, so `t <= max_abs / 126.3`. For 81 of the 128 mantissas the top of that range exceeds 127.5, so elements with `|v| / t >= 127.5` clamp to 127 with `|v - 127 t| < 1.51 t`; these lie within 1.6% of `max_abs`.

**Table adjustment evaluated, not adopted [measured].** Within one table entry `max_abs` spans `[nm 2^sh, (nm + 1) 2^sh)` when `sh > 0`, so no element clamps when `m_x >= (nm + 1) * 128 / 127.5`. The candidate table `m_x = min(255, ceil((nm + 1) * 256 / 255))` meets this for `nm <= 253` but not for `nm` = 254 and 255, where an 8-bit mantissa cannot reach the required 256.0 and 257.0: `nm = 255` still maps the block maximum up to 128.502 steps, so the worst clamp error stays just under 1.51 t, now for 2 of the 128 entries instead of 81. The larger mantissas make every other step up to 0.8% coarser (the block maximum falls to between 126.0 and 127.5 steps). On the 300-story set (`tokens4nes-cli eval-ablation`, 66,296 positions) the full cart rule measured top-1 96.1461% (95.98 to 96.31) against 96.0058% (95.85 to 96.16) for the shipped table, KL 0.006413 against 0.006405 nats, and integer BPB 0.822536 against 0.822662. The W A row with the cart quantizer moved from 96.7630% to 96.7811% top-1 and from 0.004464 to 0.004359 nats, with BPB 0.821198 against 0.820825. Every difference is inside the story-bootstrap intervals, and the 1.51 t bound remains, so the shipped table is unchanged. Removing the clamp entirely needs a format change (a ninth mantissa bit, or one more shift for `nm >= 253`), not a table change.

Until Wave 80 the cart rounded twice: it first rounded `v` to the 8-bit normalized grid (`vn = round(v / 2^sh)`), then multiplied by the reciprocal `r` and rounded again (`q = round(vn * r / 256)`). Since `r / 256` is not exactly `128 / m_x`, an element could land up to about one step from its value instead of half a step. The measured cost of that rule and the gain from rounding once are in [harness-and-evals.md](harness-and-evals.md#where-the-300-story-gap-comes-from).

### 2.3 Accumulators: 24-bit signed (and unsigned biased)

A dot product of length `n` between int8 weights and int8 activations satisfies **[derived]**:

    |S| <= n * 127 * 127 = 16,129 * n

For the longest dot product (FFN down-projection `w2`, `n = 172`):

    |S| <= 2,774,188 < 2^23 - 1 = 8,388,607

so a 24-bit signed two's complement accumulator never overflows (3.0x headroom).

For the biased unsigned quarter-squares kernel (section 3.1), each MAC adds `x_j * w_ij + 16384 in [255, 32513]`. Over `n = 172` columns:

    S_biased <= 172 * 32,513 = 5,592,236 < 2^24 - 1 = 16,777,215

so an unsigned 24-bit accumulator also never overflows (3.0x headroom).

For the MMC5 sign-split zero-skipping accumulator (section 3.2), `x_j in [-127, 127]` and `w'_ij in [1, 255]`:

    |S_mmc5| <= 172 * 127 * 255 = 5,570,220 < 2^23 - 1 = 8,388,607

so a signed 24-bit two's complement accumulator fits cleanly without overflow (1.5x headroom), and the scalar correction `128 * sum_j x_j` has `|sum_j x_j| <= 172 * 127 = 21,844 < 32,767` (signed 16-bit) and `|128 * sum_j x_j| <= 2,796,032 < 2^23 - 1` (signed 24-bit).

For the attention value weighted sum over at most 84 cached positions with uint8 probabilities `p_k in [0, 255]` (`sum p_k <= 255` or `256`) and int8 values `v_k in [-127, 127]`:

    |S_att| <= 256 * 127 = 32,512 (fits even 16-bit signed; 24-bit gives huge margin)

### 2.4 Residual stream: 16-bit fixed point (Q5.10 / Q4.11)

The largest residual magnitude observed over 48 greedy positions in the pre-repo spike was 8.76 **[measured]**. Signed Q4.11 gives range `[-16, +16 - 2^-11]` (step `1/2048`), while signed Q5.10 gives range `[-32, +32 - 2^-10]` (step `1/1024`). Stage 3 measures exact peak magnitudes and runs a mandatory **residual saturation counter** across the full multi-prompt receipt corpus: the counter must read **0** on every receipt prompt, and the format is locked to whichever gives zero saturation with best T3 KL divergence.

### 2.5 Rescaling a 24-bit dot product to Q-format

Given a signed 24-bit dot product `acc = sum_j qx_j * qw_ij`, activation scale `s_x = m_x * 2^(-e_x)` and weight row scale `s_w = m_w * 2^(-e_w)`:

1. Compute combined 16-bit mantissa `M = m_x * m_w` (`16,384 <= M <= 65,025`), taking its top 8 bits `m_comb = (M + 128) >> 8` (in `[64, 254]`) and combined shift `e_comb = e_x + e_w - 8`.
2. Multiply `|acc|` (24-bit) by `m_comb` (8-bit) into a 32-bit unsigned product (three 8x8 quarter-square products from the fixed-bank table on SXROM, or three MMC5 `$5205/$5206` products, once per output row, not per MAC). `m_comb` itself is one 8x8 product per row (section 2.6).
3. Shift right by `e_comb - Q_bits` with round half up on the magnitude, restore the sign, and clamp to int16 (incrementing the saturation counter if clamping ever triggers). Section 2.6 gives the exact contract and how the cartridge evaluates it.

### 2.6 Per-row requantization on the 6502 (rounding shift and helper multiplies)

Every int16 requantization on the cartridge (`matvec_rescale_rows`, RMSNorm, SiLU gate, RoPE, attention scores and value sums, embedding) ends in `rshift32_round_u_to_i16` (`src/kernels/math_util.inc`). Its contract is unchanged by the Wave 76 rewrite and is checked by T0 against a host model of the previous routine **[measured]**. For magnitude `x` (32-bit), sign flag and signed 8-bit shift `s`:

    s > 0:  v = floor(x / 2^s) + bit_{s-1}(x)    (round half up; bits past 31 read as 0, so s >= 33 gives 0)
    s = 0:  v = x
    s < 0:  v = (x * 2^-s) mod 2^32              (wraps; stock shifts never reach this)
    result = +min(v, 32767) or -min(v, 32768), carry set when clamped

`v` never overflows 32 bits for s > 0 because floor(x / 2) + 1 <= 2^31 **[derived]**. The routine now evaluates it in byte steps **[derived]**:

- For s = 1..32 write s = 8k + s' with s' in 1..8. Dropping k whole bytes is exact: floor(x / 2^s) = floor(floor(x / 2^8k) / 2^s') and bit s-1 of x is bit s'-1 of y = floor(x / 2^8k). Only 24 bits of y are kept. For k >= 1 the dropped-in top byte is zero. For k = 0 a nonzero byte 3 means x >= 2^24, so v >= floor(2^24 / 2^8) = 2^16 > 32768 and the result clamps on either sign without shifting.
- s' = 1..7: shift y right s' times and add the last bit shifted out (17 cycles per bit). s' = 8: v = floor(y / 2^8) + bit 7 of the low byte, a byte move with no shifting.
- After rounding v < 2^24, so the clamp test reads one high byte plus the int16 bound.

The SXROM build has no multiplier, so `mul8x8_u`, `mul24x8_u` and `mul16x16_u` now use the fixed-bank quarter-square table `QSQ_P[k] = floor((k - 256)^2 / 4)` (section 3.1) through one shared core. With f(n) = floor(n^2 / 4) and unsigned bytes m, b **[derived]**:

    m * b = f(m + b) - f(|m - b|)          (m + b and m - b have equal parity)
    f(n)       = QSQ_P[256 + n]            for n = 0..255
    f(256 + j) = QSQ_P[j] + 256 j          for j = 0..254, since (256 + j)^2 - (256 - j)^2 = 1024 j
    f(|m - b|) = QSQ_P[256 + (m - b)]      the borrow of m - b selects the table page

Every lookup index stays in 0..511 and f(m + b) <= f(510) = 65,025, so the high-byte correction `+ j` cannot carry out of 16 bits **[derived]**. `mul24x8_u` sums three such products (skipping the top one when that operand byte is zero) and `mul16x16_u` four. The MMC5 build keeps its `$5205/$5206` multiplier for `mul8x8_u` and `mul24x8_u`, and `mul16x16_u` now also uses it (four hardware products instead of 16 shift-add steps). All three keep their register contracts: operands are preserved, and `mul8x8_u` and `mul16x16_u` preserve Y. SXROM uses `ZP_B3` (otherwise unused) as the product's low byte.

Two callers were tightened without changing a value:

- `matvec_rescale_rows` computes `m_comb = hi + (lo >= 128)` straight from the 8x8 product (`(M + 128) >> 8` with M <= 65,025, so m_comb <= 255), and adds e_w to a once-per-call `e_x - 8 - out_q`. The sum is the same modulo 256 as before.
- `quantize_vec_i16` (activation requantization) shifted |v| by its block shift sh and multiplied by the reciprocal with one 8x8 product when |vn| < 256. Wave 80 replaced that double rounding with one exact rounding by restoring division (section 2.2); its measured cost follows the paragraph below.

Cycle costs, including JSR and RTS, for one positive magnitude without clamping per column, measured in `sim65 -c` on the SXROM code path (the rounding shift is the same code on both mappers) **[measured, T0 exact]**. Other operands move both rows by a few cycles, mostly through the rounding carry:

| shift s | 0 | 1 | 2 | 4 | 8 | 10 | 12 | 14 | 16 | 20 | 24 | 32 | 40 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| before (25 cycles per bit) | 39 | 71 | 96 | 146 | 246 | 303 | 346 | 396 | 446 | 546 | 646 | 846 | 1,046 |
| after | 45 | 74 | 89 | 123 | 81 | 111 | 138 | 172 | 96 | 142 | 100 | 102 | 48 |

| SXROM helper (one operand sample, sim65) | before | after |
|---|---:|---:|
| `mul8x8_u` | 214 | 102 |
| `mul24x8_u` (all three bytes nonzero) | 434 | 275 |
| `mul16x16_u` | 837 | 390 |

In the full stock ROMs over 80 greedy tokens (Rust NES 2.0 emulator profiler, T2 80/80 exact on both mappers) **[measured]**: the rounding shift falls from 292.9 to 128.2 cycles per call (9,761 calls per token on both mappers), `matvec_rescale_rows` from 1,101.9 to 521.1 cycles per row on SXROM and from 613.9 to 375.2 on MMC5 **[fit]**, SXROM `mul24x8_u` from 405.7 to 183.0, SXROM `mul8x8_u` from 202.2 to 92.9 and `mul16x16_u` from 782.5 to 350.6 (SXROM) and 767.5 to 124.0 (MMC5). The mean token over t = 1..80 falls from 38.14M to 29.89M cycles on SXROM (-21.6%) and from 25.46M to 21.85M on MMC5 (-14.2%), with identical tokens and CRC. Per-routine tables are in [cost-model.md](cost-model.md#before-and-after-the-wave-76-per-row-kernels).

**Wave 80 single-rounding quantizer [measured, T2 80/80 exact on both mappers].** Same profiler and prompt, 80 tokens, 36 `quantize_vec_i16` calls and 4,088 quantized elements per token. One element now costs the same code on both mappers because the division needs no multiplier: 246.7 inclusive cycles per element on average (SXROM before 247.3, MMC5 before 211.1, where the old reciprocal used the `$5205/$5206` product). Per token the quantizer takes 1.009M cycles on both mappers, against 1.011M (SXROM) and 0.863M (MMC5) before: -0.2% of quantizer time on SXROM, and +0.146M cycles, about +0.7% of a 21.9M-cycle token, on MMC5. The generated tokens differ from the Wave 76 run because the arithmetic changed, so whole-token totals also move with the zero-column count: the mean over t = 1..80 is 29.76M cycles on SXROM (was 29.89M) and 21.92M on MMC5 (was 21.85M).

## 3. Multiplication without a multiply instruction

### 3.1 Optimized Quarter Squares (Even-Symmetry + Biased Unsigned Accumulation)

For integers `x, w in [-127, 127]` **[derived]**:

    x * w = floor((x + w)^2 / 4) - floor((x - w)^2 / 4)

Proof: `(x + w)^2 - (x - w)^2 = 4xw`. Because `x + w` and `x - w` have the same parity, their squares are congruent mod 4, so the fractional parts dropped by both floors cancel identically.

**Two key 6502 optimizations over the baseline Appendix A kernel:**

1. **Even-symmetry index sharing (eliminates `tya / eor #$ff / tay`, saving 6 cycles/MAC):**
   Store weights in ROM as offset-binary `w' = w + 128 in [1, 255]`, and let `x' = x + 128 in [1, 255]`.
   Define the quarter-square table `sq[k] = floor((k - 256)^2 / 4)` for `k in [0, 511]`.
   - Sum term: set pointer `plo/phi = &sq[x']`. Indexing with `Y = w'` reads `sq[x' + w'] = floor((x + w)^2 / 4)`.
   - Difference term: because `(-u)^2 = u^2`, `floor((x - w)^2 / 4) = floor((w - x)^2 / 4) = floor((w' - x')^2 / 4)`. Set pointer `mlo/mhi = &sq[256 - x']` (since `256 - x' in [1, 255]`). Indexing with the **exact same `Y = w'`** reads `sq[(256 - x') + w'] = floor((w' - x')^2 / 4) = floor((x - w)^2 / 4)`!
   Index bounds: both `x' + w'` and `(256 - x') + w'` lie in `[2, 510]`, strictly inside `[0, 511]`.

2. **Biased unsigned accumulation (eliminates signed branch `bmi neg` per MAC):**
   Store the sum table biased by `+16384`: `sq_b[k] = floor((k - 256)^2 / 4) + 16384 in [16384, 32513]`.
   Then for every `x, w in [-127, 127]`:

       diff = sq_b[x' + w'] - sq[256 - x' + w'] = x * w + 16384  in [255, 32513]

   `diff` is **strictly positive and fits unsigned 16-bit**, so the subtraction never borrows and the 24-bit accumulation is purely unsigned (`bcc @skip; inc acc2,x`, firing on only ~25% of MACs). Once after all `n_nonzero` columns finish, subtract `16384 * n_nonzero` from each output accumulator!

3. **Zero-column skipping:**
   Matrix-vector multiplication walks column-major (`j = 0 .. n_in - 1`). Whenever `x_q[j] == 0`, the entire column is skipped in 5 cycles (0 cycles per MAC for zero activations, and `n_nonzero` is not incremented).

4. **Self-modified `abs,Y` quarter-square reads (saves 4.0 cycles/MAC):**
   Because the four 512-byte quarter-square tables (`QSQ_B_LO/HI`, `QSQ_P_LO/HI`) are 256-byte page aligned, their high bytes are fixed at stub init. Once per nonzero column, `matvec_qsq_accum_strided` patches the 8 low-byte operands (`x'` and `256 - x'`) directly into the 87-byte 2x-unrolled RAM stub (`RAM_MATVEC_STUB` at `$0790`), turning four 5-to-6-cycle `(zp),y` reads into four 4-to-5-cycle `abs,y` reads.

### 3.2 The MMC5 hardware multiplier (sign-split zero-skipping + scalar correction)

The MMC5 provides a combinational unsigned 8x8 -> 16-bit multiplier at `$5205/$5206` ([nesdev MMC5](https://www.nesdev.org/wiki/MMC5)) **[source]**. Storing weights as offset-binary `w'_ij = w_ij + 128 in [1, 255]`, `src/kernels/matvec_mmc5.inc` uses the exact sign-split identity **[derived]**:

    sum_j x_j * (w'_ij - 128)
      = sum_{x_j > 0} x_j * w'_ij - sum_{x_j < 0} |x_j| * w'_ij - 128 * sum_j x_j

- **Zero-column skipping:** `x_j == 0` skips the entire column in 0 MAC cycles.
- **Dual RAM-resident 2x-unrolled stubs:** positive columns dispatch to `RAM_MATVEC_STUB` (`$0790`, 67 B, add) and negative columns dispatch to `RAM_MMC5_SUB_STUB` (`$05B0`, 67 B, safely above `RAM_ACC2 + 172 = $05AC`, subtract), writing `$5205` once per nonzero column.
- **Row-sum-free scalar correction:** `128 * sum_j x_j` is a single signed 24-bit scalar shared by every output row, eliminating per-row ROM `row_sums` indirect reads and 17-bit shifts.

### 3.3 Prefill LM-head skipping (`ZP_SKIP_LOGITS`)

During multi-token prompt prefill (`pos + 1 < prompt_len`), downstream callers discard classifier logits and only consume the 5-layer KV cache. Setting `ZP_SKIP_LOGITS = 1` exits `forward_pass` immediately after Layer 4 KV-cache update and T1 diagnostic dump, skipping Final RMSNorm and the 512x64 tied classifier (`32,768` MACs, ~7.5% of steady-state cycles and ~12-14% of prompt prefill time) with bit-identical KV state, T1 dumps, and T2 receipts.

### 3.4 Cost per MAC

| path | cycles per MAC | tag |
|---|---:|---|
| Quarter squares, baseline Appendix A (no unrolling, `eor #$ff`, sign-extension branch) | **103.8** | [measured] pre-repo spike in sim65 |
| Quarter squares, even-symmetry + biased unsigned, 2x unrolled `(zp),y` RAM stub | **68.45** | [measured] in `sim65 -c`, T0 exact on 172/172 outputs |
| Quarter squares, even-symmetry + biased unsigned, 2x unrolled self-mod `abs,y` RAM stub (`src/kernels/matvec_qsq.inc`) | **64.45** | [measured] in `sim65 -c`, T0 exact on 172/172 outputs |
| Full-ROM SXROM (Mapper 1) end-to-end incl. NMI + norms + attention + prefill skip | **12.94 s** TTFT / **13.71 s/tok** (8-tok `bos_only`) / **16.27 s/tok** (70-tok, 0.0615 tok/s) | [measured, Rust NES 2.0 emu, Wave 80 single-rounding quantizer], T1+T2 PASS, 70/70 T2 exact (CRC `0xAF30`) |
| Full-ROM EWROM (MMC5 sign-split `$5205/$5206`) end-to-end incl. NMI + norms + attention + prefill skip | **9.48 s** TTFT / **10.04 s/tok** (8-tok `bos_only`) / **11.98 s/tok** (70-tok, 0.0835 tok/s) | [measured, Rust NES 2.0 emu, Wave 80 single-rounding quantizer], T1+T2 PASS, 70/70 T2 exact (CRC `0xAF30`) (**1.36x** over SXROM) |

## 4. Nonlinearities and tables

All tables are generated deterministically by `tokens4nes-cli convert` (`tools/tokens4nes-cli/src/convert.rs`) from closed-form functions and checksummed with CRC-16/CCITT.

- **RMSNorm.** For all-zero Q11 input, return zero bytes and scale. Otherwise choose a common binary shift from the largest absolute component. Round signed values to nearest (ties away from zero), and clamp to signed bytes in `[-127,127]`. Accumulate their squared magnitudes in 24 bits, with `ss <= 64 * 127^2 = 1,032,256`.
  - Shift the sum by powers of four to obtain a mantissa M in [256,1023] and exponent k. Right shifts discard low bits, so M approximates ss / 4^k. Look up r = round(32768 / sqrt(M)). LUT rounding contributes at most half an integer unit.
  - The Q11 normalized component is round(u * r / 2^(k+1)). The dimension factor sqrt(64) = 8 is folded into the shift because 32768 / 2 = 8 * 2048. Multiply by signed Q11 gain, round after division by 2048, clamp to int16, then requantize the vector to a common block scale. The float oracle separately computes the mean square and adds 1e-5. Integer arithmetic uses the zero guard.
  - For one Q11 ulp among 64 components with unit gain, exact epsilon-free normalization gives magnitude 8. Float with epsilon gives approximately 0.1544. Across 2,640 checkpoint normalization calls (five stock presets, 48 positions each) mean square ranged from 0.03268 to 5.46972. Maximum component differences in real activation units were 0.000756 from epsilon, 0.15819 from signed-byte input rounding, 0.01897 from the sum mantissa, 0.005767 from reciprocal LUT rounding, 0.001080 from normalized Q11 rounding, 1.23228 from gain rounding and clipping, and 0.15088 from output block quantization. These are observed maxima at individual stages with the Wave 80 single-rounding quantizer, printed as the first line of `tokens4nes-cli eval`. The activations differ from the earlier two-rounding run (0.03360 to 5.36204; 0.000622, 0.14934, 0.01814, 0.005982, 0.001081, 1.38786 and 0.11866), so the stages are not a like-for-like comparison of the quantizers. [Measurement recipe and observations](https://github.com/pueo-labs/Tokens4NES/issues/60#issuecomment-7595127323)
- **RoPE:**
  - `cos` and `sin` for 4 frequency pairs per head (`p = 0..3`, `theta_p = 10000^(-2p/8)`) and positions `pos = 0..83` (allocated up to `0..127`), stored as signed Q1.14 (int16, `1.0 = 16384`), 2 KiB total.
  - Applied to all 8 query heads and 4 KV heads: `(q0', q1') = (q0*c - q1*s, q0*s + q1*c) >> 14` with round-to-nearest.
- **Attention & Softmax:**
  - Head size `d = 8`, so `1 / sqrt(8) = 0.35355339...` is folded directly into the Q-K score scale factor.
  - For each query head `h` (mapped to KV head `h >> 1`), compute score `att[t] = (q_h . k_{kv,t}) / sqrt(8)` in fixed-point **Q6** (units of `1/64` nat, signed 16-bit).
  - Compute delta = max(score) - score using the full difference of signed Q6 scores. For delta >= 768, weight is zero. For smaller delta, weight is round(65535 * exp(-delta/64)). Table rounding can itself yield zero.
  - Sum weights in 24 bits (Z <= 84 * 65535 = 5,504,940). Each probability byte is floor((255*w + floor(Z/2))/Z). Independent rounding gives [128,128] for two tied scores and 84 copies of 3 for 84 tied scores. These masses sum to 256 and 252 respectively.
  - Align each value block to the minimum nonzero value exponent. For exponent difference d < 16 the multiplier is round(p * value_mantissa / 2^(d+8)). Larger differences contribute zero. Accumulate signed value bytes against these multipliers, then rescale to Q11.
  - Half a Q6 step bounds final rounding of an in-range score. Attention support can shrink at both LUT and byte-probability stages. Unsmoothed KL(float attention || normalized byte attention) is infinite when a positive float probability maps to zero. The finite T3 KL elsewhere compares vocabulary logits after softmax.
- **SiLU & SwiGLU:**
  - FFN gate `hb[0..171]` (`w1 * x`) has one dynamic block-float scale; `silu(z) = z / (1 + exp(-z))` is looked up in an 8-exponent x 256-entry signed int8/int16 table (2 KiB) covering the dynamic range of `hb` (`[-16, +16]`).
  - Elementwise multiply `silu(hb[i]) * hb2[i]` (`w3 * x`), then quantize to int8 for `w2`.
- **Decoding (Greedy + Modern Deterministic Sampling):**
  - **Greedy (T2 default):** exact signed 16-bit argmax over the 512 classifier logits (tie-break: lowest token ID).
  - **Repetition penalty (optional):** for each token ID in the recent history window, divide positive logits by penalty factor (e.g. `1.2x` via `* 213 >> 8`) or multiply negative logits by `1.2x` (`* 307 >> 8`).
  - **Top-K + Temperature sampling (optional):** find top `K` logits (`K in {4, 8, 16}`), scale differences by inverse temperature `1/T` into `1/64` nat units, reuse the exact same `exp(-k/64)` softmax table, and draw from the cumulative distribution using a 16-bit Galois LFSR (`poly = $B400`, printed as 4 hex digits on screen).
- **Receipt Checksum (CRC-16/CCITT):**
  - Polynomial `$1021`, initial value `$FFFF`, updated with each emitted token ID as 2 bytes (low byte, then high byte). Displayed live on screen and checked identically by `tools/tokens4nes-cli/src/ref_model.rs`.
  - **Implementation:** `src/kernels/crc16.inc` updates one byte at a time without lookup tables. With `t = CRC_HI xor byte` and `x = t xor (t >> 4)`, the new high byte is `CRC_LO xor ((x << 4) and $FF) xor (x >> 3)` and the new low byte is `((x << 5) and $FF) xor x`. This is the 16-bit identity `CRC' = (CRC << 8) xor (x << 12) xor (x << 5) xor x` for polynomial `$1021`. All intermediates are bytes, so there is no overflow case. One call costs 73 cycles including JSR and RTS. The inlined page loop used by the cold-boot check costs 71 cycles per byte. Checking Banks 19 and 20 (32 KiB) takes about 2.33 M cycles, and the first visible title frame moved from frame 190 to frame 90 in the Rust NES emulator. T0 compares both entry points with the bitwise host CRC over 1 KiB of seeded bytes that include `$00`, `$FF`, `$80` and `$01`.

## 5. Memory map summary

See [architecture.md](architecture.md) sections 2 and 3 for the complete bank-by-bank PRG-ROM and PRG-RAM layout. Key capacities:

- PRG-ROM used: ~296 KiB of 512 KiB (weights + scales + row sums + LUTs + tokenizer + mirrored fixed banks).
- PRG-RAM used: 4 KiB work area + 28,560 B KV cache (`84 positions * 340 B/pos`) = 32,656 B of 32,768 B (32 KiB).

## 6. Speed estimate

Assumptions, all **[estimate]** until replaced by Stage 2 / Stage 4 / Stage 5 measurements:

- CPU clock: `1,789,773 Hz` NTSC **[source]** ([nesdev CPU](https://www.nesdev.org/wiki/CPU)).
- Frame: `29,780.5` CPU cycles; NMI UI update planned at `<= 2,200` cycles/frame, leaving `92.6%` CPU for inference. The enforced limit is the `2,273`-cycle NTSC vblank; the measured stock peak in the 70-token run is `2,211` on SXROM and `2,210` on MMC5 ([eval receipt](eval-receipts.json)), above the planning figure and 62 cycles inside the hard limit.
- Non-MAC overhead (norms, softmax, RoPE, rescales, bank switches): ~15% on top of MAC cycles. Measured since (T2 80/80 on both mappers, [cost-model.md](cost-model.md)): non-MAC work is 76% on top of inner MAC cycles at t = 1 on SXROM and 74% on MMC5, rising to 116% and 109% at t = 24, so the table below understates seconds per token.

    seconds per token = MACs(t) * cycles_per_MAC * 1.15 / (1,789,773 * 0.926)

| cycles per MAC | t = 1 | t = 50 | t = 83 |
|---|---:|---:|---:|
| 103.8 (baseline spike) | 18.7 s | 21.0 s | 22.5 s |
| 62 (optimized even-symmetry biased QSQ, estimate) | 11.2 s | 12.6 s | 13.5 s |
| 46 (MMC5 hardware multiplier, estimate) | 8.3 s | 9.3 s | 10.0 s |

## 7. Error budget and T3 fidelity receipts

Error enters at five places: weight rounding (2.1), block-float scale encoding (2.1), activation rounding (2.2), LUT approximations (4), and residual quantization (2.4). Accumulation is exact (2.3).

### Pre-repository float-simulated spike **[measured]**

| layout | top-1 agreement (teacher forced) | KL mean | KL max | free-running greedy match |
|---|---|---:|---:|---|
| weights per row, activations per vector | 48 / 48 | 0.0020 | 0.020 | 48 of 48 tokens identical |
| weights per 32, activations per 32 | 48 / 48 | 0.0009 | 0.0056 | 48 of 48 tokens identical |

### Measured T3 Results (full integer reference vs llama2.c float reference) **[measured]**

Run via `cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- t3` over all 5 receipt prompts (240 teacher-forced positions):

| metric | declared gate | measured result | status |
|---|---|---|---|
| Residual saturation count (Q4.11) | `0` | **0** over every teacher-forced and free-running position of all 5 prompts (peak residual `10.4590` vs `16.0` max; `9.4805` before Wave 80) | PASS |
| Other saturation count outside the RMSNorm output clamp (Q6.9 Q/K/logits, SwiGLU, RoPE, attention, rescale) | `0` | **0** (peak Q/K after RoPE `34.2891` vs `64.0` max; `32.5469` before Wave 80) | PASS |
| RMSNorm output clamp (int16 Q11 after the gain, section 4) | recorded | **12** clamps over all 5 prompts, counted by the cart's other-saturation counter as well | recorded |
| Teacher-forced top-1 agreement | `>= 92.0%` | **235 / 240 (97.92%)**, 95% prompt bootstrap 95.83% to 99.58%, Wilson interval 95.22% to 99.11% (232 / 240, 96.67% before Wave 80) | PASS |
| Mean KL divergence | `<= 0.050` nats | **0.003737** nats, prompt bootstrap 0.003143 to 0.004382 (0.004820 before Wave 80) | PASS |
| Max KL divergence | `<= 0.500` nats | **0.030759** nats (0.039468 before Wave 80) | PASS |
| Max logit difference | recorded | **1.5804** (1.4799 before Wave 80) | recorded |
| Free-running greedy exact prefix match (`one_day`) | recorded | **20 / 43 tokens identical** (43 / 43 before Wave 80; `bos_only` 48 / 48, `once_upon` 44 / 44, `lily_had` 44 / 45, `tim_went` 15 / 43) | recorded |

### Measured T1 + T2 Dual-Mapper ROM Receipts **[measured, headless NES-2.0 harness]**

Run via `cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- t1t2` on compiled `tokens4nes_sxrom.nes` (Mapper 1) and `tokens4nes_mmc5.nes` (Mapper 5):

| suite | mapper | T1 layer parity | T2 token + CRC-16 parity | cold-boot self-test | avg cycles/tok | avg sec/tok (NTSC) |
|---|---|---|---|---|---:|---:|
| 5 presets x 8 tokens | SXROM (MMC1) | 285/285 layers exact | 40/40 tokens exact | PASS | ~34.36M | 19.20 s |
| 5 presets x 8 tokens | EWROM (MMC5) | 285/285 layers exact | 40/40 tokens exact | PASS | ~25.20M | 14.08 s |
| Long context 65 tokens (all 4 PRG-RAM banks 0..3, `bos_only`) | SXROM (MMC1) | 325/325 layers exact | 65/65 tokens exact (`0x2D63`) | PASS | 39.56M | 22.10 s |
| Long context 65 tokens (all 4 PRG-RAM banks 0..3, `bos_only`) | EWROM (MMC5) | 325/325 layers exact | 65/65 tokens exact (`0x2D63`) | PASS | 27.47M | 15.35 s |

The five-preset means come from the [stock CI run](https://github.com/pueo-labs/Tokens4NES/actions/runs/51876357887/job/160385113399). Approximate cycles use rounded seconds times 1,789,773 Hz. Long-context figures are a separate run.

Real-hardware Stage 6 receipts will be added in a separate section once run on a physical NES or Famicom console.

## Appendix A: baseline measured kernel

ca65 source of the unoptimized baseline kernel timed at 103.8 cycles/MAC in the pre-repo spike (kept for historical comparison against the Wave 3 optimized kernels in `src/kernels/`):

```asm
_kern:  ldx #0
loop:   ldy _wcol,x      ; w' offset binary
        lda (plo),y      ; sq_lo[x' + w']
        sta t0
        lda (phi),y      ; sq_hi[x' + w']
        pha
        tya
        eor #$ff         ; 255 - w'
        tay
        lda t0
        sec
        sbc (mlo),y      ; - sq_lo[x' - w' + 256]
        sta t0
        pla
        sbc (mhi),y      ; A:t0 = signed 16-bit product
        tay
        lda t0
        clc
        adc _acc0,x
        sta _acc0,x
        tya
        adc _acc1,x
        sta _acc1,x
        tya
        bmi neg
        lda _acc2,x
        adc #0
        sta _acc2,x
        inx
        cpx _nout
        bne loop
        rts
neg:    lda _acc2,x
        adc #$ff
        sta _acc2,x
        inx
        cpx _nout
        bne loop
        rts
```

## Appendix B: pre-repository spikes

Run on Dec 7, 2026 (PT) outside this repository:
1. Header, parameter count, MAC count, quantization error, and float-simulated pipeline over `stories260K.bin` (SHA-256 `b0a507e7ad0f626624f17112325e66691f9076d622e1d3274d103d00299f2696`).
2. Cycle count of Appendix A using `cl65 -t sim6502` + `sim65 -c` (cc65 V2.19): `(4,298,136 - 2,512,851) / 17,200 = 103.8` cycles/MAC.

### Pad tokenizer

The host converter indexes the 512-entry vocabulary by byte and by legal adjacent-token pair in PRG-ROM bank 22. The 6502 performs the merges. It compares unsigned 16-bit score ranks, keeping the leftmost pair on tied scores. Ranking preserves the tokenizer's priority order without floating-point operations on the cartridge. The index bounds each access to a 16 KiB switchable bank. Input contains up to 30 typed ASCII bytes plus a leading space. The output holds BOS and at most 19 merged tokens. The stock editor limits the draft to 15 characters. Studio splits its input allowance between a 15-character system prompt and a 15-character user draft.

The stock terminal and Studio cold-boot checks cover the used Bank 22 index bytes. A changed merge pointer must produce self-test status 2. On that path the encoder emits only BOS without dereferencing the index.

### Wave 40 exact kernels and optional decoding

The probability divider accepts a nonzero 24-bit weight sum Z no larger than 84*65535 and a 16-bit w no larger than Z. Its numerator N = 255w + floor(Z/2) can need 25 bits. N < 256Z implies that N >> 8 is already a valid initial remainder. Shift the low eight numerator bits into that remainder, subtract Z when it fits and set the resulting quotient bit. Each shifted remainder is below 2Z, which fits in 24 bits. The early zero test is N < Z. Equality rounds up to one. T0 compares 512 assembled divisions to unsigned Rust division, including the high numerator carry and both sides of the half-unit boundary.

RoPE forms one common product per pair. For equal signs use t = c(a-b), x = t+(c-s)b and y = (s+c)a-t. For opposite signs use t = c(a+b), x = t-(c+s)b and y = (s-c)a+t. The selected input sum or difference fits in signed 16 bits even at -32768. All packed c+s and c-s magnitudes are at most 23171. Keep products and their sums signed 32-bit, round once by 14 bits and reuse the existing saturation counter. Position zero is the identity. The current implementation reuses six accumulator bytes, including two more than the four-product version.

Stock DRY uses one penalty per continuation ID. Compare the current suffix with earlier non-overlapping matches in at most 84 prompt and generated tokens. A longest match of length 2, 3, 4, 5 or 6+ costs 420, 840, 1680, 3360 or 6720 Q9 units. Clamp the signed logit at -32768. The 512 penalty levels and 168 history bytes reuse inactive bank-zero activation and FFN space after classification. No additional KV reservation is needed. T0 compares all 512 signed logits on each of 24 histories, including duplicate continuations, upper vocabulary IDs and saturation.

Notice Board's SXROM guide repacks three stock classifier rows from the same converter banks at assembly time. A fourth duplicate row keeps the inner loop even. The dedicated head occupies 256 bytes of weights plus eight scale bytes in each fixed-bank mirror. It writes eight transient output bytes to the spent FFN buffer. The guide preserves the three signed scores and fills other logits with the signed minimum. Ordinary rumor generation uses the full 512 rows. The same selector sets the emitted token and saves one byte of consumer RAM for the pending choice. Equal scores favor abstention, then TIME, then PERSON.


## Optional supervised student

The Low Water foundry uses the existing 64-wide, five-layer tied transformer and the same converter and assembly arithmetic. Its host objective sums cross-entropy only for shifted completion IDs and EOS. The prompt is at most eight tokens including BOS. The supervised tail has four to eight visible tokens plus EOS, so an input contains at most 17 tokens. Global gradient clipping is applied after division by the number of eligible targets across the entire batch. The CPU derivative check compares the existing float reference and all eleven parameter groups, including the shared embedding/classifier. The [student measurements](nes-student.md) give float-to-integer KL and top-1 agreement separately from integer-to-cartridge T2.

## Second Shift constrained head

The stock tied classifier has 512 outputs. While a producer request is active, the cartridge packs the four selected rows in the fixed bank, in stop, rise, hold and pickup order (IDs 426, 350, 353 and 269). The table contains 4 x 64 signed weight bytes and two multiplier bytes per row, 264 bytes total. Each output uses the stock 64-input integer dot product, row multiplier, scaling, saturation bounds and signed Q9 output. Strict signed comparison retains the first row on a tie. During all other jobs the standard classifier remains available.

The music replay checks all eight signed scores from each two-decision take against the matching rows of the full Rust integer classifier at the same positions. It also checks the emitted IDs and running token CRC. The score chooses an operation on the harmony lane. Note bounds, allowed onsets, tempo and the commit bar are owned by the sequencer.

## Packed ternary head experiment

`packed-head-check` builds separate fixture cartridges for SXROM and MMC5. Each computes 512 output rows for a signed 64- or 172-element vector. The signed-byte control stores the same ternary weights as int8 and branches on their sign. It is a specialized control. The stock int8 model uses the existing general multiply kernels.

Digits 0, 1 and 2 encode zero, plus one and minus one. The first activation uses the least significant trit. Each row starts on a byte boundary. The final group has zero padding. The signed 16-bit sum is bounded by 172 times 128, or 22,016. The four-trit lookup builds all 81 sums per four activations on the CPU. A partial sum has magnitude at most 512. The lookup uses 2,592 bytes at width 64 and 6,966 bytes at width 172, starting at $6400, above the 1,024 output bytes. This scratch space overlaps areas reserved by the full game runtime. Integration into a trained model would require a new memory schedule.

<!-- packed-head-results -->

| Width | Encoding | Weight bytes | Bank changes | SXROM CPU cycles | MMC5 CPU cycles |
| ---: | --- | ---: | ---: | ---: | ---: |
| 64 | Signed byte | 32768 | 1 | 1581517 | 1573124 |
| 64 | 2 trits, direct | 16384 | 0 | 2281560 | 2281519 |
| 64 | 4 trits, direct | 8192 | 0 | 2142168 | 2142127 |
| 64 | 4 trits, lookup | 8192 | 0 | 864464 | 864423 |
| 64 | 5 trits, direct | 6656 | 0 | 2116188 | 2116147 |
| 172 | Signed byte | 88064 | 5 | 4247962 | 4230967 |
| 172 | 2 trits, direct | 44032 | 2 | 6108218 | 6108005 |
| 172 | 4 trits, direct | 22016 | 1 | 5729006 | 5728879 |
| 172 | 4 trits, lookup | 22016 | 1 | 2234749 | 2234770 |
| 172 | 5 trits, direct | 17920 | 1 | 5658672 | 5658545 |

<!-- /packed-head-results -->

Parity is at kernel level on both mapper ROMs. The Rust NES emulator checks every signed row against a Rust dot product, each visited weight bank, and every entry in each generated lookup table. Counts include reset, mapper setup, building the table, storing results and signaling completion. Lookup is faster on these full synthetic heads. Direct five-trit packing uses the fewest weight bytes. Neither result measures game quality or full-model tokens per second. Run `packed-head-check --mesen /path/to/Mesen` for the independent arithmetic replay and the deliberately wrong last row on both mappers.

### Group-major ternary lookup benchmark (#149)

To price ternary layers at both head (`512x64`, `512x172`) and FFN (`172x64`, `64x172`) shapes without changing the baseline table above, `packed-head-check` also measures unrolled group-major 4-trit (`81` entries, `162` bytes/group) and 3-trit (`27` entries, `54` bytes/group) lookup kernels in [src/bench/ternary_lookup.inc](../src/bench/ternary_lookup.inc) alongside the row-major 4-trit loop, separating LUT build cycles from dot+store cycles through `ZP_PHASE` (`$44`).

Bounds for the group-major layouts: rows are partitioned into chunks of at most 256 (`512` uses two 256-row chunks; `172` and `64` use one chunk), with weights laid out group-major per chunk (`chunk_rows * groups <= 14,848 <= 16,384` bytes per 16 KiB PRG bank). For 3-trit packing, widths `64` and `172` pad the final group with two zero activations (`22` groups = `66` padded inputs, `1,188` B LUT at `$6400..$68A3`; `58` groups = `174` padded inputs, `3,132` B LUT at `$6400..$703B`). Every 3-trit partial sum has magnitude at most `3 * 128 = 384`, every 4-trit partial sum at most `4 * 128 = 512`, and every signed 16-bit row sum stays bounded by `172 * 128 = 22,016 <= 32,767`. Per-row output scaling is excluded from this accumulator-only kernel bench.

<!-- ternary-group-major-results -->

| Shape | Layout | Weight bytes | Bank changes | SXROM build | SXROM dot | SXROM total (cyc/w) | MMC5 build | MMC5 dot | MMC5 total (cyc/w) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 512x64 | Row-major, 4 trits | 8192 | 0 | 70406 | 793860 | 864479 (26.38/w) | 70406 | 793860 | 864438 (26.38/w) |
| 512x64 | Group-major, 4 trits | 8192 | 0 | 70406 | 236154 | 306773 (9.36/w) | 70406 | 236155 | 306733 (9.36/w) |
| 512x64 | Group-major, 3 trits | 11264 | 0 | 33984 | 313980 | 348177 (10.63/w) | 33984 | 313980 | 348136 (10.62/w) |
| 512x172 | Row-major, 4 trits | 22016 | 1 | 189203 | 2045348 | 2234764 (25.38/w) | 189351 | 2045262 | 2234785 (25.38/w) |
| 512x172 | Group-major, 4 trits | 22016 | 1 | 189331 | 600410 | 789954 (8.97/w) | 189307 | 600324 | 789803 (8.97/w) |
| 512x172 | Group-major, 3 trits | 29696 | 1 | 89672 | 795033 | 884918 (10.05/w) | 89648 | 794947 | 884767 (10.05/w) |
| 172x64 | Row-major, 4 trits | 2752 | 0 | 70406 | 266721 | 337340 (30.64/w) | 70406 | 266721 | 337299 (30.64/w) |
| 172x64 | Group-major, 4 trits | 2752 | 0 | 70406 | 80247 | 150866 (13.71/w) | 70406 | 80248 | 150826 (13.70/w) |
| 172x64 | Group-major, 3 trits | 3784 | 0 | 33984 | 106655 | 140852 (12.80/w) | 33984 | 106655 | 140811 (12.79/w) |
| 64x172 | Row-major, 4 trits | 2752 | 0 | 189203 | 255592 | 445008 (40.43/w) | 189351 | 255592 | 445115 (40.44/w) |
| 64x172 | Group-major, 4 trits | 2752 | 0 | 189331 | 75208 | 264752 (24.05/w) | 189307 | 75208 | 264687 (24.04/w) |
| 64x172 | Group-major, 3 trits | 3712 | 0 | 89672 | 99515 | 189400 (17.21/w) | 89648 | 99515 | 189335 (17.20/w) |

<!-- /ternary-group-major-results -->

On both SXROM and MMC5 (kernel-level parity, Rust NES 2.0 emulator; MesenCE verifies the 512-row builds when `--mesen` is passed), group-major 4-trit cuts total head cost by 2.82x to 2.83x (`8.97` to `9.36` cycles/weight), while group-major 3-trit wins both FFN shapes (`12.80` cycles/weight at `172x64`, 2.40x faster; `17.21` cycles/weight at `64x172`, 2.35x faster) because halving the LUT build outweighs the extra groups when row count is small. Both FFN shapes clear the 1.5x gate in [#149](https://github.com/pueo-labs/Tokens4NES/issues/149).

## Tin Roof Rally landing policy

Two integer perceptrons predict ordered lane boundaries. Each signed score adds one of three launch contributions and one of three wind contributions. The trained model stores six bytes per boundary. The builder verifies every combination against its physical landing and the controller suite checks all nine native predictions. Each training run checks signed byte addition for all 18 scores before evaluation. The host also fits reversed wind using clamp(launch - (wind - 1), 0, 2) with both inputs in 0 to 2. The unclamped result is between -1 and 3 in either direction. [Training cases and match evidence](tin-roof-rally.md).

## Imagine pixel decoder

A feature contributes once per clause. The text and style occupy 128 slots, with a separate intercept. Each coefficient in the distributed training recipe is in [-127,127]. A conservative sum bound is 16,383 in either direction, which fits the signed 16-bit accumulator. Even a supplied coefficient of -128 fits. Thresholds 17, 39 and 67 map the sum to a two-bit pixel. When no ink is requested, the largest of four signed scores selects an ink ramp, with stable priority for ties. The payload contains 129 times 1,024 pixel coefficients and 129 times four ink coefficients, totaling 132,612 bytes. A 4 KiB pattern table holds all 256 expansions of a two-by-two logical pixel block. The display uses one background tile per block and respects the native palette-quadrant boundaries. [Training, controls and native pixel-parity receipts](imagine.md).


The [scene planner](../src/imagine/layout.inc) removes the placement and ink words before computing the features of each subject. It reduces each two-by-two area by summing four intensities, adding two and shifting right twice. The numerator is in 2..14 and the result in 0..3. A 16 by 16 patch begins at a multiple of four logical pixels on both axes. Thus every boundary aligns to a 16 by 16 physical palette quadrant. Copies stay within the 1,024-byte canvas and never overwrite their source. A counted subject takes one feature pass independent of copy count. Story text uses up to 38 sprites before the companion, omitting spaces and checking the eight-sprite row limit during replay.

The [tail compositor](../src/imagine/tails.inc) places the learned body at (4,8) through (19,23). It scans row 15 from x = 19 back to 4. With no ink on that line it skips the attachment. Otherwise it extends the rightmost ink to x = 20 and uses intensity 3 for the new pixels. A single 8 by 8 mask begins at (21,12). A pair begins at (21,7) and (21,17) with a shared stem at x = 20 from rows 10 through 20. The last possible write is 24 * 32 + 28 = 796. The body and parts use the same ink ramp. Neither feature width nor any trained coefficient changes.

### Imagine Studio

The [layered trainer](../tools/tokens4nes-cli/src/imagine/learn.rs) uses the same 129 by 1,028 regression and signed-byte packing. The 55 [training rows](../test/imagine/sketches.txt) give a subject, a zero-based index in the first 48 drawings, two descriptive words and an optional axis. For axis k in 14..28, destination column x in 0..27 uses input column k - 14 + min(x, 27 - x), also in 0..27. Rows retain their original order. The resulting 28 by 28 drawing has a two-cell margin. Multiply source intensities by 0.62, 0.41, 0.75 or 0.91 for the four styles and cap at 100. The selected ink score is 96. Fitting gives weight 40 to the noun, 1 to the pair of descriptive words and 0.15 to each separate descriptor. The other 47 training rows per subject remain available to the controls.

Each distinct feature of the final nonblank word, the style and the intercept has strength 1. Earlier words contribute at strength 1/4 except when a feature is shared with the final word, in which case it contributes once at strength 1. On the NES the contribution of an earlier feature is a signed coefficient shifted right twice with sign extension, in -32..31. This rounds toward negative infinity. The existing signed accumulator bound holds for both the sketch and the ink. A checked four-byte INK2 trailer after the weights selects the extra code in bank 8. The original model file and all its settings still work.

After quantization, each of three passes processes four rows per step. The [6502 painter](../src/imagine/paint.inc) reuses the spent low accumulator at $6000..607F for 32 top, bottom, left and right bounds. Values 2 and 3 count as firm ink. Empty spans use 32 for the minimum and 0 for the maximum. Inside both a horizontal and a vertical span, weaker pixels take the requested fill, 0..2. Outside they clear. This test can fill a gap in an open shape. It does not establish topological enclosure. The intermediate plane uses $6400..67FF, the final source $6800..6BFF. No additional RAM is required.

WIDE halves height and TALL halves width. Pair sums in 0..6 are rounded up after division by two, centered on coordinates 8..23. For the 16 by 16 story or scene versions, round the sum of four cells up after division by four. Adding 3 first gives at most 15 before shifting. Both operations retain the 0..3 range. No operation stores another subject's picture in ROM.

For [stroke controls](stroke-controls.md), a 32 by 32 occupancy mask contains 1,024 bits. A pairwise similarity uses integer floor division on one million times the intersection count divided by the union count, bounded below by one in the denominator. A program candidate has at most 54 other masks to compare against. The maximum sum is 54 million, stored in an unsigned 64-bit integer. The largest silhouette cell count is 2,640 and its inclusion threshold is 660.

## Voice Booth pronunciation

Letters select one of 26 pages in the first half of the 13,312-byte model. The offset is 16 times the left context class plus the right class, in [0,255]. Adding 26 to the page number selects the second output, so every address lies in $8000 through $B3FF. Zero suppresses a phone. The 24-character editor bounds each line at 48 nonzero phones, below the eight-bit event counter limit. [Training split and native controller measurements](voice-booth.md).

## Stroke-program rasterizer (E2 test harness)

A strokes-5bit-cap64 program is one count byte N in 1..64 and N 11-bit points (pen, x, y), at most 89 bytes. A coordinate q in 0..31 maps to pixel (8q + 4) x 104 / 256 in 1..102, and centering by the maxima keeps every pixel in 0..127. Each line uses an unsigned error byte v = err + m with start value M, a minor step when v < floor(M/2) + m + 1, and an update of v + M - m or v - m. Here M is the major length and m the minor length, both at most 103. So v stays in 0..154 and never borrows. A host model checks the rule against the reference line for every (dx, dy) in -127..127. Tile numbers are bytes: at most 255 drawing tiles, and an overflow flag rather than a wrap. [Method, bounds and measured cycles](stroke-raster.md).

## Fixed prompt replay

For the stock model, a causal attention row depends only on its own token
and the preceding tokens. Midnight Desk shares IDs `[1,338,336]` and Low
Water shares `[1]`. The host runs the same integer forward pass from an
empty cache for these IDs. The game still runs the final, variable token
to produce logits. No activation, attention or rounding rule changes.

For each position `p`, serialize layers `l = 0..4` from reference index
`84*l+p`. For K then V, write 32 signed bytes in two's complement, one
mantissa byte and one exponent byte. This gives 5 x 2 x 34 = 340 bytes per
position, in cart order at `$7000+340*p` in RAM bank zero. A prefix of 1
through 12 positions takes at most 4080 bytes, ending at `$7FEF`. It must
leave at least one prompt token for the regular 84-position runtime.

The assembly checks the table master CRC at build time and compares both
bytes of each token ID at run time. It starts at position zero, copies
the rows, checks CRC-16/CCITT (initial `$FFFF`, polynomial `$1021`) and
only then advances the position. A checksum failure leaves position zero.
Normal causal prefill replaces each row before consuming it. An early
cancel leaves the request cancelled. The token checksum starts fresh in
either case. CRC detects accidental damage and provides no authentication.

[Bank costs and controller measurements](architecture.md#fixed-prompt-builds)

## Intervals for the frozen evaluations

For each independent unit i, store the numerator n(i) and denominator d(i).
A bootstrap draw samples as many units as the original set, with replacement.
The statistic is the sum of the sampled numerators divided by the sum of
the sampled denominators. This preserves position weighting for token
agreement and KL, byte weighting for bits per byte and phone weighting for
edit rate. For a paired difference with the same denominator, subtract
numerators within each unit before resampling. For pictures, take the
mean of eight overlaps within a subject and give the subject weight one.

The reported interval uses sorted draws 250 and 9749 (zero based), from
10,000 draws with seed `0x7433`. The implemented index is the nearest
integer to the quantile times 9999. Top-one and top-five rates stay in
[0, 100] percent. Exact word and silhouette scores stay in [0, 1]. Phone
error can exceed one because edits include insertions. A point interval
for a perfect sample describes those observed units only. Cartridge number
formats, kernels and parity tolerances are unchanged.

### Transfer comparisons

The [second plan](eval-plan-2.md) freezes two one-sided sign tests. For each, discard tied groups. Of the remaining n, let w favor the model. Sum the fair binomial probabilities for w through n. The empty comparison has probability one. To avoid starting with an underflowed probability at zero, start at the mode with unit mass. Step upward from k with multiplier (n-k)/(k+1) or downward with k/(n-k+1). Divide the tail by the sum of all masses. No step increases the mass above one. The total is at most n+1 and at least one. Report probabilities below 1e-15 as 1e-15 before adjustment. For ordered probabilities a <= b, Holm gives min(1,2a) and min(1,max(2a,b)). Compare each adjusted result with 0.05.

Use one paired resample per subject or spelling family, pooling numerators and denominators within the draw. Each picture contributes an intersection over union between zero and one. Eight drawings have equal weight within each subject. The speech numerator is the difference in edit counts and its denominator is a positive reference phone count. Words have at most 24 letters and both phone strings have at most 48 entries. A resample of at most 135,166 groups with up to 135,166 words per group sums fewer than 2^40 edits, within exact integer range for binary64. The [report](transfer.md) separates these estimates from the equal-weight sign tests. These calculations run on the host.
