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
| Cross-Entropy (nats) | `1.7441` | `1.7416` | `-0.0025` |
| Perplexity (PPL) | `5.721` | `5.707` | `-0.014` (negligible quantization loss) |
| Bits Per Byte (BPB) | `1.218` | `1.216` | `-0.002` |
| Top-1 Token Agreement | 100.00% | **94.92%** (`374/394`), 95% Wilson interval 92.29% to 96.69% | above the 92% gate; the interval only just clears it |
| Top-5 Token Agreement | 100.00% | **100.00%** (`394/394`) | exact top-5 preservation |
| KL Divergence (mean / max) | 0 | `0.008199` / `0.067396` nats | well below `0.050` / `0.500` gates |
| Residual Saturations | 0 | **0** | zero Q4.11 clipping |

The second table uses the first 300 clipped validation excerpts. It scores 66,296 next-token positions over 141,668 UTF-8 content bytes. Counts exclude delimiters and BOS. Both modes use the same frozen token stream. The 84-position run clears both caches at each block boundary and scores the boundary target once. The full-story host oracle extends the cache and derives additional RoPE coefficients with the converter. [Fixture, source revision and extraction rule](../test/corpus/README.md)

| Host context | Float BPB | Integer BPB | Top 1 | Float winner in integer top 5 | Mean KL(float to integer), nats | Residual saturations |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Full excerpt | 0.817696 | 0.823991 | 95.4537% | 99.9925% | 0.008589 | 4 |
| Blocks of 84 | 0.913047 | 0.918953 | 95.0766% | 99.9909% | 0.008247 | 12 |

Intervals resample whole stories (percentile bootstrap, 10,000 resamples, fixed seed), because positions inside one story are not independent:

| Host context | Top 1, 95% interval | Integer BPB, 95% interval | Integer minus float BPB, 95% interval |
| --- | ---: | ---: | ---: |
| Full excerpt | 95.28% to 95.62% | 0.8060 to 0.8421 | 0.0056 to 0.0070 |
| Blocks of 84 | 94.90% to 95.25% | 0.9000 to 0.9382 | 0.0052 to 0.0066 |

**Which top-1 figure to cite.** Three sets report float-to-integer top-1 agreement, and they answer different questions. The 300-story figure (95.45%, 66,296 positions) is the headline estimate: it is the largest held-out set and its interval is narrow. The T3 figure (96.67%, 240 positions from five receipt prompts) is a regression gate, and its Wilson interval of 93.56% to 98.30% is too wide to compare models. The 8-passage figure (94.92%, 394 positions) is a smoke check whose 92.29% to 96.69% interval only just clears the 92% gate. Cite the set with the number, and compare models only on the 300-story set or larger.

Ties prefer the lowest token ID. KL uses both vocabulary softmax distributions without smoothing. The full-excerpt float BPB rounds to the comparison value 0.8177. Integer BPB is 0.36% above 0.8210. The independently built SNES Rust reference reproduced all six full-excerpt metrics in the first row on the same corpus. The original NumPy notebook and its exact inputs remain unavailable. The historical comparison's 96.85% top-1 and 0.0044 KL remain unreproduced. [Cross-console comparison](https://github.com/pueo-labs/Tokens4NES/issues/54)

---

## 2. 6502 Cycle Profile & Bit-Exact Kernel Optimizations (Evals 2, 4, 5)

### 2.1 Measured 6502 Per-Phase Cycle Breakdown (70-Token All-4-RAM-Bank Run)

Instrumented directly from `ZP_PHASE` (`$44`) on the compiled NES 2.0 ROMs across all 4 PRG-RAM banks (positions `0..69`, `CRC-16 = 0x7CA3`, 0 saturations):

| Mapper | ATT (QKV+RoPE+GQA+Wo) | FFN (W1+W3+SwiGLU+W2) | LM Head (512x64) | 60 Hz NMI | Sample | Embed |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| **SXROM (Mapper 1)** | **46.7%** | **43.6%** | **7.6%** | `4.18%` | `0.10%` | `0.08%` |
| **MMC5 (Mapper 5)** | **45.6%** | **44.6%** | **7.5%** | `4.26%` | `0.15%` | `0.07%` |

Key architectural findings:
1. **Attention grows linearly with KV length and crosses 4 PRG-RAM banks:** On SXROM, latency rises from `17.68 s/tok` (Bank 0, pos `1..11`) to `26.02 s/tok` (Bank 3, pos `60..69`). On MMC5, Bank 0 is `12.48 s/tok` and Bank 3 is `17.65 s/tok`.
2. **Int8 activation sparsity is low (`3.3%` exact zeros):** Skipping zero columns helps modestly, so inner-loop MAC cost and avoiding wasted LM-head passes dominate real speedup.
3. **60 Hz NMI stays strictly inside the NTSC VBlank budget (`2,273` cycles):** Worst-case NMI across the 70-token stress test is `2,182` cycles (SXROM) and `2,202` cycles (MMC5), using only ~4.2% of total CPU cycles.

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
   - Because `tok512` averages ~2.1 bytes/token, every extra 4 prompt words consumes ~10 tokens (~160s SXROM / ~115s MMC5 if cold-prefilled). Keeping game prompts to 2 tokens (`[1, 338]` in Midnight Signal) and bounded bursts to 4 tokens keeps interactive latency practical while leaving 70+ tokens of headroom.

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
