# ricohlm

**A real open-weight transformer running on a 1985 NES cartridge in 100% hand-written 6502 assembly, with 100% Rust host tooling (zero Python).**

The stock 1.79 MHz Ricoh 2A03 runs the unmodified TinyStories `stories260K` Llama checkpoint in int8 on period commercial mapper hardware (SXROM/MMC1 or EWROM/MMC5), with no cloud API, no MCU, and no FPGA coprocessor. Measured on compiled ROMs at **11.5-16.2 seconds time-to-first-token (TTFT)** and **15.1-21.9 seconds per token**, `ricohlm` leans directly into that pace: pairing a 60 Hz deterministic 6502 supervisor with bounded live LLM bursts, battery-backed memory, constrained decoding, and stock-2A03 `$4011` DAC speech to enable genuinely new slow-AI and agentic NES gameplay that never existed before.

> **Independent homebrew, made with love for the NES.** NES and Famicom describe compatibility only; Ricohlm is not affiliated with or endorsed by Nintendo. Build the original project locally from source and verified inputs. No Nintendo ROMs, firmware, logos, or assets are needed. [Homebrew and release policy](docs/homebrew-release-policy.md).

| Midnight Signal (MesenCE 2.2.1, 2bpp Lighthouse) | TURTLE: A Very Slow Journey (`TR01` Multi-Day Pond) | Nowhere AM (`NA01` + `$4011` 7-Bit DAC Speech) | Stock MMC5 Inspector (MesenCE 2.2.1, Top-4 Q9) |
| :---: | :---: | :---: | :---: |
| ![MesenCE Midnight Signal Title](docs/captures/mesen_ms_e1_title.png) | ![TURTLE Slow Journey](docs/captures/turtle_sxrom.png) | ![Nowhere AM Radio](docs/captures/nowhere_am_sxrom.png) | ![MesenCE MMC5 Inspector](docs/captures/mesen_mmc5_inspector.png) |

*All 15 cartridge captures (MesenCE 2.2.1 and internal cycle-accurate Rust emulator; not physical CRT photographs) live in the [Visual Capture Gallery](docs/captures.md).*

---

## Choose Your Starting Path

### 1. Play Midnight Signal or TURTLE
- **Midnight Signal (`midnight-sxrom`, `midnight-mmc5`, `midnight-ja`):** A 2-act coastal lighthouse radio mystery ("Correction for the Record") with a 2x2 solvable discrepancy, 2bpp phosphor pixel art, bounded 4-token live 6502 bursts (`B` cancels cleanly with 0 stale tokens), interruption-safe dual-slot `MS02` battery saves, and an instant `RADIO AI: OFF` authored mode. Verified end-to-end across 8/8 cases in independent **MesenCE 2.2.1**.
- **TURTLE: A Very Slow Journey (`turtle`):** A cozy multi-day pond journey built for the 6502's 15-22 s/token pace. Waddle across a 2bpp lily-pad pond at 60 Hz (`L/R`), nibble clover (`UP`), tuck into your shell (`DOWN`), and press `A` for a slow live 6502 pond thought while `TR01` battery SRAM tracks your journey across days.
- **Controls (Midnight Signal):** `A`/`START` confirm, `UP`/`DOWN` pick or toggle `RADIO AI`, `LEFT`/`RIGHT` tune channel/seed, `B` green/amber or skip live burst, `SELECT` Model Inspector.

