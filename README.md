# Tokens4NES

**Machine learning that runs on the NES itself: language, text-to-graphics, text-to-speech and decision models in 100% 6502 assembly on period cartridge hardware, with Rust tools that build the models and prove every token.**

[![CI](https://github.com/pueo-labs/Tokens4NES/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/pueo-labs/Tokens4NES/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/pueo-labs/Tokens4NES)](https://github.com/pueo-labs/Tokens4NES/releases/latest)
[![License: Apache 2.0](https://img.shields.io/github/license/pueo-labs/Tokens4NES)](LICENSE)

Tokens4NES is a reference platform for putting models on a stock NTSC NES cartridge. The console's own 1.79 MHz 6502 runs the game and every model step; the cartridge carries the program, weights and mapper memory, and nothing is computed off the console during play. It provides on-cart runtimes, models fitted to the console, a Rust model maker, evals and design guides. Twenty-one titles in 29 cartridge builds put those patterns to work, and each one keeps an authored path that plays without the model. The open-weight `stories260K` transformer runs unmodified as the parity reference.

| Midnight Signal | Nib on Midnight Desk | Imagine |
| :---: | :---: | :---: |
| [![Midnight Signal title: a gold lighthouse beam over a blue coastline](docs/captures/readme/midnight-signal.png)](docs/captures/readme/4x/midnight-signal.png) | [![Nib sketching under Midnight Desk while the model thinks, layer 1 of 5](docs/captures/readme/nib-midnight-desk.png)](docs/captures/readme/4x/nib-midnight-desk.png) | [![Imagine's drawing for the typed prompt CAT](docs/captures/studio/cat.png)](docs/captures/readme/4x/studio/cat.png) |
| **Pulse Deck** | **Second Shift** | **Tin Roof Rally** |
| [![Pulse Deck, a 2A03 dance groovebox with save and load chords](docs/captures/readme/pulse-deck.png)](docs/captures/readme/4x/pulse-deck.png) | [![Second Shift's dance floor and sequencer](docs/captures/readme/second-shift.png)](docs/captures/readme/4x/second-shift.png) | [![Doubles rally on a rooftop court at sunset](docs/captures/readme/tin-roof-rally.png)](docs/captures/readme/4x/tin-roof-rally.png) |
| **TURTLE** | **Low Water Village** | **Idea Forge** |
| [![Moonlit pond where the turtle ponders while the narrator thinks](docs/captures/readme/turtle.png)](docs/captures/readme/4x/turtle.png) | [![Waterfront homes and a ferry landing](docs/captures/readme/low-water.png)](docs/captures/readme/4x/low-water.png) | [![Idea card FAIR RALLY, a race through an old mine, while Nib drafts the next title](docs/captures/readme/idea-forge.png)](docs/captures/readme/4x/idea-forge.png) |

Click any screenshot for a crisp 1024x960 view. Native 256x240 frames from the current cartridges in the Rust NES emulator, each with its game's own palette. `cargo t4n captures readme` regenerates them and [their manifest](docs/captures/readme/manifest.json) records the controller script, frame and ROM SHA-256 of each; CI fails if a committed frame no longer matches. More in the [capture gallery](docs/captures.md).

<details>
<summary>How did the NES draw the cat?</summary>

The model turns controller text into a sketch. The NES finds the silhouette, adds fill, scales the subject and packs the result into background tiles. Try STRIPED CAT or FROG OVER CAR in [Imagine Studio](docs/studio.md). Unfamiliar subjects still give mixed results.

| Original decoder | Layered decoder |
| --- | --- |
| [![Original CAT with an uneven outline](docs/captures/imagine/cat.png)](docs/captures/readme/4x/imagine/cat.png) | [![Layered CAT with two ears and long whiskers](docs/captures/studio/cat.png)](docs/captures/readme/4x/studio/cat.png) |

</details>

## Highlights

- **Runtimes on the console.** A reusable 6502 inference runtime with banked weights, KV cache, cancel and progress, plus drop-in text, picture and speech components for MMC1 and MMC5 boards. [Kit guide](docs/kit-guide.md)
- **Models built for the console.** Open models as they are, students trained from local or public text on the same kernels, a text-to-picture decoder, a pronunciation model for the 2A03, an Idea Forge title model and small decision policies. [Overview](docs/overview.md#the-platform)
- **Every token proven.** Kernel, layer and token parity against a host integer reference, float-to-integer fidelity, controller replays and an independent second emulator. [Verification](docs/verification.md)
- **A model maker.** Rust tools check a candidate against the board's banks, RAM and context, then train, resume, quantize to the kernels' exact integer arithmetic and pack. [Model refinement](docs/model-refinement.md)
- **Meet [Nib](docs/wait-companion.md), the Viking scribe.** Named for the tip of a pen, he reads, sketches and checks the cartridge's work in Midnight Desk, Imagine and Idea Forge. His gestures follow real progress while the controller stays live.
- **Saves that leave the cartridge.** Pictures, songs and idea cards kept in battery RAM export to PNG, WAV and JSON. [Save gallery](docs/save-format.md)
- **Tools for makers.** A game maker and agent skill, a one-command flash-cart playtest kit and a cycle-driven APU renderer. [Tools](#documentation)

## Quickstart

You need Rust (stable, with `cargo`), Git and an NES emulator to play, such as [MesenCE](https://github.com/nesdev-org/MesenCE). No Nintendo ROMs, firmware or assets are used. The first build of the [pinned cc65 tools](https://github.com/cc65/cc65/tree/02647328e9d19ca765c3b209f619b0320335f2f0) needs GNU Make and a C compiler. A prefix that already passes `cargo t4n ci cc65-path` needs neither.

### Windows PowerShell

Use Git for Windows and stable Rust with the MSVC linker. For cc65, use MSYS2 with GNU Make and UCRT64 GCC. These commands assume MSYS2 is in `C:\msys64`. The Bell Below trains its tiny question model locally and needs no checkpoint download.

```powershell
git clone https://github.com/pueo-labs/Tokens4NES.git
Set-Location Tokens4NES
$env:MSYSTEM = "UCRT64"
$env:Path = "C:\msys64\ucrt64\bin;C:\msys64\usr\bin;$env:Path"
cargo t4n ci cc65
$env:Path = "$HOME\.local\cc65\bin;$env:Path"
cargo t4n ci cc65-path
cargo t4n doctor
cargo t4n audit
cargo t4n bell-below build/bell-below
```

Open `build/bell-below/BellBelow.nes` in an emulator. The command also replays both endings. For the stock story model, run `cargo t4n ci models` and then `cargo t4n playtest-kit build/playtest-kit`. Leave the empty `.tokens4nes-publish.lock` in each output directory so concurrent writers coordinate on the same file.

### Linux and macOS

Use GNU Make with GCC or Clang. On macOS the command line developer tools provide the compiler. The pinned MesenCE download and independent CI replays require Linux x64. The audio reference uses a Linux preload library. On other hosts use `cargo t4n ci local --no-mesen` to omit the emulator stages, including its download. To check the host CLI alone, use `cargo test --locked --manifest-path tools/tokens4nes-cli/Cargo.toml`.

```bash
git clone https://github.com/pueo-labs/Tokens4NES.git && cd Tokens4NES

# Build ca65, ld65 and sim65 from the pinned cc65 commit into ~/.local/cc65
cargo t4n ci cc65
export PATH="$HOME/.local/cc65/bin:$PATH"

# Fetch stories260K.bin and tok512.bin (MIT, karpathy/tinyllamas) with size and SHA-256 checks
cargo t4n ci models
cargo t4n doctor --model models/stories260K.bin --tokenizer models/tok512.bin

# Build one cartridge and open build/out/midnight_signal_sxrom.nes in your emulator
cargo t4n build --target midnight-sxrom \
  --model models/stories260K.bin --tokenizer models/tok512.bin --out-dir build/out

# Or build all 29 cartridges with a manifest for a flash cart
cargo t4n playtest-kit build/playtest-kit

# Run the CI sequence locally (add --mesen <path> to include the MesenCE job)
cargo t4n ci local --no-mesen
```

`cargo t4n` is a repository alias for the release CLI ([.cargo/config.toml](.cargo/config.toml)). The model files come from [karpathy/tinyllamas](https://huggingface.co/karpathy/tinyllamas/tree/main/stories260K) and are never redistributed here. [Playtest guide](docs/playtest-guide.md) for controls and what to try on each cartridge.

## Cartridges

| Game | Build target | The model's job | More |
| --- | --- | --- | --- |
| Midnight Signal | `midnight-sxrom`, `midnight-mmc5`, `midnight-ja` | Investigate a false all-clear before the ferry reaches a wreck. [How to play](docs/player-notes.md) | [Playthroughs](docs/captures.md#station-witness-and-continuous-dance-floor) |
| Imagine | `imagine` | Builds a sketch, fills the silhouette and packs a typed scene into tiles | [Draw in layers](docs/studio.md) and [play hide-and-seek](docs/imagine.md#pip-and-dot) |
| Pip's Radio Booth | `voice-booth` | Speaks a typed line through the 2A03 with a moving mouth | [Voice booth](docs/voice-booth.md) |
| Pulse Deck and Second Shift | `pulse-deck`, `second-shift` | Edits the harmony of a live dance loop | [Music replay](docs/music-replay.md) |
| Tin Roof Rally | `tin-roof` | Plays your doubles partner | [Tin Roof Rally](docs/tin-roof-rally.md) |
| Low Water Village | `low-water`, `low-water-mmc5` | Remembers your gate and lamp choices for an optional inn rumor | [Play Night Run](docs/low-water.md) |
| Idea Forge | `idea-forge`, `idea-forge-mmc5` | Drafts a title for each of ten game idea cards that authored blocks and six critics build | [Idea Forge](docs/idea-forge.md) |
| Midnight Desk | `signal-chat`, `signal-chat-mmc5` | Answers as a radio host while Nib shows each step | [Wait companion](docs/wait-companion.md) |
| Harbor Signal and Dusk Field Notes | `game-speech`, `game-image` | Speech and picture components linked into independent games | [Game components](docs/game-components.md) |
| Notice Board, Museum, Comet Dispatch and more | `notice-board`, `museum`, `comet-dispatch`, ... | Kit reference games; Notice Board is the editable starter | [Kit guide](docs/kit-guide.md) |
| Stock terminal and Agent Studio | `stock-sxrom`, `stock-mmc5`, `pi-harness` | Types a prompt on the controller and runs `stories260K` | [Postcards and Studio](docs/captures.md#stock-postcards-and-studio-lookup) |

[Saga Chat](docs/saga-chat.md) is a separate, model-off interface preview. Try the controller keyboard, switch between Nib and Mara and ask the cartridge to double its last calculation.

Every build target, with TURTLE, Low Water, Prompt Painter, Signal Voice, Intermission Club and Nowhere AM: [platform overview](docs/overview.md#every-cartridge-build).

For a faster first reply in Midnight Desk or Low Water, try a [fixed prompt build](docs/architecture.md#fixed-prompt-builds).

## How it works

The Rust converter quantizes a checkpoint into 16 KiB PRG banks under the integer rules in [docs/math.md](docs/math.md). On the cartridge, ca65 kernels run the transformer with quarter-square multiplication on MMC1 (SXROM) or the MMC5 multiplier on EWROM, keep the KV cache in 32 KiB of PRG-RAM, and hand tokens to the game between frames while the NMI keeps display, audio and input on time. Games give the model a bounded job and validate every action before it changes game state. [Architecture](docs/architecture.md), [cycle cost model](docs/cost-model.md) and [kit guide](docs/kit-guide.md).

## Verification

The cartridge must match a host integer reference bit for bit, and that reference must stay close to the float model by a published margin. Results below are from the Rust NES 2.0 emulator and `sim65`; MesenCE 2.2.1 replays the stock and game suites independently. No physical console run is claimed yet ([#3](https://github.com/pueo-labs/Tokens4NES/issues/3)).

| Tier | What must match | Current result |
| --- | --- | --- |
| T0 kernel | Each 6502 kernel against the integer reference under `sim65 -c` | PASS, bit exact; quarter-square matvec 64.45 cycles per MAC |
| T1 layer | Per-layer activations of the built ROMs | PASS, 285/285 layers on SXROM and MMC5 |
| T2 token | Generated token IDs and running CRC-16 | PASS, 40/40 tokens per mapper; 19.20 s/token SXROM, 14.08 s/token MMC5 (mean, T2 exact) |
| T3 fidelity | Integer reference against the float model | PASS, 97.92% top-1 (235/240), mean KL 0.003737 nats, 0 saturations |

[Verification receipts](docs/verification.md), [harness and evals](docs/harness-and-evals.md), [parity](ROADMAP.md#the-parity-ladder) and [evidence of value](ROADMAP.md#the-value-ladder).

## Project status

- **Works today, in emulation:** 29 cartridge builds on MMC1 and MMC5 with T0 to T3 parity, independent MesenCE replays, battery saves with host export, Nib the wait companion, Idea Forge phase 1, a trained picture decoder, a pronunciation model, decision policies and students trained from local or public text.
- **Next:** console-native graphics with fast and quality modes ([#77](https://github.com/pueo-labs/Tokens4NES/issues/77)), language models shaped for the console ([#78](https://github.com/pueo-labs/Tokens4NES/issues/78)), Idea Forge phase 2, which builds one of its cards into a game ([#82](https://github.com/pueo-labs/Tokens4NES/issues/82)), and reproducible evaluation reports ([#151](https://github.com/pueo-labs/Tokens4NES/issues/151)).
- **Deferred:** custom models that need GPU-scale training ([issues labeled `later`](https://github.com/pueo-labs/Tokens4NES/issues?q=is%3Aissue+is%3Aopen+label%3Alater)), speedrun and route tools applied to games a user supplies (phase 1 groundwork exists, [#83](https://github.com/pueo-labs/Tokens4NES/issues/83)), and the physical NTSC board proof ([#3](https://github.com/pueo-labs/Tokens4NES/issues/3)).

The [roadmap](ROADMAP.md#project-status) has the detail.

## Documentation

| Group | Start here |
| --- | --- |
| Getting started | [Overview](docs/overview.md), [playtest guide](docs/playtest-guide.md), [capture gallery](docs/captures.md) |
| Platform and runtimes | [Architecture](docs/architecture.md), [math](docs/math.md), [cost model](docs/cost-model.md), [kit guide](docs/kit-guide.md), [wait companion](docs/wait-companion.md), [APU synthesizer](docs/apu-synth.md) |
| Models and evals | [Verification](docs/verification.md), [harness and evals](docs/harness-and-evals.md), [unseen drawings and spelling families](docs/transfer.md), [console bench](docs/console-bench.md), [students](docs/nes-student.md), [refinement](docs/model-refinement.md), [Imagine](docs/imagine.md), [voice booth](docs/voice-booth.md) |
| Games and kit | [Game design with a model](docs/model-game-design.md), [game components](docs/game-components.md), [music replay](docs/music-replay.md), [Tin Roof Rally](docs/tin-roof-rally.md), [Idea Forge](docs/idea-forge.md) |
| Tools | [Save export](docs/save-format.md), [playtest kit](docs/playtest-guide.md#build-the-full-set), [game maker and skill](docs/kit-guide.md#6-agentic-nes-game-maker-tokens4nes-cli-game-maker--skill), [controller sessions](docs/kit-guide.md#play-through-a-local-controller-session), and groundwork for a later stage: [speedrun and route tools](docs/speedrun-toolset.md) |
| Research | [Research](docs/research.md), [prior art](docs/prior-art.md), [research briefs](docs/research-briefs/README.md), [graphics ceiling](docs/graphics-ceiling.md), [native tile study](docs/native-tile-study.md) |
| Project | [Roadmap](ROADMAP.md), [principles](PRINCIPLES.md), [contributing](CONTRIBUTING.md), [release policy](docs/homebrew-release-policy.md) |

Every page, with a one-line summary: [docs/README.md](docs/README.md). The companion SNES project has its own native implementation: [Tokens4SNES](https://github.com/pueo-labs/tokens4snes).

## Contributing

Changes follow the rules in [AGENTS.md](AGENTS.md): 6502 assembly on the cartridge, Rust on the host, period hardware only, no committed ROMs or weights, and a parity tier beside every speed number. [CONTRIBUTING.md](CONTRIBUTING.md) explains how to run the same checks as CI.

## License

Apache 2.0 ([LICENSE](LICENSE)). The upstream model files (`stories260K.bin`, `tok512.bin`) are separate MIT-licensed inputs and are not redistributed here.

> **Independent homebrew, made with love for the NES.** NES and Famicom describe compatibility only; Tokens4NES is not affiliated with or endorsed by Nintendo. Build locally from source and verified inputs; no Nintendo ROMs, firmware, logos or assets are needed. [Homebrew and release policy](docs/homebrew-release-policy.md).
