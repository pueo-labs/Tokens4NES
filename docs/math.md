# Math on a 6502

This document specifies the integer forward pass ricohlm will run, derives every bound it relies on, and states the speed estimate with its assumptions. Each figure carries one of these tags:

- **[source]** read from a primary source, linked.
- **[measured]** measured in a pre-repository spike on Dec 7, 2026 (PT). The spikes are described in the last section and will be reproduced by the Stage 1 tooling before any figure is quoted in the README.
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
| seq_len | 512 |

Training settings in the checkpoint's own readme match (`--dim=64 --n_layers=5 --n_heads=8 --n_kv_heads=4 --vocab_size=512`) **[source]**.

Parameter count **[measured]**: 260,032 total, of which 259,328 are matrix weights (embedding 32,768 plus 5 x 45,312 per layer) and 704 are RMSNorm gains. A GGUF conversion that stores the output matrix separately reports more parameters; the original checkpoint ties them, and ricohlm stores the shared table once.

Head size is 64 / 8 = 8, KV width is 4 x 8 = 32.

### Multiply-accumulates per token **[derived]**

Per layer: `wq` 64x64 = 4,096, `wk` and `wv` 32x64 = 2,048 each, `wo` 4,096, and `w1`, `w3`, `w2` 172x64 = 11,008 each. Total 45,312 per layer, 226,560 for five layers, plus the classifier 512x64 = 32,768:

    MACs_weights = 259,328 per token

Attention at position t (t keys cached): scores take n_heads x head_size x t = 64t, and the weighted sum of values another 64t, so 128t per layer and

    MACs_attention = 640 t per token

At t = 50 the total is 291,328 MACs.

## 2. Number formats

### 2.1 Weights: int8 with one scale per row

For weight row i (one output), with entries w_ij:

    s_i = max_j |w_ij| / 127,    q_ij = round(w_ij / s_i),    q_ij in [-127, 127]

Reconstruction error per entry is at most half a step **[derived]**:

    |w_ij - s_i q_ij| <= s_i / 2

The value -128 is never produced, so negation never overflows.

Measured over all 36 matrices of the checkpoint (the tied embedding counted once) **[measured]**: relative Frobenius error ||W - W_hat|| / ||W|| has mean 0.61% and maximum 0.71% with per-row scales; with one scale per 32 inputs (the GGUF Q8_0 layout) it is 0.53% mean, 0.62% max.

**Why per-row and not per-32.** A per-32 group needs a rescale multiply for every 32 MACs (about 10% extra work on a CPU with no multiplier) and a scale table 6% the size of the weights. A per-row scale needs one rescale per output. In the float-simulated pipeline (section 7) both choices agree with the float model on 48 of 48 next tokens; KL divergence is 0.0020 mean for per-row versus 0.0010 for per-32 **[measured]**. Per-row is the baseline. Per-32 is the documented fallback if the full integer pipeline (Stage 3) misses its gate.

**Scale encoding.** s_i is stored as block floating point: an 8-bit mantissa m_i in [128, 255] and a shift e_i, s_i ~= m_i 2^(-e_i). Relative representation error of the scale is at most 1/256 **[derived]** (half a step of 1/128 relative to m >= 128). This error is a per-row constant gain, which the parity ladder measures directly.

ROM size with per-row scales **[measured]**: 266,352 bytes of int8 weights and 2-byte scales, plus 1,408 bytes of norm gains. That fits a 512 KiB PRG-ROM with room for code and tables; it does not fit 256 KiB.

### 2.2 Activations: int8 with one scale per vector

Each vector entering a matrix multiply (normalized hidden state, attention output, gated FFN activation) is quantized with one scale for the whole vector, the same rule as 2.1. The per-entry error bound is again t/2 for scale t.

### 2.3 Accumulators: 24-bit signed

A dot product of length n between int8 weights and int8 activations satisfies **[derived]**

    |S| <= n x 127 x 127 = 16,129 n

The longest dot product is the FFN down-projection with n = 172:

    |S| <= 2,774,188 < 2^23 - 1 = 8,388,607

so a 24-bit two's complement accumulator never overflows, with a margin of 3.0x. The attention value sum uses unsigned 8-bit probabilities (0..255) times int8 values over at most 96 cached positions: 96 x 255 x 127 = 3,108,960, also inside 24 bits **[derived]**.

### 2.4 Residual stream: 16-bit fixed point

The largest residual magnitude observed over 48 greedy positions is 8.76; queries peak at 34.0, keys at 26.3, values at 3.2, FFN pre-activations at 4.8 and logits at 22.0 **[measured]**. The residual is held as signed Q4.11 (range +-16, step 1/2048). This range is an observation on one prompt, not a proof: Stage 3 adds a saturation counter that must read zero on the whole receipt corpus, and the format widens if it does not.

## 3. Multiplication without a multiply instruction

### 3.1 Quarter squares

For integers a, b **[derived]**:

    a b = floor((a + b)^2 / 4) - floor((a - b)^2 / 4)

