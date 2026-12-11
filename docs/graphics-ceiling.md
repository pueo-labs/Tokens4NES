# How good can each NES picture format look? (E1, oracle encoding)

This is experiment E1 from [the graphics research brief](research-briefs/graphics.md), run on the host for [#77](https://github.com/pueo-labs/Tokens4NES/issues/77). Each candidate output format gets the target drawing itself and encodes it as well as its own rules allow. No model predicts anything here. The result bounds every later model that uses the same format.

**All scores below are automatic proxies computed against a stroke-rendered reference. No person has judged these pictures yet, so nothing here says which format people can recognize.** The blinded naming test is prepared but not run (see [Human test materials](#human-test-materials)).

## Data and license

The drawings come from Quick Draw by Quick Draw participants, collected by Google and made available under CC BY 4.0 ([dataset, attribution and license](https://github.com/googlecreativelab/quickdraw-dataset)). The experiment uses the `simplified` ndjson stroke files for the 58 Imagine classes, whose coordinates lie on a 0 to 255 grid. For each class, the fetch takes a byte-range prefix that ends exactly after the 64th whole drawing. Each prefix is pinned by object generation, byte length and SHA-256 in [test/graphics-ceiling/strokes.txt](../test/graphics-ceiling/strokes.txt), 1,753,465 bytes in all. The verb also fetches the existing pinned 28x28 bitmaps ([test/imagine/sources.txt](../test/imagine/sources.txt)) as a cross-check. Nothing downloaded is committed.

The split mirrors Imagine. Codebooks learn from the first 48 drawings of the 55 training classes (2,640 drawings). Every class's drawings 56 to 63 are held out: 440 drawings of seen classes and 24 of the never-trained cactus, tent and whale.

The bitmap file and the stroke file appear to share an order, but this is not proven. A rough 28x28 rendering of each held-out stroke drawing best matched the same-index bitmap row for 392 of 464 drawings (measured). Because the match is not exact for all of them, every format here uses the stroke drawings as the held-out set. They are probably, not certainly, the same drawings Imagine holds out.

## Reference and formats

Each held-out drawing is drawn as one-pixel Bresenham lines in a centered 104-pixel box on a 128x128 canvas, the display area Imagine uses. That reference is the target for every format. Byte costs are computed from the format definitions, not measured on a cartridge.

| Format | What the oracle does | Bytes per picture (computed) | Shared bytes (computed) |
| --- | --- | --- | --- |
| native-128 | Copies the reference at 2 bits per pixel with no tile limits. This is the upper bound and equals the reference by construction. | 4,096 pattern + 256 nametable | none |
| grid32 | Current Imagine display: 32x32 cells of 4x4 pixels, level 0 to 3 by reference ink count in the cell (0, 1 to 2, 3 to 4, 5 or more). | 256 | 4,096 fixed pattern table, already in the Imagine ROM |
| tiles-greedy-K | 16x16 tiles, each the nearest (fewest differing pixels) entry of a K-tile vocabulary from the [tile study's greedy learner](native-tile-study.md), adapted to binary line tiles and seeded with the blank and solid tiles. K = 64, 128, 192. | 256 nametable (192 or 224 packed at 6 or 7 bits for K = 64 or 128) | 16 x K CHR |
| tiles-kmeans-K | As above, with a vocabulary from count-weighted k-means++ seeding and 8 medoid Lloyd rounds. Added because the greedy learner favors rare dense tiles on line art. | same | 16 x K CHR |
| metatiles-K | 8x8 cells of 16x16 pixels, each the nearest entry of a K-block codebook. Every block is four tiles from the 192-entry k-means vocabulary. K = 64, 256. | 64 | 4 x K metatile table + 3,072 CHR |
| strokes-5bit-cap64 | The drawing's own strokes, coordinates cut to 5 bits per axis (bin centers), at most 64 points, simplified further with integer Ramer-Douglas-Peucker if needed, then rasterized at one-pixel lines. | 1 + ceil(11 x points / 8), mean 52.5, max 89 | none in data, but needs a line rasterizer and a CHR-RAM upload |
| strokes-4bit-cap32 | The same with 4 bits and 32 points (the coarser setting). | 1 + ceil(9 x points / 8), mean 27.3, max 37 | as above |

Stroke data, measured on the 464 held-out drawings: 45.4 points on average before quantization (median 40, max 841). At full 8-bit precision with a pen bit, the programs average 96.4 bytes (max 1,249). After 5-bit quantization with the 64-point cap, they average 37.1 points and 52.5 bytes. With 4 bits and 32 points, they average 23.0 points and 27.3 bytes. This replaces the brief's assumed 40 points and 60 bytes per drawing. At 52.5 bytes, a library of 928 exemplars would be about 48.7 KB (computed).

A rasterized line drawing is not cheap in pattern memory. The native reference uses 51.4 unique nonblank tiles per picture on seen classes (measured mean), so a stroke-rendered object needs about 51.4 x 16 = 822 bytes of CHR-RAM upload (computed). It fits within one 256-tile pattern table.

## Results

Means with 95% intervals from a seeded percentile bootstrap over drawings (2,000 resamples). The repository has no shared bootstrap module on this branch, so a small one is implemented in the experiment. The interval resamples drawings, not classes. A class-clustered interval would be wider, especially for the three unseen classes.

- **IoU**: exact ink intersection over union with the reference.
- **Ref within 1 px**: fraction of reference ink pixels with output ink within one pixel (missed strokes lower it).
- **Out within 1 px**: fraction of output ink pixels with reference ink within one pixel (blobs and stray marks lower it).
- **Edge breaks**: fraction of places where a reference stroke crosses an 8-pixel tile edge but the output has no inked crossing within one pixel along that edge. For grid32 this is 0 by construction, because thick 4-pixel blocks always join.
- **Unique tiles**: distinct nonblank 8x8 tiles in the output, which tracks pattern-table use and the absence of reuse.

**Seen classes (440 held-out drawings)**

| Format | IoU | Ref within 1 px | Out within 1 px | Edge breaks | Unique tiles |
| --- | --- | --- | --- | --- | --- |
| native-128 | 1.000 | 1.000 | 1.000 | 0.000 | 51.4 [50.1, 52.7] |
| grid32 | 0.215 [0.213, 0.217] | 1.000 | 0.660 [0.657, 0.662] | 0.000 | 30.5 [29.7, 31.3] |
| tiles-greedy-64 | 0.487 [0.478, 0.497] | 0.695 [0.685, 0.705] | 0.991 [0.990, 0.992] | 0.668 [0.654, 0.681] | 20.4 [19.9, 20.9] |
| tiles-greedy-128 | 0.583 [0.576, 0.590] | 0.825 [0.819, 0.831] | 0.989 [0.988, 0.990] | 0.609 [0.597, 0.621] | 27.1 [26.4, 27.7] |
| tiles-greedy-192 | 0.657 [0.650, 0.663] | 0.906 [0.901, 0.910] | 0.991 [0.990, 0.992] | 0.485 [0.474, 0.496] | 34.1 [33.2, 35.0] |
| tiles-kmeans-64 | 0.456 [0.447, 0.465] | 0.705 [0.696, 0.712] | 0.990 [0.989, 0.991] | 0.708 [0.698, 0.720] | 21.8 [21.3, 22.3] |
| tiles-kmeans-128 | 0.555 [0.548, 0.563] | 0.838 [0.832, 0.843] | 0.991 [0.990, 0.992] | 0.622 [0.610, 0.633] | 29.6 [28.9, 30.3] |
| tiles-kmeans-192 | 0.606 [0.599, 0.613] | 0.884 [0.879, 0.888] | 0.992 [0.991, 0.992] | 0.532 [0.521, 0.543] | 33.4 [32.6, 34.1] |
| metatiles-64 | 0.162 [0.155, 0.169] | 0.255 [0.245, 0.265] | 0.956 [0.947, 0.963] | 0.904 [0.897, 0.910] | 7.8 [7.5, 8.1] |
| metatiles-256 | 0.327 [0.318, 0.335] | 0.503 [0.492, 0.513] | 0.976 [0.974, 0.978] | 0.785 [0.776, 0.795] | 16.2 [15.7, 16.6] |
| strokes-5bit-cap64 | 0.216 [0.210, 0.222] | 0.899 [0.890, 0.907] | 0.904 [0.895, 0.912] | 0.259 [0.248, 0.271] | 49.0 [47.7, 50.2] |
| strokes-4bit-cap32 | 0.092 [0.089, 0.096] | 0.507 [0.496, 0.519] | 0.548 [0.537, 0.559] | 0.634 [0.622, 0.645] | 41.8 [40.7, 43.0] |

**Unseen classes, cactus, tent and whale (24 held-out drawings)**

| Format | IoU | Ref within 1 px | Out within 1 px | Edge breaks | Unique tiles |
| --- | --- | --- | --- | --- | --- |
| native-128 | 1.000 | 1.000 | 1.000 | 0.000 | 42.6 [39.0, 45.8] |
| grid32 | 0.211 [0.205, 0.216] | 1.000 | 0.651 [0.644, 0.660] | 0.000 | 26.0 [24.0, 28.1] |
| tiles-greedy-64 | 0.487 [0.450, 0.522] | 0.683 [0.637, 0.725] | 0.993 [0.990, 0.996] | 0.646 [0.601, 0.692] | 16.3 [14.3, 18.0] |
| tiles-greedy-128 | 0.592 [0.566, 0.618] | 0.817 [0.789, 0.845] | 0.992 [0.988, 0.995] | 0.578 [0.530, 0.626] | 21.5 [19.5, 23.5] |
| tiles-greedy-192 | 0.674 [0.657, 0.693] | 0.909 [0.891, 0.924] | 0.993 [0.990, 0.995] | 0.449 [0.406, 0.492] | 27.6 [25.2, 30.0] |
| tiles-kmeans-64 | 0.455 [0.421, 0.484] | 0.696 [0.648, 0.731] | 0.991 [0.987, 0.994] | 0.700 [0.663, 0.736] | 18.5 [16.6, 20.5] |
| tiles-kmeans-128 | 0.562 [0.535, 0.588] | 0.838 [0.806, 0.867] | 0.991 [0.987, 0.994] | 0.592 [0.544, 0.641] | 24.6 [22.4, 27.0] |
| tiles-kmeans-192 | 0.618 [0.598, 0.640] | 0.887 [0.870, 0.904] | 0.994 [0.991, 0.996] | 0.515 [0.474, 0.555] | 28.0 [25.3, 30.5] |
| metatiles-64 | 0.134 [0.108, 0.160] | 0.202 [0.166, 0.237] | 0.973 [0.955, 0.988] | 0.926 [0.902, 0.950] | 5.3 [4.1, 6.5] |
| metatiles-256 | 0.337 [0.305, 0.365] | 0.513 [0.471, 0.554] | 0.981 [0.975, 0.987] | 0.785 [0.752, 0.816] | 13.5 [12.0, 15.0] |
| strokes-5bit-cap64 | 0.204 [0.174, 0.240] | 0.881 [0.841, 0.920] | 0.883 [0.841, 0.919] | 0.281 [0.230, 0.335] | 41.5 [37.5, 45.3] |
| strokes-4bit-cap32 | 0.091 [0.071, 0.111] | 0.526 [0.459, 0.596] | 0.559 [0.498, 0.622] | 0.624 [0.562, 0.685] | 35.5 [31.7, 39.2] |

Exact IoU is a poor guide for one-pixel line art. The 5-bit stroke programs move lines by up to about 1.6 pixels, so they score low on exact overlap. Yet they keep about 90% of the reference ink within one pixel and break the fewest tile-edge crossings of any non-trivial format. The tile formats score higher IoU mainly because their output is the reference's own pixels where an entry matches exactly. The nearest-pixel oracle often picks a blank or partial tile for a sparse cell, so about half of the strokes that cross a tile edge are broken even at 192 entries.

## Comparison

![Eight held-out drawings in eight formats](captures/graphics-ceiling/comparison.png)

Columns from left: native-128 (the reference), grid32, tiles-greedy-192, tiles-kmeans-64, tiles-kmeans-192, metatiles-256, strokes-5bit-cap64, strokes-4bit-cap32. Rows from top: crab, shark, snail, eye and candle (seen classes), then cactus, tent and whale (unseen). The drawing indices are in [report.json](captures/graphics-ceiling/report.json). The four greys are NES $30, $10, $00 and $0F.

## What this implies for #77

These are proxy results, so they rank formats for a human test. They do not settle the choice.

- **Pursue stroke programs (R2) for the object body first.** At about 52 bytes per drawing, 5-bit strokes with at most 64 points keep the line structure best of the compact formats: most reference ink lies within one pixel and the fewest strokes break at tile edges. The costs are a line rasterizer on the console and about 820 bytes of CHR-RAM per object. [E2](stroke-raster.md) has since measured both in the emulator: a native 6502 rasterizer matches this reference pixel for pixel on all 464 held-out drawings (kernel-level pixel parity, not a cartridge tier) and draws, deduplicates and uploads a picture in 0.24 s on average (0.39 s at most) on SXROM.
- **4-bit strokes with 32 points are too coarse.** Half the ink moves more than a pixel and most tile-edge crossings break. If the budget forces fewer bytes, quantize within the drawing's own bounding box or keep 5 bits and lower the point cap. That variant was not tested here.
- **Metatiles from a learned codebook lose most of the drawing even with an oracle.** At 256 entries, half the reference ink is missing and 79% of the edge crossings break. The brief's kill rule for metatiles is about human naming, but on these proxies metatiles look weak as the object body. They can still serve the scene layout and attribute grid.
- **A 192-tile vocabulary is a middle option** with a fixed 3,072-byte pattern table and 256 bytes per picture. Even with an oracle, about half the edge crossings break. The tile study's greedy learner beat the k-means variant on these proxies.
- **The current 32x32 grid covers every stroke but adds thick blocks.** About a third of its ink falls more than a pixel from any reference line, which matches the soft look of Imagine.

## Human test materials

The blinded naming test is prepared, not run. It uses 12 classes (9 seen plus cactus, tent and whale) x 4 held-out drawings, in five formats: grid32, tiles-greedy-192, metatiles-256, strokes-5bit-cap64 and native-128. The sample and orders come from a fixed seed. A Latin square spreads the formats across five forms, so a rater never sees the same drawing twice.

- Picture pages: `docs/captures/graphics-ceiling/form-{a..e}-page-{1..3}.png`, 16 numbered items per page.
- Caption tables for the four-alternative choice: [forms.md](captures/graphics-ceiling/forms.md).
- Answer key, kept from raters: [key/key.json](captures/graphics-ceiling/key/key.json).
- Protocol, outcome, sample size and kill rule: [preregistration.md](captures/graphics-ceiling/preregistration.md).

All result files, including the sheets, total about 210 KB.

## Limitations

- **Proxies only.** IoU, the one-pixel tolerances, edge breaks and tile counts are automatic measures. Whether people can name a picture is a separate question, and the test above has not been run.
- **The reference is a choice.** One-pixel lines in a 104-pixel box favor formats that draw thin lines. A thicker reference or a different scale would change every number.
- **The oracle minimizes differing pixels.** For tiles and metatiles, a perceptual or continuity-aware oracle could keep more strokes. These numbers bound this oracle, not every possible encoder.
- **Stroke data versus bitmaps.** Imagine trains on 28x28 bitmaps. This experiment uses the stroke files so it can judge native line art, and index alignment with the bitmaps is likely but not proven (392 of 464 best matches).
- **The intervals resample drawings.** Classes are not resampled, and the unseen group has only 24 drawings from 3 classes.
- **No cartridge work in E1.** Byte costs are computed from format definitions. Rasterizer cycles, upload time and pattern-table pressure for the stroke format are measured separately in [E2](stroke-raster.md).

## Reproduce

```
cli="cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml --"
$cli graphics-ceiling build/drawings build/graphics-ceiling
cmp build/graphics-ceiling/report.json docs/captures/graphics-ceiling/report.json
cmp build/graphics-ceiling/key.json docs/captures/graphics-ceiling/key/key.json
```

The verb fetches both pinned sources into the first directory, then verifies every file by length and SHA-256. It writes the report, the comparison sheet, the naming pages, the caption tables and the key into the second directory. The run is deterministic: two runs on the same inputs produced byte-identical output. Implementation and unit tests: [tools/tokens4nes-cli/src/graphics_ceiling.rs](../tools/tokens4nes-cli/src/graphics_ceiling.rs).
