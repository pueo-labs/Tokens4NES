# Tokens4NES roadmap

## Project status

**Where it is.** Main at 21d6cda, 2027-01-01. All results are emulator results: the Rust NES 2.0 emulator, `sim65` and independent MesenCE 2.2.1 replays. No physical console run is claimed yet ([#3](https://github.com/pueo-labs/Tokens4NES/issues/3)).

- 29 cartridge builds (twenty-one titles) on MMC1 (SXROM) and MMC5 (EWROM), with T0 kernel, T1 layer and T2 token parity on both mappers and the T3 float fidelity gate ([verification](docs/verification.md)).
- The stock `stories260K` runs unmodified at 12.94 s per token at t = 1 and 15.54 s at t = 24 on SXROM, and 9.48 s and 11.42 s on EWROM (T2 80/80, Wave 80 ROMs, [cost model](docs/cost-model.md)).
- Custom models run on the same kernels or on small native classifiers: students, the Imagine decoder, Pip, the Tin Roof partner, the intent classifiers. The language student (137/160 exact lines against 160/160 authored, [students](docs/nes-student.md)) and Imagine (0.326 against 0.344 held-out overlap for the fixed silhouette, [harness and evals](docs/harness-and-evals.md)) do not yet beat their authored controls.
- Kit pieces on main: the runtime, fixed prompt prefixes, typing-time prefill and letter reveal ([guide](docs/typing-prefill-reveal.md)), the typed fact ledger ([guide](docs/fact-ledger.md)), Nib the wait companion, battery save galleries, the QR share screen, the scene composer and the 2A03 formant score player.
- The converter and forward pass accept only the stock geometry (dim 64, hidden 172, 5 layers, 8 heads, 4 KV heads, 512 tokens). Every console-native language model in the plan waits on that.

**Now.** The cartridge should be worth playing, using and building on. In this order, much of it side by side:

1. **Saga Chat as a full assistant**, with the model off first: conversations that persist, calculator and lookup tools, memory the player can edit, and requests with several visible steps ([#129](https://github.com/pueo-labs/Tokens4NES/issues/129), [#137](https://github.com/pueo-labs/Tokens4NES/issues/137), [#150](https://github.com/pueo-labs/Tokens4NES/issues/150)).
2. **Maker tools**: one `cargo t4` command in every sister kit, starting with its shared files ([#179](https://github.com/pueo-labs/Tokens4NES/issues/179)), then art, sound, maps, tests and a small action game to start from ([#180](https://github.com/pueo-labs/Tokens4NES/issues/180) to [#184](https://github.com/pueo-labs/Tokens4NES/issues/184)).
3. **Games that are fun with the model off**, such as the next step for The Bell Below ([#140](https://github.com/pueo-labs/Tokens4NES/issues/140)) and Low Water ([#128](https://github.com/pueo-labs/Tokens4NES/issues/128)).
4. **Labels that match their receipts** ([#151](https://github.com/pueo-labs/Tokens4NES/issues/151)).
5. **MesenCE routes** for the README cartridges that have none ([#50](https://github.com/pueo-labs/Tokens4NES/issues/50)).

Custom language models are separate work with one open item, [#78](https://github.com/pueo-labs/Tokens4NES/issues/78). Nothing in the list above waits for it.

**Next.** The Idea Forge worked example ([#82](https://github.com/pueo-labs/Tokens4NES/issues/82)), PAL replays in MesenCE ([#79](https://github.com/pueo-labs/Tokens4NES/issues/79)), the graphics planner and quality-over-time curve ([#77](https://github.com/pueo-labs/Tokens4NES/issues/77)) and the optional visual pieces ([#147](https://github.com/pueo-labs/Tokens4NES/issues/147), [#155](https://github.com/pueo-labs/Tokens4NES/issues/155)).

**Waits on a free machine.** Custom models, tracked in [#78](https://github.com/pueo-labs/Tokens4NES/issues/78), [#109](https://github.com/pueo-labs/Tokens4NES/issues/109), [#139](https://github.com/pueo-labs/Tokens4NES/issues/139) and the issues labeled [`later`](https://github.com/pueo-labs/Tokens4NES/issues?q=is%3Aissue+is%3Aopen+label%3Alater).

**Waits on the owner or on people.**

- The owner: the physical NTSC board proof ([#3](https://github.com/pueo-labs/Tokens4NES/issues/3)), the family mark ([#127](https://github.com/pueo-labs/Tokens4NES/issues/127)), the speedrun stage on user-supplied games, which the owner placed last ([#83](https://github.com/pueo-labs/Tokens4NES/issues/83)), and approval for any rented compute or teacher-written corpus.
- Consented people: listening, playing and rating studies for [#62](https://github.com/pueo-labs/Tokens4NES/issues/62), [#85](https://github.com/pueo-labs/Tokens4NES/issues/85), [#86](https://github.com/pueo-labs/Tokens4NES/issues/86), [#128](https://github.com/pueo-labs/Tokens4NES/issues/128) and [#140](https://github.com/pueo-labs/Tokens4NES/issues/140). Two plans are preregistered in [docs/preregistration](docs/preregistration/imagine-caption-choice.md).

**Not planned.** Weights compiled into code, host-computed outputs during play, learning during play, speculative decoding on a scalar CPU and self-hosted CI runners ([PRINCIPLES.md](PRINCIPLES.md), [#148](https://github.com/pueo-labs/Tokens4NES/issues/148)).

The [family roadmap](docs/family-roadmap.md) puts this project beside its five sister repositories. The [roadmap history](docs/roadmap-history.md) keeps every earlier plan, wave table and result, including the [engineering envelope](docs/roadmap-history.md#historical-baseline-and-engineering-envelope) (KV addressing, the NMI budget and the timing anchors).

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

