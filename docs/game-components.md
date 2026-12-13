# Choose a model for a cartridge game

In *Harbor Signal*, transmitting a call speaks a line and lights a beacon. In *Dusk Field Notes*, developing a sighting adds a generated picture to a field book. Both are playable SXROM cartridges. Each links the inference code and weights it needs, and implements its own controller handling, scene and completion rules.

| Harbor Signal | Dusk Field Notes |
| --- | --- |
| [![Harbor Signal after delivering the lantern call](captures/game-components/harbor-signal.png)](captures/readme/4x/gallery/game-components/harbor-signal.png) | [![Dusk Field Notes showing the developed alley cat print](captures/game-components/field-cat.png)](captures/readme/4x/gallery/game-components/field-cat.png) |
| [![Delivered fog horn call on the harbor radio](captures/game-components/fog-horn.png)](captures/readme/4x/gallery/game-components/fog-horn.png) | [![Twilight sky print after collecting the second sighting](captures/game-components/field-pair.png)](captures/readme/4x/gallery/game-components/field-pair.png) |

## What to budget

| Game need | Runtime output and measured fit | Start here |
| --- | --- | --- |
| Speak a name or radio call | The 13,312-byte English pronunciation model fits one 16 KiB bank. Its reader streams phone and pause events. Harbor uses the two pulse channels and noise for speech and mutes the APU on completion or cancellation. | [Build and call the reader](game-speech-component.md) and [ROM, model and APU receipts](game-speech-replay.json). |
| Draw a subject from a short caption | The 132,612-byte pixel decoder spans nine 16 KiB banks and uses 4 KiB of cartridge RAM for accumulation and pictures. It produces a 32 by 32, four-level canvas and ink selections. Field Notes doubles each pixel to make a 64 by 64 print. | [Build and call the decoder](game-image-component.md) and [ROM, model and pixel receipts](game-image-replay.json). |
| Choose a move from a small legal set | Tin Roof Rally's 12-byte decision policy chooses a lane for the doubles partner. The rules control the ball, movement, scoring and legal actions. | [Court, match results and comparison with the authored partner](tin-roof-rally.md). |
| Generate a short passage | The stock transformer emits vocabulary tokens. The game can spend the generation interval on a playable scene and allow the player to leave. | [Kit ABI and ownership](kit-guide.md) and [the pond's playable wait](captures.md#call-the-pond-firefly). |

The assembled games use 28,362 linked PRG bytes for Harbor and 148,442 for Field Notes, including each model, both copies of fixed code and the vectors. Both deliver a 512 KiB SXROM image. The remaining padded space is available according to the mapper layout. [Harbor linker receipt](game-speech-replay.json) and [Field Notes linker receipt](game-image-replay.json).

Harbor accepts A or Start to transmit, Select to change calls and B to cut the radio. Its longer call dispatches 30 phone and boundary events. A game can send its own uppercase text through the reader and choose its own voice and timing. The learned model's held-out phone error rate is 21.02%, compared with 42.53% for a fitted letter-only control. That measures pronunciation before synthesis. [Pronunciation study](voice-study.json) and [audio samples from the same speech system](voice-booth.md).

Field Notes uses Left or Right to select a site, A to develop and B to cancel. The two game-provided captions are CAT and SUN AND MOON. The camera frame and captions belong to the game. The decoder generates the picture inside the frame from the caption and style. The standalone Imagine cartridge also accepts typed prompts. Its held-out silhouette score still trails its fixed-shape control, and the gallery shows successes and misses. [Imagine gallery and quality study](imagine.md).

## Integrate and measure

1. Choose the game's required output and reserve its mapper banks, scratch RAM and APU or PPU time before adding the model. The examples give exact locations and entry points. [Speech contract](game-speech-component.md) and [image contract](game-image-component.md).
2. Build the selected game with the corresponding verified dictionary or decoder. Run the matching console bench to compare the visible result with the host model and capture the game's own screen. The JSON records the ROM hash, linked payload, model identity and controller replay frames. [Console bench commands](console-bench.md).
3. Check whether the model helps on the target content. For a playfield that depends on readable lettering or a thin court line, a learned tile vocabulary can discard those features even when it sees the original drawing. For a speaking character, listen to an audio-only sample alongside the phone-error measurements. [Native tile reconstruction study](native-tile-study.md), [speech and image model design](on-device-model-design.md) and [recorded audio](voice-booth.md).
