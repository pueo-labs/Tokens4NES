# ricohlm

**A real open-weight transformer for the NES, implemented 100% on-cart in ca65 6502 assembly with 100% Rust host tooling (zero Python).** The Ricoh 2A03 runs the unmodified TinyStories `stories260K` checkpoint in int8 on period mapper hardware (SXROM/MMC1 or EWROM/MMC5), with no cloud service, external compute, or modern coprocessor.

**Current status:** Tested in `sim65` and the pure-Rust cycle-accurate NES 2.0 emulator across 11 compiled ROM targets (stock dual-mapper terminals, Midnight Signal EN/JA, 3 kit reference games, and 3 companion research carts). Physical console testing ([#3](https://github.com/pueo-labs/ricohlm/issues/3)) and external desktop MesenCE 2.2.1 re-verification of the fixed MMC5 Mode 3 ROM ([#5](https://github.com/pueo-labs/ricohlm/issues/5)) remain separate open gates. See [Verification Receipts](docs/verification.md) and [Roadmap](ROADMAP.md).

## Real Emulator Captures

All images below are exact 256x240 RGB24 PPU frames rendered directly from the compiled NES 2.0 ROMs by our pure-Rust cycle-accurate NES 2.0 emulator (`ricohlm-cli`, NTSC phosphor green `$0F/$1A/$2A/$3A` or warm amber `$0F/$17/$27/$37` on true black; not physical CRT photographs).

| Midnight Signal (EN, SXROM Title) | Midnight Signal (EN, Live Burst) | Midnight Signal (EN, Model Inspector) | Midnight Signal (JA Kana-First UI, SXROM) |
| :---: | :---: | :---: | :---: |
| ![Midnight Signal Title EN](docs/captures/midnight_signal_title_en.png) | ![Midnight Signal Live Burst EN](docs/captures/midnight_signal_live_burst_en.png) | ![Midnight Signal Inspector EN](docs/captures/midnight_signal_inspector_en.png) | ![Midnight Signal JA Act 1](docs/captures/midnight_signal_act1_ja.png) |

| Prompt Painter (Lighthouse / Storm, SXROM) | Prompt Painter (Harbor / Clear, SXROM) | Signal Chat (Original Host Desk, SXROM) | Signal Voice (6502 Phoneme Synth, SXROM) |
| :---: | :---: | :---: | :---: |
| ![Prompt Painter Lighthouse Storm](docs/captures/prompt_painter_lighthouse.png) | ![Prompt Painter Harbor Clear](docs/captures/prompt_painter_harbor.png) | ![Signal Chat](docs/captures/signal_chat_sxrom.png) | ![Signal Voice](docs/captures/signal_voice_sxrom.png) |

| Village Notice Board (Kit Example, SXROM) | Museum of Missing Things (Kit Puzzle, SXROM) | Comet Dispatch (60 Hz Kit Game, SXROM) |
| :---: | :---: | :---: |
| ![Village Notice Board](docs/captures/notice_board_sxrom.png) | ![Museum of Missing Things](docs/captures/museum_sxrom.png) | ![Comet Dispatch](docs/captures/comet_dispatch_sxrom.png) |

> **Honest scope notes:** `midnight_signal_ja_sxrom.nes` ships an authored 8x8 kana-first Japanese UI while live `stories260K` generation remains ASCII English. `prompt_painter_sxrom.nes` pairs deterministic 8x8 tile-scene grammar with live `stories260K` variation (not neural image diffusion). `signal_voice_sxrom.nes` synthesizes live generated ASCII text via a pure-6502 2A03 Pulse/Triangle/Noise formant/phoneme engine serialized after inference (no DMC controller glitches, no external synth chip).

## Quickstart (100% Rust Host, Zero Python)

Prerequisites: pinned `ca65`, `ld65`, `sim65` (cc65 toolchain), `cargo` (Rust), and local copies of `models/stories260K.bin` and `models/tok512.bin` (MIT, [karpathy/tinyllamas](https://huggingface.co/karpathy/tinyllamas/tree/main/stories260K), SHA-256 verified offline by `ricohlm-cli`).

```bash
# 1. Read-only environment check
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- doctor

# 2. Build & verify a single ROM target (convert -> ca65 -> ld65 -> NES 2.0 inspect)
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- \
  build --target midnight-sxrom \
  --model models/stories260K.bin --tokenizer models/tok512.bin \
  --out build --force

# 3. Run the entire end-to-end verification suite (audit, 11 ROMs, T0, T3, T1/T2, replays, foundry, hygiene)
cargo test --manifest-path tools/ricohlm-cli/Cargo.toml
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- all
```

Available `--target` values: `stock-sxrom`, `stock-mmc5`, `midnight-sxrom`, `midnight-mmc5`, `midnight-ja`, `notice-board`, `museum`, `comet-dispatch`, `signal-chat`, `prompt-painter`, `signal-voice`.

## What Ships in This Repository

- **Stock Inference Terminals (`src/rom_sxrom.s`, `src/rom_mmc5.s`):** Dual-mapper `stories260K` terminals (SXROM with mirrored fixed banks 15 & 31; MMC5 with Mode 3 `$FFE0` power-on boot stub and `$5205/$5206` multiplier), Story Terminal + `SELECT`-toggled Model Inspector, Green/Amber phosphor palettes, and deterministic LFSR Top-K/Temp decoding.
- **Midnight Signal (`src/game/midnight_signal.inc`):** Complete 2-path NES adventure in English (SXROM + MMC5) and kana-first Japanese UI (SXROM) with bounded 4-token live bursts, safe layer-boundary `B`-cancel, 2 earned endings, separate World/Narration seeds, `"MS01"` battery save + corrupt-save recovery, and instant `MODEL: OFF` mode.
- **Reusable 6502 Game-AI Kit (`src/runtime/ricohlm_rt.inc` & [docs/kit-guide.md](docs/kit-guide.md)):** Versioned 6502 runtime ABI (`RICOHLM_ABI_VER = $01`) proven across 6 independent consumer cartridges under `examples/`:
  - `examples/notice_board/` - Village Notice Board (minimal kit integration example).
  - `examples/museum/` - Museum of Missing Things (deterministic logic puzzle, zero model authority over clues/answer).
  - `examples/comet_dispatch/` - Comet Dispatch (60 Hz real-time orbital routing + serial intermission radio sign-off).
  - `examples/signal_chat/` - Midnight Desk (compact original-character controller chat mode with `[LIVE]` vs `[AUTH]` labels and explicit context cap).
  - `examples/prompt_painter/` - NES Prompt Painter (hand-authored 8x8 tile atlas + deterministic scene grammar modulated by live `stories260K` tokens).
  - `examples/signal_voice/` - Signal Voice (Stage A authored 2A03 cue + Stage B pure-6502 2A03 formant/phoneme synth over live generated text).
- **Offline Rust Host CLI & Custom Cart Foundry (`tools/ricohlm-cli/`):** `doctor`, `inspect`, `pack`, `convert`, `build`, `foundry` (`prepare`, `smoke-export`, `eval` for custom `stories260K`-geometry checkpoints), and the complete verification suite (`audit`, `t0`, `t3`, `t1t2`, `replay`, `midnight`, `kit`, `research`, `hygiene`, `all`).

## The Language Rule

> 6502 assembly only in the product. Rust only in maintained host tooling. Period mapper chips only.

- **Product:** Every byte of every ROM comes from hand-written ca65 assembly in `src/` and `examples/` plus data tables converted from the checkpoint. No C, no cc65 C runtime, no third-party 6502 libraries. Enforced by the pure-6502 auditor (`tools/audit/auditor.s`) running under `sim65`.
- **Hardware:** MMC1 (SXROM) or MMC5 (EWROM) commercial register maps only. No MCU, FPGA compute engine, or external accelerator.
- **Weights & ROMs:** Never committed to git and never attached to GitHub releases.

## Docs

- [docs/verification.md](docs/verification.md): full T0-T3, controller replay, VBlank, and research-cart verification receipts.
- [ROADMAP.md](ROADMAP.md): wave-by-wave milestones and open gates (`#3`, `#5`).
- [docs/kit-guide.md](docs/kit-guide.md): reusable 6502 transformer runtime ABI, memory map, and integration guide.
- [docs/architecture.md](docs/architecture.md) and [docs/math.md](docs/math.md): hardware bank layout, int8 math format, bounds, and cycle model.
- [docs/research.md](docs/research.md), [docs/prior-art.md](docs/prior-art.md), [PRINCIPLES.md](PRINCIPLES.md), [AGENTS.md](AGENTS.md).
- [docs/homebrew-release-policy.md](docs/homebrew-release-policy.md): independent homebrew scope and artifact policy.

## Independent Homebrew & License

Ricohlm is an independent homebrew project, not affiliated with, sponsored by, endorsed by, or licensed by Nintendo. NES and Famicom name compatibility targets only. Project code is licensed under Apache 2.0 ([LICENSE](LICENSE)). Upstream model/tokenizer files (`stories260K.bin`, `tok512.bin`) are separate MIT-licensed inputs not redistributed by this repository.
