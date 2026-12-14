# Imagine Studio

Type **CAT**, then try **STRIPED CAT**. The NES sketches the animal, finds its outline, paints the inside and turns the result into tiles. [Build the play version](#build-and-play) or [start the picture book](imagine.md#pip-and-dot).

| Original CAT | Studio CAT | Two cats at story size |
| --- | --- | --- |
| [![Original uneven cat outline](captures/imagine/cat.png)](captures/readme/4x/imagine/cat.png) | [![Gold cat with two ears, eyes and long whiskers](captures/studio/cat.png)](captures/readme/4x/studio/cat.png) | [![Pip and Dot at half scale](captures/studio/sample-1.png)](captures/readme/4x/gallery/studio/sample-1.png) |

## Play with the drawing

Press A to type and Start to draw. Use Select on the keyboard to change pen style. On a picture, press A to remix, B to edit or Select to save. B during drawing cancels and keeps your text. From an empty keyboard, B then Start begins [Pip and Dot](imagine.md#pip-and-dot). At the reunion Up opens [Magic](imagine.md#magic-at-the-pond).

| HOLLOW CAT | STRIPED CAT | SPOTTED CAT |
| --- | --- | --- |
| [![Contours alone](captures/studio/hollow-cat.png)](captures/readme/4x/gallery/studio/hollow-cat.png) | [![Vertical stripes within the cat](captures/studio/striped-cat.png)](captures/readme/4x/gallery/studio/striped-cat.png) | [![Dots in the underpainting](captures/studio/spotted-cat.png)](captures/readme/4x/gallery/studio/spotted-cat.png) |
| WIDE CAT | TALL CAT | SOLID CAT |
| [![A short wide cat](captures/studio/wide-cat.png)](captures/readme/4x/gallery/studio/wide-cat.png) | [![A narrow tall cat](captures/studio/tall-cat.png)](captures/readme/4x/gallery/studio/tall-cat.png) | [![Cat with brighter fill](captures/studio/solid-cat.png)](captures/readme/4x/gallery/studio/solid-cat.png) |

Try **A GOLD SPOTTED FROG**. Each subject can have an article A, an ink (RED, GOLD, GREEN or BLUE), and one of the six instructions above, in that order. Combine two descriptions with [placement words](imagine.md#placement-and-color) or use a count. There is room for 24 characters in all. The final word in each subject has the strongest influence. Put the noun last.

| SOFT FUR CAT | DOG BESIDE CAT | FROG OVER CAR |
| --- | --- | --- |
| [![A face survives the extra words](captures/studio/soft-fur-cat.png)](captures/readme/4x/gallery/studio/soft-fur-cat.png) | [![A blue dog beside a gold cat](captures/studio/dog-beside-cat.png)](captures/readme/4x/gallery/studio/dog-beside-cat.png) | [![Green frog above red car](captures/studio/frog-over-car.png)](captures/readme/4x/gallery/studio/frog-over-car.png) |

## From controller text to a picture

1. **Plan the scene.** The cartridge separates subjects, their positions, ink and requested shapes. The same instructions work on new text. Each remaining phrase contributes whole-word and adjacent-letter features. Earlier words have a quarter of the final word's weight. Repeated features contribute once, at their strongest setting.
2. **Sketch.** A linear model on the 6502 adds signed coefficients to predict 1,024 cell intensities and four ink scores. The host fit uses [55 chosen Quick Draw training examples](../test/imagine/sketches.txt) with two descriptive labels each. Five front views mirror one side of a sketch during training. This helps keep paired features such as ears intact. The ROM contains the coefficients. It has no noun index to fetch finished pictures.
3. **Block in the silhouette.** The NES finds the first and last firm marks across each row and column. A weak cell inside both spans gets fill. An open outline can trick this rule into filling a gap.
4. **Ink and scale.** Keep the stronger lines over the fill. Apply the requested texture and proportions, then place or reduce each subject. Rounding small patches toward ink keeps thin details visible.
5. **Display.** Each two-by-two group of cells selects one of 256 native two-bit patterns. The NES writes a 16 by 16 tile map and assigns palette attributes in 16 by 16 screen-pixel quadrants. The final drawing occupies 128 by 128 screen pixels. The logical passes share RAM and flatten into one background. Nib and captions use sprites. PNG files are emulator captures.

The [paint passes](../src/imagine/paint.inc), placement, textures, color ramps and two bonus tails are authored. The model predicts the underlying sketch and default ink. The two tails are a controlled example of part binding. The model does not independently infer arbitrary anatomy. [Memory, bounds and rounding](math.md#imagine-studio).

## Use the same model inside a game

| Alley print | Sky print |
| --- | --- |
| [![Cat on a field card](captures/studio-prints/field-cat.png)](captures/readme/4x/gallery/studio-prints/field-cat.png) | [![Sun and moon on the second card](captures/studio-prints/field-pair.png)](captures/readme/4x/gallery/studio-prints/field-pair.png) |

[Dusk Field Notes](game-image-component.md) takes the same canvas and builds 64 background patterns at runtime. The game owns the field book, border and controls. The cartridge develops one picture while the other stays visible. The [game replay](studio-prints.json) cancels the second upload after 32 tiles, verifies the old print and palette, then completes the new print. The linker accounts separately for the 132,616-byte model payload and 4,829 bytes of painting code in the last model bank.

## Where the model misses

| WHALE | STARRY NIGHT | WIDE FOX |
| --- | --- | --- |
| [![An indistinct mass for whale](captures/studio/whale.png)](captures/readme/4x/gallery/studio/whale.png) | [![Scattered marks without a readable night sky](captures/studio/starry-night.png)](captures/readme/4x/gallery/studio/starry-night.png) | [![A wide shape with no clear fox features](captures/studio/wide-fox.png)](captures/readme/4x/gallery/studio/wide-fox.png) |

Any text on the controller keyboard can enter the model. A wide shape alone does not make WIDE FOX a success. The features capture spelling and a small set of visual associations. The training data cannot teach the meaning of every unfamiliar noun. Reversing a phrase can also put the emphasis in the wrong place.

The [replayed comparison](studio-grade.json) reuses the [existing test drawings](imagine-refinement.md). We explored recipes and inspected results, so these are development measurements. No independent recognition or preference test has run.

| Measure | Original | Studio |
| --- | ---: | ---: |
| Mean ink overlap on eight new drawings of each of 55 familiar subjects | 0.326 | 0.355 |
| Mean overlap on cactus, tent and whale | 0.244 | 0.260 |
| Matching subject ranked first by overlap among 58 candidates | 70 / 464 | 71 / 464 |
| Matching subject in the top five | 182 / 464 | 167 / 464 |

Studio improved mean overlap for 46 of 55 familiar subjects. The paired difference was +0.029, with a 95% subject bootstrap interval of +0.019 to +0.038. Its advantage over the fixed silhouette remains uncertain. On the three unseen subjects that silhouette scored 0.313. Fill can increase overlap and still make different subjects harder to tell apart. Keep the [original decoder](imagine.md) available when comparing models.

The data comes from [Quick, Draw!](https://github.com/googlecreativelab/quickdraw-dataset) by Quick Draw participants, collected by Google under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Training selects, mirrors some, rescales intensity and quantizes the [pinned bitmap slices](../test/imagine/sources.txt).

## Build and play

Run from the repository root with the [build tools](../README.md). Use a fresh model filename.

```sh
cargo t4n imagine fetch build/drawings
cargo t4n imagine illustrate build/drawings build/studio.model
cargo t4n build --target imagine --image-model build/studio.model --out-dir build --force
cargo t4n console-bench imagine build/studio.model build/studio-frames
cargo t4n imagine grade build/drawings build/studio.model
cargo t4n mesen-imagine build/studio.model --mesen /path/to/Mesen
cargo t4n build --target game-image --image-model build/studio.model --out-dir build --force
cargo t4n console-bench game-image build/studio.model build/studio-prints
```

Open `build/imagine_sxrom.nes`. The cartridge runs offline. Only the host fetch step needs the drawing server. The [playtest kit](playtest-guide.md) uses this model. Existing battery pictures retain their saved pixels. Redrawing an old prompt uses the model in the current cartridge.

The [controller replay](studio-pixels.json) covers 81 typed prompts, both story paths and the bonus at all four styles. It reads back sketch, bounds and paint memory on selected prompts and checks the visible tiles, pattern planes and palette quadrants. [Nib's replay](studio-nib.json) compares the picture with the companion enabled and disabled. MesenCE independently checks CAT, the story examples, the bonus ending, a wrong tile and gallery recovery.
