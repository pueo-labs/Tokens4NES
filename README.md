# Tokens4NES

**An open-weight transformer built for stock NTSC NES cartridges in hand-written 6502 assembly, verified in emulators.**

The cartridge pairs the int8 `stories260K` checkpoint with a controller-driven supervisor, battery-backed memory and stock 2A03 audio. In the Rust NES emulator, the 70-token stress run measured 11.49 s to first token on MMC5 and 16.19 s on SXROM. Mean decode times were 15.08 and 21.87 s/token respectively, with stock T1/T2 parity passing on both mappers. [Timing and parity receipts](docs/harness-and-evals.md).

> **Independent homebrew, made with love for the NES.** NES and Famicom describe compatibility only; Ricohlm is not affiliated with or endorsed by Nintendo. Build locally from source and verified inputs; no Nintendo ROMs, firmware, logos, or assets are needed. [Homebrew and release policy](docs/homebrew-release-policy.md).

| Midnight Signal (MesenCE 2.2.1) | TURTLE: A Very Slow Journey |
| :---: | :---: |
| ![Midnight Signal Title in MesenCE 2.2.1](docs/captures/mesen_ms_e1_title.png) | ![TURTLE Slow Journey](docs/captures/turtle_sxrom.png) |
| **Low Water Village (2bpp Memory RPG)** | **PULSE DECK (Endless 2A03 EDM Synth)** |
| ![Low Water Village](docs/captures/low_water_sxrom.png) | ![PULSE DECK 2A03 EDM Synth](docs/captures/pulse_deck_sxrom.png) |

*Native 256x240 PPU frames upscaled 3x nearest-neighbor to 768x720 (MesenCE 2.2.1 and internal cycle-accurate emulator; not physical CRT photos). Midnight Signal above is from MesenCE. TURTLE, Low Water Village and PULSE DECK are from the Rust NES emulator. Explore controller recordings and mapper-specific evidence in the [Capture Gallery](docs/captures.md).*

## Highlights

- **Playable NES cartridges:** *Midnight Signal* (2-act lighthouse radio mystery, EN/JA), *PULSE DECK* (endless 4-channel 2A03 House/Trance/Chill/Techno synth with 808 kick & smooth envelopes dynamically mutated by the live LLM), *Ricoh Agent Studio* (on-cart D-pad keyboard, `tok512` encoder, live 60 Hz thinking progress bar, System Prompt Maker, `$4011` read-aloud voice, and `STD`/`JOKE`/`POEM`/`TALE` benchmarks), *TURTLE* (cozy multi-day pond journey), *Low Water Village* (memory-reactive RPG), *Nowhere AM* (procedural spoken radio), and *Intermission Club* (2-room comedy showcase).
- **Reusable 6502 Game-AI Kit & Agentic Game Maker:** A versioned assembly runtime (`src/runtime/ricohlm_rt.inc`) shared across 12 standalone cartridges, paired with `ricohlm-cli game-maker` and [skills/ricohlm-game-maker/SKILL.md](skills/ricohlm-game-maker/SKILL.md) so local coding models (Ollama, LM Studio, llama.cpp) or OpenRouter can scaffold, verify, auto-repair, and screenshot new 6502 LLM NES games. Start with [docs/kit-guide.md](docs/kit-guide.md).
- **Verified parity & frontier research:** Bit-exact int8 inference (`64.45 cycles/MAC`, `PPL 5.707`, 0 residual saturations) verified in `sim65`, our Rust NES 2.0 emulator, and official **MesenCE 2.2.1**. Physical NTSC NES board proof is tracked in [Issue #3](https://github.com/pueo-labs/Tokens4NES/issues/3).

Each game builds as a standalone NES ROM. The console CPU runs both the game and inference. The cartridge supplies the model weights, program and mapper memory. A development computer builds the image beforehand. Play uses the NES controller, video and audio connections. [Cartridge profiles and physical test procedure](https://github.com/pueo-labs/Tokens4NES/issues/3).

The upstream checkpoint and tokenizer come from tinyllamas. The on-cart inference code, scheduler, controller handling, game logic and APU routines are implemented here in 6502 assembly. Notice Board lets the model propose a bounded lookup. Second Shift gives it two decisions about an answer phrase while the sequencer keeps time. [Prior art and implementation boundaries](docs/prior-art.md).

The stock terminal offers Sky and Sea postcards. Press Left to choose a scene and twist, then edit the starting words. A written line is available immediately. A live line comes from the stock checkpoint. Select keeps up to 28 visible characters for this boot. [Controller recordings](docs/captures.md#stock-postcards-and-studio-lookup).

The optional Rust foundry trains a separate NES-sized student and packs it for SXROM or MMC5. Its Low Water experiment measures the same ferry decisions through host inference and the cartridge controller. [Training commands and measured results](docs/nes-student.md).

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
  --out build/out

# Run the full verification suite across all 21 ROMs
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
- [Capture Gallery](docs/captures.md) - native screenshots, MesenCE controller replays and five NES gameplay recordings with audio
- [6502 Game-AI Kit Guide](docs/kit-guide.md) - runtime ABI, memory map, VBlank rules, and Notice Board starter
- [Verification Receipts](docs/verification.md) - T0-T3 parity, MesenCE 2.2.1, `MS02` power-loss cuts, preflight, playtest & speedrun
- [Harness & Evals](docs/harness-and-evals.md) - held-out PPL/BPB, 70-token throughput, decoding bake-off, KV-prefix cache, constrained agent
- [Next Frontier](docs/next-frontier.md) - V2 6502-co-designed BitNet b1.58 / T-MAC LUT-GEMV, agentic NES architecture, and 2A03 speech
- [Architecture](docs/architecture.md) | [Math](docs/math.md) | [Research](docs/research.md) | [Prior Art](docs/prior-art.md) | [Roadmap](ROADMAP.md) | [Principles](PRINCIPLES.md)

The companion SNES project has its own native implementation. [Tokens4SNES](https://github.com/pueo-labs/tokens4snes).

## License

Apache 2.0 ([LICENSE](LICENSE)). Independent homebrew project, not affiliated with or endorsed by Nintendo. Upstream model files (`stories260K.bin`, `tok512.bin`) are separate MIT-licensed inputs not redistributed here.
