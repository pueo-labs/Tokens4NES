# Battery save gallery

Pictures made on Imagine, songs made on Pulse Deck and game idea cards made on Idea Forge can be kept in the cartridge's battery-backed PRG-RAM, opened again after a power cycle, and copied to ordinary files on the computer. This page is the format, the space decision and the write rules. The 6502 library is [src/save/gallery.inc](../src/save/gallery.inc). The host side is `tokens4nes-cli save` in [save.rs](../tools/tokens4nes-cli/src/save.rs).

## Controls

| Cartridge | Save | Open | Feedback |
| --- | --- | --- | --- |
| Imagine | SELECT on a finished picture | START with an empty description opens the newest picture. On a picture, LEFT and RIGHT step through older and newer saved pictures. | Under the picture: `SAVED 07`, `SLOT 07`, `BAD 07`, `FAILED`, `EMPTY`. In the editor: `NO PICTURES`, or `DAMAGED 02` with the count of damaged slots when none is valid |
| Pulse Deck | Hold SELECT, press LEFT | Hold SELECT, press B. The first press loads the newest song, each further press the next older one. | Row 21: `SAVING SONG...`, `SAVED SONG 07`, `LOADED SONG 07`, `DAMAGED SONG 07`, `NO SAVED SONGS`, `SAVE FAILED` |
| Idea Forge | SELECT on a chosen card (A on a card opens it full screen) | B on the title screen opens the newest card. LEFT and RIGHT step through the other valid slots. | Row 26: `SAVED TO SLOT 3`, `SAVE FAILED`, `NO SAVED CARDS` (also when every slot is damaged) |

Pulse Deck shows `SEL+L:SAVE  SEL+B:LOAD` on row 21 at power-on. Both chords turn AUTO-JAM off first, so the loop that is saved or loaded is the one that keeps playing. START on a restored Imagine picture redraws it from its saved caption and style, so a gallery picture can be remixed like a new one. The existing SELECT style cycle in the Imagine editor is unchanged. Imagine's picture view reads its background from the pixel atlas, so its notes are one line of eight sprites under the picture.

## Slot layout

A `.sav` file is the whole 32 KiB of PRG-RAM, banks 0 to 3 in order, as emulators, flash carts and cartridge dumpers store it. A gallery is a run of fixed-size slots in one bank. Each slot is:

| Offset | Bytes | Field |
| --- | --- | --- |
| 0 | 1 | Commit byte: `$A5` once the slot is complete |
| 1 | 2 | Magic `T4` |
| 3 | 1 | Format version, 1 |
| 4 | 1 | Kind: 1 picture, 2 song, 3 story, 4 idea card, 5 typed fact ledger |
| 5 | 1 | Cartridge: 1 Imagine, 2 Pulse Deck, 3 Idea Forge, 4 Fact Ledger |
| 6 | 1 | Sequence number, wrapping |
| 7 | 2 | Payload length, little-endian |
| 9 | 2 | CRC-16, little-endian |
| 11 | n | Payload |

The CRC is CRC-16/CCITT-FALSE (polynomial `$1021`, initial `$FFFF`, no reflection, no final XOR; check value `$29B1` for `123456789`). It covers bytes 1 to 8 and the payload, so a wrong kind, cartridge, sequence or length also fails it. The 6502 computes it without a table: `x = (crc >> 8) ^ b; x ^= x >> 4; crc = (crc << 8) ^ (x << 12) ^ (x << 5) ^ x`.

A slot is **empty** when it has neither the commit byte nor the magic. It is **damaged** when it has the magic without the commit byte (a write was cut), or the commit byte with a wrong magic, version, kind, cartridge, a length above the gallery's maximum, or a CRC mismatch. Otherwise it is **valid**. The cartridge never loads a damaged slot. It reports it and keeps what is on screen or playing.

The newest valid slot is the one whose sequence number is ahead of every other in serial-number order: `a` is newer than `b` when `(a - b) mod 256` is 1 to 127. A save goes to the slot after the newest valid one, wrapping, so the gallery is a ring that overwrites the oldest entry and reuses damaged slots. Its sequence number is the newest plus one. The first save is slot 1 with sequence 1.

### Payloads

**Picture (kind 1, Imagine, 293 to 317 bytes).** Width 32, height 32, scale 4. Then the 16 background palette bytes as the PPU holds them, the 16 attribute bytes of the 4 by 4 attribute blocks under the picture (`$23D2`, `$23DA`, `$23E2`, `$23EA`, four each), the style seed (0 to 3), the caption length (0 to 24), 256 bytes of 2-bit pixels packed row-major with the first pixel in bits 7 and 6, and the caption in ASCII. The palette and attributes are read back from the PPU during vblank at the moment of saving, so the file records the colors that were on screen. A restored picture is drawn from them, not recomputed.

