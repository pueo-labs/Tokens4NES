# Emulator and Model Verification Receipts

These are scoped technical receipts verified by the pure-Rust host toolchain (`tools/tokens4nes-cli`), the pure-6502 language-rule auditor (`tools/audit/auditor.s` under `sim65`), and the independent external desktop emulator **MesenCE 2.2.1** (one generic driver, [test/emu/mesen_driver.lua](../test/emu/mesen_driver.lua), with every check and verdict in [mesen_cases.rs](../tools/tokens4nes-cli/src/mesen_cases.rs)). They are **not** physical-console evidence; Stage 6 physical NES/Famicom board proof is tracked separately in [#3](https://github.com/pueo-labs/Tokens4NES/issues/3).

For full held-out ML evaluations, 6502 per-phase cycle profiling, 2025/2026 SLM decoding bake-offs (`Min-P` + `DRY`), KV-prefix caching, and constrained agent telemetry, see [docs/harness-and-evals.md](harness-and-evals.md) and [docs/eval-receipts.json](eval-receipts.json).

See [evaluation boundaries](harness-and-evals.md#evaluation-boundaries) for the registered sources, original split results and limits on quality claims. The evals stage checks the [registry](../test/corpus/registry.json) and [language results](eval-receipts.json) byte for byte. The training check plants a renamed protected prompt in a valid corpus and requires rejection before the trainer creates an output directory.

## Verified Receipts (100% Rust Host & 6502 Cart, Zero Python)

| Verification Tier | Target | Status | Measured Result |
| --- | --- | --- | --- |
| Language-rule audit | Pure 6502 `tools/audit/auditor.s` under `sim65` | **PASS** | 0 violations across every `src/` and `examples/` assembly file (checked live by `cargo t4n audit`); 6/6 planted violations caught (`R1`..`R5`) |
| Converter reproducibility | Rust `tokens4nes-cli convert` (`stories260K.bin` + `tok512.bin`) | **PASS** | SHA-256 verified (`b0a507e7...` / `037cb335...`); 2 runs byte-identical; 20 PRG banks, master CRC-16 `0x9ADF` (Wave 80 tables), mean Frobenius err `0.610%` |
| Deep ROM Preflight (#29) | `tokens4nes-cli rom-check` across the built NES 2.0 ROMs | **PASS** | **CI checks every top-level build image** (`PF01`..`PF05`: NES 2.0 header, SXROM mirror & MMC5 Mode 3 `$E000-$FFFF` boot vectors, map residency, manifest digests, honest `not_checked` boundaries) |
| **T0** kernel + Kit ABI (#22) | All 6502 kernels (`src/kernels/`) + `tokens4nes_rt.inc` under `sim65 -c` | **PASS** | Bit-for-bit exact vs pure-Rust `IntTransformer`; `quantize_vec_i16` also exact vs an independent rational `round(v / t)` on 198 vectors (27,567 elements, all 16 block shifts, every rounding boundary, 512 exact ties, 189 clamps, both signs); `matvec_qsq` = **64.45 cycles/MAC**; `#22` ABI lifecycle exact (`not-ready`, `badarg`, `ctx-full`, `busy-preserve`, `read-once`, `cancel`, `256-wrap`) |
| **T3** model fidelity | Pure-Rust `IntTransformer` vs `FloatTransformer` (240 pos, 5 prompts) | **PASS** | **97.92% top-1** (`235/240`, 95% prompt bootstrap 95.83% to 99.58% on the five-prompt gate), **0.003737 nats mean KL**, **0.030759 max KL**, **0 residual saturations** |
| **T1 + T2** Stock SXROM | `tokens4nes_sxrom.nes` (Mapper 1, mirrored banks 15 & 31) | **PASS** | 285/285 layers & 40/40 tokens exact across 5 presets; **13.71 s/tok** (`bos_only`) / **19.20 s/tok** mean; worst NMI **2,211 cyc** `[Rust NES 2.0 emu]` |
| **T1 + T2** Stock MMC5 | `tokens4nes_mmc5.nes` (Mapper 5 Mode 3 `$FFE0` stub, sign-split `$5205/$5206`) | **PASS** | 285/285 layers & 40/40 tokens exact across 5 presets; **10.04 s/tok** (`bos_only`) / **14.08 s/tok** mean (**1.36x speedup**); worst NMI **2,208 cyc** `[Rust NES 2.0 emu]` |
| **MesenCE 2.2.1 Stock (#5)** | External MesenCE 2.2.1 (`tokens4nes-cli mesen-verify`) | **PASS** | **10/10 cases passed:** Stock SXROM & fixed MMC5 Mode 3 pass strict `token-only` + `controller` (`Terminal->Inspector->Terminal` + PPU NT2 + Amber `$17` + pixel PNG diff) + **6/6 fail-closed negative controls** |
| **MesenCE 2.2.1 Midnight (#19)** | External MesenCE 2.2.1 (`tokens4nes-cli mesen-midnight`) | **PASS** | **Original eight cases:** EN SXROM `MODEL OFF` Ending 1 & Ending 2 (held-START safe, pixel-distinct PNGs), EN SXROM `MODEL ON` live 4/4 (prompt " She was", `CRC=0x82F5`, text " a little gir" on the integer and float models alike; until Wave 80 the prompt was " She" with `CRC=0xCA20`; the suite derives the CRC and the visible fragment from the integer oracle) -> Ending 1, mid-inference `B`-cancel -> 0 stale tokens -> Ending 2, `MS02` Amber+`MODEL OFF` cold reload across 2 launches, wrong-ending reject (`rc=4`), EN MMC5 Mode 3 Ending 1, JA SXROM smoke. The extended suite checks a fresh preference profile, both JA authored endings, a live JA burst, B-cancel and rejection of both an incorrect CRC and missing kana. |
| **Evals 1-6** (ML & Systems) | `tokens4nes-cli eval` ([docs/eval-receipts.json](eval-receipts.json)) | **PASS** | Held-out 8 passages (394 pos): **PPL 5.737 vs 5.721** (`dPPL=+0.016`, **100.00% Top-5**); 70-tok all-4-RAM-bank stress (`CRC=0xAF30`): **SXROM 12.94s TTFT / 16.27 s/tok**, **MMC5 9.48s TTFT / 11.98 s/tok (1.36x)**, T2 70/70 exact; **3.60x** `RKV1` KV-prefix speedup; **4/4** constrained Q9 agent dispatch; **Eval 6** Creative Bench (`STD` 1/4, `JOKE` 4/4, `POEM` 4/4, `TALE` 3/4 unique, `0` sat) |
| Fail-closed pad replay | `tokens4nes-cli replay` (SXROM + MMC5 Mode 3) | **PASS** | Zero-RAM-injection controller replay + `SELECT`->NT2 & `B`->Amber + 4/4 fail-closed negative controls; worst NMI **1,824 / 1,906 cyc** |
| Midnight Signal EN/JA (#20/#21/#24) | `midnight_signal_{sxrom,mmc5,ja_sxrom}.nes` | **PASS** | 2x2 radio mystery with optional clue comparison, dual-slot transactional `MS02` save (**17/17 byte-boundary power-loss cuts** + legacy `MS01 -> Slot B` migration + corrupt SRAM recovery), SPSC pad queue + zero-blank cursor; confirm->TTFT **23.76s SXROM / 17.42s MMC5** (4/4 T2 exact, Rust NES 2.0 emu); worst NMI dropped to **1,247 / 1,252 / 366 cyc** |
| Zero-Cost Playtest & Speedrun (#25) | `tokens4nes-cli playtest` & `tokens4nes-cli speedrun` | **PASS** | 4/4 2x2 graph coverage + 8/8 1-frame tap phase sweep (`0` dropped edges) + held-START + Inspector roundtrip + planted-failure reject (`1.19s`); Speedrun (seed 1337, 16 evaluations, deterministic since Wave 85): Midnight Signal menu skip to the Ending 1 screen, model off (a regression bench, not a completion) `322f -> 250f` (saved `72f`), Comet Dispatch `236f -> 223f` (score `30/30`), 2/2 reject controls OK (`2.4s`) |
| Speedrun toolset (#83) | `tokens4nes-cli route`, `observe`, `movie` ([docs/speedrun-toolset.md](speedrun-toolset.md)) | **PASS** (Rust emulator and MesenCE 2.2.1) | Completion from a cold start, no scripted route, 300,000 emulated frames per seed, 8 seeds: Go-Explore completes Comet Dispatch (a perfect 30/30 shift), Museum (six cases, each solved only after inspecting all three exhibits) and Tin Roof Rally (the player wins the match) on 8/8 seeds each (Wilson 0.68 to 1.00); beam 8/8, 8/8, 1/8; random 8/8, 0/8, 5/8. Completion movies verify bit for bit and name the first broken rule; CI `mesen-route` requires each seed 1 completion on the same frame in MesenCE 2.2.1. Tool-assisted. Menu-skip and speed figures from earlier versions (Midnight Signal 95, Comet 211, Museum 87; phase 1 94, 210, 86) are superseded and were not completions |
| Reusable 6502 Kit Games | `notice_board`, `museum`, `comet_dispatch` (SXROM) | **PASS** | Bit-exact live tokens, identical Case 0 solve (`MM01`) and 60 Hz score (`30/30`, `CD01`) with `MODEL: ON` vs `OFF`; worst NMI **1,408 / 1,928 / 1,363 cyc** |
| Research & Prototype Carts (#6/#7/#10/#26/#27/#28/#31 + TURTLE + PULSE DECK + 6502 Agent Studio) | `signal_chat`, `prompt_painter`, `signal_voice`, `intermission_club`, `low_water`, `nowhere_am`, `turtle`, `pulse_deck`, `pi_harness` (SXROM) | **PASS** | Midnight Desk motif conditioning + safe `START` Desk Menu + `MD01` Remember/Forget + `REQ:08/84` (`1,783` cyc); Prompt Painter repeat-seed exact + 122-tile diff (`1,782` cyc); Signal Voice 30 vs 26 2A03 phoneme writes (`1,843` cyc); Intermission Club 3-beat live + idle `B` backstage mic warm-up + `CLASSIFIED MEMO` refusal + 2-room isolation (`1,385` cyc); Low Water `LW01` Ferry vs Seed Beds + witness memory + dynamic water + 2A03 RPG SFX + live rumor (`1,327` cyc); Nowhere AM 3/3 cold editions (`#01->#18->#35`) + L/R AM dial static tuning + 3-beat show + **962 click-free `$4011` DAC formant writes** + Mute=0 DAC (`1,687` cyc); TURTLE 2bpp pond + pentatonic chimes + `START` cozy nap + `TR01` multi-day `DAY:01->DAY:02` + 4/4 live + `B`-cancel (`1,783` cyc); **PULSE DECK** autonomous 4/4 LLM evolution (`EVOLVE:04`) + continuous 4-ch 2A03 EDM with 60 Hz envelopes & 808 Triangle kick (`P1=594 P2=490 TRI=761 NOI=488`) + House/Trance/Chill/Techno + Drop/B-pause (`1,405` cyc); **PI-6502** D-pad keyboard + on-cart `tok512` encoder + 4/4 live + token-ID tool dispatch + **962 `$4011` DAC voice writes** + `PI01` Agent Maker SRAM + live `STD`/`JOKE`/`POEM`/`TALE` BENCH (`1,972` cyc) |
| Agentic NES Game Maker | `tokens4nes-cli game-maker` + [skills/tokens4nes-game-maker/SKILL.md](../skills/tokens4nes-game-maker/SKILL.md) | **PASS** | Offline `scaffold` + `tokenize` + `verify` + closed-loop `create --provider mock` (Iter 1 `ca65` syntax error -> Iter 2 auto-repair PASS: 4/4 live tokens, `1,705` cyc NMI, `898` `$4011` DAC writes); supports local Ollama, LM Studio/llama.cpp, and BYOK OpenRouter |
| Custom Cart Foundry (#2) | `tokens4nes-cli foundry` (`prepare`, `smoke-export`, `eval`) | **PASS** | Offline JSONL family-split + exact/near-copy leakage rejection + 84-token truncation check + deterministic smoke export + custom manifest SHA-256 verification + frozen eval (0 saturations) |
| Physical NES Silicon | Real NTSC console + period mapper board ([#3](https://github.com/pueo-labs/Tokens4NES/issues/3)) | **NOT RUN** | Requires physical board build & console capture |

CI compares the five-preset T2 means with the README, math and verification tables. The T3 stage checks the published top-1 count, percentage, mean KL and residual saturation count against the five-prompt run. `cargo t4n receipt-lint` (wired into `ci evals` and `ci hygiene`) generates and checks the `README.md` verification table from [docs/verification-summary.json](verification-summary.json), verifies SXROM and MMC5 ROM digests against [docs/eval-receipts.json](eval-receipts.json), and enforces non-model parity tier labels (`synthetic-fixture`, `render-parity`) and skill consistency. For custom models, omit the stock documentation check. The standalone `eval-rigor` check reads the Imagine overlap receipt and rejects any `V1` tier entry that fails to beat its control.

## Pure-Rust Verification Commands (Zero Python)

All host utilities, conversion, float/int references, `sim65` T0/audit drivers, cycle-accurate NES 2.0 emulation, controller replay tests, deep ROM preflight, playtest/speedrun bench, ML/systems evals, local runner & constrained agent, MesenCE drivers, PNG capture generation, custom foundry utilities, and hygiene checks live in [tools/tokens4nes-cli/](../tools/tokens4nes-cli/).

```bash
# Run the Rust host tests
cargo test --manifest-path tools/tokens4nes-cli/Cargo.toml

# Run the entire end-to-end verification pipeline (all 22 build-all targets) in one command
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- all

# Run Evals 1-5 (held-out PPL/BPB, 70-tok stress, decoding bake-off, cycle profile, KV-prefix, agent)
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- eval --out docs/eval-receipts.json

# Run independent MesenCE 2.2.1 suites (stock #5 + Midnight Signal #19)
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- mesen-verify --mesen /path/to/Mesen
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- mesen-midnight --mesen /path/to/Mesen
cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- mesen-kit --mesen /path/to/Mesen
```

For all commands and cartridge targets, run `tokens4nes-cli --help`. The [kit guide](kit-guide.md) covers the starter, generator and controller session.

## Toolchain & Upstream Pins

- **cc65 (`ca65`, `ld65`, `sim65`):** Pinned in [.github/workflows/ci.yml](../.github/workflows/ci.yml) to commit [`02647328e9d19ca765c3b209f619b0320335f2f0`](https://github.com/cc65/cc65/commit/02647328e9d19ca765c3b209f619b0320335f2f0).
- **Independent desktop emulator:** Official **MesenCE 2.2.1** (`nesdev-org/MesenCE` tag `2.2.1`), run in a dedicated CI job (`mesen-verify`) whose stages are `mesen-build`, `packed-head`, `mesen-stock` (`#5`), `mesen-midnight` (`#19`), `mesen-kit` and `specialty` (`cargo t4n ci list`).
- **Upstream checkpoint (not committed):** `stories260K.bin` (`SHA-256: b0a507e7ad0f626624f17112325e66691f9076d622e1d3274d103d00299f2696`) and `tok512.bin` (`SHA-256: 037cb335abb25d1fa9e8ecae30ed2a3a8ace9302862ebcdc05d51a6bbb10c312`) from [karpathy/tinyllamas](https://huggingface.co/karpathy/tinyllamas/tree/main/stories260K) (MIT).


### Independent emulator isolation

Pass the official standalone Linux x64 MesenCE 2.2.1 executable to `mesen-verify --mesen <path>` or `mesen-midnight --mesen <path>`. The driver copies the executable into a private directory under `build/` and enables Lua file access in that copy. Build the cartridge images first. Each invocation owns its settings, save files, working directory, captures and receipts. Only the paired preference reload shares its Midnight Signal profile. A separate cold launch checks the default model setting. Successful and failed runs clean up their scratch. With `--save-captures`, verified gallery images are published after the suite passes.

### One generic MesenCE driver

MesenCE can only be scripted in Lua. The repository therefore keeps exactly one Lua file, `test/emu/mesen_driver.lua`, and it is test-only. It knows no game, address, expected value or verdict. `tokens4nes-cli` launches MesenCE on it with two named pipes and sends line commands: run N frames, set the Port 1 buttons, read CPU, PPU or palette bytes, read an `emu.getState()` field, save a screenshot, report the loaded ROM path, watch CPU writes to an address (with bytes read inside the write), and stop with an exit code. At the end of every frame the driver reports the frame number and the watched writes. Because the driver waits inside frame callbacks while Rust judges a frame, each disposable profile raises MesenCE's per-callback `ScriptTimeout` to 3600 seconds; the `--timeout` wall clock still bounds every run, and a callback that MesenCE aborts anyway breaks the protocol and fails the case. Every input schedule, adaptive wait, observation and verdict is Rust in `tools/tokens4nes-cli/src/mesen_cases.rs`; the pipe protocol is `mesen_link.rs`. The receipt, the identity proof (loaded ROM path and SHA-256) and the process exit code are checked as before, and the exit code must equal the code the Rust case requested.

Each former per-test script maps to one Rust case function. Frames, addresses, values, exit codes and receipt messages are unchanged, so the receipts and negative-control messages compared by `mesen.rs` and CI are identical. Unit tests in `mesen_cases.rs` replay synthetic emulators that must fail with each control's message.

| Former script | Rust case | Checks preserved |
| --- | --- | --- |
| `mesen_verify.lua` | `verify` | Token-only, controller and kit modes; `(pos, id, crc)` tuples from `$4F` writes, self-test 1, zero saturation, extra-token and premature `$FF` failures; pad-plan parsing (missing, malformed, unordered, no press and release: exit 2); Terminal, Inspector, Terminal phases from `$88`, `ppu.tmpVideoRamAddr` and frame 210, Amber from `ppu.paletteRam1` or `$87`, captures at +4 and +10 frames, drain of 12 frames and PNG inequality; kit lifecycle from `$A0`, nametable screen text and receipt `kit-observation-v1`; timeout exit 6 |
| `mesen_midnight.lua` | `midnight` | Pad rows, `$4F` token trace with position, ID and CRC, self-test and saturation on emit; title, act, listen, ending and cancel frames from `$B0`, `$80`, `$B9`; captures at +4, +12 and +6 frames; final self-test, Amber, cancel with zero tokens, visible fragment, token count, final CRC, ending, NT0 text or title-safe kana tiles and the Mi and Shi glyph rows |
| `mesen_stock_editor.lua` | `stock_editor` | Editor screen at `$20A2`, typed prompt at `$20E2`, prompt IDs at `$67D0`, first token and CRC, fragment at `$2082`, cancel back to the draft, stale token after cancel, 18000-frame limit and the timing receipt lines |
| `mesen_story_cards.lua` | `story_cards` | Card feedback within 3 frames, menu walk, prompt edit, every generated card token and CRC, phrase on screen, retained context at `$6FD0`, kept phrase at `$2282`, continuation token, late-token failure, 41000-frame limit and the timing receipt line |
| `mesen_witness.lua` | `witness` | Taps per mode, route state `$B0`, `$9D`, `$9C` at frame 610 and the 28-byte station row at `$22C2` |
| `mesen_roof.lua` | `roof` | Title, outcome text at `$2166`, restart and court rows, 2300-frame limit |
| `mesen_painter.lua` | `painter` | Scene taps, completion gate (`$B4`, `$B7`, 40 frames after the fourth emission), draft selection `$B0`, `$B1`, sky and lighthouse pattern bytes and the CRC-16 of each 24 by 10 postcard |
| `mesen_museum.lua` | `museum` | Every step's button and check: cursor, model toggle, wrong accusation, clue text, clue tray marks, hint marks and inspected prompt, hint cancel, verdict bits `$6F84`, case reset; 10 or 220 settle frames |
| `mesen_comet.lua` | `comet` | Taps per mode, adaptive rescue tap, gameplay edges at frames 136, 144, 186 and 194, score, saved score and missed lane, sign-off text and emission count |
| `mesen_guide.lua` | `guide` | Ten routed lookups with board, nametable text, proposed action `$202`, admitted request, stale pier fact, wrong source passage and per-step emission count |
| `mesen_studio.lua` | `studio` | Every 30-frame action, the seven editor fields per checked step and the encoded token IDs at `$200` |
| `mesen_music.lua` | `music` | Score revisions at `$263` on the same frame as a downbeat at `$264`, token ID, step and note per revision |
| `mesen_producer.lua` | `producer` | Request handle and cancel at `$A0`, draft tokens, return score at `$279`, stops at `$265`, floor silence at `$4015` and bar spacing of 111 to 113 frames at `$264` |
| `mesen_scenarios.lua` | `scenarios` | Turtle motion at frames 305 to 555, journal tokens and saves, firefly visit, reed hop lane, club room tags and cancellation, radio editions, zero DAC writes at `$4011` after frame 210, battery carried between cold boots |
| `mesen_imagine.lua` | `imagine` | Typed CAT at frame 115 and all 256 picture tiles at frame 240 |
| `mesen_voice_booth.lua` | `booth` | Event count `$19`, phone `$17` and both mouth tiles per event, rest pose and the 240-frame limit |
| `mesen_game_components.lua` | `game_components` | Speech length, phones and DELIVERED label; every image pixel from the pattern table |
| `mesen_packed_head.lua` | `packed_head` | Working frame, then all 512 signed accumulators at `$6000` against the same generator |

One bound was added: a scenario that reaches no verdict now stops with exit 6 at its frame limit instead of waiting for the MesenCE wall-clock timeout.


Run `tokens4nes-cli mesen-kit --mesen /path/to/Mesen` after `build-all`. Use `--cart notice_board` for one cartridge. The driver takes expected token IDs and rolling CRCs from the integer reference, drives Port 1, checks the final nametable and records results after case identity validation. Every live route has a wrong-CRC control. The Notice Board wrong-screen control keeps every token correct and requires the controller verdict to fail. The full report is written to `build/mesen-kit.md` and published in the GitHub Actions job summary.

Signal Voice's authored route plays its chime. PULSE DECK starts inference automatically and its cancel route returns to the running beat with Auto off. Agent Studio offers cancellation and agent settings, with no authored substitute for a generated chat response.

Idea Forge drafts titles with its own student under a constrained decoder, so its live route types the words in the prompt column (`MOON`) on the controller keyboard and takes the expected tokens of the first card from `idea_forge::forge` with the student tables in `build/idea-forge/tables`. The bound ends between the first card's last title token and the second card's first one: frame 9000 on SXROM and 6800 on MMC5. Its authored route opens the empty gallery and its cancel route stops the run with B before the first title token. Full ten-card parity, the stop route, the battery round trip and a corrupted-model control run in the Rust console (`idea-forge check`, CI stage `idea-forge`); see [idea-forge.md](idea-forge.md#verification).

The internal Rust emulator also exercises each kit cartridge. CI compares this table with the routes accepted by the independent run. Each live row requires exact reference tokens and rejection of a planted incorrect CRC.

<!-- kit-coverage-begin -->
| Cartridge build | Routes verified by MesenCE |
| --- | --- |
| notice_board | live, cancel, authored |
| museum | live, cancel, authored |
| comet_dispatch | live, cancel, authored |
| signal_chat | live, cancel, authored |
| signal_chat_mmc5 | live, cancel, authored |
| prompt_painter | live, cancel, authored |
| signal_voice | live, cancel, authored |
| intermission_club | live, cancel, authored |
| intermission_club_mmc5 | live, cancel, authored |
| low_water | live, cancel, authored |
| low_water_mmc5 | live, cancel, authored |
| nowhere_am | live, cancel, authored |
| turtle | live, cancel, authored |
| turtle_mmc5 | live, cancel, authored |
| pulse_deck | live, cancel |
| second_shift | authored |
| pi_harness | live, cancel |
| tin_roof | authored |
| idea_forge | live, authored, cancel |
| idea_forge_mmc5 | live, authored, cancel |
<!-- kit-coverage-end -->

### Studio system-prompt editor

On the Agent tab, cycle to Custom and press A to edit. OK saves the system prompt and returns to Agent. Select cancels the edit. B deletes the last character. The keyboard's Start shortcut and Chat preset keys are inactive during a SYS edit. The title bar displays both exit choices.

Run `mesen-kit --cart pi_harness --mesen /path/to/Mesen` to replay a distinct Chat draft, an uncommitted SYS edit, both exits, save and reopen, cycling all five Chat presets and submitting a new turn. The independent verifier reads the displayed text, editor state and saved prompt. A deliberately wrong expected editor mode must fail at the NXT position.

### Stock pad keyboard and first visible fragment

Press Right in the stock terminal to open the pad keyboard. Choose a character with the D-pad and A. The underscore key inserts a space, and the left angle bracket deletes one character. Start submits up to 15 typed characters. B during a custom generation returns to the draft at a layer boundary. The editor shares the ranked Bank 22 tokenizer with Studio. A raw byte such as `#` survives the encode/decode round trip.

MesenCE 2.2.1, NTSC emulator frames. Each submitted ID and the first generated ID and rolling CRC match the Rust integer reference (T2, one generated token per case). The visible-fragment check reads all characters of that token after the prompt from NT0. The first token can be a single letter. The cancellation measurement ends when the retained draft is visible again.

| Mapper | Draft | A to visible edit | Start to visible generated fragment | B to retained draft |
| --- | --- | ---: | ---: | ---: |
| SXROM | A | 1 | 2795 | 189 |
| SXROM | Ab | 1 | 3724 | 189 |
| SXROM | Ab# | 1 | 4662 | 189 |
| MMC5 | A | 1 | 1987 | 134 |
| MMC5 | Ab | 1 | 2648 | 133 |
| MMC5 | Ab# | 2 | 3312 | 133 |

The full independent stock suite reruns these cases and rejects a planted wrong prompt ID. The observed images were SXROM `dac3abe0af394dc9cf65dd331d3109f165cea82aa067adb0ed986f154df5c552` and MMC5 `e9c09a9fb56f7c5143368764576faed57bdb1577f3b8f4d89fad8e2b3c13d021`. Each CI run prints current ROM hashes and the measured frames.


### Read-only village guide

In Notice Board, Right asks when and Left asks who. On Mill Square and Harbor Pier, the cartridge processes the corresponding tokenized request with the stock model and scores the Q9 logits for time, person and abstain. The selected type must agree with the request. The board then supplies a source ID and its own passage. Pine Trail has no passage. In archive mode the same inputs use the direct rules lookup. Model choice adds a measured decision step to these two curated requests. The who request is the tokens for "who is". Until Wave 80 it was "who", but the float model ranks time (5.53) above friend (5.46) after "who", and only the old double-rounding quantizer flipped that order; after "who is" both the float model (8.77 against 6.80) and the cart (8.82 against 6.80) choose friend. Free-text intent quality remains a separate experiment.

The Mesen suite requests the mill opening time and the pier contact, starts another pier request, switches boards before its token is ready, requests a missing passage and checks an archive lookup. A negative case expects the previous board's source instead of the current one. The guide changes no save data.

### Studio Bench cartridge identity and timing

On the Bench tab, B cycles the operator label through Unset, Emulator and Console. The default is Unset. Stay on the idle Bench tab while the cartridge scans all 32 PRG banks in order. The four hexadecimal digits after PRG CRC16 are the CCITT checksum of the 512 KiB raw payload, with initial value FFFF. Match the payload and the full image SHA-256 from the host build receipt when recording a run. The operator label records a choice and requires independent setup evidence for a physical result.

A starts the selected benchmark. TTFT and 4-TOK show elapsed NTSC frames in hexadecimal with an F suffix. The timer snapshots the NMI counter consistently across a low-byte wrap. The internal emulator checks both the selected environment and the independently computed PRG checksum, then compares the displayed interval with the four observed token events. For the STD emulator run with T2 4/4, first token was 1787 frames and completion was 4731 frames on the Studio image with PRG CRC16 EEA5 and SHA-256 `2854fbbdcaada8f878bb35d24ff8d9a304cbb4a8f857aa659c74833f0322f45d`.

For the shared Midnight Signal Answer route on SXROM, English and Japanese both emitted the first T2-matching token at frame 2026 and displayed its complete text at frame 2029. Confirm was frame 240. All four positions, IDs and rolling CRCs matched the oracle in both editions. With `mesen-midnight --save-captures`, Japanese ending filenames include the MesenCE version, full ROM SHA-256 and route.

The Japanese SXROM build reserves pattern slots $00 through $7F for the common font and $80 through $FF for kana. The linker checks both halves. At the two endings MesenCE reads the nametable and both pattern bitplanes for the Mi and Shi glyphs in CHR-RAM. A damaged pattern must fail even when all nametable IDs and controller events are correct. An earlier image at db47738e passed the nametable check while drawing scenery in those slots.

### Starter and controller timing variations

`starter-check` builds the documented Mill Square edit in two fresh directories. On the original build the authored notice and M1 read DAWN. On the edited build both read NOON. Both live rumor routes emitted the same four expected token IDs and CRCs. The harbor strip is drawn before rendering starts, with a single water tile updated on idle display frames. The in-game guide and the authored posting still share their opening time.

`playtest` uses the transitions in `test/emu/kit-routes.txt` for the 19 kit builds with controller scripts. It holds B during boot, varies pad edges and hold durations, and tests Select during inference followed by B on each cancel route. A passing cancel requires a runtime BUSY followed by CANCEL and zero generated tokens. An authored path must remain outside BUSY. The independent Mesen suite runs the unmodified controller routes as a separate control.

| Cartridge (historical sample) | Timing variations | Worst NMI cycles in these replays |
| --- | ---: | ---: |
| Comet Dispatch | 7 | 1363 |
| Intermission Club | 7 | 1385 |
| Low Water | 7 | 1330 |
| Museum | 7 | 1982 |
| Notice Board | 7 | 1407 |
| Nowhere AM | 7 | 1557 |
| Agent Studio | 4 | 1398 |
| Prompt Painter | 7 | 1799 |
| PULSE DECK | 4 | 1383 |
| Midnight Desk | 7 | 1817 |
| Signal Voice | 7 | 1838 |
| TURTLE | 7 | 1791 |

In that sample Agent Studio and PULSE DECK covered live and cancelled inference. The remaining ten carts also exposed authored routes in this matrix. A held B at PULSE DECK boot formerly toggled Auto-Jam. The first sampled pad level now establishes the edge detector's baseline.

## Wave 39 scene and arithmetic baselines

Run `tokens4nes-cli scene-check` after `build-all`. Each Rust-emulator route reads a title at frame 210, an inference screen at 700 and the four-token result by frame 6000. The tool expands every packed 2x2 tile dictionary and checks all 960 original tile indices plus the 64 attribute bytes. It also counts distinct referenced 2bpp patterns, evaluates active OAM scanline occupancy at each snapshot and records the peak completed NMI interval from boot through each observation.

| T2 four-token controller route | Unique title metatiles | Packed title including attributes | Peak NMI through frame 6000 | Peak frame |
| --- | ---: | ---: | ---: | ---: |
| Midnight Signal SXROM | 119 | 780 B | 1247 cycles | 2027 |
| Midnight Signal MMC5 | 119 | 780 B | 1250 cycles | 1509 |
| Notice Board SXROM | 80 | 624 B | 1407 cycles | 221 |
| PULSE DECK SXROM | 95 | 684 B | 1411 cycles | 1065 |

The baseline nametable is 1024 bytes. A 64-entry dictionary fails on all four titles. The three sampled states have no visible sprites on these routes. Scanline occupancy at a snapshot measures enabled OAM entries including transparent pattern pixels.

The T0 sim65 span benchmark measured 25 setup cycles and 16 cycles per additional cell for the page-local text writer including call and return. A separate 28-cell measurement checks the cost model. For the Midnight Signal SXROM frame 210 to 700 tile differences, individual writes cost 15,334 modeled cycles, greedy and optimal row spans each cost 7,188, and full dirty rows cost 9,666. These cover the whole difference between two snapshots, across multiple frames. They exclude queue and source-pointer setup, DMA and attribute writes. Greedy matched dynamic programming on the measured rows. The cartridge keeps its current renderer.

The expanded T0 fixtures check single positive and negative Q11 ulps, extreme signed gains, tied probability mass, cutoff and sparse scores. The Wave 38 and 39 stock builds have identical SHA-256 values on SXROM (`dac3abe0af394dc9cf65dd331d3109f165cea82aa067adb0ed986f154df5c552`) and MMC5 (`e9c09a9fb56f7c5143368764576faed57bdb1577f3b8f4d89fad8e2b3c13d021`). [Arithmetic specification](math.md)

At 12 seconds into the exact-ROM SXROM recording the act heading, authored clue, live text area, progress bar and B-to-skip label stay inside a centered 240x224 crop. The large empty middle makes a pre-token wait visually quiet. The safe-area check covers this specific frame. [Controller capture](captures.md)

## Wave 40 decoding and action scoring

Press Down on the stock cart to cycle the Inspector penalty glyph through idle (-), repetition (R) and DRY (D). Use `tokens4nes-cli run --dry --prompt "Once upon a time"` for the host equivalent. The existing SRAM mode byte retains its old meanings for 0 and 1. A CRC-valid 2 restores DRY and unknown values restore the default. DRY needs the prompt token IDs. An RKV1 prefix snapshot only carries the cached vectors.

With seeded greedy decoding and two ordinary Down presses, T2 matched the host for all 24 outputs on each of the five stock presets on both mappers. The preset whose DRY penalty first changes a greedy selection replays through that token, so the check always proves one changed selection on the ROMs: since Wave 80 that is `tim_went`, 41/41 exact with the change at token 41. T0 whole-fixture costs were 324 cycles for an empty history and 31,465 for 84 identical IDs, including harness I/O. Thus the extra inner work against the empty control on the all-identical case was 31,141 cycles per sampling call. The prompt/history copy is outside this kernel fixture.

| T1/T2 stock, 70-token T2 CRC 7CA3 (before Wave 80) | Wave 39 mean seconds/token | Wave 40 mean seconds/token | Wave 40 peak NMI cycles |
| --- | ---: | ---: | ---: |
| SXROM | 21.884 | 20.729 | 2194 |
| MMC5 | 15.073 | 13.914 | 2193 |

The current [eval receipt](eval-receipts.json), after the Wave 76 per-row kernels and the Wave 80 single-rounding quantizer, measures 16.272 and 11.976 seconds per token over the 70-token stress run (CRC 0xAF30) with peak NMI 2,211 and 2,210 cycles (T2 70/70 exact), inside the 2,273-cycle NTSC vblank.

These are NTSC-equivalent Rust-emulator cycles with greedy sampling. The independent corpus measurements use the same integer equation before and after these exact kernels. [Machine-readable measurements](eval-receipts.json)

On identical Mill and Harbor controller inputs, the three-action SXROM classifier displayed the useful fact 78 and 79 frames earlier than the full-head control. Peak NMI cost was 1408 cycles for the specialized build and 1407 for the control. Across the two classifications the clock spent 71,640 cycles in the classifier phase, down from 5,342,907, and serial mapper writes during that phase fell from 240 to zero. T0 checks the emitted ID and the retained decision for 125 signed score triples, including ties and all-minimum scores. T2 checks the masked IDs and CRCs, then compares every signed logit against the full host head after masking. The optimized ROM SHA-256 is `8f703d4d28bbbb5efc5716bb79274925caa7a80e4759537bb4898eb7d1dc335a`. The matched full-head control SHA-256 is `2e487316038822788372bcd641c922cd8cf793552916660c63da2a43024e57b3`. Both produced the same two sourced facts. Authored lookup still returns them in three frames. [Rules and router comparison](https://github.com/pueo-labs/Tokens4NES/issues/45#issuecomment-7595695025)

## Wave 41 reference games

Run `tokens4nes-cli kit`, `research` and `mesen-kit --mesen /path/to/Mesen`. The independent kit report identifies each accepted image by its full SHA-256. The [controller recordings](captures.md#controller-recordings-at-original-ntsc-pace) play at original NTSC pace.

- **Museum.** Inspecting a stand stores a mark beside its silhouette. START compares only already inspected marks and conditions the live curator voice on the last inspected exhibit. Six authored clue tables determine the verdict. MesenCE checks all eighteen clue strings, the retained marks, a wrong accusation, the correct solution, and case wrap with the curator on and off in different inspection orders. A planted wrong clue fails. The linker map places each fixed mirror at `$C000..$F1D9` (12,762 bytes). Four consumer RAM bytes hold inspected exhibits, last inspection, the hint evidence mask and the validated journal mask. Three original tiles use 48 CHR bytes.
- **Comet Dispatch.** The real-time routing loop owns the gates, lane warning, score and last missed lane. The radio records the actual shift fact before choosing one of four sign-off prompts. B skips and START requests the next flight during the sign-off. MesenCE observes the expected lane and score after each critical pad edge. The same perfect run scores 30 with radio on and off. Missing the last catch scores 20 and displays LOST LOW. Removing the first lane change fails at frame 144.
- **Midnight Desk.** The persona prefix encodes “She said” as `1,338,336`. Every supported live turn adds one intent token. The cart reuses completed KV positions 0 through 2 in place and starts the new request at position 3. Cold boots clear the readiness byte. Cancelling a partially computed prefix retries it from zero. The P field displays reusable prefix positions separately from REQ. B cycles the listener's callsign, and left/right changes the current motif. Explicit Remember saves the listener, motif and palette. Rewind, alternate intent after cancellation and both mappers are covered by T2. To reproduce the host comparison, use `run --prompt "She said" --save-prefix persona.rkv --max-tokens 1`, then `run --load-prefix persona.rkv --prompt Once --max-tokens 4`. Both fresh and warm turns emit 407, 261, 378, 432 with final CRC `74E0`.
- **Prompt Painter.** The model supplies a bounded scene modifier. The grammar draws every tile. B cycles final, changed and before views. B+Right selects a slot, Select+A saves the latest finished postcard, and Select+B recalls it. The three eight-byte record slots retain the subject, weather, seed, modifier, format version and integrity byte. Changing the draft after painting preserves the finished recipe. At most six canvas cells differ from the matched grammar control. Previews preserve the 240-byte finished canvas. Cold reload, all three slots, interrupted or damaged records, and checksummed invalid subject, weather and seed are exercised. MesenCE compares the visible 240-cell CRC on each of nine live subject/weather combinations with the Rust NES emulator. A changed expected CRC fails. The 320 uploaded CHR bytes also match the original Painter atlas. This catches a misplaced atlas even when all 240 tile IDs are correct.

| Desk image under T2 | First request to first token | Repeated request to first token | Emitted ID and CRC checks |
| --- | ---: | ---: | --- |
| SXROM | 3466 NTSC frames | 968 NTSC frames | 8/8 exact |
| MMC5 | 2440 NTSC frames | 679 NTSC frames | 8/8 exact |

The Museum draws the gallery divider at boot with rendering disabled. Runtime case changes use the NMI display queue. The wrap after the sixth case also runs through the independent replay. [NESdev PPU programmer reference](https://www.nesdev.org/wiki/PPU_programmer_reference)

## Wave 42 cartridge interactions

**Intermission Club.** The following T2 measurements use the Rust NES emulator. Each column is a separate play from boot. Timing starts when the first setup tile reaches the nametable and ends when the first nonblank generated character reaches the tag row. The prewritten tag prefix is excluded. The oracle checks all four token IDs and CRCs per performance.

| Mapper | Prop | Noise complaint (frames) | Late fee (frames) | Stuck on repeat (frames) |
| --- | --- | ---: | ---: | ---: |
| SXROM | Toaster | 1738 | 1738 | 1738 |
| SXROM | Umbrella | 1739 | 1739 | 1739 |
| SXROM | Metronome | 1738 | 1738 | 1738 |
| MMC5 | Toaster | 1219 | 1219 | 1219 |
| MMC5 | Umbrella | 1219 | 1219 | 1219 |
| MMC5 | Metronome | 1219 | 1219 | 1219 |

The emcee sips coffee while the tag is pending. The cartridge recognizes complete words across generated fragments. A match for day, time or Lily selects a written callback. The grievance selects the fallback. Changing rooms clears the stage and cancels an unfinished request.

**Low Water.** The original gate choice remains in the battery record. Two previously unused witness bits now record where the player brought the lamp. Each of the four combinations has its own map, authored rumor and live prompt. On a cold start the cartridge validates the format, field ranges and CRC before restoring the village. B delivers the lamp at the dock or seed beds.

The [village story](player-notes.md#low-water-village) uses the existing save fields. On both mappers, controller replays cover all four combinations of early conversations, both gate choices and both lamp sites. They check the two lines before the gate, the immediate result, the final scene and the same ending after a cold reload. A conversation after the gate cannot earn the earlier promise.

**Nowhere AM.** The broadcast displays its decimal edition and two-digit octal replay code. B opens the code editor. Up/down changes the first digit, left/right the second, A tunes and B cancels. The independent suite boots three fresh emulator processes and transfers only the battery bytes. It compares edition 18 with manual entry of R22 and checks the same four generated IDs with the voice muted. An invalid newer record falls back to the older healthy slot.

**TURTLE.** Movement, feeding and tucking are serviced from NMI while the foreground runs inference. The four journal tokens still match the integer oracle under T2. Finishing or cancelling the job saves the movements completed during that request. The emulator checks each input edge and the persisted counters. The six-action T2 run peaked at 1,828 CPU cycles in NMI against the 2,273-cycle NTSC vblank budget. Dropping either a nibble or the final tuck fails at its own observation frame.

**Signal Voice.** Right repeats the last completed caption. Starting another request clears replay eligibility until its final token. The host derives the sound table from both fixed-bank copies in the assembled cartridge, checks both generated captions, compares replay timing and verifies the silent route. Regenerate the checked table after an intentional sound change with `tokens4nes-cli voice-check --write`. Since Wave 80, Voice A prompts with "She was" (`1,338,286`). With the single-rounding quantizer, bare "She" continued "'s J" (the float model says "lived in a"), too few letters for the phoneme-coverage check. "She was" continues "a little gir" on the integer and float models alike. [Speech table and golden traces](voice-coverage.md)

## Wave 43 music controls

Pulse Deck starts with seed zero. Hold Select and press Right to advance the seed and reset the phrase, Up to pin/unpin the harmony, Down to switch between live and rules, or A to undo at the next bar. B pauses/restarts live inference. The sequencer owns the frame clock, polyphony, allowed pitches and the publication boundary. Each stock token can propose one offbeat harmony note. The screen shows its step and hexadecimal token ID. The pin command can veto an edit between emission and the downbeat.

Second Shift starts a four-section techno performance at boot. The written hook and bass remain audible through the break and return. The rules arranger can change an offbeat answer. Start mutes, Select+Up pins and A after the ending replays from the first bar. The room atlas is original to this cartridge. Both builds use the same native sequencer and the four stock APU channels.

Run `tokens4nes-cli music-check` after `build-all` to verify the frozen event digests, four accepted proposals, clock continuity, locked voices and full replay after pin and mute. The [music receipts](music-replay.md) and [matched recordings](captures.md#music-at-native-tempo) document the baseline for a later model-directed Second Shift take.

## Wave 45 Second Shift

On the stock SXROM cartridge, Left requests space and Right requests lift. The foreground reads the first interval of the written motif and encodes three prompt IDs. The transformer scores four legal operations twice. At bar nine of a new take, the sequencer interprets the pair relative to the motif. Space plays the first answer at step 11. Lift plays it two steps earlier and one degree higher. Both share the second answer, kick, lead and bass.

The rules take plays while the model drafts, then ends in silence. On both briefs the second take starts more than 1,600 frames after that ending. The model cannot supply a seamless next take on this checkpoint at this tempo. The initial rules performance remains available immediately. Within a session, A replays the accepted take after its ending, B cancels a draft or restores the written harmony at the next bar, Select+Up pins, and Start mutes while playing.

The Rust NES replay compares every candidate score with the full host head, both accepted IDs and CRCs, and the locked APU register stream against the rules performance. Replacement, cancellation at publication, pin/unpin, double revert and a revert after later rules edits have regression routes. MesenCE independently checks both briefs, the accepted note positions and pitches, completed transport, and the admitted request handle reaching cancellation. Wrong pitch and missing cancel are negative controls. The [frame and vblank receipts](music-replay.md) accompany the [four controller recordings](captures.md#second-shift-producer-comparison).

## Wave 46 postcards and Studio guide

Left opens the stock postcard drawer during generation. The next vblank acknowledges the press. At the next safe model boundary the drawer replaces the terminal. Left/right changes scene and up/down changes the twist. A opens the chosen words in the original 15-character editor. Start submits the draft. Select+A reads the corresponding written line. Within the drawer Select keeps the displayed line, B returns to the terminal and Start resumes the recent live context when one is available.

The retained prefix is BOS plus the last twelve accepted IDs from the prompt and its continuation. The cartridge stages a new prefix separately before replacing the current one. The displayed and kept selections hold at most 28 characters each. CPU flags expire the selections on reset, including when the battery still contains old bytes. The card records whether the line came from the model or the written scene. A sampler-boundary regression checks the order of the cancellation write and token commit inside a frame. The press is polled in the NMI, so since Wave 80 the stock loop claims the commit and tests for a pending cancel in one read-modify-write (`sec`, `ror` on the cancel byte). A press that lands while a token is being committed is deferred by the NMI and applied right after the commit, so a cancellation write is never followed by a token. The Wave 80 timing put the controller poll inside that commit for the first time (frame 868 of the sweep). A separate replay forces nonzero battery contents and overwrites a longer kept line with a shorter written one on both mappers.

Studio's prompt tab has a session harbor log. Hold Up and press Start to file or correct the bell time. Hold Right and press Start to look it up. An empty log yields an explicit abstention. The lookup reads the last filed fact immediately and leaves the prompt draft intact. The live model continues to own generated text. The guide's source and result are visible in the reply box. The emulator suite types into the draft, changes the harbor fact twice, clears the log, cancels a live job and checks the text and length after each lookup.

Run `tokens4nes-cli card-check`, `tokens4nes-cli studio-guide` and `tokens4nes-cli mesen-verify --cards --mesen <path>` after `build-all`. The Studio correction, lookup, cancellation and cold-reload routes peaked at 1,406 NMI cycles in the Rust NES emulator. The exact Studio ROM SHA-256 is `82c8260fdda03308640934cadf695c2aafba7a7653bec366f5cebdc3b2df8ec1`. The stock recordings and Studio session use [unmodified emulator playback](captures.md#stock-postcards-and-studio-lookup).

MesenCE 2.2.1 measured the following NTSC frames. T2 passed for each emitted ID and CRC through the first whole visible phrase, then again for the first continuation token from the bounded recalled prefix. A deliberately incorrect first ID failed on SXROM.

| Mapper and card | Left to first visible feedback | Left to drawer | Submit to first token | Submit to first whole phrase | Cancel to drawer |
| --- | ---: | ---: | ---: | ---: | ---: |
| SXROM Sky | 2 | 146 | 7,360 | 16,054 | 206 |
| SXROM Sea | 2 | 146 | 7,376 | 16,061 | 203 |
| MMC5 Sky | 2 | 93 | 5,173 | 11,197 | 141 |
| MMC5 Sea | 2 | 93 | 5,185 | 11,200 | 140 |

The player changes the twist, changes it back, edits and erases an added character, submits, keeps the first phrase, and continues. Sky produced “The bird flew around the sky.” Sea produced “The fish swam around the fish.” The sea wording repeats the subject. Exact ROMs were SXROM `eebf5639fc31d10b1c7c13259449e3675345f24f2ce0377775da6f0956662fae` and MMC5 `cb56c1a79af03658031a7bec019e191c964ae591990e5a0bb2b5bd2c73695bfc`.

## Wave 47 save and recall

Run `tokens4nes-cli memory-check` after `build-all`. It drives the cartridges with pad input, cold boots their battery images and compares the visible text, world state and stock inference receipts. [Ordinary controller recordings](captures.md#three-games-that-remember).

| Cartridge | What the player can do | What the replay checks |
| --- | --- | --- |
| Midnight Signal | Complete a shift, listen on another bearing and read the previous call beside the current clue. In Act 1, Left or Right toggles receiver sound. | On English SXROM, English MMC5 and Japanese SXROM, two completed histories produce different prior-call lines. The rest of the screen matches a fresh game with the same current bearing. With the model asleep the two current bearings sound different. Both endings are reachable. |
| Midnight Desk | Press Start, then Right to set the listener's place. Up/Down chooses, A files and B discards. The star marks the current choice. Ask Follow-up to hear Mara use it. | Quay, hill and inn each use a different suffix after the same three-token persona prefix. Both mappers match four generated IDs and rolling CRCs per place. Model-off reads the authored place. Changing listener or clearing the thread evicts it. Forget erases the complete ten-byte battery record. |
| Low Water Village | Watch the gate hand leave the gate for the ferry or the rows. Return to the dock and garden after placing the lamp. A neighbor can recall that you spoke before diverting the water. | Four gate/lamp histories, two visits to each witness after reload, four exact live routes and four immediate authored rumors. Starting from a saved ferry, the test cuts power after each of 24 observed SRAM writes while switching to the seed beds. Every cold boot restores the last committed record and live flags. |

The model owns the optional radio burst, desk continuation and inn rumor. Game code owns the earlier transmission, listener and location, gate and lamp. A model error cannot change a bearing, move the worker or replace a player's correction.

The saves share bank 0's reserved 128-byte window in their respective ROMs. Midnight Signal uses two 17-byte records at `$6F80` and `$6FC0`. Its existing endings byte also stores the last completed call. Desk puts the place in bits 1 and 2 of its existing palette byte. Earlier profiles have no place. Low Water uses ten bytes at `$6F80`, two commit bytes at `$6F8A`, and a ten-byte redo record at `$6F90`. The other three banks hold no game records. KV uses 4,080 bytes starting at `$7000` in bank 0 and 8,160 bytes starting at `$6000` in each other bank. The Low Water fixed code and tables end at `$F3FF` on SXROM and `$EBAD` on MMC5. Rebuild `low-water` and `low-water-mmc5` to inspect their ld65 maps under `build/`.

On the Desk two-turn T2 replay the first reply token arrived after 3,469 frames from cold and 969 with the persona resident on SXROM. MMC5 took 2,441 and 679 frames. All eight token IDs and CRCs matched on each mapper. These are emulator frame counts from requesting the turn. The authored tape read needs no model prefill.

## Wave 48 harbor editing and dispatch

Run `tokens4nes-cli edit-check` and `tokens4nes-cli starter-check` after `build-all`. [Four controller recordings](captures.md#edited-postcards-and-dispatch-shifts).

**Notice Board.** The original posting ROM hashes to `789f343f2e48780237e8b492fda90eb73ffdda850b4715f2f036533400bddbb6`. Changing the documented opening time from dawn to noon produces `cce14c4b4b65be133f5c76b943935578e1d76e0cbf9a4618f3d02c0db3cd2d92`. The pad replay cancels a real request, visits the pier, then reopens the correct mill passage after returning. Four stock-generated tokens retain T2 parity in both builds. The gull and harbor buoy use two original sprites in the second pattern table.

**Prompt Painter.** Paint Harbor Bay, then press B and Left together to edit the finished card. Left and Right preview three settings. A keeps the change and B discards it. The lower horizon changes 24 tiles. Hiding the pier changes 18. Neither edit touches the attribute table. B cycles Final, Marks and Before on a completed card, including the model's original boat displacement on a live card. The pad replay cold-loads the edited eight-byte recipe and verifies every cell. The original recipe version remains readable. An unfinished replacement can discard that slot. The replay rejects a malformed replacement. A complete ten-row reveal streams one row per rendering NMI. The authored edit replay peaked at 1,786 NMI cycles.

**Comet Dispatch.** Two perfect shifts differ in when the player caught the final comet. The Rust NES emulator accepted the early catch on frame 332 and the last-column rescue on frame 346. Both scored 30 and both reached four-token T2 parity with a peak of 1,367 NMI cycles. The game records the outcome above the radio line. The distinct generated lines in the recordings are short story fragments. A player can immediately take the written sign-off or skip the radio and fly again. The independent MesenCE cases cover the same rescue with model on and off, all five ordinary gameplay edges and a deliberately dropped edge.

## Wave 49 voice and performance

[Watch and hear all five games](captures.md#five-live-performances). After building the ROMs, run `performance-check`, `voice-check`, `music-check` and the TURTLE replay in `research`. The deterministic tests drive the cartridge through the controller.

| Cartridge | What to try | What the replay measures |
| --- | --- | --- |
| Intermission Club | Hold Up and press A for the short set. Try both props. | A at frame 240 puts the authored closer on screen at frame 420 on both mappers, including when B follows the deadline. The callback keeps its prop. Peak NMI was 1,402 cycles on SXROM and 1,401 on MMC5. |
| Nowhere AM | Hold Start and press A for the short broadcast. Enter editions 1, 17, 33 and 49 in the station editor. | With town and host fixed, four topic changes produce four distinct written bulletins. The timed slot accepts A on frame 240 and prints on frame 420. Peak NMI was 1,580 cycles. |
| Signal Voice | Select each caption prompt, speak, mute and replay. | Three live captions have full register-write goldens. The comma in the third caption falls silent. See the [caption text, phoneme mapping and audio hashes](voice-coverage.md). |
| TURTLE | Walk during narration, then put down the controller. | The quiet two-note idle cue uses pulse 2. Footsteps and visible movement still respond while the narrator is busy. |
| Second Shift | At the end of a set use Down or Up to change the hook, then Left for space or Right for lift. | With two previously untested hooks and two briefs, all eight model decisions match the full integer output head at T2. The lead, bass and percussion match the rules take frame by frame. The four model takes peaked at 1,854 NMI cycles or less. |

On the repeated hook, changing the brief changes the first answer operation and the audible register sequence. On the descending hook, both briefs yield identical audio. All four select the same second operation. Listener recognition and preference remain unmeasured. The [score and trace report](music-replay.md) records each result.

## Wave 50 playtest and render work

The kit fuzzer now varies hold duration and onset independently on each tap using a repeatable seed derived from the route. The fixed one-frame sweeps, held buttons and cancellation under conflicting input still run. Across 16 cartridge profiles, 218 variations passed the required screen, request lifecycle, token and interrupt checks. Use `tokens4nes-cli playtest` to reproduce the per-title results.

Generated games cold-boot each of six directed menu edges with the model disabled. The verifier selects the destination through the controller and checks its authored line, cursor position, visit count and frame budget. A separate route cancels a live scene and continues to the next one. The protected live route compares the selected prompt against the integer reference for all four tokens and checksums.

The versioned [ABI case list](../test/abi/lifecycle-v1.txt) runs in T0. Notice Board and Studio exercise the native fact lookup and cancellation paths. A separate four-byte Rust control compares two recent key/value receipts with four keyed byte values on six queries. Correcting the bell from six to nine survives in both until two other facts arrive. The recent list returns four correct answers and the keyed table returns six, including explicit deletion. This experiment measures recall on those six reads.

### Measured native writes

`scene-check` records completed PPU address pairs, pattern, nametable, attribute and palette writes and OAM DMAs inside each rendering interrupt. These four 6,000-frame controller runs complete four model tokens. Work during forced blank outside the interrupt is outside this measurement.

| Cartridge | Longest interrupt (frame, cycles) | Tile writes there | Most PPUDATA writes in one interrupt (frame, writes) |
| --- | --- | ---: | --- |
| Midnight Signal SXROM | 1,979, 1,305 | 29 | 3,894, 29 |
| Midnight Signal MMC5 | 1,463, 1,279 | 29 | 2,812, 29 |
| Notice Board SXROM | 221, 1,407 | 104 | 221, 104 |
| Pulse Deck SXROM | 2,126, 1,553 | 24 | 5,103, 45 |

The busiest Notice Board interrupt completed four address pairs and wrote 104 tile bytes. Pulse Deck spent more cycles on a frame carrying only 24 tile bytes than on the frame carrying 45. The command prints ROM hashes, all counters and the modeled span costs separately.

## Wave 52 controller observations and sprite pressure

Run `player-check` after building the cartridges. CI runs it during preflight. A delayed client pauses between commands for two seconds at Comet Dispatch frame 120. In both pacing modes the next screen reply must preserve the frame and PNG digest. The verifier drives Notice Board to Harbor Pier, opens its authored tide posting and asks when. A separate pilot catches all three comets. The raw PNG hashes at frames 248 and 393 respectively (148 and 293 since the Wave 69 boot) were `adac035a97035744208456938f0e21a1b631786915df61333872e053b949a4c3` and `e2d7618bee18eab2433037111a093cbdcbbdc6cee0466bde27ef1cf5ca9b0b76`. A separate standard-I/O client repeated both routes. The visible Comet score was 30/30. See the [controller protocol](kit-guide.md#play-through-a-local-controller-session).

For eight one-frame Down presses, a second cold session runs to the same frame without the press. The first differing visible frame arrived after three frames for all eight Notice Board inputs. Comet took two frames for six inputs and three for the other two on the cat rescue build. Each route also rejects a stale frame, repeated sequence, opposing directions, excessive hold and an attempted hidden field. These are scripted emulator controls. Fresh-player comprehension and preference remain unmeasured.

The Rust frame renderer now applies the eight-sprite scanline limit, lower OAM index priority, foreground/background priority, independent left-edge masks, both flip bits and 8x16 bank selection. A planted ninth sprite and an occluded highest-priority sprite exercise two cases that previously drew extra pixels. Across the 6,000-frame scene replays, Notice Board needed at most one sprite per scanline after each completed interrupt. The two Midnight Signal routes and Pulse Deck had sprites disabled or zero visible demand at those samples. [NESdev OAM](https://www.nesdev.org/wiki/PPU_OAM) and [sprite priority](https://www.nesdev.org/wiki/PPU_sprite_priority).

## Wave 53 station witness and continuous music

In Act 2 of Midnight Signal, collect the two distinct station clues on the same channel to earn Mira's authored witness. The saved channel occupies four existing bits. Older logs still load. An unqualified historical clue, a repeated clue or a clue on another channel cannot establish the pair. Retuning back to the original channel can complete it. Clue order also changes the optional live prompt. The Rust replay checks all four returned token IDs and CRCs for both orders on English SXROM, English MMC5 and Japanese SXROM. The independent Mesen controller suite checks the visible witness, including a deliberately incorrect expected result.

In Second Shift, hold B and choose Left (Space) or Right (Lift) to hear the written arrangement for that brief. Choose a direction alone to draft before playing. Hold Select when choosing a direction to play the written arrangement while the cartridge scores its two model operations. The sequencer checks at a four-bar boundary and can extend the written arrangement up to twelve times. Pin and undo also apply when the producer works during play.

| Held-out hook and brief | First eligible frame | Second decision ready | Accepted | End |
| --- | ---: | ---: | ---: | ---: |
| Descending, Space | 4243 | 5868 | 6035 | 6931 |
| Descending, Lift | 4243 | 5876 | 6035 | 6931 |
| Repeated, Space | 4243 | 5871 | 6035 | 6931 |
| Repeated, Lift | 4243 | 5874 | 6035 | 6931 |

At T2, all four missed the first deadline, all four returned two legal operations and all four joined on frame 6035. Downbeats stayed 112 frames apart and the APU continued triggering notes throughout the wait. The descending hook produced the same model decisions for both briefs. These cases measure continuity and musical control. Preference is an open listening question. [Register traces and parity](music-replay.md) and [playthroughs and listening panel](captures.md#station-witness-and-continuous-dance-floor).

For a cartridge build, start with the [README](../README.md). The [gallery](captures.md) shows the software running. The [student experiment](nes-student.md) identifies the trained replacement and its losses against the written control. The [kernel comparison](math.md#packed-ternary-head-experiment) measures candidate layouts separately from the shipping weights. A physical NTSC cartridge boot remains tracked in [issue 3](https://github.com/pueo-labs/Tokens4NES/issues/3).

## Wave 54 title beam and visible waiting

At title frame 210, both Midnight Signal mapper profiles produced identical native pictures for each treatment below. The lighthouse uses five beam cells. Dimming its shared palette entry changed 64 beam pixels and 3,850 pixels elsewhere, including the title and controls. Reusing the existing far-fade tile changed 152 beam pixels and zero elsewhere. It also made the beam almost disappear into the sky. The shipping title keeps the brighter taper. The two alternatives are offline design comparisons.

| Shipping title | Shared palette dim | Local tile fade |
| --- | --- | --- |
| [![Original title](captures/beam-original.png)](captures/readme/4x/gallery/beam-original.png) | [![Shared entry also dims lettering](captures/beam-shared-palette.png)](captures/readme/4x/gallery/beam-shared-palette.png) | [![Fade restricted to the lighthouse beam](captures/beam-tile-fade.png)](captures/readme/4x/gallery/beam-tile-fade.png) |

The offline overload check uses the measured page-local 6502 writer cost. It stages focus and label together, then the clue, then the two beam rows. Budgets one cycle below each threshold defer the whole update. A queued focus update for an old screen is discarded. These are writer-cost experiments. The scene replay separately reports complete cartridge interrupt timings with pad, display and audio work.

The controller's optional visible-change wait polls the same final RGB pixels available to the player. On both Notice Board and Comet Dispatch, a one-frame Down press followed by an assisted wait stopped on the same frame and returned the same PNG as an ordinary one-frame polling client. A settled title can also time out without a visible change. [Protocol and example](kit-guide.md#play-through-a-local-controller-session).

## Wave 55 Reed Hop

The TURTLE SXROM replay starts the narrator, enters Reed Hop, and compares the same crossing with and without a jump. It checks the displayed streak, splash, exit and cancellation while airborne, both cleared rows and the complete TR01 save record. Directional input during the minigame must preserve the displayed crossing. Start and A at the handoff must leave the day and journal intact. A completed run compares four token IDs, positions and CRCs against the integer reference. The Mesen scenario reads the visible score at frame 413 and checks four emitted journal token IDs and the cleared lane at frame 6400. Its no-jump control must reject the claimed crossing. [Normal-speed session](captures.md#a-game-while-the-narrator-thinks).

## Wave 57 cartridge color and composition

The game-art pass captures fourteen native frames, including both Midnight Signal languages. The Notice Board route still reaches the Harbor Pier tide posting and the Comet route still scores 30/30. Both keep the eight measured Down-input delays from Wave 52. Their native PNG hashes, at frames 148 and 293 since Wave 69, are `fea1981069624c38e2c865352a3e2d9c2a493e3c66180ef8a57c587cd648f73d` and `d87a90eea04c3d844614d1de4b5fe92cbef3b99779cfc85ec320dbdced7fe5a6`.

Midnight Signal uses separate palettes for the text, water and lighthouse. Dimming the lamp entry now changes 188 pixels outside the beam in the diagnostic. The earlier design changed 3,850. The stock inspector, game inputs and amber save preference retain their own checks. The Japanese title uses the common lower tile page for its coast, leaving the kana upper page available for text. The [gallery](captures.md#cartridge-color-gallery) identifies each sampled ROM, input frame and color count.

The gallery check compares the published PNG bytes and all fourteen ROM hashes, frame numbers and color counts against the controller replay. Both mapper beam diagnostics check the measured pixel counts. In the firefly replay, both wing tiles must alternate during the same continuous perch. A combined Select and Reed Hop route must preserve both the lane and the active journal.

## Wave 58 visible dispatch pilot

The Comet pilot watches the displayed rail, comet silhouette and lane pointer. It changes lanes when the two markers differ and opens the gate when the comet reaches the visible gate. Its stopping condition compares the two displayed score digits against the displayed target. Neither the starting frame nor the ROM's wave schedule specifies a controller action. The matched baseline receives full PNGs. The companion receives the same geometry described by `lane_view`. Both use regular pad presses with sampled release intervals.

Starting cold, an independent standard-I/O client using the documented protocol reached 30/30 at frame 227 in five presses in both modes. It pressed A on frames 128, 174 and 220 and moved Down on 135 and 181. Including line endings and the final observation, the complete-frame replies used 138,142 bytes and the companion replies used 12,704. Since the faster boot check (Wave 69) the client watches 25 fewer black startup frames; the same run previously finished at frame 323 using 137,588 and 18,222 bytes. These are observation bytes, excluding pad acknowledgements. Two later starting frames, 75 and 108, also reached 30/30 in both modes. A duplicated silhouette in a test frame must suppress the reported comet. These are automated controller runs. Fresh-player understanding and preference remain open.


## Model foundry, console bench and native specialty cartridges

* [Public-text student](external-student.md) and [refinement study](model-refinement.md) identify training data, held-out splits, competing checkpoints and the selected deployment.
* [Console bench](console-bench.md) records controller input and generation on the two stock mapper profiles. [Tin Roof Rally](tin-roof-rally.md) checks a compact decision model on all nine court states and finishes matches against the rules comparison.
* [Imagine](imagine.md) checks character entry, full-length drafts, replay, remix, CHR bitplanes, physical palette bytes and spatial composition. MesenCE independently reads the complete CAT canvas. The [quality grade](imagine-grade.json) uses held-out drawings and the [gallery](imagine.md#how-pictures-hold-up) includes every fixed prompt.

The [Radio Booth study](voice-booth.md) adds six pad sessions, per-phone APU and visible mouth checks, an independent MesenCE route and a normal-speed recording. The independent voice and image checks each bind the complete selected model to one private ROM snapshot before running their positive and negative cases.

## Wave 67 independently built game components

The Rust bench compares the Harbor Signal phone tape and final display with the pronunciation reference, records frame-relative APU writes and checks cancellation and mute. Dusk Field Notes checks cancellation, collection progress, ink ramps, the 1,024 logical pixel values and their representation in the active CHR tiles. Each report identifies the ROM, linked model and PRG occupancy. The independent MesenCE replay reads the harbor tape and delivered label, or decodes the first field print directly from PPU memory. [Speech receipt](game-speech-replay.json), [image receipt](game-image-replay.json), [MesenCE controller and PPU checks](../tools/tokens4nes-cli/src/mesen_cases.rs) and [native game screenshots](game-components.md).

The host tile study fits on seven separate games and reports the best reconstruction achievable with reference pixels supplied on three held-out titles. Native PNGs and the JSON report reproduce from the console bench. [Results, split and reproduction command](native-tile-study.md).

## Wave 83 battery save gallery

Imagine keeps up to 24 pictures in PRG-RAM bank 1 and Pulse Deck up to 64 songs in bank 3, in CRC-checked slots that are committed last ([format, space decision and controls](save-format.md)). `tokens4nes-cli save check imagine` (CI `specialty`) draws CAT and a remix, saves both, and checks that the exported PNGs equal the displayed pictures pixel for pixel. A new console booted with only the battery image opens both, redraws CAT from the restored caption and style, and browses back to the newest. One flipped pixel byte is reported as `BAD 02` while CAT stays on screen. `tokens4nes-cli save check pulse-deck` (CI `kit`) saves a TRANCE loop with live model edits, reloads it, and checks that a power-cycled console restores the same lanes and the same APU register stream over two loops, and that the exported WAV is rendered from that stream. A flipped payload bit and a cut commit byte are both reported as `DAMAGED SONG 01` while the groove keeps playing. Both checks also require PRG-RAM to be disabled while idle and report an empty gallery.

MesenCE repeats both round trips with a battery file that MesenCE wrote itself. `mesen-imagine` reopens the saved picture after a power cycle and compares all 256 tiles, 16 palette bytes and 16 attribute bytes with the slot, then refuses a damaged copy. `mesen-kit` saves and reloads a song, power-cycles, and requires the restored lanes and the APU stream from the load onward to equal the in-session reload and the Rust console's stream (3,822 writes over 768 frames on ROM `f30d980c1c5da2d4023ba80db633e76cb52c03e2c49fd8d135466067a86d6ebb`), then refuses a damaged copy.

## Wave 84 wait companion

Nib performs while Midnight Desk and Imagine work, and acts on the step the model is really running ([routines, triggers and budget](wait-companion.md)). `tokens4nes-cli console-bench companion-chat` (CI `kit`) runs both Midnight Desk mappers twice with the same controller input, once with Nib and once with its enable byte cleared. Tokens with CRCs, cartridge RAM, APU writes and the final screen must match (T2), and the tokens must equal the integer reference. The check also replays a cancel, records the worst NMI (1,789 cycles on SXROM, 1,791 on MMC5, against 2,273) and the sprites per scanline. It requires a poke to show within 4 frames, exactly four jots for the four committed words (none after cancel) and at least 1,800 frames between repeats of a scheduled performance. The fourth word arrives 0.719% later on SXROM and 0.723% later on MMC5 in CPU cycles, T2 exact. `console-bench companion-imagine` (CI `specialty`) draws CAT and SUN AND MOON both ways. Picture tiles, inks and frame counts must match, and each picture must pass the existing pixel check. The pictures arrive on the same frame (32 and 66), and Nib's work is 2.00% and 2.16% of the job's CPU cycles outside vblank polling. Both checks compare their receipts ([Midnight Desk](companion-chat.json), [Imagine](companion-imagine.json)) and one capture per routine in [captures/companion](captures/companion) byte for byte.

## Wave 85 speedrun toolset

Phase 1's goal is completion: the toolset beats a cartridge by its own rules from a cold start and records a movie that verifies in both emulators. `tokens4nes-cli route smoke` (CI `preflight`) checks the machinery on real cartridges: a snapshot restored after a 150-frame detour on Midnight Signal replays to frame 400 with the same state hash and pixels as a straight run; the scripted `speedrun` baseline to the Midnight Signal Ending 1 screen (a menu skip, not a completion) verifies as a movie on frame 318 and a copy with one press removed is rejected; `observe` finds the boot lag frames and input-driven variables; Go-Explore and the frame-window optimizer beat that baseline; and a Museum movie that solves a case after inspecting one exhibit is refused as `museum-complete`, with the rule and frame named. Unit tests cover snapshots at every frame after a restore, snapshot encoding, NROM mirroring, movie tamper controls, goals, `nocancel` and `never(...)` rules, categories, determinism of every search method per seed, the optimizer, observe classification, the localhost-only planner check and the MesenCE cross-check against a scripted fake.

[Completion categories](speedrun-toolset.md#completion) are defined from game-state flags for the three cartridges with a challenge: Comet Dispatch, Museum and Tin Roof Rally. Midnight Signal and Low Water Village are narrative, and the other showcases are open-ended, so none of them is in the headline. `route bench` (8 seeds, 300,000 emulated frames each) completes Comet Dispatch, Museum and Tin Roof Rally with Go-Explore on 8/8 seeds each; the [full table](speedrun-toolset.md#completion-from-a-cold-start) has every method with Wilson intervals. CI `mesen-route` (`route mesen-gate`, MesenCE job) requires each seed 1 completion movie to complete on the same frame in MesenCE 2.2.1 with every rule kept. Every result is tool-assisted.

Earlier routes had missed in MesenCE because this emulator ended frames about 2,500 cycles later than MesenCE and did not model the PPUSTATUS race; the emulator now runs a PPU dot clock that matches MesenCE frame for frame ([details](speedrun-toolset.md#mesence-cross-check)). The new timing regenerated the frame-stamped receipts: voice and music traces, companion, Imagine, Voice Booth, game component and tile study receipts, two game-art frames, and the eval NMI peaks (2,211 and 2,210 cycles).

## Cold boot and kit copies

The playtest-kit CI stage compares frame 300 of every freshly built cartridge with two clean reference runs, idle and a fresh press at frame 270 released at 275. Those images must differ. With seeds 0, 42 and 3735928559, the Rust emulator fills CPU RAM, OAM, ExRAM and volatile PRG-RAM. The suite supplies separate garbage battery bytes. Holding the button from frame 1 through 249 must match idle after release. Pressing again must reproduce the clean action frame exactly. The button is Select on the terminals and Signal Voice, Down on Comet Dispatch, Right on Dusk Field Notes and Start elsewhere. This compares visible behavior at one checkpoint. The separate controller matrix below covers 19 example builds.

The MesenCE Midnight Signal cold preference control requests random RAM and checks the default radio state. On MMC5, reset disables split and scanline interrupts, clears fill values and sets upper CHR bits before selecting banks. It silences the pulses and disables PCM read mode and IRQ. The DAC ignores zero writes. See [MMC5 registers](https://www.nesdev.org/wiki/MMC5) and [MMC5 audio](https://www.nesdev.org/wiki/MMC5_audio).

The Imagine and Pulse Deck save checks interrupt a real second save at the first observed change in its payload. The commit byte must still be clear, the old slot must survive byte for byte and the cartridge must reload the previous picture or song. Pulse Deck also restarts during live generation and during playback. This is an instruction-boundary reset test with retained memory, mapper state and video phase, based on [CPU reset](https://www.nesdev.org/wiki/CPU_power_up_state) and [PPU reset](https://www.nesdev.org/wiki/PPU_power_up_state). It does not model supply loss or analog audio transients.

### Seeded controller routes and the radio mystery

`cargo t4n playtest` reads the same [51 pad routes](../test/emu/kit-routes.txt) as the independent suite. For each one the Rust emulator runs a clean boot and the three power patterns above. It compares the final RGB frame with the clean run, checks the required text and NMI budget, and compares every generated token position, ID and CRC with the integer reference. Authored routes must stay idle. Cancel routes must enter and cancel a job without emitting a token. The existing input variations run separately.

`cargo t4n midnight` covers both English mappers and the Japanese edition. It compares the decision screen before and after B, checks that the extra evidence never awards a completed call, and verifies the pulse register sequence with sound enabled and muted. It resets a valid game during a live call and after writing the second ending mask while the commit byte is clear. Both must return to the title with only ending one unlocked. Pressing B on and just before the first token frame checks the CPU write order. Once the request is observed there must be no further token publication.

For all 17 live kit routes, `playtest` also resets during the first inference. It requires an active runtime job and no tokens at the cut. The comparison console starts with the exact battery contents from that moment. Three consecutive RGB frames and the two runtime state bytes must agree with one continuous sequence from that console. The alignment allows a one-frame difference in either direction at boot. Neither machine may emit a token during the restart window.

The valid battery replays use the same three seeds. Stock settings, Midnight Signal, Midnight Desk, Low Water, Prompt Painter, Nowhere AM, TURTLE, PI-6502, Comet and Idea Forge compare the clean and randomized screens, token traces and reserved save bytes. Comet keeps its receipt but starts the new shift at zero. The picture and song galleries separately reload the latest remix and compare a saved song with the original APU stream. Second Shift resets during a take and during a model request. The playback test aligns to the first downbeat and compares every subsequent APU write through the final mute.

These are emulator checks at selected points. They cannot establish behavior during a physical brownout or cover every write in every game.

### Museum journal and recovery

The six nights form one investigation. Each solve reveals another step in the owl's search. On night six, inspecting all three exhibits reveals who was behind the hatch. The short route can still solve a night. The separate completion category requires every exhibit on every night.

Museum keeps the six-byte MM01 record in PRG-RAM bank zero at `$6F80`. The four magic bytes precede a solved mask and its XOR with `$5A`. Valid progress fills the low six bits in order. Blank, damaged and impossible records grant no nights. A valid mask of 63 keeps all six solves and lets the player replay from night one. The check byte detects damage but cannot authenticate the player.

Before replacing a valid primary the cart copies it to `$6F90`. Each destination loses its first magic byte before any other byte changes and gets it back last. If the primary fails validation, boot tries the shadow. Retrying a torn save preserves that shadow until a new primary is committed.

`cargo t4n kit` interrupts the actual second solve after each of 14 writes, checks the restored night, retries the final incomplete save, and resets while the curator is speaking. The independent Museum route checks the reveal and XOR byte on every solve. The [player guide](player-notes.md#museum-of-missing-things) describes the controller path.

### Comet Dispatch rescue outcomes

[Play the rescue](playtest-guide.md#comet-dispatch-comet_dispatch_sxrom) or run `cargo t4n edit-check`. The first gate lights up over Pip. A press in either of the two preceding columns arms a catch. Steering away cancels the request. Earlier and wrong-lane presses score nothing. The Rust replay checks the visible cue and all eight subsets of Pip, Dot and Kit with the radio off, including each two-by-two basket, ending, score and a clean retry. The two live routes catch the last comet at frames 232 and 246 respectively. Both give four of four exact T2 tokens with a measured peak of 1,372 NMI cycles on those routes. Skipping the radio restores the shift fact and written log even if Select was pressed during the call. The shift fact and the three baskets come from play. The model only starts a bedtime story.

The independent MesenCE route checks the ending against the score for perfect and missed catches, with a separate last-column check. Dropping Down still fails at frame 144. The fixed controller input file ends at frame 223 and the cold pixel pilot reaches the goal at 227. These routes exercise different input timings. Neither measures how quickly a new player learns the gate.

| Pip at the gate | All aboard |
| --- | --- |
| [![Tap A over the high lane](captures/readme/pip.png)](captures/readme/4x/pip.png) | [![Three kittens tucked in](captures/game-art/comet_dispatch_sxrom.png)](captures/readme/4x/gallery/game-art/comet_dispatch_sxrom.png) |

## Imagine Studio verification

The [layered cartridge](studio.md) adds 38 controller prompts to the original 43. The Rust emulator checks the quantized sketch in cartridge RAM after page four, all row and column bounds after page twelve and the underpainting after page twenty. It tests these passes on eight inputs, including a description made of spaces. A separate host implementation casts rays instead of scanning for bounding coordinates. It checks the resulting background tiles, pattern bitplanes and color quadrants on all 81 prompts. See the [pixel receipt](studio-pixels.json) and [controller tests](../tools/tokens4nes-cli/src/nes_emu/pictures.rs).

MesenCE checks the 256 visible tiles of CAT, four story scenes and a bonus transformation. On the layered build the bonus route reserves 48 additional frames after the moon scene for its two sets of three eight-step drawing passes. Both replay schedules require a finished page before every directional press. A wrong expected tile must still fail. The original decoder and refined comparison keep their own fixtures and schedule.

### Region and language

The verification clock is NTSC. Inspection reports the declared [NES 2.0 timing](https://www.nesdev.org/wiki/NES_2.0) even when unsupported. ROM preflight, Rust execution and the MesenCE staging step require byte 12 to be zero. The tests change that byte on both mapper profiles to PAL, multi-region, Dendy and a reserved-bit value. The Rust runner also rejects legacy iNES images marked PAL in byte 9.

Run `cargo t4n playtest --json` after building the cartridges. Each `title_clocks` row records the ROM hash, language, mapper, declared region, CPU cycles and emulated seconds for Midnight Signal. The Rust core measures 600 whole frame intervals after the partial boot frame. Each spans 29,780 or 29,781 CPU cycles. At 341 dots per line, 262 lines per frame and up to 300 one-dot skips, the span must fall between 17,868,300 and 17,868,400 cycles.

| Language | SXROM NTSC | EWROM NTSC | PAL |
| --- | --- | --- | --- |
| English | Title clock and story replay | Title clock and story replay | Unqualified |
| Japanese | Title clock and story replay | No build | Unqualified |

The independent story replays cover the same three builds. The clock measurement uses only the Rust core. PAL needs an independent timing run, audio and input checks, and separate OAM and display budgets. Physical board and connector checks remain open in both NTSC markets.

### Can the player act again?

`cargo t4n playtest --json` reports the next controller input for 34 authored and cancellation routes across the 19 example builds. The `recovery` array includes the ROM digest, route, frame, button mask, hold lengths and peak number of pixels changed against idle.

At the route endpoint the Rust emulator checks the expected screen and cancellation state. It saves one snapshot and plays the next 32 frames three times. Idle, a one-frame tap and a 12-frame hold start at the same moment. The cartridge must poll during the press. At least one of frames 8, 16, 24 and 32 must look different from idle. The tap and hold must match at all four checkpoints for these single-action controls. The NMI budget still applies and no new token may appear.

| Cartridge, including both boards where available | Next action |
| --- | --- |
| Notice Board, Prompt Painter, Signal Voice | Down |
| Museum | B after solving, Down after cancelling |
| Comet Dispatch, Tin Roof Rally | Start to replay, with the play instructions back on screen |
| Midnight Desk | Start to open the desk |
| Intermission Club, Low Water, Nowhere AM, Turtle, Agent Studio | Right |
| Pulse Deck | Select |
| Second Shift | A to replay |
| Idea Forge | Select must open the keyboard from the empty gallery message. Right turns the card after cancellation. |

A negative control changes both fixed-bank copies of Notice Board in memory after cancellation. Controller reads continue, but the edge calculation always returns zero. The same probe must reject it for lack of visible response. The ordinary ROM must pass. This tests responsiveness at specific endpoints. It does not judge whether a player understands the feedback.

The separate `cargo t4n ci playtest-kit` boot check also holds A, B, Start and Select together with the target's test button through frame 249 on seed 42. All 28 builds must reproduce both the idle frame after release and the fresh action frame when pressed again.