Proof: (a + b)^2 - (a - b)^2 = 4ab. The numbers a + b and a - b have the same parity, so their squares are congruent mod 4 (both 0 or both 1). The fractional parts dropped by the two floors are therefore equal, and the difference of the floors is exactly ab.

With a, b in [-127, 127], a + b and a - b lie in [-254, 254], and floor(254^2 / 4) = 16,129 fits 16 bits. One table of 512 entries, 2 bytes each, indexed by a + b + 256, serves both lookups.

**Column order.** The matrix-vector product is walked column by column: for each input j the activation x_j is fixed, so the two table pointers are set once per column and every weight in that column costs only lookups and adds into its output's accumulator. Weights are stored column-major in ROM.

**Offset binary.** Weights are stored as w' = w + 128 (an unsigned byte). With the pointer for the sum term at table[x'] and the pointer for the difference term at table[x' + 1], indexing with w' and with 255 - w' reads table[x' + w'] and table[x' - w' + 256], which are floor((x + w)^2/4) and floor((x - w)^2/4) **[derived]**.

### 3.2 The MMC5 multiplier

The MMC5 has an unsigned 8x8 to 16-bit multiplier: write the multiplicand to $5205 and the multiplier to $5206, then read the product low byte from $5205 and high byte from $5206 "immediately after writing" ([nesdev MMC5](https://www.nesdev.org/wiki/MMC5), section "Unsigned 8x8 to 16 Multiplier") **[source]**. The same page reports all 65,536 products verified on an MMC5A; it does not say whether the original MMC5 was tested the same way, or whether the multiplicand register keeps its value after a product is read. Both are Stage 4 measurements.

Signed products come from the offset-binary identity **[derived]**: with x' = x + 128 and w' = w + 128,

    sum_j x_j w_ij = sum_j x'_j w'_ij - 128 (sum_j x'_j + sum_j w'_ij) + 16384 n

The row sums of w' are constants stored in ROM (at most 172 x 255 = 43,860, 16 bits), the sum of x' is computed once per vector, and the unsigned accumulation is bounded by 172 x 255 x 255 = 11,184,300 < 2^24, so it fits an unsigned 24-bit accumulator with no sign extension in the inner loop. Proof of the identity: x'w' = xw + 128x + 128w + 16384; sum over j and substitute sum x = sum x' - 128n and sum w = sum w' - 128n.

### 3.3 Cost per MAC

| path | cycles per MAC | tag |
|---|---:|---|
| Quarter squares, straightforward kernel (appendix A), no unrolling, sign-extension branch | **103.8** | [measured] in sim65, exact against a host reference on 172 accumulators |
| Quarter squares, unrolled, page-aligned tables, offset-binary correction instead of sign extension | 60 to 75 | [estimate] |
| MMC5 hardware multiplier, hand-counted loop (load, two register writes or one, two reads, 24-bit add) | 46 to 52 | [estimate] |

The 103.8 figure counts the whole inner loop, including the index increment and branch, on the 6502 timing model of sim65 (cc65 V2.19). sim65 models the CPU only; NES-specific costs (rendering NMI, mapper writes) are budgeted separately below.

## 4. Nonlinearities from ROM tables

All tables are generated by the converter tooling from closed-form functions and are never hand-edited; the generator version and each table checksum are part of every receipt.

- **RMSNorm.** Sum of squares via a 256-entry square table into a 24-bit sum, then 1/sqrt by block floating point: normalize the sum to a 10-bit mantissa M in [256, 1023] with an even shift 2k, look up r(M) = round(2^15 / sqrt(M)) in a 768-entry 16-bit table, and shift by k. With rounded table entries, the relative error of 1/sqrt from mantissa truncation is at most (1/2)(1/256) = 0.20% **[derived]** (d(ln r)/d(ln M) = -1/2, relative mantissa step at most 1/256).
- **Softmax.** Scores are converted to fixed point with step 1/64 nat after subtracting the row maximum. exp(-k/64) for k = 0 .. 767 is a 16-bit table; arguments below -12 nat map to 0 (e^-12 = 6.1e-6, below the 16-bit table resolution of 2^-16 = 1.5e-5). If every logit is perturbed by at most delta, every log-probability moves by at most 2 delta, so the KL divergence of the row is at most 2 delta **[derived]**. Rounding to 1/64 nat gives delta = 1/128 and KL <= 1/64 per row as a worst case; the measured value is what the receipts report.
- **SiLU.** Block floating point again: the FFN pre-activation vector has one exponent, and SiLU is looked up in a 256-entry table per exponent (8 exponents, 2 KiB).
- **RoPE.** cos and sin for 4 frequency pairs per head and positions 0 to 127, 16-bit, 2 KiB. Frequencies follow llama2.c: theta_p = 10000^(-2p/8).
- **Decoding.** Greedy argmax over the 512 rescaled logits. No exp is needed, which makes token-exact parity well defined. Temperature sampling is a later, optional mode with its own exp table and a 16-bit LFSR whose seed is printed on screen.

## 5. Memory map

| item | bytes | where | tag |
|---|---:|---|---|
| int8 weights and row scales | 266,352 | banked PRG-ROM | [measured] |
| norm gains, tables (square, quarter-square, rsqrt, exp, SiLU, RoPE) | about 9,000 | PRG-ROM | [estimate] |
| code | 8,000 to 16,000 | fixed PRG-ROM bank | [estimate] |
| KV cache: 5 layers x (32 K + 32 V) int8 + two 2-byte scales per layer | 340 per position | PRG-RAM | [derived] |
| hidden state, FFN buffer (172), 24-bit accumulators (172 x 3 = 516) | about 1,100 | internal RAM or PRG-RAM | [derived] |

Internal console RAM is 2 KiB ([CPU memory map](https://www.nesdev.org/wiki/CPU_memory_map)) **[source]**, shared with the stack, zero page and the sprite buffer, so the KV cache lives entirely in cartridge RAM.

**Context length [derived].** Both target boards top out at 32 KiB of PRG-RAM in commercial form: SXROM has 32 KiB ([MMC1, SxROM board table](https://www.nesdev.org/wiki/MMC1)) and the largest commercial MMC5 configuration, EWROM, is 1 x 32 KiB ([MMC5, PRG-RAM configurations](https://www.nesdev.org/wiki/MMC5)) **[source]**. The nesdev page notes 128 KiB is the MMC5's addressing capacity and that 64 KiB is an emulator superset; no released board used either, so ricohlm does not count on them. With 32 KiB and a 4 KiB work area: (32,768 - 4,096) / 340 = 84 positions; with the whole chip, 96. Stories stop at the context limit. They are short stories.

## 6. Speed estimate

Assumptions, all **[estimate]** unless marked:

- CPU clock 1,789,773 Hz NTSC **[source]** ([nesdev CPU](https://www.nesdev.org/wiki/CPU)).
- A frame is 29,780.5 CPU cycles and vertical blank after NMI is about 2,273 cycles **[source]** ([cycle reference chart](https://www.nesdev.org/wiki/Cycle_reference_chart)). The NMI handler that draws one token's worth of text is budgeted at 2,500 cycles per frame, leaving 91.6% of the CPU for the model.
- Non-MAC work (norms, softmax, RoPE, rescales, bank switches) adds 15% on top of MAC time.

    seconds per token = MACs(t) x cycles_per_MAC x 1.15 / (1,789,773 x 0.916)

| cycles per MAC | t = 1 | t = 50 | t = 90 |
|---|---:|---:|---:|
| 103.8 (measured kernel) | 18.9 s | 21.2 s | 23.1 s |
| 70 (optimized software, estimate) | 12.8 s | 14.3 s | 15.6 s |
| 48 (MMC5 multiplier, estimate) | 8.8 s | 9.8 s | 10.7 s |

So the honest expectation is **one token every 10 to 23 seconds**, an estimate until Stage 4 measures it on an emulator and Stage 6 on hardware. The README will quote only measured numbers, with their parity status beside them.

For scale: llama2.c64 runs the same checkpoint in float on a Commodore 64 with a RAM expansion at "approximately every 8 minutes" per token, by its own estimate ([README](https://github.com/ytmytm/llama2.c64)) **[source]**.

## 7. Error budget and how it is measured

Error enters at five places: weight rounding (2.1), scale encoding (2.1), activation rounding (2.2), table approximations (4) and residual rounding (2.4). Accumulation itself is exact (2.3).

A pre-repository spike simulated weight and activation quantization in floating point over 48 greedy positions from the BOS token **[measured]**:

| layout | top-1 agreement (teacher forced) | KL mean | KL max | free-running greedy match |
|---|---|---:|---:|---|
| weights per row, activations per vector | 48 / 48 | 0.0020 | 0.020 | 48 of 48 tokens identical |
| weights per 32, activations per 32 | 48 / 48 | 0.0009 | 0.0056 | 48 of 48 tokens identical |

This spike did not model the tables or the fixed-point residual, so it is a lower bound on the final error, not a prediction. The parity ladder in [ROADMAP.md](../ROADMAP.md) measures the real thing.

## Appendix A: the measured baseline kernel

ca65 source of the kernel timed in section 3.3. It adds w_i x to acc_i for i < n with x fixed. `setx` points the four zero-page pointers at the quarter-square tables for the current x'.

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

## Appendix B: the spikes behind [measured]

Run on Dec 7, 2026 (PT) on a Linux box, outside this repository, as reference tooling:

1. Header, parameter count, MAC count, quantization error and the float-simulated pipeline: a short script over `stories260K.bin` (SHA-256 `b0a507e7ad0f626624f17112325e66691f9076d622e1d3274d103d00299f2696`, as downloaded from the Hugging Face repository that day).
2. Cycle count: the kernel above plus a C harness built with `cl65 -t sim6502` and timed with `sim65 -c` (cc65 V2.19, Debian package 2.19-2). The harness ran 100 extra columns of 172 MACs and divided the cycle difference: (4,298,136 - 2,512,851) / 17,200 = 103.8 cycles per MAC. All 172 accumulators matched a C reference exactly.

Stage 1 replaces both with committed, reproducible tooling.
