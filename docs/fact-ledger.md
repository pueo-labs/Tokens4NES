# Typed Fact Ledger & State Card Compiler (#150)

Parity tier: `synthetic-fixture` (exact 6502-vs-Rust storage, resolution, state card compilation, power-cut recovery, overflow, and corruption verification on SXROM and EWROM; does not execute `src/model/forward.inc`).

## 1. Overview

[src/save/ledger.inc](../src/save/ledger.inc) adds a reusable typed fact ledger on top of [src/save/gallery.inc](../src/save/gallery.inc) as gallery record kind `5` (`FACT_LEDGER`, cartridge ID `4`). Instead of keeping bespoke battery structs per cartridge or asking a small language model to track facts inside an 84-position window, deterministic 6502 code owns every fact write, supersession, share snapshot, clear tombstone, and state card compilation.

- **Single schema across consumers:** Expresses per-thread chat notes and arithmetic results (`#137`), versioned world-state fields (`#128`), withheld clues until discovered (`#140`), and active-thread note selection (`#139`) without per-game special cases.
- **Period hardware only:** Verified on both SXROM (MMC1B with `$E000` bit 4 RAM-disable while idle) and EWROM (MMC5 with `$5113` bank selection and `$5102`/`$5103` unlocked strictly around writes, the first EWROM gallery in Tokens4NES).
- **Model never writes world truth:** Only `PLAYER_ACTION` (`1`), `GAME_RULE` (`2`), and `SHARE_COPY` (`3`) sources are accepted. Any unknown or model-originated source tag is rejected fail-closed.

## 2. Typed Fact Payload (`SV_KIND = 5`, 6 to 32 Bytes)

Each gallery slot uses the standard 11-byte `T4` commit-last CRC-16/CCITT-FALSE header from [save-format.md](save-format.md), followed by a typed fact payload:

| Offset | Bytes | Field | Validation Rules |
| --- | --- | --- | --- |
| `+0` | 1 | `key` | `1..255` (`0` rejected fail-closed as untyped) |
| `+1` | 1 | `scope` | `0` global, `1..255` isolated thread or contact scope |
| `+2` | 1 | `fact_type` | `1` `U8`, `2` `U16_LE`, `3` `MASK8`, `4` `TEXT_ASCII` |
| `+3` | 1 | `flags` | bit 0 `CLEARED`, bit 1 `SHARED_SNAPSHOT`, bit 2 `WITHHELD`, bit 3 `SESSION_ONLY`; bits `4..7` must be `0` |
| `+4` | 1 | `source` | `1` `PLAYER_ACTION`, `2` `GAME_RULE`, `3` `SHARE_COPY` |
| `+5` | 1 | `value_len` | `0` if `CLEARED`; `1` for `U8`/`MASK8`; `2` for `U16_LE`; `1..26` printable ASCII (`$20..$7E`) for `TEXT_ASCII` |
| `+6` | `n` | `value` | Exact value bytes (`6 + n == slot_payload_len <= 32`) |

Facts marked `SESSION_ONLY` live in a bounded 4-slot volatile CPU RAM overlay (`FL_SESS_RAM`) and never touch battery PRG-RAM, so a hardware reset clears session facts while persistent battery facts survive. Any `SESSION_ONLY` record smuggled into battery PRG-RAM is rejected on load.

## 3. Compiled State Card (`FL_CARD_V1`, up to 128 Bytes)

`fl_compile_card` compiles all live, non-cleared, non-withheld facts in one target scope into a fixed-header binary card sorted deterministically by ascending `key`, bounded to at most `8` entries and `128` bytes total:

