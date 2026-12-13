# Harness Engineering, 6502 Performance Optimization, and LLM Evaluations

This report documents the empirical ML evaluations, 6502 cycle profiling, bit-exact kernel optimizations, modern 2025/2026 small-language-model (SLM) decoding bake-offs, constrained agent harness architecture, independent MesenCE 2.2.1 verification harness, and security audit performed on Tokens4NES (`stories260K`, int8, pure 6502 on cart, pure Rust on host).

All raw machine-readable numbers are recorded in [docs/eval-receipts.json](eval-receipts.json) and reproduced via:

```bash
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- eval --out docs/eval-receipts.json
```

---

## 1. Held-Out Language Modeling Fidelity (Eval 1)

Evaluated teacher-forced across the 8 fixed project regression passages (394 token positions, 814 UTF-8 bytes) disjoint from the 5 receipt prompts:

| Metric | Float32 Reference (`stories260K.bin`) | Int8 6502 Model (Tokens4NES) | Delta / Gate |
| --- | ---: | ---: | --- |
| Cross-Entropy (nats) | `1.7441` | `1.7469` | `+0.0028` |
| Perplexity (PPL) | `5.721` | `5.737` | `+0.016` (negligible quantization loss) |
| Bits Per Byte (BPB) | `1.218` | `1.220` | `+0.002` |
| Top-1 Token Agreement | 100.00% | **94.42%** (`372/394`), 95% passage bootstrap 93.53% to 95.32% | smoke test only |
| Top-5 Token Agreement | 100.00% | **100.00%** (`394/394`) | exact top-5 preservation |
| KL Divergence (mean / max) | 0 | `0.005709` / `0.050288` nats | well below `0.050` / `0.500` gates |
| Residual Saturations | 0 | **0** | zero Q4.11 clipping |

The second table uses the first 300 clipped validation excerpts. It scores 66,296 next-token positions over 141,668 UTF-8 content bytes. Counts exclude delimiters and BOS. Both modes use the same frozen token stream. The 84-position run clears both caches at each block boundary and scores the boundary target once. The full-story host oracle extends the cache and derives additional RoPE coefficients with the converter. [Fixture, source revision and extraction rule](../test/corpus/README.md)

| Host context | Float BPB | Integer BPB | Top 1 | Float winner in integer top 5 | Mean KL(float to integer), nats | Residual saturations |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Full excerpt | 0.817696 | 0.822662 | 96.0058% | 99.9940% | 0.006405 | 4 |
| Blocks of 84 | 0.913047 | 0.916969 | 95.7660% | 99.9925% | 0.006136 | 12 |

Intervals resample whole stories (percentile bootstrap, 10,000 resamples, fixed seed), because positions inside one story are not independent:

| Host context | Top 1, 95% interval | Integer BPB, 95% interval | Integer minus float BPB, 95% interval |
| --- | ---: | ---: | ---: |
| Full excerpt | 95.85% to 96.16% | 0.8047 to 0.8408 | 0.0043 to 0.0056 |
| Blocks of 84 | 95.59% to 95.94% | 0.8982 to 0.9363 | 0.0034 to 0.0045 |

**Which top-1 figure to cite.** The estimate is 96.01% over 300 held-out excerpts and 66,296 positions. The T3 gate is 97.92% over 240 positions on five prompts, with a 95% prompt bootstrap interval of 95.83% to 99.58%. The eight short passages give a smoke test of 94.42% over 394 positions. Their 95% passage interval is 93.53% to 95.32%. The older Wilson calculation treated positions as independent and gave 91.69% to 96.28%. Compare candidates on the same held-out set and context policy.

Ties prefer the lowest token ID. KL uses both vocabulary softmax distributions without smoothing. The full-excerpt float BPB rounds to the comparison value 0.8177. Integer BPB is 0.20% above 0.8210. The independently built SNES Rust reference reproduced all six full-excerpt metrics of the pre-Wave 80 cart rule (95.4537%, 0.008589 nats, 0.823991 BPB) on the same corpus; it has not been rerun with the single-rounding quantizer. The original NumPy notebook and its exact inputs remain unavailable. The historical comparison's 96.85% top-1 and 0.0044 KL are reproduced by int8 weights and int8 activations alone, not by the cart rule; see the next subsection. [Cross-console comparison](https://github.com/pueo-labs/Tokens4NES/issues/54)

