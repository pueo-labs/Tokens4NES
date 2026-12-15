# 2A03 Formant Score Speech (#85)

This document records the 2A03 formant score player, analysis-by-synthesis ceiling measurements, Klatt integer duration baseline, single-bank inventory budget, and pure-6502 SXROM cartridge register-stream parity proof for issue #85. See [docs/research-briefs/speech.md](research-briefs/speech.md) for the full research brief.

## 1. Frame Format (8 Bytes per 60 Hz Frame)

Instead of CPU-halting `$4011` PCM streaming, the cartridge plays an 8-byte formant score during NMI (`examples/formant_score/player_6502.inc`):

| Byte | Register(s) | Role |
|---|---|---|
| 0 | `$4000` | Pulse 1 duty + constant volume (F1 amplitude) |
| 1 | `$4002` | Pulse 1 timer low (F1 resonance period) |
| 2 | `$4003` [2:0], `$400B` [5:4] | Pulse 1 timer high (bit 7 = skip write to avoid phase-reset click) + triangle high bits |
| 3 | `$4004` | Pulse 2 duty + constant volume (F2 amplitude) |
| 4 | `$4006` | Pulse 2 timer low (F2 resonance period) |
| 5 | `$4007` [2:0] | Pulse 2 timer high (bit 7 = skip write to avoid phase-reset click) |
| 6 | `$4008`, `$400A`, `$400B` | Triangle timer low (F0 voicing; zero with high bits zero silences `$4008`) |
| 7 | `$400C`, `$400E`, `$400F` | Noise volume [7:4] and period [3:0] (frication / stop bursts) |

## 2. Exact 2A03 Nonlinear Mixer Ceiling & Discriminability

Running `cargo t4n formant-check` (`tools/tokens4nes-cli/src/formant_speech.rs`) fits 12 core phones (`IY`, `AE`, `AA`, `UW`, `S`, `SH`, `F`, `M`, `B`, `P`, `T`, `K`) directly through `crate::apu::render_with(..., apu::Filter::Nes)` (exact 2A03 nonlinear pulse/TND mixer and console filters):

- **12-phone fit through exact 2A03 mixer:** mean 16-band log-spectral distance (LSD) = `18.13 dB`.
- **Corner vowel separation (`IY`, `AE`, `AA`, `UW`):** minimum pairwise spectral distance = `8.52 dB` (letter-only control: `9.10 dB`).
- **MRT consonant separation (`S`, `SH`, `F`, `M`, `B`, `P`):** minimum pairwise spectral distance = `6.41 dB` vs `0.00 dB` for the letter-only control (which collapses unvoiced consonants onto one fixed noise period).
- **Update rate comparison on `/P/ -> /AE/ -> /T/` transition:** 60 Hz `20.24 dB`, 120 Hz `22.86 dB`, 240 Hz `22.61 dB` (4-window spectral LSD across the 100 ms CVC transition).

## 3. Klatt Integer Duration Rules & Single-Bank Budgets

- **Klatt duration baseline:** `DUR = MINDUR + (INHDUR - MINDUR) * PRCNT / 100` in exact 8x8 integer arithmetic. For 39 phones (`INHDUR`, `MINDUR`), the table occupies **78 bytes**. Verified on `/AE/` (`inh=9, min=4`): unstressed (70%) = `7` frames, base (100%) = `9` frames, phrase-final (140%) = `11` frames.
- **Codebook + diphone bank budget:** 256-entry 8-byte frame codebook (`2,048` bytes) + 1,600-diphone index table (`9,600` bytes) = **`11,648` bytes** out of `16,384` bytes (one SXROM 16 KiB PRG bank, with `4,736` bytes spare).
- **Pip spare exception budget:** Pip's spare `3,072` bytes hold approximately `348` packed frequency-ranked irregular English words (`THE`, `OF`, `ONE`, `TWO`, `SAID`, `LIGHT`, `WATER`, etc.).

## 4. 6502 SXROM Cartridge Parity & CPU Budget (T1/T2 Receipt)

Compiling `examples/formant_score/rom.s` + generated `score_tables.inc` (utterance `"SEE BAT"`, 34 frames at 60 Hz) and running it under `nes_emu`:

- **Parity tier:** T1/T2 bit-exact 6502 cartridge APU register stream vs Rust reference (`expand_frame_writes`).
- **ROM SHA-256 (prefix):** `d2f7fbe7c9559a83`
- **APU register writes verified:** `285/285` exact matches (`$4000-$400F`, power-on silence through utterance through completion silence), **`0` `$4011` PCM writes**.
- **Measured CPU share:** peak NMI = **`237` CPU cycles** = **`0.80%`** of the `29,780`-cycle NTSC frame (leaving >99% of the CPU free for gameplay, well below the `2.4%` design ceiling in [docs/research-briefs/speech.md](research-briefs/speech.md)).
- **Negative control:** flipping 1 nibble in `score_tables.inc` is rejected by the parity verifier.

## 5. Remaining Work for #85

- Human blind Modified Rhyme Test (MRT) and nonsense-sentence listening panels against natural speech and raw DMC controls.
- Full CMUdict pruned decision-tree G2P (13 to 16 KiB) with stress bit + Pip exception table integration.
- Discriminative unit training from natural recordings / teacher alignments (when a voice teacher dependency and license are approved).
