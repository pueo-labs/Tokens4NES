# Imagine, a free-text NES drawing cartridge

**For the current play build, start with [Imagine Studio](studio.md).** The controls below work on both versions. The original model, images and measurements stay here for comparison.

Type up to 24 characters with the controller and press Start. The SXROM cartridge turns your words into a 32 by 32 drawing. Each logical pixel covers four by four screen pixels. The NES learns no weights during play. The host fits the weights to drawings and the console uses them to predict the picture.

See [twelve unseen subjects](transfer.md) for the full gallery and the fixed-shape comparison.

| Keyboard | CAT | HOUSE |
| --- | --- | --- |
| [![Imagine controller keyboard](captures/imagine/keyboard.png)](captures/readme/4x/gallery/imagine/keyboard.png) | [![Gold cat with visible ears and whiskers](captures/imagine/cat.png)](captures/readme/4x/imagine/cat.png) | [![Blue house outline](captures/imagine/house.png)](captures/readme/4x/gallery/imagine/house.png) |

Use the D-pad to select a letter, digit, space or punctuation. A types, B erases, Select cycles four styles and Start draws. B during inference returns to the draft. On the finished picture, A remixes, Start repeats the seed and B returns to editing. A repeated seed reproduces the pixels. Select saves the picture to the cartridge battery. Start with an empty description opens the newest saved picture, and Left and Right step through the others. A restored picture keeps its palette, caption and style, and Start redraws it so it can be remixed. [Save format and export to PNG](save-format.md).

## Pip and Dot

Pip and Dot are playing hide-and-seek. Pip hears a splash, then a meow. Which way would you go?

