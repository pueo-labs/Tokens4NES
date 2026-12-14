# Putting generated pictures in an SXROM game

In *Dusk Field Notes*, you take a field glass to an alley or a twilight sky and develop the sighting into a print. Left or Right selects a site, A develops its picture and B abandons a print in progress. Collect both prints to finish the survey. The alley supplies the caption `CAT` with style 0. The sky supplies `SUN AND MOON` with style 1. Both use the trained Imagine decoder directly on the NES. The site stamps and brass frame are hand-drawn CHR graphics. Only the picture inside the frame comes from the decoder.

## Build and replay

The playtest kit uses the [layered model](studio.md). The two reference prints below use the original model. Both variants accept text through the same decoder interface.

From the repository root, use the same decoder directory as the [Imagine cartridge](imagine.md). To reproduce the baseline model and the two game prints, run

```sh
cli() { cargo run --quiet --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- "$@"; }
work=$(mktemp -d)
cli imagine fetch "$work/drawings"
cli imagine train "$work/drawings" "$work/decoder"
cli build --target game-image --image-model "$work/decoder" --out-dir build
cli console-bench game-image "$work/decoder" "$work/gallery"
```

Open `build/game_image_sxrom.nes` in an NES emulator. During development the last complete print stays inside the frame. Once the new print is ready, the game changes the frame contents, ink ramps and field book count together.

## Call the decoder

Follow the [example cartridge entry point](../examples/game_image/rom.s) to link the model banks and mirror the fixed-bank caller on SXROM. The builder stages the validated pixel and ink weights in `tables/imagine_00.bin` through `tables/imagine_08.bin`. Include [model_banks.inc](../src/imagine/model_banks.inc) once. Inside each fixed-bank scope include the [component](../src/imagine/component.inc) under its own name.

```asm
.scope image
    .include "src/imagine/component.inc"
.endscope
```

| Entry or result | Contract |
| --- | --- |
| `image::txt` | Copy 1 to 24 bytes of uppercase ASCII caption here, with spaces between words. Keep those bytes stable until completion or cancellation. |
| `jsr image::start` | A is the style seed from 0 through 3, X is the byte count. Carry clear means accepted. Carry set means the seed or length was out of range and the decoder state was preserved. An accepted start replaces any previous job. |
| `jsr image::step` | Call from the game foreground while mode is 1. A call accumulates or quantizes one page of 256 samples. The last quantization page also selects ink and composes the subject into the canvas. A two-subject prompt initializes its next clause here. |
| `image::mode` | Zero after cancellation, 1 while computing, 3 after the complete canvas is available. Stepping an idle or completed job leaves it alone. |
| `image::final_pixels` | At mode 3, read 32 rows of 32 bytes from $6C00. Each byte is an intensity from 0 through 3. The decoder reuses this buffer when the next job starts. |
| `image::first_hue`, `image::hue` | Values from 0 through 3 select ink ramps for the first and last subject. For a single subject they match. The game chooses palette entries for each ramp. |
| `jsr image::cancel` | Stops further decoding and sets mode to zero. The game owns the last published display and can discard a partially uploaded replacement. |

The shared [layout parser](imagine.md#placement-and-color) handles counts, changes in word order and explicit inks. Counted subjects use a single decoder pass. The final step copies the reduced shape into up to four positions. The [tail shapes](imagine.md#magic-at-the-pond) are available to all callers. The picture book, its bonus controls and its sound cues live only in the Imagine example.

Treat A, X, Y and flags as scratch across calls except for the documented carry result. Start and step both do foreground computation. Keep input polling and VRAM writes in game code and schedule PPU transfers during vblank. The [example caller](../examples/game_image/field_notes.inc) packs each 4 by 4 block into an 8 by 8 NES tile by doubling its samples on both axes. It prepares each tile during display and transfers 16 bytes per vblank to an unreferenced CHR page. After all 64 tiles are ready it publishes the nametable and palette in one vblank.

## Memory and mapper contract

| Space | Addresses | Use |
| --- | --- | --- |
| Zero page | $00..01 and selected bytes within $10..3F | Decoder pointers, counters, layout and ink. The [state definitions](../src/imagine/state.inc) give every occupied byte. |
| Internal RAM | $0380..0397, $0400..04FF, $0500..0580 | Caption, feature flags and active feature IDs. |
| Cartridge RAM | $6000..67FF | Low and high bytes of 1,024 signed pixel accumulators. |
| Cartridge RAM | $6800..6BFF, $6C00..6FFF | Quantized clause and assembled picture, 1,024 bytes each. |
| PRG | Switchable $8000 window, banks 0 through 8 | Signed feature weights and ink classifier. Mirrored fixed-bank code runs at $C000 and above. |

Select the first SXROM outer PRG group and writable cartridge RAM before calling. The decoder switches the MMC1 inner PRG bank using five serial writes to $E000. Keep other mapper writers out of those sequences. A game that reads its own switchable data after a step must reselect the bank it needs. A game that also runs a language model must account for both models' bank layouts and overlapping scratch storage before scheduling them together.

For the baseline decoder, the 1,024 logical bytes of the alley print hash to `1a5cd525b68aae3554c445e27bb7c54a2acbdd9cf1dd92763b03b035f0467c73` (SHA-256). The sky print hashes to `4ad62ac709a4332eeaa123880ba86c9123a9ce70e075a15c62bd7a6971e318d5`. The photo's top-left nametable slot is $214C. Its 64 tiles alternate between CHR tile ranges $80..BF and $C0..FF on successive publishes. These coordinates and the field book count belong to this game. Other callers can render the same canvas at a different size or use it as a texture. See the [pixel decoder math](math.md#imagine-pixel-decoder) and [quality measurements](imagine.md) for training coverage and limits.
