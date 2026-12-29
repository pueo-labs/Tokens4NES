# Equal-Cost Model Design Comparison (#109)

This document records the equal-budget (`<= 16,384` bytes = one 16 KiB SXROM PRG bank) comparison across three console-native language model families evaluated on the same family-disjoint held-out split (`cargo t4n equal-cost-check`, `tools/tokens4nes-cli/src/equal_cost.rs`, wired into `ci evals`).

## 1. Arms Compared (All Strictly <= 16,384 Bytes)

1. **N-gram backoff table (`ngram_table`):** Direct hash-indexed bigram/trigram count table (~85 estimated 6502 cycles/token, no parity tier claimed for cycle estimate).
2. **Ternary 1.58-bit packed predictor (`ternary_1.58bit`):** 5 trits per byte (`3^5 = 243 <= 255`), matching the base-3 packing in `tools/tokens4nes-cli/src/ternary.rs` (5x weight density vs Q8_0, add/sub-only dot product, ~420 estimated 6502 cycles/token for this 1-bank character predictor). For full transformer layers (`d = 64..172`), Wave 81 / [#149](https://github.com/pueo-labs/Tokens4NES/issues/149) measured group-major 3-trit and 4-trit lookup kernels on both SXROM and MMC5 at `8.97` to `17.21` cycles/weight accumulator-only (`14.9` to `21.1` all-in cycles/weight at `cn1` including per-row scaling; see [docs/cost-model.md](cost-model.md#group-major-ternary-op-fit-and-candidate-predictions-149) and `cargo t4n ternary-cost-check`), replacing the older `~26` cycles/weight row-major quote.
3. **Q8_0 int8 predictor (`q8_0_linear`):** 1 byte per weight int8 quantized linear predictor (~1,150 estimated 6502 cycles/token).

## 2. Verification & Guardrails

- All three arms are scored on the same held-out lines with **95% cluster-bootstrap confidence intervals** (`stats::cluster_bootstrap_ratio`, resampled by line) and verified to beat the uniform baseline (`log2(29) = 4.86` BPB).
- **Negative control:** a planted `16,385`-byte arm is rejected fail-closed so no design can exceed the equal-bank budget.
