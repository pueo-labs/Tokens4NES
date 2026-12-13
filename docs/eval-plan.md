# Evaluation plan 1. Protect the test sets and quantify uncertainty

This plan covers the next replay of existing benchmarks. Their historical scores are public. These are descriptive replications. No result here counts as a new blind comparison or evidence of player preference.

## Freeze before replay

Use the checked-in 300 validation excerpts as the language estimate, the eight short passages as a smoke test and the five T3 prompts as a regression gate. Pin the Low Water pilot and full scene families, Idea Forge setting and verb pairs, CMUdict source and fold, and Quick Draw subject list and row ranges. Do not train on any test example or select a checkpoint by its test score. Reject a changed source or split. Keep the existing models, tokenizer, rounding and controls unchanged.

## Outcomes and analysis

For language, estimate agreement with the float reference at ranks one and five, mean forward KL in nats per position, and bits per UTF-8 byte. Resample complete passages with replacement, preserving all positions within each passage. Recompute ratios from pooled numerators and denominators. Use 10,000 percentile draws, seed 0x7433, and 95% intervals. Report the same two context policies on the 300 stories. Label small-sample results as diagnostics.

For speech, resample whole word families together for the context table and the letter control. Report exact word rate, phone edit rate and paired differences. The historical word split can share relatives across folds. Report that limitation and retain the old split as a baseline only. For pictures, keep development drawings 48 through 55 apart from test drawings 56 through 63. Hold out cactus, tent and whale entirely from fitting. Report uncertainty over subjects. Three unseen subjects cannot support a population claim.

## Rules for further comparisons

Freeze a new plan before changing the split, model, endpoints or selection rule. Use independent prompts from at least 100 prompt families for a sampler comparison. Apply Holm correction within the declared primary family at 0.05 and Benjamini-Hochberg at 0.05 for exploratory screens. Report every candidate and failed attempt. No hypothesis tests are planned for this replication.

Human studies require separate consent and a blinded design. Keep records offline. Do not infer enjoyment, intelligibility or recognizability from a replay, text overlap, phone error or pixel overlap.