### 2. Build Your Own 6502 AI Cartridge
Use the hardened, versioned 6502 Game-AI Runtime ABI (`src/runtime/ricohlm_rt.inc`, `RICOHLM_ABI_VER = $01`) proven across **10 independent example and prototype cartridges** under `examples/`:
- **Minimal template:** Edit the clearly marked `BEGIN / END EDITABLE SCENE DATA` block in [examples/notice_board/notice_board.inc](examples/notice_board/notice_board.inc) and rebuild with `ricohlm-cli build --target notice-board`.
- **Full catalog:** `notice-board`, `museum` (logic puzzle), `comet-dispatch` (60 Hz orbital action), `signal-chat` (Midnight Desk with motif conditioning), `prompt-painter` (generative tile scenes), `signal-voice` (2A03 phoneme synth), `intermission-club` (2-room comedy showcase), `low-water` (memory-reactive RPG village), `nowhere-am` (procedural radio + `$4011` 7-bit DAC formant speech), and `turtle`.
- Read [docs/kit-guide.md](docs/kit-guide.md) for the exact ABI lifecycle, memory map, and VBlank rules.

### 3. Inspect the Transformer, Evals & Next Frontier
- **Stock Terminals (`stock-sxrom`, `stock-mmc5`):** Watch real-time Top-4 Q9 logits, KV-cache bank usage, and CRC-16 parity live on an NES screen (`SELECT` toggles Terminal <-> Model Inspector).
- **Deep ML & Agentic Evals:** [docs/harness-and-evals.md](docs/harness-and-evals.md) & [docs/eval-receipts.json](docs/eval-receipts.json) document held-out PPL/BPB, 70-token all-4-RAM-bank stress telemetry, `Min-P + DRY` decoding, 6502 phase profiling, `RKV1` KV-prefix caching (`3.60x`), and constrained Q9 agent dispatch (`4/4` valid vs `0/1` unconstrained JSON).
- **Next Frontier Research:** [docs/next-frontier.md](docs/next-frontier.md) maps V2 6502-co-designed BitNet b1.58 ternary T-MAC LUT-GEMV (~6 cyc/MAC, 0.5-1.0+ tok/s), late-2026 agentic NES patterns (Write/Select/Compress/Isolate, ROM KV-Cache Skills, PRG-RAM Bot Teams), and the 4-tier stock-2A03 speech hierarchy.

---

## Quickstart (100% Rust Host, Zero Python)

