# Roadmap

Small stages, in order. Each stage has an exit criterion that can be run or measured, and a stage is not done until its criterion is met and written down in the repo. This is a plan, not a promise.

All stages follow the language rule in the [README](README.md): 6502 assembly only in the product, period mapper chips only, tooling labeled as tooling. Weights and ROM images are never committed.

**How correctness is measured (the parity ladder).** The float reference is llama2.c `run.c` at a pinned commit on `stories260K.bin`; it is a development-time reference, never a dependency. The integer reference is a host program in `tools/reference/` that implements [docs/math.md](docs/math.md) exactly; it is tooling, never linked into the ROM.

1. **T0 kernel parity:** each 6502 kernel (matrix-vector, RMSNorm, softmax, SiLU, RoPE, argmax) matches the integer reference bit for bit under sim65 on randomized and edge-case vectors (all-127, all-minus-127, zeros, single nonzero).
2. **T1 layer parity:** per-layer activations of the ROM, dumped from an emulator, match the integer reference bit for bit.
3. **T2 token parity:** the ROM's generated token ids match the integer reference for every receipt prompt.
4. **T3 model fidelity:** the integer reference against the float reference: top-1 agreement, maximum logit difference and mean and maximum KL divergence, teacher forced, on a fixed corpus. The gate value is declared before the first run and published with the result.

**No speed number without its parity status next to it.** **No real-hardware claim without a real-hardware run.**

**CI.** No workflow is committed at the docs stage. When CI arrives it runs on the owner's private self-hosted runners with user-space toolchain installs only (no system packages, no root), and it never needs Nintendo ROMs or commercial firmware.

## Stage 0: docs and research (this commit)

README, roadmap, principles, agent rules, platform research, prior art and the math specification, with every claim sourced or tagged.

**Exit:** the owner has reviewed the docs and the mapper choice.

## Stage 1: language-rule auditor and tooling skeleton

- The first code milestone: a language-rule auditor written in 6502 assembly and run under sim65, in the spirit of fortransformer's auditor. It scans `src/` and rejects anything that is not ca65 assembly or generated data: `.c` and `.h` files, cc65 runtime imports (`.import` of cc65 library symbols), `.incbin` of anything except converter output, and references to coprocessor or FPGA registers outside the MMC1 and MMC5 register maps. It also fails the build if a weight or ROM file is tracked by git.
- Pin cc65 to an exact commit and record it. Build a blank NES 2.0 image for SXROM (mapper 1) that boots to a phosphor-green title screen.
- Converter (tooling): download `stories260K.bin`, verify SHA-256, write int8 tables and scales per [docs/math.md](docs/math.md), and print a table manifest with checksums.

**Exit:** the auditor passes on the tree and fails on three planted violations; the blank ROM boots in an emulator; the converter manifest is reproducible byte for byte on two runs.

## Stage 2: kernels under sim65 (first proof)

- Matrix-vector kernel (quarter squares), 24-bit accumulators, RMSNorm, softmax, SiLU, RoPE and argmax, each with its cycle count measured under sim65.
- Host integer reference for the same kernels.

**Exit:** T0 passes for every kernel. The measured cycles per MAC replaces the baseline in docs/math.md.

## Stage 3: whole forward pass, integer reference first

- The integer reference runs the full model and passes T3 against llama2.c with the declared gate.
- Residual saturation counter reads zero on the corpus, or the format widens.

**Exit:** T3 passes and its numbers are published with the gate.

## Stage 4: first token on an emulator

- The ROM generates tokens on SXROM, with weights banked across 512 KiB PRG-ROM and the KV cache in 32 KiB PRG-RAM.
- Per-token cycle counter on screen; emulator-side dump of activations for T1.

**Exit:** T1 and T2 pass for the receipt prompts in an emulator, with measured seconds per token printed next to the parity status.

## Stage 5: MMC5 build

- Same model on an EWROM-class MMC5 configuration (32 KiB PRG-RAM), using the hardware multiplier with the offset-binary correction.
- Measure whether the multiplicand register persists between products, and the real loop cost.

**Exit:** T1 and T2 pass on the MMC5 build; the speedup over SXROM is measured, not estimated.

## Stage 6: real hardware

- Run on a real NES or Famicom with a period mapper. The board, mapper chip, memory chips and any flash or EPROM arrangement are written down. Whether a flash cartridge that implements the mapper in programmable logic counts as "period hardware" is an owner decision recorded before the run (see [docs/research.md](docs/research.md)).
- Receipt: photo or video of the screen, the on-screen output CRC, and the matching host-reference CRC.

**Exit:** a real-hardware token stream that matches the host reference, published with its setup.

## Later, only if earlier stages pass

- Optional temperature sampling with a printed seed.
- PAL timing support.
- A short write-up of what the 2A03 taught us.
