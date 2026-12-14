# Training a Low Water student

The Rust foundry trains all 260,032 tied transformer parameters on a development machine. The generated cartridge runs the existing 6502 kernels. A student is an explicit build input. The stock release continues to require the published stories260K and tok512 hashes.

## Reproduce the experiment

From the repository root, with the README prerequisites installed and the two local model files available, use a fresh study directory.

```bash
cli() { cargo run --quiet --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- "$@"; }
mkdir -p build/student-study
cli foundry scene-corpus build/student-study/scenes.jsonl
cli foundry train --corpus build/student-study/scenes.jsonl \
  --out build/student-study/warm --warm-start models/stories260K.bin \
  --seed 1337 --updates 80 --batch 32
step=build/student-study/warm/step-000080
cli foundry verify-run build/student-study/warm build/student-study/scenes.jsonl models/tok512.bin > build/student-study/run.json
cli foundry verify-run build/student-study/warm build/student-study/scenes.jsonl models/tok512.bin --check build/student-study/run.json
cli foundry verify-run build/student-study/warm build/student-study/scenes.jsonl models/tok512.bin --card > build/student-study/model.md
cli foundry scene-eval build/student-study/scenes.jsonl \
  "$step/student.bin" "$step/manifest.json" models/tok512.bin test
cli foundry scene-replay "$step"
cli build --target low-water-mmc5 --model "$step/student.bin" \
  --student-manifest "$step/manifest.json" --tokenizer models/tok512.bin \
  --out-dir build/student-study/cartridge
```

Omit `--warm-start` to initialize from the seed. Use `--stop-after 25` on the first invocation and `--resume <out>/step-000025` on the second with the same total, batch, seed, tokenizer, corpus and initialization mode. Each completed directory contains the model, manifest and optimizer checkpoint. CI compares interrupted and uninterrupted payloads and checks float-reference logits, finite-difference derivatives in eleven parameter groups, the shifted completion mask and future-token isolation. It also assembles custom weights on both mappers and exercises the inn by controller.

### Verify a run before packing

Give `verify-run` the complete output of `foundry train`. Keep reports outside it. The read-only command expects the trainer's original manifests, every 25-update checkpoint and the final step. It rejects links, incomplete files, other directory entries and corpora over 16 MiB. It checks the current evaluation registry and training recipe, replays sample selection, compares the exported weights with the optimizer and recomputes final host development loss. Use `--check` with the original JSON receipt to detect changes. This checks internal consistency. It cannot authenticate authorship or prove that every gradient was computed correctly.

The card omits local paths and training text. Rights and redistribution start as unknown. Record your own permissions, failure cases, held-out results and mapper evidence before sharing a model. The separate scene evaluation and cartridge replay above provide different evidence from development loss.