From power on, tap **B** on the empty keyboard, then **Start**. Press **Down** to turn the page. At the fork, **Up** searches town and **Down** heads straight for the pond. The words carry the clue even with the sound off. On the last page, Down starts another round and Up opens [Magic](#magic-at-the-pond).

| Hide and seek | Which way? |
| --- | --- |
| [![Two blue cats play hide-and-seek](captures/imagine/sample-1.png)](captures/readme/4x/gallery/imagine/sample-1.png) | [![Pip under the moon, deciding between town and pond](captures/imagine/sample-2.png)](captures/readme/4x/gallery/imagine/sample-2.png) |

<details>
<summary>See where both paths lead</summary>

| Town | Pond | Reunion |
| --- | --- | --- |
| [![Wet paw prints at the three houses](captures/imagine/sample-3.png)](captures/readme/4x/gallery/imagine/sample-3.png) | [![Four green frogs meow in a row](captures/imagine/sample-4.png)](captures/readme/4x/gallery/imagine/sample-4.png) | [![Dot has taught the class to meow](captures/imagine/reunion.png)](captures/readme/4x/gallery/imagine/reunion.png) |

The detour supplies a second clue. The four notes at the pond come back in reverse at the reunion. Both routes end on the same picture. The controller replay reads the words from sprite memory, checks the note commands and counts the sprites on each scanline through the restart.

</details>

**Make it yours.** Press B on any page to edit its prompt. Change TWO BLUE CATS to TWO BLUE CARS, or draw a moon over a house. Select on a finished picture saves its drawing, style and editable prompt. Opening a saved picture returns to the ordinary gallery. Select on a blank keyboard before B previews another chapter.

## Magic at the pond

Dot taught the frogs to meow. Now can you give a fish two cat tails?

At the reunion, press **Up**. Start with a cat wearing a fish tail. **Up** swaps the animals and **Down** switches between one and two tails. Try them in either order. **A** changes the pen style. **Select** saves the picture. **B** takes the current description back to the keyboard. You can also press B while a swap is drawing to edit the new description.

| | One tail | Two tails |
| --- | --- | --- |
| Cat | [![Cat with a fin](captures/imagine/magic-0.png)](captures/readme/4x/gallery/imagine/magic-0.png) | [![Cat with two fins](captures/imagine/magic-3.png)](captures/readme/4x/gallery/imagine/magic-3.png) |
| Fish | [![Fish with a curled tail](captures/imagine/magic-1.png)](captures/readme/4x/gallery/imagine/magic-1.png) | [![Fish with two curled tails](captures/imagine/magic-2.png)](captures/readme/4x/gallery/imagine/magic-2.png) |

**Try your own.** Type `RED CAT WITH FISH TAIL` or `FROG HAS 2 CAT TAILS`. Use WITH or HAS, then CAT TAIL or FISH TAIL. A, ONE and 1 are optional. Use TWO or 2 with the plural TAILS. Keep the whole description within 24 characters. Opening a saved picture restores the drawing and caption with normal gallery controls.

The learned decoder receives the body description. The [6502 compositor](../src/imagine/tails.inc) draws one of two hand-designed tails where the middle row of the reduced body ends. If the row is empty, the attachment is missing. Unsupported tails stay in the free-text input. A binary placement such as BESIDE takes precedence over the bonus rule.

**Why separate the words?** CAT WITH FISH TAIL and FISH WITH CAT TAIL activate identical word features when decoded as a single phrase. In the bonus, swapping those roles changes the body as well as the tail. The [original](imagine-pixels.json) and [refined](imagine-refined-pixels.json) cartridge replays check both animals at all four styles. They compare the body to its bare noun, verify the tail shapes and counts, and read back the displayed tiles. This demonstrates a specific composition rule. The model still has no general understanding of body parts.

The five pages, choices, short tunes and captions are written into the cartridge. The pixel decoder draws the subjects. The story still makes sense when the drawing is ambiguous.

## Placement and color

Try these paired descriptions. The first pair swaps the inks while keeping both cat outlines. The second pair describes the same scene in two different orders.

| First description | Second description |
| --- | --- |
| [![Red cat next to blue cat](captures/imagine/red-cat-next-to-blue-cat.png)](captures/readme/4x/gallery/imagine/red-cat-next-to-blue-cat.png) | [![Blue cat beside red cat](captures/imagine/blue-cat-beside-red-cat.png)](captures/readme/4x/gallery/imagine/blue-cat-beside-red-cat.png) |
| [![Gold moon above blue cat](captures/imagine/gold-moon-above-blue-cat.png)](captures/readme/4x/gallery/imagine/gold-moon-above-blue-cat.png) | [![Blue cat below gold moon](captures/imagine/blue-cat-below-gold-moon.png)](captures/readme/4x/gallery/imagine/blue-cat-below-gold-moon.png) |

- Start a single subject with TWO, THREE, FOUR or the corresponding digit. The cart draws one reduced subject, then copies it into a pair, triangle or square. SMALL, LEFT and RIGHT place a single reduced subject.
- For two subjects use AND, BESIDE, NEXT TO, ABOVE, OVER, UNDER or BELOW. Each side can have its own RED, GOLD, GREEN or BLUE ink. A leading article A is optional.
- Use one placement instruction. Binary relations take precedence over counts. For counted words of at least four characters the cart drops a final S unless the word ends in SS or US. Try singular nouns for irregular plurals.

The 43 typed prompts include difficult results. [Three birds](captures/readme/4x/gallery/imagine/three-red-birds.png) and [four trees](captures/readme/4x/gallery/imagine/four-green-trees.png) have the intended count, yet their outlines are hard to read. We chose houses and frogs for the book after looking at the frames. Those are curated examples. The [stroke controls](stroke-controls.md) test a different representation.

## What the model learned

The training utility fits a shared set of signed coefficients for 1,024 intensity predictions and four ink scores. It hashes whole words and adjacent characters, so the keyboard accepts novel spellings and combinations. A typed word can change every pixel. A small layout routine separates explicit ink and placement instructions from subject features. A two-subject prompt runs the learned decoder independently for each clause, then the cartridge places both results. The scaler, layout rules and NES palette ramps are authored. The pixel decoder is trained for this cartridge.

The source is 64 bitmap drawings from each of 58 Quick Draw categories. Each downloaded prefix is pinned by object generation, length and SHA-256. Training uses the first 48 drawings of 55 categories. Cactus, tent and whale are excluded entirely from training. A contour representative and the class average give the training target its outline and shading. Host augmentation supplies labeled colors and four pen styles. Drawing data is by Quick Draw participants, collected by Google and made available under CC BY 4.0. [Dataset, attribution and license](https://github.com/googlecreativelab/quickdraw-dataset) and [pinned source index](../test/imagine/sources.txt).

## How pictures hold up

| RED CAT | BLUE CAT | SMALL HOUSE |
| --- | --- | --- |
| [![Red variation of the cat](captures/imagine/red-cat.png)](captures/readme/4x/gallery/imagine/red-cat.png) | [![Blue variation of the cat](captures/imagine/blue-cat.png)](captures/readme/4x/gallery/imagine/blue-cat.png) | [![House reduced and centered](captures/imagine/small-house.png)](captures/readme/4x/gallery/imagine/small-house.png) |
| SUN AND MOON | A GREEN FOX UNDER A MOON | BICYCLE |
| [![Two separate gold shapes](captures/imagine/sun-and-moon.png)](captures/readme/4x/gallery/imagine/sun-and-moon.png) | [![Green subject beneath a blue moon](captures/imagine/a-green-fox-under-a-moon.png)](captures/readme/4x/gallery/imagine/a-green-fox-under-a-moon.png) | [![Ambiguous bicycle output with a bright central mass](captures/imagine/bicycle.png)](captures/readme/4x/gallery/imagine/bicycle.png) |
| CACTUS | TENT | WHALE |
| [![Held-out cactus prompt](captures/imagine/cactus.png)](captures/readme/4x/gallery/imagine/cactus.png) | [![Held-out tent prompt](captures/imagine/tent.png)](captures/readme/4x/gallery/imagine/tent.png) | [![Held-out whale prompt with a bright central mass](captures/imagine/whale.png)](captures/readme/4x/gallery/imagine/whale.png) |

[SUN BESIDE MOON](captures/readme/4x/gallery/imagine/sun-beside-moon.png) gives the same pixels as SUN AND MOON, including the placement of both subjects. The [unseen spelling ZXQ VORTEX](captures/readme/4x/gallery/imagine/zxq-vortex.png) also produces pixels. Accepting free text is demonstrated. Recognizing arbitrary subjects remains an open model-quality problem. For example, the bicycle lacks two clear wheels, and the whale resembles the bicycle. The full fixed panel preserves both misses.

The seed-one CAT remix changed 57 of 1,024 logical pixels. The same seed reproduced the complete screen. Controller submission to a verified visible picture took 33 to 117 emulator frames on this panel, with native tile, palette and pattern parity passing.

The quality bench scores silhouette intersection over union against the last eight drawings of each subject. A score of 1 means identical foreground pixels. Each reference drawing is resampled to 26 by 26 and centered. Drawing ink starts at level 40 of 255. Any nonzero decoder pixel counts as foreground. The fixed control uses the same silhouette for every prompt, keeping positions inked in at least one quarter of training images. The retrieval control compares caption features and selects a single central training drawing from the closest class. All three use the same test images.

| Test cohort | Drawings | Decoder | Prompt-independent | Whole-picture retrieval |
| --- | ---: | ---: | ---: | ---: |
| 55 training subjects, new drawings | 440 | 0.326 | 0.344 | 0.329 |
| Three entirely unseen subjects | 24 | 0.244 | 0.313 | 0.205 |

The fixed silhouette wins on both cohorts. Shape overlap rewards shared ink near the center, so it cannot establish that people recognize the caption. The gallery and the raw scores are both part of the result. [Quality receipt](imagine-grade.json).

The [subject intervals](harness-and-evals.md#evaluation-boundaries) keep all eight test pictures of one subject together. The unseen result covers only cactus, tent and whale.

## Build, play and reproduce the gallery

From the repository root, with Cargo, curl and the cc65 tools installed:

```sh
cli() { cargo run --quiet --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- "$@"; }
work=$(mktemp -d)
cli imagine fetch "$work/drawings"
cli imagine train "$work/drawings" "$work/decoder"
cli build --target imagine --image-model "$work/decoder" --out-dir build
cli console-bench imagine "$work/decoder" "$work/gallery"
cli imagine grade "$work/drawings" "$work/decoder"
cli mesen-imagine "$work/decoder" --mesen /path/to/Mesen
```

Open `build/imagine_sxrom.nes` to play. Only the fetch step needs the drawing server. The emulator bench types each prompt from cold boot, checks every visible tile, palette quadrant and CHR atlas bitplane, and exercises repeat, remix and cancel. MesenCE independently types CAT, opens four story examples, checks each canvas and rejects a wrong expected tile. CI rebuilds the decoder and compares the full panel, grade and screenshot directory to the checked-in versions. [Per-prompt timing and pixel, screen, model and ROM hashes](imagine-pixels.json) and [cartridge math](math.md#imagine-pixel-decoder).

The [follow-up training comparison](imagine-refinement.md) reuses these weights, input drawings and gallery as its baseline.
