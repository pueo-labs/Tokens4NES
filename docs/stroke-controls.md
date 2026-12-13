# Can one sketch represent a whole category?

An exact noun lookup picked one training sketch per subject. It beat a fixed silhouette on the one-pixel tolerant score, but it lost on exact ink overlap. Even a **single cow drawing used for every prompt** was competitive on the tolerant score. The experiment gives us a working cartridge renderer and a reason to check specific object parts before ranking models.

[Plan committed before scoring](https://github.com/pueo-labs/Tokens4NES/commit/2cffd11dc576cc684fb9e0e45f0799640578ebbe) · [Detailed method](stroke-control-plan.md) · [Per-subject results](stroke-controls.json) · [Rust comparison](../tools/tokens4nes-cli/src/raster_bench/controls.rs)

## Results on new drawings of 55 known subjects

The test uses eight drawings per subject. Each subject has equal weight. Higher is better for both columns.

| Source of the output | Exact ink IoU | One-pixel F1 |
| --- | ---: | ---: |
| Training sketch selected by noun | 0.0343 | 0.2230 |
| Same cow sketch for every subject | 0.0408 | 0.2271 |
| Fixed training silhouette | 0.0400 | 0.1681 |

IoU counts the exact intersection of ink divided by the union. F1 gives credit to nearby lines. It combines the fraction of output ink near a reference mark with the fraction of reference ink near an output mark. A mark may move one pixel horizontally and vertically. A shape can cover common drawing locations and score well even when its subject is wrong.

| Lookup minus control | Paired 95% interval for IoU | Paired 95% interval for F1 |
| --- | ---: | ---: |
| Fixed stroke | -0.0099 to -0.0031 | -0.0185 to +0.0102 |
| Fixed silhouette | -0.0087 to -0.0027 | +0.0431 to +0.0669 |

These are exploratory bootstrap intervals over 55 subjects. For cactus, tent and whale, lookup fell back to the fixed cow exactly as planned. The three cases verify fallback behavior. They give no evidence of unseen-subject generation.

## What ran where

The host chose one representative stroke program per noun from the first 48 drawings. A medoid is the drawing with the most overlap in aggregate with the others. The medoid of those 55 representatives happened to be a cow. The 55 packed programs occupy **3,309 bytes** before any indexing, names, renderer or game logic. The source is [Quick, Draw!](https://github.com/googlecreativelab/quickdraw-dataset) by Quick Draw participants, collected by Google under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The comparison rasterizes and quantizes these drawings locally.

The [6502 harness](stroke-raster.md) reproduced all 55 packed drawings at kernel-level pixel parity on both boards in the Rust emulator. Both check the cartridge RAM patterns, tile map and PPU nametable. Only SXROM checks the uploaded patterns because the MMC5 configuration uses CHR-ROM. The host scores the matching raster against rows 56 through 63 of the original stroke files. The silhouette is built from the same stroke data. These scores use thin 128 by 128 reference lines, so comparing them directly to [Imagine's bitmap scores](imagine.md) would be misleading.

Run `cargo t4n raster-controls build/drawings` from the repository root. The command fetches missing pinned stroke slices, assembles both harnesses in private scratch space and prints the results. The specialty CI stage requires an exact match. For a separate check of how precisely E2 draws a supplied target, run [the complete raster benchmark](stroke-raster.md).