**Song (kind 2, Pulse Deck, 70 bytes).** Genre (0 to 3), frames per sixteenth step (5 to 12), then the 16-step lead, harmony, bass and drum lanes and the four bar chord roots exactly as they sit at `PD_MEL..PD_CHORD+3`. The cartridge refuses a song with an out-of-range genre or tempo even when its CRC is right.

**Story (kind 3, host format).** A token count (up to 255) followed by 9-bit token IDs packed least-significant bit first. `save export --tokenizer models/tok512.bin` decodes it to UTF-8 text with the stock tokenizer. No shipped cartridge writes stories yet. The format is fixed now so a text cartridge can add a gallery without a new host tool.

**Idea card (kind 4, Idea Forge, 15 to 31 bytes).** The seed (2 bytes, little-endian), the 12-byte card record exactly as the cartridge keeps it in its card table (genre, verb, setting, hero, adjective, twist, AI, critic mask, title word 1, title word 2, flags, revisions; see [idea-forge.md](idea-forge.md)), the length of the typed words (0 to 16) and the words in ASCII capitals and spaces. Every line of the card is rebuilt from these bytes, so a card reads the same after a power cycle and `save export --tokenizer models/tok512.bin` writes it as `slot-NN.txt`. The seed and words replay the whole run of ten cards on the cartridge or in `tokens4nes-cli idea-forge plan`.

**Typed fact (kind 5, Fact Ledger, 6 to 32 bytes).** A 6-byte header (`key`, `scope`, `fact_type`, `flags`, `source`, `value_len`) followed by up to 26 value bytes (`U8`, `U16_LE`, `MASK8`, or printable ASCII `TEXT_ASCII`). Built by [src/save/ledger.inc](../src/save/ledger.inc) on top of `gallery.inc` so 6502 code resolves supersession, clears, share snapshots, and compiles a CRC-checked `FL_CARD_V1` state card. `save export --cart fact-ledger` decodes each slot to `fact` JSON in `manifest.json` and `slot-NN.txt`, and `save import` rebuilds it with fresh CRCs. See [fact-ledger.md](fact-ledger.md).

## Where the gallery lives

**Measured payloads** (11-byte header included):

| Item | Bytes | In the 128-byte consumer slot (117 payload bytes) |
| --- | --- | --- |
| Imagine picture, empty caption | 304 | 0 |
| Imagine picture, 24-character caption | 328 | 0 |
| Pulse Deck song | 81 | 1 |
| Story of 84 tokens (full stock context) | 107 | 1 |
| Stroke-program picture, mean of 464 drawings ([E2](stroke-raster.md)) | 64 | 1 |
| Stroke-program picture, 64-point worst case (89 bytes) | 100 | 1 |

The 128-byte slot at `$6F80` already holds each cartridge's settings records and cannot hold one Imagine picture, so it is not used for galleries.

**KV cache cost.** The stock runtime keeps 84 positions at 340 bytes each in `$7000-$7FFF` of bank 0 and all of banks 1 to 3. One position holds one picture or four songs. A useful gallery of six pictures would take 2,040 bytes, six positions, 7% of the stock context. Shrinking the stock context silently is ruled out, so no gallery takes KV space on a cartridge that uses it.

**Decision: use banks the cartridge cannot reach.**

| Cartridge | Bank | Slots x stride | Capacity | Context cost |
| --- | --- | --- | --- | --- |
| Imagine | 1 (`$6000-$7F7F`) | 24 x 336 | 24 pictures | none: Imagine runs no language model and uses only bank 0 |
| Pulse Deck | 3 (`$6000-$7FFF`) | 64 x 128 | 64 songs | none: a jam job uses 2 prompt and 4 generated positions, all in bank 0. Bank 3 holds positions 60 to 83. The runtime limit is unchanged. |
| Idea Forge | 3 (`$6000-$6FFF`) | 64 x 64 | 64 cards | none: a title job stops at position 11, inside bank 0. Bank 3 holds positions 60 to 83. |
| Fact Ledger (`src/save/ledger.inc`) | 3 (`$6000-$6FFF`) | 64 x 64 | 64 typed facts | none on model-off cartridges or model-on cartridges capped at or below position 60 (or behind an asserted 65-position cap). |

Assembly-time assertions keep both choices honest: Pulse Deck fails to assemble if `PD_PROMPT_LEN + PD_MAX_GEN` exceeds 60, and the library fails if a gallery overruns its 8 KiB bank or a payload overruns its slot. A cartridge that needs its whole context should keep its saves in the 128-byte slot or not offer a gallery.

## Write safety

