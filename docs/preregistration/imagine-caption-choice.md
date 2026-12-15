# Preregistration: Imagine Caption-Choice Human Study (#86)

- **Status:** Committed pre-data plan. Stamp the git commit SHA of this file into any future study receipt.
- **Privacy and spend:** Offline, consented human participants only. Zero telemetry or network calls. Any paid crowdsourcing requires explicit owner approval before recruiting.

## Primary Endpoint

Four-alternative forced-choice (4-AFC) caption identification accuracy on rendered native NES screens (256x240, upscaled 4x nearest-neighbor, no text labels shown during trials) for **unseen subjects** (subjects held out from training, minimum 10 distinct unseen subjects).

- **Primary comparison:** Learned Imagine cartridge decoder vs fixed-silhouette control on the same unseen subject prompts.
- **Kill criterion:** If the learned decoder does not beat the fixed-silhouette control on unseen subjects at alpha = 0.05 (two-sided, cluster-bootstrapped by participant and subject), stop calling the system text-to-graphics on unseen prompts.

## Controls

1. **Fixed silhouette control:** Same frame, palette budget, and UI chrome with a generic silhouette placeholder.
2. **Seen-subject sanity anchor:** 20% embedded trials from seen training subjects to verify listener/viewer attention (analyzed separately, never pooled into the unseen-subject primary endpoint).

## Sample Size

- Target: **160 trials per condition** (320 primary unseen-subject trials total across >= 16 participants, 20 trials per participant, balanced across >= 10 unseen subjects).
- Powered at >= 80% to detect a 15-percentage-point gain over a 25% chance / silhouette baseline (alpha = 0.05).

## Blinding

- Condition labels are replaced with opaque session codes (`A`, `B`).
- Pair and stimulus presentation order are randomized and counterbalanced across participants; no participant sees the same prompt twice across conditions.
- No captions, prompt text, or model names are shown during judgment.

## Stopping Rule

- Fixed sample size (160 trials per condition). No early stopping for significance. Only stop early if a data-integrity defect (corrupt image render or broken response logging) is discovered, in which case the defective batch is discarded and logged.

## Multiple Testing

- Primary endpoint uses **Holm-Bonferroni** family-wise error control (alpha = 0.05) across any co-primary contrasts.
- Secondary per-subject breakdowns and latency diagnostics use **Benjamini-Hochberg** FDR control (q = 0.05) and are labeled exploratory.
