# ricohlm 6502 Game-AI Kit Guide

This guide documents the reusable 6502 transformer runtime (`RICOHLM_ABI_VER = $01`) introduced for Issue #12 and shows how to integrate stock `stories260K` inference into an unrelated NES homebrew ROM using only ca65 assembly and the offline Rust CLI (`tools/ricohlm-cli`).

## Before you build or share a cart

This is an independent homebrew kit. Use your own game's identity and original or expressly cleared code, art, fonts, music and voice. NES and Famicom describe compatibility only. You do not need Nintendo ROMs, firmware, lockout code or assets. Keep generated ROMs and weights out of git. A successful emulator build or personal cart test does not clear redistribution. Follow the [homebrew release policy](homebrew-release-policy.md) before sharing a binary or making cartridges.

## 1. Runtime Boundary & Ownership

Include [src/runtime/ricohlm_rt_bundle.inc](../src/runtime/ricohlm_rt_bundle.inc) once inside your fixed bank scope (`FIXED_A` / `FIXED_B` on SXROM, or `FIXED_B` on MMC5). It links the mapper driver, all integer 6502 kernels, `forward_pass`, `rom_selftest`, and `ricohlm_rt.inc`.

| Resource | Owner | Notes |
| --- | --- | --- |
| Zero Page `$00-$5F`, `$A0-$A9` | Runtime | Inference math, KV pointers, CRC-16, ABI state, cancel flag |
| Zero Page `$B0-$BF` | Consumer game | 16 bytes reserved exclusively for your game state & NMI scratch |
| CPU RAM `$0200-$02FF` | Consumer game | OAM shadow / ASCII display ring buffer |
| CPU RAM `$0300-$07FF` | Runtime | Activations, Q/K/V scratch, matvec RAM stub |
| PRG-RAM `$6000-$6EFF` (Bank 0) | Runtime | Logits, token history, decoded ASCII token buffer (`PRG_TOK_BUF`) |
| PRG-RAM `$6F80-$6FFF` (Bank 0) | Consumer game | 128-byte battery-backed save slot, disjoint from the KV cache |
| PRG-RAM `$7000-$7FFF` (Bank 0) & `$6000-$7FFF` (Banks 1-3) | Runtime | 32 KiB 84-token KV cache |
| PRG Banks `0..14`, `16..20` | Runtime | Stock `stories260K` int8 weights, LUTs, and 512-token vocabulary |
| PRG Bank `21` (`CHRROM` on MMC5) | Consumer game | Your 8x8 tile font / graphics |

### NMI Safety Rule
- Your `nmi_handler` MUST NEVER write to MMC1 (`$8000-$FFFF`) or MMC5 PRG/RAM bank registers.
- To cancel an active inference job from `nmi_handler` (for example on a `B` button press), write `1` to `ZP_RT_CANCEL_REQ` (`$A7`). The runtime checks `ZP_RT_CANCEL_REQ` at every transformer layer boundary (5 layers per token, so cancel latency is at most 1/5th of a token) and discards any uncommitted fragment.
- Keep your NMI handler strictly under the 2,273-cycle NTSC VBlank budget. Split large nametable redraws across multiple frames using dirty flags (see [examples/notice_board/notice_board.inc](../examples/notice_board/notice_board.inc), worst-case NMI = 1,402 cycles).

## 2. Public ABI (`RICOHLM_ABI_VER = $01`)

States stored in `ZP_RT_STATE`:

| Value | Symbol | Meaning |
| --- | --- | --- |
| `0` | `RT_NOT_INIT` | Boot state before `rt_init` |
| `1` | `RT_READY` | Self-test passed; ready to admit a job |
| `2` | `RT_BUSY` | Job admitted / prefill in progress |
| `3` | `RT_FRAG` | New token decoded into `PRG_TOK_BUF` (read with `rt_get_fragment`) |
| `4` | `RT_DONE` | Requested token budget completed (final fragment readable once) |
| `5` | `RT_CANCEL` | Job cancelled cleanly; zero stale fragments |
| `6` | `RT_CTX_FULL` | Context limit (`RT_MAX_CONTEXT = 84`) reached or request exceeded limit |
| `7` | `RT_ERROR` | Self-test failed or invalid request (length 0); game may fall back to authored text |

