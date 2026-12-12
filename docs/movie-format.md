# Movie format 1

A Tokens4NES movie is a plain-text, tool-assisted input recording that replays bit for bit in the Rust NES emulator in `tools/tokens4nes-cli`. `tokens4nes-cli route` writes one for every route it finds, `tokens4nes-cli movie record` writes one from a list of taps, and `tokens4nes-cli movie verify` checks one. The format is defined by [movie.rs](../tools/tokens4nes-cli/src/tas/movie.rs); this page describes it.

Every movie is tool-assisted by construction. The `label tool-assisted` line is required and the parser rejects any other label. Never present a movie as an unassisted run, and follow the rules of the community you submit to.

## Example

```text
tokens4nes-movie 1
label tool-assisted
rom_sha256 c80ced1154982b2290188c5e506ec8973769ad9ba9a89a6d17e941c1b859265b
rom_name midnight_signal_sxrom.nes
emulator tokens4nes-cli 0.5.0
core t4n-core-2
commit d37709d29237+dirty
start power-on
battery none
goal text:CORRECTION FILED&text:1984 VOICE STAMP&notokens&nmi<=2273
frames 95
lag_frames 89
goal_frames 95
check_interval 60
input
........
(lines 1 to 85 released; 86 and 87 are .....D.., 89 is A......., 91 is ...S...., 92 and 93 are A......., 95 is ...S....; the others released; 95 lines in all)
........
checks
60 ram:4a085de626f163a7 prg:c35020473aed1b46 fb:a4260f3d0372c92b
final ram:1c9240a8...bfa7 prg:40bdb579...aa1b fb:dd493585...e401 state:f1c9dc1c...82b5   (full 64-digit values in the file)
end
```

## Fields

Header lines come in this order, one per line, each a key, one space and a value.

| Key | Value |
| --- | --- |
| `tokens4nes-movie 1` | Magic line and format version. |
| `label` | Always `tool-assisted`. |
| `rom_sha256` | SHA-256 of the whole ROM file, header included. Verification refuses any other ROM. |
| `rom_name` | File name when recorded, informational only (`-` when unknown). |
| `emulator` | `tokens4nes-cli` and its crate version. Informational. |
| `core` | Emulation core identifier (`EMU_CORE` in [machine.rs](../tools/tokens4nes-cli/src/nes_emu/machine.rs)). It changes whenever CPU, PPU, mapper or controller behaviour changes. Verification refuses a different core instead of reporting a confusing hash failure. |
| `commit` | Short git commit of the checkout that recorded the movie, or `unknown`. Informational. |
| `start` | `power-on` is the only start state in format 1: the cartridge is loaded and reset with RAM, CHR-RAM and nametables zeroed. |
| `battery` | `none`, or `sha256:HEX` of the 32 KiB PRG-RAM image loaded at power-on. The bytes are not stored in the movie; supply them with `--battery FILE` and verification checks their hash. |
| `goal` | A goal spec (see [speedrun toolset](speedrun-toolset.md#goals)) or `none`. |
| `category` | A completion category from [completion.rs](../tools/tokens4nes-cli/src/tas/completion.rs) (see [speedrun toolset](speedrun-toolset.md#completion)) or `none`. With a category, `goal` must be exactly that category's goal and `rom_name` one of its ROMs. |
| `frames` | Number of input lines. |
| `lag_frames` | Frames in which the game never read `$4016`. |
| `goal_frames` | Frames from power-on until the goal first held at the end of a frame with no path constraint or rule broken on any earlier frame, or `none`. For a completion movie this is frames to completion, a measured property of the movie. |
| `check_interval` | Frames between periodic checks. |

After `input` come exactly `frames` lines of Controller 1 input. Each line has eight columns in the bit order of the controller shift register, from bit 7 to bit 0: `A`, `B`, `s` (Select), `S` (Start), `U`, `D`, `L`, `R`. A pressed button shows its letter, a released one shows `.`. Line `f` (counting from 0) is held for the whole of frame `f`, the span in which the emulator's frame counter equals `f`. That is the timing of a `RunConfig::pad_events` entry `(f, mask)`, so the existing controller replay suites and movies describe presses the same way. A frame ends when the PPU reaches scanline 240 dot 0, the point where MesenCE ends its frames, so line `f` is the input MesenCE's generic driver holds for its frame `f` too and a goal reached after `goal_frames` frames here is reached after the same number there (`movie mesen-check`). The first frame after power-on is short (27,278 CPU cycles, no VBlank); later frames are 29,780 or 29,781 cycles on the PPU dot clock.

After `checks` come periodic hashes taken after every `check_interval` frames (not after the last frame): the frame count, then the first 16 hex digits of SHA-256 over CPU RAM (`ram:`, 2 KiB), PRG-RAM (`prg:`, all 32 KiB) and the rendered RGB24 frame (`fb:`). The `final` line has full SHA-256 values for the same three plus `state:`, the hash of the encoded machine snapshot (CPU registers and cycle counter, all memories, mapper and PPU registers, timing counters, controller state). `end` closes the file.

The movie's own identity, printed next to every reported time, is the SHA-256 of its canonical text (`Movie::sha256`), together with the ROM SHA-256 and the emulator version and core.

## Verification

`tokens4nes-cli movie verify <movie> <rom> [--battery FILE]`:

1. Refuses a ROM whose SHA-256 differs, battery contents whose hash differs (or that are supplied when the movie says `none`), and a different `core`.
2. Powers on and replays every input line.
3. Requires each periodic check, the four final hashes, `goal_frames` and `lag_frames` to match exactly. The first mismatch fails with the frame of the check that caught it.
4. With a `category`: refuses an unknown category, a goal other than the category's and a ROM the category is not defined for, and fails if a path constraint (`nocancel`, `notokens`, `nmi<=`) or a `never(...)` rule broke on any frame before completion, naming the rule and the frame, or if the movie never completes.

Unit tests cover a one-frame input edit (caught at the next check), a different ROM, battery or core, a tampered final hash or goal frame, a wrong label, a non power-on start, a bad input column and a truncated file. The CI smoke repeats the edit control on Midnight Signal and refuses a Museum movie that solves a case after inspecting one exhibit as `museum-complete`.

## MesenCE cross-check

`tokens4nes-cli movie mesen-check <movie> <rom> --mesen PATH` first verifies the movie here, then plays it into MesenCE 2.2.1 through the generic driver (`pad` and `run 1` per frame, no new Lua) and judges the goal's state clauses after every frame in Rust, reading CPU RAM, the first nametable and battery PRG-RAM (`nesSaveRam`). Path constraints (`notokens`, `nmi<=`) need this emulator's harness and are reported as checked here only. Two emulators do not share cycle-exact timing, so the cross-check verdict is that MesenCE reaches the same goal; it reports the frame on which it did.

## Limits of format 1

- Controller 1 only. No second controller, Zapper or expansion port.
- Power-on start only. Snapshot files (`Snapshot::encode`) exist for tooling but are not a movie start state yet.
- No reset or power-cycle events inside a movie.
- Hashes depend on this emulator. A movie is evidence for this emulator and core; the MesenCE cross-check is the evidence for a second one.
