# Tokens4NES roadmap

## Project status

Tokens4NES is a reference platform for machine learning on the NES, with example games that put each pattern to work ([README](README.md), [overview](docs/overview.md)). This section is the current summary; everything after it is the delivery plan and wave log, kept in the order it was written. Rows 71 to 75 of the production table are numbered plans rather than wave numbers; later waves (76 to 87: faster rescale, CI steps in Rust, the APU synthesizer, the single-rounding quantizer, Nib, speedrun groundwork, Idea Forge, the save gallery, CI hardening and the playtest kit) are recorded in git history and the linked docs.

**Works today, in emulation.** All results come from the Rust NES 2.0 emulator, `sim65` and the independent MesenCE 2.2.1 replays. No physical console run is claimed yet.

- 29 cartridge builds (twenty-one titles) on MMC1 (SXROM) and MMC5 (EWROM), with T0 kernel, T1 layer and T2 token parity on both mappers and the T3 float fidelity gate ([verification](docs/verification.md)).
- The stock `stories260K` runtime and kit, students trained from local or public text, the Imagine picture decoder, the Pip pronunciation model, the Tin Roof Rally partner policy and token-conditioned music edits.
- The [Rust foundry](docs/nes-student.md) trains and resumes CPU students. `foundry verify-run` checks a completed run and exports a model card. The [refinement study](docs/model-refinement.md) compares candidates before opening the test split.
- Nib, the wait companion that acts out the model's real steps ([wait companion](docs/wait-companion.md)), Idea Forge phase 1 with on-console title drafting ([Idea Forge](docs/idea-forge.md)), and battery save galleries with host export and import ([save format](docs/save-format.md)).
- The cycle cost model, graphics representation ceiling and stroke rasterizer timing that start the console-native model work ([cost model](docs/cost-model.md), [graphics ceiling](docs/graphics-ceiling.md), [stroke rasterizer](docs/stroke-raster.md)).
- CI with pinned actions and toolchains, a one-command flash-cart playtest kit, README screenshots regenerated and compared byte for byte, and a no-network link check ([contributing](CONTRIBUTING.md)).
- Recent platform and playable-cartridge waves on `main` (all verified with 100% green dual-job CI):
  - Platform & math proofs: Field Tally utility starter (`cargo t4n utility-starter`, [guide](docs/utility-starter.md)), native NES scene composer (`cargo t4n scene-compose`, [guide](docs/scene-composer.md)), dual-mapper 6502 int8 tool-intent classifier (`cargo t4n tool-route`, [guide](docs/tool-routing.md)), PAL 2C07/2A07 emulator core + 6502 timing/pitch/OAM proof & `en`/`ja`/`fr` locales ([guide](docs/regions-and-locales.md)), 2A03 formant score player at 0.80% CPU ([guide](docs/formant-speech.md)), pruned 14.4 KiB G2P decision tree + Pip exception table ([guide](docs/g2p-decision-tree.md)), evaluation rigor value ladder & preregistration plans ([guide](docs/evaluation-rigor.md)), grounded `chat-v1` student foundry with NFC boundary fixtures ([guide](docs/chat-student-foundry.md)), native Fast/Quality graphics 6502 SXROM renderer ([guide](docs/native-graphics-modes.md)), dual-mapper 4-sink + 80-ring KV cache across 220 positions ([guide](docs/kv-ring.md)), equal-cost 1-bank N-gram/ternary/Q8_0 comparison ([guide](docs/equal-cost-models.md)), and Second Shift bar-boundary deadlines ([guide](docs/second-shift-deadlines.md)).
  - Playable cartridges: Saga Chat NTSC + PAL (`Saga_PAL.nes`) with `SC01` battery SRAM, Up/Down scrollback, cancellable 4-step `CHECK`, sourced `[CARD]`/`[CALC]`, 2A03/2A07 Nib/Mara formant motifs, and live on-cartridge `DIAG` int8 intent classification ([guide](docs/saga-chat.md)); Idea Forge live on-cartridge 6502 QR v2-L share screen (`A` in `MODE_FULL`, optically verified on SXROM & MMC5, [guide](docs/idea-forge.md), [phase 2](docs/idea-forge-phase2.md)); Tin Roof Rally 3-arm partner (`LEARNED`/`RULES`/`IMPERFECT`, [guide](docs/tin-roof-rally.md)); Low Water Village `DOWN` -> `LW_CARD_V1` state-card inspector in `BANK22` ([guide](docs/low-water-lookback.md)); and The Bell Below standalone 6502 text-input mystery RPG prototype (`cargo t4n bell-below`, [guide](docs/the-bell-below.md)).

**Next.**

