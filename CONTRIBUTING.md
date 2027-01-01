# Contributing to Tokens4NES

Thank you for looking. The working rules for every change, human or automated, are in [AGENTS.md](AGENTS.md). This page is the short version plus how to run the checks.

## Ground rules

- **6502 assembly on the cartridge.** All ROM code is ca65 assembly in `src/` and `examples/` plus converter-generated tables, enforced by a pure-6502 auditor ([tools/audit/auditor.s](tools/audit/auditor.s)). No C, no cc65 runtime library, no third-party or copied 6502 code.
- **Rust on the host.** Every host tool, check and verdict is Rust in [tools/tokens4nes-cli](tools/tokens4nes-cli). The one exception is test-only: MesenCE, the independent second emulator, can only be scripted in Lua, so [test/emu/mesen_driver.lua](test/emu/mesen_driver.lua) is a single small generic driver that replays commands from the Rust tool and reports raw observations. It holds no game knowledge, expected values or verdicts.
- **Period hardware only.** Commercial MMC1 (SXROM) or MMC5 (EWROM) register maps and stock 2A03 audio.
- **No committed binaries.** ROMs, weights and saves stay out of git and releases. See the [homebrew and release policy](docs/homebrew-release-policy.md).
- **Parity before speed.** Every speed number carries its parity tier and status. No real-hardware claim without the recorded setup.
- **Math changes update [docs/math.md](docs/math.md)** in the same change, including bounds.
- **Writing.** No em dashes, en dashes or emoji, and no tool or AI attribution, in anything written to the repository or forge.
- **Never weaken a check to get green.** Fix the root cause or stop and report.

## Run the checks

The `cargo t4n` alias (in [.cargo/config.toml](.cargo/config.toml)) runs the CLI from the repository root.

```bash
cargo t4n ci list                      # every stage and the job it belongs to
cargo t4n ci local --no-mesen          # the whole CI sequence without MesenCE
cargo t4n ci local --mesen ~/.local/mesen/Mesen       # including the MesenCE job
cargo t4n ci local --only t0,t1t2,specialty --no-mesen  # selected stages
cargo t4n ci t3                        # one stage, exactly as CI runs it
```

[.github/workflows/ci.yml](.github/workflows/ci.yml) only installs toolchains, restores caches and calls one Rust command per step. All step logic, pinned URLs, sizes, SHA-256 checks and receipt and gallery comparisons live in [tools/tokens4nes-cli/src/ci.rs](tools/tokens4nes-cli/src/ci.rs).

`ci local` skips the two setup stages (`cc65`, `mesen-fetch`) unless `--with-setup` or `--only` names them. Both skip themselves when the pinned tool is already installed. `--no-mesen` drops the MesenCE stages and runs the specialty stage's Rust receipt and gallery comparisons without its MesenCE replays. When CI reports that a pinned receipt, capture tree, or provenance block differs, run the printed `--write` command locally and review the diff before committing; `--write` is refused when `GITHUB_ACTIONS` is set.

Every cargo command in `ci` and the `cargo t4n` alias runs with `--locked`, so `Cargo.lock` is authoritative. `ci clippy` denies every clippy warning in both host crates. `ci advisories` runs cargo-deny with `tools/deny.toml` (RustSec advisories, licenses, duplicate or wildcard versions and crate sources) on both crates; it installs the pinned cargo-deny on the runner and skips with a note on a workstation without it. `ci playtest-kit` builds the [flash-cart playtest kit](docs/playtest-guide.md) in a temporary directory and requires its manifest hashes to equal `build-all`'s. Actions in the workflow are pinned to full commit SHAs, both jobs have a timeout, and Dependabot (`.github/dependabot.yml`) bumps the lockfiles and actions daily, grouping minor and patch updates. The hygiene check enforces the pins, timeouts, Dependabot coverage and `--locked`.

### Documentation checks

- `ci readme-captures` regenerates every screenshot the README embeds from the `build-all` ROMs into a temporary directory and fails if any committed image in [docs/captures/readme](docs/captures/readme) differs byte for byte, if [the manifest](docs/captures/readme/manifest.json) names a ROM digest other than the one `build-all` produced, or if the README embeds an image the manifest does not list. After a change that alters a pictured screen, run `cargo t4n captures readme` and commit the new frames with the change.
- `ci docs-links` checks that every relative link, heading anchor (GitHub slug rules) and image in README.md, ROADMAP.md, PRINCIPLES.md, AGENTS.md, CONTRIBUTING.md and `docs/**/*.md` resolves. External links are not fetched; they must be well-formed `https://` URLs.

## Maker tools and shared files

`cargo t4` is the start of the maker tools, with the same verbs in every Tokens4 kit. `cargo t4 help` says which are built, and `cargo t4 doctor` says what is installed. Each verb is one file in [tools/tokens4nes-cli/src/t4](tools/tokens4nes-cli/src/t4).

The files in [t4/shelf](tools/tokens4nes-cli/src/t4/shelf) belong to this repository and are copied unchanged into the other kits. They use the standard library only, name no machine, and are formatted with rustfmt. [shared/sources.tsv](shared/sources.tsv) records the Git blob ID of each one, and both `cargo t4 doctor` and the hygiene check fail when a file and its line disagree. After a wanted edit, put the new ID from `git hash-object PATH` in that list. A kit that copies them runs `cargo t4 doctor --shelf PATH` to compare itself with a checkout of this one, and adds `--take` to copy what is newer. A file marked `changed` needs a reason and is never overwritten.

## What is not Rust

- `test/emu/mesen_driver.lua`, the one generic MesenCE driver. The hygiene check rejects any other tracked script.
- `.github/workflows/ci.yml`, `.github/workflows/host-portable.yml`, `.github/dependabot.yml`, `.cargo/config.toml` and `tools/deny.toml`, which are configuration and hold no step logic.
- External tools that the Rust commands run but that this repository does not write or store: cc65's `ca65`, `ld65` and `sim65` (built from a pinned commit with the system `git`, `make` and C compiler), MesenCE (downloaded from its official release), `cargo` and `rustc`, `curl` for pinned downloads and, on the CI runner only, `apt-get` for the SDL2 runtime.

## Pull requests

Keep a change to one purpose, say which commands you ran and what they showed, and link the issue it closes. Run `cargo t4n ci local --no-mesen` before asking for review; CI runs the same stages plus the MesenCE job.
