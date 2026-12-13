# How much game art survives a learned NES tile vocabulary?

The 192-entry vocabulary preserves 95.75% of background pixel indices on three held-out game screens. Most of those screens are flat color. On the 753 cells containing an edge, letter or texture, retention falls to **83.75%**. On the 395 nonuniform cells whose exact pattern never appeared in the seven training games, it falls to **71.78%**, with zero exact tile matches. The matcher had the original drawing and could pick the lowest-error token for every position. A text predictor using these same entries inherits that ceiling under the same palette and metric. [Counts, hashes and inputs](captures/tile-study/report.json).

## A court whose lines disappear

Click either image to compare the original and reconstructed tiles at 4x. The Museum night counter and the village dialogue changed two training screens. The held-out games and inputs are unchanged.

| Original background | Best pixel-index match with 192 entries |
| --- | --- |
| [![Tin Roof court with converging sidelines, a central net and a skyline](captures/tile-study/tin_roof-source.png)](captures/readme/4x/gallery/tile-study/tin_roof-source.png) | [![Reconstructed court has a flat turquoise interior and disconnected marks](captures/tile-study/tin_roof-192.png)](captures/readme/4x/gallery/tile-study/tin_roof-192.png) |
| [![Original Turtle pond, landscape and status text](captures/tile-study/turtle-source.png)](captures/readme/4x/gallery/tile-study/turtle-source.png) | [![Reconstructed Turtle pond with damaged lettering](captures/tile-study/turtle-192.png)](captures/readme/4x/gallery/tile-study/turtle-192.png) |
| [![Original Second Shift music controls and headings](captures/tile-study/second_shift-source.png)](captures/readme/4x/gallery/tile-study/second_shift-source.png) | [![Reconstructed music controls with partially legible headings](captures/tile-study/second_shift-192.png)](captures/readme/4x/gallery/tile-study/second_shift-192.png) |

Tin Roof keeps its sky, court and lower border colors. The converging sidelines disappear and the net becomes a pair of short marks. Cell (4, 13), counting from the upper left, loses 36 of its 64 pixel indices even with its best token. Turtle preserves 105 of 215 nonuniform cells exactly, the strongest of the three screens. Second Shift preserves 80 of 222 and Tin Roof preserves 47 of 316. The damaged labels illustrate how one incorrect stroke can cost a whole letter. Sprites are hidden in both columns to isolate the background.

## Which games taught the vocabulary

Each scene uses one original project's English SXROM image. The emulator starts from reset with a released controller. Each listed press begins at the named frame, lasts two frames, then releases. The test uses three other titles with no language or mapper variants of a training title. Different games can share glyphs and UI art, so the report also isolates target patterns absent from the unaugmented training set. It records each ROM's SHA-256, the raw 960-tile stream digest and the reference background RGB digest. [Replay and fitting implementation](../tools/tokens4nes-cli/src/nes_emu/tile_study.rs).

| Split | ROM stem | Capture frame | Presses with start frame |
| --- | --- | ---: | --- |
| Train | midnight_signal | 210 | None |
| Train | low_water | 260 | Right 220 |
| Train | comet_dispatch | 293 | A 131, Down 143, A 181, Down 193, A 231 |
| Train | museum | 248 | Down 220 |
| Train | signal_chat | 290 | Down 220 |
| Train | prompt_painter | 480 | Left 220, A 230 |
| Train | intermission_club | 360 | A 230 |
| Test | turtle | 650 | A 120, Select 360 |
| Test | tin_roof | 80 | Start 30 |
| Test | second_shift | 190 | None |

## Fitting and scoring

Read the active background pattern table and expand the 32 by 30 nametable into 960 native patterns per frame. An 8 by 8 pattern occupies 16 bytes and stores two bits at each pixel. The seven training screens use 153 distinct patterns. Reflect each training occurrence horizontally, vertically and both ways to create candidates. The NES background has no per-tile flip control, so each selected reflection consumes a full entry.

Start with the four possible solid tiles. Repeatedly add the candidate with the largest product of its current nearest-entry pixel error and its frequency weight, `1 + floor(log2(occurrences))`. Break ties by descending occurrence count and then ascending pattern bytes. Reflection-symmetric occurrences contribute in every reflected orientation. Save the nested prefixes at 64, 128 and 192 entries. An exact match requires all 64 two-bit indices to agree. A pixel with both bits wrong counts as one error. Each test cell gets its minimum-error token, with lower token IDs winning ties. Palette choices and positions come directly from the reference frame. The diagnostics install the selected 16-byte patterns and use the emulator's native background renderer.

| Entries | CHR bytes | All pixels retained | Nonuniform pixels retained | Exact nonuniform tiles / 753 | Unseen nonuniform pixels retained |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 4 solid fills | 64 | 91.26% | 66.57% | 0 | 67.95% |
| 64 | 1,024 | 94.83% | 80.22% | 98 | 71.00% |
| 128 | 2,048 | 95.49% | 82.74% | 185 | 71.42% |
| 192 | 3,072 | 95.75% | 83.75% | 232 | 71.78% |

The figures pool 2,880 placed tiles from three frames. Each occurrence carries equal weight, including a repeated glyph. The solid-fill baseline reproduces all 2,127 uniform tiles exactly. The nonuniform columns remove them, and the unseen column additionally removes recurring patterns encountered during training. These are native index scores before palette mapping or left-edge clipping. Different palette indices can produce the same displayed color.

Going from 128 to 192 entries costs another 1,024 bytes and buys 1.02 percentage points on nonuniform pixels. The largest set occupies three quarters of a 4 KiB pattern table. A cartridge that stores a raw copy for upload also needs 3,072 PRG bytes. A complete background uses another 960 tile IDs and 64 attribute bytes in PPU nametable memory. The study runs the fitting and exhaustive reference search on the host. It measures neither controller latency nor cartridge synthesis speed.

For a game that needs a readable playing court, the next experiment is to reserve a small authored set for lettering and gameplay-critical lines, then train the remaining entries on scenery. Compare with the same total entry count on a fresh set of games. A text-conditioned generator needs separate captioned targets and scores for object identity, geometry, count and color binding. The current experiment supplies every target pixel during encoding and cannot judge those capabilities. [Cartridge model experiments](on-device-model-design.md) and [current Imagine decoder](imagine.md).

## Reproduce

Build the game ROMs with the repository verification pipeline, then run from the repository root. The optional directory receives the six native-resolution PNGs and an identical copy of the printed JSON.

```sh
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- console-bench tiles build/tile-study > build/tile-study.json
cmp build/tile-study.json docs/captures/tile-study/report.json
```
