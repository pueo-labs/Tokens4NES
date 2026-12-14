# Native NES Scene Composer

Preview, validate and budget a local indexed NES background scene before linking it into a cartridge. Uses only `tokens4nes-cli` and `cc65`, with no external image service or ROM distribution.

## Quickstart

```sh
# Compile, preview with a 16x16 attribute grid, and link-verify against a real SXROM ROM
cargo t4n scene-compose build test/scene_composer/harbor_beacon.json \
  --out build/my-scene --grid --link
```

## Outputs

- `scene.chr`: deduplicated 2bpp background patterns (16 bytes per unique tile)
- `scene.nam`: 960-byte nametable (`32x30`)
- `scene.atr`: 64-byte attribute table (`16x16` quadrant palette assignments)
- `scene.inc`: ca65 declarations (`SCENE_TILE_BASE`, `SCENE_TILE_COUNT`, `scene_pal`, `scene_chr`, `scene_nam`, `scene_atr`)
- `preview.png` and `preview-4x.png`: reconstructed strictly from the emitted bytes (`256x240` and `1024x960`)
- `preview-grid-4x.png` (with `--grid`): 4x preview overlaid with `16x16` NES attribute boundaries
- `budget.json` and `summary.txt`: actual packed bytes, reserved font space, SXROM CHR-RAM vs EWROM CHR-ROM accounting, and estimated vs measured VBlank cycles for second-frame dirty tile writes

## Validation and failure safety

Every scene is validated in memory before any output file is written, so existing creator files stay intact on failure. Diagnostics name the offending tile coordinate and proposed correction for:

- `16x16` attribute palette conflicts within a 2x2 tile block
- Invalid 2bpp pixel values or out-of-range 2C02 palette entries
- Exhausted background tile slots after `reserved_font_tiles`
- Out-of-range coordinates, truncated JSON, and sprite budget limits (kept separate from background budgets)

CI runs `cargo t4n scene-compose check` in the `evals` stage to verify pixel-exact agreement between the reconstructed preview and the linked SXROM cartridge (`examples/scene_composer/rom.s`) plus negative controls for attribute conflicts, out-of-range tiles and truncated input.
