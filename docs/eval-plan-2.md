# Evaluation plan 2. New nouns and separated spelling families

Commit this plan before fetching the new drawings or scoring either comparison. These are offline host comparisons. Neither study uses people or measures intelligibility, recognition or enjoyment.

## Pictures

Freeze the original 132,612-byte Imagine decoder with SHA-256 `3824b3ce7827e5799504553c3ca92eda04fe94a32b0de6aead3be01cfeaec209`. Use the same ink threshold, reference raster, fixed training silhouette and style zero as [the baseline](imagine.md). Type each noun on the cartridge and compare the tile and color result with the host. Any parity failure invalidates the run.

Use twelve additional [Quick Draw](https://github.com/googlecreativelab/quickdraw-dataset) nouns absent from all original subjects. They are ant, axe, bridge, bus, castle, clock, dolphin, elephant, ladder, pencil, snake and train. Freeze the object generations and hashes before grading. Score rows 56 through 63 of each bitmap prefix. Never use any drawing from these subjects in fitting, model selection or building the control. No replacements. Publish the output for every noun.

## Speech

Refit the original context table and letter fallback from scratch on the pinned CMUdict source. Group eligible spellings with dictionary-attested stems for common inflections. Join plural, past, comparative and progressive forms to their base, including silent e, doubled consonants and changes from y to i. Treat this as a spelling rule. It can miss irregular relatives or group unrelated words.

Use the lexicographically smallest member as each connected group's key. Reserve groups with FNV-1a32 of the key modulo 10 equal to zero. Additionally exclude every legacy test word from fitting. Report all exclusions. Both new tables see the same remaining entries. Never deploy either table or compare its absolute error to the old split as if the cases were identical.

## Decision rule

The two primary questions are whether the decoder more often beats the fixed silhouette on mean intersection over union per noun, and whether the context table more often makes fewer phone edits per spelling family than the letter control. Use a one-sided [exact binomial sign test](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/binom.test.html) against 0.5 for each, omitting ties and assigning p = 1 for all ties. Apply [Holm correction](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/p.adjust.html) across both at 0.05. No further screens. Record wins, losses, ties and adjusted probabilities, including negative results.

Report paired changes with 95% percentile intervals over subjects or spelling families using 10,000 draws and seed 0x7433. Aggregate phone edits per reference phone. The sign test weights groups equally and asks a different question from the pooled difference. These are selected categories and one dictionary, so conclusions apply to this panel only. Retire the panel as independent evidence for any subsequent tuning.