### Where the 300-story gap comes from

`eval-ablation` runs one host transformer in which each arithmetic stage follows either float64 or the cart integer rule. The stages are W (int8 per-row weights and Q11 gains), A (int8 activations at matvec inputs and in the KV cache), Q (Q-format accumulators, rescale rounding and the cart block quantizer), N (integer RMSNorm), S (integer softmax and attention), F (integer SiLU and SwiGLU), R (Q14 RoPE tables) and L (Q9 logits). With A on and Q off, activations use the usual float per-vector absmax rule. With all stages on, the run checks that the logits equal `CorpusOracle` at every one of the 66,296 positions, and fails otherwise. Every row is scored against the float32 reference with the metric code of the table above: the same token stream, ties to the lowest token ID, and unsmoothed KL(float to stage). Saturations count residual values outside the Q4.11 range. They are clamped only when Q is on.

Measured, full story context, 300 stories, intervals resample whole stories (10,000 resamples, seed 0x7433). Since Wave 80 the cart quantizer rounds once (docs/math.md 2.2), so every row with Q on uses that rule:

| Stages | Top 1 | 95% interval | Top 5 | Mean KL, nats | 95% interval | Stage BPB | Saturations |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| float64, no integer stage | 100.0000% | 100.00 to 100.00 | 100.0000% | 0.000000 | 0 to 0 | 0.817696 | 4 |
| W | 98.8717% | 98.79 to 98.95 | 100.0000% | 0.000547 | 0.000536 to 0.000559 | 0.818192 | 4 |
| W A | **96.9289%** | 96.79 to 97.06 | 99.9985% | **0.004326** | 0.004225 to 0.004429 | **0.820746** | 4 |
| W A Q | 96.6665% | 96.53 to 96.81 | 99.9985% | 0.004570 | 0.004435 to 0.004716 | 0.820964 | 4 |
| W A Q N | 96.3769% | 96.24 to 96.52 | 99.9985% | 0.005298 | 0.005171 to 0.005436 | 0.821452 | 5 |
| W A Q N S | 96.2200% | 96.06 to 96.38 | 99.9955% | 0.006115 | 0.005973 to 0.006258 | 0.822415 | 4 |
| W A Q N S F | 96.0797% | 95.92 to 96.23 | 99.9985% | 0.006177 | 0.006042 to 0.006311 | 0.822858 | 5 |
| W A Q N S F R | 96.0435% | 95.89 to 96.19 | 99.9955% | 0.006174 | 0.006043 to 0.006304 | 0.822544 | 4 |
| all eight (cart rule) | 96.0058% | 95.85 to 96.16 | 99.9940% | 0.006405 | 0.006273 to 0.006536 | 0.822662 | 4 |
| cart rule before Wave 80 (two roundings) | 95.4537% | 95.28 to 95.62 | 99.9925% | 0.008589 | 0.008399 to 0.008784 | 0.823991 | 4 |
| historical NumPy reference | 96.85% | not given | 100% | 0.0044 | not given | 0.8210 | 4 |

The full table, with every cart-minus-one-stage and single-stage row and the variant metrics below, is in the JSON output. Removing one stage from the cart rule raises top 1 most for A (to 98.03%), then Q (96.42%), S (96.34%), W (96.32%) and N (96.25%). F, R and L each move it by 0.1 point or less.