| Offset | Bytes | Field |
| --- | --- | --- |
| `+0` | 2 | Magic `FC` |
| `+2` | 1 | Card version (`1`) |
| `+3` | 1 | Target `scope` |
| `+4` | 1 | `ledger_seq` (newest valid gallery sequence at compile time) |
| `+5` | 1 | `revision` (monotonic 8-bit revision counter) |
| `+6` | 1 | `entry_count` (`0..8`) |
| `+7` | 1 | `payload_len` (`0..118`) |
| `+8` | 2 | CRC-16/CCITT-FALSE (LE) over bytes `0..7` and all payload bytes |
| `+10` | `m` | Entries `[key, fact_type, flags, source, value_len, value...]` |

`fl_verify_card_fresh` (6502) and `FactLedger::guard_model_phrasing` (Rust) fail closed on corrupt CRCs, cross-scope cards, stale `ledger_seq`/`revision` drift after any update, missing or withheld facts, state-mutation directives (`SAVE `, `SET `, `CLEAR `, `SHARE `), and factual mismatches.

## 4. Measured Footprint & Timing (`cargo t4n ledger-check`)

Measured by assembling [examples/fact_ledger/rom_sxrom.s](../examples/fact_ledger/rom_sxrom.s) and [examples/fact_ledger/rom_mmc5.s](../examples/fact_ledger/rom_mmc5.s) with `ca65`/`ld65`, inspecting the linker maps and `FL01` receipts, and timing exact 6502 cycles in the Rust NES emulator (`29,780.5` cycles per NTSC frame; parity tier: `synthetic-fixture`):

| Board | Fixed-Bank Trampoline | Switchable `BANK01` | PRG-RAM (Bank 3) | `fl_write` | `fl_resolve` | `fl_compile_card` (4 keys) | Every-Store Power-Cut Sweep |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| SXROM (MMC1B) | 117 B (<= 128 B) | 2,023 B | 4,096 B (64 x 64 B) | 10,359 cyc (0.35 fr) | 14,108 cyc (0.47 fr) | 277,070 cyc (9.30 fr) | 19/19 (18 old `MISO`, 1 new `MILO`) |
| EWROM (MMC5) | 67 B (<= 128 B) | 2,023 B | 4,096 B (64 x 64 B) | 10,119 cyc (0.34 fr) | 13,856 cyc (0.47 fr) | 275,234 cyc (9.24 fr) | 19/19 (18 old `MISO`, 1 new `MILO`) |

## 5. Verification & Negative Controls

Run the full host and dual-mapper 6502 suite with:

```sh
cargo t4n ledger-check
```

The suite (also wired into `ci evals` and `all`) verifies:

1. **Shared portable scenarios:** 8/8 cases in [test/memory/fact-ledger-scenarios.json](../test/memory/fact-ledger-scenarios.json) (depth-1 and depth-2 corrections, thread isolation, share snapshots with private follow-up edits, independent clears, reset clearing session facts while preserving battery facts, withheld-fact exclusion and reveal, stale-card invalidation and abstention, and multi-consumer Low Water / Bell Below / Saga Chat records).
2. **Bit-exact 6502-vs-Rust card parity:** Compiled `FL_CARD_V1` bytes and CRC-16 match bit-for-bit across SXROM, EWROM, and the Rust oracle in [tools/tokens4nes-cli/src/fact_ledger.rs](../tools/tokens4nes-cli/src/fact_ledger.rs), plus `save export` and `save import` round-trip byte-for-bit.
3. **Every-store power-cut sweep:** Interrupts a real 6502 `MISO -> MILO` update after every single byte write to PRG-RAM bank 3 (`19` snapshots per board) and cold-boots each image; every image recovers exact `MISO` or exact `MILO`, never defaults and never a torn mix.
4. **Negative controls:** Untyped `key = 0`, invalid `fact_type`, forbidden model-originated `source = 4`, reserved flag bits, non-ASCII text bytes, payload overflow (`27 B > 26 B`), strict-cap 64-slot overflow refusal and clean ring wrap past 64 slots with zero out-of-bounds writes, card entry overflow (`9 > 8`), 1-bit card CRC corruption, 1-bit battery slot corruption recovering the previous valid slot, and smuggled `SESSION_ONLY` battery flags.
