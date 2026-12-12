# Refine a model for the NES

Run `tokens4nes-cli foundry refine <corpus.jsonl> <new-directory>` from the repository root. It trains two initializations, compares the stock model and eight checkpoints using the integer decoder, and writes the selection before opening the test partition. The published study contains the frozen corpus, training protocol, optimizer checkpoints, model manifests, development comparisons and held-out report. Existing destinations are rejected.

With seed 1337 and batch 16, the two arms train for 80 updates with checkpoints at 25, 50, 75 and 80. Candidates first qualify by ending at least half of the development replies within nine outputs. Among those in the same qualification group, more exact completed replies wins, followed by lower integer bits per target token. Exact ties retain the first candidate in the recorded order. A separate deployment decision retains stock unless development exact completions improve and at least half of the replies contain four to eight visible tokens before EOS. Stopping immediately earns no credit toward that deployment condition.

## Reproduce the independent phrase panel

First generate the original 100-row cohort using the [public-data recipe](external-student.md). Fetch the next nine pages of the same revision. The examples below use curl and jq to collect the inputs. All training, filtering and evaluation use the repository's Rust CLI.

```bash
cli() { cargo run --quiet --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- "$@"; }
study=build/refinement
mkdir -p "$study"
rev=5b4cd35ab46490c1da1bd2b5a2324d6f871be180
for offset in 100 200 300 400 500 600 700 800 900; do
  curl --fail --location --dump-header "$study/$offset.headers" \
    "https://datasets-server.huggingface.co/rows?dataset=nvidia%2FNemotron-Personas-USA&config=default&split=train&offset=$offset&length=100&revision=$rev" \
    --output "$study/$offset.json" || exit 1
  tr -d '\r' < "$study/$offset.headers" | grep -iq "^x-revision: $rev$" || exit 1
done
jq -s '{rows:[.[].rows[]]}' "$study"/[1-9]00.json > "$study/pages.json"
cli foundry fresh-phrases "$study/pages.json" build/public-phrases/phrases.jsonl "$study/fresh.jsonl"
cli foundry refine "$study/fresh.jsonl" "$study/first"
cli foundry refine "$study/fresh.jsonl" "$study/second"
diff -qr "$study/first/study" "$study/second/study"
```

The nine pages contributed 3,908 plain activity phrases. A deterministic lexical pass removes previously seen first-word families and exact or near copies before training. The ordinary trainer independently checks the resulting splits. The final corpus held 232 train, 22 development and 28 test examples, with SHA-256 `0dcb6cc5dd0c919e1495abb6498168147f1bd8d71e57a9cfbb98ba0191626507`. Adapted activity phrases are from NVIDIA, CC BY 4.0. [Pinned source](https://huggingface.co/datasets/nvidia/Nemotron-Personas-USA/blob/5b4cd35ab46490c1da1bd2b5a2324d6f871be180/README.md).

## Decision

The scratch model at step 80 won the frozen development ranking. It ended 22/22 development replies and 28/28 test replies within the output budget. On the 205 held-out target positions, bits per target token fell from 10.896 for stock to 7.321 (10.864 and 7.321 with the two-rounding quantizer used before Wave 80; the selection did not change). Both models produced zero exact completions. The deployment decision retained stock.

On the [controller bench](console-bench.md), that same student returned an empty reply for the question, story and activity cue. The greeting produced “oing”. Both mappers matched the integer reference at T2. “Hello” emitted its first token after 3,015 SXROM frames and 2,215 MMC5 frames (T2 pass, Wave 80 kernels). These observations explain why a short wait and a timely EOS alone cannot qualify a creative model. [Frozen development, test and cartridge receipts](refinement-receipts.json).
