# Attention-Sink KV Ring: Dual-Mapper Multi-Wrap Proof (#108)

This document records the pure-6502 attention-sink + KV-ring multi-wrap verification across **both SXROM (MMC1) and MMC5 (EWROM)** for issue #108 (`cargo t4n kv-ring-check`, `tools/tokens4nes-cli/src/kv_ring.rs`, wired into `ci evals`).

## 1. Cache Layout (84 Total Slots)

- **Pinned attention sinks (`slots 0..3`, 4 slots):** written once at positions `0..3` and never evicted across ring wraps.
- **Circular KV ring (`slots 4..83`, 80 slots):** wraps from `83 -> 4`, incrementing the wrap counter while preserving the most recent 80 positions alongside the 4 pinned sinks.
- **Horizon verified:** `220` sequential positions (`4 + 80 + 80 + 56`), exercising **2 complete cache wraps** (`pos = 83 -> 84` and `pos = 163 -> 164`) plus 56 additional positions (`final head = 60`).

## 2. Dual-Mapper 6502 Synthetic Ring Parity (`synthetic-fixture`)

Compiling `examples/kv_ring/ring_6502.inc` for both `rom_sxrom.s` (MMC1) and `rom_mmc5.s` (MMC5) and executing both ROMs under `nes_emu` (tier: `synthetic-fixture`, testing synthetic 1-byte keys `k = 3p+7`; `src/model/forward.inc` has no sink/ring code yet, so this is not a model layer or token parity receipt):

- **SXROM (MMC1) & MMC5 (EWROM):** bit-exact match against the Rust integer reference across all 84 K/V cache slots (`$6000..$6053`, `$6080..$60D3`), all 6 wrap-boundary attention checksums (`pos = 3, 83, 84, 163, 164, 219`), `wraps = 2`, `head = 60`, and `active = 84`.
- **Negative control:** a planted ring bug (`BUG_OVERWRITE_SINK = 1`, wrapping `83 -> 0` instead of `83 -> 4`) overwrites attention sinks `0..3` and is rejected fail-closed.