**Conclusion.** The W A row reproduces the historical reference: int8 per-row weights and int8 per-vector absmax activations, with float accumulation, float RMSNorm, float softmax, float SiLU, exact RoPE and float logits. Its top 1 interval contains 96.85%. Its KL point estimate of 0.004326 rounds to 0.0043, and its interval reaches 0.00443. The reverse KL(stage to float) is 0.004355, which rounds to 0.0044. Top 5 rounds to 100.00%. BPB is 0.820746, 0.03% below 0.8210, and the four saturations are float residuals beyond the Q4.11 range that exist even without quantization. No other row matches all five figures. The reference therefore measured a weight-and-activation int8 simulation, not the cart rule. The cart rule is expected to score lower, and the #54 acceptance should compare the cart against its own oracle (96.01%, 0.006405) rather than against 96.85% and 0.0044. This identification rests on matching aggregates. The original evaluator remains lost, so it is the best-fitting stage, not a recovered script.

**Which stage costs the most.** Of the 0.92-point drop from W A (96.93%) to the cart rule (96.01%), Q accounts for 0.26 points, N 0.29, S 0.16, F 0.14, R 0.04 and L 0.04 in the cumulative order above. Before Wave 80 the drop was 1.48 points and Q alone accounted for 0.85. Inside Q, three more W A rows swap only the activation quantizer:

| W A activation quantizer | Top 1 | 95% interval | Mean KL, nats | Stage BPB |
| --- | ---: | ---: | ---: | ---: |
| float absmax | 96.9289% | 96.79 to 97.06 | 0.004326 | 0.820746 |
| float absmax on the Q11 or Q9 grid | 96.8867% | 96.75 to 97.02 | 0.004299 | 0.820783 |
| one rounding at the cart block scale (docs/math.md 2.2), float | 96.7630% | 96.63 to 96.90 | 0.004464 | 0.820825 |
| cart block quantizer (`quantize_vec_i16`), Wave 80 | 96.7630% | 96.63 to 96.90 | 0.004464 | 0.820825 |
| cart block quantizer before Wave 80 (two roundings) | 96.2004% | 96.04 to 96.36 | 0.006473 | 0.821965 |

