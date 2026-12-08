# Ricohlm roadmap

**Midnight Signal** is the working direction: the NES itself runs a tiny open-weight transformer, and the player meets an original night-shift radio host in a polished controller-first cartridge. Give them a useful creative prompt or a short adventure worth replaying, not a text benchmark wearing a title screen. The 6502 owns real-time state, valid choices and display; the model generates bounded dialogue and flavor, never game authority. Period mapper silicon, original 6502 product code and no external compute remain hard constraints. Host-only conversion, training and emulation keep their own boundaries. No weights or ROM images in git.

Midnight Signal also proves a second deliverable: a **reusable 6502 game-AI kit**, with the stock transformer runtime, a bounded game harness and an independent example ROM. The kit is source and a reproducible integration recipe, not a bundled service.

## Baseline and engineering envelope

- At baseline `c84ea34`, a fresh pinned-toolchain run passed audit, converter repeatability, T0/T3 and dual-mapper T1/T2 (five presets × eight generated tokens per mapper). The headless C runner injects a preset ID; it does **not** prove controller flow or CRT output. Independent MesenCE 2.2.1 matched four greedy SXROM tokens and rejected a wrong checksum. Its MMC5 run timed out, including a follow-up waiting for first token or explicit self-test failure. The cause is not known; hardware is not tested. See [#3](https://github.com/pueo-labs/ricohlm/issues/3) and [#5](https://github.com/pueo-labs/ricohlm/issues/5).
- Lead with SXROM for player acceptance while both targets keep existing parity. The [MMC1 driver](src/mapper_sxrom.inc) combines outer PRG selection and SRAM-bank bits; fixed banks 15 and 31 must remain mirrored, and NMI must never write mapper registers. EWROM has different RAM, CHR-ROM and mapper behavior; it is a distinct target, not a faster build assumed equivalent. Baseline ROM: 512 KiB PRG on both, 8 KiB CHR-RAM on SXROM, 8 KiB CHR-ROM on EWROM. A [NES 2.0 image](https://www.nesdev.org/wiki/NES_2.0) is not the board-specific raw payload. [MMC1](https://www.nesdev.org/wiki/INES_Mapper_001) · [MMC5/EWROM](https://www.nesdev.org/wiki/MMC5).
- [KV addressing](src/model/forward.inc) uses 340 bytes per position: 12 slots in PRG-RAM bank 0 after its 4 KiB working area and 24 slots in each of banks 1–3. At 84 positions there are only 16 + 32 + 32 + 32 = **112 raw tail bytes**, not a contiguous save region. Audit each bank, internal RAM/stack and CHR tiles before adding assets, text queues or saves. If the new feature needs space, size a named reservation and explicitly prove the resulting context cap; never assume free switchable PRG-ROM helps working RAM.
- NTSC gives about [2,273 CPU cycles from NMI to rendering](https://www.nesdev.org/wiki/Cycle_reference_chart), not an entire frame to update the PPU. Keep NMI fixed-bank and use bounded updates for dirty tiles, input and audio; measure worst-case interrupt/VBlank and stack paths under concurrent use. Define ring-full/backpressure behavior rather than silently overwriting text. Use [overscan guidance](https://www.nesdev.org/wiki/Overscan) and check real crop/contrast. Do not extrapolate to PAL.
- Timing anchor: the stock BOS-only first token took 12.16 s MMC5 / 16.77 s SXROM in NTSC-equivalent headless cycles from preset entry. Six-position `one_day` took 75.13 s / 105.24 s. Title and authored setup should be immediate; avoid making controls, essential clues, or progression wait for inference. Measure **confirm to useful visible fragment**, not just steady-state tokens/s. Record title/input feedback and cancel-to-idle separately; if a kernel cannot stop mid-step, state its tested safe boundary.

## Wave 6: reproduce and lock the platform

[#5](https://github.com/pueo-labs/ricohlm/issues/5), with [#3](https://github.com/pueo-labs/ricohlm/issues/3) in parallel when correct hardware is available. Pin MesenCE, a clean settings bootstrap, ROM and reference hashes. Capture reset, PPU warm-up, mapper init, self-test, first visible frame and first token; localize the MMC5 divergence before changing math. On SXROM prove exact tuple parity, fail on wrong CRC, wrong order, premature end and bounded timeout; replay at least one existing controller path without injecting RAM. Plan a separate board run with read-back and its own receipt. A flashcart smoke check and real mapper silicon are separate results.

**Exit:** green reproducible stock baseline, checked bank/cycle map and controller/CRT-crop replay for the claimed lead target; MMC5 is either independently verified or clearly marked pending, without holding an honestly SXROM-only emulator candidate. No hardware claim before #3 passes.

## Wave 7: play one good scene

[#4](https://github.com/pueo-labs/ricohlm/issues/4), with localization layout from [#8](https://github.com/pueo-labs/ricohlm/issues/8). One opening, one distinct character, two meaningful twists, and a generated beat. Compare compact and fuller model prompts at identical decode settings plus an authored control. Start with stock model and three screen states: choose, listen, continue/replay. Let the player turn off sound or move on without waiting; a no-result path should be explicit, never a canned “generated” reply. Fit first-screen art, default controls, and a quick sound motif without hiding focus or crowding the transcript.

**Exit:** a fresh player reaches a distinctive scene without typing or reading docs; both choices alter actual tokenized input; capture genuine provenance-labeled screenshots and separate input/latency/stop measurements. Independently replay cold boot through the first beat; no lost visible text or false post-cancel output. If latency defeats the design, shorten or remove the wait before adding modes. An exact prompt-prefix snapshot is optional only after compact prompts, with parity and space proof.

## Wave 8: finish the small game

[#9](https://github.com/pueo-labs/ricohlm/issues/9). Author a complete two-path story with two earned endings. A compact, typed 6502 state graph owns clues and consequences. Critical scene text is always available; late/failed generation never blocks a route. Test world seed independently of decoding seed and rendering/audio. Reserve a named checkpoint budget or ship seed replay rather than claiming a saved story; no saved KV. Preserve the Model Inspector as optional.

**Exit:** both endings reached through real pad input, one meaningful choice and, if advertised, one seeded world variation; replay deterministic within its stated scope. Verify missing model output, invalid state, new session and corrupt/old save handling. A fresh player wants to try a different route.

## Wave 9: package the claimed scope

[#8](https://github.com/pueo-labs/ricohlm/issues/8). Build English and Japanese UI assets against the same interaction contract; kana-first Japanese tiles only after readability and actual emitted-glyph tests. The [current generated text decoder](src/kernels/tokenizer.inc) clamps outside printable ASCII, so an authored Japanese interface is not a Japanese generation claim. Ship per-language ROMs if a shared cart compromises glyphs, responsiveness or working memory. README captures should show the actual title, choice, visible outcome and controls; tie each to build, language, mapper and evidence environment. Publish only what artifact/weight terms and repository policy permit; reproducible build instructions and hashes are useful even if the ROM is not redistributed.

**Exit:** the exact candidate has mapper-specific headers/digests, clean controller replay, natural localized UI for languages advertised, real README captures and explicit scope. Report simulation, independent emulator, flashcart and period mapper separately as pass/fail/not run. Hardware box/payload, tag and public release are separate decisions. A scoped English candidate can precede Japanese completion without representing both.

## Wave 10: share the reusable core

[#12](https://github.com/pueo-labs/ricohlm/issues/12). Establish the seam in Wave 7 without making the first game wait for an SDK. After the short game proves it, share three pieces: the pinned model/tokenizer and conversion recipe; a ca65 inference API with memory, timing and cancellation contracts; and a bounded event-to-prompt-to-output harness that keeps all real game state with the caller. Keep the first profile narrow: stock model on SXROM, with MMC5 and custom models qualified independently. [#15](https://github.com/pueo-labs/ricohlm/issues/15) makes Rust the maintained host-utility path, starting with cart inspection and exporter parity. The final normal adoption path is Python-free. Keep the old Python/NumPy checks only as transition oracles until the Rust route reproduces the exact artifacts and verification behavior; the cartridge remains 6502 and ca65/ld65 still assemble and link it.

**Exit:** a fresh developer builds a second, unrelated example ROM with the same core and stock model, supplies its own presentation and fallback, and reaches a verified useful generated result on a controller without editing inference kernels. Publish source, build/adoption notes and evidence; prove no-generation fallback, cancellation, mapper/VBlank safety and no state mutation from model output. No weights or ROMs assumed redistributable. This is a core project deliverable, not a requirement to ship the first playable scene.

**Adoption is an exit test, not a docs checkbox:** a developer unfamiliar with the code follows the Python-free quickstart, diagnoses an invalid input using the Rust CLI, opens a real ROM in the emulator and changes one example response without editing mapper offsets or inference kernels. Record time to first build and first edit. No hidden network calls, device writes, or overwrites by default. The exact ABI, context/buffer bounds, cancellation of stale output and disabled-model playability must pass on a declared hardware profile.

## Wave 11: grow by using the kit in different games

After #12 proves a second consumer, choose the next reference game based on the weakness worth fixing. [#13 Museum of Missing Things](https://github.com/pueo-labs/ricohlm/issues/13) qualifies evidence-bound creative dialogue without granting it authority over a clue or answer. [#14 Comet Dispatch](https://github.com/pueo-labs/ricohlm/issues/14) qualifies an enjoyable real-time loop with inference off/on under the same timed inputs, or proves that narration belongs strictly between rounds. Start with one at a time. Keep game art and rules in the examples and merge useful portable changes back into the shared kit instead of forking its inference paths.

**Exit per example:** a new developer can build it with documented tools, play a complete small loop from boot, and verify one useful live model contribution plus recovery when generation is disabled or fails. Record one concrete reusable improvement or a justified reason not to change the kit. Publish source, a genuine screenshot and an emulator replay tied to the exact model, mapper, and build. Readiness for these examples is not a gate for Midnight Signal.

## Optional research lanes, not blockers

| Lane | Admission test |
| --- | --- |
| [#10 Original-character chat](https://github.com/pueo-labs/ricohlm/issues/10) | Short controller-first creative exchange demonstrably worth keeping over authored controls. Honest context/replay boundaries and no generic-chat claims. |
| [#2 Custom student/foundry](https://github.com/pueo-labs/ricohlm/issues/2) | BYO permitted local teacher, frozen held-out tests, reproducible same-geometry export, parity and better short outcomes under the measured cart budget. No default swap until proof; training remains off-cart. |
| [#7 Original speech](https://github.com/pueo-labs/ricohlm/issues/7) | Try brief authored cues, then an unseen generated line through a bounded synthesizer. Measure fixed-bank space and DMC/controller behavior; do not call prerecorded cues narration. |
| [#6 Prompt Painter](https://github.com/pueo-labs/ricohlm/issues/6) | Explore separately: procedural tile grammar as control, model only if it improves prompt interpretation. Budget PPU tile/palette assets honestly; not image diffusion. |
| PAL timing; Famicom Keyboard | Independent hardware compatibility work with separate acceptance receipts, not inferred from NTSC/pad support. |

## Completed baseline phases (historical)

## The parity ladder

The float reference is `tools/reference/float_ref.py` matching llama2.c `run.c` on `stories260K.bin` + `tok512.bin`; it is a development-time reference, never a dependency. The integer reference is `tools/reference/int_ref.py` implementing [docs/math.md](docs/math.md) bit-for-bit; it is tooling, never linked into the ROM.

1. **T0 kernel parity:** each 6502 kernel (quarter-square matvec, MMC5 matvec, RMSNorm, softmax, SiLU, RoPE, argmax, sampler, CRC-16, tokenizer) matches `int_ref.py` bit for bit under `sim65` on randomized and edge-case vectors (all-127, all-minus-127, zeros, single nonzero).
2. **T1 layer parity:** per-layer activations of the built `.nes` ROMs, dumped from an emulator or headless NES harness, match `int_ref.py` bit for bit.
3. **T2 token parity:** the ROM's generated token IDs and running CRC-16 match `int_ref.py` for every receipt prompt.
4. **T3 model fidelity:** `int_ref.py` against `float_ref.py`: top-1 agreement, max logit difference, mean and max KL divergence, teacher forced, on a fixed multi-prompt corpus, plus zero residual saturation.

**No speed number without its parity status next to it.** **No real-hardware claim without a real-hardware run.**

**CI.** Because this repository is public, GitHub Actions CI runs on GitHub-hosted runners (`ubuntu-latest`) with no self-hosted runners, building the pinned cc65 toolchain from source/cache and never needing Nintendo ROMs or commercial firmware.

## Wave 1 (Stage 0): docs, research and architecture [DONE]

- README, roadmap, principles, agent rules, platform research, prior art, math specification, and [docs/architecture.md](docs/architecture.md).
- Verify `sim65` paravirtualization ABI (`$FFF4-$FFF9`), SXROM dual-fixed-bank mirroring (`bank 15 == bank 31`), MMC5 PRG mode 1 / ExRAM mode 2, and Mesen 2 CLI test-runner support.
- Specify modern-on-retro features: interactive prompt editor + on-ROM `tok512` BPE tokenizer, dual-view phosphor console (Story Terminal + Live Model Inspector), live green/amber palette toggle, live 60 Hz layer progress bar, deterministic Top-K/Temperature LFSR sampling + repetition penalty, optional 2A03 APU telemetry audio, battery-backed PRG-RAM settings persistence, and boot ROM self-test.

**Exit:** docs and architecture are complete, internally consistent, and every claim is tagged `[source]`, `[measured]`, `[derived]`, or `[estimate]`.

## Wave 2 (Stage 1): language-rule auditor, converter and blank boot ROM [DONE]

- **6502 language-rule auditor** (`tools/audit/auditor.s`): hand-written pure 6502 assembly (zero cc65 runtime) run under `sim65` using verified `$FFF4-$FFF9` host file I/O. Rejects non-ca65 files in `src/`, cc65 runtime `.import` symbols, unauthorized `.incbin` paths, forbidden coprocessor/FPGA register accesses outside period NES/MMC1/MMC5 maps, and tracked weight/ROM binaries.
- **Planted-violation test suite:** proves the 6502 auditor passes cleanly on `src/` and fails on at least 3 (target 5) planted violations.
- **Weight & tokenizer converter** (`tools/convert/convert.py`): downloads `stories260K.bin` and `tok512.bin`, verifies SHA-256 of both, emits column-major offset-binary int8 weight banks, block-float row scales, MMC5 row sums, closed-form LUTs, packed `tok512` vocabulary, and a deterministic SHA-256 manifest.
- **Blank NES 2.0 SXROM boot ROM:** boots to a phosphor-green/amber title screen with NES 2.0 header validation.

**Exit:** auditor passes on the tree and catches all planted violations; blank SXROM ROM assembles with a valid NES 2.0 header; converter manifest is byte-for-byte reproducible across two runs.

## Wave 3 (Stages 2 and 3): T3 integer reference and T0 6502 kernels under sim65 [DONE]

- **Float and integer host references** (`tools/reference/float_ref.py`, `tools/reference/int_ref.py`): run the full 5-layer model across the fixed receipt prompt corpus. Verify zero residual saturation and publish exact T3 fidelity metrics against the declared gate.
- **Optimized 6502 kernels** (`src/kernels/`):
  - Even-symmetry biased quarter-squares matvec (`matvec_qsq.s`) with zero-column skipping and unrolling.
  - MMC5 hardware multiplier matvec (`matvec_mmc5.s`) with offset-binary row-sum correction.
  - RMSNorm, RoPE, Softmax, SiLU/SwiGLU, Argmax, deterministic LFSR Top-K/Temp sampler + repetition penalty, CRC-16/CCITT, and BPE tokenizer encode/decode.
- **T0 kernel parity & cycle benchmark suite** (`test/sim65/`): pure 6502 harnesses under `sim65 -c` proving bit-for-bit parity on randomized + edge-case vectors and recording exact measured cycles/MAC in `docs/math.md`.

**Exit:** T3 passes its gate with zero saturation; T0 passes for every kernel under `sim65`; measured cycles/MAC replace estimates in `docs/math.md`.

## Wave 4 (Stages 4 and 5): full SXROM and MMC5 ROMs, modern UX and T1/T2 parity [DONE]

- **Complete 5-layer 6502 forward pass** (`src/model/`) banked across 512 KiB PRG-ROM with 84-token KV cache in 32 KiB PRG-RAM.
- **Modern Phosphor CRT Console** (`src/ui/console.inc`, `src/apu_sram.inc`):
  - Story Terminal + Select-toggled Model Inspector (top-4 logit bar chart, KV meter, saturation counter, build/table CRC).
  - Live Green/Amber phosphor palette toggle, live 60 Hz layer progress bar, preset-driven prompt flow and sampling/repetition/audio controls; the player-facing keyboard is not verified or required by this baseline.
  - Battery-backed PRG-RAM settings persistence and boot table CRC self-test.
- **Dual-mapper builds:** `ricohlm_sxrom.nes` (Mapper 1, mirrored fixed banks 15 & 31, CHR-RAM) and `ricohlm_mmc5.nes` (Mapper 5, EWROM CHR-ROM, `$5205/$5206` multiplier, `$5C00-$5FFF` ExRAM).
- **Emulator verification (`test/emu/`):**
  - Fast cycle-accurate headless NES-2.0 runner (`nes_harness.c`, tooling only) executing the actual compiled SXROM and MMC5 `.nes` images end-to-end, verifying T1 layer parity and T2 token parity + CRC-16 on every receipt prompt, and measuring exact cycles/token and SXROM-vs-MMC5 speedup.
  - Mesen 2 headless Lua verification script (`mesen_verify.lua`) for cross-emulator checks.

**Exit:** T1 and T2 pass on both `ricohlm_sxrom.nes` and `ricohlm_mmc5.nes`; measured cycles and seconds/token for both mappers are published with their parity tier and harness label.

## Wave 5: verification infrastructure [DONE in the local baseline]

- GitHub Actions workflow (`.github/workflows/ci.yml` on `ubuntu-latest`) running audit, converter reproducibility, T0 `sim65` tests, T3 fidelity gate, dual-mapper ROM builds, and T1/T2 ROM parity checks on every push and PR.
- Dedicated bug-hunt pass (NMI/MMC1 concurrency, bank boundaries, overflow/wraparound, stack depth, PPU VBlank budget).
- Dedicated security and hygiene review (SHA-256 pins, input bounds, path safety, zero committed binaries, strict language-rule enforcement).
- Unified build CLI (`tools/build.py`), clean docs with measured receipts, tracked CI workflow; a tagged release is a separate decision, not evidence from this baseline.
