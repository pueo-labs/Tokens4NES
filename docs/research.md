# Platform research

Every fact below was verified from the linked primary source or direct inspection of the pinned toolchain unless tagged **[unverified]**.

## CPU

| fact | value | source |
|---|---|---|
| Core | Ricoh 6502 core without decimal mode; RP2A03 (NTSC) holds CPU and APU | [nesdev CPU](https://www.nesdev.org/wiki/CPU) |
| NTSC clock | 21.477272 MHz / 12 = 1.789773 MHz (about 559 ns per cycle) | [nesdev CPU](https://www.nesdev.org/wiki/CPU) |
| PAL clock | 1.662607 MHz | [nesdev CPU](https://www.nesdev.org/wiki/CPU) |
| Frame | 29,780.5 CPU cycles (NTSC, rendering on) | [cycle reference chart](https://www.nesdev.org/wiki/Cycle_reference_chart) |
| Vertical blank after NMI | 20 scanlines, about 2,273 CPU cycles | [cycle reference chart](https://www.nesdev.org/wiki/Cycle_reference_chart) |
| OAM DMA | 513 cycles (+1 on odd alignment) | [cycle reference chart](https://www.nesdev.org/wiki/Cycle_reference_chart) |
| Internal RAM | 2 KiB at $0000-$07FF, mirrored | [CPU memory map](https://www.nesdev.org/wiki/CPU_memory_map) |

There is no multiply instruction; see [math.md](math.md) section 3.

## Mappers

### MMC1, SXROM board

From [nesdev MMC1](https://www.nesdev.org/wiki/MMC1) (the SxROM page redirects there):

- MMC1 first appeared in April 1987. PRG-ROM capacity 256 KiB, or 512 KiB on SUROM and SXROM. PRG-RAM up to 32 KiB through an 8 KiB window at `$6000-$7FFF`.
- SOROM, SUROM and SXROM repurpose the upper CHR lines to increase PRG-RAM size from 8 to 16 KiB (SOROM) or 32 KiB (SXROM), and to increase addressable PRG-ROM size from 256 to 512 KiB (SUROM and SXROM). These boards address 8 KiB of CHR-RAM, which suits a text-only display.
- Exact SXROM CHR bank register bit mapping (in 8 KiB CHR mode, Control bit 4 = 0, to avoid the dual-CHR register thrashing trap):
  - Bit 4 (CHR A16): PRG-ROM A18 (selects lower 256 KiB banks 0..15 vs upper 256 KiB banks 16..31). Because this drives PRG A18 on all PRG reads including `$C000-$FFFF`, banks 15 and 31 must hold identical copies of the fixed bank.
  - Bits 2..3 (CHR A14/A15): PRG-RAM A13/A14 (selects one of four 8 KiB PRG-RAM banks at `$6000-$7FFF`).
- Registers are loaded through a 5-write serial shift register, so bank switches cost ~40-60 cycles and must not be interrupted by an NMI that writes MMC1 registers.
- Without an NES 2.0 header, emulators must guess PRG-RAM size, so Tokens4NES images use [NES 2.0](https://www.nesdev.org/wiki/NES_2.0) headers declaring 512 KiB PRG-ROM, 32 KiB PRG-RAM (battery-backed), and 8 KiB CHR-RAM.

### MMC5, ExROM / EWROM boards

From [nesdev MMC5](https://www.nesdev.org/wiki/MMC5):

- PRG-ROM capacity 1024 KiB, PRG-RAM capacity 128 KiB, PRG-ROM windows of 8, 16 or 32 KiB. First game released February 1990.
- Commercial PRG-RAM configurations: ELROM 0 KiB, EKROM 8 KiB, ETROM 16 KiB (2 x 8 KiB), EWROM 32 KiB (1 x 32 KiB). 64 KiB is an emulation superset, and 128 KiB is theoretical after a 2018 pinout investigation. Tokens4NES therefore targets 32 KiB (EWROM).
- Commercial EWROM boards use CHR-ROM rather than CHR-RAM, so the MMC5 build packages the phosphor bitmap font and UI tiles directly in an 8 KiB CHR-ROM bank (`$5101 = $00`).
- PRG mode 1 (`$5100 = $01`) maps `$6000-$7FFF` to an 8 KiB PRG-RAM bank (`$5113`), `$8000-$BFFF` to a switchable 16 KiB PRG-ROM bank (`$5115`, bit 7 = 1 for ROM, bit 0 ignored), and `$C000-$FFFF` to a fixed 16 KiB PRG-ROM bank (`$5117 = $FF`).
- PRG-RAM write enable requires the unlock sequence `$5102 = $02`, `$5103 = $01`.
- Unsigned 8x8 to 16-bit combinational multiplier at `$5205/$5206`: write multiplicand to `$5205`, multiplier to `$5206`, and read product low from `$5205` and product high from `$5206` immediately on the next cycle. All 65,536 products were verified on an MMC5A; multiplicand persistence across `$5206` writes is a Stage 5/6 hardware verification item.
- 1 KiB internal Extended RAM at `$5C00-$5FFF`: `$5104 = $02` (Mode 2) maps ExRAM as ordinary general-purpose CPU read/write RAM.

### Smaller boards, for contrast

MMC3 (iNES mapper 4) is what Seance uses: 512 KiB PRG-ROM with 8 KiB battery RAM ([Seance FAQ](https://www.bxfoundry.com/seance_nes/faq.html)). 8 KiB of PRG-RAM holds at most ~20 positions of Tokens4NES's KV cache, which is why MMC3 is not a target.

## Hardware honesty

The rule is "period mapper chips only". MMC1 and MMC5 are Nintendo ASICs that shipped in commercial cartridges. Open questions for the owner before Stage 6:

1. **Flash cartridges.** Modern flash carts implement mappers in programmable logic. A flash cart running a plain MMC1 or MMC5 mapper core does no computation for the model, but it is not a period silicon ASIC either. Options: (a) accept a flash cart implementing only the stock mapper, labeled honestly as a flash cart; (b) require a board with a genuine MMC1 or MMC5 ASIC and EPROM/flash memory. Only (b) matches "period mapper chips" literally.
2. **Board availability.** Reproduction SxROM PCBs accepting EPROM/flash chips (e.g. 29F040) and donor MMC1 chips are available from hobbyist PCB makers (such as Muramasa Entertainment and Mouse Bite Labs). Genuine EWROM / MMC5 donor boards are rare and expensive because commercial MMC5 releases were limited and complex MMC5 clones do not exist in discrete logic. SXROM is therefore the primary real-hardware target, with EWROM/MMC5 supported as the fast second build.

## Toolchain

| tool | verified status | source |
|---|---|---|
| cc65 (`ca65`, `ld65`, `sim65`) | Latest tagged release V2.19 (Nov 20, 2020); active master repo; this project pins an exact commit (`CC65_COMMIT` in `tools/tokens4nes-cli/src/ci.rs`, mirrored in the workflow and checked by `ci`). Local dev verified on V2.19 Git `99b113d`; CI builds the pinned commit. | [GitHub releases](https://github.com/cc65/cc65/releases), [repo](https://github.com/cc65/cc65) |
| ca65 manual | Assembler syntax, segments, `.import`/`.export` | [ca65 docs](https://cc65.github.io/doc/ca65.html) |
| sim65 | Runs raw 6502 binaries with a 12-byte header (`'sim65'`, ver `2`, cpu `0`, `SPAddr`, `LoadAddr`, `ResetAddr`) and reports exact CPU cycles with `-c`. | Inspected directly in `cc65/src/sim65/main.c` |
| sim65 paravirtualized host file I/O | **Verified:** `$FFF4` PVOpen, `$FFF5` PVClose, `$FFF6` PVRead, `$FFF7` PVWrite, `$FFF8` PVArgs, `$FFF9` PVExit (exit code in A). Uses a zero-page software stack pointer (`SPAddr`) and simulates `RTS`, callable from pure 6502 assembly with zero cc65 C runtime. | Inspected directly in `cc65/src/sim65/paravirt.c` |
| Mesen 2 | Supports headless CLI test-runner mode: `Mesen --testrunner <rom.nes> <script.lua>` (or `/testrunner` on Windows), exiting with `emu.stop(code)`. This project runs MesenCE 2.2.1 that way with `SDL_VIDEODRIVER=dummy` (no X server needed) and one generic Lua driver, `test/emu/mesen_driver.lua`. | [Mesen2 releases](https://github.com/SourMesen/Mesen2/releases), NESdev / Mesen2 CLI docs |

## The checkpoint and tokenizer

- `stories260K.bin`, `tok512.bin`, and readme in [karpathy/tinyllamas, stories260K](https://huggingface.co/karpathy/tinyllamas/tree/main/stories260K) (MIT license).
- `stories260K.bin`: 1,056,540 bytes; SHA-256 `b0a507e7ad0f626624f17112325e66691f9076d622e1d3274d103d00299f2696`.
- `tok512.bin`: 512-entry SentencePiece BPE vocabulary file (binary format: `int32 max_token_length`, followed by 512 records of `float32 score`, `int32 len`, `bytes[len]`). Verified SHA-256: `037cb335abb25d1fa9e8ecae30ed2a3a8ace9302862ebcdc05d51a6bbb10c312`.
- File format and tied-classifier convention: llama2.c [run.c](https://github.com/karpathy/llama2.c/blob/master/run.c) (positive `vocab_size` signals shared token embedding and classifier weights).

## Custom speech and graphics models

The [device design study](voice-and-pixel-research.md) links speech corpora, phonetic modeling, visual speech and discrete image representations to cartridge-specific budgets and evaluation.
