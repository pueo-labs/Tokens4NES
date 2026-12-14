# NES console bench

The terminal panel types four prompts through Port 1, starting each one from cold boot, on SXROM and MMC5. It checks the visible draft before pressing Start. The on-cart tokenizer IDs, generated IDs, positions and running CRCs must match the host integer reference. A changed expected token must fail. The JSON on the final output line records both cartridge hashes, tokenizer and model identities, panel and emulator hashes, greedy decoding and the eight-output budget. These are NTSC emulator measurements at T2.

```bash
cli() { cargo run --quiet --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- "$@"; }
cli console-bench terminal
cli console-bench terminal build/public-phrases/warm/step-000080/student.bin \
  build/public-phrases/warm/step-000080/manifest.json
```

The four workloads are greeting, direct question, story continuation and an activity cue. Read each raw response before judging whether it answers the prompt. EOS counts as one output. Time to first token starts at controller submission. Time to first visible glyph requires a nonblank pixel-font character agreeing with decoded output after the displayed prompt. A null means the bench did not observe that event within the output budget. The recorded frames include prompt processing and cartridge drawing.

In the stock run, “Hello” produced “was a big, brave”. The first visible glyph appeared after 2,971 frames on SXROM and 2,181 on MMC5 (T2 pass on both). “Who are you?” produced “Whiskers,”. Its first token arrived at 6,738 and 4,951 frames, but visible letters took 7,603 and 5,588 frames (T2 pass on both). These runs use the Wave 76 per-row kernels and the Wave 80 single-rounding quantizer. Neither continuation answered the question. [All three model reports](bench-terminal-v1.json) and [the frozen prompts](../test/bench/terminal-v1.json).

| Local command after building the ROMs | What it measures |
| --- | --- |
| `console-bench voice <dictionary> [gallery]` | Predict six pad-entered or selected lines and compare the phone stream, visible mouth cells, APU gates, cancel and rest state. [Corpus and cartridge receipts](voice-booth.md). |
| `console-bench imagine <decoder> [gallery]` | Type thirteen captions on the pad and verify every pixel block, actual pattern memory, palette selection, repeat, remix and cancel. [Images and held-out quality](imagine.md). |
| `console-bench game-speech <dictionary> [gallery]` | Transmit both Harbor Signal calls. Check phone events, completion, mute and APU writes. [Speech receipt](game-speech-replay.json). |
| `console-bench game-image <decoder> [gallery]` | Develop both Field Notes prints, cancel and compare decoded pixels, inks and the actual CHR display. [Image receipt](game-image-replay.json). |
| `console-bench tiles [gallery]` | Fit on seven games and reconstruct three held-out backgrounds. Compare four entry counts, including the nonuniform and unseen patterns. [Scores and visual misses](native-tile-study.md). |
| `console-bench decisions` | [Four matches, hidden-state checks and wind reversal](tin-roof-rally.md#what-the-partner-can-predict), with corrupt weights and a planted answer leak. |
| `console-bench play` | Real input, matching screenshots, five-action adaptive pilot and bounded visible assistance. |
| `console-bench routes` | Per-game reachable states, held and conflicting pad inputs, cancellations and [recovery after a tap or hold](verification.md#can-the-player-act-again). |
| `console-bench music` | Matched musical decisions, legal edits, exact register traces and downbeats under inference. |
| `console-bench display` | Native scene packing, visible-frame changes, sprite limits and interrupt pressure. |

On the Agent Studio cartridge, open BENCH and use the controller to audition the standard, joke, poem and tale requests. The stock terminal also accepts the panel prompts directly in its editor. Independent MesenCE exercises the editor's real controller path and a deliberately incorrect typed token. [Studio cartridge and controller guide](kit-guide.md).
