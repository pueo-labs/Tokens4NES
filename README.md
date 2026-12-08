# ricohlm

**A real open-weight transformer, running on a real NES cartridge, in 100% 6502 assembly.** ricohlm runs the open TinyStories `stories260K` checkpoint, converted to int8 with no training, on period mapper hardware: the Ricoh 2A03 does every multiply (or the MMC5's stock 8x8 multiplier on EWROM), the cartridge holds the weights, and a host integer reference verifies every layer and every token.

```
> be 2A03
> one 6502 core at 1.79 MHz
> no multiply instruction
> 2 KB of RAM
> asked to run a transformer
> mfw it is just a lot of adds
```

**Status: Waves 1-5 complete (Stages 0-5 verified in `sim65` and headless NES 2.0 harness; Stage 6 real hardware pending physical console run).** Every speed and parity figure below is labeled with its exact parity tier and measurement environment. No real-hardware claim is made until Stage 6 runs on a physical console.

## Verified Receipts (T0, T1, T2, T3)

| verification tier | target | status | measured result |
|---|---|---|---|
| Language-rule audit | Pure 6502 `tools/audit/auditor.s` under `sim65` | **PASS** | 0 violations across `src/`; 5/5 planted violations caught |
| Converter reproducibility | `stories260K.bin` + `tok512.bin` -> 20 PRG-ROM banks | **PASS** | SHA-256 verified; 2 runs byte-for-byte identical; mean Frobenius err 0.610% |
| **T0** kernel parity | All 6502 kernels (`src/kernels/`) under `sim65 -c` | **PASS** | Bit-for-bit exact; `matvec_qsq` measured **68.46 cycles/MAC** (vs 103.8 baseline) |
| **T3** model fidelity | `int_ref.py` vs `float_ref.py` (240 positions, 5 prompts) | **PASS** | **96.67% top-1**, **0.00482 nats mean KL**, **0.03947 max KL**, **0 saturations** |
| **T1 + T2** SXROM ROM | `ricohlm_sxrom.nes` (Mapper 1, mirrored fixed banks 15 & 31) | **PASS** | 100% layer & token/CRC-16 exact across 5 presets + 65-token all-4-RAM-banks run; **18.48 s/tok** (8-tok) / **22.10 s/tok** (65-tok) `[measured, headless NES-2.0 harness]` |
| **T1 + T2** MMC5 ROM | `ricohlm_mmc5.nes` (Mapper 5, EWROM CHR-ROM, `$5205/$5206`) | **PASS** | 100% layer & token/CRC-16 exact across 5 presets + 65-token all-4-RAM-banks run; **13.10 s/tok** (8-tok) / **15.35 s/tok** (65-tok), **1.41x-1.44x speedup** `[measured, headless NES-2.0 harness]` |

## Why the NES

The Famicom and NES CPU is a Ricoh 6502 core at 1.789773 MHz (NTSC) with no decimal mode and no multiply instruction ([nesdev CPU](https://www.nesdev.org/wiki/CPU)). Its answer to running out of room was the cartridge: mapper chips such as the MMC1 and MMC5 bank-switched far more ROM and RAM into a small address window than the console could see on its own ([MMC1](https://www.nesdev.org/wiki/MMC1), [MMC5](https://www.nesdev.org/wiki/MMC5)).

ricohlm takes that culture literally. The weights live in banked PRG-ROM the way level data always did, the key/value cache lives in battery-backed PRG-RAM the way save files always did, and the arithmetic is shifts, adds and table lookups the way every NES game did its math.

## Modern features on period hardware

ricohlm is engineered as a full retro inference terminal rather than a bare text loop, while staying strictly inside 1987-1990 commercial board limits:

- **Unmodified open Llama checkpoint:** RMSNorm, rotary position embeddings (RoPE), grouped-query attention (8 Q heads / 4 KV heads), and SwiGLU from `stories260K.bin`, quantized by a fixed documented rule with zero training.
- **Dual period-mapper builds:** SXROM (MMC1, 512 KiB PRG-ROM with hardware-honest mirrored fixed banks 15 and 31, 32 KiB PRG-RAM, 8 KiB CHR-RAM) and EWROM (MMC5, 512 KiB PRG-ROM, 32 KiB PRG-RAM, 8 KiB CHR-ROM, `$5205/$5206` hardware 8x8 multiplier, `$5C00-$5FFF` ExRAM).
- **Interactive Prompt Studio & On-ROM Tokenizer:** curated receipt presets plus a D-pad phosphor keyboard, with the packed `tok512` BPE vocabulary running both encode and decode directly on the 2A03.
- **Deterministic Modern Decoding:** greedy argmax (for T2 exact receipts) plus optional temperature / Top-K sampling driven by a visible, editable 16-bit LFSR seed and optional repetition penalty.
- **Dual-View 60 Hz Phosphor CRT Console:** live-switchable Phosphor Green or Warm Amber on true black, featuring a scrolling Story Terminal with a live 60 Hz layer progress bar and running CRC-16 receipt, plus a Select-toggled **Model Inspector** showing top-4 token logit bars, KV cache meter, residual saturation counter, and build/table CRC.
- **2A03 APU Telemetry Audio & Battery-Backed Persistence:** optional subtle terminal audio cues and checksummed PRG-RAM session settings + boot ROM self-test.

## The language rule

> 6502 assembly only in the product. No C, no libraries, no borrowed kernels. Period mapper chips only.

- **Product:** every byte of the ROM comes from hand-written ca65 assembly in `src/` plus data tables generated from the published checkpoint. No cc65 C runtime, no third-party 6502 libraries, no copied math routines. Enforced by a pure 6502 auditor (`tools/audit/auditor.s`) running under `sim65`.
- **Hardware:** MMC1 on an SXROM-class board or MMC5 on an EWROM-class board. The MMC5's built-in 8x8 multiplier is allowed because it shipped in the chip. No microcontroller, FPGA compute engine, coprocessor or accelerator in the cartridge, ever.
- **Tooling, labeled as tooling:** the ca65/ld65 build orchestrator, the weight converter, the host float and integer references, the sim65 unit tests, and the emulator verification scripts live under `tools/` and `test/`. They are never linked into the ROM and the ROM never needs them to run.
- **Network:** none. The ROM has no network path; the tooling makes no network calls except an explicit, SHA-256-verified checkpoint download.
- **Weights:** never committed. The converter fetches `stories260K.bin` and `tok512.bin` (MIT, [karpathy/tinyllamas](https://huggingface.co/karpathy/tinyllamas)) and verifies their SHA-256 hashes.

## How it runs

Run the full verification and dual-mapper ROM build pipeline in one command:

```bash
python tools/build.py all
```

Or run individual stages:
1. `python tools/build.py audit` - run the pure-6502 language-rule auditor under `sim65` (+ 5 planted-violation self-tests).
2. `python tools/build.py convert` - fetch, SHA-256-verify, and convert `stories260K.bin` + `tok512.bin` with byte-for-byte reproducibility check.
3. `python tools/build.py t0` - verify T0 kernel parity and measure cycles/MAC under `sim65 -c`.
4. `python tools/build.py t3` - verify T3 integer vs float fidelity gate across all 5 receipt prompts.
5. `python tools/build.py build` - assemble and link `build/ricohlm_sxrom.nes` and `build/ricohlm_mmc5.nes` and validate NES 2.0 headers.
6. `python tools/build.py t1t2` - verify T1 per-layer parity and T2 per-token + CRC-16 parity on both compiled ROMs in the headless NES 2.0 harness (or cross-check in Mesen 2 with `test/emu/mesen_verify.lua`).

Toolchain pin: cc65 `V2.19` is the latest tagged release (Nov 2020, [releases](https://github.com/cc65/cc65/releases)) while the repository stays active, so CI pins an exact cc65 git commit: [`02647328e9d19ca765c3b209f619b0320335f2f0`](https://github.com/cc65/cc65/commit/02647328e9d19ca765c3b209f619b0320335f2f0) (master, Dec 3, 2026). `sim65` from the same toolchain runs ROM-free 6502 logic tests and the 6502 language-rule auditor.

## Docs

- [ROADMAP.md](ROADMAP.md): wave-by-wave milestones and the parity ladder (T0-T3).
- [PRINCIPLES.md](PRINCIPLES.md): goals and non-goals.
- [AGENTS.md](AGENTS.md): rules for coding agents.
- [docs/architecture.md](docs/architecture.md): dual-mapper hardware layout, PRG-ROM/PRG-RAM maps, 60 Hz UI and verification seams.
- [docs/math.md](docs/math.md): int8 format, even-symmetry biased quarter squares, MMC5 offset binary, LUTs, bounds, error budget and speed model.
- [docs/research.md](docs/research.md): verified platform and toolchain facts with primary sources.
- [docs/prior-art.md](docs/prior-art.md): what exists and what is new here.

## Independent homebrew and distribution

Ricohlm is an independent homebrew project, not affiliated with, sponsored by, endorsed by, or licensed by Nintendo. NES and Famicom name compatibility targets only. Ricohlm uses its own identity and does not use commercial game ROMs, Nintendo firmware, logos, or official-looking packaging.

You can build the ROM locally for an emulator or a documented compatible personal test cartridge. That is separate from redistributing a ROM or physical cart. The repository ships source and build instructions, not generated ROMs or weights. See the [homebrew release policy and artifact checklist](docs/homebrew-release-policy.md) for the gate before any public binary or cartridge run.

## License

Ricohlm project code is licensed under Apache 2.0. See [LICENSE](LICENSE). Model and tokenizer files are separate upstream inputs; the [stories260K listing](https://huggingface.co/karpathy/tinyllamas/tree/main/stories260K) is labeled MIT. Upstream assets are not relicensed or redistributed by this repository.