Entry points:
1. `rt_init`: Initializes the mapper, installs the fast RAM matvec stub, and runs `rom_selftest` (CRC-16/CCITT over Banks 19 and 20). Returns `A = RT_READY` or `RT_ERROR`.
2. `rt_begin_job`: Inputs `ZP_RT_PROMPT_PTR` (16-bit LE prompt token ID array), `ZP_RT_PROMPT_LEN` (>= 1), `ZP_RT_MAX_GEN` (>= 1, `prompt_len + max_gen <= 84`). Returns `Carry = 0` and monotonic `A = req_id` on admission, or `Carry = 1` on refusal without corrupting prior state.
3. `rt_step`: Advances the active job by one token position (prefill or generation). Returns `A = ZP_RT_STATE`.
4. `rt_get_fragment`: Pass your saved `req_id` in `A`. Returns byte length in `A` (`PRG_TOK_BUF` holds NUL-terminated ASCII) ONLY if `req_id` matches and the job was not cancelled; otherwise returns `0`.
5. `rt_cancel`: Explicitly aborts an in-flight job and invalidates pending fragments.

## 3. Minimal Consumer Example: Village Notice Board

[examples/notice_board/notice_board.inc](../examples/notice_board/notice_board.inc) is a complete, standalone SXROM ROM with zero Midnight Signal code copied. It demonstrates:
- 3 village boards (`MILL SQUARE`, `HARBOR PIER`, `PINE TRAIL`) bound to distinct 2-token `stories260K` prompts.
- Bounded 4-token live bursts via `rt_begin_job` / `rt_step` / `rt_get_fragment`.
- Instant `MODEL: OFF` authored-only fallback (`SELECT`), `B` layer-boundary cancel, and Green/Amber phosphor toggle (`START`).

## 4. Change One Line, Rebuild Without Python, See It Change

Assuming you have `ca65`, `ld65`, `cargo`, and local `models/stories260K.bin` + `models/tok512.bin`:

1. Check your local toolchain (read-only):
   ```sh
   cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- doctor
   ```
2. Edit one authored fallback line or prompt token ID in [examples/notice_board/notice_board.inc](../examples/notice_board/notice_board.inc) (for example `str_fb0` or `nb_p0`).
3. Rebuild the ROM completely Python-free and verify its NES 2.0 header and SXROM mirror:
   ```sh
   cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- \
     build --target notice-board \
     --model models/stories260K.bin --tokenizer models/tok512.bin \
     --out build --force
   ```
4. Inspect the resulting ROM and linker residency:
   ```sh
   cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- \
     inspect build/notice_board_sxrom.nes --map build/notice-board.map
   ```
5. Optionally extract raw PRG/CHR chip payloads for flashcart or programmer workflows:
   ```sh
   cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- \
     pack build/notice_board_sxrom.nes --out build/payloads --dry-run
   ```

## 5. Additional Reference Games Using the Same Kit

- **Museum of Missing Things** ([examples/museum/museum.inc](../examples/museum/museum.inc), Issue #13): 3-exhibit authored logic puzzle where the model is strictly an optional live tour-guide caption (`MODEL: ON / OFF`) and has zero authority over clues or puzzle solutions.
- **Comet Dispatch** ([examples/comet_dispatch/comet_dispatch.inc](../examples/comet_dispatch/comet_dispatch.inc), Issue #14): 60 Hz real-time orbital routing action game that runs pure deterministic 6502 gameplay at full speed and invokes `ricohlm_rt.inc` strictly in a serial intermission sign-off (cancelable with `B`, skip/off via `SELECT`).
