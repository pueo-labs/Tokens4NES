---
name: tokens4nes-speedrun
description: Explore an NES ROM the user provides, complete it with savestate search, and record and verify tool-assisted movies with the Rust tools in tokens4nes-cli. Use when asked to play, beat, complete, route, speedrun, analyze RAM of, or replay an NES game in this repository's emulator.
---

# Tokens4NES speedrun toolset skill

Use this skill to take a ROM, learn how it plays, search for a route that completes it by its own rules, and play the result back with evidence. Completion comes first; route optimization for speed is a later phase. Everything runs on the host in Rust (`tools/tokens4nes-cli`), offline, with no model or network required. Full reference: [docs/speedrun-toolset.md](../../docs/speedrun-toolset.md) and [docs/movie-format.md](../../docs/movie-format.md).

## Ground rules (non-negotiable)

1. **Bring your own ROM.** Use a ROM the user supplies or one built from this repository (`cargo t4n build-all` writes `build/*.nes`). Never download, fetch, copy in or commit a commercial ROM, and never commit any `.nes` file. Homebrew is fine only when its license allows it and the user provides it.
2. **Tool-assisted, always.** Every route and movie is tool-assisted. Say so in every summary. Never describe a result as an unassisted or real-time run, and tell the user to follow the rules of any community before submitting anything anywhere.
3. **Evidence with every time.** Report each time as frames and seconds together with the ROM SHA-256, the movie SHA-256 and the emulator version and core. The tools print this identity line; copy it, do not retype numbers.
4. **Verify before claiming.** A route counts only after `movie verify` passes. A second-emulator claim needs `movie mesen-check` to pass.
5. **Mapper scope.** The emulator runs NROM (mapper 0), MMC1/SXROM (1), UxROM (2), CNROM (3) and MMC5 (5). It does not model APU channels, scroll registers, sprite-0 hit or mapper IRQs. A ROM that waits on sprite-0 hit or an IRQ will stall; report that as a limit of the emulator, not of the game.
6. **No telemetry.** The optional planner hook accepts only `http://127.0.0.1`, `http://localhost` or `http://[::1]` and has no implementation yet. Do not point it anywhere else.
7. **Completion is the game's own finished state.** A movie that reaches an ending screen by skipping the content (a menu skip) is not a completion. Use a `--category` from `completion.rs` when one exists; otherwise define completion from game-state flags in RAM or the save, add `never(...)` rules for anything that would skip the content and `nocancel` where a model job runs, and say how you checked the flags.

## Workflow

Run from the repository root. `cargo t4n <verb>` is `tokens4nes-cli <verb>`.

### 1. Observe

```bash
cargo t4n observe path/to/game.nes --frames 1800 --out build/observe.md
```

Read the report: lag frames (frames that never read `$4016`, so input there is wasted), buttons that change game state, and candidate variables with their kind (`position`, `score`, `mode`, `input-driven`, `input-latch`, `timer`, `frame-counter`) and evidence. Each candidate is backed by savestate counterfactuals: the same snapshot run with and without a one-frame tap. Use `--watch 0x40-0x4F` for a frame-by-frame RAM log, `--diff 300:600` to compare two frames, and `--prefix-events "220:80 223:00"` to observe from later in the game.

### 2. Define completion

On this repository's cartridges use `--category comet-dispatch-complete`, `museum-complete` or `tin-roof-complete` (see the completion table in the docs). On another ROM, write completion as clauses joined by `&`: `ram:ADDR>=N`, `prg:ADDR==N`, `prgtext:ADDR=TEXT` and `text:WORDS` for state; `nocancel`, `notokens` and `nmi<=CYCLES` for the whole run; and `never(C1,C2)` for a rule that must hold on every frame (for example `never(ram:0xB3==1,ram:0x200!=7)`: no case solved without all three exhibits inspected). Read completion from the game's own state (a cleared-stage flag, a save record), not from ending text alone, and confirm the flags in the source or with `observe --watch`.

### 3. Search

```bash
cargo t4n route build/museum_sxrom.nes --category museum-complete --method go-explore --budget 300000 --seed 1 --window 0 --out build/route.t4m
cargo t4n route path/to/game.nes --goal "ram:0x30==8&never(ram:0x31==0,ram:0x32>0)" --window 0 --budget 300000 --out build/route.t4m
```

Methods: `go-explore` (archive of novel states keyed on the goal's own bytes and discovered variables, weighted toward goal progress; default), `beam` (best states per depth by goal progress and novelty), `random` (restarts from power-on). The budget is emulated frames. `--window 0` stops at the first completion and keeps it as found; a nonzero window runs the frame-window optimizer afterwards (for speed, a later phase). Try a few seeds; if nothing is found, raise `--budget` or `--horizon`, or observe further in (`--prefix-events`).

### 4. Verify and play back

```bash
cargo t4n movie verify build/route.t4m path/to/game.nes
cargo t4n movie replay build/route.t4m path/to/game.nes --screenshot build/route-end.png
cargo t4n movie mesen-check build/route.t4m path/to/game.nes --mesen ~/.local/mesen/Mesen
```

Look at the screenshot before describing the ending. Both emulators end a frame at the same PPU dot, so `movie mesen-check` passes only when MesenCE reaches the goal on exactly the frame this emulator recorded. If it misses, add `--trace` to compare CPU RAM after every frame and name the first byte that diverges; report the miss as a finding. Never pad, shift or re-time a route to make the two agree.

### 5. Report

Narrate what the search found: whether it completed the game and by which rules, which presses matter, which frames are lag, the frames to completion as a property of this movie (not a record), and the identity line. For comparisons use `cargo t4n route bench`, which runs every method over seeds at equal emulated frames from a cold start and prints completion rates with Wilson intervals.

## Recording by hand

```bash
cargo t4n movie record path/to/game.nes --events "220:08 223:00 243:80 246:00" --frames 400 --goal "text:THE END" --out build/manual.t4m
```

Each `FRAME:HEXMASK` tap is held until the next tap. Masks: A `80`, B `40`, Select `20`, Start `10`, Up `08`, Down `04`, Left `02`, Right `01`.
