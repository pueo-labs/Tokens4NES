# Tokens4NES

A reference platform for machine learning on the NES. Language, text-to-graphics, text-to-speech and decision models run on period cartridge hardware in 100% 6502 assembly. Rust host tools build console-optimized models and verify the cart against host integer references token by token. `stories260K` is the open-weight parity reference; custom models made for the console sit alongside it. Example games explore the patterns. See [README.md](README.md) and [ROADMAP.md](ROADMAP.md).

## Layout and seams
- Product: `src/` and `examples/` (ca65 6502 assembly only) and `cfg/` (ld65 linker configs). `starters/` holds whole projects to copy: the same assembly rule, plus their pictures, routes and settings.
- Tooling, never linked into the ROM: `tools/tokens4nes-cli/` (all maintained host utilities, converter, float/int references, T0 `sim65` runner, cycle-accurate NES 2.0 emulator, controller replay suites, foundry utility, and hygiene checker in pure Rust), `tools/mesen-wav-shim/` (Linux preload library in Rust that starts the MesenCE WAV recorder for `apu-reference`), `tools/audit/auditor.s` (language-rule auditor, pure 6502 under `sim65`), and `test/emu/mesen_driver.lua` (the one generic MesenCE driver; test-only Lua because MesenCE scripts only in Lua; every MesenCE check and verdict lives in `tokens4nes-cli`).
- Sources of truth: `README.md`, `ROADMAP.md`, `docs/math.md`, `docs/research.md`, `docs/verification.md`. Source, tests and linker configs outrank prose.
- All maintained host utility code and tests use Rust ([#15](https://github.com/pueo-labs/Tokens4NES/issues/15)). The repository is 6502 on cart and Rust on host, with no Python or other in-repo host fallback. This does not change the 6502 cartridge rule. The single Lua file is the generic MesenCE driver; never add game logic, expected values or verdicts to it.
- Not Rust, and nothing else may be: `test/emu/mesen_driver.lua` (the one Lua driver), `.github/workflows/ci.yml`, `.github/workflows/host-portable.yml`, `.github/dependabot.yml`, `.cargo/config.toml` and `tools/deny.toml` (configuration only, no step logic), and external tools we run but do not write or store: cc65 (`ca65`, `ld65`, `sim65`), MesenCE, `cargo` and `rustc`, plus `curl`, `git`, `make` and a C compiler used to fetch pinned inputs and build cc65. CI step logic lives in `tools/tokens4nes-cli/src/ci.rs`; never add shell logic to the workflow or commit shell scripts.
- Agent scratch directory: `.agents/` (gitignored).

<!-- agent-baseline v1. Shared across repositories. Edit the canonical copy, not this block. -->
## Working agreements

### Start tidy, stop tidy
Work here may come from several agent tools, and sessions can end partway through a task.
- **Check first.** Before new work, run `git fetch --prune`, then check `git worktree list`, local and remote branches, and open PRs. Finish, merge or park leftover work instead of starting a parallel attempt. Squash merges hide merged work from ancestry, so check PR state, not only `git branch --merged`.
- **Checkpoint and hand off.** Commit and push at meaningful checkpoints. Before stopping, leave a short handoff note in the PR or commit message saying what is done and what is next.
- **Keep the tree clean.** Fixtures, scratch scripts, logs and generated output go only in the designated test or temp locations or this repository's gitignored agent scratch directory. Remove scratch artifacts before finishing.
- **Leave no orphans.** Merge promptly, delete merged branches, and close finished PRs and issues. Remove a worktree or branch only once its work is merged or pushed, never with `--force`. Run `git worktree prune` for entries whose directories are gone.
- **Goal state.** One `main` with CI passing. Never leave `main` red or work stranded on a side branch.
- **Ask when unclear.** If it is unclear whether leftover work should be finished, kept or removed, stop and ask instead of guessing.

### Evidence over assertion
- Done means the repository's own checks pass on the exact revision and the evidence matches the claim: a test, a smoke run, a measurement. Say which commands ran and what they showed.
- The author of a change never certifies its own work. Tests you wrote or changed are judged by CI or an independent reviewer, not by your summary.
- Never weaken, skip or delete a check, test or lint rule to get green. Fix the root cause, or stop and report.

### Stay current
- Use the latest stable release of dependencies, toolchains, actions and base images. Pins and lockfiles exist for reproducibility and are bumped by automation; they are never a reason to stay on an old version.
- Never downgrade or pin back to make CI pass. A hold needs a reason, a linked upstream issue and an expiry date, and is tracked as debt.
- Fix security advisories by updating.

### Privacy, spend and CI
- Privacy first: no telemetry, analytics or phone-home code. Network calls only for the product's stated purpose.
- No paid service calls, cloud resources or new spend without the owner's explicit approval. Add a dependency only with a stated need.
- Private repositories run CI only on the self-hosted runners, with no hosted fallback. Public repositories never use self-hosted runners.
- Never cancel CI runs, and never set `cancel-in-progress: true`.

### Writing and attribution
- No AI or tool attribution anywhere: no `Co-authored-by` trailer naming a tool, model or bot, no "Generated with" lines, and no tool names as credit in commits, PRs, issues, release notes, comments or docs.
- No em dashes, en dashes or emoji in anything written to the repository or forge.
- Instruction files name no individuals. Say "the owner" or "the maintainer".
<!-- end agent-baseline v1 -->

## Verify
Run the full zero-Python verification pipeline with `cargo test --manifest-path tools/tokens4nes-cli/Cargo.toml && cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- all` (also run automatically by `.github/workflows/ci.yml`): 6502 auditor under `sim65`, Rust converter reproducibility, all NES 2.0 ROM builds with header checks, T0 kernel parity under `sim65 -c`, T3 integer-vs-float fidelity gate, T1/T2 dual-mapper ROM parity, Wave 6 fail-closed pad replays & 4 negative controls, Midnight Signal EN/JA, kit reference games, research ROMs, custom foundry smoke eval, and repository hygiene. Do not restate toolchain versions here; the README pins them.

To run the CI sequence itself, use `cargo t4n ci local` (add `--no-mesen` without MesenCE, `--only a,b` or `--skip a,b` to pick stages, `cargo t4n ci list` to see them). Each workflow step is one `cargo t4n ci <stage>` call.

## Repository gates
- **Language rule:** the ROM is built only from ca65 assembly in `src/` and converter-generated tables. No C, no cc65 runtime library, no third-party 6502 code, no copied routines. Tooling stays in `tools/` and `test/` and is never linked into the ROM.
- **Period hardware only:** MMC1 (SXROM class) or MMC5 (EWROM class) register maps. No code may assume an MCU, FPGA compute engine, extra multiplier or RAM size that no commercial board of that class had.
- **No committed weights or images:** never commit `.bin`, `.pt`, `.gguf`, `.nes`, `.fds` or `.rom` files, or any Nintendo or commercial firmware.
- **Parity before speed:** no speed number in docs, commits or PRs without its parity tier and status beside it. No real-hardware claim without the recorded setup.
- **Math changes:** any change to number formats, tables or kernels updates `docs/math.md` in the same PR, including bounds.
- **Look:** use original scene-specific NES palettes for games. Keep stock terminals and inspectors legible in green or amber phosphor. Check actual controller frames, cue contrast and 16x16 attribute boundaries.

## Deeper docs
- [README.md](README.md): pitch, language rule, how it runs.
- [ROADMAP.md](ROADMAP.md): stages and the parity ladder.
- [PRINCIPLES.md](PRINCIPLES.md): goals and non-goals.
- [docs/math.md](docs/math.md): formats, bounds, multiply cost, error budget, speed estimate.
- [docs/research.md](docs/research.md) and [docs/prior-art.md](docs/prior-art.md): sourced platform facts and prior work.
