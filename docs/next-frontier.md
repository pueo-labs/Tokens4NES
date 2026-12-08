# Next Frontier: 6502 Co-Design, Late-2026 Agentic NES Architecture, and 2A03 Speech

`ricohlm` completely inverts modern LLM bottlenecks. On a datacenter GPU, inference is memory-bandwidth bound: ALUs sit idle waiting for weights to stream from HBM. On a 1.79 MHz Ricoh 2A03 with no hardware multiply instruction, inference is 100% compute-bound, and every cycle in the inner multiply-accumulate (MAC) loop dominates wall-clock latency.

This document captures the verified unmodified `stories260K` limits alongside the research frontier for (1) pushing unmodified checkpoints further, (2) co-designing a V2 ternary model specifically for the 6502, (3) translating late-2026 agentic systems engineering onto 8-bit cartridge hardware, and (4) advancing stock-2A03 speech synthesis.

---

## 1. Unmodified `stories260K` Compute Floor (Stock 6502 vs MMC5)

### Why Quarter-Squares Is Near-Optimal on Stock 6502
Without a `MUL` instruction, shift-and-add multiplication takes ~150-200 cycles. The quarter-square identity reduces multiplication to two table lookups and a subtraction:

```text
a * b = floor((a + b)^2 / 4) - floor((a - b)^2 / 4)
```

In `src/kernels/matvec.inc`, `matvec_qsq` pairs quarter-squares with self-modifying `abs,Y` addressing in RAM: the outer loop holds one operand constant and patches the 16-bit base addresses of `LDA pos,Y` and `SBC neg,Y`, streaming the second operand in `Y`. Together with 24-bit accumulation and zero-skipping, `sim65 -c` measures **`64.45 cycles/MAC`** (with zero residual saturations across T3 and 70-token stress tests), already near the theoretical dense int8 floor on a stock 6502.

### Shipped Optimizations & Further Refinements for Unmodified Weights
1. **Column-Major Outer-Product GEMV + Zero-Column Skipping (SHIPPED):**
   Checking for zero inside a row-major inner loop costs a `BEQ` every MAC. Both `src/kernels/matvec_qsq.inc` and `src/kernels/matvec_mmc5.inc` already store weight matrices in **column-major** layout and skip `x_j == 0` once per column (`0 cycles/MAC` for entire 64-172-element columns, especially effective after SwiGLU gating).
2. **Sign-Split vs Offset-Binary Biasing for the MMC5 Multiplier (`$5205/$5206`, SHIPPED):**
   MMC5 ships an 8x8 unsigned hardware multiplier. Rather than sign-splitting inside the inner loop (or paying per-row ROM `row_sums` reads in naive offset-binary), `src/kernels/matvec_mmc5.inc` uses the exact row-sum-free identity:
   ```text
   sum_j x_j * (w'_ij - 128) = sum_{x_j > 0} x_j * w'_ij - sum_{x_j < 0} |x_j| * w'_ij - 128 * sum_j x_j
   ```
   Sign dispatch happens ONCE per nonzero column in the outer loop, dispatching to RAM-resident 2x-unrolled branchless `add` or `sub` stubs (`11.49 s` TTFT, `15.08 s/tok`, **`1.45x` faster** than SXROM at 70 tokens).
3. **Why Speculative Decoding Does Not Help on 6502:**
   Speculative decoding speeds up memory-bound parallel accelerators where verifying `k` draft tokens in a batch costs roughly the same wall time as 1 token. On a scalar compute-bound 6502, verifying `k` tokens costs `k` times the compute cycles, yielding net slowdown whenever acceptance is below 100%.

---

## 2. The V2 Frontier: Co-Designing a Model for the 6502 (0.5-1.0+ tok/s)

If a future custom-trained track relaxes the unmodified `stories260K` checkpoint constraint (`foundry`, Issue `#2`), co-designing the quantization format for 8-bit silicon unlocks an order-of-magnitude leap:

- **Ternary Weights (`{-1, 0, +1}`, BitNet b1.58) + T-MAC LUT-GEMV:**
  With ternary weights, multiplication disappears. Better yet, 4 ternary weights pack into a single ROM byte (`3^4 = 81` states, comfortably inside 256 values). For each group of 4 activations `(x0, x1, x2, x3)`, the 6502 precomputes an 81-entry (162-byte) lookup table in RAM:
  ```text
  LUT[c0, c1, c2, c3] = c0*x0 + c1*x1 + c2*x2 + c3*x3   (c_k in {-1, 0, +1})
  ```
  The inner loop reads one packed byte from ROM, indexes the RAM table, and adds the result to the accumulator, completing **4 MACs in ~25 cycles (~6 cycles/MAC effective)**. That projects a **~10x compute speedup** (approaching **0.5 to 1.0+ tok/s** on stock 1.79 MHz 6502) and a **4x smaller ROM weight footprint**.
- **Constant-State SSM / Hybrid Layers (`BitNet6502`-Inspired):**
  Combining 4-weights/byte ternary T-MAC LUT-GEMV with a compact constant-state SSM or hybrid recurrence eliminates O(T) PRG-RAM KV-cache growth across banks, enabling unbounded conversation length alongside 1.0+ tok/s throughput on stock 6502 silicon.
