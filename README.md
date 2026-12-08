# ricohlm

**A real open-weight transformer running on a 1985 NES cartridge in 100% hand-written 6502 assembly.**

The stock 1.79 MHz Ricoh 2A03 runs the unmodified TinyStories `stories260K` Llama checkpoint in int8 on period commercial mapper hardware (SXROM/MMC1 or EWROM/MMC5), with no cloud service, no MCU, and no FPGA coprocessor. Measured on compiled ROMs at roughly **11.5-16.2 seconds time-to-first-token** and **15.1-21.9 seconds per token**, `ricohlm` designs directly around that pace: pairing a responsive 60 Hz 6502 supervisor with bounded live LLM bursts, battery-backed memory, constrained decoding, and stock-2A03 `$4011` DAC speech to open up slow-AI and agentic NES gameplay that never existed before.

> **Independent homebrew, made with love for the NES.** NES and Famicom describe compatibility only; Ricohlm is not affiliated with or endorsed by Nintendo. Build the original project locally from source and verified inputs. No Nintendo ROMs, firmware, logos, or assets are needed. [Homebrew and release policy](docs/homebrew-release-policy.md).

| Midnight Signal (MesenCE 2.2.1, 2bpp Lighthouse) | TURTLE: A Very Slow Journey (`TR01` Multi-Day Pond) | Nowhere AM (`NA01` + `$4011` 7-Bit DAC Speech) | Stock MMC5 Inspector (MesenCE 2.2.1, Top-4 Q9) |
| :---: | :---: | :---: | :---: |
| ![MesenCE Midnight Signal Title](docs/captures/mesen_ms_e1_title.png) | ![TURTLE Slow Journey](docs/captures/turtle_sxrom.png) | ![Nowhere AM Radio](docs/captures/nowhere_am_sxrom.png) | ![MesenCE MMC5 Inspector](docs/captures/mesen_mmc5_inspector.png) |

*See all 15 cartridge captures (MesenCE 2.2.1 and internal emulator; not physical CRT photographs) in the [Visual Capture Gallery](docs/captures.md).*

---

## Start Here

- **Play Midnight Signal or TURTLE:**
  - **Midnight Signal** (`midnight-sxrom`, `midnight-mmc5`, `midnight-ja`): a 2-act coastal lighthouse radio mystery with 2bpp phosphor art, bounded 4-token live 6502 bursts (`B` cancels cleanly with 0 stale tokens), dual-slot `MS02` battery saves, and an instant authored-only mode. Verified end-to-end across 8/8 cases in independent **MesenCE 2.2.1**.
  - **TURTLE: A Very Slow Journey** (`turtle`): a cozy multi-day pond journey designed for 15-22 s/token play. Waddle across a 2bpp lily-pad pond at 60 Hz (`L/R`), nibble clover (`UP`), tuck into your shell (`DOWN`), and press `A` for a slow live 6502 pond thought while battery SRAM tracks your days.
- **Build Your Own NES AI Cartridge:**
  - Reuse the versioned 6502 Game-AI Runtime (`src/runtime/ricohlm_rt.inc`) proven across 10 independent cartridges under `examples/`: `notice-board`, `museum`, `comet-dispatch`, `signal-chat` (Midnight Desk), `prompt-painter`, `signal-voice`, `intermission-club`, `low-water`, `nowhere-am`, and `turtle`.
  - Start by editing the marked scene block in [examples/notice_board/notice_board.inc](examples/notice_board/notice_board.inc) and following [docs/kit-guide.md](docs/kit-guide.md).
- **Inspect the Transformer & Frontier Research:**
  - Boot the stock dual-mapper terminals (`stock-sxrom`, `stock-mmc5`) and press `SELECT` for the live Top-4 Q9 logit inspector (`64.45 cycles/MAC`, `PPL 5.707`, 0 residual saturations).
  - Read [docs/harness-and-evals.md](docs/harness-and-evals.md) for full ML/systems benchmarks and [docs/next-frontier.md](docs/next-frontier.md) for V2 6502-co-designed BitNet b1.58 / T-MAC LUT-GEMV and late-2026 agentic NES patterns.

---

## Quickstart

Prerequisites: pinned `ca65`, `ld65`, `sim65` (cc65), `cargo` (Rust), and local copies of `models/stories260K.bin` and `models/tok512.bin` (MIT, [karpathy/tinyllamas](https://huggingface.co/karpathy/tinyllamas/tree/main/stories260K)).

```bash
# 1. Check local tools and verified input hashes
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- \
  doctor --model models/stories260K.bin --tokenizer models/tok512.bin

# 2. Build and preflight-verify a cartridge into a clean directory
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- \
  build --target midnight-sxrom \
  --model models/stories260K.bin --tokenizer models/tok512.bin \
  --out build/out

# 3. Run the full verification pipeline across all 15 ROMs
cargo test --manifest-path tools/ricohlm-cli/Cargo.toml
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- all
```

---

## Core Rules

- **6502 assembly on cart:** Every byte of every ROM comes from hand-written ca65 assembly in `src/` and `examples/` plus converter-generated tables. No C, no cc65 runtime, no third-party 6502 code. Enforced by a pure-6502 auditor (`tools/audit/auditor.s`) under `sim65`.
- **Period silicon only:** Commercial MMC1 (SXROM) or MMC5 (EWROM) register maps and stock 2A03 audio (`$4000-$4015`). Physical NTSC NES/Famicom board testing remains tracked in [Issue #3](https://github.com/pueo-labs/ricohlm/issues/3).
- **No committed binaries:** Weights, ROMs, and saves are never committed to git or attached to releases.

---

## Documentation

- [Visual Capture Gallery](docs/captures.md) - screenshots across all 15 cartridges and MesenCE 2.2.1.
- [Verification Receipts](docs/verification.md) - T0-T3 parity, MesenCE 2.2.1 (`#5`/`#19`), `MS02` power-loss cuts (`#21`), `rom-check` (`#29`), and `playtest`/`speedrun` (`#25`).
- [6502 Game-AI Kit Guide](docs/kit-guide.md) - runtime ABI (`#22`), memory map, VBlank rules, and Notice Board customization (`#23`).
- [Harness & Evals](docs/harness-and-evals.md) & [Eval Receipts](docs/eval-receipts.json) - held-out PPL/BPB, 70-token 4-bank throughput, `Min-P`/`DRY`, cycle profile, KV-prefix caching, and constrained Q9 agent harness.
- [Next Frontier](docs/next-frontier.md) - 6502-co-designed BitNet b1.58 / T-MAC LUT-GEMV, late-2026 agentic NES architecture, and 4-tier `$4011` DAC speech.
- [Architecture](docs/architecture.md), [Math](docs/math.md), [Research](docs/research.md), [Prior Art](docs/prior-art.md), [Roadmap](ROADMAP.md), [Principles](PRINCIPLES.md), [Homebrew Release Policy](docs/homebrew-release-policy.md).

## License

Ricohlm is an independent homebrew project, not affiliated with, sponsored by, endorsed by, or licensed by Nintendo. NES and Famicom name compatibility targets only. Project code is licensed under Apache 2.0 ([LICENSE](LICENSE)). Upstream model/tokenizer files (`stories260K.bin`, `tok512.bin`) are separate MIT-licensed inputs not redistributed by this repository.
