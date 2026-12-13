# TinyStories validation fixture

These are excerpts of TinyStories by Ronen Eldan and Yuanzhi Li, distributed under the [Community Data License Agreement - Sharing 1.0](https://cdla.dev/sharing-1-0/). The same terms apply to this edited fixture. [Upstream validation split](https://huggingface.co/datasets/roneneldan/TinyStories/blob/f54c09fd23315a6f9c86f9dc80f725de7d8f9c64/TinyStories-valid.txt)

The source SHA-256 is `94e431816c4cce81ff71e4408ff8d3bda9a42e8d2663986697c3954288cb38b4`. Split at the literal `<|endoftext|>`, take the first 300 records in file order and trim surrounding whitespace. For a record longer than 480 UTF-8 bytes, take its first 480 bytes and discard the last ASCII space and everything after it. Keep internal whitespace. Join records with a line feed, the delimiter and a line feed, then end the file with a line feed. The fixture hash includes these separators. The BPB denominator excludes them. The model sees BOS at the start of each story and no EOS.

## Training exclusions

Run `cargo t4n eval-registry` to inspect the [registry](registry.json).
[The guard](../../tools/tokens4nes-cli/src/holdout.rs) checks the compiled
source pins. External inputs are checked when the corresponding tool loads
them. The [evaluation plan](../../docs/eval-plan.md) identifies the claims
covered by this replay.

- The eight [smoke passages](short-passages.txt) and the [300 excerpts](tinystories-validation.txt) are reserved. The text guard compares hashes and contiguous runs of twelve lowercased alphanumeric words, ignoring punctuation and spacing. It checks both sides of the prompt boundary together. This catches intact passages inside shuffled material. Short fragments and paraphrases can escape, and a common phrase can match by coincidence.
- Mixed Low Water and Idea Forge corpora include explicit test rows for scoring. Changing a protected prompt to train or development, even under a new family name, fails intake. The existing family and trigram checks still apply. User-supplied phrase sets have their own corpus hashes and split labels.
- Each Quick Draw source is a pinned prefix of 64 drawings per subject. Rows 0 through 47 can train, 48 through 55 select, and 56 through 63 score. Three subjects stay out of training and selection. The bitmap panel digest covers the eight test images per subject in source order, with 784 raw bytes per drawing. Stroke pins cover the companion representation study.
- The speech digest covers the eligible test words in dictionary order. Each entry is a one-byte length, lowercase word, one-byte phone count and stress-free phone IDs. The source digest covers the whole dictionary.
- The tile study records the three test streams in nametable order, 960 patterns of 16 bytes each. Training also rejects a renamed copy of any test stream.

The registry covers the fixed learning datasets. The five T3 gate prompts, controller scripts and synthetic physics states are regression cases. A checkpoint hash cannot establish what a third party trained on. Intake receipts stay local and contain identities, with no external reporting.
