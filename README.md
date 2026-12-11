# Tokens4NES

**Machine learning that runs on the NES itself. Text, pictures, speech and game decisions are computed by the console's own 6502 inside games you can play. Everything on the cartridge is 6502 assembly, checked step by step against a host reference.**

Tokens4NES puts trained models on stock NTSC NES cartridges and builds games around them. The console CPU runs the game and every model step. The cartridge carries the program, weights and mapper memory. Nothing is computed off the console during play. It plays with an ordinary controller, video and audio.

- **Language on the cartridge.** The open-weight `stories260K` transformer writes text one token at a time in int8. Every token is checked against an integer reference on both MMC1 and MMC5 boards.
- **Our own models, trained for the console:**
  - **Text to graphics.** A decoder draws what you type on the controller keyboard.
  - **Text to speech.** A pronunciation model speaks typed lines through the 2A03 sound chip.
  - **Decisions.** A learned doubles partner reads the court, and model choices steer music and games.
  - **Language.** Students trained from local or public text run on the same cartridge kernels.
- **A model maker for the console.** Rust tools build models optimized for one specific cartridge board. They check a candidate against its PRG banks, RAM and context budget before training. Then they train and resume runs, quantize to the exact integer arithmetic of the 6502 kernels, including packed low-bit heads, and pack the result into banks. Every candidate is scored on held-out data against stock or fixed controls and must pass emulator parity before it ships. [Model maker plan](https://github.com/pueo-labs/Tokens4NES/issues/56) and [refinement study](docs/model-refinement.md).
- **Twenty titles in 26 cartridge builds.** A two-act radio mystery in English and Japanese, a groovebox where the model edits the harmony live, villages and ponds that remember you, an action game, a picture painter, a comedy club, an agent studio and the stock terminal.
- **A kit for making more.** It includes a reusable 6502 inference runtime with drop-in speech and picture components, plus Rust tools to build a cartridge, replay controller sessions and verify it.

Emulator play is verified on the supported mapper profiles. The physical NTSC board test remains open. [Hardware scope and test procedure](https://github.com/pueo-labs/Tokens4NES/issues/3) and [hardware playtest guide](docs/playtest-guide.md).

> **Independent homebrew, made with love for the NES.** NES and Famicom describe compatibility only; Ricohlm is not affiliated with or endorsed by Nintendo. Build locally from source and verified inputs; no Nintendo ROMs, firmware, logos, or assets are needed. [Homebrew and release policy](docs/homebrew-release-policy.md).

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
| `imagine` | Type a short description, draw on the NES and remix the picture. Includes a custom drawing-model trainer. | [Keyboard, full gallery and quality measurements](docs/imagine.md) |
| `tin-roof` | Play doubles to five points with a learned partner or a rules-based partner. | [Court, match and controller guide](docs/tin-roof-rally.md) |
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
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- \
  doctor --model models/stories260K.bin --tokenizer models/tok512.bin

# Build and preflight-verify a cartridge
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- \
  build --target midnight-sxrom \
  --model models/stories260K.bin --tokenizer models/tok512.bin \
  --out-dir build/out

# Open build/out/midnight_signal_sxrom.nes in Mesen to play.
# To verify the standard cartridge builds from source, run
cargo test --manifest-path tools/ricohlm-cli/Cargo.toml
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- all
```

## Core Constraints

- **6502 assembly on cart:** All ROM code is ca65 assembly plus converted data tables, enforced by a pure-6502 auditor (`tools/audit/auditor.s`).
- **Period hardware only:** Commercial MMC1 (SXROM) or MMC5 (EWROM) register maps and stock 2A03 audio.
- **No committed binaries:** ROMs, weights, and saves stay out of git and releases.

## Documentation

- [Designing games with a model on the console](docs/model-game-design.md) - worked examples, hardware tradeoffs, and tests for whether the model improves play
- [NES music replay](docs/music-replay.md) - token-conditioned harmony edits on Pulse Deck and Second Shift takes directed by rules or two native model decisions
- [Hardware playtest guide](docs/playtest-guide.md) - build every cartridge, what to try on each and a notes template
- [Capture Gallery](docs/captures.md) - native screenshots, MesenCE controller replays and uncut playthroughs and level-matched audio comparisons
- [6502 Game-AI Kit Guide](docs/kit-guide.md) - runtime ABI, memory map, VBlank rules, and Notice Board starter
- [Verification Receipts](docs/verification.md) - T0-T3 parity, MesenCE 2.2.1, `MS02` power-loss cuts, preflight, playtest & speedrun
- [Harness & Evals](docs/harness-and-evals.md) - held-out PPL/BPB, 70-token throughput, decoding bake-off, KV-prefix cache, constrained agent
- [NES student experiment](docs/nes-student.md) - training commands, held-out results and the faster authored control
- [Choose a model for a game](docs/game-components.md) - playable examples, actual bank costs, controller screenshots and integration contracts
- [Native tile study](docs/native-tile-study.md) - what 64, 128 or 192 learned tiles preserve on unseen game screens
- [Custom speech, animated portraits and image models](docs/voice-and-pixel-research.md) - native representations, training sources and acceptance tests
- [Voice coverage](docs/voice-coverage.md) - phoneme and APU coverage for the spoken captions
- [Next Frontier](docs/next-frontier.md) - V2 6502-co-designed BitNet b1.58 / T-MAC LUT-GEMV, agentic NES architecture, and 2A03 speech
- [Architecture](docs/architecture.md) | [Math](docs/math.md) | [Research](docs/research.md) | [Prior Art](docs/prior-art.md) | [Roadmap](ROADMAP.md) | [Principles](PRINCIPLES.md)

The companion SNES project has its own native implementation. [Tokens4SNES](https://github.com/pueo-labs/tokens4snes).

## License

Apache 2.0 ([LICENSE](LICENSE)). Independent homebrew project, not affiliated with or endorsed by Nintendo. Upstream model files (`stories260K.bin`, `tok512.bin`) are separate MIT-licensed inputs not redistributed here.