Prerequisites: pinned `ca65`, `ld65`, `sim65` (cc65 toolchain), `cargo` (Rust), and local copies of `models/stories260K.bin` and `models/tok512.bin` (MIT, [karpathy/tinyllamas](https://huggingface.co/karpathy/tinyllamas/tree/main/stories260K), SHA-256 verified offline).

```bash
# 1. Read-only environment + input SHA-256 check
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- \
  doctor --model models/stories260K.bin --tokenizer models/tok512.bin

# 2. Build & preflight-verify a cartridge into a clean directory (non-clobber default)
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- \
  build --target midnight-sxrom \
  --model models/stories260K.bin --tokenizer models/tok512.bin \
  --out build/out

# 3. Run offline deep ROM preflight, zero-cost playtest/speedrun, or the full 15-ROM pipeline
cargo test --manifest-path tools/ricohlm-cli/Cargo.toml
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- all
```

Additional CLI verbs: `inspect`, `rom-check`, `pack`, `convert`, `foundry`, `run` (local bit-exact transformer + `RKV1` KV-prefix cache), `agent` (constrained Q9 tool-calling harness), `eval`, `playtest`, `speedrun`, `mesen-verify`, `mesen-midnight`.

---

## Headline Measured Telemetry (T1+T2 Bit-Exact, Zero Residual Saturations)

| Metric | Measured Result | Tier / Scope |
| :--- | :--- | :--- |
| Held-out fidelity (8 passages, 394 pos) | Int8 **PPL `5.707`** vs Float32 `5.721` (`dPPL = -0.014`), **94.92% Top-1**, **100.00% Top-5**, `0` sat | T3 / Eval 1 |
| Stock 6502 inner MAC (`matvec_qsq`) | **`64.45 cycles/MAC`** (self-modified `abs,Y` quarter-squares) | T0 (`sim65 -c`) |
| 70-token 4-bank throughput (SXROM) | **`16.19 s` TTFT**, **`21.87 s/tok`** (`0.0457 tok/s`), `CRC=0x7CA3`, worst NMI `2,182` cyc | T2 / Eval 2 |
| 70-token 4-bank throughput (MMC5) | **`11.49 s` TTFT**, **`15.08 s/tok`** (`0.0663 tok/s`, **`1.45x`** faster), worst NMI `2,202` cyc | T2 / Eval 2 |
| Midnight Signal interactive NMI budget | **`1,247` cyc** (SXROM), **`1,252` cyc** (MMC5), **`366` cyc** (`MODEL OFF`/JA) (`< 2,273` NTSC VBlank) | T2 / Wave 21 |
| Independent MesenCE 2.2.1 verification | **10/10** Stock SXROM+MMC5 (`#5`) + **8/8** Midnight Signal full-game + `MS02` reload (`#19`) | External Emu |
| Context & agentic harness | **`3.60x`** `RKV1` KV-prefix speedup; **`4/4`** constrained Q9 agent dispatch vs `0/1` unconstrained JSON | Eval 5 |

*Physical NTSC NES/Famicom cartridge testing remains tracked in [Issue #3](https://github.com/pueo-labs/ricohlm/issues/3) and is not claimed until recorded on real hardware.*

---

## The Language & Hardware Rule

- **100% 6502 assembly on cart:** Every byte of all 15 ROMs comes from hand-written ca65 assembly in `src/` and `examples/` plus converter-generated data tables. No C, no cc65 runtime, no third-party 6502 code. Enforced by our pure-6502 auditor (`tools/audit/auditor.s`) running under `sim65`.
- **100% Rust on host:** All build, conversion, emulation, preflight, playtest, speedrun, eval, and audit tools live in `tools/ricohlm-cli/` (zero Python, zero `unsafe`).
- **Period hardware only:** Commercial MMC1 (SXROM) or MMC5 (EWROM) register maps and stock 2A03 audio (`$4000-$4015`) only.
- **No committed binaries:** Weights, ROMs, and SRAM images are never committed to git or attached to GitHub releases.

---

## Documentation Index

- [docs/captures.md](docs/captures.md): Visual capture gallery across all 15 ROMs and MesenCE 2.2.1.
- [docs/verification.md](docs/verification.md): Full T0-T3, MesenCE 2.2.1 (`#5`/`#19`), `MS02` power-loss cuts (`#21`), `rom-check` (`#29`), and `playtest`/`speedrun` (`#25`) receipts.
- [docs/kit-guide.md](docs/kit-guide.md): Reusable 6502 Game-AI Runtime ABI (`#22`), Notice Board customization (`#23`), and cartridge contract.
- [docs/harness-and-evals.md](docs/harness-and-evals.md) & [docs/eval-receipts.json](docs/eval-receipts.json): ML benchmarks, decoding bake-off, cycle profile, KV-prefix caching, and constrained agent receipts.
- [docs/next-frontier.md](docs/next-frontier.md): 6502-co-designed BitNet b1.58 / T-MAC LUT-GEMV, late-2026 agentic NES architecture, and 4-tier `$4011` DAC speech hierarchy.
- [docs/architecture.md](docs/architecture.md), [docs/math.md](docs/math.md), [docs/research.md](docs/research.md), [docs/prior-art.md](docs/prior-art.md), [ROADMAP.md](ROADMAP.md), [PRINCIPLES.md](PRINCIPLES.md), [docs/homebrew-release-policy.md](docs/homebrew-release-policy.md).

## Independent Homebrew & License

Ricohlm is an independent homebrew project, not affiliated with, sponsored by, endorsed by, or licensed by Nintendo. NES and Famicom name compatibility targets only. Project code is licensed under Apache 2.0 ([LICENSE](LICENSE)). Upstream model/tokenizer files (`stories260K.bin`, `tok512.bin`) are separate MIT-licensed inputs not redistributed by this repository.
