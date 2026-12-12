# Research briefs

These briefs ground the platform's next waves in published work. Each one reviews the literature with links to the sources that were read, works out byte and cycle budgets against the console (labeled as estimates with their arithmetic), and proposes a ranked program of falsifiable experiments with controls and the result that would stop the idea. They are plans, not results. A claim moves into the main docs only after its experiment runs and its receipt is committed.

| Brief | Core thesis | First experiment | Plan |
| --- | --- | --- | --- |
| [Text to console graphics](graphics.md) | Predict native choices (scene plan, exemplars, stroke programs, metatiles on the attribute grid), not pixel brightness. | Encode held-out drawings perfectly in each candidate format and ask whether people can name them. | [#77](https://github.com/pueo-labs/Tokens4NES/issues/77) |
| [Console-native language models](language.md) | Design against a measured cycle budget: fewer heads, a shared key and value head, a font-native vocabulary and seconds per line, not parameters. | Fit a per-operation cycle model in the Rust emulator that predicts unseen geometries within 10%. | [#78](https://github.com/pueo-labs/Tokens4NES/issues/78) |
| [Text to speech on the APU](speech.md) | Play a formant score on the pulse, triangle and noise channels instead of streaming a waveform, and fix pronunciation first. | Fit APU control sequences to natural recordings and test intelligibility with a closed rhyme test. | [#85](https://github.com/pueo-labs/Tokens4NES/issues/85) |
| [Evaluation and decision models](evals.md) | Add a value ladder beside the parity ladder, with confidence intervals, preregistered blinded human tests and authored controls. | A blinded caption-choice test of Imagine against the fixed silhouette, and a blinded Tin Roof playtest against a wind-aware rule. | [#86](https://github.com/pueo-labs/Tokens4NES/issues/86) |

The owner's later decisions take precedence over any brief: fast graphics is the best picture in about 10 seconds and quality graphics the best in about 5 minutes, every generation runs as an on-console agent loop with tools and critics, and a wait companion acts out its real steps ([#81](https://github.com/pueo-labs/Tokens4NES/issues/81)).

Results so far:

- Graphics E1, the representation ceiling with oracle encoding, has run on automatic proxies. Its human naming test is prepared but not run. [Results and limitations](../graphics-ceiling.md).
- Graphics E2, a native 6502 stroke-program rasterizer, reaches kernel-level pixel parity on every held-out drawing on both mappers, with measured draw and upload time. [Stroke rasterizer timing](../stroke-raster.md).
- Language E1, the per-routine cycle cost model, meets its 10% held-out target for matvec and whole-token cycles on the stock shapes, but not for attention at short contexts or for small synthetic shapes. [Cycle cost model](../cost-model.md).
- Evals: every fidelity figure now carries an interval and a note on which figure to cite, and a stage ablation explains the 300-story top-1 and KL gap. [Harness and evals](../harness-and-evals.md#where-the-300-story-gap-comes-from).
