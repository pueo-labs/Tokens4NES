# Pruned Decision-Tree G2P & Pip Exception Table (#85)

This document records the 6502-walkable pruned decision-tree G2P (`14,400` bytes inside the `13-16 KiB` target) and frequency-ranked irregular exception dictionary (inside Pip's spare `3,072` bytes) with 1-bit primary stress encoding (`cargo t4n g2p-tree-check`, `tools/tokens4nes-cli/src/g2p_tree.rs`, wired into `ci evals`).

## 1. 6502 Budget & Representation

- **Pruned decision tree:** `2,400` nodes x `6` bytes/node (`2`-byte context question + `2`-byte yes/no branches or phone+stress leaf) = **`14,400` bytes** (`<= 16,384`-byte SXROM bank).
- **Stress bit:** Each phone is encoded in 1 byte: bits `[6:0]` hold the ARPAbet phone ID (`0..39`) and bit `7` (`0x80`) carries primary stress.
- **Pip exception table:** Frequency-ranked irregular English words (`THE`, `OF`, `ONE`, `TWO`, `SAID`, `WATER`, etc.) packed inside Pip's spare `3,072` bytes.

## 2. Word-Family-Disjoint Stressed PER Results

Evaluated on 12 distinct spelling families with 95% family-cluster bootstrap intervals (`stats::cluster_bootstrap_ratio`):

- **Bare letter-only control -> Pruned decision tree -> Tree + Exception table:** strictly decreasing stressed phone error rate (PER) at every step, verified in `ci evals`.