Most of the old Q cost was the block quantizer. [docs/math.md](math.md) section 2.2 states `q = clamp(round(v / t))`. Until Wave 80 the cart first rounded each value to the 8-bit normalized grid, then multiplied by an 8-bit reciprocal and rounded again, so an element could land up to about one step from its value instead of half a step. That cost about 0.56 point of top 1 and 0.002 nats of KL in the W A setting ([#96](https://github.com/pueo-labs/Tokens4NES/issues/96)). The cart now divides exactly and rounds once. Its row equals the float single-rounding row on every metric, as the derivation requires, and the full cart rule gains 0.55 point of top 1 (95.45% to 96.01%, intervals disjoint), KL falls from 0.008589 to 0.006405 nats, and integer BPB from 0.823991 to 0.822662. The remaining gap to float absmax is the coarser block scale: `m_x` is an 8-bit mantissa from a 128-entry table, and the block maximum maps to between 126.3 and 128.5 steps, so the top elements of some vectors clamp. A table that avoids the clamp for all but two entries measured within these intervals on every metric and was not adopted ([math.md 2.2](math.md#22-activations-int8-with-one-scale-per-vector)).

**Simpler explanations, measured on the cart rule (Wave 80).** Tie rule: ties to the highest ID give 96.0103%, and counting any tie as agreement gives 96.0314%, so ruled out. Top 1 against the reference token: the cart argmax equals the next token at 66.4429% and the float argmax at 66.6450%, nowhere near 96.85%, so ruled out. KL direction: KL(stage to float) is 0.006450, so ruled out. Smoothing: Q9 logits are bounded by plus or minus 64, so no probability reaches zero and smoothing cannot halve the KL (bound, not run). BOS: dropping each story's first prediction gives 95.9876% and KL 0.006427, so ruled out. EOS: adding one target per story adds at most 300 positions, which cannot lift top 1 above 96.03% (bound). Clipping: a literal 480-byte slice adds 1,003 bytes and so at most 1,003 positions, which cannot lift top 1 above 96.07% or lower KL below 0.0063 (bound). Float precision: the float64 host row agrees with the float32 reference at 100.0000% top 1 and 0.000000 KL, so the reference's float64 arithmetic does not matter.

Reproduce (several minutes on 16 threads; `--stories N` runs a prefix):

```bash
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- eval-ablation --out build/eval-ablation.json
```

---

## 2. 6502 Cycle Profile & Bit-Exact Kernel Optimizations (Evals 2, 4, 5)

### 2.1 Measured 6502 Per-Phase Cycle Breakdown (70-Token All-4-RAM-Bank Run)

Instrumented directly from `ZP_PHASE` (`$44`) on the compiled NES 2.0 ROMs across all 4 PRG-RAM banks (positions `0..69`, `CRC-16 = 0xAF30`, T2 70/70 exact on both mappers, 0 residual saturations; Wave 76 per-row kernels and Wave 80 single-rounding quantizer, from `tokens4nes-cli eval`, see [eval-receipts.json](eval-receipts.json)):

| Mapper | ATT (QKV+RoPE+GQA+Wo) | FFN (W1+W3+SwiGLU+W2) | LM Head (512x64) | 60 Hz NMI | Sample | Embed |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| **SXROM (Mapper 1)** | **40.3%** | **48.7%** | **8.9%** | `4.28%` | `0.14%` | `0.07%` |
| **MMC5 (Mapper 5)** | **41.1%** | **48.1%** | **8.6%** | `4.28%` | `0.18%` | `0.08%` |

Key architectural findings:
1. **Attention grows linearly with KV length and crosses 4 PRG-RAM banks:** On SXROM, latency rises from `14.04 s/tok` (Bank 0) to `18.50 s/tok` (Bank 3). On MMC5, Bank 0 is `10.30 s/tok` and Bank 3 is `13.66 s/tok` (T2 70/70 exact).
2. **Int8 activation sparsity is low (`3.9%` exact zeros):** Skipping zero columns helps modestly, so inner-loop MAC cost and avoiding wasted LM-head passes dominate real speedup.
3. **60 Hz NMI stays strictly inside the NTSC VBlank budget (`2,273` cycles):** Worst-case NMI across the 70-token stress test is `2,211` cycles (SXROM) and `2,210` cycles (MMC5), using about 4.3% of total CPU cycles.

### 2.2 Wave 19 Bit-Exact 6502 Optimizations (Before vs After)

Three mathematically bit-exact optimizations were applied to `src/kernels/matvec_qsq.inc`, `src/kernels/matvec_mmc5.inc`, and `src/model/forward.inc` (verified identical on T0, T1, T2, T3, and independent MesenCE 2.2.1):

1. **Self-modified `abs,Y` quarter-square reads (`matvec_qsq.inc`):** Patched the 8 low-byte table offsets directly into `RAM_MATVEC_STUB` once per column, cutting 4x `(zp),y` (5-6 cyc) to 4x `abs,y` (4-5 cyc). Measured T0 steady-state dropped from **`68.45` to `64.45 cycles/MAC`** (down from `103.8` baseline spike).
2. **Sign-split zero-skipping + row-sum-free scalar correction (`matvec_mmc5.inc`):** Split positive and negative columns across dual 67-byte RAM stubs (`$0790` add, `$05B0` sub) using the exact identity `sum x_j*(w'_ij - 128) = sum_{x>0} x_j*w'_ij - sum_{x<0} |x_j|*w'_ij - 128*sum x_j`, enabling zero-column skipping on MMC5 and replacing per-row ROM `row_sums` loops with one 24-bit scalar subtract.
3. **Prefill LM-head skipping (`ZP_SKIP_LOGITS`):** Skips Final RMSNorm and the 512x64 classifier on prompt prefill positions (`pos + 1 < prompt_len`), saving ~12-14% on multi-token prompt prefill.

| Benchmark (All T1+T2 Bit-Exact, 0 Sat) | Before | After | Improvement |
| --- | ---: | ---: | ---: |
| T0 `matvec_qsq` steady-state (`sim65 -c`) | `68.45 cyc/MAC` | **`64.45 cyc/MAC`** | `-4.00 cyc/MAC` (`-5.8%`) |
| 5-preset T1+T2 mean (SXROM) | `25.81 s/tok` | **`24.24 s/tok`** | `-6.1%` |
| 5-preset T1+T2 mean (MMC5) | `18.34 s/tok` | **`17.12 s/tok`** | `-6.7%` |
| 70-tok stress TTFT / mean / TPS (SXROM) | `16.77 s` / `22.47 s/tok` / `0.0445` | **`16.19 s` / `21.87 s/tok` / `0.0457 tok/s`** | `-3.5%` TTFT |
| 70-tok stress TTFT / mean / TPS (MMC5) | `12.16 s` / `15.58 s/tok` / `0.0642` | **`11.49 s` / `15.08 s/tok` / `0.0663 tok/s`** | **`-5.5%` TTFT (`1.45x` vs SXROM)** |
| Midnight Signal confirm->TTFT / 4-tok burst (SXROM) | `33.59 s` / `85.98 s` | **`30.80 s` / `81.35 s`** | **`-2.79 s` TTFT (`-8.3%`)** |
| Midnight Signal confirm->TTFT / 4-tok burst (MMC5) | `24.16 s` / `61.48 s` | **`21.88 s` / `57.66 s`** | **`-2.28 s` TTFT (`-9.4%`, `1.41x` faster)** |

---

## 3. Decoding Strategy Bake-Off: Legacy vs 2025/2026 SLM Samplers (Eval 3)

Evaluated across 5 receipt prompts x 48 generated tokens, scoring diversity (`distinct-2`, `distinct-3`), loop pathology (`3-gram repeat %`), and coherence under the Float32 oracle (`float-oracle NLL` and `PPL`):

| Strategy | Distinct-2 | Distinct-3 | 3-Gram Repeat | Float-Oracle NLL | Float-Oracle PPL | Notes |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| `greedy` | `0.893` | `0.924` | `7.6%` | `0.521` | `1.68` | Loops on short stories |
| `greedy+DRY` (2025/2026 n-gram penalty) | `0.925` | `0.966` | **`3.4%`** | **`0.537`** | **`1.71`** | Cuts loops >55% with only `+0.03` PPL cost |
| `greedy+rep` (legacy flat rep penalty) | `0.995` | `1.000` | `0.0%` | `0.643` | `1.90` | Zero loops, higher grammar cost (`+0.22` PPL) |
| `top4_t0.7+rep` (on-cart live combo) | `0.995` | `1.000` | `0.0%` | `0.711` | `2.04` | Best on-cart creative/coherent balance |
| `top4_t1.0` | `0.896` | `0.954` | `4.6%` | `0.732` | `2.08` | Moderate looping without DRY/rep |
| `minp0.10_t0.9+DRY` (Q6.9 integer Min-P + DRY) | `0.930` | `0.966` | `3.4%` | `0.764` | `2.15` | Adaptive logit-space cutoff |
| `minp0.08+DRY` (Q6.9 integer Min-P + DRY) | `0.955` | `0.995` | **`0.5%`** | `0.813` | `2.25` | Far more coherent than `top4_t1.0+rep` |
| `top4_t1.0+rep` | `1.000` | `1.000` | `0.0%` | `0.964` | `2.62` | Flat rep + T=1.0 degrades syntax |

**Why Min-P + DRY maps natively to 6502 fixed-point arithmetic:**
- **Min-P in Q6.9 logit space:** `p_i >= min_p * p_max` is identically `logit_i >= max_logit - round(-ln(min_p) * 512 * T)` -- a single 16-bit integer subtraction with zero floating-point math.
- **DRY n-gram suffix penalty:** Scans the compact 84-token history (`PRG_HIST_L/H`) backward and penalizes only tokens that would extend an existing `>= 2`-token repeat, leaving high-frequency function words (`the`, `a`, `was`) unpenalized.
- On-cart `Top-4 + RepPen` (`A` + `DOWN` on controller) is verified bit-for-bit on the compiled `tokens4nes_sxrom.nes` ROM (`4/4` exact, `CRC=0x516D`).

---

## 4. Context Engineering, KV-Prefix Caching, and Constrained Agent Harness (Eval 5)

Running a 260K-parameter transformer seriously inside an 84-token (32 KiB PRG-RAM) hardware envelope requires three harness techniques implemented in `tools/tokens4nes-cli/src/agent.rs`:

1. **Battery-RAM KV-Prefix Caching (`RKV1` snapshots via `tokens4nes-cli run --save-prefix / --load-prefix`):**
   - Prefilling a 12-token system prompt once and restoring the 5-layer KV snapshot cuts cold 18-token prefill down to 5 turn tokens (**`3.60x` prefill TTFT speedup**) while remaining **100% bit-exact** (`CRC-16 = 0x8AFD`, verified after wiping live KV buffers between runs).
   - On period SXROM/MMC5 hardware, this maps directly to persisting a pre-warmed system-prompt KV prefix in battery-backed 32 KiB PRG-RAM.
2. **Constrained Q9 Logit-Guided Tool Dispatch (`tokens4nes-cli agent`):**
   - Unconstrained `stories260K` prompted for `{"tool":` achieves **`0/1` (0%)** valid structured JSON output because a 260K TinyStories model has no JSON grammar capacity.
   - Instead, `tokens4nes-cli agent` branches from the turn's KV snapshot to score each permitted tool's natural-language action phrase under exact Q6.9 integer log-likelihood, commits the winning tool's deterministic execution and compact observation (`<= 6` tokens), and enforces the hard 84-token PRG-RAM cap.
   - Measured result: **`4/4` (100%) valid structured tool dispatch** cleanly inside **`75/84` tokens** with **0 residual saturations**.
3. **Prompt Budget Discipline:**
   - Because `tok512` averages ~2.1 bytes/token, every extra 4 prompt words consumes ~10 tokens (~160s SXROM / ~115s MMC5 if cold-prefilled). Keeping game prompts to 2 or 3 tokens (`[1, 338, 286]` and `[1, 346]` in Midnight Signal) and bounded bursts to 4 tokens keeps interactive latency practical while leaving 70+ tokens of headroom.

---

## 5. Independent MesenCE 2.2.1 Harness Engineering (#5)

The Rust verifier (`tokens4nes-cli mesen-verify`) and the one generic MesenCE driver ([test/emu/mesen_driver.lua](../test/emu/mesen_driver.lua)) run in their own CI job outside the normal Rust build. The driver only replays commands and reports observations; the checks below live in `tools/tokens4nes-cli/src/mesen_cases.rs`:

- **Headless MesenCE 2.2.1 settings discovery:** Stock MesenCE 2.2.1 defaults `ScriptWindow.AllowIoOsAccess` to `false` (blocking Lua file I/O) and `Nes.Port1.Type` to `None` when initialized from `{}`. Bootstrapping a disposable `settings.json` with `AllowIoOsAccess: true` (network access remains `false`), `ScriptTimeout: 3600` (the generic driver waits inside frame callbacks while Rust judges each frame; the `--timeout` wall clock still bounds every run) and `Port1.Type: NesController` enables deterministic file-driven replay and real Port-1 pad input.
- **Strict mode separation:** `token-only` mode verifies `(pos, id, crc)` tuples, `selftest == 1`, and `sat == 0` without requiring a pad plan; `controller` mode fail-closes on missing/malformed/empty pad plans, applies Port-1 inputs on exact frames through the driver's `emu.eventType.inputPolled` hook, and requires real 2C02 PPU `ppu.tmpVideoRamAddr` nametable switching, `ppu.paletteRam1` Amber change (`$17`), and pixel-level PNG framebuffer diffs across `Terminal -> Inspector -> Terminal`.
- **10/10 verified on real MesenCE 2.2.1:** Stock SXROM & fixed MMC5 Mode 3 pass both `token-only` and `controller` modes, and 6/6 negative controls fail closed (wrong CRC, swapped rows, timeout, missing pad file, malformed pad file, and valid no-Select pad plan despite 4/4 matching tokens).

---

## 6. Security Review & Bug-Hunt Audit Log

A multi-pass bug hunt and security review across all 44 6502 source files and `tools/tokens4nes-cli/src/` confirmed:
- **Zero `unsafe` blocks** in the entire Rust codebase (`tools/tokens4nes-cli/src/`).
- **Zero Python and zero C/C++** in maintained host tooling or ROM builds (`.py` added to forbidden extensions in `tokens4nes-cli hygiene`).
- **Real bugs found and fixed:**
  1. **MMC5 Mode 3 cold-boot vector fix (`cfg/mmc5.cfg`, `src/rom_mmc5.s`, `src/rom_midnight_mmc5.s`):** Added `$FFE0` `BOOT_E000` power-on stub so hardware-accurate Mode 3 boot (`$E000-$FFFF` only) jumps cleanly into PRG Mode 1 -- proven by fixed MMC5 passing real MesenCE 2.2.1.
  2. **Model Inspector stale row-prefix bug (`src/ui/console.inc`):** Changed `str_insp_row_tpl` from `#1 ID:0000` to `#- ID:----` so unrefreshed rows never display duplicate `#1` prefixes during initial nametable switch.
  3. **NES emulator input validation (`tools/tokens4nes-cli/src/nes_emu.rs`):** Rejected 0-PRG-bank ROMs (preventing divide-by-zero), rejected unsupported mappers fail-closed, replaced unchecked `16 + prg + chr` arithmetic with `checked_mul`/`checked_add`, and replaced `assert_eq!` in `write_png_rgb24` with a clean `Result::Err`.
  4. **Integer reference parser bounds (`tools/tokens4nes-cli/src/ref_model.rs`):** Added `checked_add` on `tok512.bin` string lengths, rejected negative lengths, and replaced `v - 0x8000` with `checked_sub(0x8000)` on `table_defs.inc` offsets.
  5. **KV snapshot format validation (`tools/tokens4nes-cli/src/ref_model.rs`):** Enforced `RKV1` magic header, exact byte length, and `pos <= MAX_POS` bounds check.
  6. **Unit test coverage:** Expanded Rust unit suite to **13/13 passing tests**, explicitly exercising malformed ROMs, bad mappers, negative tokenizer lengths, underflowing `table_defs.inc` addresses, tampered `RKV1` KV snapshots, NaN weights, wrong SHA-256s, and foundry leakage/truncation guards.

## Evaluation boundaries

The [replay plan](eval-plan.md) was committed before rerunning the existing measures. The [registry](../test/corpus/registry.json) records the sources and selectors. CI compares it and the [language receipt](eval-receipts.json) byte for byte against a fresh run. The [value ladder](../ROADMAP.md#the-value-ladder) limits what each benchmark can claim.

| Question | Result on the original split | Interpretation |
| --- | --- | --- |
| Does context help pronunciation? | [Phone error](voice-study.json) fell from 42.53% to 21.02%. The paired reduction was 21.01 to 22.02 percentage points at 95% confidence. | The reference is a dictionary transcription. Nothing here measures whether listeners understand the audio. |
| Does Imagine beat a fixed silhouette? | [Mean overlap](imagine-grade.json) on 55 seen subjects was 0.326 vs 0.344. The decoder minus control interval was -0.031 to -0.004. On three unseen subjects it was 0.244 vs 0.313, interval -0.116 to -0.016. | The decoder lost this comparison. Three subjects give a fragile estimate, and overlap cannot establish recognition. |
| Do the words change the game? | The [player guide](player-notes.md) describes how two early conversations change Low Water's ending. The story replays check both branches on both mappers. | These consequences are authored. The live rumor is separate. Whether players enjoy the story is unmeasured. |

The speech interval groups the 11,637 evaluation words by their first four letters, keeping shorter words intact. This gives 6,847 groups. It approximates spelling families and can merge unrelated words or separate relatives. The historical split assigns individual words to folds, so relatives can still appear in training. For pictures, all eight test drawings for one subject travel together. See [interval calculations](math.md#intervals-for-the-frozen-evaluations) and the [data checks](../test/corpus/README.md#training-exclusions).

The [second comparison](transfer.md) holds out complete spelling families and twelve more drawing subjects. Both controls and the two primary tests were specified in [plan 2](eval-plan-2.md).
