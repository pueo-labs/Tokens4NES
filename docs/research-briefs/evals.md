# Evaluation methodology and decision models for Tokens4NES

> **Status:** brief written before Waves 76 and 80, kept as the plan of record. Current cycle and fidelity figures are in the [cycle cost model](../cost-model.md), [harness and evals](../harness-and-evals.md) and [math.md](../math.md); results so far are listed in the [briefs index](README.md).

Research brief, December 2026. Scope: how to evaluate language, graphics, speech and decision models that run on an unmodified NES, and how to design and judge small decision policies such as the Tin Roof Rally partner.

## 1. Thesis in plain language

Tokens4NES already proves one thing very well: the 6502 computes exactly what the host reference computes. The parity ladder (T0 to T2), the second emulator and the negative controls answer "is the cartridge doing the math right?" with a rigor few ML projects reach.

It does not yet answer the two questions a reference platform must answer next:

1. **Is the model any good at its job, measured with uncertainty?** Most quality numbers are point estimates on small, fixed sets (for example T3 top-1 is 232 of 240 positions from five prompts). Several comparisons are run without confidence intervals, power analysis or a correction for many comparisons, and at least one headline graphics result shows the model losing to a trivial control.
2. **Does the model add value for a person compared with an authored control?** Fresh-player understanding and preference are listed as open across many docs. A human study is the only way to close them, and the literature is clear about how to run one cheaply and credibly: paired forced-choice judgments, blinded crossover playtests, a written plan committed before data, and agreement statistics on the raters.

The recommendation is to add a second ladder beside the parity ladder: a **value ladder** (V0 automatic metric with intervals, V1 automatic metric beats a strong authored control, V2 calibrated automatic judge, V3 preregistered blinded human test beats the control). Every quality claim would carry its value tier the way every speed number carries its parity tier. For decision models, the 12-byte rally policy is small enough to verify exhaustively, which makes it a natural testbed for "certified" game AI and for the harder question of whether learning beats a hand rule that players prefer.

## 2. Literature review by theme

Each claim below comes from a source I opened. Where only metadata was readable, the citation says so.

### 2.1 Statistical rigor for small generative models

