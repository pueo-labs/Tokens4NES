# TinyStories validation fixture

These are excerpts of TinyStories by Ronen Eldan and Yuanzhi Li, distributed under the [Community Data License Agreement - Sharing 1.0](https://cdla.dev/sharing-1-0/). The same terms apply to this edited fixture. [Upstream validation split](https://huggingface.co/datasets/roneneldan/TinyStories/blob/f54c09fd23315a6f9c86f9dc80f725de7d8f9c64/TinyStories-valid.txt)

The source SHA-256 is `94e431816c4cce81ff71e4408ff8d3bda9a42e8d2663986697c3954288cb38b4`. Split at the literal `<|endoftext|>`, take the first 300 records in file order and trim surrounding whitespace. For a record longer than 480 UTF-8 bytes, take its first 480 bytes and discard the last ASCII space and everything after it. Keep internal whitespace. Join records with a line feed, the delimiter and a line feed, then end the file with a line feed. The fixture hash includes these separators. The BPB denominator excludes them. The model sees BOS at the start of each story and no EOS.
