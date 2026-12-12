# Tokens4NES

**A reference platform for running machine learning on the NES itself. It provides runtimes, custom models, a model maker, evals and tested approaches for putting language, text-to-graphics, text-to-speech and decision models on the console's own 6502. Example games explore what those patterns make possible.**

Tokens4NES shows how to build, fit, verify and integrate models for a stock NTSC NES cartridge. The console CPU runs the game and every model step. The cartridge carries the program, weights and mapper memory. Nothing is computed off the console during play. Everything on the cartridge is 6502 assembly, checked step by step against a host reference.

### The platform
- **Runtimes on the console.** A reusable 6502 inference runtime with banked weights, KV cache, cancel and progress. Drop-in components cover text generation, picture decoding and speech, on MMC1 and MMC5 boards.
- **Models built for the console:**
  - **Language.** Existing open models can run as they are. Today that is the open-weight `stories260K` transformer, which also serves as the parity reference. Generalizing the kernels will admit other small open models. Alongside them, models designed for this hardware and its games are expected to fit the console and its jobs better, and evals have to show it. Students trained from local or public text already run on the same kernels. Custom shapes and tokenizers are next ([#78](https://github.com/pueo-labs/Tokens4NES/issues/78)).
  - **Text to console graphics.** What you type on the controller keyboard becomes NES graphics drawn by the 6502. The output is tile patterns, tile maps and palette regions under the hardware limits, not a general-purpose image. Today a decoder predicts a 32 by 32 picture and draws it with native tiles. The next step predicts those native structures directly, with a fast mode (best picture in about 10 seconds) and a quality mode (about 5 minutes) ([#77](https://github.com/pueo-labs/Tokens4NES/issues/77)).
  - **Text to speech.** A pronunciation model speaks typed lines through the 2A03 sound chip.
  - **Decisions.** Small learned policies choose moves, partners and musical edits.
- **A model maker for the console.** Rust tools build models optimized for one specific cartridge board. They check a candidate against its PRG banks, RAM and context budget before training. Then they train and resume runs, quantize to the exact integer arithmetic of the 6502 kernels, including packed low-bit heads, and pack the result into banks. [Model maker plan](https://github.com/pueo-labs/Tokens4NES/issues/56) and [refinement study](docs/model-refinement.md).
- **Evals and verification.** Kernel, layer and token parity against an integer reference, float-to-integer fidelity and held-out quality against stock or fixed controls. The suite also covers controller replays, fuzzed play routes, vblank budgets and an independent second emulator. Every candidate must pass before it ships. [Verification](docs/verification.md) and [evals](docs/harness-and-evals.md).
- **Approaches, tools and a skill.** Design guides for giving a model a useful job inside a game, a Rust game maker that scaffolds and checks cartridge projects, and an [agent skill](skills/tokens4nes-game-maker/SKILL.md) that drives it. [Designing games with a model on the console](docs/model-game-design.md) and [kit guide](docs/kit-guide.md).
- **Speedrun and route tools.** Rust tools that take a ROM you bring, find its variables and lag frames, search with exact savestates (beam search and Go-Explore) until the game is complete by its own rules, and record tool-assisted movies that replay bit for bit and are cross-checked in MesenCE. Phase 1 beats this repository's challenge cartridges from a cold start; route optimization for speed comes later. An [agent skill](skills/tokens4nes-speedrun/SKILL.md) drives them. [Speedrun toolset](docs/speedrun-toolset.md) and [movie format](docs/movie-format.md).

### The example games
Twenty-one titles in 28 cartridge builds test those patterns in play. They include a two-act radio mystery in English and Japanese, a groovebox where the model edits the harmony live, villages and ponds that remember you, an action game, a picture painter, a comedy club, an agent studio and the stock terminal. Each aims to be a good game on its own. The games keep an authored path that works when the model is off.

Emulator play is verified on the supported mapper profiles. The physical NTSC board test remains open. [Hardware scope and test procedure](https://github.com/pueo-labs/Tokens4NES/issues/3) and [hardware playtest guide](docs/playtest-guide.md).

> **Independent homebrew, made with love for the NES.** NES and Famicom describe compatibility only; Tokens4NES is not affiliated with or endorsed by Nintendo. Build locally from source and verified inputs; no Nintendo ROMs, firmware, logos, or assets are needed. [Homebrew and release policy](docs/homebrew-release-policy.md).

| Midnight Signal | TURTLE |
| :---: | :---: |
| ![Gold lighthouse beam above a blue coastline](docs/captures/game-art/midnight_signal_sxrom.png) | ![Moonlit pond, turtle and visiting firefly](docs/captures/game-art/turtle_sxrom.png) |
| Low Water Village | Second Shift |
| ![Waterfront homes and a ferry landing](docs/captures/game-art/low_water_sxrom.png) | ![Second Shift's dance floor and sequencer](docs/captures/game-art/second_shift_sxrom.png) |

Native 256x240 frames from the assembled cartridges in the Rust NES emulator. Each game has its own palette. The stock terminal keeps its green and amber phosphor display. [Current game gallery, controller frames and ROM hashes](docs/captures.md#cartridge-color-gallery).

## Choose a cartridge

| Build target | What you can do | See it running |
| --- | --- | --- |
| `game-speech` | Transmit radio calls from a fishing boat and light the harbor beacon. | [Harbor Signal and its reusable speech reader](docs/game-speech-component.md) |
| `game-image` | Take a field glass to two sites and develop both prints for your field book. | [Dusk Field Notes and its reusable picture decoder](docs/game-image-component.md) |
| `voice-booth` | Type a line for Pip, an animated radio with a locally trained pronunciation model. | [Portrait, sample audio and controls](docs/voice-booth.md) |
| `imagine` | Type a short description, draw on the NES, remix the picture and keep up to 24 in a battery-backed gallery. Includes a custom drawing-model trainer. | [Keyboard, full gallery and quality measurements](docs/imagine.md) |
| `tin-roof` | Play doubles to five points with a learned partner or a rules-based partner. | [Court, match and controller guide](docs/tin-roof-rally.md) |
| `idea-forge` | Press START or type a few words and get ten game idea cards. Authored blocks are checked by six critics and revised, and a small model trained in this repo drafts each title on the console. Keep favorites in a battery gallery. | [Cards, design and evidence](docs/idea-forge.md) |
| `midnight-sxrom` | Play a two-act radio mystery. Tune a station, collect both clues and choose an ending. Mira remembers a completed call. The model can add a live transmission. | [English and Japanese playthroughs](docs/captures.md#station-witness-and-continuous-dance-floor) |
| `second-shift` | Choose a motif and a Space or Lift brief. Hear the written take immediately or let the model edit the harmony while the floor keeps playing. | [Uncut session and blind listening panel](docs/captures.md#station-witness-and-continuous-dance-floor) |
| `notice-board` or `comet-dispatch` | Ask a village guide about a posted notice, or redirect falling comets with timed controller inputs. Notice Board doubles as the editable starter. | [Controller interface](docs/kit-guide.md#play-through-a-local-controller-session) and [visible-only dispatch pilot](docs/verification.md#wave-58-visible-dispatch-pilot) |
| `turtle` or `low-water` | Call the passing firefly, hop reeds while the narrator works, or revisit a village that remembers a decision. | [Pond and firefly recording](docs/captures.md#call-the-pond-firefly) and [games that remember](docs/captures.md#three-games-that-remember) |
| `stock-sxrom`, `stock-mmc5` or `pi-harness` | Type a prompt on the controller, edit a postcard or try the Agent Studio bench. | [Postcards and Studio lookup](docs/captures.md#stock-postcards-and-studio-lookup) |

The stock checkpoint and tokenizer come from tinyllamas. This project implements the on-cart inference kernels, scheduling, controller, game logic and APU routines in 6502 assembly. The host-side Rust game maker scaffolds and verifies cartridge projects. It runs on the development computer. The console uses its own bounded actions, including Notice Board's lookup and Second Shift's edits. [Prior art](docs/prior-art.md), [native agent design](docs/native-agent-research.md) and [game maker guide](docs/kit-guide.md).

Train your own cartridge-fit model from local text or a public dataset, then compare its held-out output to stock. [Public-text student and build instructions](docs/external-student.md) and [repeatable model refinement](docs/model-refinement.md).

Compare stock and custom models on the same controller prompts, then run the game, music and rendering workloads. [NES console bench](docs/console-bench.md).

![Imagine cartridge output for the prompt CAT](docs/captures/imagine/cat.png)

Imagine drew this cat from a typed prompt. Its small model also accepts unfamiliar words, with mixed recognition on unseen subjects. [All thirteen prompts, including misses](docs/imagine.md#how-pictures-hold-up) and [five training recipes compared on held-out drawings](docs/imagine-refinement.md).

## What varies during play?

The terminal runs the transformer one token at a time. What comes next depends on the prompt, previous tokens and decoding settings. Greedy decoding repeats a run exactly. Sampling can choose among plausible next tokens, and a fixed seed makes that choice reproducible. The parity checks replay the same conditions so a difference between the NES and the reference exposes a bug. [Decoder comparisons](docs/harness-and-evals.md) and [6502 numerical rules](docs/math.md).

A game can give the model a smaller job. Second Shift asks for two legal musical edits. On the repeated hook, Space and Lift led to different edits. On the descending hook they led to the same edits. The drum and bass parts stayed locked so that the change in harmony could be heard. Authored rules can also make varied music. Listen to the written and model takes under the same conditions to judge what the learned choices contribute. [Blind listening panel](docs/captures.md#station-witness-and-continuous-dance-floor).

## Quickstart

Requires `ca65`/`ld65`/`sim65` (cc65), `cargo` (Rust), and local copies of `stories260K.bin` + `tok512.bin` (MIT, [karpathy/tinyllamas](https://huggingface.co/karpathy/tinyllamas/tree/main/stories260K)).

```bash
# Check local tools and verified input hashes
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- \
  doctor --model models/stories260K.bin --tokenizer models/tok512.bin

# Build and preflight-verify a cartridge
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- \
  build --target midnight-sxrom \
  --model models/stories260K.bin --tokenizer models/tok512.bin \
  --out-dir build/out

# Open build/out/midnight_signal_sxrom.nes in Mesen to play.
# To verify the standard cartridge builds from source, run
cargo test --manifest-path tools/tokens4nes-cli/Cargo.toml
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- all
```

### Run CI locally

`.github/workflows/ci.yml` only installs toolchains, restores caches and calls one Rust command per step. All step logic, pinned URLs, sizes, SHA-256 checks and receipt and gallery comparisons live in `tools/tokens4nes-cli/src/ci.rs`. The `cargo t4n` alias (in `.cargo/config.toml`) runs the CLI from the repository root.

```bash
cargo t4n ci list                      # every stage and the job it belongs to
cargo t4n ci local --no-mesen          # the whole CI sequence without MesenCE
cargo t4n ci local --mesen ~/.local/mesen/Mesen       # including the MesenCE job
cargo t4n ci local --only t0,t1t2,specialty --no-mesen  # selected stages
cargo t4n ci t3                        # one stage, exactly as CI runs it
```

`ci local` skips the two setup stages (`cc65`, `mesen-fetch`) unless `--with-setup` or `--only` names them. Both skip themselves when the pinned tool is already installed. `--no-mesen` drops the MesenCE stages and runs the specialty stage's Rust receipt and gallery comparisons without its MesenCE replays.

Every cargo command in `ci` and the `cargo t4n` alias runs with `--locked`, so `Cargo.lock` is authoritative. `ci clippy` denies every clippy warning in both host crates. `ci advisories` runs cargo-deny with `tools/deny.toml` (RustSec advisories, licenses, duplicate or wildcard versions and crate sources) on both crates; it installs the pinned cargo-deny on the runner and skips with a note on a workstation without it. `ci playtest-kit` builds the [flash-cart playtest kit](docs/playtest-guide.md) in a temporary directory and requires its manifest hashes to equal `build-all`'s. Actions in the workflow are pinned to full commit SHAs, both jobs have a timeout, and Dependabot (`.github/dependabot.yml`) bumps the lockfiles and actions weekly. The hygiene check enforces the pins, timeouts, Dependabot coverage and `--locked`.

### What is not Rust

- `test/emu/mesen_driver.lua`, the one generic MesenCE driver (see below). The hygiene check rejects any other tracked script.
- `.github/workflows/ci.yml`, `.github/dependabot.yml`, `.cargo/config.toml` and `tools/deny.toml`, which are configuration and hold no step logic.
- External tools that the Rust commands run but that this repository does not write or store: cc65's `ca65`, `ld65` and `sim65` (built from a pinned commit with the system `git`, `make` and C compiler), MesenCE (downloaded from its official release), `cargo` and `rustc`, `curl` for pinned downloads and, on the CI runner only, `apt-get` for the SDL2 runtime.

## Core Constraints

- **6502 assembly on cart:** All ROM code is ca65 assembly plus converted data tables, enforced by a pure-6502 auditor (`tools/audit/auditor.s`).
- **Rust on the host:** Every host tool, check and verdict is Rust in `tools/tokens4nes-cli`. The one exception is test-only: MesenCE, the independent second emulator, can only be scripted in Lua, so `test/emu/mesen_driver.lua` is a single small generic driver that replays commands from the Rust tool and reports raw observations. It holds no game knowledge, expected values or verdicts.
- **Period hardware only:** Commercial MMC1 (SXROM) or MMC5 (EWROM) register maps and stock 2A03 audio.
- **No committed binaries:** ROMs, weights, and saves stay out of git and releases.

## Documentation

- [Research briefs](docs/research-briefs/README.md) - literature-grounded plans for console graphics, console-native language models, APU speech, and evaluation and decision models, each with budgets, controls and kill criteria
- [Designing games with a model on the console](docs/model-game-design.md) - worked examples, hardware tradeoffs, and tests for whether the model improves play
- [NES music replay](docs/music-replay.md) - token-conditioned harmony edits on Pulse Deck and Second Shift takes directed by rules or two native model decisions
- [2A03 APU synthesizer](docs/apu-synth.md) - renders any cartridge passage from the Rust emulator to a 44.1 kHz WAV with a cycle-driven APU, with unit-test receipts and a measured comparison against MesenCE 2.2.1
- [Idea Forge](docs/idea-forge.md) - game idea cards from authored blocks, six deterministic critics, revisions and a custom title model on the console, with T2 card parity on both boards, timings and baselines
- [Battery save gallery](docs/save-format.md) - keep Imagine pictures, Pulse Deck songs and Idea Forge cards on the cartridge, export them to PNG, WAV and JSON, or import edited files, with `tokens4nes-cli save`
- [Hardware playtest guide](docs/playtest-guide.md) - build every cartridge, what to try on each and a notes template
- [Capture Gallery](docs/captures.md) - native screenshots, MesenCE controller replays and uncut playthroughs and level-matched audio comparisons
- [6502 Game-AI Kit Guide](docs/kit-guide.md) - runtime ABI, memory map, VBlank rules, and Notice Board starter
- [Verification Receipts](docs/verification.md) - T0-T3 parity, MesenCE 2.2.1, `MS02` power-loss cuts, preflight, playtest & speedrun
- [Speedrun toolset](docs/speedrun-toolset.md) - observe a ROM, complete it with savestate search, and record and verify tool-assisted movies ([movie format](docs/movie-format.md)), with completion rates per method on this repository's cartridges
- [Harness & Evals](docs/harness-and-evals.md) - held-out PPL/BPB, 70-token throughput, decoding bake-off, KV-prefix cache, constrained agent
- [Cycle cost model](docs/cost-model.md) - per-routine profile of the stock cartridges, fitted matvec and attention cost models with held-out errors, and a per-token cycle breakdown
- [NES student experiment](docs/nes-student.md) - training commands, held-out results and the faster authored control
- [Choose a model for a game](docs/game-components.md) - playable examples, actual bank costs, controller screenshots and integration contracts
- [Native tile study](docs/native-tile-study.md) - what 64, 128 or 192 learned tiles preserve on unseen game screens
- [Graphics representation ceiling](docs/graphics-ceiling.md) - E1 for #77: held-out Quick Draw drawings encoded by an oracle into each candidate NES picture format, with byte costs, proxy scores and prepared human naming sheets
- [Stroke rasterizer timing](docs/stroke-raster.md) - E2 for #77: a native 6502 stroke-program rasterizer at kernel-level pixel parity on every held-out drawing, with measured draw, dedup and vblank upload time against the fast-mode budget
- [Custom speech, animated portraits and image models](docs/voice-and-pixel-research.md) - native representations, training sources and acceptance tests
- [Voice coverage](docs/voice-coverage.md) - phoneme and APU coverage for the spoken captions
- [Next Frontier](docs/next-frontier.md) - V2 6502-co-designed BitNet b1.58 / T-MAC LUT-GEMV, agentic NES architecture, and 2A03 speech
- [Architecture](docs/architecture.md) | [Math](docs/math.md) | [Research](docs/research.md) | [Prior Art](docs/prior-art.md) | [Roadmap](ROADMAP.md) | [Principles](PRINCIPLES.md)

The companion SNES project has its own native implementation. [Tokens4SNES](https://github.com/pueo-labs/tokens4snes).

## License

Apache 2.0 ([LICENSE](LICENSE)). Independent homebrew project, not affiliated with or endorsed by Nintendo. Upstream model files (`stories260K.bin`, `tok512.bin`) are separate MIT-licensed inputs not redistributed here.
