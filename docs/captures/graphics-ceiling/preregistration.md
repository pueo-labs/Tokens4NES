# Preregistration: naming test for the E1 representation ceiling

Status: prepared, not run. No person has seen these forms. This note is committed before any data collection. A run stamps the commit hash of this file into its result file and lists any change under Deviations.

Study id: graphics-ceiling-naming-1, issue [#77](https://github.com/pueo-labs/Tokens4NES/issues/77), protocol from [the evaluation brief](../../research-briefs/evals.md).

**Question.** When an oracle encodes a held-out drawing perfectly within each candidate NES format, how often can a person name what it shows?

**Hypothesis direction** (from E1 in [the graphics brief](../../research-briefs/graphics.md)): strokes-5bit-cap64 > tiles-greedy-192 and metatiles-256 > grid32, with native-128 as the ceiling of the drawing itself.

**Stimuli.** 12 classes (9 seen in training, plus the never-trained cactus, tent and whale) x 4 held-out drawings = 48 drawings, chosen by a fixed seed in `graphics-ceiling`. Five formats: grid32, tiles-greedy-192, metatiles-256, strokes-5bit-cap64, native-128. Every picture uses the same four-grey ramp and frame, with no format label.

**Blinding and counterbalancing.** Five forms (A to E). Drawing d appears in format (d + form) mod 5, so each form shows every drawing once, and each format about 9 or 10 times. Item order within a form is shuffled with a fixed seed. A rater sees one form only. The answer key is [key/key.json](key/key.json) and stays with the experimenter.

**Procedure.** Part 1, free naming: the rater sees the three picture pages of one form and writes a name for each item number on a blank numbered list, which is collected. Part 2, four-alternative caption choice: the rater gets the caption table for that form from [forms.md](forms.md) and circles one caption per item. Distractors are three other classes from the same 12, so every caption is also a correct answer elsewhere. Pages are shown on the same display at the same size (each picture at 256 x 256 screen pixels, two screen pixels per NES pixel).

**Primary outcome (exactly one).** Four-alternative caption accuracy per format, pooled over drawings and raters.

**Primary comparisons.** Paired by drawing, each format minus grid32: strokes-5bit-cap64, tiles-greedy-192 and metatiles-256 (three comparisons, Holm corrected, alpha 0.05). native-128 is reported as the ceiling, not tested.

**Unit of analysis and resampling.** Rater-clustered bootstrap, 10,000 resamples, percentile 95% interval, resampling raters and then drawings within the rater's form.

**Sample size.** From the evaluation brief, four-way identification against chance 0.25 needs about 71 trials to detect 0.40 and about 160 to detect 0.35, at alpha 0.05 and power 0.80. Each rater gives about 9.6 trials per format. With a design effect of 1 + (9.6 - 1) x 0.1 = 1.86 for an assumed rater ICC of 0.1, 35 raters (7 per form) give about 336 trials per format, about 180 effective, which covers the 0.35 case. Minimum 20 raters (4 per form, about 103 effective trials per format), which covers only the 0.40 case. Stop at 35 complete forms. No interim looks.

**Exclusions (decided now).** A rater who leaves more than 4 caption items blank, or who has seen any of these pages before, is excluded as a whole. Free-naming answers are scored by two people blind to format, against the class name and its listed synonyms, written down before scoring starts.

**Kill criterion.** From the brief: if metatiles-256 is not named better than grid32, drop metatiles as the object body and use stroke programs for all objects. If strokes-5bit-cap64 is not named better than grid32, the automatic proxies in [the results](../../graphics-ceiling.md) did not predict people, and E2 must not choose a format from proxies alone.

**Secondary and exploratory (labeled as such).** Free-naming accuracy; seen versus unseen classes; per-class accuracy; agreement between the automatic proxies and human accuracy across formats.

**Data handling and consent.** Paper or offline display only, no telemetry, no names stored. Each rater gives verbal consent and the setup (display, viewing distance) is recorded.

## Deviations

None yet.
