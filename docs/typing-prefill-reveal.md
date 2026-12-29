# Typing-Time Incremental Prefill & Progressive Letter Reveal (#146)

Parity tier: `T1+T2 exact` (real unmodified `stories260K` 5-layer Llama forward pass in `src/model/forward.inc` with shipped `tok512` Bank 22 `pad_encode` and Bank 23 `#106` warm fixed-scene prefix; bit-exact KV cache bytes and generated token IDs/CRC-16 against `IntTransformer` on both SXROM and EWROM).

Built verification ROM digests (`cargo t4n typing-prefill-check`):
- SXROM (MMC1B, `examples/typing_prefill/rom_sxrom.s`): SHA-256 `1eba272a3f67d75c7f19a4f64860c226515a86b4e9dbcbbd7c04cad928ad4315` (`13,274 B` fixed bank)
- EWROM (MMC5, `examples/typing_prefill/rom_mmc5.s`): SHA-256 `3c2b9105e99f70cb6ca7c8c4e7d6c9df71080a1627e2377fe55e729d96fa4f1c` (`10,995 B` fixed bank)

## 1. Overview & Invariants

[src/runtime/typing_prefill.inc](../src/runtime/typing_prefill.inc) is a reusable 100% 6502 assembly runtime module that reduces Send-to-first-reply latency in generating NES chat/RPG cartridges (`#137`) while keeping 60 Hz controller responsiveness, cancel isolation, and exact T1/T2 parity unchanged:

1. **NMI-owned live editor + lock-free seqlock (`TP_LIVE_DRAFT`, `TP_LIVE_REV`):** The 60 Hz NMI polls controller 1 (`$4016`), moves the 4x8 on-screen keyboard cursor, echoes typed characters and backspaces to NT0 in **1 frame** even while the 6502 main loop prefills committed tokens in the background, and performs zero mapper writes. Main reads the draft tear-free via a seqlock on `TP_LIVE_REV`.
2. **Identity-bound Longest Common Token Prefix (LCP) rollback:** Every draft change runs the shipped Bank 22 `tok512` BPE `pad_encode` (`src/kernels/pad_encoder.inc`). Cached KV slots are bound to `(TABLE_MASTER_CRC16, TP_SCENE_ID, ZP_MAPPER_ID, ZP_LFSR_LO:HI)`. On any mismatch or BPE boundary merge (such as `"She said once upo"` `[..., 350, 414]` merging to `"She said once upon"` `[..., 407]`, or `"She said once upon a tim"` `[..., 259, 288]` merging to `"She said once upon a time"` `[..., 378]`), `tp_compute_lcp` rolls `TP_CACHE_LEN` back to the exact matching token prefix. A just-typed space or unchanged string prefix is never treated as an oracle.
3. **Safe commit horizon & hidden pause speculation:** During active typing, incremental prefill runs only positions `< PAD_COUNT - 1` with `ZP_SKIP_LOGITS = 1`, avoiding premature work on the unstable open tail token. When optional pause speculation is enabled and the player pauses idle (`>= TP_IDLE_THRESH` frames), the final prompt token runs with `ZP_SKIP_LOGITS = 0` and samples token 0 into strictly hidden PRG-RAM scratch (`TP_SPEC_FRAG`), restoring `ZP_LFSR_LO:HI` immediately to its pre-speculation seed. Zero bytes reach `RAM_UI_RING` or NT0 before explicit `START` (Send).
4. **Epoch-gated progressive letter reveal:** Committed tokens enqueue ASCII glyphs into `RAM_UI_RING` (`$06B0-$06EF`), and NMI reveals 1 glyph every `TP_REVEAL_CADENCE` frames (e.g., 2 frames = 30 chars/sec or 3 frames = 20 chars/sec) while the 6502 computes the following token. Pressing `B` (cancel) or `SELECT` (scene switch) increments `TP_REVEAL_EPOCH` in that exact VBlank, atomically gating off `RAM_UI_RING` (`TP_MAIN_RING_EPOCH != TP_REVEAL_EPOCH`) and clearing the reply box so zero delayed glyphs from the old turn can ever render.

## 2. Measured Latency Ladder (Real 6502 `stories260K`, T1+T2 Exact)

