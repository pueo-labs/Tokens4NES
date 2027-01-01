# Tokens4 family roadmap

Tokens4 makes games, apps and tools that were not practical for these machines before. Some run modern AI techniques on the machine itself. Others became possible because of AI and new tools on the maker's side, and carry no model at all. Everything runs on stock hardware from a real cartridge or disk.

There are six repositories: [NES](https://github.com/pueo-labs/Tokens4NES), [SNES](https://github.com/pueo-labs/tokens4snes), [Amiga](https://github.com/pueo-labs/tokens4amiga), [C64](https://github.com/pueo-labs/tokens4c64), [Game Boy](https://github.com/pueo-labs/tokens4gb) and [Game Boy Advance](https://github.com/pueo-labs/tokens4gba). This page covers what spans them. Each repository's own `ROADMAP.md` decides its details. State as of 2027-01-01.

Each repository builds alone, and none waits for another to catch up. The goal is equal kinds of capability, delivered the way each machine does it best.

## State

**Works** means a check on main covers it. **Planned** means a milestone in that repository's roadmap.

| Capability | NES | SNES | Amiga | C64 | Game Boy | GBA |
| --- | --- | --- | --- | --- | --- | --- |
| Exact tokens from a real checkpoint | Works, T2 | Works, T2 | Planned, M3 | Planned, 3 | Planned, 3 | Planned, 3 |
| Replay evidence | Own emulator and MesenCE | Snes9x and Mesen-S | CPU replay, no boot | CPU replay, no boot | One emulator core, skips boot | CPU replay, no boot |
| Image for real media | Cartridge | Cartridge | Program file; disk planned, M0 | Program file; disk and cartridge planned, 1 | Cartridge, 32 KiB so far | Cartridge, no valid boot logo |
| Cancellable model job | Works | Works | Planned, M4 | Planned, 4 | Planned, 4 | Planned, 4 |
| Agent loop with tools and memory | Partly: Studio tools, fact ledger | Works with closed tools | Planned, [#21](https://github.com/pueo-labs/tokens4amiga/issues/21) | Planned, [#23](https://github.com/pueo-labs/tokens4c64/issues/23) | Planned, [#22](https://github.com/pueo-labs/tokens4gb/issues/22) | Planned, [#20](https://github.com/pueo-labs/tokens4gba/issues/20) |
| Full assistant app | Preview, [#129](https://github.com/pueo-labs/Tokens4NES/issues/129) | Works, v1; growing in [#205](https://github.com/pueo-labs/tokens4snes/issues/205) | Planned, [#20](https://github.com/pueo-labs/tokens4amiga/issues/20) | Planned, [#22](https://github.com/pueo-labs/tokens4c64/issues/22) | Planned, [#21](https://github.com/pueo-labs/tokens4gb/issues/21) | Planned, [#19](https://github.com/pueo-labs/tokens4gba/issues/19) |
| One maker command, `cargo t4` | Planned, [#179](https://github.com/pueo-labs/Tokens4NES/issues/179) | Planned, [#306](https://github.com/pueo-labs/tokens4snes/issues/306) | Planned, [#35](https://github.com/pueo-labs/tokens4amiga/issues/35) | Planned, [#34](https://github.com/pueo-labs/tokens4c64/issues/34) | Planned, [#24](https://github.com/pueo-labs/tokens4gb/issues/24) | Planned, [#33](https://github.com/pueo-labs/tokens4gba/issues/33) |
| Standalone app | Terminal, Agent Studio | Chat, Agent Studio | Pattern B, M1 | Prompt bench, 4 | Story bench, 4 | Prompt bench, 4 |
| Finished game with the model off | Works | Works | Weather Band, M8 | Late Line 64, 5; Low Water, 8 | Walk Home, 5; Post Office, 8 | Night Ferry, 5; Pocket Campaigns, 9 |
| Speech, pictures, music | Works; the learned pictures trail a fixed control | Works | Planned, M7 | Planned, 7 | Music in one game; rest planned, 7 | Planned, 7 and 8 |
| Model maker | Works, CPU | Works, CPU and GPU | Planned, M6 | Planned, 6 | Planned, 6 | Planned, 6 |
| Physical machine | Not run | Not run | Not run | Not run | Not run | Not run |

No learned language model in the family beats its authored control yet.

## Order, and why

1. **Boot the four newer kits in a system emulator.** Every picture, sound and timing claim there depends on it. Source reading already found faults that CPU replay passes, such as C64 text with no glyph data.
2. **Finish the core on every machine**: a full assistant app and a native agent framework, driven by rules first, plus one game people want to play again.
3. **Build the maker tools** with the same command on all six, and prove them by shipping a small game with each ([#179](https://github.com/pueo-labs/Tokens4NES/issues/179)).
4. **Use real machines early.** A short session with sound, display and a save is useful now.
5. **Bring up exact tokens** on each newer kit with published weights. `stories260K` is a test fixture. It is not the model for a game.

Steps 1 to 3 run side by side across repositories.

## Shared pieces

| Piece | Share | Keep local |
| --- | --- | --- |
| Integer math | Weight rule, tie rules and the meaning of T0 to T3 | Accumulators, residual format, rounding of each kernel. A changed rule gets a new profile name and its own expected tokens |
| Checkpoint and tokenizer | Pinned hashes, tokenizer cases, float reference vectors | Target tokenizer code |
| Model package | Identity, tokenizer hash, source, rights, seed, tensor hashes | Packed layout, banks, disk slices |
| Request lifecycle | The [eight cases](../test/abi/lifecycle-v1.txt) NES and SNES already use | Calling convention |
| Emulator host | The libretro loader from the SNES tools | Machine checks, and NES keeps MesenCE |
| Trainer | Recipe rules and the package it exports | The trainers themselves |

**Copy with a manifest, not a shared crate.**

| | Copied file and manifest | Shared crate |
| --- | --- | --- |
| Build alone, offline | Yes | Needs a second repository or a registry |
| One kit changes a rule | Changes its copy and says so | All six move, or versions split |
| Fixing a bug | Repeated in each copy; the manifest shows which are behind | Once, then six updates |
| Reader sees the whole kit | Yes | No |

Little is worth sharing and it changes rarely. The lifecycle file is already the same Git blob in two repositories, though nothing checks it. Look at a crate again if one shared Rust file needs fixes in three or more repositories twice in a quarter.

## Same words everywhere

- **T0** kernel, **T1** layer and **T2** token are exact matches with a Rust integer reference. **T3** is that reference's fidelity to the float model. None says the output is good.
- Evidence rises from host arithmetic to CPU replay, system emulator, second emulator and physical machine. A result never counts for a higher step.
- A token check runs at least 16 tokens before it supports a speed claim, and a separate run fills the context.
- A scorer with hand-set weights is a rule, not a model.

## Custom models

Each repository keeps one open item for a custom language model. It is separate work, and nothing in steps 1 to 5 waits for it.

## Waiting on the owner

- Physical machines and flash or disk hardware, starting with NES ([#3](https://github.com/pueo-labs/Tokens4NES/issues/3)) and [tokens4snes#68](https://github.com/pueo-labs/tokens4snes/issues/68).
- How the two handhelds may satisfy the boot logo check. Neither repository stores logo data.
- Whether C64 tests may fetch Open ROMs.
- The family mark ([#127](https://github.com/pueo-labs/Tokens4NES/issues/127)), rented compute, and public binaries.

Low Water shares a story rulebook, not an engine ([#128](https://github.com/pueo-labs/Tokens4NES/issues/128)).
