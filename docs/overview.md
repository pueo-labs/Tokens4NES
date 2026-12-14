# Platform overview

This page holds the longer description that the [README](../README.md) summarizes: what the platform provides, every cartridge build and what it is for, and how a model's output can vary during play.

Tokens4NES shows how to build, fit, verify and integrate models for a stock NTSC NES cartridge. The console CPU runs the game and every model step. The cartridge carries the program, weights and mapper memory. Nothing is computed off the console during play. Everything on the cartridge is 6502 assembly, checked step by step against a host reference.

## The platform

- **Runtimes on the console.** A reusable 6502 inference runtime with banked weights, KV cache, cancel and progress. Drop-in components cover text generation, picture decoding and speech, on MMC1 and MMC5 boards. [Kit guide](kit-guide.md) and [architecture](architecture.md).
- **Models built for the console:**
  - **Language.** Existing open models can run as they are. Today that is the open-weight `stories260K` transformer, which also serves as the parity reference. Generalizing the kernels will admit other small open models. Alongside them, models designed for this hardware and its games are expected to fit the console and its jobs better, and evals have to show it. Students trained from local or public text already run on the same kernels. Custom shapes and tokenizers are next ([#78](https://github.com/pueo-labs/Tokens4NES/issues/78)).
  - **Text to console graphics.** What you type on the controller keyboard becomes NES graphics drawn by the 6502. The output is tile patterns, tile maps and palette regions under the hardware limits, not a general-purpose image. Today a decoder predicts a 32 by 32 picture and draws it with native tiles. The next step predicts those native structures directly, with a fast mode (best picture in about 10 seconds) and a quality mode (about 5 minutes) ([#77](https://github.com/pueo-labs/Tokens4NES/issues/77)). The [representation ceiling](graphics-ceiling.md) and [stroke rasterizer timing](stroke-raster.md) are the first measurements for that step.
  - **Text to speech.** A pronunciation model speaks typed lines through the 2A03 sound chip. [Pip's Radio Booth](voice-booth.md).
  - **Decisions.** Small learned policies choose moves, partners and musical edits. [Tin Roof Rally](tin-roof-rally.md) and [music replay](music-replay.md).
- **A model maker for the console.** Rust tools build models optimized for one specific cartridge board. They check a candidate against its PRG banks, RAM and context budget before training. Then they train and resume runs, quantize to the exact integer arithmetic of the 6502 kernels, including packed low-bit heads, and pack the result into banks. The first trained student came from [#56](https://github.com/pueo-labs/Tokens4NES/issues/56); console-native shapes and tokenizers continue in [#78](https://github.com/pueo-labs/Tokens4NES/issues/78), with equal-cost design comparisons in [#109](https://github.com/pueo-labs/Tokens4NES/issues/109). [Refinement study](model-refinement.md).
- **Evals and verification.** Kernel, layer and token parity against an integer reference, float-to-integer fidelity and held-out quality against stock or fixed controls. The suite also covers controller replays, fuzzed play routes, vblank budgets and an independent second emulator. Every candidate must pass before it ships. [Verification](verification.md) and [evals](harness-and-evals.md).
- **Waiting that is worth watching.** Nib, a small sprite companion, acts out the model's real progress (reading, thinking per layer, sketching each committed word) while input and cancel stay live. [Wait companion](wait-companion.md).
- **Saves that leave the cartridge.** Imagine pictures, Pulse Deck songs and Idea Forge cards are kept in battery-backed PRG-RAM and can be exported to PNG, WAV and JSON or imported back with `tokens4nes-cli save`. [Battery save gallery](save-format.md).
- **Approaches, tools and a skill.** Design guides for giving a model a useful job inside a game, a Rust game maker that scaffolds and checks cartridge projects, and an [agent skill](../skills/tokens4nes-game-maker/SKILL.md) that drives it. [Designing games with a model on the console](model-game-design.md) and [kit guide](kit-guide.md).
- **Speedrun and route tools (groundwork for a later stage).** Rust tools that take a ROM you bring, find its variables and lag frames, search with exact savestates (beam search and Go-Explore) until the game is complete by its own rules, and record tool-assisted movies that replay bit for bit and are cross-checked in MesenCE. Phase 1 beats this repository's challenge cartridges from a cold start; route optimization and games a user supplies come later. An [agent skill](../skills/tokens4nes-speedrun/SKILL.md) drives them. [Speedrun toolset](speedrun-toolset.md) and [movie format](movie-format.md).

## The example games

Twenty-one titles in 28 cartridge builds test those patterns in play. They include a two-act radio mystery in English and Japanese, a groovebox where the model edits the harmony live, villages and ponds that remember you, an action game, a picture painter, a comedy club, an agent studio and the stock terminal. Each aims to be a good game on its own. The games keep an authored path that works when the model is off.

Emulator play is verified on the supported mapper profiles. The physical NTSC board test remains open. [Hardware scope and test procedure](https://github.com/pueo-labs/Tokens4NES/issues/3) and [hardware playtest guide](playtest-guide.md).

## Every cartridge build

`cargo t4n build --target <target> ...` builds one cartridge; `cargo t4n playtest-kit <dir>` builds all of them. Targets ending in `-mmc5` are the EWROM (MMC5) build of the same game.

| Build target | What you can do | See it running |
| --- | --- | --- |
| `game-speech` | Transmit radio calls from a fishing boat and light the harbor beacon. | [Harbor Signal and its reusable speech reader](game-speech-component.md) |
| `game-image` | Take a field glass to two sites and develop both prints for your field book. | [Dusk Field Notes and its reusable picture decoder](game-image-component.md) |
| `voice-booth` | Type a line for Pip, an animated radio with a locally trained pronunciation model. | [Portrait, sample audio and controls](voice-booth.md) |
| `imagine` | Type a short description, draw on the NES while Nib keeps you company, remix the picture and keep up to 24 in a battery-backed gallery. Includes a custom drawing-model trainer. | [Keyboard, full gallery and quality measurements](imagine.md) |
| `tin-roof` | Play doubles to five points with a learned partner or a rules-based partner. | [Court, match and controller guide](tin-roof-rally.md) |
| `idea-forge` or `idea-forge-mmc5` | Press START or type a few words and get ten game idea cards. Authored blocks are checked by six critics and revised, and a small model trained in this repo drafts each title on the console. Keep favorites in a battery gallery. | [Cards, design and evidence](idea-forge.md) |
| `midnight-sxrom`, `midnight-mmc5` or `midnight-ja` | Play a two-act radio mystery. Tune a station, collect both clues and choose an ending. Mira remembers a completed call. The model can add a live transmission. | [English and Japanese playthroughs](captures.md#station-witness-and-continuous-dance-floor) |
| `second-shift` | Choose a motif and a Space or Lift brief. Hear the written take immediately or let the model edit the harmony while the floor keeps playing. | [Uncut session and blind listening panel](captures.md#station-witness-and-continuous-dance-floor) |
| `pulse-deck` | Jam an endless 2A03 dance loop, let the model edit the offbeat harmony, and save songs to the cartridge. | [Music replay](music-replay.md) and [save gallery](save-format.md) |
| `signal-chat` or `signal-chat-mmc5` | Run Midnight Desk, a radio host's quick replies, while Nib acts out each step of the model's work. | [Wait companion](wait-companion.md) |
| `notice-board` or `comet-dispatch` | Ask a village guide about a posted notice, or redirect falling comets with timed controller inputs. Notice Board doubles as the editable starter. | [Controller interface](kit-guide.md#play-through-a-local-controller-session) and [visible-only dispatch pilot](verification.md#wave-58-visible-dispatch-pilot) |
| `museum`, `prompt-painter`, `signal-voice`, `intermission-club`, `nowhere-am` | Solve a museum mystery, paint a harbor postcard, hear a 2A03 phoneme voice, run a two-room comedy club or listen to a late-night DAC radio. | [Capture gallery](captures.md#3-reusable-kit-examples--research-cartridges-internal-rust-emulator) and [Wave 42 interactions](verification.md#wave-42-cartridge-interactions) |
| `turtle`, `turtle-mmc5` or `low-water` | Call the passing firefly, hop reeds while the narrator grounds Moss's thought in saved pond history (`TR01`), or revisit a village that remembers a decision. | [Pond and firefly recording](captures.md#call-the-pond-firefly) and [games that remember](captures.md#three-games-that-remember) |
| `stock-sxrom`, `stock-mmc5` or `pi-harness` | Type a prompt on the controller, edit a postcard or try the Agent Studio bench. | [Postcards and Studio lookup](captures.md#stock-postcards-and-studio-lookup) |

The stock checkpoint and tokenizer come from tinyllamas. This project implements the on-cart inference kernels, scheduling, controller, game logic and APU routines in 6502 assembly. The host-side Rust game maker scaffolds and verifies cartridge projects. It runs on the development computer. The console uses its own bounded actions, including Notice Board's lookup and Second Shift's edits. [Prior art](prior-art.md), [native agent design](native-agent-research.md) and [game maker guide](kit-guide.md).

Train your own cartridge-fit model from local text or a public dataset, then compare its held-out output to stock. [Public-text student and build instructions](external-student.md) and [repeatable model refinement](model-refinement.md).

Compare stock and custom models on the same controller prompts, then run the game, music and rendering workloads. [NES console bench](console-bench.md).

Imagine draws from a typed prompt. Its small model also accepts unfamiliar words, with mixed recognition on unseen subjects. [The drawing passes and their limits](studio.md) and [five training recipes compared on held-out drawings](imagine-refinement.md).

## What varies during play?

The terminal runs the transformer one token at a time. What comes next depends on the prompt, previous tokens and decoding settings. Greedy decoding repeats a run exactly. Sampling can choose among plausible next tokens, and a fixed seed makes that choice reproducible. The parity checks replay the same conditions so a difference between the NES and the reference exposes a bug. [Decoder comparisons](harness-and-evals.md) and [6502 numerical rules](math.md).

A game can give the model a smaller job. Second Shift asks for two legal musical edits. On the repeated hook, Space and Lift led to different edits. On the descending hook they led to the same edits. The drum and bass parts stayed locked so that the change in harmony could be heard. Authored rules can also make varied music. Listen to the written and model takes under the same conditions to judge what the learned choices contribute. [Blind listening panel](captures.md#station-witness-and-continuous-dance-floor).