Frozen prompt: `"She said once upon a time"` (8 `tok512` tokens `[1, 338, 336, 353, 331, 407, 261, 378]`; 4 generated tokens `", there was a"`). Warm `#106` Bank 23 prefix: `[1, 338, 336]` (`"She said"`, `1,020 B`, CRC-16 verified). All runs use the same built ROM image per mapper with real NES controller 1 (`$4016`) input in the cycle-accurate Rust NES emulator (`60.0` NTSC frames/sec; parity tier: `T1+T2 exact`):

| Mapper | Mode | Cached on Send | Send -> 1st Glyph | Send -> 1st Word | Send -> Full Reply | Worst Edit Lat | Worst NMI | Pre-Send Leaks |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| SXROM | Cold batch (`0x08`) | 0/8 | 5,713 fr (95.22 s) | 7,355 fr (122.58 s) | 8,186 fr (136.43 s) | 1 fr | 1,421 cyc | 0 |
| SXROM | Warm `#106` prefix (`0x0C`) | 3/8 | 3,668 fr (61.13 s) | 5,310 fr (88.50 s) | 6,142 fr (102.37 s) | 1 fr | 1,421 cyc | 0 |
| SXROM | Typing prefill, word pauses (`0x0D`) | 7/8 | 1,531 fr (25.52 s) | 3,172 fr (52.87 s) | 4,004 fr (66.73 s) | 1 fr | 1,421 cyc | 0 |
| SXROM | Typing prefill, post-BPE edit (`0x0D`) | 7/8 | 817 fr (13.62 s) | 2,458 fr (40.97 s) | 3,290 fr (54.83 s) | 1 fr | 1,421 cyc | 0 |
| SXROM | Typing prefill + pause spec (`0x0F`) | 8/8 | 5 fr (0.08 s) | 1,646 fr (27.43 s) | 2,478 fr (41.30 s) | 1 fr | 1,421 cyc | 0 |
| EWROM | Cold batch (`0x08`) | 0/8 | 4,197 fr (69.95 s) | 5,401 fr (90.02 s) | 6,012 fr (100.20 s) | 1 fr | 1,421 cyc | 0 |
| EWROM | Warm `#106` prefix (`0x0C`) | 3/8 | 2,697 fr (44.95 s) | 3,901 fr (65.02 s) | 4,512 fr (75.20 s) | 1 fr | 1,421 cyc | 0 |
| EWROM | Typing prefill, word pauses (`0x0D`) | 7/8 | 1,121 fr (18.68 s) | 2,325 fr (38.75 s) | 2,936 fr (48.93 s) | 1 fr | 1,421 cyc | 0 |
| EWROM | Typing prefill, post-BPE edit (`0x0D`) | 7/8 | 600 fr (10.00 s) | 1,804 fr (30.07 s) | 2,415 fr (40.25 s) | 1 fr | 1,421 cyc | 0 |
| EWROM | Typing prefill + pause spec (`0x0F`) | 8/8 | 5 fr (0.08 s) | 1,209 fr (20.15 s) | 1,819 fr (30.32 s) | 1 fr | 1,421 cyc | 0 |

Notes on the two `7/8` rows:
- When Send arrives immediately after a BPE-shrinking tail keystroke while a background prefill pass for the old tail split (`259` `" t"`) is already mid-flight (`typing_prefill_word_pauses`), the in-flight pass finishes cleanly before LCP rolls back slot 7 and computes `378` (`" time"`), taking `1,531 fr` (SXROM) / `1,121 fr` (EWROM), still **58.3% / 58.4% faster than `#106` warm prefix** and **73.2% / 73.3% faster than cold batch**.
- When the final single prompt token runs directly on Send (`bpe_boundary_edit` / settled prefix), Send-to-first-glyph drops to `817 fr` (SXROM) / `600 fr` (EWROM), **77.7% / 77.8% faster than `#106` warm prefix** and **85.7% faster than cold batch**.
- With pause speculation ready (`0x0F`), Send runs the Bank 22 `pad_encode` + identity verification (~2.5 frames) and commits the hidden first reply glyph to NT0 in **5 frames (0.08 s)** on both mappers.

## 3. Staggered Reveal vs Immediate Burst & Bell Below Control

