# Tokens4NES

**An open-weight transformer built for stock NTSC NES cartridges in hand-written 6502 assembly, verified in emulators.**

Build a standalone NES game that carries its own model. The console CPU runs both the game and inference. The cartridge supplies the program, weights and mapper memory. Once built, it plays with an ordinary controller, video and audio. Emulator play is verified on the supported mapper profiles. The physical NTSC board test remains open. [Hardware scope and test procedure](https://github.com/pueo-labs/Tokens4NES/issues/3).

> **Independent homebrew, made with love for the NES.** NES and Famicom describe compatibility only; Ricohlm is not affiliated with or endorsed by Nintendo. Build locally from source and verified inputs; no Nintendo ROMs, firmware, logos, or assets are needed. [Homebrew and release policy](docs/homebrew-release-policy.md).

| Midnight Signal (MesenCE 2.2.1) | TURTLE: A Very Slow Journey |
| :---: | :---: |
| ![Midnight Signal Title in MesenCE 2.2.1](docs/captures/mesen_ms_e1_title.png) | ![TURTLE Slow Journey](docs/captures/turtle_sxrom.png) |
| **Low Water Village (2bpp Memory RPG)** | **PULSE DECK (Endless 2A03 EDM Synth)** |
| ![Low Water Village](docs/captures/low_water_sxrom.png) | ![PULSE DECK 2A03 EDM Synth](docs/captures/pulse_deck_sxrom.png) |

*Native 256x240 PPU frames upscaled 3x nearest-neighbor to 768x720 (MesenCE 2.2.1 and internal cycle-accurate emulator; not physical CRT photos). Midnight Signal above is from MesenCE. TURTLE, Low Water Village and PULSE DECK are from the Rust NES emulator. Explore controller recordings and mapper-specific evidence in the [Capture Gallery](docs/captures.md).*

## Choose a cartridge

| Build target | What you can do | See it running |
| --- | --- | --- |
| `midnight-sxrom` | Play a two-act radio mystery. Tune a station, collect both clues and choose an ending. Mira remembers a completed call. The model can add a live transmission. | [English and Japanese playthroughs](docs/captures.md#station-witness-and-continuous-dance-floor) |
| `second-shift` | Choose a motif and a Space or Lift brief. Hear the written take immediately or let the model edit the harmony while the floor keeps playing. | [Uncut session and blind listening panel](docs/captures.md#station-witness-and-continuous-dance-floor) |
| `notice-board` or `comet-dispatch` | Ask a village guide about a posted notice, or redirect falling comets with timed controller inputs. Notice Board doubles as the editable starter. | [Play through the controller interface](docs/kit-guide.md#play-through-a-local-controller-session) |
| `turtle` or `low-water` | Leave the pond running, hop reeds while the narrator works, or revisit a village that remembers a decision. | [Reed Hop recording](docs/captures.md#a-game-while-the-narrator-thinks) and [games that remember](docs/captures.md#three-games-that-remember) |
| `stock-sxrom`, `stock-mmc5` or `pi-harness` | Type a prompt on the controller, edit a postcard or try the Agent Studio bench. | [Postcards and Studio lookup](docs/captures.md#stock-postcards-and-studio-lookup) |

The stock checkpoint and tokenizer come from tinyllamas. This project implements the on-cart inference kernels, scheduling, controller, game logic and APU routines in 6502 assembly. The host-side Rust game maker scaffolds and verifies cartridge projects. It runs on the development computer. The console uses its own bounded actions, including Notice Board's lookup and Second Shift's edits. [Prior art](docs/prior-art.md), [native agent design](docs/native-agent-research.md) and [game maker guide](docs/kit-guide.md).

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
# To verify all 21 targets from source instead, run
cargo test --manifest-path tools/ricohlm-cli/Cargo.toml
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- all
```

## Core Constraints

- **6502 assembly on cart:** All ROM code is hand-written ca65 assembly plus converted data tables, enforced by a pure-6502 auditor (`tools/audit/auditor.s`).
- **Period hardware only:** Commercial MMC1 (SXROM) or MMC5 (EWROM) register maps and stock 2A03 audio.
- **No committed binaries:** ROMs, weights, and saves stay out of git and releases.

## Documentation

- [Designing games with a model on the console](docs/model-game-design.md) - worked examples, hardware tradeoffs, and tests for whether the model improves play
- [NES music replay](docs/music-replay.md) - token-conditioned harmony edits on Pulse Deck and Second Shift takes directed by rules or two native model decisions
- [Capture Gallery](docs/captures.md) - native screenshots, MesenCE controller replays and uncut playthroughs and level-matched audio comparisons
- [6502 Game-AI Kit Guide](docs/kit-guide.md) - runtime ABI, memory map, VBlank rules, and Notice Board starter
- [Verification Receipts](docs/verification.md) - T0-T3 parity, MesenCE 2.2.1, `MS02` power-loss cuts, preflight, playtest & speedrun
- [Harness & Evals](docs/harness-and-evals.md) - held-out PPL/BPB, 70-token throughput, decoding bake-off, KV-prefix cache, constrained agent
- [NES student experiment](docs/nes-student.md) - training commands, held-out results and the faster authored control
- [Voice coverage](docs/voice-coverage.md) - phoneme and APU coverage for the spoken captions
- [Next Frontier](docs/next-frontier.md) - V2 6502-co-designed BitNet b1.58 / T-MAC LUT-GEMV, agentic NES architecture, and 2A03 speech
- [Architecture](docs/architecture.md) | [Math](docs/math.md) | [Research](docs/research.md) | [Prior Art](docs/prior-art.md) | [Roadmap](ROADMAP.md) | [Principles](PRINCIPLES.md)

The companion SNES project has its own native implementation. [Tokens4SNES](https://github.com/pueo-labs/tokens4snes).

## License

Apache 2.0 ([LICENSE](LICENSE)). Independent homebrew project, not affiliated with or endorsed by Nintendo. Upstream model files (`stories260K.bin`, `tok512.bin`) are separate MIT-licensed inputs not redistributed here.
