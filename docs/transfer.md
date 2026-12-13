# What carries over to new words?

The Imagine decoder beat a fixed silhouette on **one of twelve** new drawing subjects. The speech table with neighboring letters made fewer phone errors than a letter-only table in **6,233 of 8,577** held-out spelling families. Both results use the [plan committed before measurement](https://github.com/pueo-labs/Tokens4NES/commit/4d5283d579c724e6a599c416c1110963485f925a). See the [complete results](transfer.json), [decision rule](eval-plan-2.md) and [math](math.md#transfer-comparisons).

## Twelve pictures from the NES emulator

Each heading gives the mean overlap for **decoder / fixed silhouette**. Click a frame for 4x pixels. The Rust emulator entered each word with the controller at style zero and checked the visible tiles, attribute quadrants, palettes and pattern data against the original [Imagine](imagine.md) decoder. All twelve matched.

| ANT · 0.351 / 0.343 | AXE · 0.205 / 0.260 | BRIDGE · 0.147 / 0.275 |
| --- | --- | --- |
| [![Cartridge result for ant](captures/transfer/ant.png)](captures/readme/4x/gallery/transfer/ant.png) | [![Cartridge result for axe](captures/transfer/axe.png)](captures/readme/4x/gallery/transfer/axe.png) | [![Cartridge result for bridge](captures/transfer/bridge.png)](captures/readme/4x/gallery/transfer/bridge.png) |

| BUS · 0.295 / 0.399 | CASTLE · 0.275 / 0.324 | CLOCK · 0.272 / 0.307 |
| --- | --- | --- |
| [![Cartridge result for bus](captures/transfer/bus.png)](captures/readme/4x/gallery/transfer/bus.png) | [![Cartridge result for castle](captures/transfer/castle.png)](captures/readme/4x/gallery/transfer/castle.png) | [![Cartridge result for clock](captures/transfer/clock.png)](captures/readme/4x/gallery/transfer/clock.png) |

| DOLPHIN · 0.242 / 0.308 | ELEPHANT · 0.241 / 0.351 | LADDER · 0.256 / 0.329 |
| --- | --- | --- |
| [![Cartridge result for dolphin](captures/transfer/dolphin.png)](captures/readme/4x/gallery/transfer/dolphin.png) | [![Cartridge result for elephant](captures/transfer/elephant.png)](captures/readme/4x/gallery/transfer/elephant.png) | [![Cartridge result for ladder](captures/transfer/ladder.png)](captures/readme/4x/gallery/transfer/ladder.png) |

| PENCIL · 0.174 / 0.223 | SNAKE · 0.184 / 0.216 | TRAIN · 0.356 / 0.433 |
| --- | --- | --- |
| [![Cartridge result for pencil](captures/transfer/pencil.png)](captures/readme/4x/gallery/transfer/pencil.png) | [![Cartridge result for snake](captures/transfer/snake.png)](captures/readme/4x/gallery/transfer/snake.png) | [![Cartridge result for train](captures/transfer/train.png)](captures/readme/4x/gallery/transfer/train.png) |

The only win was ANT. Even there the advantage was less than one percentage point of overlap. The ladder lacks distinct rungs and the clock lacks readable hands. A good overlap can reward the position and area of a shape while missing the detail that tells a player what it is.

The average intersection over union was 0.250 for the decoder and 0.314 for the same fixed shape on every prompt. The paired difference was -0.064, with a 95% subject bootstrap interval from -0.085 to -0.044. The planned one-sided test of decoder superiority gave an adjusted p of 0.99976. We found no evidence to promote this decoder for new subjects. A future graphics experiment should score the presence and placement of distinctive parts before spending more time on refinement.

The [pinned bitmap slices](../test/imagine/transfer.txt) come from [Quick, Draw!](https://github.com/googlecreativelab/quickdraw-dataset) by Google, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). We aligned and thresholded eight drawings per subject, rows 56 through 63. The control includes a pixel when at least a quarter of the 2,640 training masks include it. The twelve extra subjects contributed no examples to the decoder or control.

## Spelling relatives stay together

The [family rule](../tools/tokens4nes-cli/src/voice_model/family.rs) joins dictionary spellings such as run, runs and running. It can group unrelated spellings and miss irregular forms. Of the eligible CMUdict entries, 103,107 went into fitting, 11,466 into this test and 2,896 other legacy test words stayed out of both. The two comparison tables were refitted from scratch. The [cartridge voice](voice-booth.md) keeps its existing table.

| Prediction | Exact words | Phone edits / 72,033 phones | Phone error rate |
| --- | ---: | ---: | ---: |
| Letter alone | 278 | 30,653 | 42.55% |
| Letter in context | 2,771 | 15,264 | 21.19% |

Context reduced phone error by 21.36 percentage points, with a family bootstrap interval of 20.86 to 21.87 points. It won 6,233 families, lost 660 and tied 1,684. The adjusted one-sided p was at most 2 x 10^-15 after conservative rounding. The test counts each non-tied family once. The error rate weights by phone count. This comparison evaluates phone strings. It gives no listening or transcription result.

## Replay

With the original decoder and drawing cache from [Imagine](imagine.md) and the dictionary from [Pip](voice-booth.md), run the following from the repository root. The first command rebuilds the original ROM. The second checks pinned inputs, fetches missing new slices and writes a fresh gallery. CI runs the same comparison before building the refined ROM.

```text
cargo t4n build --target imagine --image-model decoder --out-dir build --force
cargo t4n eval-transfer drawings decoder dict transfer-gallery
```

Both comparisons use 10,000 paired resamples and a Holm adjustment across two sign tests. The selected subjects and dictionary limit what we can infer. Retire these panels as independent evidence for any model tuned on these results.