- **Significance testing is often ignored or misused.** Dror, Baumer, Shlomov and Reichart (ACL 2018) surveyed ACL and TACL 2017 papers and propose a protocol for choosing a significance test by task, setup and metric. [ACL Anthology P18-1128](https://aclanthology.org/P18-1128/)
- **Paired bootstrap resampling.** Koehn (EMNLP 2004) is the standard reference for bootstrap significance tests in MT evaluation; the Anthology page confirmed author, venue and year. [ACL Anthology W04-3250](https://aclanthology.org/W04-3250/)
- **Power.** Card, Henderson, Khandelwal, Jia, Mahowald and Jurafsky (EMNLP 2020) find underpowered experiments common in NLP, that typical human rating designs are underpowered for the small differences usually studied, and that a 2,000-sentence MT test set has about 75% power to detect a 1 BLEU difference. [ACL Anthology 2020.emnlp-main.745](https://aclanthology.org/2020.emnlp-main.745/)
- **Report the search, not just the winner.** Dodge, Gururangan, Card, Schwartz and Smith (arXiv 2019) show published conclusions that flip with more or less tuning compute and recommend reporting expected validation performance as a function of budget. [arXiv 1909.03004](https://arxiv.org/abs/1909.03004)
- **Reproducibility checklists.** Pineau et al. (arXiv 2020, to appear in JMLR) describe the NeurIPS 2019 code policy, reproducibility challenge and checklist. [arXiv 2003.12206](https://arxiv.org/abs/2003.12206)
- **Multiple comparisons.** Benjamini and Hochberg (JRSS B, 1995) introduced false discovery rate control; I read Benjamini's 2010 retrospective in JRSS B, which gives the citation and the history, including the link to Bonferroni and Holm procedures. [Benjamini 2010 PDF](https://www.stat.cmu.edu/~ryantibs/journalclub/benjamini_2010.pdf)
- **Preregistration.** Nosek, Ebersole, DeHaven and Mellor (PNAS 2018) argue that confusing postdiction with prediction undermines credibility and that fixing questions and analysis plans before seeing outcomes is the remedy, with strategies for cases where data already exist. Abstract read via Europe PMC. [Europe PMC record](https://www.ebi.ac.uk/europepmc/webservices/rest/search?query=DOI:10.1073/pnas.1708274114&resultType=core&format=json)
- **Bits per byte.** The Pile paper (Gao et al., arXiv 2020) prefers bits per UTF-8 byte over perplexity because it is invariant to tokenization, and gives BPB = (L_T / L_B) * loss / ln 2. Tokens4NES already reports BPB, which is the right primary metric when comparing students with different tokenizers. [arXiv 2101.00027](https://arxiv.org/abs/2101.00027)
- **Contamination.** Golchin and Surdeanu (ICLR 2024) detect test-set contamination by prompting a model to complete a partial reference instance and measuring near-exact matches, reaching 92% to 100% agreement with human experts on seven datasets. For tiny models trained on known corpora, a direct n-gram overlap audit of training text against evaluation text is cheaper and stronger, but the paper is a reminder that a held-out claim needs a test. [arXiv 2308.08493](https://arxiv.org/abs/2308.08493)
- **Small models and judges.** Eldan and Li (arXiv 2023) introduced TinyStories, the corpus behind stories260K, and graded small-model stories with GPT-4 on grammar, creativity and consistency. That is precedent for a judge, and also a warning, since the judge itself was not validated against humans in the abstract. [arXiv 2305.07759](https://arxiv.org/abs/2305.07759)

### 2.2 Human evaluation

- **Pairwise preference and Bradley-Terry.** Chiang et al. (arXiv 2024, Chatbot Arena) rank models with a Bradley-Terry model instead of Elo because BT coefficients support statistical estimation; they compare pivot bootstrap and sandwich standard errors, use active sampling (about 4,400 versus 6,800 samples to a target precision in their replay), and report crowd-to-expert agreement of 72.8% to 83.1% against expert-to-expert agreement of 79.4% to 89.8%. [arXiv 2403.04132 (HTML)](https://arxiv.org/html/2403.04132)
- **Elo is volatile.** Boubdir, Kim, Ermis, Hooker and Fadaee (GEM workshop at EMNLP 2023) find Elo rankings do not always satisfy reliability and transitivity and depend on hyperparameters. [arXiv 2311.17295](https://arxiv.org/abs/2311.17295)
- **Humans are not gold by default.** Clark et al. (arXiv 2021) found untrained evaluators distinguished GPT-3 text from human text at chance, rising only to 55% with training. Free-form "is this good?" ratings from untrained raters are weak evidence; forced choices against a defined control are stronger. [arXiv 2107.00061](https://arxiv.org/abs/2107.00061)
- **Text-to-image human evaluation.** Otani et al. (CVPR 2023) surveyed 37 text-to-image papers, found many rely only on automatic metrics or poorly described human studies, and propose a standardized protocol; their pilot found automatic measures such as FID incompatible with human perception. [arXiv 2304.01816](https://arxiv.org/abs/2304.01816)
- **Audio listening tests.** ITU-R BS.1534-3 (2015) is the method for subjective assessment of intermediate-quality audio, the MUSHRA family; ITU-T P.800 (1996) covers subjective transmission quality, the origin of MOS. I could read only titles and dates on the ITU pages. [BS.1534](https://www.itu.int/rec/R-REC-BS.1534), [P.800](https://www.itu.int/rec/T-REC-P.800)
- **MOS pitfalls.** Rosenberg and Ramabhadran (Interspeech 2017), across 46 legacy listening tests, found the mean gap between the highest and lowest scoring rater exceeds 2 MOS points on a 5-point scale, that the synthesized text also biases scores, and recommend non-parametric tests after adjusting for those effects. [ISCA archive](https://www.isca-archive.org/interspeech_2017/rosenberg17_interspeech.html) Kirkland et al. (SSW 2023) found most TTS papers do not report scale labels, increments or instructions, and that changing increments and instructions changed MOS on identical stimuli. [ISCA archive](https://www.isca-archive.org/ssw_2023/kirkland23_ssw.html)
- **Inter-rater reliability.** Hayes and Krippendorff (Communication Methods and Measures, 2007) recommend Krippendorff's alpha because it handles any number of raters, any scale and missing data; their worked example uses a minimum acceptable alpha of 0.800. [Author PDF](https://www.asc.upenn.edu/sites/default/files/2021-03/Answering%20the%20Call%20for%20a%20Standard%20Reliability%20Measure%20for%20Coding%20Data.pdf)
- **Games user research.** *Games User Research*, edited by Drachen, Mirza-Babaei and Nacke (Oxford University Press, 2018), has chapters on the think-aloud protocol, RITE, surveys and game analytics. [Publisher listing](https://www.schweitzer-online.de/en/buch/Drachen/Games-User-Research/9780198794844/A42325412/) The Player Experience Inventory (Vanden Abeele, Spiel, Nacke, Johnson and Gerling, IJHCS 135, 2020) was built with 64 GUR experts and validated over five studies with 529 participants, measuring functional consequences (such as ease of control, audiovisual appeal) and psychosocial consequences (such as mastery, immersion). [Preprint PDF](https://lirias.kuleuven.be/retrieve/580761)
- **Small qualitative samples.** Nielsen (NN/g, 2000) argues five users find most usability problems under the model N(1 - (1 - L)^n) with L = 31%, and that three small iterative tests beat one large one; the same article points to about 20 users for quantitative studies. This applies to finding problems, not to estimating preference. [NN/g](https://www.nngroup.com/articles/why-you-only-need-to-test-with-5-users/)

### 2.3 Automatic judges and their failure modes

- **LLM as judge.** Zheng et al. (NeurIPS 2023 Datasets and Benchmarks) name position, verbosity and self-enhancement bias and limited reasoning, and report strong judges reach over 80% agreement with human preferences, similar to human-human agreement. [arXiv 2306.05685](https://arxiv.org/abs/2306.05685) Wang et al. (arXiv 2023) show the judged winner can flip with response order (Vicuna-13B beat ChatGPT on 66 of 80 queries with ChatGPT as judge) and propose balanced position calibration and human-in-the-loop escalation. [arXiv 2305.17926](https://arxiv.org/abs/2305.17926)
- **CLIPScore.** Hessel et al. (EMNLP 2021) show reference-free CLIPScore correlates with human caption judgments better than CIDEr and SPICE, but is weaker where richer context matters. [arXiv 2104.08718](https://arxiv.org/abs/2104.08718)
- **VQA-based alignment.** TIFA (Hu et al., ICCV 2023) generates questions from the prompt and checks them with a VQA model; models do well on color and material but poorly on counting, spatial relations and composition. [arXiv 2303.11897](https://arxiv.org/abs/2303.11897) VQAScore (Lin et al., arXiv 2024) uses the probability of "Yes" from a VQA model and documents that CLIP behaves like a bag of words on compositional prompts (it confuses role-reversed prompts). [arXiv 2404.01291](https://arxiv.org/abs/2404.01291) Both were built for photographs and modern generators; on 32x32 two-bit NES drawings they are out of distribution and must be calibrated against humans before use.
- **ASR as an intelligibility judge.** Taylor and Richmond (Interspeech 2021) re-scored Blizzard Challenge intelligibility with an open Transformer ASR and found its error rates more consistent than the challenge's volunteer and mostly non-native listeners and its system groupings similar to paid lab listeners, with p-values stabilizing at roughly 400 to 800 stimuli. [ISCA archive](https://www.isca-archive.org/interspeech_2021/taylor21_interspeech.html) Yu and Kang (ICML 2026 audio workshop) show ASR-judged TTS rankings shift with the ASR family (Whisper, wav2vec 2.0, HuBERT) and recommend triangulating across families. [arXiv 2607.08256](https://arxiv.org/abs/2607.08256) Whisper (Radford et al., arXiv 2022) is the obvious off-the-shelf judge, trained on 680,000 hours of web audio; square-wave APU speech is far from that distribution. [arXiv 2212.04356](https://arxiv.org/abs/2212.04356)

### 2.4 Tiny decision models for games

- **Imitation and compounding error.** Ross, Gordon and Bagnell (AISTATS 2011, DAgger) show that when a learner's predictions affect future observations, i.i.d. supervised training performs poorly, and give a no-regret iterative fix. Relevant once a partner policy influences which states the rally visits. [arXiv 1011.0686](https://arxiv.org/abs/1011.0686)
- **Distillation.** Rusu et al. (arXiv 2015, ICLR 2016 submission) distill Atari DQN policies into much smaller networks at expert level. [arXiv 1511.06295](https://arxiv.org/abs/1511.06295)
- **Verifiable policies.** Bastani, Pu and Solar-Lezama (arXiv 2018, VIPER) extract decision trees from a DNN oracle and its Q-function and verify robustness, "never loses" (toy Pong) and stability (cart-pole), with trees matching the DNN's performance. [arXiv 1805.08328](https://arxiv.org/abs/1805.08328) The rally policy is already smaller than any VIPER tree: its whole input space can be enumerated, so verification is exhaustive rather than symbolic.
- **Believable rather than optimal.** Hingston's BotPrize (IEEE CIG 2010 redesign paper) frames game-bot quality as a Turing-style humanness judgment rather than winning. [ECU record](https://ro.ecu.edu.au/ecuworks/6338) Yannakakis and Togelius, *Artificial Intelligence and Games* (Springer, first edition 2018, second 2025), organize the field into playing, generating and modeling players. [gameaibook.org](https://gameaibook.org/)
- **Dynamic difficulty.** Hunicke and Chapman (Northwestern paper on the Hamlet system, PDF on the author's page, undated in the file) frame DDA as avoiding both boredom and frustration and planned to judge success by whether adjusted play kept players equally engaged while keeping them alive longer. [PDF](https://users.cs.northwestern.edu/~hunicke/pubs/Hamlet.pdf) Demediuk, Tamassia, Li and Raffe (ACM, 2019) ran a player study of three MCTS DDA agents measuring enjoyment, perceived realism and perceived difficulty under different target win/loss ratios; the abstract page did not give the numbers. [UTS record](https://opus.lib.uts.edu.au/handle/10453/134533)
- **Synthetic playtesters.** Holmgård, Green, Liapis and Togelius (arXiv 2018; IEEE Transactions on Games 2019) build "procedural personas", archetypal MCTS players with evolved selection rules, as automated playtesters when humans are unavailable. [arXiv 1802.06881](https://arxiv.org/abs/1802.06881)

### 2.5 Benchmarks and efficiency reporting

- **MLPerf Tiny.** Banbury, Janapa Reddi et al. (arXiv 2021) define four tasks (keyword spotting, visual wake words, image classification, anomaly detection) and measure accuracy, latency and energy with a modular design so submitters can show gains at hardware, software or model level. [arXiv 2106.07597](https://arxiv.org/abs/2106.07597)
- **Quality-gated speed.** MLPerf Inference rules require each run to meet a latency and a quality requirement, with quality targets such as 99% or 99.9% of the FP32 reference, and forbid benchmark detection, caching responses and weight replacement. They define TTFT as the latency of the first token and TPOT as the mean interval between generated tokens. [MLPerf inference rules](https://github.com/mlcommons/inference_policies/blob/master/inference_rules.adoc) MLPerf Inference v5.0 sets 99th-percentile TTFT and TPOT limits per model (for example 6 s and 175 ms for Llama 3.1 405B). [MLCommons post](https://mlcommons.org/?p=2670)

## 3. Where current practice stands, measured against this literature

Strengths: bit-exact parity, independent emulator replication, negative controls, pinned inputs with digests, and the habit of publishing losing results (the Imagine fixed silhouette beating the decoder is an honest, valuable result).

Gaps, with evidence from the repository:

- **No intervals.** T3 top-1 is 232/240 (96.67%). Its 95% Wilson interval is roughly 93.6% to 98.3%, and since the 240 positions come from five prompts, a prompt-clustered bootstrap would be wider. The 92% gate is outside the Wilson interval, so the gate passes, but the headline should show the interval. The larger host run (about 63,280 of 66,296 positions, 95.45%) has a Wilson interval near 95.3% to 95.6% before clustering, which is the better headline number.
- **Three fidelity numbers, three sets.** docs/math.md and docs/verification.md cite 96.67% on 240 positions; docs/harness-and-evals.md cites 94.92% on 394 positions and 95.45% on 66,296. A reader cannot tell which is the gate and which is the estimate.
- **Underpowered comparisons.** The sampler bake-off ranks eight strategies from five prompts times 48 tokens with no intervals and no multiple-comparison control.
- **Split hygiene.** The voice split is by spelling and the doc notes related spellings can land on both sides, a family leak. The Imagine unseen cohort is only three subjects (24 drawings).
- **No human value evidence.** Rally: the doc says the comparison "does not establish that learning is necessary or which version players prefer", and a wind-aware rule also solves all nine states.

## 4. Proposed evaluation framework

### 4.1 Common rules for all model families

1. **Value tiers.** V0 metric with 95% interval; V1 beats a named authored control, paired, with interval excluding zero; V2 automatic judge with measured agreement against a human panel; V3 preregistered blinded human test. A doc may only use words like "understands", "recognizable" or "players prefer" at V3.
2. **Unit of resampling.** Resample the independent unit (story, word family, drawing subject, player), never the token, pixel or frame. Report paired differences against the control with a cluster bootstrap (10,000 resamples, percentile or BCa interval) implemented in the Rust CLI.
3. **Multiplicity.** Within one preregistered family of comparisons use Holm for confirmatory claims and Benjamini-Hochberg at q = 0.05 for exploratory screens such as sampler sweeps.
4. **Splits by family.** LM: by story. Speech: by lemma or stem family (group spellings that share a stem after stripping common suffixes). Graphics: by subject, with at least 10 unseen subjects. Decisions: by state cell (leave-one-state-out across all nine, not one reserved cell).
5. **Leakage audit receipt.** For every held-out set, record the longest shared n-gram and count of 8-gram overlaps with training text (LM), stem overlap (speech) and near-duplicate drawings by IoU above 0.9 (graphics). Fail the build if counts exceed a preregistered threshold.
6. **Preregistration.** A plain markdown file committed before data collection, with its git hash stamped into the receipt JSON. Deviations listed in a "deviations" section, never silently.

**Preregistration template (one page):**

```
Study id / date / commit hash of ROM and tools
Question (one sentence) and hypothesis direction
Primary outcome (exactly one) and how it is computed
Control condition(s) and why each is a fair control
Unit of analysis and resampling unit
Sample size, power calculation and stopping rule
Exclusion rules (decided now)
Analysis: test, interval, multiplicity correction, alpha
Kill criterion: the result that makes us drop or reword the claim
Secondary and exploratory outcomes (labeled as such)
Blinding and counterbalancing procedure
Data handling and consent (offline, no telemetry)
```

### 4.2 Sample-size reference math

All at two-sided alpha 0.05 and power 0.80 (z values 1.96 and 0.84).

- **2AFC preference against 50%:** n = ((1.96 * 0.5 + 0.84 * sqrt(p(1-p))) / (p - 0.5))^2. Detecting p = 0.60 needs about 194 judgments; p = 0.65 about 85; p = 0.70 about 47.
- **Clustered judgments:** multiply by the design effect 1 + (m - 1) * ICC. With m = 10 judgments per rater and ICC = 0.1, that is 1.9, so 194 judgments become about 370, for example 37 raters doing 10 each.
- **4-way caption identification against chance 0.25:** detecting 0.40 needs about 71 trials; 0.35 needs about 160.
- **Within-subject crossover on a 7-point rating:** n is about ((1.96 + 0.84) / d_z)^2 + 2. For d_z = 0.5, about 34 players; d_z = 0.3, about 90.
- **Problem discovery playtests:** 5 players per iteration per Nielsen's model, explicitly not for preference claims.

These sizes are modest for a hobby project but not free. Any paid crowdsourcing needs the owner's approval under the repository's spend rule; volunteer playtests at meetups with a printed consent sheet and offline logging fit the no-telemetry rule.

### 4.3 Language models (stories260K and students)

- **Automatic (V0, V1):** BPB on a story-split held-out set with cluster bootstrap intervals; T3 top-1, top-5 and KL with intervals; paired BPB difference between student and teacher at equal ROM bytes. For samplers, report distinct-n, repeat rate and float-oracle NLL with intervals over at least 100 prompts, and BH-correct the screen.
- **Judge (V2):** If an LLM judge scores stories, run both orders for any pairwise call, cap length differences, and validate on 200 items against a human panel. Adopt only if judge-human agreement is within the human-human band measured on the same items.
- **Human (V3):** 2AFC "which continuation fits the story better", on-cart sample versus float teacher sample (tests whether quantization is perceptible) and versus a control (bigram or retrieval from training set). Target: indistinguishable from teacher (CI on preference contains 0.5 and excludes 0.60) and preferred over control.

### 4.4 Graphics (Imagine and the image component)

- **Automatic:** keep silhouette IoU but add a recognizability metric: nearest-class retrieval accuracy using a classifier trained only on held-out-subject-free drawings, reported against the fixed silhouette and retrieval baselines with paired bootstrap over drawings and subjects.
- **Judge:** a CLIP or VQA score only after calibration on NES-rendered drawings with a human panel; expect failure on 32x32 two-bit art per the CLIP bag-of-words and TIFA counting findings.
- **Human (V3), the decisive test:** 4AFC caption identification. Show one picture and four captions (true subject plus three distractors from the same coarse category); the fixed silhouette and retrieval control are run in the same session, interleaved and blinded. Primary outcome: decoder identification rate minus fixed silhouette rate, on unseen subjects. Sample: 160 trials per condition per cohort detects 0.35 versus 0.25.

### 4.5 Speech (Voice Booth and native speech)

- **Automatic:** phone error rate and whole-word accuracy with intervals on a stem-family split, against the letter-only control (already present) and a rule-based letter-to-sound control.
- **ASR judge:** WER on recorded APU audio with at least two ASR families, validated against human transcription on a subset; report ASR only if both families agree on ordering.
- **Human:** transcription intelligibility with semantically unpredictable sentences (the Blizzard approach in Taylor and Richmond), word accuracy as the primary outcome; a MUSHRA-style test with a hidden reference (the same phones rendered by a high-quality host synthesizer) and a low anchor (letter-only control) for quality. Report scale labels and instructions in full, per Kirkland et al.

### 4.6 Decision models

- **Automatic:** exhaustive agreement with the Rust oracle over every reachable state; leave-one-state-out generalization over all nine cells; robustness under perturbed physics (wind strength, launch noise).
- **Persona simulation:** scripted personas (novice, average, expert) estimating win rate and rally length per partner; these bound the human study, they do not replace it.
- **Human:** blinded crossover playtest (Section 7).

## 5. Proposed benchmark suite: a reference suite for retro ML

Modeled on MLPerf Tiny's modular tasks and MLPerf Inference's quality-gated speed.

| Task | Quality metric and floor | Efficiency metrics | Controls |
| --- | --- | --- | --- |
| LM continuation (stories260K) | BPB and T3 KL, floor 99% of float top-1 agreement band | cycles per token at fixed NTSC CPU clock, frames to first token, frames per token, ROM bytes, PRG-RAM bytes | bigram model, retrieval |
| Text to tiles | 4AFC caption ID (human) plus retrieval accuracy (auto) | frames from Start to first visible tile row and to complete picture | fixed silhouette, retrieval |
| Text to APU speech | phone error rate, human SUS word accuracy | frames from Start to first audible phone, cycles per phone | letter-only, rule LTS |
| Decision policy | oracle agreement, exhaustive property checks, human preference | cycles per decision, worst case inside frame budget | rules partner, wind-aware rule, random |

**Divisions.** Closed: fixed model, any 6502 kernel, must be bit-exact (T2) to the reference. Open: any model under the same ROM and RAM caps, must meet the quality floor at V1 or better. Every submission names its mapper class (SXROM or EWROM), parity tier and value tier.

**Efficiency on a fixed-clock CPU.** With a fixed clock and no DVFS, cycles are the energy proxy, and frames are the latency a player feels. Report: first useful output (first token, first tile row, first audible phone, first partner move) in frames from the triggering button; p50 and worst-case cycles per unit; frame-budget violations (must be zero); ROM and RAM bytes; and quality at that cost, plotted as a Pareto front of cycles against BPB or identification rate. "Cost at equal quality" means comparing kernels or students only at a matched quality floor, as MLPerf does with its 99% target.

## 6. Ranked improvements with kill criteria

1. **Run the Imagine 4AFC caption identification study.** Highest information per hour: the current automatic result says the decoder loses to a constant. Kill: if, on unseen subjects with preregistered n, the decoder's identification rate does not exceed the fixed silhouette by a 95% interval excluding zero, stop calling it text to graphics in docs and reframe as "text-seeded art" until a new model passes.
2. **Put intervals and clustering on every quality number, and pick one headline per metric.** Add a Rust bootstrap utility and require intervals in receipt JSON; reconcile the 96.67%, 94.92% and 95.45% figures into "gate set" versus "estimate set". Kill: none needed; this is hygiene. Fail CI if a receipt lacks an interval field.
3. **Blinded crossover playtest for Tin Roof Rally against two controls** (rules partner and wind-aware rule). Kill: if the learned partner is not preferred over the wind-aware rule and does not differ on PXI mastery, document the rally as "a learned policy equivalent to an authored rule" and stop claiming learning adds value there.
4. **Family-level splits and leakage receipts.** Re-split Voice Booth by stem family and expand Imagine's unseen subjects to 10 or more. Kill: if the context model's phone error rate advantage over the letter-only control shrinks by more than half on the family split, report the family number as headline.
5. **A preregistration folder and value-tier labels.** Plain markdown, hashed into receipts. Kill: if after two studies the plans are routinely amended after data, switch to registered-report style review by the maintainer before collection.
6. **Speech intelligibility with humans plus two ASR families.** Kill: if the two ASR families disagree on system ordering, drop ASR from the receipts for APU audio and rely on human transcription.
7. **Power the sampler bake-off.** At least 100 prompts, BH-corrected. Kill: if no sampler differs from on-cart top-4 plus repetition penalty after correction, stop tuning samplers and spend the effort elsewhere.
8. **Validate any automatic judge before using it.** Kill: a judge whose agreement with humans falls below the measured human-human agreement on 200 items is not used for any claim.

## 7. Decision models: falsifiable experiments

The rally partner is a 12-byte, two-boundary ordinal classifier over nine visible launch/wind cells. Its smallness is the point: it can be both verified completely and compared fairly with authored rules.

**E1. Exhaustive certification.** Enumerate every reachable (launch, wind, score, partner-save-available) state in Rust and on the 6502, and check named properties: uses only player-visible features (noninterference: changing any hidden RNG byte or internal counter leaves the decision unchanged); monotonic in wind (stronger tailwind never predicts a shorter landing); no sum overflow. Prediction: all properties hold. Falsified by any counterexample, which becomes a regression test. This is a direct, smaller analogue of VIPER's verified trees.

**E2. Leave-one-cell-out generalization.** Train nine times, each holding out one of the nine cells, and record the held-out prediction. Prediction: the learned model is correct on at least 8 of 9 held-out cells. Falsified if fewer than 8, which would mean the "reserved cell" result depends on which cell was reserved. Compare against the wind-aware rule, which needs no training: if the rule is also 9 of 9, the learned model's advantage is authoring convenience, not accuracy.

**E3. Robustness under physics change.** Perturb wind strength and launch noise in the simulator, retrain the learned partner automatically, and leave the authored rule unchanged. Prediction: the retrained policy keeps oracle agreement above 8 of 9 across perturbations while the fixed rule drops. Falsified if the fixed rule matches. This tests the claim worth making for learned game AI on period hardware: it adapts to design changes without rewriting assembly.

**E4. Blinded preference crossover.** Each player plays three short matches against partners A (learned), B (rules, 5 of 9) and C (wind-aware rule), labeled only by color, in a Latin-square order. Outcomes: forced-choice "which partner would you play with again" (primary), PXI subscales, and logged rally length. Prediction, preregistered: A and C tie on preference (both cover all nine), and both beat B. Sample: about 34 players for d_z = 0.5 on ratings; pairwise choices analyzed with Bradley-Terry. Falsified if B is preferred (players may enjoy carrying a weaker partner), which would itself be an important design finding.

**E5. Imperfection as a feature.** Add partner D: the learned partner with one deliberately wrong cell, chosen to be noticeable. Prediction from the believability literature: D is rated more humanlike (BotPrize-style "was this partner a person or a program?") but less preferred. Falsified if D is both more humanlike and more preferred, which would argue for tuning toward believability rather than accuracy and for a DDA variant that errs more when the player leads.

## 8. Risks

- **Small human samples overclaim.** Mitigation: preregistered primary outcome, intervals, and language tied to value tiers.
- **Judges out of distribution.** CLIP, VQA and ASR models were trained on photographs and modern audio, not 2-bit tiles and square waves. Mitigation: calibrate on a human-labeled NES subset or do not use them.
- **Volunteer bias.** Retro enthusiasts are not fresh players. Recruit at least one cohort with no NES experience and report cohorts separately.
- **Novelty effects.** "It runs on an NES" may inflate ratings. Blind conditions within the same cartridge and the same framing, and compare against authored controls rather than asking "do you like it".
- **Spend and privacy.** Paid crowdsourcing needs owner approval; playtest data must stay offline and consented, consistent with the no-telemetry rule.
- **Emulator evidence only.** All value studies so far would run in emulators; real-hardware timing could change perceived latency. Label studies by platform as parity numbers are labeled.
- **Garden of forking paths in cheap metrics.** Easy-to-rerun automatic metrics invite repeated tweaking. Freeze held-out sets with digests, log every evaluated configuration, and report the search per Dodge et al.
