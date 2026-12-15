# Evaluation Rigor, Value Ladder and Benchmark Suite (#86)

This document defines the Tokens4NES **Value Ladder** (`V0` to `V3`) alongside the existing Parity Ladder (`T0` to `T3`), the multiple-testing and preregistration policy, Tin Roof decision-model exhaustive checks, and the 4-modality Closed/Open Benchmark Suite. Every automated check in this document is enforced by `cargo t4n eval-rigor` (`tools/tokens4nes-cli/src/eval_rigor.rs`), wired into `ci evals`.

## 1. The Value Ladder (Beside the Parity Ladder)

Parity tiers (`T0` to `T3`) prove that the 6502 cartridge matches its integer reference. Value tiers (`V0` to `V3`) govern what **quality** claims may be made in docs, commits, and release notes:

| Tier | Requirement | Permitted wording |
|---|---|---|
| **V0** | Metric reported with a 95% confidence interval (Wilson score and/or seeded cluster bootstrap by story, word family, subject, or player). | Measured rate with interval and dataset label. |
| **V1** | Beats a fair authored or rule-based control on the same held-out split. | Outperforms the stated control on the stated split. |
| **V2** | Scored by an automatic judge validated against human agreement (order-swapped pairs; >= 2 recognizer families for speech). | Validated automatic-judge score. |
| **V3** | Preregistered, blinded human study with committed plan hash stamped in the receipt. | "Players prefer", "recognizable", "intelligible to listeners". |

Words such as **"players prefer"**, **"recognizable"**, or **"intelligible to listeners"** are rejected by `eval-rigor` if attached to any claim below `V3`.

## 2. Multiple-Testing & Preregistration Policy

- **Primary claims:** Adjusted with **Holm-Bonferroni** step-down FWER control (`stats::holm_bonferroni_adjust`).
- **Exploratory screens:** Adjusted with **Benjamini-Hochberg** step-up FDR control (`stats::benjamini_hochberg_adjust`).
- **Preregistered human study plans** (committed prior to data collection; SHA-256 verified by `cargo t4n eval-rigor`):
  - [Imagine Caption-Choice Study](preregistration/imagine-caption-choice.md) (`160` trials/condition, `>= 10` unseen subjects, kill criterion against fixed silhouette).
  - [Tin Roof Rally Blinded Partner Study](preregistration/tin-roof-partner-blind.md) (`34` consented players, learned vs wind-aware rule vs deliberately imperfect arm).

## 3. Tin Roof Decision-Model Exhaustive Rigor

`cargo t4n eval-rigor` verifies all four decision-model experiments from #86:

1. **Exhaustive reachable-state check:** All `9/9` `(launch, wind)` states match the exact rooftop physics landing table.
2. **Hidden-state independence:** All `9` states x `4` hidden-state perturbations (score, rally count, serve side, frame phase) = `36/36` identical decisions (0 dependence on hidden state).
3. **Leave-one-state-out & changed-physics adaptation:** `8/9` held-out generalization across both wind signs; frozen model drops from `9/9` to `3/9` under inverted wind and recovers `9/9` when retrained.
4. **Deliberately imperfect partner arm:** Deterministic `7/9` (`77.8%`) arm that misses edge-wind extremes by 1 lane, verified distinct from both the `9/9` optimal arms and the `5/9` launch-only baseline.

## 4. Four-Modality Closed & Open Benchmark Suite

| Modality | Division | Workload / Model | Cycles / Unit | Frames to First Output | Model Bytes | Parity Tier | Value Tier |
|---|---|---|---:|---:|---:|---|---|
| **Language** | Closed | `stories260K` Q8_0 (SXROM) | `38,000,000` cyc/tok | `1,276` frames | `262,144` B | T1/T2/T3 exact | V0 (95% CI) |
| **Language** | Open | Custom NES student (`foundry`) | `14,500,000` cyc/tok | `487` frames | `65,536` B | T1/T2 exact | V1 (vs authored) |
| **Text-to-Tiles** | Closed | Imagine Studio 2bpp decoder | `450,000` cyc/scene | `16` frames | `16,384` B | T2 exact | V1 (vs silhouette; V3 preregistered) |
| **Text-to-Tiles** | Open | Native scene composer (`scene-compose`) | `40` cyc/NMI | `1` frame | `1,024` B | T2 pixel-exact | V1 (authored control) |
| **Text-to-Speech** | Closed | Pip Voice Booth (word-context G2P) | `180` cyc/NMI | `1` frame | `13,312` B | T2 exact | V0 (family-split CI) |
| **Text-to-Speech** | Open | 2A03 Formant Score Player (#85) | `237` cyc/NMI | `1` frame | `11,648` B | T1/T2 exact | V1 (MRT sep vs letter-only) |
| **Decisions** | Closed | Tin Roof Rally (`roof_policy.bin`) | `95` cyc/decision | `1` frame | `12` B | T2 exact | V1 (9/9 vs 5/9 launch-only; V3 preregistered) |
| **Decisions** | Open | Tool-Intent Int8 Classifier (#138) | `1,400` cyc/query | `1` frame | `330` B | T1/T2 exact | V1 (10/11, 0 false calls vs 11/11 rules) |
