# Animated NES Story Vignette (#154)

An original pure-6502 animated story vignette built on [The Bell Below](../examples/bell_below/rom.s) (#140) that exercises a 4.0-second (240-frame) small-region dusk animation concurrently with live progressive text reveal, real NES controller input (`$4016`), sliced 6502 integer classification (`BellQModel`, 198 bytes), battery SRAM persistence (`SV01`), and an unbroken 2A03 APU motif on both supported mapper profiles: **MMC1 SXROM** and **MMC5 EWROM**.

> **Verification scope:** All measurements below come from the pinned Rust NES 2.0 emulator (`nes_emu`) and 44.1 kHz 2A03 APU synthesizer (`apu.rs`) via `cargo t4n story-vignette-check`. Independent MesenCE replay, recorded normal-speed audio/video captures, and physical NES hardware tests remain open on issue #154.

## 1. Scene Design and Controls

The vignette pairs stationary high-contrast text with a compact 6x4 tile (`48x32` px, cols `23..28`, rows `5..8`) animated inset framed by a stone belfry arch:

- **Room 1 (`RAIN BELFRY`):** 4-phase falling dusk rain streaks, a swinging brass lantern pendulum with warm palette shimmer (`$3F06`, `$3F07`), swinging belfry bell silhouette, knotted wax-sealed rope, and raindrop splashes on the stone sill.
- **Room 0 (`HALL REGISTER`):** Rain outside the left window pane, flickering desk candle flame, and Maren's open ledger.
- **Static and authored controls first:** Pressing `SELECT` toggles `MOT:ON` / `MOT:OFF` (freezing all window writes and palette shimmer while preserving the exact static frame and legibility). Pressing `START` toggles `MDL:ON` / `MDL:OFF` (bypassing the 198-byte int8 classifier for immediate authored replies).
- **Concurrent gameplay controls:**
  - `UP` / `DOWN`: cycle witness prompt (`ASK WHY WAX ON BELL`, `ASK WHOSE NAME ERASED`, `ASK WHERE IS TEA`, `LOOK ROPE`).
  - `A`: submit prompt (runs sliced 5-frame 6502 `BellQModel` inference with CRC-16 check and fact-withholding guard, then streams the witness reply at 30 chars/sec = 1 glyph every 2 frames).
  - `B`: immediate 1-frame cancel inside NMI (bumps monotonic `sv_epoch`, drops any staged glyph, clears reply rows 13 and 14 with zero stale leaks).
  - `LEFT` / `RIGHT`: switch room between `RAIN BELFRY` and `HALL REGISTER` (bumps `sv_epoch`, aborts in-flight inference or reveal cleanly, and persists to battery SRAM).
  - `B + SELECT`: immediate 1-frame 2A03 APU mute/unmute (`$4015 = $00` / `$05`).

## 2. Architecture and Hardware Boundaries

- **Pure 6502 sources:**
  - [examples/story_vignette/belfry_chr.inc](../examples/story_vignette/belfry_chr.inc): 32 original 2bpp tiles (`$80-$9F`, 512 bytes) appended after the shared 128-tile phosphor font and UI bezels (`$00-$7F`, 2,048 bytes) in [src/font_chr.inc](../src/font_chr.inc).
  - [examples/story_vignette/vignette.inc](../examples/story_vignette/vignette.inc): shared 6502 engine, 60 Hz NMI handler, sliced `BellQModel` inference, epoch-gated reveal, 2A03 Pulse 1 + Triangle dusk motif, and `SV01` SRAM save/recovery.
  - [examples/story_vignette/rom_sxrom.s](../examples/story_vignette/rom_sxrom.s): MMC1 SXROM NES 2.0 ROM (512 KiB PRG, 8 KiB CHR-RAM, 32 KiB battery PRG-RAM, mirrored `FIXED_A` / `FIXED_B` banks).
  - [examples/story_vignette/rom_mmc5.s](../examples/story_vignette/rom_mmc5.s): MMC5 EWROM NES 2.0 ROM (512 KiB PRG, 8 KiB CHR-ROM, 32 KiB battery PRG-RAM, Mode 3 `$FFE0` boot stub, and bounded `$5104 = $02` ExRAM `$5C00-$5C17` window-delta mirror).
- **VBlank discipline:** Every NMI performs at most one 20 to 28 byte nametable/palette burst plus at most one epoch-checked glyph byte, with zero mapper register writes inside NMI and zero `$4011` DMC/PCM audio writes.
- **MMC5 ExRAM note:** The Rust `nes_emu` models MMC5 ExRAM mode 2 (`$5104 = $02`, 1 KiB general read/write at `$5C00-$5FFF`) and verifies the 24-byte animated tile staging mirror byte-for-byte. MMC5 ExRAM mode 1 per-tile PPU extended attributes are not modeled in `nes_emu` and remain for MesenCE / hardware evaluation.

## 3. Measured Results (`cargo t4n story-vignette-check`)

Reproduce the full dual-mapper build, replay, 44.1 kHz 2A03 APU audit, and 6 planted negative controls offline:

```sh
cargo t4n story-vignette-check
cargo t4n story-vignette-check --json
```

### Runtime, Timing, Audio and Parity

| Metric | MMC1 SXROM | MMC5 EWROM | Notes |
| --- | --- | --- | --- |
| ROM SHA-256 (prefix) | `e755d3a6ccf1a450` | `0852cf01b980c637` | Full 64-hex digests in `--json` output |
| Worst-case NMI cycles | `912 / 2,273` (`40.1%`) | `839 / 2,273` (`36.9%`) | Strict NTSC VBlank budget (`<= 2,273` cyc) |
| Static `MOT:OFF` diff (60f) | `0 px` / `0 upd` | `0 px` / `0 upd` | Exact frozen static baseline |
| Animated `MOT:ON` (240f, 4.0 s) | `48` upd / `48` diff steps | `48` upd / `47` diff steps | 12 visual changes/sec, `0 px` UI flicker |
| Action / cancel latency | `1f` / `1f` (`16.7 ms`) | `1f` / `1f` (`16.7 ms`) | Immediate NMI `B`-cancel + room-switch abort |
| First visible / full reply | `7f` (`117 ms`) / `117f` (`1.95 s`) | `7f` (`117 ms`) / `117f` (`1.95 s`) | 5f sliced inference + 30 chars/sec reveal |
| Stale leaks after cancel / switch | `0` (`0` nonblank cells) | `0` (`0` nonblank cells) | Verified over 120f + 90f post-cancel windows |
| 6502 vs Rust `BellQModel` scores | Exact (`[-234, 267, -342]`, `[-256, -319, 289]`) | Exact (`[-234, 267, -342]`, `[-256, -319, 289]`) | Identical under `MOT:OFF`, `MOT:ON`, and oracle |
| 2A03 APU gaps (240f @ 44.1 kHz) | `0` (`min RMS 0.01821`) | `0` (`min RMS 0.01821`) | Pulse 1 + Triangle, `0` `$4011` writes |
| Immediate mute RMS (`B+SELECT`) | `0.00000` | `0.00000` | Instant `$4015 = $00` in NMI |
| Cross-mapper 240f RGB24 SHA-256 | `506bcbd96275a481` | `506bcbd96275a481` | Bit-for-bit identical visible frame |
| Cross-mapper 2A03 reg stream SHA-256 | `8f2434654d48b6ac` | `8f2434654d48b6ac` | Identical `(addr, val)` writes (1-frame boot phase offset in raw PCM due to SXROM CHR-RAM copy) |
| Battery SRAM `SV01` reopen / corrupt | Pass / Rejected | Pass / Rejected | Persists committed room/clues only; 1-bit flip resets cleanly |

### Separate Byte Accounting and Equal-Artifact-Size Comparison

| Component | MMC1 SXROM | MMC5 EWROM | Accounting note |
| --- | --- | --- | --- |
| Code and static UI text/tables | `4,661 B` | `4,655 B` | Single fixed bank (`FIXED_A` mirrored in `FIXED_B` on SXROM) |
| Shared 2bpp CHR (`$00-$9F`) | `2,560 B` (in PRG -> CHR-RAM) | `2,560 B` (in `CHRROM`) | `2,048 B` font/bezels + `512 B` belfry/hall atlas |
| Animation choreography LUTs | `36 B` | `36 B` | Drives `26 B`/update (`24 B` tiles + `2 B` palette glow) |
| 2A03 APU motif tables | `64 B` | `64 B` | 16-step Pulse 1 + Triangle dusk loop |
| `BellQModel` weights + biases | `198 B` | `198 B` | 3x64 int8 + 3x2 int16, CRC-16 verified |
| Battery SRAM save record | `16 B` | `16 B` | `SV01` header + XOR/sum checksum at `$6000` |
| Unused PRG padding | `509,238 B` | `519,303 B` | Remaining banks of 512 KiB cartridge image |
| Unused CHR padding | `0 B` (8 KiB CHR-RAM) | `5,632 B` (8 KiB `CHRROM`) | Remainder of commercial EWROM CHR chip |
| Peak internal RAM | `367 B` (`17.9%` of 2 KiB) | `367 B` (+ `24 B` ExRAM) | `79 B` ZP + `224 B` BSS + `<= 64 B` stack |

**Equal-artifact-size comparison:** Within the exact `2,596 B` visual asset footprint (`2,560 B` shared CHR + `36 B` choreography tables), our small-region delta design produces **48 animated steps (4.0 s at 12 Hz)** at **26 bytes per visual update** (`24 B` nametable cells + `2 B` palette glow). At that same `2,596 B` visual budget, prepacked independent full-screen nametable + attribute frames (`960 + 64 = 1,024 B` per frame) fit only **2 frames (0.17 s at 12 Hz)**, a **39.38x per-step footprint reduction** (`1,024 / 26`) and **24x loop-length advantage** while leaving the rest of the screen stationary and flicker-free.

## 4. Planted Fail-Closed Negative Controls

Implemented and executed in [tools/tokens4nes-cli/src/story_vignette.rs](../tools/tokens4nes-cli/src/story_vignette.rs):

1. `NC1_broken_apu_audio`: planted 12-frame silence gap / zero RMS fails closed.
2. `NC2_vblank_nmi_overrun`: planted `max_nmi_cyc = 2,274 > 2,273` fails closed.
3. `NC3_stale_reveal_or_cancel_leak`: planted post-cancel nonblank cell / stale leak fails closed.
4. `NC4_mismatched_frame_or_oracle_digest`: planted 1-bit oracle score tamper and planted frame SHA-256 tamper both fail closed independently.
5. `NC5_frozen_animation`: planted 0-transition window while `MOT:ON` fails closed.
6. `NC6_corrupted_sram_reopen`: planted failure to reject 1-bit-corrupted `SV01` SRAM fails closed.
