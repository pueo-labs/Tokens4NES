# 2A03 APU synthesizer

`tokens4nes-cli apu-render` runs a ROM in the Rust NES emulator, records every sound register write with its CPU cycle, and renders the passage to a 44.1 kHz, 16-bit mono WAV file. `tokens4nes-cli save export` uses it to turn saved Pulse Deck songs into WAV files ([save gallery](save-format.md)). Earlier audio captures in the [gallery](captures.md) came from Nestopia. This renderer needs no outside emulator.

The model is in `tools/tokens4nes-cli/src/apu.rs`. It was written from the public nesdev wiki hardware pages. No code was taken from any emulator.

## Reproduce

```sh
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- build-all
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- apu-render build/second_shift_sxrom.nes --frames 1900 --out second_shift.wav
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- apu-compare second_shift.wav reference.wav
```

Options:

- `--from FRAME` starts the output at the given frame. The APU and the filters still run from power-on, so the state at the start is exact.
- `--pad FRAME:MASK,...` sets controller 1 to MASK from FRAME onward. The bit order is A B Select Start Up Down Left Right, from bit 7 down to bit 0.
- `--gain G` scales the output before 16-bit conversion. The default is 1.0, and the verb reports any clipped samples.
- `--filter nes|flat` selects the output filter profile (see below). The default is `nes`.