- **Reveal cadence (`reveal_burst` vs `reveal_stagger_3fr`):** Deliberate 3-frame typewriter pacing (20 chars/sec) produces identical Send-to-first-glyph (`1,531 fr` SXROM / `1,121 fr` EWROM) and identical T2 tokens to 1-frame burst while adding only `+5 frames` (`+0.08 s`) to the final glyph tail (`4,001 -> 4,006 fr` SXROM, `2,933 -> 2,938 fr` EWROM). Progressive reveal is pacing presentation overlapped with next-token compute, not counted as a decoder speedup.
- **The Bell Below (`#140`) authored-reveal control:** [examples/bell_below/bell.inc](../examples/bell_below/bell.inc) classifies a submitted question with a 198-byte int8 classifier and selects an authored line behind the clue guard. Because there is no autoregressive next-token loop to overlap there, Bell Below is kept strictly separate as an authored-reveal control and is not used to claim a decoder speedup.

## 4. Matched Input Traces, Interrupt Isolation & Footprint

Every trace below passed on both SXROM and EWROM with worst NMI `<= 1,430 cyc` (NTSC VBlank budget `2,273 cyc`), worst edit echo latency `1 frame`, and `0` pre-submit or post-cancel leaks:

- **Matched frozen-prompt traces (T1 KV + T2 4/4 exact vs cold batch & `IntTransformer`):** `quick_submit`, `typing_prefill_word_pauses`, `bpe_boundary_edit` (`350,414 -> 407` and `259,288 -> 378`), `middle_punct_edit` (`","` token `432` inserted, cached, backspaced out), `repeated_backspace` (5 backspaces across word tail), and `pause_spec_edit_rollback_top4` (`top_k = 4`, `seed = 0xACE1`, discarding 1 speculative pass and proving exact `ZP_LFSR` PRNG rollback).
- **Unknown/split word trace (`unknown_split_word`):** `"She said once upon a quartz"` (13 tokens `[1, 338, 336, 353, 331, 407, 261, 410, 456, 425, 295, 413, 451]`, crossing PRG-RAM Bank 0 -> Bank 1 KV boundary at pos 12): exact 4,420-byte KV cache and T2 4/4 parity.
- **Interrupt & cancel isolation controls:**
  - `pause_spec_cancel`: hidden speculation ready (`0` visible chars) -> `B` cancel (`discarded_after_b = 1`, `TP_SPEC_VALID = 0`, `0` leaks) -> clean resubmit with T1+T2 exact parity.
  - `cancel_after_first_letter`: `B` pressed right after 1st visible glyph under cadence-3 stagger -> `0` delayed glyphs over 240 subsequent frames; layer-boundary main ack in `144 fr` (SXROM) / `106 fr` (EWROM).
  - `scene_switch_mid_reveal`: `SELECT` pressed right after 1st visible glyph under cadence-3 stagger -> `0` delayed old-turn glyphs in Scene 1 over 240 frames; `TP_CACHE_LEN = 0` (Scene 0 Bank 23 warm prefix blocked from reloading in Scene 1).
- **Scratch footprint:** `84 B` Zero Page (strictly within free `ZP_ASSERT_FREE` regions `$60-$7F`, `$9C-$9F`, `$C0-$EF`), `127 B` PRG-RAM Bank 0 (`$67C0-$67E8`, `$6EA8-$6EFD`), `64 B` `RAM_UI_RING` (`$06B0-$06EF`), **`0 B` extra KV RAM**.

## 5. Verification & Planted Negative Controls

Run the full dual-mapper 6502 suite and planted negative controls with:

```sh
cargo t4n typing-prefill-check
```

Add `--json` for the complete structured telemetry report. Five fail-closed planted negative controls are verified (both in `typing-prefill-check` and in `cargo test`):

1. **NC1 (`leaked_presubmit_speculation`):** Rejects any non-space byte written to the reply box before explicit Send.
2. **NC2 (`stale_kv_on_bpe_edit`):** Plants stale token `350` (`" up"`) at pos 5 instead of merged `407` (`" upon"`) and verifies T1 KV divergence is caught.
3. **NC3 (`stale_lfsr_seed_after_spec_discard`):** Plants a 1-bit unrolled `ZP_LFSR` drift after discarding a Top-4 speculative branch and verifies rejection.
4. **NC4 (`broken_reveal_order_and_post_cancel_leak`):** Rejects swapped reveal glyph order, cadence violations, and delayed old-turn glyphs written after `B` cancel or `SELECT` scene switch.
5. **NC5 (`corrupted_warm_prefix_6502_fallback`):** Flips 1 bit in Bank 23 `prefix.bin` inside the assembled SXROM ROM image and verifies the 6502 rejects the corrupted prefix (`TP_BAD_PREFIX = 1`, `TP_PREFILL_HITS = 0`) and falls back to exact cold prefill with T1+T2 parity intact.
