# MMC5 ExRAM Mode 1 Profile for 8x8 Per-Tile Palettes (#145)

Parity label: `render-parity` (pure-6502 cartridge rendering verified pixel-exact against host reconstruction in Rust `nes_emu`; no neural inference forward pass is claimed).

## Scope and constraints

- **Opt-in MMC5 EWROM profile only.** `sxrom-16x16` remains the unchanged `#77` baseline. Choosing `--profile mmc5-exram-8x8` never relaxes SXROM attribute-conflict checks and never claims SXROM parity for scenes that cross `16x16` palette boundaries.
- **Safe VBlank `$5104` mode switching.** On real MMC5 silicon, CPU writes to ExRAM (`$5C00-$5FFF`) in mode 1 (`$5104 = $01`) only latch during active rendering; writes during VBlank or forced blanking write `$00`, and CPU reads return open bus. The pure-6502 EWROM viewer (`examples/scene_composer/viewer_mmc5.inc`) always switches `$5104` to mode 2 (`$02`, ordinary CPU R/W RAM) before reading or writing `$5C00-$5FFF` during boot or inside NMI VBlank, then switches `$5104` back to mode 1 (`$01`) before rendering resumes.
- **ExRAM reuse during inference.** Because switching `$5104` is a single register write, a cartridge can switch `$5104 = $02` to fall back to the emitted 64-byte `16x16` `scene_atr` table and reuse ExRAM as 1 KiB of ordinary CPU scratch RAM while running inference, or use the unused 64-byte tail `$5FC0-$5FFF` (after the 960-byte nametable) whenever `$5104 = $02`.
- **8 KiB CHR-ROM 2-bank limit (512 tiles).** With the repository's standard 8 KiB EWROM CHR-ROM (`cfg/mmc5.cfg`, `$5101 = $00` in `src/mapper_mmc5.inc`), ExRAM bits `7..6` select the per-tile palette (`0..3`) and bits `5..0` select one of two 4 KiB CHR banks (`0` at `$0000-$0FFF`, `1` at `$1000-$1FFF`), giving at most `512 - reserved_font_tiles` unique 8x8 background tiles. Expanding CHR-ROM beyond 8 KiB remains a separate explicit decision.

## Commands

```sh
# Build and link-verify a scene under the opt-in MMC5 ExRAM mode 1 profile
cargo t4n scene-compose build test/scene_composer/harbor_beacon_exram.json \
  --profile mmc5-exram-8x8 --out build/harbor-exram --grid --link

# Side-by-side comparison of the same scene on SXROM 16x16 vs MMC5 8x8
cargo t4n scene-compose compare test/scene_composer/harbor_beacon_exram.json \
  --out build/harbor-compare --json

# Run full scene-composer + MMC5 ExRAM mode 1 verification and negative controls
cargo t4n scene-compose check
```

## Side-by-side comparison (`render-parity`, Rust `nes_emu`)

Measured directly from `cargo t4n scene-compose compare` on two committed fixtures:
- `test/scene_composer/harbor_beacon.json`: conflict-free baseline anchor (`8` unique tiles, `1` second-frame dirty tile). Both boards render identically (`0` differing pixels across all `256x240 = 61,440` pixels).
- `test/scene_composer/harbor_beacon_exram.json`: same Harbor Beacon layout with fine `8x8` material boundaries (lantern glass, stonework, beam tip, shoreline rock/foam, buoy light on water) and `2` second-frame dirty tile+palette updates.

