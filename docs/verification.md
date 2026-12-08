# Emulator and Model Verification Receipts

These are scoped technical receipts verified by the pure-Rust host toolchain (`tools/ricohlm-cli`) and the pure-6502 language-rule auditor (`tools/audit/auditor.s` under `sim65`). They are **not** physical-console evidence; Stage 6 physical NES/Famicom board proof is tracked separately in [#3](https://github.com/pueo-labs/ricohlm/issues/3), and external desktop MesenCE 2.2.1 re-verification of the fixed MMC5 Mode 3 ROM is tracked in [#5](https://github.com/pueo-labs/ricohlm/issues/5).

## Verified Receipts (100% Rust Host & 6502 Cart, Zero Python)

| Verification Tier | Target | Status | Measured Result |
| --- | --- | --- | --- |
| Language-rule audit | Pure 6502 `tools/audit/auditor.s` under `sim65` | **PASS** | 0 violations across all `src/` and `examples/` files; 5/5 planted violations caught (`R1`..`R5`) |
| Converter reproducibility | Rust `ricohlm-cli convert` (`stories260K.bin` + `tok512.bin`) | **PASS** | SHA-256 verified (`b0a507e7...` / `037cb335...`); 2 runs byte-identical; 20 PRG banks, master CRC-16 `0x7432`, mean Frobenius err `0.610%` |
| **T0** kernel parity | All 6502 kernels (`src/kernels/`) under `sim65 -c` | **PASS** | Bit-for-bit exact vs pure-Rust `IntTransformer`; `matvec_qsq` measured **68.45 cycles/MAC** (baseline spike 103.8) |
| **T3** model fidelity | Pure-Rust `IntTransformer` vs `FloatTransformer` (240 pos, 5 prompts) | **PASS** | **96.67% top-1** (`232/240`), **0.004820 nats mean KL**, **0.039468 max KL**, **0 residual saturations** |
| **T1 + T2** Stock SXROM | `ricohlm_sxrom.nes` (Mapper 1, mirrored banks 15 & 31) | **PASS** | 285/285 layers & 40/40 tokens exact across 5 presets; **17.77 s/tok** (`bos_only`) / **25.81 s/tok** mean; worst NMI **2,182 cyc** `[headless Rust NES 2.0 emu]` |
| **T1 + T2** Stock MMC5 | `ricohlm_mmc5.nes` (Mapper 5 Mode 3 `$FFE0` stub, `$5205/$5206`) | **PASS** | 285/285 layers & 40/40 tokens exact across 5 presets; **12.66 s/tok** (`bos_only`) / **18.34 s/tok** mean (**1.41x speedup**); worst NMI **2,176 cyc** `[headless Rust NES 2.0 emu]` |
| Fail-closed pad replay | `ricohlm-cli replay` (SXROM + MMC5 Mode 3) | **PASS** | Zero-RAM-injection controller replay + `SELECT`->NT2 & `B`->Amber live controls + 4/4 fail-closed negative controls (wrong CRC, swapped rows, timeout, premature stop); worst NMI **1,907 / 1,905 cyc** |
| Midnight Signal EN & JA | `midnight_signal_{sxrom,mmc5,ja_sxrom}.nes` | **PASS** | 2 distinct prompt twists (`[1,338]` / `[1,346]`), 2 earned endings, battery SRAM `"MS01"` save + corrupt-SRAM recovery, mid-inference `B`-cancel (0 stale tokens), `MODEL: OFF` instant control; worst NMI **1,778 / 1,755 / 853 cyc** |
| Reusable 6502 Kit Games | `notice_board`, `museum`, `comet_dispatch` (SXROM) | **PASS** | 3 independent games on `ricohlm_rt_bundle.inc`: bit-exact live tokens, identical Case 0 solve (`MM01`) and 60 Hz score (`30/30`, `CD01`) with `MODEL: ON` vs `OFF`; worst NMI **1,434 / 1,906 / 1,363 cyc** |
| Research Cartridges | `signal_chat`, `prompt_painter`, `signal_voice` (SXROM) | **PASS** | Live chat turns + unsupported reply + cancel (`1,817` cyc NMI); Prompt Painter repeat-seed bit-identical + 122 differing tiles across contrasting prompts (`1,799` cyc NMI); Signal Voice 30 vs 26 distinct 2A03 APU phoneme streams (`1,843` cyc NMI) |
| Custom Cart Foundry | `ricohlm-cli foundry` (`prepare`, `smoke-export`, `eval`) | **PASS** | Offline JSONL family-split + exact/near-copy leakage rejection + 84-token truncation check + deterministic smoke export + custom manifest SHA-256 verification + frozen eval (0 saturations) |
| Independent MesenCE 2.2.1 | External desktop emulator ([#5](https://github.com/pueo-labs/ricohlm/issues/5)) | **PARTIAL / OPEN** | Earlier baseline matched 4 stock SXROM tokens + wrong-CRC rejection; MMC5 Mode 3 boot bug has been isolated & fixed in `cfg/mmc5.cfg`/`src/rom_mmc5.s` and verified in the Rust Mode 3 emulator; desktop MesenCE 2.2.1 re-run remains open |
| Physical NES Silicon | Real NTSC console + period mapper board ([#3](https://github.com/pueo-labs/ricohlm/issues/3)) | **NOT RUN** | Requires physical board build & console capture |

## Pure-Rust Verification Commands (Zero Python)

All host utilities, conversion, float/int references, `sim65` T0 tests, cycle-accurate NES 2.0 emulation, controller replay tests, PNG capture generation, custom foundry utilities, and hygiene checks live in [tools/ricohlm-cli/](../tools/ricohlm-cli/).

```bash
# Run Rust unit tests (NES 2.0, converter guards, foundry leakage/truncation guards)
cargo test --manifest-path tools/ricohlm-cli/Cargo.toml

# Run the entire end-to-end verification pipeline in one command
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- all
```

Individual verification verbs:
1. `doctor` - read-only check for `ca65`, `ld65`, `sim65`, and local model/tokenizer files.
2. `audit` - assemble and run the pure-6502 auditor (`tools/audit/auditor.s`) under `sim65` (+ 5 planted self-tests).
3. `build-all` - convert `stories260K.bin` + `tok512.bin` with byte-for-byte reproducibility check, assemble/link all 11 ROM targets, and verify NES 2.0 headers + SXROM Bank 15/31 mirrors.
4. `t0` - run T0 6502 kernel parity and `matvec_qsq` cycle benchmark under `sim65 -c`.
5. `t3` - run T3 integer vs float fidelity gate across all 5 receipt prompts.
6. `t1t2` - verify T1 per-layer activations and T2 per-token + CRC-16 parity on compiled `ricohlm_sxrom.nes` and `ricohlm_mmc5.nes`.
7. `replay` - verify zero-injection controller replay + 4 mandatory fail-closed negative controls.
8. `midnight` - verify Midnight Signal EN (SXROM & MMC5), JA (SXROM), SRAM reload/corrupt recovery, `B`-cancel, and `MODEL: OFF` (`--save-captures` regenerates PNGs).
9. `kit` - verify Notice Board, Museum of Missing Things, and Comet Dispatch (`--save-captures` regenerates PNGs).
10. `research` - verify Signal Chat, Prompt Painter, and Signal Voice (`--save-captures` regenerates PNGs).
11. `foundry` - offline `prepare`, `smoke-export`, and `eval` workflow for custom `stories260K`-geometry checkpoints.
12. `hygiene` - verify zero committed binaries, em/en dashes, emoji, or `cancel-in-progress: true`.

## Toolchain & Upstream Pins

- **cc65 (`ca65`, `ld65`, `sim65`):** Pinned in [.github/workflows/ci.yml](../.github/workflows/ci.yml) to commit [`02647328e9d19ca765c3b209f619b0320335f2f0`](https://github.com/cc65/cc65/commit/02647328e9d19ca765c3b209f619b0320335f2f0).
- **Upstream checkpoint (not committed):** `stories260K.bin` (`SHA-256: b0a507e7ad0f626624f17112325e66691f9076d622e1d3274d103d00299f2696`) and `tok512.bin` (`SHA-256: 037cb335abb25d1fa9e8ecae30ed2a3a8ace9302862ebcdc05d51a6bbb10c312`) from [karpathy/tinyllamas](https://huggingface.co/karpathy/tinyllamas/tree/main/stories260K) (MIT).
- **MesenCE cross-check script:** [test/emu/mesen_verify.lua](../test/emu/mesen_verify.lua) is kept for external desktop MesenCE 2.2.1 runs.
