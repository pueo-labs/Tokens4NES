# Pip's Radio Booth

Type up to 24 characters, press Start and watch Pip speak. The cartridge predicts English phones from the letters in context. An original 2A03 synthesizer plays the phones while a matching tile change moves the radio's mouth. The face, aerial, headphones and microphone are original two-bit graphics.

The [separate spelling-family test](transfer.md#spelling-relatives-stay-together) compares two newly fitted pronunciation tables.

| Ready | Teeth and lip | Open vowel | Rounded vowel |
| --- | --- | --- | --- |
| [![Radio booth and controller keyboard](captures/voice-booth/booth.png)](captures/readme/4x/gallery/voice-booth/booth.png) | [![Radio showing the teeth and lip pose](captures/voice-booth/mouth-2.png)](captures/readme/4x/gallery/voice-booth/mouth-2.png) | [![Radio with open mouth](captures/voice-booth/mouth-3.png)](captures/readme/4x/gallery/voice-booth/mouth-3.png) | [![Radio with rounded mouth](captures/voice-booth/mouth-4.png)](captures/readme/4x/gallery/voice-booth/mouth-4.png) |

The [first pose](captures/readme/4x/gallery/voice-booth/mouth-1.png) and [fifth pose](captures/readme/4x/gallery/voice-booth/mouth-5.png) complete the captured sequence.

The D-pad moves one key in the indicated direction. A appends a character, B erases, and Select recalls a sample line. Start speaks the visible line. B cuts audio and closes the mouth while keeping the draft. Try MOON BEAM to see the closed lips of M move into a rounded vowel. [Normal-speed session with native audio](captures/voice-booth-session.mp4) and [audio-only WAV](captures/voice-booth-session.wav).

## What is learned

The Rust trainer reads a pinned CMUdict release. It accepts the primary lowercase ASCII spelling of up to 24 letters and strips stress from the dictionary phones. A dynamic-programming aligner assigns zero, one or two phones to each letter using authored alignment costs. Training counts determine the most common output for the center letter and the sound-related classes of its left and right spelling neighbors. Rare unseen contexts fall back to the learned letter-only table. The released synthesis code uses a fixed original electronic timbre. No recordings were used to fit this pronunciation model.

Each letter gets a 256-byte page for its first phone and a second page for its optional continuation. Two sets of 26 pages total **13,312 bytes** in the first 16 KiB MMC1 bank. The 6502 selects the page with the current letter and the offset with two context nibbles. It expends no matrix multiplies on this task. Spaces and punctuation delimit words and insert a short pause.

| Held-out pronunciation measure | Letter-only control | Context model |
| --- | ---: | ---: |
| Entire word phone sequence correct | 284 / 11,637 | 2,826 / 11,637 |
| Edits against 73,399 target phones | 31,215 | 15,427 |
| Phone error rate | 42.53% | 21.02% |

The split is deterministic by spelling, with 105,832 training words. Related spellings can land on different sides. These figures cover one selected pronunciation per word, before sound rendering. Most held-out words still have at least one error. QUIET NOW is an instructive miss in the native recording: the model ends NOW with OW. English pronunciation here requires AW. Dictionary accuracy does not establish that someone can understand the audio without seeing the caption. [Frozen training and scoring receipt](voice-study.json).

On this split the [paired 95% interval](harness-and-evals.md#evaluation-boundaries) for the reduction in phone errors is 21.01 to 22.02 percentage points. Four-letter prefix groups approximate spelling families.

## Build and reproduce

From the repository root with Cargo, curl, ca65 and ld65:

```sh
work=$(mktemp -d)
curl -fsSL --max-filesize 3618488 https://raw.githubusercontent.com/cmusphinx/cmudict/74790861f652b15e4ac49015a90074ad62a27690/cmudict.dict -o "$work/dict"
cli() { cargo run --quiet --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- "$@"; }
cli voice-study "$work/dict"
cli build --target voice-booth --voice-dictionary "$work/dict" --out-dir build
cli console-bench voice "$work/dict" "$work/gallery"
cli mesen-booth "$work/dict" --mesen /path/to/Mesen
```

Open `build/voice_booth_sxrom.nes`. The builder verifies the exact dictionary size and digest before training. The pad bench plays three sample lines and types three new inputs, including an unfamiliar hyphenated spelling and a 24-character line. At each event it checks the model phone, physical mouth tile IDs and the actual APU channel-enable write. End and cancel must return the mouth to rest. A deliberately wrong phone fails. In MesenCE an independent replay reads each mouth tile and rejects a deliberately wrong pose. [Native phones, mouth poses, APU digests and ROM identity](voice-booth-replay.json).

The MP4 and WAV come from Nestopia running ROM SHA-256 `4998ef4d2ef80a33781c080c2186ffdec314a045c4251e77d4d42d2adc0d5457` at NTSC speed. The session recalls the three lines in order with the controller. The video samples every fourth frame. The screenshots come from the Rust emulator's frame-by-frame tests. [Acoustic options, visual design and hardware budgets](voice-and-pixel-research.md).

CMUdict is a separate input from Carnegie Mellon University. Its terms are included with this experiment. Retain the notice and applicable conditions when redistributing model products. [Pinned dictionary](https://github.com/cmusphinx/cmudict/tree/74790861f652b15e4ac49015a90074ad62a27690) and [license notice](../test/voice/CMUdict-LICENSE).
