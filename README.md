# ricohlm

**A real open-weight transformer for the NES, implemented 100% on-cart in ca65 6502 assembly with 100% Rust host tooling (zero Python).** The Ricoh 2A03 runs the unmodified TinyStories `stories260K` checkpoint in int8 on period mapper hardware (SXROM/MMC1 or EWROM/MMC5), with no cloud service, external compute, or modern coprocessor.

> **Independent homebrew, made with love for the NES.** NES and Famicom describe compatibility only; Ricohlm is not affiliated with or endorsed by Nintendo. Build the original project locally from source and verified inputs. No Nintendo ROMs, firmware, logos, or assets are needed. [Homebrew and release policy](docs/homebrew-release-policy.md).

**Current status:** Verified across 11 compiled NES 2.0 ROM targets in `sim65`, our pure-Rust cycle-accurate NES 2.0 emulator, and the independent external desktop emulator **MesenCE 2.2.1** (both SXROM and fixed MMC5 Mode 3 pass strict `token-only` + `controller` replay and 6/6 fail-closed negative controls). Only physical NTSC NES/Famicom board testing ([#3](https://github.com/pueo-labs/ricohlm/issues/3)) remains open. See [Verification Receipts](docs/verification.md), [Harness & Eval Report](docs/harness-and-evals.md), and [Roadmap](ROADMAP.md).

## Independent MesenCE 2.2.1 Captures (Stock SXROM & Fixed MMC5 Mode 3)

Captured directly from official headless **MesenCE 2.2.1** during zero-injection controller replay (`test/emu/mesen_verify.lua`, `RICOHLM_MODE=controller`, proving live `SELECT` Terminal <-> Inspector switching and `B` Warm Amber palette on real 2C02 PPU emulation; not physical CRT photographs):

| MesenCE 2.2.1 SXROM (Terminal, Amber) | MesenCE 2.2.1 SXROM (Inspector, Top-4 Q9) | MesenCE 2.2.1 MMC5 (Terminal, Amber) | MesenCE 2.2.1 MMC5 (Inspector, Top-4 Q9) |
| :---: | :---: | :---: | :---: |
| ![MesenCE SXROM Terminal](docs/captures/mesen_sxrom_terminal.png) | ![MesenCE SXROM Inspector](docs/captures/mesen_sxrom_inspector.png) | ![MesenCE MMC5 Terminal](docs/captures/mesen_mmc5_terminal.png) | ![MesenCE MMC5 Inspector](docs/captures/mesen_mmc5_inspector.png) |

## Internal Rust Emulator Captures (Games & Research Carts)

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

# 4. Run full ML & systems evals (held-out PPL/BPB, 70-tok stress, Min-P+DRY bake-off, cycle profile, KV-prefix, agent)
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- eval --out docs/eval-receipts.json

# 5. Run local bit-exact inference or the constrained Q9 logit-guided agent
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- run --prompt "One sunny day," --max-tokens 24 --rep-pen
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- agent --max-turns 4
```

## Headline Measured Telemetry (T1+T2 Bit-Exact, Zero Residual Saturations)

- **Held-out language fidelity (8 TinyStories passages, 394 pos):** Int8 6502 **PPL `5.707`** vs Float32 `5.721` (`dPPL = -0.014`), **94.92% Top-1**, **100.00% Top-5**, mean KL `0.008199` nats, **0 saturations**.
- **6502 inner-loop speed (`sim65 -c`):** Self-modified `abs,Y` quarter-squares measured at **`64.45 cycles/MAC`** (down from `103.8` spike / `68.45` prior).
- **70-token all-4-PRG-RAM-bank throughput (compiled ROMs, `CRC=0x7CA3`):**
  - **SXROM (Mapper 1):** `16.19 s` TTFT, `21.87 s/tok` mean (`0.0457 tok/s`), worst NMI `2,182` cyc (`< 2,273` NTSC VBlank).
  - **MMC5 (Mapper 5, sign-split `$5205/$5206`):** `11.49 s` TTFT, `15.08 s/tok` mean (`0.0663 tok/s`, **`1.45x` faster**), worst NMI `2,202` cyc.
- **Harness & context engineering:** Bit-exact `RKV1` KV-prefix caching achieves **`3.60x` prefill TTFT speedup**; Q6.9 integer `DRY` cuts 3-gram loops by >55% at `+0.03` oracle PPL; constrained Q9 logit-guided agent achieves **`4/4` (100%)** valid tool dispatch inside `75/84` tokens vs `0/1` unconstrained JSON. See [docs/harness-and-evals.md](docs/harness-and-evals.md).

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
- **Offline Rust Host CLI, Eval Suite & Agent Harness (`tools/ricohlm-cli/`):** `doctor`, `inspect`, `pack`, `convert`, `build`, `foundry`, `run` (with `RKV1` KV-prefix caching), `agent` (constrained Q9 logit-guided tool dispatch), `eval`, `mesen-verify`, and the complete verification suite (`audit`, `t0`, `t3`, `t1t2`, `replay`, `midnight`, `kit`, `research`, `hygiene`, `all`).

## The Language Rule

> 6502 assembly only in the product. Rust only in maintained host tooling. Period mapper chips only.

- **Product:** Every byte of every ROM comes from hand-written ca65 assembly in `src/` and `examples/` plus data tables converted from the checkpoint. No C, no cc65 C runtime, no third-party 6502 libraries. Enforced by the pure-6502 auditor (`tools/audit/auditor.s`) running under `sim65`.
- **Hardware:** MMC1 (SXROM) or MMC5 (EWROM) commercial register maps only. No MCU, FPGA compute engine, or external accelerator.
- **Weights & ROMs:** Never committed to git and never attached to GitHub releases.

## Docs

- [docs/verification.md](docs/verification.md): full T0-T3, MesenCE 2.2.1, controller replay, VBlank, and research-cart verification receipts.
- [docs/harness-and-evals.md](docs/harness-and-evals.md) and [docs/eval-receipts.json](docs/eval-receipts.json): held-out PPL/BPB evals, 6502 per-phase cycle profile, Wave 19 kernel speedups, `Min-P`/`DRY` decoding bake-off, KV-prefix caching, constrained agent harness, and security audit log.
- [ROADMAP.md](ROADMAP.md): wave-by-wave milestones and open physical hardware gate (`#3`).
- [docs/kit-guide.md](docs/kit-guide.md): reusable 6502 transformer runtime ABI, memory map, and integration guide.
- [docs/architecture.md](docs/architecture.md) and [docs/math.md](docs/math.md): hardware bank layout, int8 math format, bounds, and cycle model.
- [docs/research.md](docs/research.md), [docs/prior-art.md](docs/prior-art.md), [PRINCIPLES.md](PRINCIPLES.md), [AGENTS.md](AGENTS.md).
- [docs/homebrew-release-policy.md](docs/homebrew-release-policy.md): independent homebrew scope and artifact policy.

## Independent Homebrew & License

Ricohlm is an independent homebrew project, not affiliated with, sponsored by, endorsed by, or licensed by Nintendo. NES and Famicom name compatibility targets only. Project code is licensed under Apache 2.0 ([LICENSE](LICENSE)). Upstream model/tokenizer files (`stories260K.bin`, `tok512.bin`) are separate MIT-licensed inputs not redistributed by this repository.
