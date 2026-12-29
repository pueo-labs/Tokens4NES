# Tokens4NES 6502 Game-AI Kit Guide

This guide documents the reusable 6502 transformer runtime (`TOKENS4NES_ABI_VER = $01`) introduced for Issue #12 and shows how to integrate stock `stories260K` inference into an unrelated NES homebrew ROM using only ca65 assembly and the offline Rust CLI (`tools/tokens4nes-cli`).

## Before you build or share a cart

This is an independent homebrew kit. Use your own game's identity and original or expressly cleared code, art, fonts, music and voice. NES and Famicom describe compatibility only. You do not need Nintendo ROMs, firmware, lockout code or assets. Keep generated ROMs and weights out of git. A successful emulator build or personal cart test does not clear redistribution. Follow the [homebrew release policy](homebrew-release-policy.md) before sharing a binary or making cartridges.

## Add a voice or a generated picture

Harbor Signal streams a call to the APU one phone at a time. Dusk Field Notes develops a print over several foreground calls and publishes it during vblank. Choose the component by its output and reserve its bank, memory and audio or display resources. [Game comparison and captures](game-components.md), [speech ABI](game-speech-component.md) and [picture ABI](game-image-component.md).

## 1. Runtime Boundary & Ownership

Include [src/runtime/tokens4nes_rt_bundle.inc](../src/runtime/tokens4nes_rt_bundle.inc) once inside your fixed bank scope (`FIXED_A` / `FIXED_B` on SXROM, or `FIXED_B` on MMC5). It links the mapper driver, all integer 6502 kernels, `forward_pass`, `rom_selftest`, and `tokens4nes_rt.inc`.

| Resource | Owner | Notes |
| --- | --- | --- |
| Zero Page `$00-$5F`, `$A0-$AF` | Runtime | Inference math, KV pointers, CRC-16, hardened ABI state (`ZP_RT_ACT_*`, `ZP_RT_LAST_ERR`, `ZP_RT_CANCEL_REQ`) |
| Zero Page `$B0-$BF` | Consumer game | 16 bytes reserved exclusively for your game state & NMI scratch |
| CPU RAM `$0200-$02FF` | Consumer game | OAM shadow / ASCII display ring buffer |
| CPU RAM `$0300-$07FF` | Runtime | Activations, Q/K/V scratch, matvec RAM stub |
| PRG-RAM `$6000-$6EFF` (Bank 0) | Runtime | Logits, token history, decoded ASCII token buffer (`PRG_TOK_BUF`) |
| PRG-RAM `$6F80-$6FFF` (Bank 0) | Consumer game | 128-byte battery-backed save slot, disjoint from the KV cache |
| PRG-RAM banks the cartridge cannot reach | Consumer game (optional) | Battery save gallery: Imagine uses bank 1, Pulse Deck bank 3 (KV positions 60-83, beyond its 6-position jobs). See [save-format.md](save-format.md) |
| PRG-RAM `$7000-$7FFF` (Bank 0) & `$6000-$7FFF` (Banks 1-3) | Runtime | 32 KiB 84-token KV cache |
| PRG Banks `0..14`, `16..20` | Runtime | Stock `stories260K` int8 weights, LUTs, and 512-token vocabulary |
| PRG Bank `21` (`CHRROM` on MMC5) | Consumer game | Your 8x8 tile font / graphics |

### NMI Safety Rule
- Your `nmi_handler` MUST NEVER write to MMC1 (`$8000-$FFFF`) or MMC5 PRG/RAM bank registers.
- To cancel an active inference job from `nmi_handler` (for example on a `B` button press), write `1` to `ZP_RT_CANCEL_REQ` (`$A7`). The runtime checks `ZP_RT_CANCEL_REQ` at every transformer layer boundary (5 layers per token, so cancel latency is at most 1/5th of a token) and discards any uncommitted fragment.
- Keep your NMI handler strictly under the 2,273-cycle NTSC VBlank budget. Split large nametable redraws across multiple frames using dirty flags (see [examples/notice_board/notice_board.inc](../examples/notice_board/notice_board.inc), worst-case NMI = 1,408 cycles).