The implementation uses causal grouped-query attention, RoPE and SwiGLU with the stock tensor layout. AdamW uses 0.9/0.95 moments, a 1e-8 epsilon, global norm clipping at 1.0 and 0.01 decay on matrices. Each update normalizes by the actual number of supervised tokens across the batch. Five percent of updates warm up to 3e-4 from scratch or 1e-4 from stock. Cosine decay ends at one tenth of peak. Prefix and completion are encoded separately. Only completion tokens and EOS contribute loss. The strict host JSON reader uses Serde and serde_json to handle escapes, field types and duplicate keys. Neither dependency enters the ROM. [AdamW](https://arxiv.org/abs/1711.05101)

## Frozen scene panel

The original controlled panel combines 120 place cues with eight ferry/light observations. Each family stays together. The 640 training, 160 development and 160 test records share eight short authored target lines. The task measures transfer of a compact state grammar to held-out place names. It cannot establish conversational ability or player preference. SHA-256 of the generated JSONL is `218c85d486a3002548def65ee1056517a9013ae4912caba4f31b45a8871827ee`. The longest record is 16 tok512 tokens including BOS and EOS. No teacher text was used.

At each seed both training arms consumed the same 2,560 sampled scenes. This is four times the training-set size with sampling with replacement. Fixed seeds were 42, 1337 and 2026. The training-seed development results in that order were 55, 38, 50 exact int8 lines from scratch and 121, 135, 120 from stock initialization, out of 160 (54, 39, 51 and 124, 131, 122 with the two-rounding quantizer used before Wave 80). Among the fixed final checkpoints, development int8 exact lines selected seed 1337 for the warm arm and 42 for scratch. The seed-1337 arms each saw 33,789 input and 18,878 target tokens.

| Held-out test, eight visible tokens plus EOS | FP32 exact lines / 160 | NES integer exact lines / 160 | Both sides exact / 80 | Wrong known line | EOS missing |
| --- | ---: | ---: | ---: | ---: | ---: |
| Authored lookup | n/a | 160 | 80 | 0 | 0 |
| Published stock | 0 | 0 | 0 | 0 | 160 |
| Scratch, best development seed 42 | 52 | 52 | 15 | 52 | 13 |
| Scratch, matched seed 1337 | 52 | 53 | 1 | 1 | 9 |
| Stock-initialized student, seed 1337 | 140 | 137 | 59 | 13 | 3 |

Exact lines include EOS. Wrong known line counts a complete text belonging to another state. Other malformed output is also a miss. The selected float and integer models generated identical token sequences on 151/160 test cases. On 1,180 teacher-forced target positions, top-1 agreed at 1,176, mean float-to-integer KL was 0.004011 nats and residual saturation was zero. All integer figures in this section use the Wave 80 single-rounding quantizer. The earlier two-rounding rule gave the selected student 138 integer exact lines, 61 exact pairs, 15 wrong known lines, 148/160 identical sequences, 1,172 top-1 agreements and KL 0.005581, and the scratch rows 53, 16, 47, 12 (seed 42) and 52, 2, 1, 9 (seed 1337) in the integer, pair, wrong-line and EOS columns. The development selections did not change. The separate eight-row wiring fixture reached 8/8 exact lines from scratch. The authored control is the better fit when the player needs an immediate factual answer. The optional student build leaves the ordinary stock build available.

With the same eight-visible-token budget and the cartridge top-four sampler at inverse temperature 16 (Q4), the selected int8 student reproduced 95, 67 and 0 of 160 lines at LFSR seeds 42, 1337 and 2026 (88, 61 and 0 before Wave 80). Stock scored zero at all three seeds. The matched scratch arm scored 1, 0 and 0. Greedy decoding is the qualified player route.

The separate 100-update wiring benchmark used 12 place families and batch size eight. Both arms consumed 10,127 input and 5,910 target tokens. Scratch took 6.06 seconds with 13,524 KiB peak RSS (1,672 input tokens/s). Stock initialization took 5.90 seconds with 13,536 KiB (1,717 input tokens/s). These are developer-host training measurements. Each optimizer payload occupies 3,120,548 bytes and each model 1,040,156 bytes before cartridge conversion.

## Cartridge result

The selected student SHA-256 is `76d38491d7383cc14790b5df4720bffbcc9c0c9fd0e12c13bd9fe646abb1bcf7`. Converted master CRC is `EC4C` (`02A1` in the earlier run; the generated kernel tables in the converted banks have changed since). Both mappers passed T2 on all six observed gate/lamp histories, including legacy villages without a lamp. A seventh unknown state returns immediately to its authored fact. A pad cancellation at the final token suppresses the pending line. The test checks every ID and running CRC and watches PPU writes for the visible result. All gameplay facts remain in the village state. The 6502 buffers at most 15 characters in private RAM and compares the complete reaction against the current state before publication. A contradictory or unfinished reply yields `[NO WORD]`. The experiment uses 18 bytes of draft storage and the existing battery format.

| Controller history | Raw greedy output | Visible result | SXROM talk to visible, frames | MMC5 talk to visible, frames |
| --- | --- | --- | ---: | ---: |
| Ferry saved, dock lit | Go now. | Go now. | 8392 | 6158 |
| Seed beds saved, dock lit | Go now. | [NO WORD] | 8397 | 6161 |
| Ferry saved, lamp at beds | Too dark. | Too dark. | 8387 | 6151 |
| Seed beds saved, lamp at beds | No boat. | No boat. | 9216 | 6760 |

First diagnostic token took 3524 to 3528 SXROM frames and 2585 to 2587 MMC5 frames, with T2 passing. Across these four routes SXROM peaked at 1396 NMI cycles and MMC5 at 1377. These are measurements in the Rust NES emulator. The authored line is available immediately in quiet mode. MesenCE independently exercises stock-weight Low Water on MMC5 through live, cancellation, authored and deliberately wrong-CRC routes.

The table comes from `foundry scene-replay` on the selected checkpoint with the Wave 76 per-row kernels and the Wave 80 quantizer. Exact ROM SHA-256 for the table is `d18493867b90c618a11f27addba9a5f7d78dddc928e012e7d0beebe3eeb13fa8` on SXROM and `cb13c56f563dae78a1903f5b4409740dbca3714d337bb05ef694959f1fdb9315` on MMC5. The earlier run on ROMs `a00deacb746f6eef` and `9997bc32e502850e` produced the same raw and visible results 10341 to 11360 SXROM and 7247 to 7954 MMC5 frames after talk. Build staging checks the linked weight banks against the qualifying conversion before publishing a ROM. This caught a real assembly search-path error when stock tables were already present in the checkout.

The two normal-speed Nestopia recordings were made on the earlier SXROM `a00deacb746f6eef` and have not been rerecorded; they show the same lines, later. They start at cold boot and use the same lamp placement and inputs apart from the gate choice. The ferry route displays the accepted line. The beds route shows the native abstention while preserving the correct gate state. [Ferry route](captures/low-water-student-ferry-a00deacb746f6eefa13db58038051a75ab2eddc0439fb13511202d41be600e64.mp4) and [seed beds route](captures/low-water-student-beds-a00deacb746f6eefa13db58038051a75ab2eddc0439fb13511202d41be600e64.mp4).

## Local teacher calibration

The frozen panel used eight training-only fact combinations from Dock, Pier, Mill and Well. Each prompt requested one line of two or three simple English words with only the supplied facts. The resident Qwen4-35B-A3B BF16 teacher ran under llama.cpp build b12977-1579b0254. The chat template SHA-256 was `32f281fe8dda4d01939d4e09d77804c507b5217f341525ec1b1e495638e9c64b`. The local verification record did not identify an upstream weight revision. The published model card identifies the model and its license. [Qwen4-35B-A3B](https://huggingface.co/Qwen/Qwen4-35B-A3B)

| Arm | Attempts | Stopped replies outside the cartridge token budget | Missing reply | Admitted |
| --- | ---: | ---: | ---: | ---: |
| Greedy, temperature zero | 8 | 7 | 1 | 0 |
| Sample, temperature 0.7 | 8 | 8 | 0 | 0 |

Both arms used seed 1337, disabled reasoning and a 32-teacher-token completion limit. The sample arm used top-p 0.8, top-k 20, presence penalty 1.5 and repetition penalty 1.0. The first greedy request timed out. All fifteen completed replies failed the four-to-eight visible tok512-token check before semantic grading. The grading receipt SHA-256 was `1c21aac4bbdab7d926a637ad5eb9387d5be6bdb598cb146d3ef9da9fbf100f49`. Zero admitted rows ended the teacher experiment before scale-up. The paired scratch and warm-start experiments above used only the original controlled corpus.
