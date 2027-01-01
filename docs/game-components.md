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

## Pattern catalog

Every cartridge in this repository uses one of the patterns below. Each row names what the model decides, what stays live on screen during the wait, what plays with the model off, and where its guide and verification receipt live.

| Approach | Cartridge | What the model decides | What the player sees during the wait | Model-off path | Guide and receipt |
| --- | --- | --- | --- | --- | --- |
| Open checkpoint generating text | Stock terminal, Agent Studio, Midnight Signal, Low Water Village, TURTLE, Nowhere AM, Intermission Club | Bounded vocabulary tokens (`stories260K` or a trained student) for narration, clues, rumors, journal thoughts or callbacks | Live NMI audio, input and cancel (`B`); TURTLE offers Reed Hop and a firefly; Midnight Signal, Low Water and Club keep scenes interactive | Authored dialogue, clues, endings, radio lines and journal thoughts; Stock terminal still edits and checks presets | [Overview](overview.md#every-cartridge-build), [Midnight Signal](player-notes.md), [Low Water](low-water.md), [eval receipts](eval-receipts.json), [verification](verification.md) |
| Character with a resident persona prefix | Midnight Desk (`signal-chat`, `signal-chat-mmc5`) | Replies conditioned on a three-position resident persona prefix kept in the KV cache | Nib sketches and reacts to real layer progress while `B` cancels cleanly | Authored radio host lines for each quick reply and unsupported request | [Wait companion](wait-companion.md), [Midnight Desk receipt](companion-chat.json), [verification](verification.md#wave-41-reference-games) |
| Constrained scoring of legal actions | Second Shift, Pulse Deck, Notice Board, Museum, Comet Dispatch | Scores a small legal set of actions or harmony edits in the fixed bank; 6502 rules validate every change before applying it | Sequencer groove continues uninterrupted on Pulse Deck and Second Shift; kit games keep 60 Hz play and cancellation live | Rules-only 16-bar arrangement in Second Shift, rules/pin/undo in Pulse Deck, authored mystery and orbital routing in kit games | [Music replay](music-replay.md), [kit guide](kit-guide.md), [verification](verification.md#wave-40-decoding-and-action-scoring) |
| Text to picture decoder | Imagine, Imagine Studio, Dusk Field Notes, Prompt Painter | Turns a short typed or game caption into a silhouette, fill and 2bpp tile composition (or modulates a deterministic scene grammar in Prompt Painter) | Nib shows layered drawing steps in Imagine Studio; `B` cancels cleanly without corrupting the frame | Fixed-shape and retrieval controls in Imagine, authored sightings in Dusk Field Notes, grammar-only scenes in Prompt Painter | [Imagine](imagine.md), [Imagine Studio](studio.md), [image component](game-image-component.md), [Studio receipt](studio-pixels.json), [Field Notes receipt](game-image-replay.json) |
| Letters to phones | Pip's Radio Booth, Harbor Signal, Signal Voice | Predicts 2A03 phone and pause events from uppercase text (or serializes generated text through the 2A03 formant synth in Signal Voice) | Moving portrait mouth in Pip's Radio Booth; beacon light in Harbor Signal; `B` mutes the APU immediately | Fitted letter-only control in the pronunciation study; authored radio chime and text calls on cart | [Voice booth](voice-booth.md), [speech component](game-speech-component.md), [Voice Booth receipt](voice-booth-replay.json), [Harbor receipt](game-speech-replay.json) |
| Small decision policy | Tin Roof Rally | 12-byte integer policy picks the doubles partner's lane from court state | Runs inside the 60 Hz frame with no wait screen; ball, physics and scoring stay in 6502 rules | Authored partner rules on the same court, serves and wind | [Tin Roof Rally](tin-roof-rally.md), [verification](verification.md#model-foundry-console-bench-and-native-specialty-cartridges) |
| Generate and test with critics plus a title model | Idea Forge (`idea-forge`, `idea-forge-mmc5`) | Drafts a title for each of ten game idea cards assembled by authored blocks and checked by six deterministic critics | Nib drafts the next title while the current card stays readable and browsable | Authored block-and-critic cards with immediate browsing and battery gallery saves | [Idea Forge](idea-forge.md), [Idea Forge cart receipt](idea-forge-cart.json), [Idea Forge eval receipt](idea-forge.json) |
| Precomputed prefixes | Fixed prompt builds (Midnight Desk, Low Water) | Reuses baked KV states from ROM so the first generated token skips live prompt prefill | Shorter wait before first visible fragment, with the same NMI feedback and `B` cancel | Same authored paths as the live-prefill builds | [Fixed prompt builds](architecture.md#fixed-prompt-builds), [roadmap Wave 91](roadmap-history.md#delivery-order-after-wave-88) |
| Host-side search (not on the cartridge) | Speedrun and route tools | Host-side Rust savestate search and replay planner; nothing runs on the cartridge | Runs offline on the host and emits deterministic controller movies checked in both emulators | Manual controller play and published portable controller traces | [Speedrun toolset](speedrun-toolset.md), [movie format](movie-format.md) |

### Not shown yet

These are current gaps in the catalog, not committed plans:

- **Embedding similarity as play:** comparing player text or game items by nearest-neighbor vector distance on the cartridge.
- **On-cartridge planning or search:** multi-step tree or beam search executed by the 6502 during play (current search tools run on the host only).

### Out of scope

- **Learning during play:** cartridges do not train or update weights on the console ([PRINCIPLES.md](../PRINCIPLES.md)).

## Integrate and measure

If you want to start with a small model-off controller utility before adding any weights, see the [authored utility starter](utility-starter.md). To preview and budget a native NES tile scene before linking it, see the [scene composer](scene-composer.md).

1. Choose the game's required output and reserve its mapper banks, scratch RAM and APU or PPU time before adding the model. The examples give exact locations and entry points. [Speech contract](game-speech-component.md) and [image contract](game-image-component.md).
2. Build the selected game with the corresponding verified dictionary or decoder. Run the matching console bench to compare the visible result with the host model and capture the game's own screen. The JSON records the ROM hash, linked payload, model identity and controller replay frames. [Console bench commands](console-bench.md).
3. Check whether the model helps on the target content. For a playfield that depends on readable lettering or a thin court line, a learned tile vocabulary can discard those features even when it sees the original drawing. For a speaking character, listen to an audio-only sample alongside the phone-error measurements. [Native tile reconstruction study](native-tile-study.md), [speech and image model design](on-device-model-design.md) and [recorded audio](voice-booth.md).