- [Portable host tools](https://github.com/pueo-labs/Tokens4NES/issues/141). Windows and macOS now have a scheduled `.github/workflows/host-portable.yml` workflow (plus `workflow_dispatch`, never on pull requests or pushes) that builds pinned cc65 and runs Rust tests, strict Clippy, the 6502 auditor, both endings of The Bell Below, docs-links and hygiene. The independent emulator CI stays on Linux x64.

- [Low Water Night Run](docs/low-water.md) has four playable deliveries on both boards. Expand the authored chapter and observe how players learn the three actions before comparing optional recollections ([#128](https://github.com/pueo-labs/Tokens4NES/issues/128)).

- Console-native graphics with a fast mode and a quality mode ([#77](https://github.com/pueo-labs/Tokens4NES/issues/77)) and language models shaped for the console ([#78](https://github.com/pueo-labs/Tokens4NES/issues/78)), both on hardware-sized training.
- [One assistant cartridge](#assistant-and-custom-models) with direct tools, optional contacts and a separate conversation model experiment. Midnight Desk keeps its radio format.
- Idea Forge phase 2: build one of its cards into a new example cartridge with the game maker ([#82](https://github.com/pueo-labs/Tokens4NES/issues/82)).
- Reproducible results ([#151](https://github.com/pueo-labs/Tokens4NES/issues/151)), evaluation rigor ([#86](https://github.com/pueo-labs/Tokens4NES/issues/86)), APU speech ([#85](https://github.com/pueo-labs/Tokens4NES/issues/85)), region qualification ([#79](https://github.com/pueo-labs/Tokens4NES/issues/79)) and wider playtest coverage ([#50](https://github.com/pueo-labs/Tokens4NES/issues/50)).

**Deferred.**

- Custom models that need GPU-scale training or study, tracked as issues labeled [`later`](https://github.com/pueo-labs/Tokens4NES/issues?q=is%3Aissue+is%3Aopen+label%3Alater). CPU experiments can proceed using the evaluation registry from #112.
- Speedrun and route tools on games a user supplies: the last stage on this roadmap. Phase 1 groundwork exists (completion from a cold start on this repository's cartridges, [speedrun toolset](docs/speedrun-toolset.md), [#83](https://github.com/pueo-labs/Tokens4NES/issues/83)); more mappers and route optimization come later.
- The physical NTSC board proof ([#3](https://github.com/pueo-labs/Tokens4NES/issues/3)). It gates only real-hardware claims; emulator work continues meanwhile.

## Delivery order after Wave 88

Use this queue for new work. The earlier tables below preserve the original design and results. Each wave ends with the full local checks, automated regression review, both GitHub jobs green on main and a handoff listing any remaining acceptance criteria. Recheck the actual controller frames, cue contrast, sound, cancel, corrupt inputs and save recovery whenever a player path changes.

| Wave | Work and exit evidence |
| --- | --- |
| 89 | Boot controls and kit integrity (#107, #50). Compare held and fresh presses across the full kit under dirty memory. Check flash copies against a trusted local manifest. Interrupt saves in Imagine and Pulse Deck and reset Pulse Deck during inference and playback. |
| 90 | Finish reset and save recovery (#107). Run the existing routes under multiple seeds, verify valid battery fixtures and extend the reset checks to remaining paths. Check recovery of the previous complete record or documented defaults. Include cancel on the token commit frame. |
| 91 | [Fixed prompts](docs/architecture.md#fixed-prompt-builds) (#106). Optional stock builds for Desk and Low Water, checked against live prefill and the integer reference on both mappers. |
| 92 | [Evaluation baseline](docs/harness-and-evals.md#evaluation-boundaries) (#86, #112). Protect frozen inputs and replay the existing measures with intervals. [Transfer tests](docs/transfer.md) separate spelling families and score twelve more drawing subjects. [Tin Roof Rally](docs/tin-roof-rally.md#what-the-partner-can-predict) checks hidden information, held-out serves and changed wind. Human studies remain pending. |
| 93 | Graphics (#77). [Count, color and placement](docs/imagine.md#placement-and-color) and [stroke controls](docs/stroke-controls.md) have replays. [Magic at the pond](docs/imagine.md#magic-at-the-pond) separates learned bodies from two authored tails. [Layered drawing](docs/studio.md) adds a text-conditioned sketch, fill and scale passes. Next test learned part geometry and recognition on fresh subjects. |
| 94 | Speech (#85). Test the formant score with known phones before fitting pronunciation, timing and units. Compare word families, both emulators and blind transcription separately. |
| 95 | Playability (#50, #62, #1). [Comet Dispatch](docs/playtest-guide.md#comet-dispatch-comet_dispatch_sxrom) covers eight outcomes and retries. [Recovery checks](docs/verification.md#can-the-player-act-again) cover 34 routes on 19 builds, plus boot chords on all 28. Extend to more mid-game states. Check Story Lab onboarding and Second Shift continuity against an on-time rules mix. |
| 96 | Idea Forge phase 2 (#82). Round-trip the card and QR payload, build a selected game through the maker and replay a full authored and live route. |
| 97 | Region and language (#79). [NTSC title clocks and timing refusals](docs/verification.md#region-and-language) cover three Midnight Signal builds. Include PAL elapsed time, music pitch, OAM deadlines and Japanese input. Publish only tested combinations. |
| 98 | Console students (#78, #1). Generalize packing and tokenizer tests on CPU. Compare game jobs at equal board cost against stock and authored controls. Use the [assistant and custom models](#assistant-and-custom-models) sequence for the first chat experiments before the deferred studies. |
| 99 | Deferred model studies (#109, #108). Use the frozen evaluation registry from #112. Compare equal-cost designs, then test longer context against truncation. Require two cache wraps on both boards before adopting a ring. |
| 100 | Deferred routing (#83). Start with owned fixtures, verify cold replays independently and keep ROMs local. Separate completion, optimization and tool-assisted records. |

Physical proof (#3, #1) is a separate release gate once a candidate is stable. Record board, chip, image digest and controller observations. Flash-cart and emulator receipts stay separate.

The [SNES kit work](https://github.com/pueo-labs/tokens4snes/commit/5fc97ba) informs Wave 89. Its [prefix implementation](https://github.com/pueo-labs/tokens4snes/blob/9ed3fc8/tools/tokens4snes-cli/src/prefix.rs) reruns the final prompt token for logits. Check that boundary explicitly on NES and budget 6502 copies and mapper switches. The [SNES picture planner](https://github.com/pueo-labs/tokens4snes/pull/114) gives Wave 93 a way to score scene layout separately from rendering.

## Assistant and custom models

The [Saga Chat preview](docs/saga-chat.md) supports typed arithmetic and written replies with the model off. The remaining plan is for one title. Open straight into a conversation with Nib as the general assistant. Let the player type freely, start another chat or talk to Mara. Keep the Viking theme in the characters, colors and details around the text. The player chooses the topic.

Borrow the [T4S Chat keyboard and reply layout](https://github.com/pueo-labs/tokens4snes/blob/dd11993/docs/models/chat-v1.md). Collapse the keyboard for reading, keep the question visible and give long replies more rows. While a reply runs, a small landscape can move and Nib can react to real steps. Show progress and Stop. Keep tools immediate and let the player read earlier messages during a wait. The [SNES contact plan](https://github.com/pueo-labs/tokens4snes/issues/205) uses Rune as the general assistant and shares the same conversation tests.

| Order | Work | What a controller replay must show |
| --- | --- | --- |
| 1 | [General assistant](https://github.com/pueo-labs/Tokens4NES/issues/129) | With the model off, type SIX TIMES NINE or choose the calculator directly. Check the operands and see 54. A lookup cites its card. An unknown question gets an honest refusal. |
| 2 | [Independent conversations](https://github.com/pueo-labs/Tokens4NES/issues/137) | Keep a draft, cursor, last exchange, note and last confirmed number per conversation. Switch away mid-edit and return. DOUBLE THAT gives Nib 108. A fresh chat asks which number. Share a corrected pet name explicitly and verify that later edits stay private. |
| 3 | [Rust tool selector and native calls](https://github.com/pueo-labs/Tokens4NES/issues/138) | Compare direct selection, rules and a trained selector on the same requests. The model proposes a tool. The 6502 checks ordered arguments and computes the answer. Canceling discards pending results. Changes to notes and sharing require a player action. |
| 4 | [Custom conversation student](https://github.com/pueo-labs/Tokens4NES/issues/139) | Train a separate CPU candidate, verify its run, pack it and check the displayed answer against its source. Fit the active thread and reply within 84 positions. Compare stock, authored and learned replies on held-out families. Keep the stock checkpoint unchanged. |

The [SNES selector trials](https://github.com/pueo-labs/tokens4snes/blob/dd11993/docs/models/tool-intent.md) showed that recognizing intent could still lead to a wrong call. Score tool choice, argument order, exact results, refusals and false calls separately. Use the shared examples for regression. Freeze separate evaluation families before training. Record ROM and RAM use, input length, first visible answer, cancellation and parity in the Rust NES emulator and MesenCE. Keep a learned route experimental until it beats the controls at equal cartridge cost without increasing false calls.

## Original direction


**Midnight Signal** was the first working direction: the NES itself runs a tiny open-weight transformer, and the player meets an original night-shift radio host in a polished controller-first cartridge. Give them a useful creative prompt or a short adventure worth replaying, not a text benchmark wearing a title screen. The 6502 owns real-time state, valid choices and display; the model generates bounded dialogue and flavor, never game authority. Period mapper silicon, original 6502 product code and no external compute remain hard constraints. Host-only conversion, training and emulation keep their own boundaries. No weights or ROM images in git.

Midnight Signal also proves a second deliverable: a **reusable 6502 game-AI kit**, with the stock transformer runtime, a bounded game harness and an independent example ROM. The kit is source and a reproducible integration recipe, not a bundled service.

## Delivery order after Wave 34

Waves 26 to 28 expanded the playable scenes and capture gallery. Waves 29 to 31 added PULSE DECK, Agent Studio, the Rust game maker and its benchmark tasks. Waves 32 to 34 refined controller feedback, quick prompts and in-game presentation. These features are on main. The open issues below specify additional behavior and stronger evidence.

| Wave | Work and prerequisites | Evidence required to finish |
| --- | --- | --- |
| 35. Establish the baseline | Reconcile the two design PRs (#61, #63), public project identity (#55), tool paths and emulator claims (#47). | Clean build and command examples, stale-path negative control, preserved ROM names and capture provenance. Check redirect and release consumers for the rename. |
| 36. Make verification safe and reusable | Isolate Mesen settings and saves (#52), publish versioned ABI lifecycle cases (#46), then pilot the independent replay matrix (#48) with Notice Board and one Japanese Midnight Signal route before expanding it. | Two concurrent runs with private state, pre-existing player files intact, wrong-ROM and wrong-result controls. Name each covered cartridge and route. |
| 37. Repair controller workflows | Exercise the stock keyboard on both mappers (#32), protect custom SYS drafts (#53), distinguish Studio bench modes (#45), complete both Japanese endings (#33). | Real pad sequences from boot through edit, cancel, save and reset. Record first visible fragment separately from decode time. |
| 38. Make the kit reproducible | Run the Notice Board guide from a clean directory (#34), require a model-off route in generated games (#51), extend route and input testing across kit games (#50). | Repeat the public commands twice, test stale outputs, exercise authored completion, and reject a deliberately broken route. |
| 39. Measure before optimizing | Correct the RMSNorm and softmax error contract (#60), freeze held-out corpus and byte accounting (#54), profile actual scene packing and loaded frames (#57). | Independent arithmetic controls, corpus hashes and split provenance, matching output digests, peak RAM and worst-frame costs. Inspect busy frames at native size and CRT crop. |
| 40. Optimize exact math and decoding | Against Wave 39, evaluate the eight-bit quotient (#58), three-product RoPE (#59), then optional DRY decoding (#49) independently. | Keep exact kernels only after T0/T1/T2 and T3 checks on both mapper paths plus measured gain. Evaluate the sampler separately with deterministic seeds and its added memory cost. |
| 41. Improve the reference games | Expand Museum cases (#35), condition Comet sign-offs (#36), retain the Midnight Desk prefix (#37), and make Painter edits and saved postcards inspectable (#38). | Independent model-on/off solutions, input continuity, prefix invalidation, seed replay and visible tile differences. |
| 42. Improve voice, memory and pacing | Golden phoneme traces (#39), timed Club callbacks (#40), two remembered village choices (#41), reproducible radio editions (#42), and moving TURTLE during inference (#43). | Test cold start, reset, interrupted saves, stale work, authored fallback and worst loaded frame on each affected cart. |
| 43. Build the music baseline | Expose token-to-edit causality and seeded playback in PULSE DECK (#44). Use the shared sequencer for a complete rules-only Second Shift arrangement (#62). | Preserve motif and uninterrupted ticks across edits, reject late or stale swaps, capture a full model-off song and compare event digests. |
| 44. Train and evaluate a fitting student | Use Wave 39's held-out measurements to train, resume, pack and evaluate a Rust-foundry student on short English reactions (#56). Evaluate musical edits separately against Wave 43's rules baseline. Compare stock, authored and rules controls for the Story Lab umbrella (#1). | Reproduce the training run, fit the real bank layout, record useful outputs, misses and abstentions with identical budgets. Retain the stock checkpoint as the parity reference. |
| 45. Finish the autonomous arrangement and release rehearsal | Add bounded producer edits and revision checks to Second Shift (#62). Re-run the cross-cart matrix and reconcile remaining software evidence in #1 and #55. | Finish unattended with model on and off. Verify rollback, replay, input and audio under load. Publish exact ROM build instructions and emulator receipts. |

Waves 35, 36 and 37 landed in dependency order. The separate main runs passed for [the baseline](https://github.com/pueo-labs/Tokens4NES/actions/runs/48586699757), [isolated verification](https://github.com/pueo-labs/Tokens4NES/actions/runs/48594027240) and [controller workflows](https://github.com/pueo-labs/Tokens4NES/actions/runs/48602693288). Visual review of the Japanese route then exposed incorrect pattern data behind correct tile IDs. Wave 38 includes that repair alongside the starter and cartridge replay work. The additional story, audio and player-facing criteria in #32, #33, #45 and #46 remain tracked.

Wave 38 reached [green main](https://github.com/pueo-labs/Tokens4NES/actions/runs/48608850134). Wave 39 establishes the [two validation contexts](docs/harness-and-evals.md), [integer arithmetic contract](docs/math.md) and [measured scene budgets](docs/verification.md#wave-39-scene-and-arithmetic-baselines) used to judge Wave 40. Track the remaining cross-console metric discrepancy in #54 and busy-frame art and queue experiments in #57.

Wave 39 passed [both main jobs](https://github.com/pueo-labs/Tokens4NES/actions/runs/48611776097). Wave 40 adds exact division and RoPE kernels, the optional stock DRY sampler and a specialized native classifier for Notice Board's bounded guide. The [mapper measurements and policy comparison](docs/verification.md#wave-40-decoding-and-action-scoring) establish the reference-game baseline.

Wave 40 passed [both main jobs](https://github.com/pueo-labs/Tokens4NES/actions/runs/48616133300). Wave 41 extends four reference games. Museum owns its six solutions, Comet owns the shift score, Desk reuses three resident persona positions on both mappers, and Painter stores the recipe for the finished postcard. The [verification notes](docs/verification.md#wave-41-reference-games) describe what each model call contributes and how to reproduce it.

Wave 41 passed [both main jobs](https://github.com/pueo-labs/Tokens4NES/actions/runs/48619638822). Wave 42 exercises five player interactions while the native runtime is busy. The [cartridge measurements](docs/verification.md#wave-42-cartridge-interactions) include visible setup-to-tag latency for both Club mappers. The [recordings with NES audio](docs/captures.md#cartridge-recordings-with-nes-audio) preserve the actual wait. Wave 43 uses these timing and audio checks for the music baseline.

Wave 43 gives Pulse Deck one editable offbeat harmony lane, a four-seed replay control, rules, pin and bar-boundary undo. Second Shift uses the same sequencer to finish a 16-bar rules arrangement. The [music receipts](docs/music-replay.md) record the timing limit for Wave 45: the stock model delivers its first edit near the end of a complete take. A producer that needs a whole phrase must draft in advance.

Wave 42 passed [both main jobs](https://github.com/pueo-labs/Tokens4NES/actions/runs/48624525521). Wave 44 adds a reproducible Rust trainer and an opt-in Low Water student on SXROM and MMC5. The selected student reproduced 137/160 held-out lines (138 before Wave 80). The authored control achieved 160/160 and has the lower interaction latency. The [student experiment](docs/nes-student.md) records the missed ferry decision, the native abstention and both mapper receipts.

Wave 44 passed [both main CI jobs](https://github.com/pueo-labs/Tokens4NES/actions/runs/48634163951). Wave 45 delivered the [stock producer, locked-channel comparison and four recordings](docs/verification.md#wave-45-second-shift). The constrained head scores just four legal operations in the fixed bank. Wave 45 passed [both main jobs](https://github.com/pueo-labs/Tokens4NES/actions/runs/48637545880).

### Production waves after the first playable takes

The open issues also describe player journeys beyond their original checkboxes. The following order reuses the runtime, controller, memory and audio measurements above. Each row has its own main CI run.

| Wave | Dependency and work | Observable finish |
| --- | --- | --- |
| 46. Creative terminal and bench ([implementation and replay](docs/verification.md#wave-46-postcards-and-studio-guide)) | Use the keyboard, preserved SYS draft and calibrated student from 37 and 44. Add scene and twist choice, keep/continue and a separate Studio lookup with a visible source (#32, #45, #1). | Cold controller runs on both mappers retain text across cancel, distinguish the two settings, show first whole phrase and reject a wrong fact or timing label. |
| 47. Save and recall ([implementation and replay](docs/verification.md#wave-47-save-and-recall)) | Use the two-slot saves and teacher abstention controls for Midnight Signal, Desk and Low Water (#33, #37, #41). | A changed transmission, corrected place and two witnesses produce the right optional line after reset. Uncertain, evicted and torn records take their authored paths. |
| 48. Edit, dispatch and paint ([implementation and replay](docs/verification.md#wave-48-harbor-editing-and-dispatch)) | Build on the clean starter and native game replays (#34, #36, #38). | Edit and reopen a posting, route an emergency under inference, and reopen a postcard after a horizon edit. Compare on/off results, input counts and visible tile changes. |
| 49. Voice and performance | Reuse the score traces, recordings and callback timers (#39, #40, #42, #43, #62). | See the [native performances, input deadlines and held-out music results](docs/verification.md#wave-49-voice-and-performance). Listener preference remains open in #62. |
| 50. Kit and scene budgets | Freeze the preceding effects and exercise the shared lifecycle cases, complete cart route graph, generated projects and busiest frames (#46, #50, #51, #57). | See the [six generated menu edges, 218 kit input variations, memory comparison and measured interrupt writes](docs/verification.md#wave-50-playtest-and-render-work). |
| 51. Cross-console and Story Lab receipts | Reconcile the held-out evidence and device-specific kernels (#54, #56), measure the 2/4/5-trit candidate heads on both mapper profiles, then index exact builds, captures and remaining experiments for #1. | See the [signed 512-row comparison on both mappers](docs/math.md#packed-ternary-head-experiment), [cross-console corpus results](docs/harness-and-evals.md) and [trained student and rejected teacher pilot](docs/nes-student.md). Hardware proof remains in #3. |
| 52. Controller observation and sprite pressure | Use the stable ROMs and route evidence from waves 48 to 51 to exercise the visible player interface (#50, #57). | [Two player routes, input response and sprite precedence](docs/verification.md#wave-52-controller-observations-and-sprite-pressure). |
| 53. Station witness and continuous music | Use the verified save, controller and audio paths to connect Midnight Signal clues and keep Second Shift playing through a late model return (#1, #62). | [Both clue orders, four timed handoffs and the blinded listening panel](docs/verification.md#wave-53-station-witness-and-continuous-music). |
| 54. Compare beam treatments and assisted waiting | Use wave 52 visible pixels and wave 53 cartridge revisions to test cosmetic changes, overload and controller waiting (#50, #57). | [Frame comparison and publication budgets](docs/verification.md#wave-54-title-beam-and-visible-waiting). |
| 55. Make the long wait playable | Use the existing TURTLE pond, narrator and rendering budget for an optional controller pastime. | [Native recording, controls and scoring](docs/captures.md#a-game-while-the-narrator-thinks) and [replay conditions](docs/verification.md#wave-55-reed-hop). |
| 56. Animate the unattended pond | Add an original two-cell firefly to the existing wait and give Select a small interaction during narration. | [A normal-speed visit](docs/captures.md#call-the-pond-firefly), a matched no-call control and unchanged journal tokens. |
| 57. Give the games their own colors | Use the mapper and input budgets from waves 50 to 54 and the waiting pond from wave 56. Apply game-specific colors, preserve the terminal phosphor and inspect the actual Japanese and English layouts. | [Fourteen cartridge frames, provenance and a normal-speed recording](docs/captures.md#cartridge-color-gallery). |
| 58. Play from the displayed picture | Exercise the controller protocol against the colored dispatch lanes, using ordinary screenshots and optional visible-only cues (#50). | [An adaptive 30/30 route with matching inputs and measured observation bytes](docs/verification.md#wave-58-visible-dispatch-pilot). |
| 59. Publish portable controller traces | Freeze both pilot routes after wave 58 so future play sessions can use the same controls and ROM identities (#50). | [Inputs, complete replies and local comparison](docs/kit-guide.md#replay-the-published-controller-sessions). |
| 60. Train from public text | Project licensed data into actual keyboard and output budgets (#68). | [Held-out measurements and student build](docs/external-student.md). |
| 61. Establish the console bench | Compare frozen terminal prompts, mapper results, gameplay and music under a shared workload definition (#69). | [Controller measurements and workload guide](docs/console-bench.md). |
| 62. Refine against the cartridge | Use the frozen bench to select checkpoints on development cases before opening held-out data (#70). | [Reproducible study and deployment decision](docs/model-refinement.md). |
| 63. Build Tin Roof Rally | Apply the bench to a compact decision-only model and a complete cooperative sports game (#71). | [Match results, policy and native screenshots](docs/tin-roof-rally.md). |
| 64. Build Imagine | Train a compact text-conditioned pixel decoder and accept free text on a cartridge keyboard (#72). | [Rebuild the decoder, play the cartridge and inspect all 13 native images](docs/imagine.md). Compare held-out silhouettes with fixed and retrieval controls. The fixed control still leads on both cohorts. |
| 65. Refine the pixel model | Use the frozen image panel and its reserved development drawings to compare subject discrimination and ink overlap (#73). | [Five training recipes, frozen selection, held-out results and visible misses](docs/imagine-refinement.md). |
| 66. Build a speaking portrait | Compare learned pronunciation and native image representations. Reuse the held-out and controller protocols to test one clock for sound and animation (#74). | [Model, emulator replays and playable recording](docs/voice-booth.md) and [speech and graphics design alternatives](docs/voice-and-pixel-research.md). |
| 67. Embed the trained components in independent games | Build on the Wave 64 image and Wave 66 speech cartridges. Extract the native routines, link each in its own game, verify the rendered result and measure bank occupancy (#75). | [Game callers, controls, memory and captures](docs/game-components.md). The [held-out tile study](docs/native-tile-study.md) measures the representation ceiling before any caption-to-tile training. [Next experiments and deployment criteria](docs/on-device-model-design.md). |
| 68. Prepare every cartridge for a playtest | Review all 26 cartridges in the emulator for controls, screen layout, security and timing faults. Fix what a player would hit. Add press-twice confirmation before erasing saves, power-on mapper setup for the native carts and a guide for console play sessions (#3, #50). | [Hardware playtest guide](docs/playtest-guide.md) and [gallery](docs/captures.md). |
| 69. Reach the title sooner and finish the controls pass | Check the boot tables with a byte-wise CRC so the first picture appears 100 frames sooner. Rebase frame-counted receipts by the measured shift. Make two-button chords reliable and keep every screen inside its vblank budget (#3, #50). | Receipts that reproduce the earlier screens exactly, 100 frames earlier. |
| 70. Use one name everywhere | Rename the CLI, skill, runtime symbols, environment variables and stock ROM files from the earlier project name to Tokens4NES. | One consistent name in tools, docs and links. |
| 71. Make console graphics look excellent | Treat text to graphics as predicting native NES structures (tile patterns, tile maps, 16x16 palette regions, sprites) instead of pixels. Add a fast mode (best picture in about 10 seconds) and a quality mode (best picture in about 5 minutes). Test a learned tile vocabulary, structured layout and bounded refinement, and judge results blind against fixed controls (#77). | [Plan and evidence required](https://github.com/pueo-labs/Tokens4NES/issues/77). |
| 72. Make language models for the console | Generalize the 6502 forward pass, bank layout and converter beyond the stories260K shape. Add a Rust architecture search, tokenizer trainer and quantization-aware training. Ship one model tailored to a game job (#78). | [Plan and evidence required](https://github.com/pueo-labs/Tokens4NES/issues/78). stories260K stays the parity reference. |
| 73. Make every wait fun to watch | Add a reusable wait companion to the kit: a sprite character that thinks, sketches or dances in response to real model progress, with player input and cancel always live, at a measured cost under the vblank budget (#81). | Delivered as Nib in Wave 84: [routines, costs and T2 receipts](docs/wait-companion.md). |
| 74. Forge game ideas on the console and build one | Idea Forge runs an on-console agent loop that writes one-page game designs from a random or typed seed, cycles ten candidates and shows the pick as a QR code. A chosen card is then built into a new example cartridge with the Rust game maker and the agent skill (#82). | Built on SXROM and MMC5: [Idea Forge](docs/idea-forge.md) with T2 card parity, battery gallery, live 6502 QR v2-L share screen (`A` in `MODE_FULL`, optically decoded from PPU RGB24), and [phase 2 game-maker bridge](docs/idea-forge-phase2.md) ([#82](https://github.com/pueo-labs/Tokens4NES/issues/82)). |
| 75. Let agents learn, route and replay games | Host-side Rust toolset and agent skill: RAM and screen observation, savestate search (beam, Go-Explore, frame-perfect windows), an optional local planner model, and verified movie files. Bring your own ROM; results are labeled tool-assisted (#83). | [Plan and evidence required](https://github.com/pueo-labs/Tokens4NES/issues/83). |
| Later: speedrun toolset on user-supplied games | Not current. Our own cartridges are only the test bed; the purpose is popular games a user brings. More mappers, each with MesenCE accuracy tests (NROM, UxROM and CNROM done; MMC3 next, then others). Completion first, then route optimization on those real games. The local planner behind the existing localhost-only interface. Every result labeled tool-assisted, with ROM, movie and emulator identity. | Later stage after #83 phase 1. |

### Native inference and agent work across the waves

Each Tokens4 project should own its device implementation. Share scenario descriptions, action semantics and expected observations across projects. For NES, keep inference, action scoring, validation, cancellation and game effects in ca65. Reserve the Rust host for the oracle, packing, training and replay. Preserve separate results for SXROM and EWROM.

| When | NES implementation and decision |
| --- | --- |
| Waves 36 and 37 | Record the existing token-ID router as a baseline. Add a small, typed action set and an explicit abstain path for one read-only scene skill. Use the current scene and request handle to validate an action before applying it. Replay two decisions across a scene change with a wrong clue, a revoked action and cancellation. |
| Waves 38 and 39 | Run matched intent pairs with stock weights, identical controller events, seeds and deadlines. Compare against the token-ID router and an authored rules policy. Report correct useful choices, incorrect choices, abstentions, stale effects and first useful frame. Link each receipt to the ROM and mapper. |
| Wave 40 | Profile candidate scoring on the actual mapper and only specialize after comparison with the full 512-logit head plus the same mask. Verify ties, scaling, mask changes and the abstain-only case. Count bank switches, peak bytes, loaded NMI cycles and whole-turn latency with audio and display active. |
| Waves 41 to 45 | Reuse the proven contract for a second game with different effects. Evaluate a device-fit student against stock on held-out intents. Keep the useful implementation even if the most elaborate candidate loses. Qualify subjective player benefit separately. |

Each wave ends with a bug hunt across reset, re-entry and boundary inputs, a security review of changed input, file and save boundaries, and a design critique of the player or developer workflow. Fix findings and rerun their negative controls. Profile changed hot paths against the preceding green revision with identical fixtures. Run the full local suite, merge the wave, and verify both GitHub CI jobs on the resulting main commit before beginning the next wave. Keep issues open for missing acceptance evidence.

Physical NTSC proof (#3) and subjective listening or blind player preference can be collected later. They gate only the corresponding claims. Software delivery proceeds with labeled emulator, controller, pixel and audio-trace evidence.

The [native game design guide](docs/model-game-design.md) and [music and benchmark research](docs/native-agent-research.md) describe the design controls. Measure prompt processing and generation separately, following the distinction in [llama-bench](https://github.com/ggml-org/llama.cpp/blob/master/tools/llama-bench/README.md). Constrain candidate actions before committing game state, then test whether the legal action actually helps the player. [PICARD](https://aclanthology.org/2021.emnlp-main.779/) provides the incremental decoding precedent.

## Historical baseline and engineering envelope

- At baseline `c84ea34`, a fresh pinned-toolchain run passed audit, converter repeatability, T0/T3 and dual-mapper T1/T2 (five presets × eight generated tokens per mapper). The headless C runner injects a preset ID; it does **not** prove controller flow or CRT output. Independent MesenCE 2.2.1 matched four greedy SXROM tokens and rejected a wrong checksum. Its MMC5 run timed out, including a follow-up waiting for first token or explicit self-test failure. The cause is not known; hardware is not tested. See [#3](https://github.com/pueo-labs/Tokens4NES/issues/3) and [#5](https://github.com/pueo-labs/Tokens4NES/issues/5).
- Lead with SXROM for player acceptance while both targets keep existing parity. The [MMC1 driver](src/mapper_sxrom.inc) combines outer PRG selection and SRAM-bank bits; fixed banks 15 and 31 must remain mirrored, and NMI must never write mapper registers. EWROM has different RAM, CHR-ROM and mapper behavior; it is a distinct target, not a faster build assumed equivalent. Baseline ROM: 512 KiB PRG on both, 8 KiB CHR-RAM on SXROM, 8 KiB CHR-ROM on EWROM. A [NES 2.0 image](https://www.nesdev.org/wiki/NES_2.0) is not the board-specific raw payload. [MMC1](https://www.nesdev.org/wiki/INES_Mapper_001) · [MMC5/EWROM](https://www.nesdev.org/wiki/MMC5).
- [KV addressing](src/model/forward.inc) uses 340 bytes per position: 12 slots in PRG-RAM bank 0 after its 4 KiB working area and 24 slots in each of banks 1-3. At 84 positions there are only 16 + 32 + 32 + 32 = **112 raw tail bytes**, not a contiguous save region. Audit each bank, internal RAM/stack and CHR tiles before adding assets, text queues or saves. If the new feature needs space, size a named reservation and explicitly prove the resulting context cap; never assume free switchable PRG-ROM helps working RAM.
- NTSC gives about [2,273 CPU cycles from NMI to rendering](https://www.nesdev.org/wiki/Cycle_reference_chart), not an entire frame to update the PPU. Keep NMI fixed-bank and use bounded updates for dirty tiles, input and audio; measure worst-case interrupt/VBlank and stack paths under concurrent use. Define ring-full/backpressure behavior rather than silently overwriting text. Use [overscan guidance](https://www.nesdev.org/wiki/Overscan) and check real crop/contrast. Do not extrapolate to PAL.
- Timing anchor: the stock BOS-only first token took 12.16 s MMC5 / 16.77 s SXROM in NTSC-equivalent headless cycles from preset entry (T2 exact at the baseline; the current 70-token run reaches its first token in 9.48 s MMC5 / 12.94 s SXROM, T2 70/70, [eval receipts](docs/eval-receipts.json)). Six-position `one_day` took 75.13 s / 105.24 s. Title and authored setup should be immediate; avoid making controls, essential clues, or progression wait for inference. Measure **confirm to useful visible fragment**, not just steady-state tokens/s. Record title/input feedback and cancel-to-idle separately; if a kernel cannot stop mid-step, state its tested safe boundary.

## Wave 6: reproduce and lock the platform [DONE in independent MesenCE 2.2.1; #3 physical board open]

[#5](https://github.com/pueo-labs/Tokens4NES/issues/5) **CLOSED / PASS**, with [#3](https://github.com/pueo-labs/Tokens4NES/issues/3) open for physical NTSC console hardware. Root cause of the independent MesenCE 2.2.1 MMC5 timeout was isolated against MesenCE `MMC5.h`: real MMC5 silicon powers on in 8 KiB PRG Mode 3 (`$5100=$03`, `$5117=$FF`), mapping only `$E000-$FFFF` to ROM while `$C000-$DFFF` maps to PRG-RAM `$00`. Fixed via a `$FFE0` `BOOT_E000` power-on stub in `cfg/mmc5.cfg`, `src/rom_mmc5.s`, and `src/rom_midnight_mmc5.s`. Upgraded the MesenCE stock verifier (today the Rust `verify` case in `tools/tokens4nes-cli/src/mesen_cases.rs`, run through [test/emu/mesen_driver.lua](test/emu/mesen_driver.lua)) to strict mode separation (`token-only` vs `controller`) with real Port-1 pad input, PPU nametable/palette checks, pixel-level PNG diffs, and 6 fail-closed negative controls, driven by `tokens4nes-cli mesen-verify` in its own dedicated CI job. Both SXROM and fixed MMC5 Mode 3 pass **10/10 cases on real MesenCE 2.2.1**. No physical hardware claim before #3 passes.

**Exit:** green reproducible stock baseline, checked bank/cycle map and controller/CRT-crop replay for the claimed lead target; MMC5 Mode 3 boot fix verified in the cycle-accurate harness and ready for independent MesenCE re-check. No hardware claim before #3 passes.

## Wave 7: play one good scene [DONE in headless NES-2.0 harness]

[#4](https://github.com/pueo-labs/Tokens4NES/issues/4), with localization layout from [#8](https://github.com/pueo-labs/Tokens4NES/issues/8). Implemented in Midnight Signal (`src/game/midnight_signal.inc`) with zero-wait controller-first title screen, Act 1 choice ("Answer the Signal" `[1, 338, 286]` vs "Trace the Bearing" `[1, 346]`), bounded 4-token live bursts, safe layer-boundary `B`-cancel (<= 1/5th token, 0 stale tokens), explicit no-result messaging, and instant `MODEL: OFF` authored mode.

## Wave 8: finish the small game [DONE in headless NES-2.0 harness]

[#9](https://github.com/pueo-labs/Tokens4NES/issues/9). Completed two-path adventure in Midnight Signal with Act 2 decision, 2 materially distinct earned endings, separate World Seed (0..3) and Narration Seed (LFSR-16), optional `SELECT`-toggled Model Inspector, and checksummed battery-backed `"MS01"` checkpoint save in `$6F80-$6FFF` (disjoint from the 32 KiB KV cache) with verified corrupt-SRAM recovery (`tokens4nes-cli midnight`).

## Wave 9: package the claimed scope [DONE in headless NES-2.0 harness]

[#8](https://github.com/pueo-labs/Tokens4NES/issues/8). Built English (`midnight_signal_sxrom.nes`, `midnight_signal_mmc5.nes`) and kana-first Japanese UI (`midnight_signal_ja_sxrom.nes`, Bank 21 katakana CHR tiles `$80-$FF`, assemble-time `PAD28` width enforcement) editions sharing the same interaction contract. Saved and visually verified 256x240 RGB24 PPU captures in `docs/captures/` and published honest provenance-labeled screenshots in `README.md`.

## Wave 10: share the reusable core [DONE]

[#12](https://github.com/pueo-labs/Tokens4NES/issues/12) and [#15](https://github.com/pueo-labs/Tokens4NES/issues/15). Extracted the reusable versioned 6502 transformer runtime (`TOKENS4NES_ABI_VER = $01` in `src/runtime/tokens4nes_rt.inc` + one-line `src/runtime/tokens4nes_rt_bundle.inc`), proved it in a completely unrelated example ROM (`examples/notice_board/` with zero Midnight Signal code copied), documented the integration and memory/VBlank/cancel contract in `docs/kit-guide.md`, and shipped the offline Python-free Rust host CLI (`tools/tokens4nes-cli`: `doctor`, `inspect`, `pack`, `convert`, `build`) verified 37/37 files byte-for-byte identical to Python `convert.py`.

## Wave 11: grow by using the kit in different games [DONE]

Implemented and verified both reference games on the unmodified reusable 6502 kit (`src/runtime/tokens4nes_rt_bundle.inc`), built Python-free via `tokens4nes-cli`:
- [#13 Museum of Missing Things](https://github.com/pueo-labs/Tokens4NES/issues/13) (`examples/museum/`): 3-exhibit authored logic mystery solving identically with `MODEL: ON` or `MODEL: OFF` (`"MM01"` SRAM receipt) plus optional 4-token live curator caption (worst NMI 1,906 cyc).
- [#14 Comet Dispatch](https://github.com/pueo-labs/Tokens4NES/issues/14) (`examples/comet_dispatch/`): 60 Hz real-time orbital routing action game achieving an identical deterministic `30/30` score (`"CD01"` SRAM receipt) with `MODEL: ON` or `MODEL: OFF` and serial intermission radio sign-off (worst NMI 1,363 cyc).
- Concrete reusable kit improvement merged back from building independent consumers: moved `rom_selftest` + `crc16_bank_8000` into `src/runtime/tokens4nes_rt.inc` and added `src/runtime/tokens4nes_rt_bundle.inc` for one-line consumer integration.

## Optional research lanes & Waves 12-16 status

| Lane | Status & Evidence |
| --- | --- |
| **Wave 12: 100% Rust host cutover** ([#15](https://github.com/pueo-labs/Tokens4NES/issues/15), [#17](https://github.com/pueo-labs/Tokens4NES/issues/17)) | **DONE.** All host utilities, float/int references, `sim65` T0/audit drivers, cycle-accurate NES 2.0 emulator, controller replays, PNG capture renderer, and hygiene checker run in pure Rust (`tools/tokens4nes-cli`). Legacy Python scripts and Python CI setup removed; detailed receipts split into [docs/verification.md](docs/verification.md). |
| **Wave 13:** [#10 Original-character chat](https://github.com/pueo-labs/Tokens4NES/issues/10) | **PROTOTYPED & VERIFIED.** `examples/signal_chat/` (`signal_chat_sxrom.nes`): 3 live quick-reply intents + 1 bounded unsupported authored reply, turn numbering, `[LIVE]` vs `[AUTH]` tags, `CTX: XX/84`, `B`-cancel, `START` reset, worst NMI `1,817` cyc, real capture in `docs/captures/signal_chat_sxrom.png`. |
| **Wave 14:** [#6 Prompt Painter](https://github.com/pueo-labs/Tokens4NES/issues/6) | **PROTOTYPED & VERIFIED.** `examples/prompt_painter/` (`prompt_painter_sxrom.nes`): 20 hand-authored 8x8 2bpp pixel-art tiles + 24x10 deterministic scene grammar modulated by live `stories260K` tokens vs `GRAMMAR ONLY` control; repeat-seed bit-identical, 122 differing tiles across contrasting prompts, worst NMI `1,799` cyc, captures in `docs/captures/prompt_painter_*.png`. |
| **Wave 15:** [#7 Original speech](https://github.com/pueo-labs/Tokens4NES/issues/7) | **PROTOTYPED & VERIFIED (emulator APU trace).** `examples/signal_voice/` (`signal_voice_sxrom.nes`): Stage A authored 3-note 2A03 chime + Stage B pure-6502 2A03 Pulse/Triangle/Noise formant/phoneme synth serialized over live generated ASCII text (< 350 B fixed ROM, 0 DMC controller interference, 30 vs 26 distinct APU phoneme writes on reject control, worst NMI `1,843` cyc). Physical-hardware listening check remains part of Stage 6 (#3). |
| **Wave 16:** [#2 Custom student/foundry](https://github.com/pueo-labs/Tokens4NES/issues/2) | **IMPLEMENTED & VERIFIED.** Pure-Rust offline `tokens4nes-cli foundry` (`prepare`, `smoke-export`, `eval`): local JSONL ingestion, family-disjoint split, exact/near-copy leakage rejection, 84-token cart-budget check (no silent truncation), deterministic smoke export with explicit custom hash manifest, and frozen side-by-side comparison vs stock `stories260K`. |
| **Waves 17-20: MesenCE 2.2.1, 6502 Perf, Evals & Agent Harness** | **DONE.** Independent MesenCE 2.2.1 strict suite (10/10 PASS, separate CI job); 3 bit-exact 6502 kernel speedups (`matvec_qsq` `64.45 cyc/MAC`, MMC5 sign-split zero-skip, prefill LM-head skip); Evals 1-5 (`PPL 5.707`, 100% Top-5, 70-tok all-4-RAM-bank stress, `Min-P`+`DRY` bake-off, 6502 cycle profiler); `RKV1` KV-prefix caching (`3.60x` prefill TTFT speedup) & constrained Q9 logit-guided `agent` (`4/4` valid in `75/84` ctx); security & bug-hunt hardening (14/14 unit tests, 0 `unsafe`). See [docs/harness-and-evals.md](docs/harness-and-evals.md). |
| **Waves 21-25: Hardened Runtime, MS02 Save, MesenCE Full-Game, Preflight, Playtest/Speedrun, 2bpp Art, `$4011` DAC Speech & 15-Cart Lineup** | **DONE (emulator + MesenCE 2.2.1 verified; #3 physical hardware open).** Hardened `#22` Kit ABI lifecycle (`sim65` verified); `#21` dual-slot transactional `MS02` save (17/17 byte-boundary power-loss cuts + `MS01->Slot B` migration); `#24` NMI VBlank budget drop (`1,247` cyc SXROM / `1,252` cyc MMC5 / `366` cyc JA) + lock-free SPSC pad queue + 2C02 VBlank enable sync; `#20` 2x2 "Correction for the Record" discrepancy; `#19` independent MesenCE 2.2.1 Midnight Signal full-game suite (8/8 PASS); `#29` deep offline `rom-check` preflight (15/15 ROMs); `#23` non-clobber staged `build` + SHA-256 `doctor` + pitch-first README; `#25` zero-cost Rust `playtest` (4/4 routes + 8/8 1-frame tap phases) & `speedrun` bench (`322f->238f` Midnight Signal, `336f->323f` Comet Dispatch; superseded figures, and the Midnight Signal times are a menu skip to the Ending 1 screen with the model off, not a completion ([completion](docs/speedrun-toolset.md#completion)); the champion depended on `HashMap` order until Wave 85; the current deterministic values (`322f->250f` and `236f->223f`) are in [docs/verification.md](docs/verification.md)); 2bpp phosphor pixel-art tile atlas (`src/font_chr.inc`); `#26` Midnight Desk motif conditioning; `#27` Intermission Club; `#28` Low Water RPG Village; `#31` Nowhere AM + pure-6502 `$4011` 7-bit DAC formant speech (`src/kernels/dac_speech.inc`, 962 DAC writes); 15th cart `TURTLE` multi-day slow-LLM pond journey; and [docs/next-frontier.md](docs/next-frontier.md). |
| PAL timing; Famicom Keyboard | Independent hardware compatibility work with separate acceptance receipts, not inferred from NTSC/pad support. |

## Completed baseline phases (historical)

## The parity ladder

The float reference (`FloatTransformer`) and integer reference (`IntTransformer`) live in `tools/tokens4nes-cli/src/ref_model.rs`. `FloatTransformer` matches llama2.c `run.c` on `stories260K.bin` + `tok512.bin`; `IntTransformer` implements [docs/math.md](docs/math.md) bit-for-bit. Both are pure-Rust host tooling, never linked into any ROM.

1. **T0 kernel parity:** each 6502 kernel (quarter-square matvec, MMC5 matvec, RMSNorm, softmax, SiLU, RoPE, argmax, sampler, CRC-16, tokenizer) matches `IntTransformer` bit for bit under `sim65` on randomized and edge-case vectors (all-127, all-minus-127, zeros, single nonzero).
2. **T1 layer parity:** per-layer activations of the built `.nes` ROMs, dumped from `tokens4nes-cli` (`nes_emu.rs`), match `IntTransformer` bit for bit.
3. **T2 token parity:** the ROM's generated token IDs and running CRC-16 match `IntTransformer` for every receipt prompt.
4. **T3 model fidelity:** `IntTransformer` against `FloatTransformer`: top-1 agreement, max logit difference, mean and max KL divergence, teacher forced, on a fixed multi-prompt corpus, plus zero residual saturation.

**No speed number without its parity status next to it.** **No real-hardware claim without a real-hardware run.**

**CI.** Because this repository is public, GitHub Actions CI runs on GitHub-hosted runners (`ubuntu-latest`) with no self-hosted runners, building the pinned cc65 toolchain from source/cache and never needing Nintendo ROMs or commercial firmware.

## The value ladder

Parity asks whether the cartridge computes what the host predicts. Use a separate grade for the evidence that a feature helps.

| Grade | Evidence required | Example of the claim it supports |
| --- | --- | --- |
| V0 | A defined metric with an interval over independent units | Integer and float agree on a stated fraction of positions in the held-out stories. |
| V1 | A paired comparison that beats a declared authored control on that metric | Context reduces phone edits against a letter lookup on this dictionary split. |
| V2 | An automatic judge calibrated against independent people, with pair order swapped and agreement at least as high as between people | The judge can screen future candidates for this task. |
| V3 | A preregistered, blinded, consented human comparison | Participants in this study recognized more captions or preferred one partner. |

Only V3 supports a claim about player preference or recognizability. A story replay can establish that a promise changes an ending. The player still gets to decide whether it was worth keeping. See the [current results and limits](docs/harness-and-evals.md#evaluation-boundaries).

## Wave 1 (Stage 0): docs, research and architecture [DONE]

- README, roadmap, principles, agent rules, platform research, prior art, math specification, and [docs/architecture.md](docs/architecture.md).
- Verify `sim65` paravirtualization ABI (`$FFF4-$FFF9`), SXROM dual-fixed-bank mirroring (`bank 15 == bank 31`), MMC5 PRG mode 1 / ExRAM mode 2, and Mesen 2 CLI test-runner support.
- Specify modern-on-retro features: interactive prompt editor + on-ROM `tok512` BPE tokenizer, dual-view phosphor console (Story Terminal + Live Model Inspector), live green/amber palette toggle, live 60 Hz layer progress bar, deterministic Top-K/Temperature LFSR sampling + repetition penalty, optional 2A03 APU telemetry audio, battery-backed PRG-RAM settings persistence, and boot ROM self-test.

**Exit:** docs and architecture are complete, internally consistent, and every claim is tagged `[source]`, `[measured]`, `[derived]`, or `[estimate]`.

## Wave 2 (Stage 1): language-rule auditor, converter and blank boot ROM [DONE]

- **6502 language-rule auditor** (`tools/audit/auditor.s`): pure 6502 assembly (zero cc65 runtime) run under `sim65` using verified `$FFF4-$FFF9` host file I/O. Rejects non-ca65 files in `src/`, cc65 runtime `.import` symbols, unauthorized `.incbin` paths, forbidden coprocessor/FPGA register accesses outside period NES/MMC1/MMC5 maps, and tracked weight/ROM binaries.
- **Planted-violation test suite:** proves the 6502 auditor passes cleanly on `src/` and fails on at least 3 (target 5) planted violations.
- **Weight & tokenizer converter** (`tokens4nes-cli convert`): reads local `stories260K.bin` and `tok512.bin`, verifies SHA-256 of both, emits column-major offset-binary int8 weight banks, block-float row scales, MMC5 row sums, closed-form LUTs, packed `tok512` vocabulary, and a deterministic SHA-256 manifest.
- **Blank NES 2.0 SXROM boot ROM:** boots to a phosphor-green/amber title screen with NES 2.0 header validation.

**Exit:** auditor passes on the tree and catches all planted violations; blank SXROM ROM assembles with a valid NES 2.0 header; converter manifest is byte-for-byte reproducible across two runs.

## Wave 3 (Stages 2 and 3): T3 integer reference and T0 6502 kernels under sim65 [DONE]

- **Float and integer host references** (`tools/tokens4nes-cli/src/ref_model.rs`, `tokens4nes-cli t3`): run the full 5-layer model across the fixed receipt prompt corpus. Verify zero residual saturation and publish exact T3 fidelity metrics against the declared gate.
- **Optimized 6502 kernels** (`src/kernels/`):
  - Even-symmetry biased quarter-squares matvec (`src/kernels/matvec_qsq.inc`) with zero-column skipping and unrolling.
  - MMC5 hardware multiplier matvec (`src/kernels/matvec_mmc5.inc`) with offset-binary row-sum correction.
  - RMSNorm, RoPE, Softmax, SiLU/SwiGLU, Argmax, deterministic LFSR Top-K/Temp sampler + repetition penalty, CRC-16/CCITT, and BPE tokenizer encode/decode.
- **T0 kernel parity & cycle benchmark suite** (`tokens4nes-cli t0`): pure 6502 harnesses under `sim65 -c` proving bit-for-bit parity on randomized + edge-case vectors and recording exact measured cycles/MAC in `docs/math.md`.

**Exit:** T3 passes its gate with zero saturation; T0 passes for every kernel under `sim65`; measured cycles/MAC replace estimates in `docs/math.md`.

## Wave 4 (Stages 4 and 5): full SXROM and MMC5 ROMs, modern UX and T1/T2 parity [DONE]

- **Complete 5-layer 6502 forward pass** (`src/model/`) banked across 512 KiB PRG-ROM with 84-token KV cache in 32 KiB PRG-RAM.
- **Modern Phosphor CRT Console** (`src/ui/console.inc`, `src/apu_sram.inc`):
  - Story Terminal + Select-toggled Model Inspector (top-4 logit bar chart, KV meter, saturation counter, build/table CRC).
  - Live Green/Amber phosphor palette toggle, live 60 Hz layer progress bar, preset-driven prompt flow and sampling/repetition/audio controls; Wave 37 adds a pad keyboard on both stock mappers and checks each submitted token ID against the host encoder.
  - Battery-backed PRG-RAM settings persistence and boot table CRC self-test.
- **Dual-mapper builds:** `tokens4nes_sxrom.nes` (Mapper 1, mirrored fixed banks 15 & 31, CHR-RAM) and `tokens4nes_mmc5.nes` (Mapper 5, EWROM CHR-ROM, `$5205/$5206` multiplier, `$5C00-$5FFF` ExRAM).
- **Emulator verification (`test/emu/`):**
  - Fast cycle-accurate headless NES-2.0 runner (`tools/tokens4nes-cli/src/nes_emu.rs`, tooling only) executing the actual compiled SXROM and MMC5 `.nes` images end-to-end, verifying T1 layer parity and T2 token parity + CRC-16 on every receipt prompt, and measuring exact cycles/token and SXROM-vs-MMC5 speedup.
  - One generic MesenCE driver (`mesen_driver.lua`) for cross-emulator checks. The Rust tool owns every input, observation and verdict.

**Exit:** T1 and T2 pass on both `tokens4nes_sxrom.nes` and `tokens4nes_mmc5.nes`; measured cycles and seconds/token for both mappers are published with their parity tier and harness label.

## Wave 5: verification infrastructure [DONE in the local baseline]

- GitHub Actions workflow (`.github/workflows/ci.yml` on `ubuntu-latest`) running audit, converter reproducibility, T0 `sim65` tests, T3 fidelity gate, dual-mapper ROM builds, and T1/T2 ROM parity checks on every push and PR.
- Dedicated bug-hunt pass (NMI/MMC1 concurrency, bank boundaries, overflow/wraparound, stack depth, PPU VBlank budget).
- Dedicated security and hygiene review (SHA-256 pins, input bounds, path safety, zero committed binaries, strict language-rule enforcement).
- Unified build CLI (`tokens4nes-cli build`), clean docs with measured receipts, tracked CI workflow; a tagged release is a separate decision, not evidence from this baseline.
