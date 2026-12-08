# Roadmap

Small waves, in order. Each stage has an exit criterion that can be run or measured, and a stage is not done until its criterion is met and written down in the repo. This is a plan, not a promise.

All stages follow the language rule in the [README](README.md): 6502 assembly only in the product, period mapper chips only, tooling labeled as tooling. Weights and ROM images are never committed.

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
- **Modern Phosphor CRT Console** (`src/ui/`, `src/apu.s`, `src/sram.s`):
  - Story Terminal + Select-toggled Model Inspector (top-4 logit bar chart, KV meter, saturation counter, build/table CRC).
  - Live Green/Amber phosphor palette toggle, live 60 Hz layer progress bar, interactive prompt studio (presets + D-pad phosphor keyboard + sampling mode/seed/rep-penalty/audio controls).
  - Battery-backed PRG-RAM settings persistence and boot table CRC self-test.
- **Dual-mapper builds:** `ricohlm_sxrom.nes` (Mapper 1, mirrored fixed banks 15 & 31, CHR-RAM) and `ricohlm_mmc5.nes` (Mapper 5, EWROM CHR-ROM, `$5205/$5206` multiplier, `$5C00-$5FFF` ExRAM).
- **Emulator verification (`test/emu/`):**
  - Fast cycle-accurate headless NES-2.0 runner (`nes_harness.c`, tooling only) executing the actual compiled SXROM and MMC5 `.nes` images end-to-end, verifying T1 layer parity and T2 token parity + CRC-16 on every receipt prompt, and measuring exact cycles/token and SXROM-vs-MMC5 speedup.
  - Mesen 2 headless Lua verification script (`mesen_verify.lua`) for cross-emulator checks.

**Exit:** T1 and T2 pass on both `ricohlm_sxrom.nes` and `ricohlm_mmc5.nes`; measured cycles and seconds/token for both mappers are published with their parity tier and harness label.

## Wave 5: CI, bug hunt, security review, polish and release [DONE]

- GitHub Actions workflow (`.github/workflows/ci.yml` on `ubuntu-latest`) running audit, converter reproducibility, T0 `sim65` tests, T3 fidelity gate, dual-mapper ROM builds, and T1/T2 ROM parity checks on every push and PR.
- Dedicated bug-hunt pass (NMI/MMC1 concurrency, bank boundaries, overflow/wraparound, stack depth, PPU VBlank budget).
- Dedicated security and hygiene review (SHA-256 pins, input bounds, path safety, zero committed binaries, strict language-rule enforcement).
- Unified build CLI (`tools/build.py`), clean docs with measured receipts, tidy main branch with green CI, and tagged release if appropriate.

## Stage 6: real hardware (owner milestone)

- Flash or burn `ricohlm_sxrom.nes` (and optionally `ricohlm_mmc5.nes`) onto a real NES or Famicom cartridge, documenting the exact board, mapper silicon, memory chips, and flash/EPROM arrangement.
- Receipt: photo or video of the CRT screen showing generated text, per-token timing, and matching on-screen CRC-16 against `tools/reference/int_ref.py`.

**Exit:** a real-hardware token stream matching the host reference, published with its hardware setup.

## Later, only if earlier stages pass

- PAL 50 Hz timing auto-detection and clock-adjusted seconds/token display.
- Famicom Keyboard (`$4016/$4017` matrix) direct typing alongside the NES D-pad keyboard.
- Technical write-up of what the 2A03 taught us.
