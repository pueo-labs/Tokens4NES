# Native NES Scene Composer

Preview, validate and budget a local indexed NES background scene before linking it into a cartridge. Uses only `tokens4nes-cli` and `cc65`, with no external image service or ROM distribution.

## Quickstart

```sh
# Compile, preview with a 16x16 attribute grid, and link-verify against a real SXROM ROM
cargo t4n scene-compose build test/scene_composer/harbor_beacon.json \
  --out build/my-scene --grid --link

# Opt-in MMC5 ExRAM mode 1 profile ($5104 = $01, per-8x8 palettes, 8 KiB 2-bank CHR-ROM)
cargo t4n scene-compose build test/scene_composer/harbor_beacon_exram.json \
  --profile mmc5-exram-8x8 --out build/my-scene-mmc5 --grid --link

# Side-by-side comparison: baseline 16x16 (SXROM) vs opt-in 8x8 extended attributes (MMC5 EWROM)
cargo t4n scene-compose compare test/scene_composer/harbor_beacon_exram.json \
  --out build/scene-compare --json
```

## Profiles

- `sxrom-16x16` (default): unchanged `#77` baseline for stock SXROM (`16x16` attribute blocks, single 4 KiB background pattern table, CHR-RAM). Rejects any `16x16` palette conflict fail-closed.
- `mmc5-exram-8x8` (opt-in, `#145`): MMC5 EWROM extended-attribute profile (`$5104 = $01`, per-`8x8` palette in ExRAM bits `7..6`, per-`8x8` 4 KiB CHR bank in bits `5..0`, up to `512 - reserved_font_tiles` unique tiles in 8 KiB CHR-ROM). Never claims SXROM parity for scenes with `16x16` conflicts. See [MMC5 ExRAM Mode 1 Profile](mmc5-exram-profile.md) for safe VBlank `$5104` switching, memory accounting and measured side-by-side comparisons.

## Outputs

- `scene.chr`: deduplicated 2bpp background patterns (16 bytes per unique tile)
- `scene.nam`: 960-byte nametable (`32x30`)
- `scene.atr`: 64-byte attribute table (`16x16` quadrant palette assignments; serves as the Mode 2 fallback table under `mmc5-exram-8x8`)
- `scene.exram` (`mmc5-exram-8x8` only): 960-byte MMC5 ExRAM table (`(palette << 6) | chr_bank_4k`)
- `scene.inc`: ca65 declarations (`SCENE_TILE_BASE`, `SCENE_TILE_COUNT`, `scene_pal`, `scene_nam`, `scene_atr`, plus `scene_chr` on SXROM or `scene_exram` and `scene_dirty_*` on MMC5)
- `scene_chr.inc` (`mmc5-exram-8x8` only): 8 KiB EWROM `CHRROM` segment layout (`scene_chr_bank0` at `$0000` and optional `scene_chr_bank1` at `$1000`)
- `preview.png` and `preview-4x.png`: reconstructed strictly from the emitted bytes (`256x240` and `1024x960`)
- `preview-grid-4x.png` (with `--grid`): 4x preview overlaid with `16x16` attribute boundaries (`sxrom-16x16`) or `8x8` per-tile boundaries (`mmc5-exram-8x8`)
- `budget.json` and `summary.txt`: actual packed bytes, reserved font space, SXROM CHR-RAM vs EWROM CHR-ROM and ExRAM accounting, baseline `16x16` conflict counts, and estimated vs measured VBlank cycles for second-frame dirty tile writes

## Validation and failure safety

Every scene is validated in memory before any output file is written, so existing creator files stay intact on failure. Diagnostics name the offending tile coordinate and proposed correction for:

- `16x16` attribute palette conflicts within a 2x2 tile block (`sxrom-16x16` baseline)
- Invalid 2bpp pixel values or out-of-range 2C02 palette entries
- Exhausted background tile slots after `reserved_font_tiles` (`256` cap on SXROM, `512` 2-bank cap on 8 KiB EWROM)
- Out-of-range coordinates, truncated JSON, and sprite budget limits (kept separate from background budgets)

CI runs `cargo t4n scene-compose check` in the `evals` stage (`render-parity`) to verify pixel-exact agreement between reconstructed previews and linked SXROM (`examples/scene_composer/rom.s`) and MMC5 EWROM (`examples/scene_composer/rom_mmc5.s`) cartridges, conflict-free cross-mapper identity, live VBlank `$5104 = $02 -> write -> $01` dirty updates, 2-bank 8 KiB CHR-ROM addressing, and five planted negative controls.
