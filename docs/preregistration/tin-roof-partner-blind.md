# Preregistration: Tin Roof Rally Blinded Partner Study (#86)

- **Status:** Committed pre-data plan. Stamp the git commit SHA of this file into any future study receipt.
- **Privacy and spend:** Offline, consented playtest sessions only. Zero telemetry or phone-home code. No paid recruiting without explicit owner approval.

## Primary Endpoint

Paired blinded player preference and perceived-partner-believability rating across three Tin Roof Rally partner arms played on identical wind-sequence seeds:

1. **Learned partner** (`roof_policy.bin`, 12-byte int8 ordinal classifier trained on rooftop shuttle physics).
2. **Wind-aware rule partner** (exact analytic landing rule `clamp(launch + dir * (wind - 1), 0, 2)`).
3. **Deliberately imperfect partner** (deterministic 80%-optimal arm that misreads edge-wind rallies by 1 lane to test believability vs optimality).

## Controls

- **Launch-only baseline** (ignores wind, 5/9 landing accuracy) verified offline as the non-adaptive reference.
- **Changed-physics verification** (wind direction inverted, `-1`): verifies the frozen learned partner drops to 3/9 while retrained recovers 9/9.
- **Hidden-state independence:** Exhaustive check across all 9 `(launch, wind)` states x 4 hidden-state perturbations (score, rally count, serve side, frame phase) verified before human playtesting.

## Sample Size

- Target: **34 consented players**, each playing all three blinded partner arms (6 rallies per arm, balanced Latin-square order).
- Powered at >= 80% to detect a medium paired preference shift (Cohen's d >= 0.50, alpha = 0.05).

## Blinding

- Partner arms are labeled only `Partner 1`, `Partner 2`, `Partner 3` in the session UI.
- Presentation order is counterbalanced via a 3x3 Latin square across participants.
- Facilitators do not reveal which arm is learned vs rule-based vs intentionally imperfect until all ratings are recorded.

## Stopping Rule

- Fixed sample size (`N = 34` completed sessions). Incomplete sessions due to hardware/emulator interruption are logged and excluded prior to unblinding.

## Multiple Testing

- Primary pairwise contrasts (Learned vs Wind-Aware Rule; Learned vs Deliberately Imperfect) use **Holm-Bonferroni** FWER adjustment (alpha = 0.05).
- Secondary per-rally error and reaction-time screens use **Benjamini-Hochberg** FDR adjustment (q = 0.05).
