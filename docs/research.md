# Platform research

Every fact below was read from the linked primary source on Dec 7, 2026 (PT) unless tagged otherwise. **[unverified]** means it was not confirmed from a primary source and must be checked before it is relied on.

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

- MMC1 first appeared in April 1987. PRG-ROM capacity 256 KiB, or 512 KiB on SUROM and SXROM. PRG-RAM up to 32 KiB through an 8 KiB window at $6000-$7FFF.
- SOROM, SUROM and SXROM "repurpose the upper CHR lines to increase the PRG-RAM size from 8 to 16 KiB (SOROM) or 32 KiB (SXROM), and to increase the addressable PRG-ROM size from 256 to 512 KiB (SUROM and SXROM)". The cost is CHR: these boards address only 8 KiB of CHR, which suits a text-only display in CHR-RAM.
- Board table: SXROM, 128/256/512 KB PRG-ROM, 32 KB PRG-RAM, 8 KB CHR RAM/ROM, "Japan Only".
- Registers are loaded through a serial shift register, five writes per register, so bank switches are not free. Bank switching cost belongs in the cycle budget.
- Without an NES 2.0 header, emulators must assume a PRG-RAM size, so ricohlm images use [NES 2.0](https://www.nesdev.org/wiki/NES_2.0) headers that state 32 KiB.

### MMC5, ExROM boards

From [nesdev MMC5](https://www.nesdev.org/wiki/MMC5):

- PRG-ROM capacity 1024K, PRG-RAM capacity 128K, PRG-ROM windows of 8K, 16K or 32K. First game released February 1990.
- Commercial PRG-RAM configurations: ELROM 0K, EKROM 8K, ETROM 16K (2 x 8K), EWROM 32K (1 x 32K). 64K (2 x 32K) is described as an emulation superset, and a single 128K SRAM is described as possible in theory after a 2018 pinout investigation. ricohlm therefore plans for 32K.
- PRG-RAM can be mapped in $6000-$DFFF, not only $6000-$7FFF, which allows larger contiguous RAM windows for the KV cache.
- Unsigned 8x8 to 16-bit multiplier at $5205/$5206, product readable immediately after writing, all 65,536 products verified on an MMC5A.
- 1 KiB of internal extended RAM at $5C00-$5FFF with several modes. Whether it can serve as general work RAM in the mode ricohlm needs is **[unverified]** and is a Stage 5 check.

### Smaller boards, for contrast

MMC3 (iNES mapper 4) is what Seance uses: 512 KB PRG-ROM with 8 KB battery RAM according to that game's FAQ ([Seance FAQ](http://www.bxfoundry.com/seance_nes/faq.html)). 8 KiB of PRG-RAM would hold about 20 positions of ricohlm's KV cache, which is why MMC3 is not a target.

## Hardware honesty

The rule is "period mapper chips only". The chips are clear: MMC1 and MMC5 are Nintendo ASICs that shipped in commercial cartridges (dates above). Open questions for the owner, to be settled before Stage 6:

1. **Flash cartridges.** Modern flash carts implement mappers in programmable logic. A flash cart running a plain MMC1 or MMC5 mapper core does no computation for the model, but it is not a period chip either. Options: (a) accept a flash cart that implements only the stock mapper, labeled as such; (b) require a board with a genuine MMC1 or MMC5 ASIC and EPROM or flash memory. Both are honest if labeled; only (b) matches "period mapper chips" literally.
2. **Board availability.** Whether reproduction SXROM or EWROM-class boards with genuine ASICs are obtainable today is **[unverified]**.

## Toolchain

| tool | status on Dec 7, 2026 | source |
|---|---|---|
| cc65 (ca65 assembler, ld65 linker, sim65 simulator) | latest tagged release V2.19, published Nov 20, 2020; repository last pushed Dec 3, 2026, so builds pin a commit | [GitHub releases](https://github.com/cc65/cc65/releases), [repo](https://github.com/cc65/cc65) |
| ca65 manual | assembler syntax, segments, `.import`/`.export` | [ca65 docs](https://cc65.github.io/doc/ca65.html) |
| sim65 | runs 6502 programs on the host and reports cycle counts with `-c`; used for the kernel timing in math.md | measured with cc65 2.19 (Debian package) |
| sim65 file I/O for the auditor | paravirtualized host file access **[unverified]**; Stage 1 confirms before the auditor design is final | |
| Mesen 2 | latest GitHub release 2.1.1 (Jul 6, 2025); a headless test-runner mode is reported but **[unverified]** | [releases](https://github.com/SourMesen/Mesen2/releases) |

## The checkpoint

- `stories260K.bin`, `tok512.bin` and a readme in [karpathy/tinyllamas, stories260K](https://huggingface.co/karpathy/tinyllamas/tree/main/stories260K). The repository card declares `license: mit`.
- `stories260K.bin` is 1,056,540 bytes; SHA-256 as downloaded on Dec 7, 2026: `b0a507e7ad0f626624f17112325e66691f9076d622e1d3274d103d00299f2696`.
- File format and tied-classifier convention: llama2.c [run.c](https://github.com/karpathy/llama2.c/blob/master/run.c) ("negative vocab size is hacky way of signaling unshared weights").
