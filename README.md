# ricohlm

**A real open-weight transformer, running on a real NES cartridge, in 100% 6502 assembly.** ricohlm runs the open TinyStories `stories260K` checkpoint, converted to int8 with no training, on period mapper hardware: the Ricoh 2A03 does every multiply, the cartridge holds the weights, and a host integer reference checks every number it produces.

```
> be 2A03
> one 6502 core at 1.79 MHz
> no multiply instruction
> 2 KB of RAM
> asked to run a transformer
> mfw it is just a lot of adds
```

**Status: docs and research only.** There is no code, no ROM and no measurement on real hardware yet. Every speed figure in this repository is an estimate or a simulator measurement and is labeled as one.

## Why the NES

The Famicom and NES CPU is a Ricoh 6502 core at 1.789773 MHz (NTSC) with no decimal mode and no multiply instruction ([nesdev CPU](https://www.nesdev.org/wiki/CPU)). Its answer to running out of room was the cartridge: mapper chips such as the MMC1 and MMC5 bank-switched far more ROM and RAM into a small address window than the console could see on its own ([MMC1](https://www.nesdev.org/wiki/MMC1), [MMC5](https://www.nesdev.org/wiki/MMC5)).

ricohlm takes that culture literally. The weights live in banked PRG-ROM the way level data always did, the key/value cache lives in the battery-RAM chip the way save files always did, and the arithmetic is shifts, adds and table lookups the way every NES game did its math.

## What makes it different

Two NES language models already exist and both are impressive (see [docs/prior-art.md](docs/prior-art.md)). Both trained their own model for the console. ricohlm trains nothing: it takes an existing open Llama-architecture checkpoint (RMSNorm, rotary attention with grouped KV heads, SwiGLU) exactly as published, quantizes it with a documented rule, and proves on every token that the cartridge computes what the integer specification says. The goal is a real-hardware run on a period mapper board, with receipts.

## The language rule

> 6502 assembly only in the product. No C, no libraries, no borrowed kernels. Period mapper chips only.

- **Product:** every byte of the ROM comes from hand-written ca65 assembly in `src/` plus data tables generated from the published checkpoint. No cc65 C runtime, no third-party 6502 libraries, no copied math routines.
- **Hardware:** MMC1 on an SXROM-class board or MMC5 on an EWROM-class board. The MMC5's built-in 8x8 multiplier is allowed because it shipped in the chip. No microcontroller, FPGA compute engine, coprocessor or accelerator in the cartridge, ever.
- **Tooling, labeled as tooling:** the ca65/ld65 assembler and linker invocation, the weight converter that turns the checkpoint into int8 tables, the host integer reference, the sim65 unit tests and the emulator test scripts live under `tools/` and `test/`. They are never linked into the ROM and the ROM never needs them to run.
- **Network:** none. The ROM has no network path; the tooling makes no network calls except an explicit, checksum-verified checkpoint download.
- **Weights:** never committed. The converter fetches `stories260K.bin` (MIT, [karpathy/tinyllamas](https://huggingface.co/karpathy/tinyllamas)) and verifies its SHA-256.

## How it will run

1. Fetch and verify the checkpoint, convert it to int8 tables (tooling).
2. Assemble and link with a pinned ca65/ld65 build into an iNES/NES 2.0 image.
3. Run under an emulator for development, then on a real console with a period mapper board.
4. Watch a story appear one token at a time, in phosphor green or amber text on black, with a per-token cycle counter and a running CRC of the output that must match the host reference.

Toolchain pin: cc65 `V2.19` is the latest tagged release (Nov 2020, [releases](https://github.com/cc65/cc65/releases)) while the repository stays active, so the build pins an exact cc65 git commit: [`02647328e9d19ca765c3b209f619b0320335f2f0`](https://github.com/cc65/cc65/commit/02647328e9d19ca765c3b209f619b0320335f2f0) (master, Dec 3, 2026), the head of master when these docs were written. Moving the pin is a deliberate PR. sim65 from the same commit runs ROM-free 6502 logic tests.

## Docs

- [ROADMAP.md](ROADMAP.md): staged milestones, first proof first.
- [PRINCIPLES.md](PRINCIPLES.md): goals and non-goals.
- [AGENTS.md](AGENTS.md): rules for coding agents.
- [docs/math.md](docs/math.md): int8 format, 24-bit accumulators, lookup tables, multiply cost, error analysis and the tokens per second estimate.
- [docs/research.md](docs/research.md): platform facts with sources.
- [docs/prior-art.md](docs/prior-art.md): what exists and what is new here.

## License

Apache License 2.0. See [LICENSE](LICENSE). The `stories260K` checkpoint is published under the MIT license by its authors and is not redistributed here.
