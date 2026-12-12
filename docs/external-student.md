# Build a NES student from public text

This experiment trains a short activity-phrase completer with the cartridge's 260,032-parameter transformer, tok512 keyboard and integer inference kernels. It uses the public NVIDIA Nemotron-Personas-USA dataset on Hugging Face. Only the hobbies list is projected. The corpus contains no profile text or demographic columns. The projection lowercases plain ASCII phrases, removes repeats, and capitalizes the first letter of the prompt to match the controller keyboard. Source text is adapted under CC BY 4.0. [NVIDIA dataset card at the tested revision](https://huggingface.co/datasets/nvidia/Nemotron-Personas-USA/blob/5b4cd35ab46490c1da1bd2b5a2324d6f871be180/README.md) and [license](https://creativecommons.org/licenses/by/4.0/).

## Run the experiment

Start in the repository root with the stock checkpoint and tokenizer from the README. The first command that uses curl downloads a single 100-row viewer page. Training, conversion, scoring and cartridge inference run locally. Use a fresh output directory.

```bash
cli() { cargo run --quiet --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- "$@"; }
study=build/public-phrases
mkdir -p "$study"
rev=5b4cd35ab46490c1da1bd2b5a2324d6f871be180
curl --fail --location --dump-header "$study/headers" \
  "https://datasets-server.huggingface.co/rows?dataset=nvidia%2FNemotron-Personas-USA&config=default&split=train&offset=0&length=100&revision=$rev" \
  --output "$study/page.json"
tr -d '\r' < "$study/headers" | grep -iq "^x-revision: $rev$" || exit 1
cli foundry phrase-corpus "$study/page.json" "$study/phrases.jsonl" --nvidia-activities
echo "cac633908662bb8932d257bfc167b163b269d4ed3c7b77e61f127fbf5776ddd3  $study/phrases.jsonl" | sha256sum -c - || exit 1
cli foundry train --corpus "$study/phrases.jsonl" --out "$study/warm" \
  --warm-start models/stories260K.bin --seed 1337 --updates 80 --batch 16
cli foundry train --corpus "$study/phrases.jsonl" --out "$study/scratch" \
  --seed 1337 --updates 80 --batch 16
for arm in warm scratch; do
  for update in 000025 000050 000075 000080; do
    step="$study/$arm/step-$update"
    cli foundry phrase-eval "$study/phrases.jsonl" "$step/student.bin" \
      "$step/manifest.json" models/tok512.bin dev || exit 1
  done
done
step="$study/warm/step-000080"
cli foundry phrase-eval "$study/phrases.jsonl" "$step/student.bin" \
  "$step/manifest.json" models/tok512.bin test
cli foundry scene-replay "$step"
cli build --target stock-sxrom --model "$step/student.bin" \
  --student-manifest "$step/manifest.json" --tokenizer models/tok512.bin \
  --out-dir "$study/terminal"
```

To use your own text, pass a file with one phrase per line to `foundry phrase-corpus` and omit `--nvidia-activities`. The importer chooses the first word boundary that leaves a typeable prompt of at most 15 characters and eight tokens including BOS, plus four to eight visible completion tokens. Each family groups expressions with the same first word. A hash of that word determines its split. The trainer's cross-split overlap checks apply before the output is published. Existing output files are preserved.

## Results

The projection produced 413 phrases and 346 unique strings. The cartridge envelope admitted 85 training, 11 development and 10 test examples. The projection SHA-256 was `fcf8c1a41a6a262bba322146d3e0afc73f7aebf5334cf475223702784065f664`. Both students used seed 1337 and the same 80 batches of 16. The frozen rule selected the checkpoint with the lowest development bits per target token including EOS, with the earlier step winning a tie.

| Initialization | Dev bits at 25 / 50 / 75 / 80 updates | Selected | Test bits per target token | Exact including EOS | EOS within nine outputs |
| --- | --- | ---: | ---: | ---: | ---: |
| Published stock | Untrained baseline | 0 | 11.031 | 0/10 | 0/10 |
| From scratch | 8.032 / 7.599 / 7.471 / 7.461 | 80 | 7.315 | 0/10 | 10/10 |
| From stock | 8.318 / 7.350 / 6.992 / 6.971 | 80 | 5.568 | 0/10 | 0/10 |

All three rows used the same 67 held-out target positions and NES integer evaluator, with the Wave 80 single-rounding activation quantizer (before it: stock 10.792, scratch 8.030 / 7.599 / 7.471 / 7.463 and test 7.315, warm 8.346 / 7.218 / 7.089 / 6.972 and test 5.459; same selections, exact lines and EOS counts). The commonest training suffix also matched 0/10. The warm student assigned more probability to the held-out text but failed to stop in budget. These results support keeping stock as the default. The scratch and warm model SHA-256 values are `ae80e954fff132c00a70c9042ac9838b91540f01f552c550a03439cfcf3be990` and `baed6c7fb4d23d7f59257a902ce7956ef2d69ce147b4d9e59bd2be1256037d0a`. A different task with a structured state and an exact visible answer has a separate [Low Water student experiment](nes-student.md).
