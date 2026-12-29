# Cycle cost model for the stock cartridges

This page records experiment E1 of the [console-native language model brief](research-briefs/language.md) ([#78](https://github.com/pueo-labs/Tokens4NES/issues/78)). It measures where the stock `stories260K` cartridges spend their cycles routine by routine, fits small linear cost models to those measurements, and checks the models by leaving out each matrix shape or context length in turn.

Every figure here is labeled **[measured]** (counted by the profiler in the Rust NES emulator), **[fit]** (a least-squares coefficient or a prediction from one) or **[predicted]** (a whole-token figure for a geometry that has no ROM). All speed figures come from the stock ROMs on the Rust NES 2.0 emulator with **T2 parity 80/80 exact on both SXROM and MMC5** (greedy preset 0, BOS prompt, every token and CRC-16 compared with the host integer reference). No figure here is a real-hardware claim.

The figures below were measured after the Wave 76 per-row kernels (rounding shift, SXROM quarter-square helper multiplies, MMC5 hardware `mul16x16_u`, docs/math.md section 2.6). [Before and after](#before-and-after-the-wave-76-per-row-kernels) keeps the E1 baseline for comparison. Both runs are T2 80/80 exact on both mappers with identical tokens and CRC.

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
| full op = a*rows*nz + b*rows + c*nz + d | a = 66.26, b = 421.6, c = -51.6, d = 11,039 | a = 48.09, b = 240.9, c = -153.9, d = 15,755 |
| zero accumulators = a*rows + b | 22*rows + 19 (exact) | 22*rows + 25 (exact) |
| finish (bias or MMC5 correction) = a*rows + b | 33*rows + 38 (exact) | 44.8*rows + 55.7 |
| `matvec_rescale_rows` = a*rows + b | 521.1*rows + 666 | 375.2*rows + 575 |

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
| 128x64 | +0.89% | +1.34% |
| 172x64 | -0.82% | -1.25% |
| 32x64 | -0.22% | -0.42% |
| 64x172 | +3.18% | +6.21% |
| 64x64 | -0.30% | -0.42% |

Rescale per row, leave-one-row-count-out: worst 2.89% (SXROM) and 4.66% (MMC5). Zero and finish are within 0.7%. The accumulate-pass fit is unchanged by Wave 76 (the inner loop did not change).

**The 10% target is met for every matvec model that can be identified.** All held-out pass and op shapes are within 6.21%. The worst case is the 64x172 op held out on MMC5, which is the only shape with more columns than rows.

## Attention and context length

Per-token totals against context length t = pos + 1 over t = 1..80 **[measured]**: SXROM 23.08M cycles (12.90 s) at t = 1, 27.73M (15.49 s) at t = 24 and 35.22M (19.68 s) at t = 80. MMC5 16.77M (9.37 s), 20.19M (11.28 s) and 25.85M (14.44 s).

| model, leave-one-t-out over t = 1..80 | SXROM | worst held-out | MMC5 | worst held-out |
|---|---|---:|---|---:|
| token cycles = a*t + b | 135,773*t + 24.39M | 6.57% | 102,388*t + 17.71M | 6.56% |
| token cycles = a*t + b*nnz + c | 104,929*t + 1,293*nnz + 24.19M | 5.80% | 78,538*t + 1,000*nnz + 17.55M | 5.73% |
| attention work = a*t + b*nnz + c | 90,453*t + 856*nnz + 422K | 89% (t=1); 8.7% for t >= 6 | 66,091*t + 584*nnz + 336K | 76% (t=1); 8.6% for t >= 6 |
| softmax per head = a*len + b*nnz + c | 121.6*len + 412.4*nnz + 1,627 | 135% (len=1); 8.8% for len >= 6 | same (no multiplies) | same |
| softmax per head = a*len + b | 367.6*len + 3,244 | 296% | same | same |
| bank switching per token = a*t + b | 972*t + 17,216 | 47% | 792*t + 7,173 | 74% |

`nnz` is the number of nonzero attention probabilities summed over the 40 heads (5 layers x 8 heads). Up to t = 6 every probability is nonzero (nnz = 40t). After that the exp table and byte rounding zero out more and more positions: at t = 80, 2,256 of 3,200 are nonzero.

**The 10% target is met for whole-token cycles against t on both mappers. It is not met for the attention sub-models at short contexts.** Leave-one-t-out at t = 1 to 5 extrapolates a line fitted mostly on longer contexts. The measured attention work bends: it grows fastest per position up to about t = 11, then flatter as the probabilities sparsify. The fits also cannot separate per-position score work from per-nonzero value work while nnz = 40t. Bank switching is not linear in t. It steps at the PRG-RAM bank boundaries in `kv_select_slot` (positions 12, 36 and 60), where the per-position loops start switching banks for real instead of taking the early return in `mapper_set_ram_bank`. It is at most 0.2% of a token, so this failure does not matter for budgeting.

The marginal cost per cached position from the token fit is **135.8K cycles on SXROM and 102.4K on MMC5 [fit]**, or 3,394 and 2,560 cycles per head-position over 40 heads. That covers scores, softmax, value sums, KV slot selection and the NMI share. Before Wave 76 it was 206.8K and 110.5K: the attention score and value loops call `mul8x8_u` and the rounding shift for every head-position, so the SXROM quarter-square multiply removed a third of the per-position cost. The brief estimated 255K and about 5,350 per head-position on SXROM from bank-averaged speeds, and 3,300 on MMC5.

## Where a token's cycles go [measured, matvec split fit]

The matvec accumulate time is measured. Its split into inner MACs and per-column overhead uses the fitted pass model, and the per-pass row absorbs the intercept and fit residual, so every column sums to the measured total. Every other row is measured directly.

| part | SXROM t=1 | SXROM t=24 | SXROM t=80 | MMC5 t=1 | MMC5 t=24 | MMC5 t=80 |
|---|---:|---:|---:|---:|---:|---:|
| matvec inner MAC (a*rows*nz) | 68.4% | 58.1% | 46.3% | 66.4% | 56.2% | 44.4% |
| matvec per-column (b*nz + c*cols) | 1.6% | 1.4% | 1.1% | 1.3% | 1.2% | 1.0% |
| matvec per-pass fixed and residual | -0.3% | -0.3% | -0.2% | -0.1% | -0.3% | -0.2% |
| matvec per-row (zero, finish, rescale) | 8.8% | 7.4% | 5.8% | 9.3% | 7.8% | 6.1% |
| activation requantization | 4.4% | 3.7% | 2.9% | 5.2% | 4.3% | 3.4% |
| bank switching (`mapper_set_*`) | 0.06% | 0.16% | 0.26% | 0.03% | 0.13% | 0.27% |
| RMSNorm | 4.2% | 3.4% | 2.7% | 4.4% | 3.6% | 2.9% |
| softmax | 0.2% | 1.8% | 3.7% | 0.2% | 2.5% | 5.1% |
| RoPE (skipped at pos 0) | 0.0% | 1.9% | 1.5% | 0.0% | 1.8% | 1.4% |
| SwiGLU (SiLU) | 4.8% | 4.0% | 3.2% | 5.0% | 4.2% | 3.3% |
| sampling (greedy argmax) | 0.16% | 0.14% | 0.10% | 0.23% | 0.20% | 0.14% |
| attention scores, V sum, KV store, call setup | 1.3% | 11.9% | 26.3% | 1.5% | 11.9% | 25.9% |
| other glue (embedding, residual, copies, runtime) | 0.4% | 0.3% | 0.2% | 0.5% | 0.4% | 0.3% |
| NMI (video, audio, input) | 6.0% | 6.1% | 6.1% | 6.0% | 6.1% | 6.1% |
| **total cycles** | 23.08M | 27.73M | 35.22M | 16.77M | 20.19M | 25.85M |
| **seconds per token (T2 80/80)** | 12.90 | 15.49 | 19.68 | 9.37 | 11.28 | 14.44 |

Overhead around the multiply at t = 1 **[measured, fit split]**:

- Per-row and per-column work is 13.3% of matvec time on SXROM and 13.8% on MMC5 (accumulate plus zero, finish and rescale), down from 22.1% and 19.2% before Wave 76. If the requantization that feeds each matvec is counted as matvec time, the figures are 17.8% and 19.3% (28.6% and 24.8% before). Both are now below the brief's 25% kernel-sprint threshold.
- Most of the per-row cost is still `matvec_rescale_rows`: 521 cycles per output row on SXROM and 375 on MMC5 **[fit]**, down from 1,102 and 614. It calls one 8x8 product, `mul24x8_u` and `rshift32_round_u_to_i16` per row. On SXROM one rescaled row now costs as much as 8 inner MACs (17 before). The shared rounding shift costs 128 cycles per call on both mappers (293 before). Over the 80-token run it averages 9,761 calls and 1.25M cycles per token **[measured]** (2.86M before), 4.2% of the mean SXROM token (29.89M cycles) and 5.7% of the mean MMC5 token (21.85M).
- Non-MAC work is 46% on top of inner MAC cycles at t = 1 on SXROM (51% on MMC5) and 72% at t = 24 (78% on MMC5), down from 76% and 74% at t = 1. The ~15% planning figure in docs/math.md section 6 is an estimate that this measurement replaces.

## What this implies for a console-native geometry

These are consequences of the fitted per-unit costs above. They are not measured on any other geometry.

1. **Rows cost more than columns.** On SXROM a matvec op costs about 63.9 cycles per MAC plus about 576 per output row (rescale, zero, finish), down from about 1,157 before Wave 76. For a 64-wide input the per-row cost adds 14% to the MACs (28% before). For a 32-wide input it adds 28% (57% before). A narrow model still pays proportionally more overhead, which is the brief's warning about narrow models. The per-row rescale path has had its first kernel pass; the inner loop already runs at the T0 rate.
2. **Context length and query heads are the second budget.** Each cached position costs about 136K cycles per token on SXROM and 102K on MMC5 [fit]. At t = 80 attention work plus softmax is 30% of an SXROM token and 31% of an MMC5 token. Fewer query heads and shorter contexts remove this nearly linearly. Fewer KV heads only shrink the K and V projections.
3. **Nonlinearities are a fixed tax per layer.** RMSNorm costs 113K cycles per call on SXROM and 89K on MMC5 (187K and 148K before Wave 76). SwiGLU costs 222K and 168K per layer (395K and 339K). RoPE costs about 53K (SXROM) and 37K (MMC5) per call after position 0 (97K and 96K) **[measured]**. Removing a layer removes all of these, not just its weight MACs.
4. **Bank switching and sampling are negligible** (under 0.3% each). Bank layout should be chosen for ROM fit, not speed.
5. **NMI is a flat 6.05% on both mappers** at every context length.

Limitations: the brief's E1 asked for fits on synthetic geometries with two held out. This run uses only the shapes in stories260K, so leave-one-shape-out covers 4 row counts (32, 64, 128, 172) and columns of 16 to 172. It does not test a d = 32 model or a vocabulary other than 512. The [synthetic geometries](#synthetic-geometries) section below tests these coefficients on 49 other shapes. Softmax, attention and the zero-column count depend on activations, so they vary with prompt and model. This run used one prompt.

## Synthetic geometries

The fits above saw only stories260K shapes. This section runs the same cartridge kernels on shapes the stock model does not have and asks whether the E1 coefficients carry over before the geometry search (E4) relies on them. It was measured on the current kernels: the Wave 76 per-row kernels and the Wave 80 single-rounding quantizer (stock ROMs `99a1d1e7d0e67e05` and `00627d21babba589`).

### Method

`tokens4nes-cli profile-synth` links a small test harness around the unmodified kernels: `test/cost/synth_sxrom.s` and `test/cost/synth_mmc5.s` with the shared glue in `test/cost/synth_body.inc`, linked with the real `cfg/sxrom.cfg` and `cfg/mmc5.cfg`. The harness is test glue only and is never part of a cartridge, and its image is written to `build/profile/synth/`. For each job the host writes seeded weights into PRG-ROM banks of the linked image, writes a job descriptor and inputs into PRG-RAM, boots the image in the Rust NES emulator with the same routine profiler as `profile`, and reads results back. NMI stays disabled. Cycles are the profiler's per-call samples, counted exactly as for the stock ROMs (JSR and RTS included, matvec ops grouped as zero, passes, finish and rescale).

- **Matvec grid.** Rows and columns each in {16, 32, 48, 64, 96, 128, 172}: 49 shapes, 3 target zero-column fractions (0, 0.25, 0.5), 2 seeds, so 294 ops per mapper. Weight and per-row scale bytes are drawn from the shipped stories260K tables, so their magnitudes and the carry and page-crossing cycles they cause follow the real distribution. Activations are rounded Gaussian int8 (sd 40) with one element at +/-127, plus the forced zero columns. Each op is split into passes that fit one 16 KiB bank window, the same constraint the cartridge has (two passes for 96x172, for 128 rows with more than 128 columns and for 172 rows with more than 95 columns). The rescale uses m_x in 128..255, e_x in 12..14 and out_q = 11, which gives a mean right shift of 10.3 per row.
- **Vector kernels.** `quantize_vec_i16` and `swiglu_q11` at lengths {16, 24, 32, 48, 64, 96, 128, 172} (quantize at three input spreads), `rope_inplace` at 1, 2, 3, 4, 6 and 8 groups of 8 dimensions (position 17), and `softmax_u8` at 13 lengths from 1 to 84 at three score spreads, which varies the number of nonzero probabilities.
- **Parity.** Every synthetic op is compared with `IntTransformer::matvec_qsq_kernel` (24-bit accumulators) and `matvec_rescale_raw` (int16 outputs), and every vector call with the matching Rust integer reference function. The run stops on the first mismatch. All 294 ops and 77 vector calls per mapper were exact. This is kernel-level parity on synthetic inputs, not a parity tier for any model.
- **Stock overlap.** The command also profiles the stock ROMs in-process (80 tokens, T2 80/80 exact on both mappers here), so the stock-only E1 fit, the stock ops and the synthetic ops come from the same emulator and profiler.

Reproduce (about 4 minutes of host time on a loaded machine with 80 stock tokens; `--quick` runs a 3x3 grid in seconds):

    tokens4nes-cli build-all
    tokens4nes-cli profile-synth --seeds 2 --stock-tokens 80

The JSON report (`build/profile/synth-geometry.json`) holds every synthetic op and vector call, all coefficients, every held-out group and the full prediction breakdowns.

### The E1 stock fit on synthetic shapes [fit vs measured]

The E1 op model (a*rows*nz + b*rows + c*nz + d, fitted on stock ops: SXROM a = 67.75, b = 326.1, c = -146.0, d = 17,088) predicting each synthetic shape's total cycles. Rows down, columns across, error in percent:

SXROM:

| rows \ cols | 16 | 32 | 48 | 64 | 96 | 128 | 172 |
|---|---:|---:|---:|---:|---:|---:|---:|
| 16 | +45.4 | +20.7 | +10.4 | +3.9 | -3.1 | -6.8 | -9.9 |
| 32 | +17.1 | +8.1 | +3.7 | +1.6 | -1.1 | -2.4 | -3.6 |
| 48 | +7.1 | +3.3 | +1.2 | +0.6 | -0.4 | -1.0 | -1.5 |
| 64 | +1.2 | +0.9 | +0.4 | +0.2 | 0.0 | -0.1 | -0.3 |
| 96 | -4.2 | -2.1 | -1.0 | -0.4 | +0.2 | +0.6 | +0.8 |
| 128 | -6.3 | -3.4 | -1.7 | -0.3 | +0.6 | +1.1 | +1.7 |
| 172 | -8.9 | -4.1 | -2.1 | -1.1 | +0.3 | +0.9 | +1.6 |

MMC5 (a = 48.89, b = 189.3, c = -203.6, d = 18,927):

| rows \ cols | 16 | 32 | 48 | 64 | 96 | 128 | 172 |
|---|---:|---:|---:|---:|---:|---:|---:|
| 16 | +68.0 | +31.4 | +15.7 | +5.8 | -5.2 | -11.0 | -15.7 |
| 32 | +26.8 | +12.6 | +5.9 | +2.0 | -2.2 | -4.0 | -5.9 |
| 48 | +11.5 | +5.6 | +2.1 | +1.1 | -0.7 | -1.7 | -2.6 |
| 64 | +2.3 | +1.6 | +0.8 | -0.1 | +0.2 | -0.3 | -0.8 |
| 96 | -4.8 | -2.5 | -1.4 | -0.5 | +0.5 | +0.7 | +1.1 |
| 128 | -8.6 | -4.6 | -2.2 | -0.2 | +0.8 | +1.6 | +2.5 |
| 172 | -12.0 | -5.4 | -2.5 | -1.6 | +0.5 | +1.5 | +2.5 |

**The E1 fit does not meet the 10% target off the stock shapes.** It holds 45 of 49 shapes on SXROM (mean absolute 4.1%) and 40 of 49 on MMC5 (mean 6.2%). It fails where ops are small: 16x16 is over-predicted by 45% on SXROM and 68% on MMC5. The cause is the intercept. Stock ops are all large, so the fit trades per-row cost (b = 326 on SXROM, 189 on MMC5, against about 577 and 459 measured below) for a 17.1K or 18.9K fixed cost per op, and a negative per-column term. With 64 or more rows and 32 or more columns it stays within 4.1% on SXROM and 5.4% on MMC5. Errors by zero fraction are all within 1.0%. The stock pass model and the stock rescale model extrapolate well: their totals over all synthetic passes and rescales are off by -0.2% and +2.2% on SXROM and by -1.7% and +2.9% on MMC5.

### Refit with an identifiable rows*cols term [fit]

Fitted on the 294 synthetic ops plus the 3,120 stock ops of the 80-token run. "Relative" weighting divides each row by its measured cycles, so small and large shapes count equally. Errors are the held-out group's total cycles, fitted on everything else.

| model | mapper | coefficients | leave-one-shape-out worst (mean) | leave-one-row-count-out worst | leave-one-col-count-out worst |
|---|---|---|---:|---:|---:|
| a*rows*nz + b*rows + c*nz + d, relative | SXROM | 63.75, 570.7, 125.9, 437 | 2.06% (0.35%) | 0.90% | 0.84% |
| same | MMC5 | 44.56, 450.8, 100.5, 446 | 2.77% (0.62%) | 1.59% | 1.83% |
| a*rows*nz + b*rows*cols + c*rows + d*nz + e*cols + f, relative | SXROM | 64.31, -0.60, 576.9, 76.4, 52.6, -55 | 0.99% (0.23%) | 0.79% | 0.93% |
| same | MMC5 | 45.30, -0.80, 458.5, 46.5, 57.6, -89 | 1.57% (0.41%) | 1.16% | 2.00% |
| same two forms, ordinary least squares | SXROM / MMC5 | (see JSON) | 4.8% / 9.3% (16x16) | 1.10% / 1.97% | 1.23% / 2.62% |
| brief form a*rows*cols + b*rows + c*cols + d, relative, dense ops only | SXROM / MMC5 | 55.8, 997, 218, -5,396 / 38.7, 771, 168, -3,952 | 24.8% / 25.7% (172x16) | 3.6% / 3.7% | 22.5% / 22.5% |
| brief form, all ops | SXROM / MMC5 | | 26% / 26% | 24% / 23% | 35% / 35% |

What this shows:

- **The 10% target holds for the refit.** Every held-out shape, row count and column count is within 2.8% on both mappers with the nz forms and relative weighting. With ordinary least squares the worst held-out shape is 16x16 on MMC5 at 9.3%, just inside the target, because large ops dominate the fit.
- **The rows*cols term is now identifiable and is about zero** (-0.6 cycles on SXROM, -0.8 on MMC5). A skipped zero column costs nothing per row. It costs about 53 to 58 cycles for the column loop (the e*cols term), and a nonzero column costs another 46 to 76 for stub patching. The brief's rows*cols form has no nz term and misses whenever activations have zero columns. Even on dense ops it reaches 25 to 26% on narrow shapes, so `foundry cost` should use the nz form.
- **Per-MAC cost matches the bare kernel.** 64.3 cycles per MAC on SXROM against 64.45 in `sim65` (docs/math.md 3.4), and 45.3 on MMC5 against the 46 estimate there.
- **Per output row** a full op costs about 571 to 577 cycles on SXROM and 451 to 459 on MMC5 [fit], half of the 1,160 and 700 measured on the kernels before Wave 76. Rescale alone is 517.9*rows - 6 on SXROM and 371.7*rows - 21 on MMC5 [fit, synthetic], within 0.7% and 0.9% of the stock per-row figures (521.1 and 375.2). The rescale cost depends on the shift: 361.0 + 15.4*shift cycles per row on SXROM and 212.4 + 15.6*shift on MMC5 [fit], about 15 cycles per bit in `rshift32_round_u_to_i16` (25 before Wave 76). Real models with other scale exponents will move this term.

### sim65 and in-ROM cycles

Both the synthetic harness and the stock profile run in the Rust emulator with NMI time excluded from routine samples, so the comparison is direct. Fitted on synthetic ops only, the full relative model predicts the in-ROM stock op totals within 0.6% on SXROM (128x64 +0.5%, 172x64 -0.4%, 32x64 -0.3%, 64x172 +0.2%, 64x64 -0.4%) and within 0.8% on MMC5. Inner loops run from the same RAM stubs in both, and the bank switches between W2 passes are outside the op samples in both, so no correction is needed at op level. The SXROM per-MAC coefficient agrees with the T0 `sim65 -c` figure to 0.2%. Outside the ops, NMI is 6.1% of every stock token and bank switching at most 0.2% [measured]; the token predictions below apply the NMI share as a factor.

### Vector kernels [fit, synthetic]

| kernel | SXROM | MMC5 | worst held-out length | stock-only fit on synthetic calls | synthetic fit on stock calls |
|---|---|---|---:|---:|---:|
| `quantize_vec_i16` (len) | 381.1*len + 129 | 382.4*len + 127 | 1.7% / 1.7% | +4.4% / +4.1% total | -4.2% / -3.9% total |
| `swiglu_q11` (len) | 1,298.0*len - 153 | 982.6*len - 163 | 3.0% / 4.5% | not identifiable (stock has len 172 only) | +0.4% / +0.3% |
| `rope_inplace` (groups of 8 dims) | 8,958*g - 119 | 6,200*g - 114 | 3.5% / 5.6% | -0.4% / -0.1% | +0.8% / +0.5% |
| `softmax_u8` (len, nnz) | 128.9*len + 466.3*nnz + 495 | same within 1 cycle | 17.7% (len 1) | -0.5% total, 151% at len 1 | +5.3% / +5.3% |

Quantize cost depends on the input spread as well as the length: single held-out calls differ from the line by up to 6.5%. The Wave 80 quantizer runs the same code on both mappers, so its two lines agree within 1.3 cycles per element. Softmax has the same short-length bend as the stock fit; its totals agree within 5.3%.

### Whole-token predictions for candidate geometries [predicted]

These are model predictions. No ROM exists for any candidate except stock, so none has a parity tier. Composition per token, per mapper:

- matvec ops from the full relative fit above, with every op from the geometry (Q, K, V, Wo, W1, W3, W2 per layer and the tied classifier as 128-row chunks) and the stock nonzero-column fraction 0.966;
- 7 quantize calls per layer plus one (two RMSNorm tails, K, V, Q, attention output, SwiGLU output) from the synthetic fit;
- SwiGLU and RoPE from the synthetic fits (RoPE skipped at t = 1);
- softmax per head from the synthetic fit, with nonzero probabilities per head-position taken from the stock run at the same t;
- attention glue from the stock fit (a*t + b*nnz over 40 head-positions per position, c over 5 layers), plus, for head width above 8, an extrapolated per-dimension cost: about 106 cycles of score-loop glue and 90.5 of value-loop glue per element counted from `src/model/forward.inc`, plus two `mul8x8_u` calls (86.9 cycles each on SXROM and 28.0 on MMC5, measured in the stock profile: inclusive of the SXROM quarter-square core, without the caller's JSR);
- RMSNorm at the stock per-call cost scaled by d/64 (the kernel is fixed at 64 elements, so this is an assumption), sampling scaled by V/512, other glue by L*d, bank switching by L;
- divided by (1 - 0.061) for NMI.

Check against the stock ROM [predicted vs measured, T2 80/80]: SXROM t = 1 23.66M against 23.16M measured (+2.2%), t = 24 27.41M against 27.81M (-1.4%), t = 80 34.91M against 35.01M (-0.3%). MMC5 +2.1%, -1.5% and -0.3%. The worst token over t = 1..80 is +2.2% on SXROM and +2.1% on MMC5, both at t = 1.

| candidate (brief section 4.2) | V | d | L | heads x width / KV | FFN | SXROM t = 1 | SXROM t = 24 | MMC5 t = 1 | MMC5 t = 24 | brief estimate at t = 24 (SXROM / MMC5) |
|---|---:|---:|---:|---|---:|---:|---:|---:|---:|---|
| A stories260K (measured: 12.94 / 15.54 / 9.48 / 11.42 s) | 512 | 64 | 5 | 8x8 / 32 | 172 | 13.2 s | 15.3 s | 9.7 s | 11.3 s | 20.5 / 14.3 |
| B A with V = 256 | 256 | 64 | 5 | 8x8 / 32 | 172 | 12.5 s | 14.6 s | 9.2 s | 10.7 s | 19.5 / about 13.5 |
| C deep-thin | 256 | 48 | 8 | 6x8 / 16 | 128 | 12.0 s | 14.5 s | 8.9 s | 10.7 s | 18.0 / n/c |
| E fast, 2 heads | 256 | 48 | 4 | 2x24 / 24 | 128 | 6.4 s | 7.5 s | 4.8 s | 5.5 s | 8.3 / n/c |
| H tiny | 128 | 32 | 4 | 2x16 / 16 | 96 | 3.6 s | 4.4 s | 2.7 s | 3.3 s | 4.3 / n/c |
| cn1 proposal | 256 | 64 | 4 | 2x32 / 32 | 128 | 8.6 s | 10.0 s | 6.3 s | 7.3 s | 11.7 / 8.3 |

All candidate seconds per token in this table are **[predicted]**; only the stock row in parentheses is measured (T2 80/80 on both mappers, Wave 80 ROMs). The brief's estimates were made for the kernels before Wave 76. On the current kernels the predictions are below them for every candidate at t = 24 on SXROM except H, which is 2% above: E by 9%, cn1 by 14%, C by 20%. Before Wave 76 the same model predicted H 40%, E 20% and cn1 10% slower than the brief, because its flat cost per weight MAC undercounted per-row work; Wave 76 halved that work. The predicted cn1 speedup over stock at t = 24 is 1.52x on SXROM and 1.53x on MMC5, against the brief's 1.75x. The per-row term (577 cycles per output row on SXROM) is 19% of the predicted matvec cycles for H, against 11% for stock (32% and 20% before Wave 76).

### Limitations

- The matvec, quantize, SwiGLU, RoPE and softmax costs are measured on synthetic shapes. Attention scores and value sums are inlined in `forward_pass` with head width 8, so no other head width can be run without new kernel code. Their cost for width 16 to 32 is extrapolated from a source count, and it is a large share of the E and cn1 predictions (1.9M and 2.4M cycles at t = 24 on SXROM). RMSNorm is fixed at 64 elements and is scaled linearly.
- The rescale per-row cost depends on scale exponents, and the zero-column count, softmax density and attention density depend on the model and prompt. Candidates reuse stock densities.
- Data-dependent costs use stock weight bytes and a Gaussian activation shape; a trained console-native model may differ. The rescale shift alone moves about 15 cycles per row per bit.
- The predictions assume the stock forward structure (two RMSNorms per layer, SwiGLU, tied classifier in 128-row chunks, one KV slot per position). MQA, experts or recurrent blocks change that structure and are not modeled.
- Cartridge-level checks of any candidate require building it with full T0 to T3 parity on both mappers.

## Before and after the Wave 76 per-row kernels

The [synthetic-geometry](#synthetic-geometries) coefficients and predictions above were rerun with `profile-synth` on the Wave 80 ROMs, which carry these kernels. The per-row op term fell from about 1,160 to 577 cycles on SXROM and from 700 to 459 on MMC5, and narrow candidates gained the most: H at t = 24 went from 6.0 s to 4.4 s predicted on SXROM, stock from 19.4 s to 15.3 s.

Same prompt, same 80 tokens, same profiler. Tokens and CRC are identical and T2 is 80/80 exact on both mappers in both runs **[measured]**. The E1 baseline is ROM SHA-256 `9064efdb6408d37f` (SXROM) and `d730b3d8ff70f3df` (MMC5). After: `d0e47fa22e3a71f2` and `291bc69030b6f2df`.

| routine, inclusive cycles per call | SXROM before | SXROM after | MMC5 before | MMC5 after |
|---|---:|---:|---:|---:|
| `rshift32_round_u_to_i16` | 292.9 | 128.2 | 292.9 | 128.4 |
| `rshift32_round_s_to_i16` | 349.8 | 171.6 | 349.8 | 172.0 |
| `mul8x8_u` | 202.2 | 92.9 | 34.0 | 34.0 |
| `mul24x8_u` | 405.7 | 183.0 | 93.0 | 93.0 |
| `mul16x16_u` | 782.5 | 350.6 | 767.5 | 124.0 |
| `matvec_rescale_rows`, per row [fit] | 1,101.9 | 521.1 | 613.9 | 375.2 |
| `quantize_vec_i16` | 51,098 | 28,086 | 28,361 | 23,971 |
| `rmsnorm_quant` | 187,517 | 112,720 | 148,207 | 88,950 |
| `swiglu_q11` | 394,813 | 222,332 | 338,734 | 168,407 |

| per token | SXROM before | SXROM after | MMC5 before | MMC5 after |
|---|---:|---:|---:|---:|
| t = 1 | 27.83M (15.55 s) | 23.08M (12.90 s) | 19.41M (10.85 s) | 16.77M (9.37 s) |
| t = 24 | 34.88M (19.49 s) | 27.73M (15.49 s) | 23.68M (13.23 s) | 20.19M (11.28 s) |
| t = 80 | 46.24M (25.84 s) | 35.22M (19.68 s) | 29.81M (16.66 s) | 25.85M (14.44 s) |
| mean over t = 1..80 | 38.14M | 29.89M (-21.6%) | 25.46M | 21.85M (-14.2%) |

`mul24x8_u` is called 535,684 times instead of 737,596 because `quantize_vec_i16` now multiplies |vn| < 256 with one 8x8 product.

## Before and after the Wave 80 single-rounding quantizer

The measurements above were taken on the Wave 76 ROMs. Wave 80 replaces the two-rounding activation quantizer with exact division and one rounding (docs/math.md 2.2), which changes the generated tokens, so the stock 80-token run now produces a different text. Same prompt, same profiler, 80 tokens, T2 80/80 exact on both mappers in both runs **[measured]**. Before: ROM SHA-256 `d0e47fa22e3a71f2` (SXROM) and `291bc69030b6f2df` (MMC5). After: `99a1d1e7d0e67e05` and `00627d21babba589`. The after ROMs also carry the Wave 80 commit-claim fix for sampler-frame cancellation (docs/verification.md), which adds 5 to 30 cycles per generated token on SXROM and at most 2,700 on MMC5 over this run; without it the quantizer change alone measured the same rows to the precision shown.

| quantizer, 80 tokens | SXROM before | SXROM after | MMC5 before | MMC5 after |
|---|---:|---:|---:|---:|
| `quantize_vec_i16`, inclusive cycles per call (2,880 calls) | 28,086 | 28,018 | 23,971 | 28,018 |
| `quantize_vec_i16`, cycles per element (327,040 elements) | 247.3 | 246.7 | 211.1 | 246.7 |
| `quantize_vec_i16`, cycles per token | 1.011M | 1.009M | 0.863M | 1.009M |
| `rmsnorm_quant`, inclusive cycles per call | 112,720 | 112,023 | 88,950 | 92,012 |

The division uses no multiplier, so both mappers now run the same quantizer code at the same cost. SXROM is unchanged within 0.3%; MMC5 pays 146K cycles per token, about 0.7% of its mean token, for the exact rounding. `mul8x8_u` is called 1,675,198 times instead of 1,889,505 because the quantizer no longer uses it.

| per token | SXROM before | SXROM after | MMC5 before | MMC5 after |
|---|---:|---:|---:|---:|
| t = 1 | 23.08M (12.90 s) | 23.16M (12.94 s) | 16.77M (9.37 s) | 16.97M (9.48 s) |
| t = 24 | 27.73M (15.49 s) | 27.81M (15.54 s) | 20.19M (11.28 s) | 20.44M (11.42 s) |
| t = 80 | 35.22M (19.68 s) | 35.01M (19.56 s) | 25.85M (14.44 s) | 25.90M (14.47 s) |
| mean over t = 1..80 | 29.89M | 29.76M | 21.85M | 21.92M |

Whole-token totals mix the quantizer cost with different activations (zero columns skipped by the matvec) and a different token stream, so only the routine rows above isolate the quantizer change.

## Exact early stop for losing vocabulary rows (#158, dropped)

Issue [#158](https://github.com/pueo-labs/Tokens4NES/issues/158) asked whether deterministic greedy selection at the tied 512x64 vocabulary head can reject guaranteed-losing rows early using precomputed per-block weight bounds, finishing at most 10% of full rows with zero changed winners and a net 6502 cycle saving before writing any 6502 prototype. Reproduce on the host integer reference with:

    cargo t4n vocab-early-stop

First, measure the head share. In the 70-token stock profile ([docs/eval-receipts.json](eval-receipts.json)), the entire LM head accounts for **8.88% of SXROM cycles and 8.61% of MMC5 cycles [measured]**. Even eliminating the entire LM head cannot save more than that fraction of a token.

Evaluating the previous winner first and visiting remaining rows in cartridge order with exact integer Q6.9 monotonic upper bounds (keeping lowest-token-ID tie order, with unit-tested equal-score, negative-extreme, and near-tie controls) matched the unmodified greedy reference on **240/240 stock prompt positions** (`RECEIPT_PROMPTS`, 48 steps each) and **394/394 held-out passage positions** (`test/corpus/short-passages.txt`), with **0 changed winners**:

| Split | Config (`block_len`, bound, `prev_first`) | Complete rows | MACs run | Bytes read (base 33,792) | Est. SXROM head delta | Est. MMC5 head delta | Zero-overhead MAC ceiling (SXROM tok) |
|---|---|---:|---:|---:|---:|---:|---:|
| Stock 5 prompts (240) | `16`, `block_max_w_u8`, `true` | 143.7 (28.1%) | 80.8% | 30,534 | -51.53% | -51.98% | +1.71% |
| Stock 5 prompts (240) | `8`, `block_max_w_u8`, `true` | 26.2 (5.1%) | 68.0% | 36,329 | -137.08% | -124.69% | +2.84% |
| Stock 5 prompts (240) | `8`, `block_max_w_u8`, `false` | 58.4 (11.4%) | 74.4% | 38,787 | -152.61% | -140.18% | +2.27% |
| Stock 5 prompts (240) | `8`, `dual_maxw_l1w`, `true` | 23.4 (4.6%) | 65.8% | 60,956 | -227.15% | -199.77% | +3.04% |
| Held-out (394) | `16`, `block_max_w_u8`, `true` | 161.2 (31.5%) | 81.7% | 30,841 | -52.89% | -53.41% | +1.62% |
| Held-out (394) | `8`, `block_max_w_u8`, `true` | 29.5 (5.8%) | 68.6% | 36,520 | -138.04% | -125.71% | +2.79% |
| Held-out (394) | `8`, `block_max_w_u8`, `false` | 53.0 (10.4%) | 73.4% | 38,393 | -149.95% | -137.51% | +2.36% |
| Held-out (394) | `8`, `dual_maxw_l1w`, `true` | 24.5 (4.8%) | 66.0% | 61,032 | -227.36% | -200.05% | +3.02% |

**Decision: drop; do not port to 6502.** Although `block_len = 8` with `prev_winner_first` clears the 10% complete-row bar (5.1% stock, 5.8% held-out) with 0 changed winners and small temporary RAM (40 bytes plus a 4 KiB ROM bound table), losing rows still execute 68% of MACs on average before rejecting, read more total bytes (36,329 vs 33,792), and trigger roughly 2,780 Q6.9 bound rescales per token (521 cycles each on SXROM, 375 on MMC5) plus per-block bound multiplies and row-major bank crossings. Bookkeeping makes the LM head 1.5x to 3.3x slower on both mappers, and even an impossible zero-overhead oracle at 68% MACs would save under 2.9% of a whole token. The stock column-major LM head stays unchanged.

## Group-major ternary op fit and candidate predictions (#149)

Issue [#149](https://github.com/pueo-labs/Tokens4NES/issues/149) replaces the stale row-major lookup price (`25.4` to `26.4` accumulator cycles/weight; `c_w = 72` to `73` in the language brief) with measured 6502 group-major 4-trit (`81`-entry LUT) and 3-trit (`27`-entry LUT) lookup fits in `synth_geometry.rs` (Wave 81, `cargo t4n ternary-cost-check` and `cargo t4n profile-synth`, kernel-level parity on the Rust NES 2.0 emulator; no ternary cartridge ROM exists yet and no parity tier is claimed for whole-token predictions).

### Fitted 6502 coefficients and held-out validation [fit vs measured]

Fitted by relative least squares over the 16-shape synthetic 6502 grid (`rows`, `cols` in `{32, 64, 128, 172}`, `groups = ceil(cols / group)`, 100% row-sum, LUT, and bank-switch parity on both mappers, plus `4/4` fail-closed planted negative controls for weight bit-flip, LUT byte corruption, sign swap, and `width = 257` accumulator overflow):

| mapper | layout | build (`a*g + b`) | dot+store (`a*r*g + b*r + c*g + d`) | shape-out worst | row-out worst | col-out worst | held-out 512x64 / 512x172 |
|---|---|---|---:|---:|---:|---:|---:|
| SXROM | Group-major, 4 trits | `4401.59*g + 7.0` | `26.49*r*g + 41.7*r - 6.4*g + 45.1` | 0.354% | 0.463% | 0.185% | +0.69% / +0.46% |
| SXROM | Group-major, 3 trits | `1544.94*g + 18.2` | `26.26*r*g + 41.0*r - 7.0*g + 53.6` | 0.628% | 0.755% | 0.305% | +0.75% / +0.56% |
| MMC5 | Group-major, 4 trits | `4400.86*g + 13.7` | `26.49*r*g + 41.7*r - 6.4*g + 45.2` | 0.351% | 0.463% | 0.169% | +0.68% / +0.47% |
| MMC5 | Group-major, 3 trits | `1544.39*g + 25.0` | `26.26*r*g + 41.0*r - 7.0*g + 53.6` | 0.629% | 0.755% | 0.288% | +0.74% / +0.57% |

Every held-out shape, row count, column count, and 512-row head extrapolation clears the `<= 2.0%` gate in [#149](https://github.com/pueo-labs/Tokens4NES/issues/149) by more than 2.6x on both mappers.

### Per-row scaling and candidate predictions at t = 24 [predicted]

Adding the Wave 80 measured `matvec_rescale_rows` fit (`517.9*rows - 6` SXROM, `371.7*rows - 21` MMC5 [fit]) gives the conservative full block-float ternary layer cost; a shift-only power-of-2 rescale (`80*rows` [estimate]) gives the lower bound. Sharing the input-dependent LUT across `Q/K/V` and `W1/W3` and picking the cheaper of 3-trit or 4-trit per layer yields:

| candidate (t = 24) | mapper | int8 [predicted] | ternary-FFN (full rescale, shared LUT) | ternary-FFN (shift est., shared LUT) | all-ternary (full rescale, shared LUT) | all-ternary (shift est., shared LUT) | all-ternary `c_w` (full / shift) |
|---|---|---:|---:|---:|---:|---:|---:|
| A stories260K | SXROM | 15.61 s | 10.63 s (1.47x) | 10.10 s (1.55x) | 7.75 s (2.01x) | 6.84 s (2.28x) | 19.89 / 13.96 cyc/w |
| A stories260K | MMC5 | 11.52 s | 8.35 s (1.38x) | 8.00 s (1.44x) | 6.51 s (1.77x) | 5.90 s (1.95x) | 17.91 / 13.96 cyc/w |
| **cn1 proposal** | **SXROM** | **10.26 s** | **7.33 s (1.40x)** | **7.00 s (1.47x)** | **5.37 s (1.91x)** | **4.77 s (2.15x)** | **21.06 / 14.90 cyc/w** |
| **cn1 proposal** | **MMC5** | **7.53 s** | **5.68 s (1.33x)** | **5.45 s (1.38x)** | **4.43 s (1.70x)** | **4.03 s (1.87x)** | **19.00 / 14.90 cyc/w** |
| F ternary 2x-wide | SXROM | 31.88 s | 18.23 s (1.75x) | 17.28 s (1.85x) | 13.29 s (2.40x) | 11.90 s (2.68x) | 16.08 / 12.22 cyc/w |
| F ternary 2x-wide | MMC5 | 23.10 s | 14.32 s (1.61x) | 13.69 s (1.69x) | 11.19 s (2.07x) | 10.26 s (2.25x) | 14.79 / 12.22 cyc/w |

At `cn1`, the E5 ternary-FFN arm clears the `1.3x` speedup kill rule on both SXROM (`1.40x` to `1.47x`) and MMC5 (`1.33x` to `1.38x`) even while paying full Wave 80 block-float per-row rescaling. Re-pricing `F` (`2x` wider ternary) cuts its predicted SXROM latency from the brief's `28.7 s` estimate to `11.9` to `13.3 s`. Quality at `d = 64` remains an open experimental question for E5; these figures only establish the measured 6502 cycle price.