- **Between frames.** Imagine writes from its main loop, which has no NMI work, right after the vblank wait. Pulse Deck's NMI only records the chord. Its main thread services the request after the model job has stopped, waits for the next frame tick, then writes. A 70-byte song with its CRC takes well under one frame. A picture save spans a few frames with the screen unchanged.
- **Commit last.** The writer clears the commit byte, writes the header and payload while folding each byte into the CRC, stores the CRC, and only then writes `$A5`. It then reads the whole slot back and checks it again and reports a failure (`SAVE FAILED` or `FAILED`) if it does not pass. A reset or power loss at any point leaves the previous newest slot valid, and the cut slot reads as damaged.
- **Write protection.** On MMC1 the cartridge sets the PRG register's RAM-disable bit (bit 4 of `$E000`, MMC1B and later) whenever it is not using PRG-RAM: Imagine while it waits for vblank in the editor and the picture view, Pulse Deck whenever AUTO-JAM is off and no job runs. The gallery bank is mapped only inside a save or load and bank 0 is mapped back before returning. The Rust emulator models the disable bit: a disabled read returns open bus and a disabled write is dropped. A unit test checks both.
- **MMC5.** The typed fact ledger harness ([examples/fact_ledger/rom_mmc5.s](../examples/fact_ledger/rom_mmc5.s)) is the first EWROM gallery: it selects PRG-RAM bank 3 through `$5113`, unlocks writes with `$5102 = $02` and `$5103 = $01` only inside `sv_map_write`, keeps writes locked during `sv_map_read`, and writes `$00` to `$5102` and `$5103` in `sv_unmap` so stray writes are ignored while idle.

## Host tool

```sh
tokens4nes-cli save export game.sav out/ --rom build/pulse_deck_sxrom.nes
tokens4nes-cli save import out/ rebuilt.sav --base game.sav
tokens4nes-cli save check imagine
tokens4nes-cli save check pulse-deck
```

`save export` finds every gallery with a valid slot, or the one named by `--cart imagine|pulse-deck|idea-forge|fact-ledger`. It writes:

- `slot-NN.png`, the 128 by 128 picture with the saved palette and attributes in the emulator's NES palette, and `slot-NN-4x.png`, the same scaled 4x with nearest neighbor.
- `slot-NN.wav` for a song when `--rom` names the Pulse Deck ROM: 44.1 kHz, 16-bit mono with the NES-001 filter. The tool boots the ROM with the `.sav` in the Rust console, loads the slot with SELECT+B, and renders `--loops` passes (default 2) of the loop with the [APU synthesizer](apu-synth.md) from the register writes that playback made.
- `slot-NN.txt` for a story when `--tokenizer` is given, and for an idea card the card as the cartridge shows it.
- `manifest.json` with each non-empty slot's cartridge, slot number, bank offset, status (damaged slots carry the reason), kind, sequence, length, CRC, caption, seed, palette, attributes, the song lanes and the APU stream digest, and the source ROM's file name and SHA-256.

`save import` rebuilds a `.sav` from an export directory with fresh CRCs. Pictures are read back from `slot-NN.png`. Every 4 by 4 block must be one color from that block's palette, so a picture can be redrawn in an image editor with the saved colors. Songs come from the manifest's lane values. Slots that are not listed as valid keep their bytes from `--base`, or are zero without it. Importing an unchanged export over its own `.sav` reproduces it byte for byte.
Idea cards come from the manifest's `seed`, `words` and `card` values.

## Checks

`save check imagine` and `save check pulse-deck` drive the ROMs in the Rust console. CI runs the first in the `specialty` stage and the second in the `kit` stage. Each check:

- makes something with the controller and saves it, and checks the on-screen note and that PRG-RAM is disabled while idle,
- boots a new console with only the battery image, opens the saved item and compares it with the first session: every pixel of the picture against the exported PNG, or the restored song and the APU register stream against the in-session reload that the exported WAV is rendered from,
- loads a copy with one flipped payload bit (and, for Pulse Deck, a cut commit byte) and checks that the cartridge reports the damaged slot while the picture stays on screen or the groove keeps playing,
- checks the empty-gallery message.

`idea-forge check` (CI stage `idea-forge`) saves a chosen card on the SXROM cartridge, boots a new console with only the battery image, opens the gallery with B and compares every card row on screen with the host reference, and checks that a copy with one flipped payload bit is not shown.

MesenCE repeats the battery round trip independently through the generic driver. MesenCE writes the battery itself, and the Rust side reads it from MesenCE's save folder, checks the slot, and boots a second MesenCE session from it. For Imagine (`mesen-imagine`) the reopened picture's tiles, palette and attributes must equal the slot. For Pulse Deck (`mesen-kit`) the restored lanes and the register stream after a power cycle must equal the in-session reload and the Rust console's stream. A damaged copy must be refused in both. Unit tests cover the CRC check value, slot states, serial-number order, picture and song payloads, the PNG encoder and every PNG filter in the decoder, story packing and an export and import round trip.