| Scene / Profile | ROM SHA-256 (prefix) | 16x16 Block Violations | Conflicting Tiles | Miscolored Opaque px | PRG Bytes | CHR Used | ExRAM Used | Max NMI / VBlank (NTSC 2,273 cyc) | Emulator Parity |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `harbor_beacon.json` (`sxrom-16x16`) | `083315515dabb092` | 0 | 0 | 0 | 1,168 | 2,176 B CHR-RAM | 0 B | 40 cyc (idle) | PASS (0 px diff vs preview & MMC5) |
| `harbor_beacon.json` (`mmc5-exram-8x8`) | `6fba5e56c5e9e804` | 0 | 0 | 0 | 2,006 | 2,176 / 8,192 B CHR-ROM | 960 / 1,024 B | 253 cyc idle; 345 cyc (1 dirty edit, 0 late writes) | PASS (0 px diff vs preview & SXROM) |
| `harbor_beacon_exram.json` (`sxrom-16x16`, quantized) | `b44906219fa6c51e` | 4 | 6 | 273 | 1,232 | 2,240 B CHR-RAM | 0 B | 40 cyc (idle) | PASS (raw rejected; quantized 0 px diff vs 16x16 preview) |
| `harbor_beacon_exram.json` (`mmc5-exram-8x8`) | `ad78672c86300913` | 0 | 0 | 0 | 2,012 | 2,240 / 8,192 B CHR-ROM | 960 / 1,024 B | 253 cyc idle; 407 cyc (2 dirty edits, peak PPU write 201 cyc, 0 late writes) | PASS (frame 1, frame 2 VBlank, and Mode 2 toggle all 0 px diff) |

Key takeaways from the side-by-side numbers:
- **Attribute-boundary elimination:** On `harbor_beacon_exram.json`, `mmc5-exram-8x8` eliminates all `4` conflicting `16x16` blocks, `6` conflicting tiles, and `273` miscolored opaque pixels. Toggling `$5104` live via `SELECT` to mode 2 (`$02`) reproduces the exact `273`-pixel difference of the `16x16` fallback table, and pressing `SELECT` again restores the `8x8` frame pixel-exact.
- **ROM and RAM tradeoff:** `mmc5-exram-8x8` adds `960 B` of PRG-ROM for `scene_exram` plus `6 B` per second-frame dirty edit and occupies `960 / 1,024 B` of MMC5 ExRAM (`64 B` free at `$5FC0-$5FFF`, verified R/W in Mode 2), while removing all boot-time CHR-RAM uploads (`0 B` boot CHR upload on EWROM CHR-ROM vs `192 B` on SXROM CHR-RAM).
- **VBlank cost:** Safe VBlank dirty updates (`$2006/$2007` nametable writes + `$5104 = $02` + `$5C00+` ExRAM writes + `$5104 = $01` restore) measure `154 cyc` over the `253 cyc` idle NMI for `2` dirty tiles (`407 / 2,273 cyc`, `17.9%` of NTSC VBlank, `0` late PPU writes), matching the `145 cyc` analytical estimate within `9 cyc` of dispatch overhead.
- **2-bank CHR-ROM addressing:** `cargo t4n scene-compose check` also builds and runs a synthetic 2-bank MMC5 EWROM ROM placing `16` tiles in Bank 0 (`$0000-$0FFF`) and `5` tiles in Bank 1 (`$1000-$1FFF`), verifying pixel-exact rendering across both 4 KiB banks and enforcing the `512 - reserved_font_tiles` cap in unit tests.

## Planted negative controls

`cargo t4n scene-compose check` verifies all five fail-closed negative controls without altering existing creator outputs:
1. **SXROM baseline intact:** raw `harbor_beacon_exram.json` is rejected under `sxrom-16x16` with exact `16x16` conflict diagnostics.
2. **Coordinate / schema bounds:** out-of-range tile coordinates and truncated JSON fail cleanly without touching existing files.
3. **2bpp / 512-tile capacity bounds:** invalid 2bpp colors and scenes exceeding `512 - reserved_font_tiles` tiles fail closed in unit tests.
4. **Unsafe blanking ExRAM write (real 6502 mutation):** mutating `viewer_mmc5.inc` to leave `$5104 = $01` instead of switching to `$02` before writing `$5C00-$5FBF` causes real MMC5 blanking zero-writes in `nes_emu` and fails the ExRAM readback check.
5. **Stuck-in-Mode-2 rendering (real 6502 mutation):** mutating `viewer_mmc5.inc` to leave `$5104 = $02` during rendering fails mode verification and pixel parity against the `8x8` extended-attribute preview.

## Qualification boundary

All pixel and VBlank measurements above are `render-parity` results in the repository's Rust `nes_emu` emulator using hardware-documented MMC5 `$5104` mode 0..3 rules. Independent MesenCE replay and physical MMC5 hardware qualification are tracked separately and not claimed from `nes_emu` alone.
