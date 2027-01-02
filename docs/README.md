# Tokens4NES documentation

Every page in this folder, grouped by what you want to do. The [project README](../README.md) is the short tour; [overview.md](overview.md) is the longer one.

## Getting started

- [Platform overview](overview.md): what the platform provides, every cartridge build and what it is for, and how model output varies during play.
- [Your first NES picture](make-pictures.md): draw, convert, play and test with `cargo t4 art`, `run` and `test`, in ten minutes.
- [Hardware playtest guide](playtest-guide.md): build every cartridge with one command, what to try on each and a notes template.
- [Capture gallery](captures.md): native screenshots, MesenCE controller replays, uncut playthroughs and level-matched audio comparisons, with ROM hashes.
- [Homebrew and release policy](homebrew-release-policy.md): what may be shared, how to describe compatibility, and why no ROMs are distributed.

## Platform and runtimes

- [Architecture](architecture.md): the two period mappers, bank layout, memory map, NMI console and verification seams.
- [Math](math.md): number formats, bounds, multiply cost, error budget and speed estimate for the 6502 kernels.
- [Cycle cost model](cost-model.md): per-routine profile of the stock cartridges, fitted matvec and attention cost models with held-out errors, and a per-token cycle breakdown.
- [6502 game-AI kit guide](kit-guide.md): runtime ABI, memory map, vblank rules and the Notice Board starter.
- [Wait companion](wait-companion.md): Nib, the sprite character that acts out the model's real progress, its routines, costs and T2 receipts.
- [Battery save gallery](save-format.md): keep Imagine pictures, Pulse Deck songs, Idea Forge cards and typed fact ledger slots on the cartridge, export them to PNG, WAV, text and JSON, or import edited files.
- [Typed fact ledger and state card compiler](fact-ledger.md): gallery kind 5 typed fact ledger in `src/save/ledger.inc`, `FL_CARD_V1` compiler, shared scenarios, every-store power-cut sweeps and SXROM/EWROM measurements (#150).
- [Typing-time prefill and progressive letter reveal](typing-prefill-reveal.md): incremental prompt KV prefill during typing with `tok512` BPE LCP rollback, hidden pause speculation, epoch-gated staggered reveal and SXROM/EWROM measurements (#146).
- [Animated NES story vignette](story-vignette.md): pure-6502 4.0-second dusk belfry animation concurrent with sliced 198-byte int8 classification, live text reveal, 1-frame `B`-cancel, battery SRAM and unbroken 2A03 APU audio on SXROM and EWROM (#154).
- [2A03 APU synthesizer](apu-synth.md): renders any cartridge passage from the Rust emulator to a 44.1 kHz WAV with a cycle-driven APU, measured against MesenCE 2.2.1.

## Models and evals

- [Verification receipts](verification.md): T0 to T3 parity, MesenCE 2.2.1, `MS02` power-loss cuts, preflight, playtest and speedrun, wave by wave.
- [Regions, timing and locales](regions-and-locales.md): NTSC vs PAL 2C07/2A07 timing, OAM refresh deadlines, pitch tables, independent locale pack checks (`en`, `ja`, `fr`) and the support matrix.
- [Harness and evals](harness-and-evals.md): held-out PPL and BPB, 70-token throughput, decoding bake-off, KV-prefix cache and constrained agent.
- [Evaluation rigor and value ladder](evaluation-rigor.md): V0 to V3 value ladder beside parity, Holm/BH multiple-testing policy, preregistered human study plans, Tin Roof exhaustive rigor and the 4-modality Closed/Open benchmark suite.
- [NES console bench](console-bench.md): stock and custom models on the same controller prompts, plus game, music and rendering workloads.
- [NES student experiment](nes-student.md): training commands, held-out results and the faster authored control.
- [Grounded chat student foundry](chat-student-foundry.md): `chat-v1` 84-position budgeter, active-thread isolation, family-disjoint leakage guards, exact interrupt/resume and localized NFC boundary fixtures (#139, #78).
- [Public-text student](external-student.md): a student trained from a public dataset and built into a cartridge.
- [Repeatable model refinement](model-refinement.md): checkpoint selection on development cases before the held-out test.
- [Imagine Studio](studio.md), [the original decoder](imagine.md) and the [five training recipes](imagine-refinement.md) cover drawing from text on the NES.
- [Pip's Radio Booth](voice-booth.md) and [voice coverage](voice-coverage.md): the learned pronunciation model, its APU synthesizer and phoneme coverage.
- [2A03 formant score speech](formant-speech.md): exact-mixer formant fitting, MRT separation, Klatt 78-byte durations, single-bank budgets and 6502 SXROM register-stream parity.
- [Pruned decision-tree G2P](g2p-decision-tree.md): 14.4 KiB 6502-walkable decision tree and Pip 3,072-byte irregular exception table with primary stress bit (#85).
- [Tin Roof Rally](tin-roof-rally.md): a compact learned partner policy in a doubles game.
- [Idea Forge](idea-forge.md) and [Idea Forge Phase 2](idea-forge-phase2.md): game idea cards from authored blocks, six deterministic critics, revisions, a custom title model on the console, QR v2-L payload round-trip and end-to-end game-maker builds.
- [NES music replay](music-replay.md): token-conditioned harmony edits on Pulse Deck and Second Shift; [Second Shift deadlines](second-shift-deadlines.md) covers brief-aware rules and live bar-boundary handoff (#62).

## Games and kit

- [Low Water Village](low-water.md) follows a night crossing from the tide gate to a saved ending; [Low Water look-back contract](low-water-lookback.md) defines the `LW_CARD_V1` state card, authored recombination control and invalidation fixtures (#128).

- [Designing games with a model on the console](model-game-design.md): worked examples, hardware tradeoffs and tests for whether the model improves play.
- [Choose a model for a game](game-components.md): playable examples, actual bank costs and integration contracts.
- [Harbor Signal speech component](game-speech-component.md) and [Dusk Field Notes picture component](game-image-component.md): the reusable speech reader and picture decoder linked into independent games.
- [Choosing a speech or image model for a game](on-device-model-design.md): what transfers from recent work and the deployment criteria.

## Tools

- Save export and import: `tokens4nes-cli save`, described in [the save gallery](save-format.md#host-tool).
- Messages between machines: `cargo t4n link`, described in [sealed messages](sealed-messages.md). Experimental, unreviewed and not for real secrets.
- Playtest kit: `cargo t4n playtest-kit`, described in [the playtest guide](playtest-guide.md#build-the-full-set).
- Authored utility starter: `cargo t4n utility-starter`, described in [the utility starter guide](utility-starter.md).
- Native NES scene composer: `cargo t4n scene-compose`, described in [the scene composer guide](scene-composer.md).
- Chat tool routing and intent diagnostics: `cargo t4n tool-route`, described in [the tool routing guide](tool-routing.md).
- Game maker and agent skill: `tokens4nes-cli game-maker` and [its skill](../skills/tokens4nes-game-maker/SKILL.md), described in [the kit guide](kit-guide.md#6-agentic-nes-game-maker-tokens4nes-cli-game-maker--skill).
- Controller sessions and replays: `tokens4nes-cli player` and the [published sessions](kit-guide.md#replay-the-published-controller-sessions).
- README screenshots: `cargo t4n captures readme`, recorded in [the capture manifest](captures/readme/manifest.json).
- Exploratory host-only CRT diorama showcase: `cargo t4n crt-diorama`, described in [the CRT diorama guide](crt-diorama.md).
- Speedrun and route tools, groundwork for a later stage: observe a ROM, complete it with savestate search, and record and verify tool-assisted movies, with completion rates per method on this repository's cartridges. [Speedrun toolset](speedrun-toolset.md), [movie format](movie-format.md) and [its skill](../skills/tokens4nes-speedrun/SKILL.md).

## Research

- [Platform research](research.md) and [prior art](prior-art.md): sourced platform facts and earlier work.
- [Research briefs](research-briefs/README.md): literature-grounded plans for console graphics, console-native language models, APU speech and evaluation.
- [Graphics representation ceiling](graphics-ceiling.md) (E1 for #77) and [stroke rasterizer timing](stroke-raster.md) (E2 for #77).
- [Native graphics Fast and Quality modes](native-graphics-modes.md): 16x16-aligned metatile/attribute predictor, in-place Quality refinement and 6502 SXROM VBlank parity proof (#77).
- [MMC5 ExRAM Mode 1 profile](mmc5-exram-profile.md): opt-in `$5104 = $01` per-8x8 palette and 2-bank 8 KiB CHR-ROM profile in `scene-compose`, safe VBlank `$5104` switching and side-by-side 16x16 vs 8x8 comparison (#145).
- [Attention-sink KV ring](kv-ring.md): dual-mapper (SXROM and MMC5) 220-position multi-wrap 6502 proof preserving 4 pinned sinks across 2 cache wraps (#108).
- [Equal-cost model designs](equal-cost-models.md): N-gram table, 1.58-bit ternary (5 trits/byte) and Q8_0 compared at an identical 16 KiB bank budget with 95% cluster-bootstrap CIs (#109).
- [Native tile study](native-tile-study.md): what 64, 128 or 192 learned tiles preserve on unseen game screens.
- [Speech, animated portraits and prompt-drawn pictures](voice-and-pixel-research.md): native representations, training sources and acceptance tests.
- [Native agent research](native-agent-research.md): music, memory and performance test designs.
- [Next frontier](next-frontier.md): an early research survey, kept for its reasoning; see its status note.

## Project

- [Roadmap](../ROADMAP.md): where the project is, what is next and what waits, with the parity and value ladders.
- [Design guide](design-guide.md): what we love about this machine, and how we judge what we make for it.
- [Family roadmap](family-roadmap.md): all six Tokens4 repositories on one page, with the order of work and what they share.
- [Roadmap history](roadmap-history.md): earlier plans, wave tables and results, kept as written.
- [Principles](../PRINCIPLES.md): goals and non-goals.
- [Contributing](../CONTRIBUTING.md) and [agent and maintainer rules](../AGENTS.md).
