# Native NES Text-to-Graphics: Fast & Quality Modes (#77)

This document records the native NES tile/attribute/palette scene predictor, Fast-to-Quality in-place progressive refinement contract, and pure-6502 SXROM cartridge parity proof for issue #77 (`cargo t4n native-gfx-check`, `tools/tokens4nes-cli/src/native_graphics.rs`, wired into `ci evals`).

## 1. Native Output Space & Mode Budgets

Instead of predicting raw pixel grids that fight 16x16 attribute boundaries, the predictor emits native NES structures directly:

- **Scene plan (4 bytes):** `(subject_id, count, palette_id, quality_mode)` binding count words (`ONE`, `TWO`, `THREE`) to 16x16-aligned repeated placements (`col 14`; `8, 20`; `6, 14, 22`) and color words (`GOLD`, `RED`, `BLUE`, `GREEN`) to exact 2-bit attribute palette regions (`0..3`).
- **Fast mode budget:** `<= 600` NTSC frames (`~10 s`, `<= 16,000,000` CPU cycles): stamps 16x16-aligned 2x2 metatiles and attribute palette bytes.
- **Quality mode budget:** `<= 18,000` NTSC frames (`~5 min`, `<= 500,000,000` CPU cycles): refines the Fast mode nametable **in place** without clearing Fast tiles or altering attribute regions, adding crisp flanking accent/outline tiles (`4 -> 6`, `8 -> 12`, `12 -> 18` active tiles across 1/2/3-subject scenes).

## 2. 6502 SXROM Cartridge Render Parity & VBlank Proof (`render-parity`)

Compiling `examples/native_gfx/rom.s` + `examples/native_gfx/render_6502.inc` with generated `scene_plans.inc` and running under `nes_emu`:

- **Parity tier:** `render-parity` (bit-exact 6502 vs Rust reference across all 6 rendered scenes: `64` nametable bytes + `8` attribute bytes per scene = `72` bytes/scene in PRG-RAM, plus live 2C02 PPU nametable verification at `$2180..$21BF`; not a model layer or token parity receipt).
- **VBlank safety:** Single-NMI nametable + attribute upload verified well within the `2,273`-cycle NTSC VBlank budget.
- **Negative control:** Flipping a palette ID in `scene_plans.inc` is rejected by the parity verifier.

## 3. Remaining Work for #77

- Scaling the learned CHR tile codebook and scene-layout predictor to 10+ unseen subjects and running the preregistered 160-trial human caption-choice study ([docs/preregistration/imagine-caption-choice.md](preregistration/imagine-caption-choice.md)) against the fixed silhouette control.
