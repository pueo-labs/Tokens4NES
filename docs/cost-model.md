# Cycle cost model for the stock cartridges

This page records experiment E1 of the [console-native language model brief](research-briefs/language.md) ([#78](https://github.com/pueo-labs/Tokens4NES/issues/78)). It measures where the stock `stories260K` cartridges spend their cycles routine by routine, fits small linear cost models to those measurements, and checks the models by leaving out each matrix shape or context length in turn.

Every figure here is labeled **[measured]** (counted by the profiler in the Rust NES emulator) or **[fit]** (a least-squares coefficient or a prediction from one). All speed figures come from the stock ROMs on the Rust NES 2.0 emulator with **T2 parity 80/80 exact on both SXROM and MMC5** (greedy preset 0, BOS prompt, every token and CRC-16 compared with the host integer reference). No figure here is a real-hardware claim.

## How it was measured

`tokens4nes-cli profile` does the following for `stock-sxrom` and `stock-mmc5`:

1. Assembles the cartridge again with `ca65 -g` and links it with `ld65 -Ln` into a work directory. The debug flag changes only the object file. The command refuses to continue unless the linked ROM is byte-identical to the one `build-all` put in `build/`.
2. Runs the ROM in the cycle-accurate Rust emulator. Each executed instruction's cycles go to the routine that holds the program counter: the nearest preceding global label from the label file. RAM-resident inner loops are named from the `RAM_*STUB*` equates in `src/zp_defs.inc`. Calls are tracked through JSR, RTS and JMP tail calls, so each routine gets exclusive cycles, inclusive cycles and a call count. NMI time (handler, entry and OAM DMA) is kept separately. The per-token sum of attributed cycles is checked against the emulator's own token timing, and the run fails if they differ by even one cycle.
3. For the matvec kernels it records one sample per call with `ZP_NOUT` (rows), `ZP_NIN` (columns) and the number of nonzero input columns. The last is the count of JSRs into the RAM stub during the call, because zero columns are skipped. Softmax samples record `ZP_LEN` (context length t) and the number of nonzero probabilities (one `div24_prob_u8` call each).
4. Assigns each cycle to one cost category: the innermost open call whose routine has a category wins, else the routine holding the PC. Uncategorized cycles in attention phases (`ZP_PHASE = 3 + 4 * layer`) are reported as attention work.
5. Fits linear models by ordinary least squares (normal equations with column scaling, `tools/tokens4nes-cli/src/cost_model.rs`). It validates matvec models by leave-one-shape-out, per-row models by leave-one-row-count-out and attention models by leave-one-t-out. The reported error is (predicted - measured) / measured over the held-out group's total cycles.

Reproduce:

    tokens4nes-cli build-all
    tokens4nes-cli profile --tokens 80 --out build/profile/cost-model.json

The default is 8 tokens (about 12 s of host time). 80 tokens takes about 2.5 minutes. The JSON report holds per-routine cycles and calls, every per-call shape sample, per-token phase cycles, all coefficients and every held-out error.

## Matvec kernels

Distinct shapes in stories260K. A single accumulate pass covers Q (64x64), K and V (32x64), Wo (64x64), W1 and W3 (172x64), W2 split across three banks (64x72, 64x84, 64x16) and the tied classifier as two 32-column strided passes per 128-row chunk (128x32). That gives 7 pass shapes. Grouped into full operations (zero accumulators, passes, finish, rescale) there are 5 shapes: 32x64, 64x64, 128x64, 172x64 and 64x172.

### Fitted coefficients [fit], 80 tokens

| model | SXROM | MMC5 |
|---|---|---|
| accumulate pass = a*rows*nz + b*nz + c*cols + d | a = 63.88, b = 100.4, c = 28.4, d = -1,348 | a = 44.99, b = 246.2, c = -159.0, d = -517 |
| full op = a*rows*nz + b*rows + c*nz + d | a = 66.82, b = 967.5, c = -86.7, d = 13,666 | a = 49.16, b = 412.4, c = -222.3, d = 20,600 |
| zero accumulators = a*rows + b | 22*rows + 19 (exact) | 22*rows + 25 (exact) |
| finish (bias or MMC5 correction) = a*rows + b | 33*rows + 38 (exact) | 44.8*rows + 55.7 |
| `matvec_rescale_rows` = a*rows + b | 1,101.9*rows + 1,092 | 613.9*rows + 1,012 |

`nz` is the number of nonzero input columns. Zero columns cost no MACs, so the inner term is a*rows*nz. At t = 1, 247,304 of the 259,328 weight MACs executed **[measured]**. The inner coefficient matches the bare kernel: 63.88 cycles per MAC in the full ROM against 64.45 in `sim65` (docs/math.md 3.4) on SXROM. On MMC5 it is 44.99, close to the 46 estimate in docs/math.md.

The brief's form a*rows*cols + b*rows + c*cols + d **cannot be identified from stories260K**. Four of the five operation shapes share cols = 64, so the rows*cols and rows terms are collinear and the normal equations are singular. The profiler reports this rather than a fit. The nz form above is the usable version.

### Held-out validation [fit vs measured]

Error of the held-out group's total cycles when fit on the other shapes:

| held-out pass shape | SXROM | MMC5 |
|---|---:|---:|
| 128x32 | +0.60% | +1.23% |
| 172x64 | -0.57% | -1.28% |
| 32x64 | -0.72% | -1.85% |
| 64x16 | -3.04% | -4.80% |
| 64x64 | +0.16% | +0.04% |
| 64x72 | +0.06% | +0.55% |
| 64x84 | +0.16% | +0.49% |

| held-out op shape | SXROM | MMC5 |
|---|---:|---:|
| 128x64 | +1.00% | +1.66% |
| 172x64 | -0.87% | -1.46% |
| 32x64 | +0.16% | +0.07% |
| 64x172 | +4.79% | +8.75% |
| 64x64 | -0.50% | -0.75% |

Rescale per row, leave-one-row-count-out: worst 2.83% (SXROM) and 4.94% (MMC5). Zero and finish are within 0.7%.

**The 10% target is met for every matvec model that can be identified.** All held-out pass and op shapes are within 8.75%. The worst case is the 64x172 op held out on MMC5, which is the only shape with more columns than rows.

## Attention and context length

Per-token totals against context length t = pos + 1 over t = 1..80 **[measured]**: SXROM 27.83M cycles (15.55 s) at t = 1, 34.88M (19.49 s) at t = 24 and 46.24M (25.84 s) at t = 80. MMC5 19.41M (10.85 s), 23.68M (13.23 s) and 29.81M (16.66 s).

| model, leave-one-t-out over t = 1..80 | SXROM | worst held-out | MMC5 | worst held-out |
|---|---|---:|---|---:|
| token cycles = a*t + b | 206,795*t + 29.77M | 8.10% | 110,542*t + 20.99M | 9.13% |
| token cycles = a*t + b*nnz + c | 156,454*t + 2,110*nnz + 29.44M | 7.05% | 79,503*t + 1,301*nnz + 20.78M | 8.22% |
| attention work = a*t + b*nnz + c | 138,590*t + 1,612*nnz + 602K | 103% (t=1); 8.0% for t >= 6 | 67,206*t + 833*nnz + 345K | 72% (t=1); 7.0% for t >= 6 |
| softmax per head = a*len + b*nnz + c | 121.6*len + 412.4*nnz + 1,627 | 135% (len=1); 8.8% for len >= 6 | same (no multiplies) | same |
| softmax per head = a*len + b | 367.6*len + 3,244 | 296% | same | same |
| bank switching per token = a*t + b | 972*t + 17,216 | 47% | 792*t + 7,173 | 74% |

`nnz` is the number of nonzero attention probabilities summed over the 40 heads (5 layers x 8 heads). Up to t = 6 every probability is nonzero (nnz = 40t). After that the exp table and byte rounding zero out more and more positions: at t = 80, 2,256 of 3,200 are nonzero.

**The 10% target is met for whole-token cycles against t on both mappers. It is not met for the attention sub-models at short contexts.** Leave-one-t-out at t = 1 to 5 extrapolates a line fitted mostly on longer contexts. The measured attention work bends: about 240K cycles per position up to t = 11 on SXROM, then flatter as the probabilities sparsify. The fits also cannot separate per-position score work from per-nonzero value work while nnz = 40t. Bank switching is not linear in t. It steps at the PRG-RAM bank boundaries in `kv_select_slot` (positions 12, 36 and 60), where the per-position loops start switching banks for real instead of taking the early return in `mapper_set_ram_bank`. It is at most 0.2% of a token, so this failure does not matter for budgeting.

The marginal cost per cached position from the token fit is **206.8K cycles on SXROM and 110.5K on MMC5 [fit]**, or 5,170 and 2,764 cycles per head-position over 40 heads. That covers scores, softmax, value sums, KV slot selection and the NMI share. The brief estimated 255K and about 5,350 per head-position on SXROM from bank-averaged speeds, and 3,300 on MMC5. The SXROM per-position figure is 19% lower when fitted over every position.

## Where a token's cycles go [measured, matvec split fit]

The matvec accumulate time is measured. Its split into inner MACs and per-column overhead uses the fitted pass model, and the per-pass row absorbs the intercept and fit residual, so every column sums to the measured total. Every other row is measured directly.

| part | SXROM t=1 | SXROM t=24 | SXROM t=80 | MMC5 t=1 | MMC5 t=24 | MMC5 t=80 |
|---|---:|---:|---:|---:|---:|---:|
| matvec inner MAC (a*rows*nz) | 56.8% | 46.2% | 35.2% | 57.3% | 47.9% | 38.5% |
| matvec per-column (b*nz + c*cols) | 1.3% | 1.1% | 0.8% | 1.2% | 1.0% | 0.8% |
| matvec per-pass fixed and residual | -0.3% | -0.2% | -0.2% | -0.1% | -0.3% | -0.2% |
| matvec per-row (zero, finish, rescale) | 14.6% | 11.7% | 8.9% | 12.4% | 10.2% | 8.2% |
| activation requantization | 6.7% | 5.3% | 3.9% | 5.3% | 4.3% | 3.4% |
| bank switching (`mapper_set_*`) | 0.05% | 0.12% | 0.20% | 0.02% | 0.11% | 0.23% |
| RMSNorm | 5.6% | 4.4% | 3.4% | 6.9% | 5.7% | 4.5% |
| softmax | 0.1% | 1.4% | 2.9% | 0.2% | 2.1% | 4.4% |
| RoPE (skipped at pos 0) | 0.0% | 2.8% | 2.1% | 0.0% | 4.0% | 3.2% |
| SwiGLU (SiLU) | 7.1% | 5.7% | 4.3% | 8.7% | 7.2% | 5.7% |
| sampling (greedy argmax) | 0.13% | 0.11% | 0.08% | 0.19% | 0.16% | 0.12% |
| attention scores, V sum, KV store, call setup | 1.5% | 15.0% | 32.2% | 1.4% | 11.1% | 24.7% |
| other glue (embedding, residual, copies, runtime) | 0.3% | 0.3% | 0.2% | 0.4% | 0.4% | 0.3% |
| NMI (video, audio, input) | 6.0% | 6.1% | 6.1% | 6.0% | 6.1% | 6.1% |
| **total cycles** | 27.83M | 34.88M | 46.24M | 19.41M | 23.68M | 29.81M |
| **seconds per token (T2 80/80)** | 15.55 | 19.49 | 25.84 | 10.85 | 13.23 | 16.66 |

Overhead around the multiply at t = 1 **[measured, fit split]**:

- Per-row and per-column work is 22.1% of matvec time on SXROM and 19.2% on MMC5 (accumulate plus zero, finish and rescale). If the requantization that feeds each matvec is counted as matvec time, the figures are 28.6% and 24.8%. The brief's 30 to 40% was inferred from phase shares that also contained SwiGLU and norms. The measured figure is lower, but it crosses the brief's 25% kernel-sprint threshold on SXROM once requantization is counted.
- Almost all of the per-row cost is `matvec_rescale_rows`: 1,102 cycles per output row on SXROM and 614 on MMC5 **[fit]**. It calls `mul8x8_u`, `mul24x8_u` and `rshift32_round_u_to_i16` per row. On SXROM one rescaled row costs as much as 17 inner MACs. The shared rounding shift `rshift32_round_u_to_i16` costs 292 cycles per call on both mappers. Over the 80-token run it averages 9,761 calls and 2.86M cycles per token **[measured]**, 7.5% of the mean SXROM token (38.14M cycles) and 11.2% of the mean MMC5 token (25.46M).
- Non-MAC work is 76% on top of inner MAC cycles at t = 1 on SXROM (74% on MMC5) and 116% at t = 24 (109% on MMC5). The ~15% planning figure in docs/math.md section 6 is an estimate that this measurement replaces.

## What this implies for a console-native geometry

These are consequences of the fitted per-unit costs above. They are not measured on any other geometry.

1. **Rows are expensive and columns are cheap.** On SXROM a matvec op costs about 63.9 cycles per MAC plus about 1,157 per output row (rescale, zero, finish). For a 64-wide input the per-row cost adds 28% to the MACs. For a 32-wide input it adds 57%. A narrow model therefore pays proportionally more overhead, which is the brief's warning about narrow models, now quantified. The cheapest kernel work that speeds up every geometry is the per-row rescale path (`rshift32_round_u_to_i16`, `mul24x8_u`), not the inner loop, which already runs at the T0 rate.
2. **Context length and query heads are the second budget.** Each cached position costs about 207K cycles per token on SXROM and 111K on MMC5 [fit]. At t = 80 attention work plus softmax is 35% of an SXROM token. Fewer query heads and shorter contexts remove this nearly linearly. Fewer KV heads only shrink the K and V projections.
3. **Nonlinearities are a fixed tax per layer.** RMSNorm costs 187K cycles per call on SXROM and 148K on MMC5. SwiGLU costs 395K and 339K per layer. RoPE costs about 97K (SXROM) and 96K (MMC5) per call after position 0 **[measured]**. Removing a layer removes all of these, not just its weight MACs.
4. **Bank switching and sampling are negligible** (under 0.25% each). Bank layout should be chosen for ROM fit, not speed.
5. **NMI is a flat 6.05% on both mappers** at every context length.

Limitations: the brief's E1 asked for fits on synthetic geometries with two held out. This run uses only the shapes in stories260K, so leave-one-shape-out covers 4 row counts (32, 64, 128, 172) and columns of 16 to 172. It does not test a d = 32 model or a vocabulary other than 512. Building synthetic-geometry ROMs is the next step before these coefficients drive `foundry cost`. Softmax, attention and the zero-column count depend on activations, so they vary with prompt and model. This run used one prompt.