The verb prints the number of timed writes, the frame range, the sample count, the peak, the clip count and the SHA-256 of the WAV. Rendering is deterministic. Two separate runs of the command above both produced `7d30f31483dfdcfbd3138f9dbd680f9b236ca37433d13a22ec7d83a2c37d2c06` (measured, ROM `second_shift_sxrom.nes` from this branch's `build-all`).

## Register timing from the emulator

With `record_apu`, the emulator now keeps a second stream, `apu_timed`, next to the existing frame-level `apu_writes`. Each entry is the CPU cycle count at the start of the writing instruction, then the address and the value. The new stream also includes `$4017` (frame counter), which the frame-level trace never recorded, and on MMC5 boards it includes `$5000-$5015`. The frame-level trace is unchanged, so every existing receipt and APU hash stays byte-identical. The run also keeps a copy of CPU `$8000-$FFFF` as mapped when it ended, which the DMC reads samples from.

The write lands on the last cycle or cycles of its instruction. The renderer applies it at the instruction start, so a write can be early by up to 6 CPU cycles (3.4 us, under 0.15 of an output sample). This is an estimate from the 6502 instruction timings and was not measured separately. A unit test checks that the timed stream matches the frame stream write for write (apart from `$4017`), that cycles strictly increase, and that each frame stamp agrees with the recorded frame start cycles. Frames end at scanline 240 on the PPU dot clock (29,780 or 29,781 CPU cycles, and a short first frame of 27,278), so `--from N` starts at the recorded start of frame N.

## Model

The APU steps once per CPU cycle at the NTSC clock of 1,789,773 Hz.

| Unit | Behaviour | Source |
| --- | --- | --- |
| Pulse 1 and 2 | Timer clocked every second CPU cycle, so the period is 16 x (t + 1) CPU cycles. 8-step duty sequences for 12.5%, 25%, 50% and 25% negated. `$4003` and `$4007` restart the sequence and the envelope. | [APU Pulse](https://www.nesdev.org/wiki/APU_Pulse) |
| Sweep | Divider reloaded on writes. The target is period plus or minus period shifted right. Pulse 1 negates with ones' complement, which subtracts one more than pulse 2. The channel is muted when the period is below 8 or the target is above `$7FF`, even with the sweep disabled. The period updates only when enabled, with a shift above 0, and not muted. | [APU Sweep](https://www.nesdev.org/wiki/APU_Sweep) |
| Envelope | Start flag, divider, decay level 15 to 0, loop and constant volume. | [APU Envelope](https://www.nesdev.org/wiki/APU_Envelope) |
| Length counter | 32-entry table. It loads only while the channel is enabled. Halted by the loop or control bit. Clearing a `$4015` bit zeroes it at once. | [APU Length Counter](https://www.nesdev.org/wiki/APU_Length_Counter) |
| Triangle | Timer clocked every CPU cycle. 32-step sequence 15 to 0, then 0 to 15. Linear counter with a reload flag and control bit. The sequencer stops, and holds its value, when either counter is zero. Ultrasonic periods are not silenced. | [APU Triangle](https://www.nesdev.org/wiki/APU_Triangle) |
| Noise | 15-bit LFSR seeded with 1. Feedback is bit 0 XOR bit 1, or bit 6 in short mode. NTSC period table in CPU cycles, from 4 to 4068. | [APU Noise](https://www.nesdev.org/wiki/APU_Noise) |
| DMC | NTSC rate table in CPU cycles, from 428 to 54. Output unit with an 8-bit shifter, silence flag and 7-bit level that moves by 2 within 0 to 127. Memory reader at `$C000 + 64A`, length `16L + 1`, wrapping from `$FFFF` to `$8000`, with loop. `$4011` loads the level directly. | [APU DMC](https://www.nesdev.org/wiki/APU_DMC) |
| Frame counter | 4-step quarter frames at CPU cycles 7457, 14913, 22371 and 29829, and half frames at 14913 and 29829, with a period of 29830. 5-step mode has its last step at 37281. A `$4017` write takes effect 3 or 4 CPU cycles later, depending on APU cycle parity. With bit 7 set it also clocks a quarter and a half frame at once. | [APU Frame Counter](https://www.nesdev.org/wiki/APU_Frame_Counter) |
| `$4015` | Enables channels. Disabling a channel zeroes its length, or stops DMC bytes. Enabling the DMC with no bytes left restarts its sample. | [APU](https://www.nesdev.org/wiki/APU) |
| Mixer | `pulse = 95.88 / (8128 / (p1 + p2) + 100)` and `tnd = 159.79 / (1 / (t/8227 + n/12241 + d/22638) + 100)`, computed exactly with no lookup tables. | [APU Mixer](https://www.nesdev.org/wiki/APU_Mixer) |
| MMC5 audio | Two pulses at `$5000-$5007` with no sweep and no period-below-8 mute. Envelope and length are clocked by a fixed divider of 7457 CPU cycles (240 Hz). The wiki estimates about 241.08 Hz and says this is unconfirmed. `$5011` PCM uses write mode. `$5015` enables the pulses. Output is added at APU pulse and DMC volume with inverted polarity. PCM uses the DMC term with its 8-bit value, so it can be up to twice as loud as `$4011`. | [MMC5 audio](https://www.nesdev.org/wiki/MMC5_audio) |

### From 1.79 MHz to 44.1 kHz

1. A first-order 14 kHz low-pass at the CPU rate, which is the console's own output low-pass.
2. A box integrator with exact fractional sample boundaries, down to 176.4 kHz (4 x 44.1 kHz).
3. A 127-tap Blackman-windowed sinc with its cutoff at 20 kHz, decimating 4:1 to 44.1 kHz. Its stopband starts near 24 kHz.
4. The output filter profile:
   - `nes` (default) is the NES-001 chain from the APU Mixer page: first-order high-passes at 90 Hz and 440 Hz.
   - `flat` uses only a 5 Hz DC blocker. It is for comparing against emulators that do not model the console high-passes. The cutoff was chosen before any comparison was run.

## Validation

### Unit tests (`cargo test`)

All of the following are in `tools/tokens4nes-cli/src/apu.rs`:

- A pulse at period 253 should play at 1789773 / (16 x 254) = 440.40 Hz. Rising crossings and a Goertzel spectral peak scan in 0.25 Hz steps must agree within 0.1% and 1 Hz. At 50% duty the second harmonic must be under 1/1000 of the fundamental's power, and the third above 5%.
- The fraction of time high for each duty must be within 0.5 points of 12.5%, 25%, 50% and 75%.
- The triangle must walk exactly 15 to 0, then 0 to 15, and play at CPU / (32 x (t + 1)) within 0.2%.
- The noise LFSR must shift once per table period. The sequence repeats every 32767 steps in long mode and every 93 in short mode, from seed 1.
- A length counter at index 0 (10 half frames) must silence the pulse exactly 29830 x 4 + 29829 cycles after the write. Halt must keep it sounding. A `$4015` clear must zero it, and writes while disabled must not load it.
- Sweep checks:
  - Periods below 8 mute.
  - A target above `$7FF` mutes with the sweep disabled.
  - From period `$100` with shift 1, pulse 1 negates to `$7F` and pulse 2 to `$80`.
  - An enabled sweep updates the period.
  - MMC5 pulses ignore both mute rules.
- With period 0, the envelope must decay 15 to 0, one step per quarter frame.
- In 5-step mode a `$4017` write must clock immediately, and there must be no half frame at 29829.
- DMC: 8 silent bits, then `$FF` bytes raise the level by 2 every 54 cycles at rate 15. The level saturates at 127 and holds after the sample ends.
- The mixer must match the formulas, and full scale must be within 2% of 1.0.
- An MMC5 pulse plays at the expected pitch with inverted polarity.
- An idle APU settles to silence. A 27.96 kHz MMC5 pulse leaks less than 1% of the RMS of an audible 440 Hz pulse.
- WAV header and round trip.
- The emulator's timed stream agrees with the frame stream (see above).

### Against MesenCE 2.2.1 (measured)

References were recorded from MesenCE 2.2.1 using its own WAV recorder (48 kHz stereo, 16-bit). MesenCE ran headless in `--testrunner` mode with the repository's generic driver, `test/emu/mesen_driver.lua`, for N frames with no input. The recorder is exported by MesenCE's core library but not exposed to Lua. A small preload library, `tools/mesen-wav-shim`, starts it as soon as the core reports a running game. The reference files are not committed. To record one (Linux only, because the library is loaded with `LD_PRELOAD`):

```sh
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- apu-reference build/second_shift_sxrom.nes --frames 1900 --out reference.wav --mesen /path/to/Mesen
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- apu-render build/second_shift_sxrom.nes --frames 1900 --filter flat --out second_shift.wav
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- apu-compare second_shift.wav reference.wav
```

`apu-reference` builds the library into `build/mesen-wav-shim` (or takes `--shim <path>`), runs MesenCE in a disposable profile on the generic driver, waits until the recorder has started before the first frame, runs N frames with no input, stops the recorder, then stops MesenCE and checks the WAV header. A rerun with the committed library (measured) gave Second Shift 95.0% pitch, 1.17 median cents, envelope r 0.908 and 1.88 dB with `flat`, matching the first row below within 0.001 in r. Pulse Deck gave 93.8%, 0.46 cents, r 0.921 and 2.19 dB, slightly off the second row; MesenCE powers on with random RAM (see below), which may account for the difference. This was not checked further. MesenCE recorded 31.61 s for 1900 frames and 19.97 s for 1200 frames, which matches NTSC timing and this renderer (31.62 s and 19.97 s).

`apu-compare` aligns the two files by cross-correlating 1 ms RMS envelopes over plus or minus 3 s. It then reports these metrics on 93 ms windows at a 10 ms hop. Frames below 3% of the peak envelope in either file are skipped.

- **Pitch agreement:** the share of frames whose dominant spectral peak, between 60 Hz and 5 kHz, agrees within 50 cents.
- **Envelope correlation:** Pearson r of the 10 ms RMS envelopes.
- **Log-spectral distance:** RMS over third-octave bands from 50 Hz to 16 kHz, after broadband level matching.
- **Band offsets:** the mean offset in each band.

The tolerances were fixed before the first comparison: pitch at least 95%, envelope r at least 0.95, and log-spectral distance at most 6 dB.

| Passage | Profile | Pitch within 50 cents | Median abs cents | Envelope r | Log-spectral distance | Verdict |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| Second Shift, frames 0 to 1900, no input | `flat` | 95.0% (2983 frames) | 1.17 | 0.909 | 1.88 dB | pitch and spectrum pass, envelope fails |
| Pulse Deck, frames 0 to 1200, no input | `flat` | 93.9% (1649 frames) | 0.41 | 0.926 | 2.14 dB | spectrum passes, pitch and envelope fail |
| Second Shift | `nes` | 77.6% | 2.56 | 0.776 | 7.13 dB | fails (filter profile differs) |
| Pulse Deck | `nes` | 61.0% | 1.48 | 0.888 | 7.12 dB | fails (filter profile differs) |

What the numbers show (measured):

- **Pitch matches.** The median pitch difference is 0.4 to 1.2 cents. The register stream, timers and period tables agree with MesenCE.
- **MesenCE does not apply the console's 440 Hz high-pass.** With the `nes` profile, the band offsets fall from +6 dB above 1 kHz to -17 dB at 50 Hz. That is the shape of a first-order 440 Hz high-pass after level matching. With `flat`, every band from 50 Hz to 8 kHz is within 2.7 dB. The top bands, 10 to 13 kHz, are 1.6 to 2.9 dB lower here. That fits a 14 kHz first-order low-pass that MesenCE does not have, or has at a different corner.
- **Most of the remaining envelope gap is DC removal, not the channel model.**
  - The triangle holds its last step when it stops. Muting a channel or the whole APU therefore leaves a DC step. The 5 Hz `flat` blocker lets that step decay over about 30 ms.
  - MesenCE removes it within about 5 ms. At the final `$4015` mute of Second Shift, MesenCE's 10 ms RMS drops below 1% within about 25 ms, while this render still has a decaying DC tail.
  - As a diagnostic only, a 20 Hz blocker raised Second Shift's envelope r to 0.947 and a 40 Hz blocker to 0.951. Muting any single channel in the render did not raise it.
  - The `flat` profile keeps its pre-registered 5 Hz cutoff and was not tuned to pass.
- **Remaining pitch misses** are frames where two voices have nearly equal peaks, so a small level difference changes which one is dominant. Pulse Deck may also differ in content: MesenCE powers on with random RAM by default, and the Rust emulator powers on with zeros.

Summary: the channel model agrees with MesenCE on pitch to about 1 cent and on spectral balance to about 2 dB. The envelope tolerance of 0.95 is not met with the pre-registered filter profiles: 0.909 and 0.926. The evidence above points to the output stage, not the oscillators. A MesenCE comparison is not part of CI.

## Limitations

- There is no DMC IRQ, no frame IRQ and no `$4015` read. They do not change rendered audio from a register trace. The emulator does not model the CPU stall of a DMC fetch either. No shipped cartridge plays DMC samples. Speech writes `$4011` directly.
- DMC samples are read from the `$8000-$FFFF` mapping at the end of the run. A ROM that switches the bank under a playing sample would be rendered from the wrong bytes.
- MMC5 expansion audio is rendered, but only from timing and levels documented on the wiki. The 240 Hz frame divider, the relative levels and the PCM read mode are estimates. No shipped MMC5 cartridge writes `$5000-$5015`, so this path has unit tests only. There is no VRC6, VRC7, FDS, N163, Sunsoft 5B or EPSM audio. None of those boards is supported.
- No PAL tables.
- Writes can be early by up to 6 CPU cycles, as described above.
- Output is mono, like the console.