- **Integer Power-of-Two Attention & RMSNorm:**
  Training with `log2`-scale activations or ReLU-squared / shift normalization removes remaining nonlinear LUT overhead, keeping every stage strictly integer.

---

## 3. Translating Late-2026 Agentic Systems Engineering to the NES

Small constrained models punch far above their parameter count when surrounded by strict systems engineering rather than raw prompting. `ricohlm` already proves several of these patterns on-cart and in `tools/ricohlm-cli/`, with clear next extensions:

1. **Context Engineering's Four Levers (Write, Select, Compress, Isolate):**
   - **Write:** Persist structured game facts outside the context window in transactional battery-backed PRG-RAM (`$6F80-$6FFF`, disjoint from the `$7000-$7FFF` KV cache), as shipped in Midnight Signal (`MS02`), Low Water (`LW01`), Nowhere AM (`NA01`), Turtle (`TR01`), and `PI-6502` (`PI01`).
   - **Select:** Inject only the minimal state-conditioned prompt prefix (2-12 tokens) needed for the current scene or NPC rather than replaying full history.
   - **Compress (Without Breaking KV Prefix Hits):** Rewriting the start of a prompt destroys KV-cache reuse. Keep a byte-identical static prefix and cap/trim the tail instead. `ricohlm-cli`'s bit-exact `RKV1` KV-prefix cache already proves a **`3.60x` prefill TTFT speedup** (`18 -> 5` tokens, `CRC=0x8AFD`).
   - **Isolate:** Separate rooms, modes, or sub-tasks into isolated context runs so noisy intermediate text never leaks (enforced by Intermission Club's room-switch wipe and the hardened `#22` runtime ABI).
2. **Zero-Cost ROM KV-Cache "Skills":**
   Precomputing static KV-cache blocks for reusable persona/tool prefixes in PRG-ROM banks allows switching an agent's active "Skill" with a single mapper bank switch instead of spending 15-30 seconds of 6502 prefill.
3. **PRG-RAM Multi-Agent "Bot Teams" (Supervisor / Narrator / Curator):**
   Every game cartridge in `ricohlm` already splits responsibilities between a **60 Hz deterministic 6502 Supervisor** (owns rules, puzzles, physics, saves, and cancellation) and a **bounded asynchronous LLM Narrator** (owns diegetic texture and radio/rumor color). With 32 KiB of banked PRG-RAM (4 x 8 KiB banks), a future cartridge can isolate separate KV workspaces per role (Supervisor, Narrator, Tactical Director, and Battery-Save Curator) and wake background generation during idle or travel screens.
4. **Grammar-Constrained Decoding (GCD) at the Q9 Logit Layer:**
   Tiny models hallucinate malformed JSON (`0/1` unconstrained in Eval 5). Masking invalid tokens directly over the Q9 logit buffer guarantees structurally valid tool calls (**`4/4` = 100% valid dispatch** inside `75/84` tokens in `ricohlm-cli agent`), directly portable to the 6502 sampling kernel.

---

## 4. Stock-2A03 Speech Synthesis Hierarchy (Zero Expansion Chips)

`ricohlm` explores progressive pure-6502 speech synthesis on the stock Ricoh 2A03 without hardware DMC DMA (avoiding OAM/controller read glitches) and without expansion audio chips:

1. **Tier 1 - Stock 2A03 Pulse/Triangle/Noise Formant Phonemes (`examples/signal_voice/`):**
   Maps generated ASCII text to Pulse1/Pulse2/Triangle/Noise formant cues serialized cleanly after inference.
2. **Tier 2 - Pure-6502 `$4011` 7-Bit DAC Formant Speech (`src/kernels/dac_speech.inc`, `examples/nowhere_am/`, `examples/pi_harness/`):**
   SAM-class software DSP streaming directly to the 2A03's 7-bit DAC (`$4011`) with click-free `$00 -> $40 -> $00` DC ramp, dual 64-entry sine formants (`F1 + F2`, centered at `$40`) with linear coarticulation between adjacent phonemes, 8-bit Galois LFSR unvoiced fricatives (`S/F/T/H/K/P`), and punctuation-driven prosody (`.` pitch fall, `?` pitch rise, `,` pause). Verified at **962 `$4011` DAC writes** per live spoken reply in both `nowhere_am_sxrom.nes` and `pi_harness_sxrom.nes`.
3. **Tier 3 - Build-Time Zero-Cost `tok512` G2P Table:**
   Because the entire vocabulary is fixed at 512 subword tokens (`tok512.bin`), grapheme-to-phoneme conversion can be precomputed once at ROM build time into a compact ~2 KiB phoneme-sequence ROM table, eliminating runtime spelling heuristics entirely.
4. **Tier 4 - MMC5 `$5203/$5204` Scanline-IRQ Diphone Streaming:**
   On MMC5 boards, the built-in scanline IRQ counter enables steady ~7.8 kHz `$4011` DAC diphone output while keeping the main loop responsive, still using 100% period commercial board registers.