## 2. Public ABI (`TOKENS4NES_ABI_VER = $01`)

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

Entry points (hardened lifecycle, Issue #22):
1. `rt_init`: Initializes the mapper, installs the fast RAM matvec stub, and runs `rom_selftest` (CRC-16/CCITT over Banks 19 and 20). Returns `A = RT_READY` or `RT_ERROR`.
2. `rt_begin_job`: Enforces strictly 1 in-flight request. Inputs `ZP_RT_PROMPT_PTR` (16-bit LE prompt token ID array), `ZP_RT_PROMPT_LEN` (>= 1), `ZP_RT_MAX_GEN` (>= 1, `prompt_len + max_gen <= 84`). Returns `Carry = 0` and monotonic 8-bit epoch `A = req_id` (`1..255` wrap, skipping `0`) on admission, copying prompt parameters into immutable `ZP_RT_ACT_*` storage. On refusal, returns `Carry = 1` with `A = ZP_RT_LAST_ERR` (`RT_ERR_NOT_READY = 1`, `RT_ERR_BUSY = 2`, `RT_ERR_BADARG = 3`, `RT_ERR_CTX_FULL = 4`) without corrupting the active request.
3. `rt_step`: Advances the active job by one token position (prefill or generation). Returns `A = ZP_RT_STATE`.
4. `rt_get_fragment`: Pass your saved `req_id` in `A`. Read-once consumption: returns byte length in `A` (`PRG_TOK_BUF` holds NUL-terminated ASCII) and clears `ZP_RT_FRAG_LEN` to `0` ONLY if `req_id` matches and the job was not cancelled; subsequent reads for the same fragment return `0`.
5. `rt_cancel`: Explicitly aborts an in-flight job, clears `ZP_RT_FRAG_LEN`, and invalidates pending fragments.

All lifecycle invariants (not-ready, badarg, ctx-full, busy-preserve, read-once, cancel, and 256-request epoch wrap) are verified in a standalone 6502 `sim65` ABI suite (`tokens4nes-cli t0`).

The portable [ABI v1 lifecycle fixture](../test/abi/lifecycle-v1.txt) defines eight ordered cases for the T0 runner. A header gives the decimal ABI version and case count. Each remaining row names a case and its hexadecimal observations. Admission rows record carry, return value and state where sampled. Busy refusal also records the active pointer low byte and prompt length. Read-once records the wrong-handle, matching-handle and repeated read lengths. Cancel records the subsequent read length. Wrap records the minimum and final handles across 256 admissions. A missing row, changed expectation or extra output fails `tokens4nes-cli t0`.

## 3. Minimal Consumer Example: Village Notice Board

[examples/notice_board/notice_board.inc](../examples/notice_board/notice_board.inc) is a complete, standalone SXROM ROM with zero Midnight Signal code copied. It demonstrates:
- 3 village boards (`MILL SQUARE`, `HARBOR PIER`, `PINE TRAIL`) bound to distinct 2-token `stories260K` prompts.
- Bounded 4-token live bursts via `rt_begin_job` / `rt_step` / `rt_get_fragment`.
- Instant `MODEL: OFF` authored-only fallback (`SELECT`), `B` layer-boundary cancel, and day/evening palette toggle (`START`).

## 4. Change One Line, Rebuild Without Python, See It Change

Assuming you have `ca65`, `ld65`, `cargo`, and local `models/stories260K.bin` + `models/tok512.bin`:

1. Check your local toolchain and verified input SHA-256 hashes (read-only):
   ```sh
   cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- \
     doctor --model models/stories260K.bin --tokenizer models/tok512.bin
   ```
2. Edit one authored fallback line or prompt token ID inside the clearly marked `BEGIN / END EDITABLE SCENE DATA` block in [examples/notice_board/notice_board.inc](../examples/notice_board/notice_board.inc) (for example `str_fb0` or `nb_p0`). The tested edit replaces `MILL OPENS AT DAWN.` with `MILL OPENS AT NOON.` in `str_fb0`. Select then A shows the new posting. Right cites the same revised time with source M1.
3. Rebuild the ROM completely Python-free into a fresh directory (non-clobber default, staged atomically before publish, safe with spaces in paths):
   ```sh
   cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- \
     build --target notice-board \
     --model models/stories260K.bin --tokenizer models/tok512.bin \
     --out build/my_notice
   ```
4. Run deep offline ROM preflight (`#29`) on the built ROM and linker map:
   ```sh
   cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- \
     rom-check build/my_notice/notice_board_sxrom.nes --map build/my_notice/notice-board.map
   ```
5. Optionally extract raw PRG/CHR chip payloads for flashcart or programmer workflows:
   ```sh
   cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- \
     pack build/my_notice/notice_board_sxrom.nes --out-dir build/payloads --dry-run
   ```

Run `tokens4nes-cli starter-check` after `build-all` to repeat the edit in an isolated checkout with spaces in its paths. It rebuilds both versions, reads both postings and cited times using controller input, and compares four live tokens with the integer reference. Notice Board has seven direct runtime calls in its consumer source: one initialization, two admissions, one step and three read-once fragment reads. Cancellation writes the runtime request flag at the input boundary. The screen, queue and artwork are consumer code.

## 5. Additional Reference Games Using the Same Kit

- **Museum of Missing Things** ([examples/museum/museum.inc](../examples/museum/museum.inc), Issue #13): [six connected nights](player-notes.md#museum-of-missing-things) with a persistent journal. The curator can caption the last inspected stand. Authored evidence determines which exhibit disappeared.
- **Comet Dispatch** ([examples/comet_dispatch/comet_dispatch.inc](../examples/comet_dispatch/comet_dispatch.inc), Issue #14): 60 Hz real-time orbital routing action game that runs pure deterministic 6502 gameplay at full speed and invokes `tokens4nes_rt.inc` strictly in a serial intermission sign-off (cancelable with `B`, skip/off via `SELECT`).
- **Midnight Desk** ([examples/signal_chat/signal_chat.inc](../examples/signal_chat/signal_chat.inc), Issues #10 & #26): original-character chat desk with player Motif conditioning (`BELL`/`BOAT`/`STAR`), explicit `REQ:08/84` budget, and safe `B`-cancel.
- **Intermission Club** ([examples/intermission_club/intermission_club.inc](../examples/intermission_club/intermission_club.inc), Issue #27): 2-room comedy showcase (`ALL-AGES` vs `AFTER HOURS`) with room-switch stage isolation and callback loop.
- **Low Water Village** ([examples/low_water/low_water.inc](../examples/low_water/low_water.inc), Issue #28): walkable 4-location RPG village with Ferry vs Seed Beds consequence memory (`LW01` SRAM) and history-conditioned Inn rumors.
- **Nowhere AM** ([examples/nowhere_am/nowhere_am.inc](../examples/nowhere_am/nowhere_am.inc), Issue #31): procedural radio (`NA01` dual-slot monotonic boot counter across 64 editions, `SELECT` `#00` repro) + pure-6502 `$4011` 7-bit DAC formant speech (`src/kernels/dac_speech.inc`).
- **TURTLE: A Very Slow Journey** ([examples/turtle/turtle.inc](../examples/turtle/turtle.inc)): cozy multi-day 2bpp pond journey (`TR01` SRAM) celebrating the 6502's pace of 12 to 19 seconds per token (T2 exact in the Rust NES emulator).
- **PULSE DECK** ([examples/pulse_deck/pulse_deck.inc](../examples/pulse_deck/pulse_deck.inc)): endless autonomous 4-channel 2A03 electronica groovebox (House, Trance, Chill, Techno) whose 16-step melody, harmony arps, and chord progressions continuously evolve from live `stories260K` tokens while the 60 Hz NMI synthesizer pumps uninterrupted.
- **6502 Agent Studio** ([examples/pi_harness/pi_harness.inc](../examples/pi_harness/pi_harness.inc)): on-cart agent harness featuring a 3-row D-pad keyboard, live on-cart 6502 SentencePiece `tok512` encoder, pulsing 60 Hz `THINKING L1/5..L5/5` progress bar, System Prompt & Agent Maker (`PI01` battery SRAM), Q9 tool dispatch, automatic `$4011` 7-bit DAC read-aloud speech, and a live 60 Hz Benchmark tab with `STD`, `JOKE`, `POEM`, and `TALE` modes (`TTFT`, `4-TOK`, `CRC`, `RES SAT`).
- **Idea Forge** ([examples/idea_forge/idea_forge.inc](../examples/idea_forge/idea_forge.inc), Issue #82): plans ten game idea cards from authored blocks, checks them with six deterministic critics, revises what fails and drafts each title with a custom student through a word trie. Nib shows the real step, B stops at any moment with ten complete cards, and chosen cards go to a battery gallery (kind 4). [Design, model and evidence](idea-forge.md).

### Build Idea Forge on one board

From the checkout, with both pinned model files available, run either command.

```sh
cargo t4n build --target idea-forge --out-dir build/cards
cargo t4n build --target idea-forge-mmc5 --out-dir build/cards
```

Both targets train or reuse the same [title student](idea-forge.md) as `build-all`. Omit model overrides. The first build can take longer while the student trains locally. Add `--dry-run` to inspect the plan without writing files or training. Add `--force` to replace an existing build after verification.

## 6. Agentic NES Game Maker (`tokens4nes-cli game-maker` + Skill)

### Make a game outside the checkout

Start with a trusted Tokens4NES checkout and `ca65` and `ld65` on PATH. Run `cargo t4n ci models` once while connected, or copy the two verified files from another prepared checkout into `models/`. The [setup check](../README.md) uses `doctor` to verify the pinned inputs. Build the CLI once with `cargo build --release --manifest-path tools/tokens4nes-cli/Cargo.toml`. In an empty project directory, work offline with the resulting executable.

```sh
kit="/path/to/Tokens4NES"
cli="$kit/tools/tokens4nes-cli/target/release/tokens4nes-cli"
"$cli" game-maker scaffold --repo-root "$kit" --name clock --genre cozy --out clock
# Edit the quoted gm_fb2 line in clock/clock.inc. Keep it at 26 characters including padding.
"$cli" game-maker verify --repo-root "$kit" --source clock --out out --capture preview.png --json
```

Open `preview.png` at 4x and try `out/rom_clock_sxrom.nes`. Verification checks authored play, cancellation and live generation before publishing. A broken scene leaves the last successful ROM, map and preview in place. The kit supplies assembly includes, linker layout and default model files. Relative source, output, preview and explicit model or tokenizer paths start in your working directory. Use the same tokenizer for both commands.

Start offline with `--provider mock`. Use a trusted loopback server for local inference and verify that it does not forward requests. The local adapters accept localhost, 127.0.0.1 or [::1] with a standard chat path. Only a dedicated `--api-key-env TOKENS4NES_LOCAL_KEY` is accepted for local authentication. Custom remote endpoints are unsupported.

The OpenRouter example only previews routing. Review the exact destination, model, idea, repair history and maximum iterations with the user. A key never grants permission. After explicit approval, replace `--preview-route` with `--approve-openrouter-cents N` using the authorized USD cent limit. Use a dedicated `OPENROUTER_API_KEY` with a non-resetting [provider limit](https://openrouter.ai/docs/api/reference/limits) at or below that amount including BYOK. The CLI checks that policy before sending content. The provider enforces the cap. Actual charges remain unknown until reconciled. Source sharing with `--full-asm` also requires `--approve-source`. Never retry on a different route without fresh approval.

To build a brand-new 6502 LLM NES game with a local coding model (Ollama, LM Studio, llama.cpp, vLLM), OpenRouter, or any coding agent that reads skills, use [skills/tokens4nes-game-maker/SKILL.md](../skills/tokens4nes-game-maker/SKILL.md) together with `tokens4nes-cli game-maker`:

```bash
# 1. Offline starter scaffold + exact tok512 prompt lookup + closed-loop verify
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- \
  game-maker scaffold --name moon_garden --title "MOON GARDEN" --genre cozy --voice --sram --out build/moon_garden

cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- \
  game-maker verify --source build/moon_garden --capture build/moon_garden-output/preview.png --json

# 2. Automated self-healing loop with local Ollama (zero cloud spend)
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- \
  game-maker create \
  --idea "A nocturnal botanical radio station on a quiet island" \
  --name moon_garden --genre cozy --voice --sram \
  --provider ollama --model qwen2.5-coder:14b \
  --out build/moon_garden --capture build/moon_garden-output/preview.png

# 3. Or with OpenRouter preview (no key or model request)
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- \
  game-maker create \
  --idea "A noir detective switchboard with live 6502 clues" \
  --name switchboard --genre mystery --palette amber --sram \
  --provider openrouter --preview-route --model qwen/qwen-2.5-coder-32b-instruct \
  --out build/switchboard --capture build/switchboard-output/preview.png
```

`game-maker verify` compares the four live tokens for scene two with the integer reference, checks the selected scene and visible cursor, and reaches the third authored posting both after cancellation and with the model disabled. The tool audits the assembler inputs and checks the NMI budget. Keep the preview outside the source directory. `game-maker create` puts the verified ROM and map in its output subdirectory. A failed route or capture preserves the preceding output set.

### A read-only skill on Notice Board

Left asks for a person. Right asks for a time. Use either twice across different boards. With the model enabled, the cartridge runs the tokenized question through the normal integer classifier and reads three signed logits from bank-zero RAM. It binds the pending request ID to the current board and renders only a matching, game-owned passage. A board change or Select during the request revokes it. The archive lookup uses the same factual passages immediately.

To change the opening time, edit `str_fb0` in `examples/notice_board/notice_board.inc`, build the Notice Board target and use Right at Mill Square. Keep the source label M1 for a revision to that passage. Change the expected words in the ordinary pad replay when revising its content. The wrong-source control should still reject a previous board's passage.

The Notice Board guide uses a bounded SXROM action head for its optional live lookup. Edit the source posting to change the fact that appears. The cartridge computes three signed scores and the game checks the current board, request and permitted fact before display. The A-button rumor still exercises full-vocabulary generation. [Measured tradeoffs](verification.md#wave-40-decoding-and-action-scoring)

The harbor sprites and tide animation live in the Notice Board consumer. The first authored reaction needs only its posting and the two-button interaction. The [before and after cartridge receipts](verification.md#wave-48-harbor-editing-and-dispatch) include reopening a posting after cancel.

## Keep pictures and songs in a save gallery

Include [src/save/gallery.inc](../src/save/gallery.inc) to give a cartridge a ring of CRC-checked slots in battery-backed PRG-RAM. Define `SV_ZP`, `SV_RAM`, `SV_SLOTS`, `SV_STRIDE`, `SV_KIND`, `SV_CART`, `SV_MAXLEN` and the `sv_map` and `sv_unmap` routines that select the gallery bank. Call `sv_scan`, `sv_next_target`, `sv_begin_write`, `sv_put` and `sv_finish` to save, and `sv_check`, `sv_begin_read` and `sv_get` to load. Write between frames from the main thread, never from the NMI, and keep PRG-RAM disabled while idle. Imagine ([examples/imagine/gallery.inc](../examples/imagine/gallery.inc)) and Pulse Deck ([examples/pulse_deck/gallery.inc](../examples/pulse_deck/gallery.inc)) are the worked examples. Follow the chord convention of the other kit games, SELECT with a direction or button, and show a note for every outcome. Pulse Deck saves with SELECT+LEFT and loads with SELECT+B. Use only a bank the runtime cannot reach on your cartridge, and add an assembly-time assertion that says why. [Format, space measurements and checks](save-format.md).

## Keep typed facts in a battery ledger

Include [src/save/ledger.inc](../src/save/ledger.inc) inside a switchable PRG-ROM bank behind a small fixed-bank trampoline (`117` bytes on SXROM, `67` bytes on EWROM) to store typed facts (`U8`, `U16_LE`, `MASK8`, `TEXT_ASCII` up to 26 bytes) on gallery kind `5` slots. Define `SV_*` plus `FL_ZP` (8 bytes), `FL_RAM` (48 bytes), `FL_CARD_BUF` (128 bytes), `FL_SESS_RAM` (136 bytes volatile session overlay), and `sv_map_read`, `sv_map_write`, and `sv_unmap`. Call `fl_write`, `fl_resolve`, `fl_clear`, `fl_share`, `fl_compile_card`, and `fl_verify_card_fresh` so deterministic 6502 code owns every fact and compiles a CRC-checked `FL_CARD_V1` state card that withholds undiscovered facts and invalidates stale model output. Verify both mappers and the every-store power-cut sweep with `cargo t4n ledger-check`. [Schema, timings and negative controls](fact-ledger.md).

## Constrain the model to a word list

Define `MODEL_HAS_ACTION_HEAD` and provide `model_try_select_action` and `model_try_action_head`. After the language-model head, the runtime calls `model_try_select_action` with the logits at `$6800` (16-bit, little-endian) and PRG-RAM bank 0 mapped. Return with carry set and `ZP_BEST_ID_L/H` holding your token to replace the stock argmax and repetition penalty, or carry clear to keep them. The CRC, the decoded fragment and the position update are unchanged, so a constrained decoder stays T2 checkable token by token. Idea Forge walks a trie of allowed title words this way, from bank 22 ([examples/idea_forge/planner.inc](../examples/idea_forge/planner.inc)); its host mirror is `idea_forge::draft` in [idea_forge.rs](../tools/tokens4nes-cli/src/idea_forge.rs).

## Show the wait with a companion

Include [src/ui/companion.inc](../src/ui/companion.inc) and its art [src/ui/companion_chr.inc](../src/ui/companion_chr.inc) to give a cartridge Nib, a small sprite character who performs while the model works. Define `CP_RAM` (24 bytes), `CP_OAM` (eight entries in your OAM page), `CP_TILE` and `CP_ATTR`. Report the real step with `cp_set` and model events with `cp_react`, call `cp_frame` once a frame and `cp_put_status` in vblank when `cp_dirty` is set, and pass a spare button to `cp_poke`. Nib only writes its RAM and OAM entries, so tokens, pictures and APU writes stay T2 exact with it on or off. Midnight Desk ([examples/signal_chat/companion.inc](../examples/signal_chat/companion.inc)) runs it from the NMI and Imagine ([examples/imagine/companion.inc](../examples/imagine/companion.inc)) from its frame loop. A game whose `$0200` page is all working RAM needs a free page first: Midnight Desk moved its ring and desk state to zero page the runtime never touches (`$60-$7F`, `$9C-$9D`, `$C0-$FF`), each guarded at build time with `ZP_ASSERT_FREE` from `src/zp_defs.inc`. [Routines, triggers, budget and checks](wait-companion.md).

## Play through a local controller session

Build the ROMs, then run `tokens4nes-cli player notice_board` or `tokens4nes-cli player comet_dispatch`. Each opens the ordinary SXROM image in the Rust NES emulator. A local client reads and writes one JSON object per line on standard I/O. The greeting identifies protocol version 1, the ROM SHA-256, NTSC timing, the initial frame and next sequence number. This is decision-step play. The emulator waits for a command and game time stands still between replies and new commands. Add `--pace` to advance the emulator at NTSC speed during each requested interval. It replies at the end of the interval. Request a single frame followed by Screen for frame-by-frame animation.

For Notice Board use Down to choose a posting, Select to change between the town crier and the archive, A to read, Left for who and Right for when. For Comet use Up or Down to change lanes and A to open the gate. The screen displays the incoming comet and the score. Both work with the same pad bits.

| A | B | Select | Start | Up | Down | Left | Right |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 128 | 64 | 32 | 16 | 8 | 4 | 2 | 1 |

For example, send these commands in order after boot to wait 200 frames, look at the screen, press Down for one frame and leave.

```jsonl
{"seq":1,"frame":0,"action":{"op":"advance","mask":0,"frames":120}}
{"seq":2,"frame":120,"action":{"op":"advance","mask":0,"frames":80}}
{"seq":3,"frame":200,"action":{"op":"screen"}}
{"seq":4,"frame":200,"action":{"op":"advance","mask":4,"frames":1}}
{"seq":5,"frame":201,"action":{"op":"leave"}}
```

Each command needs the latest frame and sequence number. Advance holds the mask for 1 to 120 emulated frames and releases every button at the end. For two distinct taps, advance with mask zero for at least one frame between them so the game samples the release. Back-to-back advances with the same mask act as one continuous hold. Each request may occupy up to 1,024 bytes including its newline. The server discards an oversized line and accepts the next valid request. Pause releases the pad and leaves the machine at its current frame. Leave and end-of-input close the local session. A stale command, conflicting directions or unknown field leaves the machine at the previous frame. Each response includes the digest of the visible frame and whether the picture changed. Screen also returns its native 256x240 PNG as hexadecimal bytes. The client can decode that field in memory. The interface exposes pixels only. Audio is available in the independent recordings in the [capture gallery](captures.md).

Use `{"op":"wait_change","frames":120}` as the action to wait with the pad released. It returns at the first different visible frame or the chosen limit, whichever comes first. The reply includes the elapsed frames and `wait.visible_change`. The comparison starts from the picture at the time of the request. Even an idle animation counts. An unchanged picture at timeout does not imply that the game has finished thinking. This works with normal and paced sessions. Synthetic controller times measured with this assistance should be labeled accordingly.

## Color in a generated game

The game maker defaults to `--palette scene` and chooses colors for the genre. For example, the cozy starter pairs a cool shadow with leaf green and lamplight. Explicit `--palette green` and `--palette amber` retain the phosphor presets. Background color is shared across the screen. Assign the remaining colors by 16x16 region and inspect the busiest frame with real controller focus visible. [NESdev background attribute layout](https://www.nesdev.org/wiki/PPU_attribute_tables) and [example game frames](captures.md#cartridge-color-gallery).

## Reading Comet Dispatch from the screen

During a Comet Dispatch controller session, send `{"op":"lane_view"}` with the latest sequence and frame. It returns a `lanes` object with the visible selected lane, comet lane and column, gate column and a flag for whether the displayed score already matches the displayed target. Lanes and columns start at zero. Each field comes from the native RGB frame. During a redraw, an absent or ambiguous marker or comet yields null. Before the rails appear, geometry is unavailable. The observation does not move the controller or run the clock. Ordinary Screen and Advance remain available throughout. [Matched controller routes](verification.md#wave-58-visible-dispatch-pilot).

## Replay the published controller sessions

These two synthetic traces use the same standard input as a live client. Notice Board selects the second posting and asks the archive for its time. Comet Dispatch replays the five presses found by the visible pilot, then checks the displayed goal at frame 223. A trace includes the frames with released buttons between presses. The matching reply file identifies the cartridge hash, NTSC region and protocol version and records every visible PNG digest. Use the emulator in this checkout to compare a session at the same revision.

```bash
cli() { cargo run --quiet --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- "$@"; }
for game in notice_board comet_dispatch; do
  cli player "$game" < "test/player/$game.jsonl" > "build/$game.session.jsonl" || exit 1
  diff -u "test/player/$game.expected.jsonl" "build/$game.session.jsonl" || exit 1
done
```

For a later human comparison, keep the command stream and replies locally and record the revision, assistance mode and whether the player chose to pause or leave. The example routes and their timings come from automation. The comparison above checks emulated frames without wall-clock pacing. The player can also use the same inputs with `--pace`; the greeting then records that choice. [Notice Board inputs](../test/player/notice_board.jsonl) and [Comet Dispatch inputs](../test/player/comet_dispatch.jsonl).
