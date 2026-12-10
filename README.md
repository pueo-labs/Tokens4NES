# ricohlm

**An open-weight transformer running on a 1985 NES cartridge in 100% hand-written 6502 assembly.**

The stock 1.79 MHz Ricoh 2A03 runs the unmodified TinyStories `stories260K` checkpoint in int8 on period mapper silicon (SXROM/MMC1 or EWROM/MMC5), with no cloud API, no MCU, and no FPGA coprocessor. Measured at roughly **11.5-16.2 s** time-to-first-token and **15.1-21.9 s/token**, `ricohlm` embraces that pace: pairing a responsive 60 Hz 6502 supervisor with bounded live generation, battery-backed memory, constrained decoding, and stock-2A03 `$4011` DAC speech to make genuinely new slow-AI and agentic NES games.

> **Independent homebrew, made with love for the NES.** NES and Famicom describe compatibility only; Ricohlm is not affiliated with or endorsed by Nintendo. Build locally from source and verified inputs; no Nintendo ROMs, firmware, logos, or assets are needed. [Homebrew and release policy](docs/homebrew-release-policy.md).

| Midnight Signal (MesenCE 2.2.1) | TURTLE: A Very Slow Journey |
| :---: | :---: |
| ![Midnight Signal Title in MesenCE 2.2.1](docs/captures/mesen_ms_e1_title.png) | ![TURTLE Slow Journey](docs/captures/turtle_sxrom.png) |
| **Low Water Village (2bpp Memory RPG)** | **PULSE DECK (Endless 2A03 EDM Synth)** |
| ![Low Water Village](docs/captures/low_water_sxrom.png) | ![PULSE DECK 2A03 EDM Synth](docs/captures/pulse_deck_sxrom.png) |

*Native 256x240 PPU frames upscaled 3x nearest-neighbor to 768x720 (MesenCE 2.2.1 and internal cycle-accurate emulator; not physical CRT photos). Browse all 17 cartridges, including Ricoh Agent Studio and Nowhere AM, in the [Capture Gallery](docs/captures.md).*

## Highlights

- **Playable NES cartridges:** *Midnight Signal* (2-act lighthouse radio mystery, EN/JA), *PULSE DECK* (endless 4-channel 2A03 House/Trance/Chill/Techno synth with 808 kick & smooth envelopes dynamically mutated by the live LLM), *Ricoh Agent Studio* (on-cart D-pad keyboard, `tok512` encoder, live 60 Hz thinking progress bar, System Prompt Maker, `$4011` read-aloud voice, and `STD`/`JOKE`/`POEM`/`TALE` benchmarks), *TURTLE* (cozy multi-day pond journey), *Low Water Village* (memory-reactive RPG), *Nowhere AM* (procedural spoken radio), and *Intermission Club* (2-room comedy showcase).
- **Reusable 6502 Game-AI Kit & Agentic Game Maker:** A versioned assembly runtime (`src/runtime/ricohlm_rt.inc`) shared across 12 standalone cartridges, paired with `ricohlm-cli game-maker` and [skills/ricohlm-game-maker/SKILL.md](skills/ricohlm-game-maker/SKILL.md) so local coding models (Ollama, LM Studio, llama.cpp) or OpenRouter can scaffold, verify, auto-repair, and screenshot new 6502 LLM NES games. Start with [docs/kit-guide.md](docs/kit-guide.md).
- **Verified parity & frontier research:** Bit-exact int8 inference (`64.45 cycles/MAC`, `PPL 5.707`, 0 residual saturations) verified in `sim65`, our Rust NES 2.0 emulator, and official **MesenCE 2.2.1**. Physical NTSC NES board proof is tracked in [Issue #3](https://github.com/pueo-labs/ricohlm/issues/3).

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

# Run the full verification suite across all 17 ROMs
cargo test --manifest-path tools/ricohlm-cli/Cargo.toml
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- all
```

## Core Constraints

- **6502 assembly on cart:** All ROM code is hand-written ca65 assembly plus converted data tables, enforced by a pure-6502 auditor (`tools/audit/auditor.s`).
- **Period hardware only:** Commercial MMC1 (SXROM) or MMC5 (EWROM) register maps and stock 2A03 audio.
- **No committed binaries:** ROMs, weights, and saves stay out of git and releases.

## Documentation

- [Designing games with a model on the console](docs/model-game-design.md) - worked examples, hardware tradeoffs, and tests for whether the model improves play
- [Capture Gallery](docs/captures.md) - screenshots across all 17 cartridges and MesenCE 2.2.1
- [6502 Game-AI Kit Guide](docs/kit-guide.md) - runtime ABI, memory map, VBlank rules, and Notice Board starter
- [Verification Receipts](docs/verification.md) - T0-T3 parity, MesenCE 2.2.1, `MS02` power-loss cuts, preflight, playtest & speedrun
- [Harness & Evals](docs/harness-and-evals.md) - held-out PPL/BPB, 70-token throughput, decoding bake-off, KV-prefix cache, constrained agent
- [Next Frontier](docs/next-frontier.md) - V2 6502-co-designed BitNet b1.58 / T-MAC LUT-GEMV, agentic NES architecture, and 2A03 speech
- [Architecture](docs/architecture.md) | [Math](docs/math.md) | [Research](docs/research.md) | [Prior Art](docs/prior-art.md) | [Roadmap](ROADMAP.md) | [Principles](PRINCIPLES.md)

## License

Apache 2.0 ([LICENSE](LICENSE)). Independent homebrew project, not affiliated with or endorsed by Nintendo. Upstream model files (`stories260K.bin`, `tok512.bin`) are separate MIT-licensed inputs not redistributed here.
