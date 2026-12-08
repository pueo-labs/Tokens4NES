# Emulator and Model Verification Receipts

These are scoped technical receipts verified by the pure-Rust host toolchain (`tools/ricohlm-cli`), the pure-6502 language-rule auditor (`tools/audit/auditor.s` under `sim65`), and the independent external desktop emulator **MesenCE 2.2.1** ([test/emu/mesen_verify.lua](../test/emu/mesen_verify.lua)). They are **not** physical-console evidence; Stage 6 physical NES/Famicom board proof is tracked separately in [#3](https://github.com/pueo-labs/ricohlm/issues/3).

For full held-out ML evaluations, 6502 per-phase cycle profiling, 2025/2026 SLM decoding bake-offs (`Min-P` + `DRY`), KV-prefix caching, and constrained agent telemetry, see [docs/harness-and-evals.md](harness-and-evals.md) and [docs/eval-receipts.json](eval-receipts.json).

## Verified Receipts (100% Rust Host & 6502 Cart, Zero Python)

| Verification Tier | Target | Status | Measured Result |
| --- | --- | --- | --- |
| Language-rule audit | Pure 6502 `tools/audit/auditor.s` under `sim65` | **PASS** | 0 violations across all 44 `src/` and `examples/` files; 5/5 planted violations caught (`R1`..`R5`) |
| Converter reproducibility | Rust `ricohlm-cli convert` (`stories260K.bin` + `tok512.bin`) | **PASS** | SHA-256 verified (`b0a507e7...` / `037cb335...`); 2 runs byte-identical; 20 PRG banks, master CRC-16 `0x7432`, mean Frobenius err `0.610%` |
| **T0** kernel parity | All 6502 kernels (`src/kernels/`) under `sim65 -c` | **PASS** | Bit-for-bit exact vs pure-Rust `IntTransformer`; self-mod `abs,y` `matvec_qsq` measured **64.45 cycles/MAC** (baseline spike 103.8, previous 68.45) |
| **T3** model fidelity | Pure-Rust `IntTransformer` vs `FloatTransformer` (240 pos, 5 prompts) | **PASS** | **96.67% top-1** (`232/240`), **0.004820 nats mean KL**, **0.039468 max KL**, **0 residual saturations** |
| **T1 + T2** Stock SXROM | `ricohlm_sxrom.nes` (Mapper 1, mirrored banks 15 & 31) | **PASS** | 285/285 layers & 40/40 tokens exact across 5 presets; **17.17 s/tok** (`bos_only`) / **24.24 s/tok** mean; worst NMI **2,180 cyc** `[Rust NES 2.0 emu]` |
| **T1 + T2** Stock MMC5 | `ricohlm_mmc5.nes` (Mapper 5 Mode 3 `$FFE0` stub, sign-split `$5205/$5206`) | **PASS** | 285/285 layers & 40/40 tokens exact across 5 presets; **12.14 s/tok** (`bos_only`) / **17.12 s/tok** mean (**1.42x speedup**); worst NMI **2,200 cyc** `[Rust NES 2.0 emu]` |
| **Independent MesenCE 2.2.1** | External MesenCE 2.2.1 (`ricohlm-cli mesen-verify`, [#5](https://github.com/pueo-labs/ricohlm/issues/5)) | **PASS** | **10/10 cases passed:** Stock SXROM (`7dc155c4...`) & fixed MMC5 Mode 3 (`e68cb04b...`) pass strict `token-only` (4/4 exact, `selftest=1`, `sat=0`) and `controller` (`Terminal->Inspector->Terminal` + PPU NT2 + Amber `$17` + pixel-level PNG diff) + **6/6 fail-closed negative controls** (wrong CRC, swapped rows, timeout, missing pad, malformed pad, valid no-Select plan rejected despite 4/4 tokens) |
| **Evals 1-5** (ML & Systems) | `ricohlm-cli eval` ([docs/eval-receipts.json](eval-receipts.json)) | **PASS** | Held-out 8 passages (394 pos): **PPL 5.707 vs 5.721** (`dPPL=-0.014`, **100.00% Top-5**); 70-tok all-4-RAM-bank stress exact (`CRC=0x7CA3`): **SXROM 16.19s TTFT / 21.87 s/tok (0.0457 tok/s)**, **MMC5 11.49s TTFT / 15.08 s/tok (0.0663 tok/s, 1.45x)**; 8-strategy decoding bake-off (`Min-P` + `DRY` vs legacy); **3.60x** bit-exact KV-prefix TTFT speedup; **4/4** constrained Q9 agent dispatch (`75/84` ctx) |
| Fail-closed pad replay | `ricohlm-cli replay` (SXROM + MMC5 Mode 3) | **PASS** | Zero-RAM-injection controller replay + `SELECT`->NT2 & `B`->Amber live controls + 4/4 fail-closed negative controls; worst NMI **1,824 / 1,906 cyc** |
| Midnight Signal EN & JA | `midnight_signal_{sxrom,mmc5,ja_sxrom}.nes` | **PASS** | 2 distinct prompt twists (`[1,338]` / `[1,346]`), 2 earned endings, confirm->TTFT **30.80s SXROM / 21.88s MMC5**, battery SRAM `"MS01"` save + corrupt-SRAM recovery, mid-inference `B`-cancel (0 stale tokens), `MODEL: OFF` instant control; worst NMI **1,755 / 1,757 / 853 cyc** |
| Reusable 6502 Kit Games | `notice_board`, `museum`, `comet_dispatch` (SXROM) | **PASS** | 3 independent games on `ricohlm_rt_bundle.inc`: bit-exact live tokens, identical Case 0 solve (`MM01`) and 60 Hz score (`30/30`, `CD01`) with `MODEL: ON` vs `OFF`; worst NMI **1,434 / 1,906 / 1,363 cyc** |
| Research Cartridges | `signal_chat`, `prompt_painter`, `signal_voice` (SXROM) | **PASS** | Live chat turns + unsupported reply + cancel (`1,817` cyc NMI); Prompt Painter repeat-seed bit-identical + 122 differing tiles across contrasting prompts (`1,799` cyc NMI); Signal Voice 30 vs 26 distinct 2A03 APU phoneme streams (`1,843` cyc NMI) |
| Custom Cart Foundry | `ricohlm-cli foundry` (`prepare`, `smoke-export`, `eval`) | **PASS** | Offline JSONL family-split + exact/near-copy leakage rejection + 84-token truncation check + deterministic smoke export + custom manifest SHA-256 verification + frozen eval (0 saturations) |
| Physical NES Silicon | Real NTSC console + period mapper board ([#3](https://github.com/pueo-labs/ricohlm/issues/3)) | **NOT RUN** | Requires physical board build & console capture |

## Pure-Rust Verification Commands (Zero Python)

All host utilities, conversion, float/int references, `sim65` T0 tests, cycle-accurate NES 2.0 emulation, controller replay tests, ML/systems evals, local runner & constrained agent, MesenCE driver, PNG capture generation, custom foundry utilities, and hygiene checks live in [tools/ricohlm-cli/](../tools/ricohlm-cli/).

```bash
# Run Rust unit tests (13 security, NES 2.0, converter, KV-snapshot, and foundry tests)
cargo test --manifest-path tools/ricohlm-cli/Cargo.toml

# Run the entire end-to-end verification pipeline in one command
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- all

# Run Evals 1-5 (held-out PPL/BPB, 70-tok stress, decoding bake-off, cycle profile, KV-prefix, agent)
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- eval --out docs/eval-receipts.json

# Run independent MesenCE 2.2.1 strict suite (separate external emulator job)
cargo run --release --manifest-path tools/ricohlm-cli/Cargo.toml -- mesen-verify --mesen /path/to/Mesen
```

Individual verbs: `doctor`, `inspect`, `pack`, `convert`, `build`, `foundry`, `run`, `agent`, `audit`, `build-all`, `t0`, `t3`, `t1t2`, `replay`, `midnight`, `kit`, `research`, `eval`, `mesen-verify`, `hygiene`, `all`.

## Toolchain & Upstream Pins

- **cc65 (`ca65`, `ld65`, `sim65`):** Pinned in [.github/workflows/ci.yml](../.github/workflows/ci.yml) to commit [`02647328e9d19ca765c3b209f619b0320335f2f0`](https://github.com/cc65/cc65/commit/02647328e9d19ca765c3b209f619b0320335f2f0).
- **Independent desktop emulator:** Official **MesenCE 2.2.1** (`nesdev-org/MesenCE` tag `2.2.1`), run in a dedicated CI job (`mesen-verify`) outside the main Rust build.
- **Upstream checkpoint (not committed):** `stories260K.bin` (`SHA-256: b0a507e7ad0f626624f17112325e66691f9076d622e1d3274d103d00299f2696`) and `tok512.bin` (`SHA-256: 037cb335abb25d1fa9e8ecae30ed2a3a8ace9302862ebcdc05d51a6bbb10c312`) from [karpathy/tinyllamas](https://huggingface.co/karpathy/tinyllamas/tree/main/stories260K) (MIT).
