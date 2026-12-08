# ricohlm

**A real open-weight transformer, running on a real NES cartridge, in 100% 6502 assembly.** ricohlm runs the open TinyStories `stories260K` checkpoint, converted to int8 with no training, on period mapper hardware: the Ricoh 2A03 does every multiply (or the MMC5's stock 8x8 multiplier on EWROM), the cartridge holds the weights, and a host integer reference verifies every layer and every token.

```
> be 2A03
> one 6502 core at 1.79 MHz
> no multiply instruction
> 2 KB of RAM
> asked to run a transformer
> mfw it is just a lot of adds
```

**Status: Waves 1-11 implemented and verified in `sim65` and the headless cycle-accurate NES 2.0 harness; physical console proof ([#3](https://github.com/pueo-labs/ricohlm/issues/3)) and independent MesenCE 2.2.1 desktop re-run ([#5](https://github.com/pueo-labs/ricohlm/issues/5)) remain separate, open gates.** Every speed, VBlank, and parity figure below is labeled with its exact parity tier and measurement environment. No physical-hardware claim is made until Stage 6 runs on real NES/Famicom silicon.

## Real Gameplay & Kit Captures

All captures below are exact 256x240 RGB24 PPU frames rendered by the actual compiled NES 2.0 ROMs in the headless cycle-accurate NES 2.0 harness (`test/emu/nes_harness.c`, NTSC phosphor green `$0F/$1A/$2A/$3A` or warm amber `$0F/$17/$27/$37` on true black; not physical CRT photographs).

| Midnight Signal (EN, SXROM Title) | Midnight Signal (EN, Live Burst) | Midnight Signal (EN, Model Inspector) |
| :---: | :---: | :---: |
| ![Midnight Signal Title EN](docs/captures/midnight_signal_title_en.png) | ![Midnight Signal Live Burst EN](docs/captures/midnight_signal_live_burst_en.png) | ![Midnight Signal Inspector EN](docs/captures/midnight_signal_inspector_en.png) |

| Midnight Signal (JA Kana-First UI, SXROM) | Village Notice Board (Kit Example, SXROM) | Museum of Missing Things (Kit Puzzle, SXROM) | Comet Dispatch (60 Hz Kit Game, SXROM) |
| :---: | :---: | :---: | :---: |
| ![Midnight Signal JA Act 1](docs/captures/midnight_signal_act1_ja.png) | ![Village Notice Board](docs/captures/notice_board_sxrom.png) | ![Museum of Missing Things](docs/captures/museum_sxrom.png) | ![Comet Dispatch](docs/captures/comet_dispatch_sxrom.png) |

> **Honest localization scope:** `midnight_signal_ja_sxrom.nes` ships an authored 8x8 kana-first Japanese interface (Bank 21 CHR tiles `$80-$FF`) sharing the same interaction contract and controller replay checks. Live generation still runs stock `stories260K` (`tok512.bin`, ASCII English); an authored Japanese UI is not a Japanese model generation claim.

## Verified Receipts (T0, T1, T2, T3 & Controller Replay)

| verification tier | target | status | measured result |
|---|---|---|---|
| Language-rule audit | Pure 6502 `tools/audit/auditor.s` under `sim65` | **PASS** | 0 violations across `src/` and `examples/`; 5/5 planted violations caught |
| Converter parity | Python `convert.py` & Rust `ricohlm-cli convert` | **PASS** | SHA-256 verified; 37/37 generated table/inc files 100% byte-for-byte identical; mean Frobenius err 0.610% |
| **T0** kernel parity | All 6502 kernels (`src/kernels/`) under `sim65 -c` | **PASS** | Bit-for-bit exact; `matvec_qsq` measured **68.46 cycles/MAC** (vs 103.8 baseline) |
| **T3** model fidelity | `int_ref.py` vs `float_ref.py` (240 positions, 5 prompts) | **PASS** | **96.67% top-1**, **0.00482 nats mean KL**, **0.03947 max KL**, **0 saturations** |
| **T1 + T2** Stock SXROM | `ricohlm_sxrom.nes` (Mapper 1, mirrored banks 15 & 31) | **PASS** | 100% layer & token/CRC-16 exact across 5 presets + 65-tok run; **18.51 s/tok** (8-tok) / **22.10 s/tok** (65-tok); worst NMI **1,906 cyc** `[headless NES-2.0 harness]` |
| **T1 + T2** Stock MMC5 | `ricohlm_mmc5.nes` (Mapper 5 Mode 3 boot stub, `$5205/$5206`) | **PASS** | 100% layer & token/CRC-16 exact across 5 presets + 65-tok run; **13.12 s/tok** (8-tok) / **15.35 s/tok** (65-tok), **1.41x-1.44x speedup**; worst NMI **1,911 cyc** `[headless NES-2.0 harness]` |
| Fail-closed pad replay | `test/emu/test_replay_controls.py` (SXROM + MMC5 Mode 3) | **PASS** | Zero-RAM-injection controller replay + `SELECT`/`B` live controls + 4/4 fail-closed negative controls (wrong CRC, swapped rows, timeout, premature end) |
| Midnight Signal EN/JA | `midnight_signal_{sxrom,mmc5,ja_sxrom}.nes` | **PASS** | 2 distinct prompt twists, 2 earned endings, battery SRAM `"MS01"` save + corrupt-save recovery, mid-inference `B`-cancel (0 stale tokens), `MODEL: OFF` instant path; worst NMI **1,778 / 1,755 / 853 cyc** |
| Reusable 6502 Kit & Games | `notice_board`, `museum`, `comet_dispatch` (SXROM) | **PASS** | 3 independent games built Python-free via `ricohlm-cli` on `ricohlm_rt.inc`; bit-exact live tokens, identical puzzle solve (`MM01`) and 60 Hz score (`30/30`, `CD01`) with `MODEL: ON` vs `OFF`; worst NMI **1,434 / 1,906 / 1,363 cyc** |

## What Ships in This Repository (8 Build Targets)

1. **Stock Inference Terminals:** `ricohlm_sxrom.nes` (MMC1/SXROM) and `ricohlm_mmc5.nes` (MMC5/EWROM with Mode 3 `$FFE0` power-on boot stub), featuring dual-view Story Terminal + `SELECT`-toggled Model Inspector, Green/Amber phosphor palette toggle, deterministic LFSR Top-K/Temp sampling, and 2A03 APU cues.
2. **Midnight Signal (Complete 2-Path Adventure):** `midnight_signal_sxrom.nes`, `midnight_signal_mmc5.nes`, and `midnight_signal_ja_sxrom.nes`. Controller-first night-shift radio mystery with separate World Seed & Narration Seed, bounded 4-token live bursts, safe layer-boundary `B`-cancel, 2 earned endings, battery-backed `"MS01"` checkpoint save in `$6F80-$6FFF` (disjoint from the 32 KiB KV cache), and instant `MODEL: OFF` authored play.
3. **Reusable 6502 Game-AI Kit (`src/runtime/ricohlm_rt.inc` & [docs/kit-guide.md](docs/kit-guide.md)):** Versioned 6502 runtime ABI (`RICOHLM_ABI_VER = $01`) proven across 3 completely unrelated consumer ROMs with zero Midnight Signal code copied:
   - `examples/notice_board/`: **Village Notice Board** (minimal kit integration example, 3 boards, B-cancel, authored fallback).
   - `examples/museum/`: **Museum of Missing Things** (3-exhibit logic mystery proving zero model authority over clues/solutions).
   - `examples/comet_dispatch/`: **Comet Dispatch** (60 Hz real-time orbital routing game with serial intermission radio sign-off proving identical 30/30 score with model ON vs OFF).
4. **Offline Python-Free Rust Host CLI (`tools/ricohlm-cli`):** Single maintained Rust utility (`doctor`, `inspect`, `pack`, `convert`, `build`) reproducing all 37 converter output files byte-for-byte with zero Python dependency, zero hidden network calls, and strict overwrite refusal unless `--force` is passed.

## Quickstart (Python-Free Rust CLI)

Prerequisites: `ca65`, `ld65` (cc65 toolchain), `cargo` (Rust), and local copies of `models/stories260K.bin` and `models/tok512.bin` (MIT, [karpathy/tinyllamas](https://huggingface.co/karpathy/tinyllamas), SHA-256 verified by the CLI).

```bash
# 1. Read-only environment check
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- doctor

# 2. Convert weights + assemble + link + verify NES 2.0 header & SXROM mirror
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- \
  build --target midnight-sxrom \
  --model models/stories260K.bin --tokenizer models/tok512.bin \
  --out build --force

# 3. Inspect any built ROM and linker residency
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- \
  inspect build/midnight_signal_sxrom.nes --map build/midnight-sxrom.map

# 4. Extract raw PRG/CHR payloads (dry-run first)
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- \
  pack build/midnight_signal_sxrom.nes --out build/payloads --dry-run
```

Available `--target` values: `stock-sxrom`, `stock-mmc5`, `midnight-sxrom`, `midnight-mmc5`, `midnight-ja`, `notice-board`, `museum`, `comet-dispatch`.

## Full Verification Pipeline (Oracles, Audits & Replays)

Run every audit, converter check, `sim65` T0 kernel test, T3 fidelity gate, all 8 ROM builds, T1/T2 parity, fail-closed controller replays, Midnight Signal EN/JA, all 3 kit games, Rust CLI parity, and repository hygiene in one command:

```bash
python tools/build.py all
```

Individual stages: `audit`, `convert`, `t0`, `t3`, `build`, `t1t2`, `replay`, `midnight`, `kit`, `rust`, `hygiene`.

Toolchain pin: cc65 `V2.19` is the latest tagged release (Nov 2020, [releases](https://github.com/cc65/cc65/releases)) while the repository stays active, so CI pins an exact cc65 git commit: [`02647328e9d19ca765c3b209f619b0320335f2f0`](https://github.com/cc65/cc65/commit/02647328e9d19ca765c3b209f619b0320335f2f0) (master, Dec 3, 2026). `sim65` from the same toolchain runs ROM-free 6502 kernel tests and the 6502 language-rule auditor.

## The Language Rule

> 6502 assembly only in the product. No C, no libraries, no borrowed kernels. Period mapper chips only.

- **Product:** every byte of every ROM comes from hand-written ca65 assembly in `src/` and `examples/` plus data tables generated from the published checkpoint. No cc65 C runtime, no third-party 6502 libraries, no copied math routines. Enforced by a pure 6502 auditor (`tools/audit/auditor.s`) running under `sim65`.
- **Hardware:** MMC1 on an SXROM-class board or MMC5 on an EWROM-class board. The MMC5's built-in 8x8 multiplier is allowed because it shipped in the chip. No microcontroller, FPGA compute engine, coprocessor or accelerator in the cartridge, ever.
- **Tooling, labeled as tooling:** `tools/` (Rust CLI, Python conversion/reference oracles, auditor driver) and `test/` (`sim65` tests, headless NES harness, Mesen Lua script) are never linked into any ROM.
- **Weights & ROMs:** never committed to git and never attached to GitHub releases.

## Docs

- [ROADMAP.md](ROADMAP.md): wave-by-wave milestones and the parity ladder (T0-T3).
- [docs/kit-guide.md](docs/kit-guide.md): reusable 6502 transformer runtime ABI, memory map, and Python-free integration guide.
- [docs/architecture.md](docs/architecture.md): dual-mapper hardware layout, PRG-ROM/PRG-RAM maps, 60 Hz UI and verification seams.
- [docs/math.md](docs/math.md): int8 format, even-symmetry biased quarter squares, MMC5 offset binary, LUTs, bounds, error budget and speed model.
- [docs/research.md](docs/research.md) and [docs/prior-art.md](docs/prior-art.md): sourced platform facts and prior work.
- [docs/homebrew-release-policy.md](docs/homebrew-release-policy.md): artifact policy and distribution boundaries.
- [PRINCIPLES.md](PRINCIPLES.md) and [AGENTS.md](AGENTS.md): project principles and contributor rules.

## Independent Homebrew & Distribution

Ricohlm is an independent homebrew project, not affiliated with, sponsored by, endorsed by, or licensed by Nintendo. NES and Famicom name compatibility targets only. Ricohlm uses its own identity and does not use commercial game ROMs, Nintendo firmware, logos, or official-looking packaging.

You can build the ROMs locally for an emulator or a documented compatible personal test cartridge. That is separate from redistributing a ROM or physical cart. The repository ships source and build instructions, not generated ROMs or weights. See [docs/homebrew-release-policy.md](docs/homebrew-release-policy.md).

## License

Ricohlm project code is licensed under Apache 2.0. See [LICENSE](LICENSE). Model and tokenizer files are separate upstream inputs; the [stories260K listing](https://huggingface.co/karpathy/tinyllamas/tree/main/stories260K) is labeled MIT. Upstream assets are not relicensed or redistributed by this repository.
