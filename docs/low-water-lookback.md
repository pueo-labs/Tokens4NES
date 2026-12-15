# Low Water Village: Look-Back Contract & Fixtures (#128)

This document records the optional look-back state card, authored recombination control, and fail-closed invalidation fixtures for issue #128 (`cargo t4n lookback-check`, `tools/tokens4nes-cli/src/lookback.rs`, wired into `ci evals`).

## 1. Versioned State Card (`LW_CARD_V1`, 8 Bytes)

Canonical world state remains 100% deterministic in 6502 code and battery SRAM (`LW01` at `$6F80`). Generated prose is **never** written to battery saves. The optional look-back job sees only a compact 8-byte state card:

- `version` (`1`), `gate_choice` (`1=FERRY`, `2=SEEDS`), `lamp_choice` (`0=KEPT`, `1=LENT`), `witness_mask`, `promise_id`, `villager_id` (`0=KIT`, `1=NELL`), and `revision_seq` (`u16`).
- Every cached look-back line is bound to the SHA-256 digest of its exact `LW_CARD_V1` bytes.

## 2. Three-Arm Comparison & Five Fail-Closed Fixtures

1. **Authored recombination control:** 8/8 distinct in-character lines (`<= 28` columns) combining villager, gate choice, and lamp choice with zero wait.
2. **Model-off:** skips inference and serves authored recombination immediately.
3. **Cancel (`B`):** clears pending look-back without altering world flags or saves.
4. **Late return:** dialogue opens immediately with authored recombination; late output is discarded.
5. **Stale-history invalidation:** changing a gate or lamp decision increments `revision_seq` and invalidates any previously cached look-back line.
6. **World-state violation guard:** any candidate line contradicting canonical gate/lamp truth or attempting a state-mutation directive is rejected fail-closed.
