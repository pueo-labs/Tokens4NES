# Speedrun toolset

Host-side Rust tools that take an NES ROM, learn how it plays, search with savestates until the game is complete by its own rules, and record movies that replay bit for bit ([#83](https://github.com/pueo-labs/Tokens4NES/issues/83)). Phase 1's goal is completion: from a cold start and without a scripted route, the search beats the game, and the movie verifies in this emulator and in MesenCE 2.2.1. Route optimization for speed is a later phase; the optimizer ships with its tests but no speed records are published. This repository's cartridges are the test bed; the eventual purpose is games a user brings (see the [roadmap](../ROADMAP.md)). The code is in [tools/tokens4nes-cli/src/tas](../tools/tokens4nes-cli/src/tas) and [nes_emu/snapshot.rs](../tools/tokens4nes-cli/src/nes_emu/snapshot.rs). The [tokens4nes-speedrun skill](../skills/tokens4nes-speedrun/SKILL.md) tells an agent how to drive it.

## Ground rules

- **Bring your own ROM.** The repository never includes or downloads a commercial ROM. Tests use a cartridge assembled inside the Rust test code; CI and the ablation use this repository's own builds.
- **Tool-assisted by construction.** Movies carry a mandatory `label tool-assisted` line and every report says so. Never present a result as an unassisted run, and follow the rules of a community before submitting anything to it.
- **Evidence with every time.** Each reported time is printed with the ROM SHA-256, the movie SHA-256 and the emulator version, core and commit (with `+dirty` when tracked files had uncommitted changes).
- **No network, no telemetry.** Nothing here contacts anything. The planner hook below is off by default and localhost only.

## Verbs

| Verb | What it does |
| --- | --- |
| `observe <rom>` | Probe with seeded random taps; report lag frames, a RAM watch (`--watch LO-HI`), a RAM diff (`--diff A:B`), candidate variables and the screens seen. |
| `route <rom> --category NAME` or `--goal SPEC` | Observe, search (`--method go-explore`, `beam` or `random`, `--budget` emulated frames, `--seed`), record and verify a movie. `--window 0` stops at the first completion and keeps it as found; a nonzero window (16 by default) then runs the frame-window optimizer. |
| `route bench` | Completion rate per method from a cold start, below. |
| `route smoke` | The CI check (seconds on an idle desktop; 23 s under heavy shared load). |
| `movie record <rom> --events ... --frames N [--category NAME]` | Record a movie from `FRAME:HEXMASK` taps; with a category it must complete with every rule kept. |
| `movie verify <movie> <rom>` | Bit-exact replay against every recorded hash. |
| `movie replay <movie> <rom> [--screenshot PNG]` | Play back and show the final screen. |
| `movie mesen-check <movie> <rom> --mesen PATH [--trace]` | Play the movie in MesenCE through the generic driver and require its goal on the same frame; `--trace` compares CPU RAM after every frame. |
| `route mesen-gate --mesen PATH` | The MesenCE CI gate: Go-Explore completes each headline cartridge from a cold start, and MesenCE must complete it on the same frame with every rule kept. |

## Exact snapshots

`NesState::snapshot` captures everything that can change while the console runs: 6502 registers and cycle counter, 2 KiB work RAM, OAM, 8 KiB CHR-RAM, all 32 KiB of PRG-RAM, MMC5 ExRAM, every MMC1 and MMC5 register, PPU registers, latches and read buffer, nametables and palette, frame and VBlank timing counters, NMI state, the controller shift register and poll counter, and the harness flags a verdict reads (emitted tokens, worst NMI, busy and cancel markers). It refuses while a telemetry log (layer recording, APU trace, RAM watch, captures, profiler) is on, so a restore can never leave a log out of step. The struct is destructured without `..` in both directions, so a new emulator field is a compile error until it is saved. The emulator models no APU channel state (writes are logged, `$4015` reads 0), so there is none to save; APU emulation must extend the snapshot when it lands.

Evidence:

- Unit test `restore_and_replay_is_bit_identical_to_a_straight_run`: on a hand-assembled MMC1 cartridge that reads the pad, banks PRG-RAM through the MMC1 serial port, writes CHR-RAM and nametables and runs OAM DMA, a run is snapshotted at frame 120, diverted for 90 frames with other inputs (the test checks that it really diverged), restored and replayed to frame 300. RAM, PRG-RAM, nametables and the rendered frame match the straight run at every one of the 180 frames, the restored snapshot equals the saved one field for field, and the final state hash matches. A snapshot decoded from bytes into a freshly powered machine does the same.
- Unit tests for byte round trip, truncation, trailing bytes, wrong version and a snapshot from a different cartridge.
- `route smoke` repeats the detour test on Midnight Signal (MMC1, 512 KiB): restore after a 150-frame detour replays to frame 400 with equal state hash and pixels.

NROM (mapper 0) was added for bring-your-own-ROM use: PRG mirroring for 16 KiB images, header-selected horizontal or vertical mirroring and read-only CHR-ROM, tested on a hand-assembled image. NROM has no MesenCE accuracy test yet because the repository has no NROM cartridge; MMC1 and MMC5 keep their existing fixed nametable layout, so no existing receipt changes.

## Goals

A goal is clauses joined by `&`, all true at the end of a frame:

| Clause | Holds when |
| --- | --- |
| `text:WORDS` / `!text:WORDS` | the first nametable's visible text does or does not contain `WORDS` |
| `ram:ADDR<op>N` | CPU RAM byte compares true (`==`, `!=`, `>=`, `<=`, `>`, `<`) |
| `prg:ADDR<op>N` | PRG-RAM byte at a flat offset compares true |
| `prgtext:ADDR=TEXT` | PRG-RAM holds the ASCII bytes |
| `notokens` | no model token emitted since power-on (path constraint) |
| `nmi<=CYCLES` | no NMI handler longer than `CYCLES` since power-on (path constraint) |
| `nocancel` | the kit runtime (`$A0`) never cancelled a model job since power-on (path constraint) |
| `never(C1,C2,...)` | on no frame so far did the state clauses `C1`, `C2`, ... all hold at once (rule, checked after every frame in both emulators) |

Numbers are decimal or hex with `0x` or `$`. A run that breaks a path constraint or a rule is out: search drops it on that frame, and `movie verify` names the rule and the frame. Frames to the goal are counted from power-on until it first holds with nothing broken before.

## Completion

A completion is the game's own finished state, read from the game-state flags its source defines, with rules that rule out skipping the content. Reaching an ending screen is not enough. Each definition lives in [completion.rs](../tools/tokens4nes-cli/src/tas/completion.rs) as one `complete` category per cartridge. A movie names it in its `category` line, and `movie verify` then requires that exact goal, that ROM, no broken rule on any frame, and completion. There is one category per cartridge for now.

| Cartridge | Category | Completion, from the source | Headline |
| --- | --- | --- | --- |
| Comet Dispatch | `comet-dispatch-complete` | `prgtext:0xF80=CD01&prg:0xF84>=30&ram:0xB5>=30&never(ram:0x2C3!=0)&nocancel&nmi<=2273`: the shift receipt `CD01` in battery PRG-RAM (`$6F80`, `cd_save_score`) with score 30 and live score `ZP_CD_SCORE` (`$B5`) 30, so the comet of each of the three waves was caught. Rule: `CD_MISSED` (`$02C3`) never becomes nonzero, so no comet is missed on the way. A failed shift also writes a `CD01` receipt; the rule keeps it from ever looking like progress. | yes: a timing challenge with a fail state |
| Museum of Missing Things | `museum-complete` | `prgtext:0xF80=MM01&prg:0xF84==63&never(ram:0xB3==1,ram:0x200!=7)&nocancel&nmi<=2273`: `mm_save_solved` has set all six solved-case bits (`$3F`) under the `MM01` record. Rule: on no frame is a case solved (`ZP_MM_STATE` `$B3` = 1) while its evidence mask `MM_INSPECTED` (`$0200`) lacks one of the three exhibits. The game itself lets a player accuse without looking, so this rule is what makes the run a solved mystery and not six guesses. Wrong accusations are allowed, as in the game. | yes: six deductions, and a wrong accusation does not solve the case |
| Tin Roof Rally | `tin-roof-complete` | `ram:0x10==2&ram:0x1A>=5&nmi<=2273`: the match is over (`mode` `$10` = 2) with the player's side (`home` `$1A`) on five points, the screen that reads ROOF CHAMPIONS. The CPU side reaching five first ("VISITORS WIN") is a loss. | yes: a match the player can lose |
| Midnight Signal | none | Narrative: two menu decisions (`ZP_GAME_STATE` `$B0` reaches 4, the ending, either way) with no fail state, so there is nothing to beat. With the model on, the time is the model's; with it off (`$A9` = 0) an ending is a menu skip. | no |
| Low Water Village | none | Narrative: the gate decision (`$B1`) ends the story whichever way it goes, with no fail state. | no |
| Turtle, Notice Board, Signal Chat, Pulse Deck, Imagine, Voice Booth and the other showcase cartridges | none | Endless or open-ended: no finished state in the source. | no |

`nocancel` uses the emulator's runtime watch: the kit runtime's state byte `$A0` reaching CANCEL after BUSY, which is how Select or B stops a model job on every kit cartridge. Cancelling a model job is never allowed in a completion. A model job that finishes is allowed. Tin Roof has no runtime job, so its goal omits the clause.

Later idea, not built: model categories such as an `ai%` that requires the live model's output to be part of the run (for example Midnight Signal with its transmission, or Comet Dispatch with the live sign-off).

## Observe

A seeded probe plays random one-button taps (about one every 12 frames, held 1 to 4 frames) and keeps every frame's RAM, input, controller-poll flag and screen text. At evenly spaced points it runs savestate counterfactuals: from the same snapshot, tap each button for one frame or press nothing, run a short horizon, and diff RAM. A byte that differs is caused by that button. Bytes are then classified as `frame-counter` (+1 almost every frame), `input-latch` (equals the pad byte), `timer` (counts down), `position` (opposite directions move it opposite ways), `score` (rises, never falls), `mode` (few values, changes next to new screen text) or `input-driven`. The stack page is excluded. The search keys its cells on up to 16 of the discrete ones that change in at most one frame of eight, and taps only buttons that moved one of them. Lag frames are frames in which `$4016` was never read.

## Search

All methods spend one currency, emulated frames; restoring a snapshot is free. Actions are "tap mask for 1 or 2 frames, then release for 0 to 32 frames", and the goal is checked after every frame. A route can never run past the best one found so far.

- **random**: restarts from power-on with random actions.
- **beam**: width 16, expands each state with every live button and two waits, scores by goal progress, novelty of the cell (discovered variables plus the letters and digits on screen) and cells found along the path, keeps one state per cell.
- **go-explore**: archives the earliest-reached state of every cell, picks cells by the count-based weight `1/sqrt(1+chosen) + 1/sqrt(1+seen) + 1/sqrt(1+chosen since last discovery)` (Ecoffet et al., "First return, then explore", Nature 2021), restores and explores eight random actions. A cell also includes every RAM and PRG-RAM byte the goal and its rules name, so a step toward completion is always a new cell, and the weight is multiplied by `exp(60 * progress)`, the level preference of Go-Explore with domain knowledge: one solved Museum case or one Tin Roof point (a progress step of about 0.04 to 0.05) multiplies a cell's weight by 10 to 20. Progress is the share of the goal's state clauses that hold, with partial credit for a counter on its way up and for the bits of a low-bit mask (`prg:0xF84==63`). With `--window 0`, the bench and the gate, search stops at the first completion.
- **optimize** (kept for the later speed phase; not used by the bench or the gate): on a found route, for each press tries removal, then moving it to the earliest frame within a window (16 by default), then a one-frame hold, keeping a change only if the goal is still reached no later. Snapshots along the current route make each trial cost only the frames after the edit.

## Completion from a cold start

`cargo t4n route bench --seeds 8 --budget 300000`. Each method searches from power-on with no scripted route for the cartridge's completion category, rules included, with 300,000 emulated frames per seed and the same observation (900-frame probe, seed 1), actions and cell variables. A search stops at its first completion; no optimizer runs. "Completed" has a 95% Wilson interval over seeds (`stats.rs`). Frames to completion describe the movies found and are not records. Each found movie was recorded with its category and verified bit for bit. Emulator `tokens4nes-cli` 0.5.0, core `t4n-core-2`, measured on the build of commit `8aa60fd` with the Go-Explore level fix of the following commit (the bench printed `+dirty`), 16 host threads, 1,643 s of wall time while other jobs shared the machine. Frames are NTSC frames at 60.0988 Hz. Results are tool-assisted.

| Cartridge | Method | Completed (95% Wilson) | Search frames at completion, median | Frames to completion, median (range) |
| --- | --- | --- | ---: | --- |
| Comet Dispatch | random | 8/8 (0.68 to 1.00) | 63,861 | 237 (230 to 257) |
| Comet Dispatch | beam | 8/8 (0.68 to 1.00) | 17,457 | 222 (217 to 230) |
| Comet Dispatch | go-explore | 8/8 (0.68 to 1.00) | 1,233 | 238 (229 to 260) |
| Museum | random | 0/8 (0.00 to 0.32) | - | - |
| Museum | beam | 8/8 (0.68 to 1.00) | 175,968 | 314 (269 to 364) |
| Museum | go-explore | 8/8 (0.68 to 1.00) | 45,166 | 1,966 (1,586 to 2,534) |
| Tin Roof Rally | random | 5/8 (0.31 to 0.86) | 128,995 | 5,356 (2,925 to 5,943) |
| Tin Roof Rally | beam | 1/8 (0.02 to 0.47) | 287,939 | 914 |
| Tin Roof Rally | go-explore | 8/8 (0.68 to 1.00) | 34,316 | 1,576 (1,392 to 1,952) |

ROM SHA-256: Comet Dispatch `a36cc561...cd34`, Museum `2652e84c...e1c3`, Tin Roof Rally `cd6e2d2e...0938`. The seed 1 Go-Explore movies have SHA-256 `c76ce69c...a323` (Comet, 260 frames), `93e24c94...8837` (Museum, 2,116 frames) and `b4bb9f70...a0d3` (Tin Roof, 1,605 frames). `build/route-bench.md` has every movie path and full hash.

Reading: Go-Explore is the only method that completes all three on every seed, and it needs the fewest search frames on each. Beam solves Museum's deductions with shorter movies but rarely wins a Tin Roof match within the budget. Random play completes the Comet shift and sometimes the match, but never the six Museum cases. Eight seeds per cell are few: read the Wilson intervals, not the point rates. Two search changes made the completions reachable, and both are generic: cells include the bytes the goal names, and selection prefers cells at a higher goal level. Before them, Go-Explore completed Museum on 0 of 4 seeds and Tin Roof on 1 of 4 at the same budget (diagnostic runs, not in the table).


### Superseded: menu skips and speed figures

Earlier versions of this page reported speed figures for goals that were not completions, and they are withdrawn as results:

- "Midnight Signal, Ending 1" (`text:CORRECTION FILED&text:1984 VOICE STAMP&notokens&nmi<=2273`) was a menu skip. It reached the Ending 1 screen with the live model switched off in two menu decisions. That is not a completion; Midnight Signal is narrative and has no completion category.
- "Museum, case solved" (`text:SOLVED! CASE CLOSED`) was one case of six, solved by accusing without inspecting. That is not a completion.
- "Comet Dispatch 30/30" was a genuine completion, but its figure was a speed record from the frame-window optimizer, and this phase publishes no speed records.

The figures were 95, 211 and 87 frames on core `t4n-core-2`, and 94, 210 and 86 frames in phase 1 on core `t4n-core-1`. The scripted `speedrun` baselines were 318 and 233 and the archive champions 248 and 220. Do not cite them as results. The Midnight menu-skip goal survives only as the `route smoke` mechanics check and in the Wave 25 `speedrun` regression bench, both labeled as not a completion. Speed records come back only in the later optimization phase, and only for completion categories.

## MesenCE cross-check

`movie mesen-check` plays a movie in MesenCE through the one generic Lua driver (`pad` and `run` only) and judges the goal in Rust after every frame. The verdict is exact: MesenCE must reach the goal on the frame this emulator recorded. `--trace` instead reads CPU RAM after every frame in both emulators and reports the first byte that differs beyond what the instruction running at the frame end wrote (MesenCE stops a frame in the middle of that instruction, this emulator after it).

### Why the first routes missed, and the fix

The phase 1 routes verified here but missed in MesenCE 2.2.1. `--trace` on the 95-frame Midnight Signal route found the cause. It was frame timing, not PPU warm-up:

- **Frame boundary.** MesenCE ends a frame when the PPU reaches scanline 240 dot 0 (`cpu.cycleCount` 27,278 at its first end-of-frame event, then 29,780 or 29,781 cycles apart). This emulator used to end frames 29,781 cycles after power-on with VBlank at cycle 27,508, so its frame N ended about 2,500 CPU cycles (2,503 at frame 1) later than MesenCE's. The RAM traces agreed except for in-flight bytes until frame 85. The route's one-frame Up tap at frame 84 was read by MesenCE's frame 85 instead, the game ignored it there, and from then on MesenCE's frame counter `$80` ran one behind.
- **VBlank race.** After moving the boundary, the trace still diverged at frame 85. Midnight Signal leaves its loader with `jsr ppu_wait_vblank` (a `BIT $2002` loop). In MesenCE the loop's read lands one PPU dot before the flag sets, which suppresses the flag for that frame (nesdev "PPU registers", PPUSTATUS). The game therefore waits a whole extra frame before enabling NMI. This emulator updated the flag only at instruction ends and missed the race.
- **PPU warm-up is refuted as the cause.** A hand-assembled probe that enables NMI with `$2000` about 12 CPU cycles after reset, without waiting for VBlank, still gets its NMIs in MesenCE, so MesenCE 2.2.1 does not model the warm-up period that real 2C02s have. Modelling it here would make the two emulators disagree, so it stays out, and so does any padding of routes.

The emulator now runs a 2C02 dot clock with:

- frames ending at scanline 240 dot 0, as in MesenCE;
- VBlank set at scanline 241 dot 1 and cleared on the pre-render line;
- the odd-frame dot skip with rendering on;
- the 7-cycle reset sequence;
- a 513 or 514 cycle OAM DMA;
- PPU catch-up before every PPU register, OAM DMA and controller access, so the PPUSTATUS race and the PPUCTRL NMI-enable rule (an NMI at once if VBlank is already set) are modelled;
- NMI polled before an instruction's last cycle.

Each rule has a unit test that cites its nesdev source (`nes_emu::ppu_timing_tests`). Five constants fix where PPU events fall inside a CPU cycle, the PPU position at power-on, the odd-frame and DMA phases and the reset length. They were swept with `--trace` against MesenCE on the CPU probe and the Midnight Signal, Comet Dispatch and Museum routes, and set where all four runs agree on every frame. The core id is now `t4n-core-2`, so phase 1 movies are refused rather than misread.

### Result

The CI stage `mesen-route` (`route mesen-gate`) runs Go-Explore (seed 1, stopping at the first completion within 300,000 frames) on each headline cartridge from a cold start, records the completion movie with its category, verifies it here, and replays it in MesenCE 2.2.1. It fails unless MesenCE completes on exactly the same frame, with every `never(...)` rule checked after every frame there too. Path constraints (`nocancel`, `nmi<=`) need this emulator's runtime watch and are checked here only.

| Completion movie (Go-Explore seed 1) | This emulator | MesenCE 2.2.1 |
| --- | ---: | ---: |
| Comet Dispatch, `comet-dispatch-complete` | 260 | 260 |
| Museum, `museum-complete` | 2,116 | 2,116 |
| Tin Roof Rally, `tin-roof-complete` | 1,605 | 1,605 |

Measured locally with `route mesen-gate` on the build of `aa93d0e` (172 s). A movie's SHA-256 includes its `commit` header line, so the gate's Museum and Tin Roof movies hash differently from the bench copies; their inputs and frames are the same.

Before completion categories, the gate replayed menu-skip and speed routes (Midnight Signal 318, 248 and 95 frames, Comet Dispatch 233, 220 and 211, Museum 257 and 87). All of them reached their goals on the same frame in both emulators, and `--trace` agreed on every frame apart from bytes written by the instruction in flight. Those goals are superseded as results (see above), but the agreement still stands as evidence for the timing fix.

The new timing also moved lag frames in games that wait for VBlank by polling PPUSTATUS or redraw the title every few frames. Two older checks pressed a button for exactly one frame and now hit such a frame: Tin Roof's authored kit route (Start on title lag frame 240, now 241) and the Voice Booth bench harness (now holds a press or release until the game reads the controller). MesenCE traces show the same lag frames in both emulators.

## Local planner hook

[planner.rs](../tools/tokens4nes-cli/src/tas/planner.rs) defines the interface for an optional locally run model that reads what the search sees and proposes subgoals. No implementation ships, and every search runs without one.

- `View` is the whole payload: frame number, screen text, `(address, kind, value)` for discovered variables, the goal and notes. No ROM bytes, paths or user details.
- `Proposal` holds an optional extra goal clause set to reward as progress, a mask of buttons to favour, and the planner's own progress estimate for the log.
- `Planner::propose(&View) -> Proposal` is the only call.
- `--planner URL` is off by default. `check_endpoint` accepts only `http://127.0.0.1`, `http://localhost` or `http://[::1]` with an optional port and path, rejects userinfo tricks such as `http://localhost@host`, and runs before any connection. This build then stops with "no local planner implementation is built in yet" rather than silently running without it.
- A planner is advisory: it can only bias the search, and the goal predicate and movie verification stay the verdict, so a bad planner can waste budget but cannot produce an unverified result. The ablation must report with and without the planner at equal emulated frames once one exists.

## Limits and next phases

- **Emulator fidelity.** CPU and PPU timing now match MesenCE 2.2.1 on frame ends, VBlank, the PPUSTATUS race, NMI and OAM DMA. The emulator still renders each frame from end-of-frame state and does not model scroll registers, sprite-0 hit, mapper IRQs, APU channels, open bus or PPU warm-up (MesenCE 2.2.1 does not model warm-up either, so a hardware run of a warm-up-sensitive route needs its own check). Commercial games that wait on sprite-0 hit or an IRQ stall.
- **Mappers.** NROM (0), MMC1 (1), UxROM (2), CNROM (3) and MMC5 (5) now (with snapshot/restore and probe-ROM unit tests in `nes_emu::machine`); MMC3 next, with MesenCE accuracy tests on freely licensed or in-repo test cartridges.
- **Planner.** A localhost Ollama or in-process Rust backend behind the interface above, with a with-and-without ablation.
- **RNG manipulation and segment reports.** Input-timing search for RNG outcomes, and per-segment route logs compared against the previous best movie.
- **Speed.** Route optimization is the next phase: the frame-window optimizer and its tests are in place, and records will be published only for completion categories, with the same Wilson and bootstrap reporting.
- **Categories.** One `complete` category per cartridge. Model categories (an `ai%` that requires the live model's output in the run) are a later idea.
- **Completion signal.** Go-Explore's level comes from the RAM and PRG-RAM bytes the goal names. A goal with only text clauses gets no level, and a game whose progress is not visible in the bytes the completion reads will search like plain Go-Explore.
