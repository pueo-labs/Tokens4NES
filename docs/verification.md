# Emulator and model verification

These are scoped technical receipts, not physical-console evidence or a certification of every interactive feature. See [roadmap](../ROADMAP.md) for release gates.

## Verified Receipts (T0, T1, T2, T3)

| verification tier | target | status | measured result |
|---|---|---|---|
| Language-rule audit | Pure 6502 `tools/audit/auditor.s` under `sim65` | **PASS** | 0 violations across `src/`; 5/5 planted violations caught |
| Converter reproducibility | `stories260K.bin` + `tok512.bin` -> 20 PRG-ROM banks | **PASS** | SHA-256 verified; 2 runs byte-for-byte identical; mean Frobenius err 0.610% |
| **T0** kernel parity | All 6502 kernels (`src/kernels/`) under `sim65 -c` | **PASS** | Bit-for-bit exact; `matvec_qsq` measured **68.46 cycles/MAC** (vs 103.8 baseline) |
| **T3** model fidelity | `int_ref.py` vs `float_ref.py` (240 positions, 5 prompts) | **PASS** | **96.67% top-1**, **0.00482 nats mean KL**, **0.03947 max KL**, **0 saturations** |
| **T1 + T2** SXROM ROM | `ricohlm_sxrom.nes` (Mapper 1, mirrored fixed banks 15 & 31) | **PASS** | 100% layer & token/CRC-16 exact across 5 presets + 65-token all-4-RAM-banks run; **18.48 s/tok** (8-tok) / **22.10 s/tok** (65-tok) `[measured, headless NES-2.0 harness]` |
| **T1 + T2** MMC5 ROM | `ricohlm_mmc5.nes` (Mapper 5, EWROM CHR-ROM, `$5205/$5206`) | **PASS** | 100% layer & token/CRC-16 exact across 5 presets + 65-token all-4-RAM-banks run; **13.10 s/tok** (8-tok) / **15.35 s/tok** (65-tok), **1.41x-1.44x speedup** `[measured, headless NES-2.0 harness]` |

The table preserves previously recorded project receipts; not every case was repeated in the later clean build. On stock source `c84ea34` the full local build passed audit, conversion, T0/T3, and 5 presets x 8 generated tokens per mapper in the project's headless runner. That runner injects a preset into RAM; it does not exercise the controller. Its timing is NTSC-equivalent, not wall time on hardware.

Independent MesenCE 2.2.1 matched the first four stock SXROM tokens/CRCs and rejected a deliberately wrong checksum. MMC5 independently timed out. See [the build and ROM digests](https://github.com/pueo-labs/ricohlm/issues/3) and [the emulator probe and remaining controls](https://github.com/pueo-labs/ricohlm/issues/5). Screenshots and real-controller/ROM playback receipts are tracked in [#17](https://github.com/pueo-labs/ricohlm/issues/17). A physical test is not needed to publish accurately labeled emulator evidence.

## Legacy local verification commands

These are the current Python/NumPy comparison tools on the host, not part of the cartridge. [#15](https://github.com/pueo-labs/ricohlm/issues/15) owns the Rust-only maintained utility cutover. The legacy build may download the pinned model/tokenizer if not already present; the finished Rust build must require explicit local inputs.

Run the full verification and dual-mapper ROM build pipeline in one command:

```bash
python tools/build.py all
```

Or run individual stages:
1. `python tools/build.py audit` - run the pure-6502 language-rule auditor under `sim65` (+ 5 planted-violation self-tests).
2. `python tools/build.py convert` - fetch, SHA-256-verify, and convert `stories260K.bin` + `tok512.bin` with byte-for-byte reproducibility check.
3. `python tools/build.py t0` - verify T0 kernel parity and measure cycles/MAC under `sim65 -c`.
4. `python tools/build.py t3` - verify T3 integer vs float fidelity gate across all 5 receipt prompts.
5. `python tools/build.py build` - assemble and link `build/ricohlm_sxrom.nes` and `build/ricohlm_mmc5.nes` and validate NES 2.0 headers.
6. `python tools/build.py t1t2` - verify T1 per-layer parity and T2 per-token + CRC-16 parity on both compiled ROMs in the headless NES 2.0 harness; independent Mesen evidence is tracked separately in #5.

Toolchain pin: cc65 `V2.19` is the latest tagged release (Nov 2020, [releases](https://github.com/cc65/cc65/releases)) while the repository stays active, so CI pins an exact cc65 git commit: [`02647328e9d19ca765c3b209f619b0320335f2f0`](https://github.com/cc65/cc65/commit/02647328e9d19ca765c3b209f619b0320335f2f0) (master, Dec 3, 2026). `sim65` from the same toolchain runs ROM-free 6502 logic tests and the 6502 language-rule auditor.

The [CI workflow](../.github/workflows/ci.yml) records the pinned compiler and runs the legacy verification. Bind any new receipt to the exact commit, model/tokenizer and ROM digests, mapper, mode, check counts and tool versions. Include pass/fail/not run by stage. Keep diagnostics in linked receipts rather than growing the README.
