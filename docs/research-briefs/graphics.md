# Text to console graphics on an unmodified NES: research brief

> **Status:** brief written before Waves 76 and 80, kept as the plan of record. Current cycle and fidelity figures are in the [cycle cost model](../cost-model.md), [harness and evals](../harness-and-evals.md) and [math.md](../math.md); results so far are listed in the [briefs index](README.md).

> **Owner decisions after this brief.** Fast mode is the best picture the console can make in about 10 seconds (about 600 frames), not a 30-frame lookup, and quality mode is the best it can make in about 5 minutes. Generation runs as an on-console agent loop (understand, plan, retrieve, draft, check, revise, decide when to stop), and a wait companion acts out each real step. Where this brief proposes a 30-frame fast mode, read it as the first stage of the 10-second budget. The current plan is in [#77](https://github.com/pueo-labs/Tokens4NES/issues/77) and [#81](https://github.com/pueo-labs/Tokens4NES/issues/81).

Status: research brief, not a result. Every number about this repository comes from `docs/imagine.md`, `docs/imagine-refinement.md`, `docs/native-tile-study.md` and `docs/math.md` in the working tree. Every number about a paper comes from a page or PDF that was opened while writing this brief. Anything computed here is labeled as an estimate and shows its arithmetic.

## 1. Summary and core thesis

**In plain language.** Imagine draws soft blobs because it predicts *how bright each of 1,024 squares should be* by adding up learned numbers. When the training drawings of "cat" disagree about where the ears go, the best average is a grey smudge in both places. On top of that, each logical pixel is shown as a 4 by 4 block. The repository's own grade backs this reading. A fixed silhouette that ignores the prompt beats the decoder on shape overlap (0.344 vs 0.326 on new drawings of seen classes, 0.313 vs 0.244 on unseen classes).

The NES has no frame buffer. It shows *choices*: which 8 by 8 tile goes in each cell, which of four palettes each 16 by 16 area uses, and which sprites sit where. The model should therefore output **choices, not brightness**. It should pick whole parts that already look good, and it should pick them in the order a pixel artist works: layout first, then object identity and pose, then palette, then local cleanup.

**The recommended output representation**, from cheapest to richest:

1. **Scene plan** (a few bytes): a list of objects, each with a subject ID, a box snapped to the 16 px attribute grid, a palette slot and a variant seed.
2. **Object body as a discrete choice**: for fast mode, an exemplar ID drawn from a library of crisp, pre-encoded objects (stroke programs or metatile maps). For quality mode, a short stroke program edited on the cartridge.
3. **Native encoding**: metatiles (2 by 2 tiles plus one palette slot) on the 16 by 16 attribute grid. Attribute violations then cannot happen by construction, and the CHR budget stays explicit.
4. **Quality mode as bounded local refinement**: confidence-ranked resampling of metatile cells (MaskGIT style) plus an edge-compatibility repair pass (Wave Function Collapse style). It runs in slices between frames, so the player keeps control and every intermediate picture is displayable.

The main risk is that a retrieval-plus-edit system is "only" retrieval. The experimental program below exists to show when learned generation adds value beyond a nearest-exemplar lookup, and to stop the work if it does not.

## 2. Literature review by theme

### 2.1 Discrete visual tokenizers and codebooks

- **VQ-VAE.** van den Oord, Vinyals and Kavukcuoglu, arXiv 2017 ([arXiv:1711.00937](https://arxiv.org/abs/1711.00937)). The paper introduces discrete latent codes learned by vector quantisation and a learned prior over them. The authors say discreteness helps avoid posterior collapse when a powerful autoregressive decoder is used. *Transfer:* the NES pattern table already is a 256-entry codebook of 2-bit 8 by 8 patterns. The tile study's greedy vocabulary is a non-learned stand-in for a VQ codebook.
- **VQGAN (Taming Transformers).** Esser, Rombach and Ommer, CVPR 2021 per the MaskGIT bibliography ([arXiv:2012.09841](https://arxiv.org/abs/2012.09841)). A CNN learns a "context-rich vocabulary of image parts", and a transformer models how the parts compose. *Transfer:* split the system into a part vocabulary (tiles or metatiles) and a composer. On the NES the composer must be tiny, because the decoder side is free: it is the PPU.
- **FSQ.** Mentzer, Minnen, Agustsson and Tschannen, arXiv 2023 ([arXiv:2309.15505](https://arxiv.org/abs/2309.15505), PDF read). FSQ replaces a learned codebook with a few low-dimensional channels, each rounded to a small set of levels. The implicit codebook is the product of those sets. The abstract states that it "does not suffer from codebook collapse" and does not need commitment losses, reseeding, code splitting or entropy penalties. Table 1 recommends levels such as [8, 6, 5] for a target near 2^8 codes and [8, 5, 5, 5] near 2^10. *Transfer:* a factorized metatile code (shape class x palette slot x variant) lets a tiny model predict each factor with its own small head, for example 16 + 4 + 4 logits instead of 256. That is the main lever on output-head cost, which dominates the cycle estimates in Section 3.
- **TiTok.** Yu, Weber, Deng, Shen, Cremers and Chen, arXiv 2024 ([arXiv:2406.07550](https://arxiv.org/abs/2406.07550), PDF read). A 1D tokenizer represents a 256 by 256 image with as few as 32 discrete tokens. The preliminary setup uses a 1,024-entry codebook. The paper reports 1.97 gFID on ImageNet 256 by 256. *Transfer:* a picture's identity and composition may fit in a very short global code, with detail coming from a decoder. On the NES that decoder must be a table lookup or a rasterizer, not a ViT. The claim to test is that 8 to 32 global choices plus fixed renderers beat 1,024 independent intensities.
- **TA-TiTok and MaskGen.** Kim, He, Yu, Yang, Shen, Kwak and Chen, ICCV 2025 ([arXiv:2501.07730](https://arxiv.org/abs/2501.07730), PDF read). Text is injected in the *de-tokenization* stage. The tokenizers use K = 32, 64 or 128 1D tokens, and the models train on open data. *Transfer:* conditioning the renderer on text, not only the token predictor, matches putting the color word directly into palette-slot selection.
- **LlamaGen.** Sun et al., arXiv 2024 ([arXiv:2406.06525](https://arxiv.org/abs/2406.06525)). The tokenizer downsamples 16 times and reports 0.94 rFID with 97% codebook usage. The text-conditional model has 775M parameters. *Transfer:* little directly. The model size sits five orders of magnitude above anything a 2A03 can run per picture, so it is useful only as a host-side teacher.

### 2.2 Masked and iterative decoding, few-step generation

- **MaskGIT.** Chang, Zhang, Jiang, Liu and Freeman, CVPR 2022 ([arXiv:2202.04200](https://arxiv.org/abs/2202.04200), PDF read). All tokens are predicted in parallel. Each iteration keeps the most confident predictions and re-masks the rest, with the masking ratio following a schedule. The paper decodes in **8 iterations instead of 256 autoregressive steps** and finds that cosine works best among the schedules tried. Its ablation reports a "sweet spot at a total of 8 to 12 iterations": more iterations are not necessarily better. *Transfer:* this is the natural shape of quality mode. Each iteration is a bounded sweep, every intermediate state is a valid picture, and the schedule fixes the work in advance.
- **Token-Critic.** Lezama, Chang, Jiang and Essa, ECCV 2022 ([arXiv:2209.04439](https://arxiv.org/abs/2209.04439)). A separate model learns to tell real tokens from sampled ones and chooses which tokens to accept or resample. *Transfer:* on the NES a critic can be far cheaper than the generator. Examples are a tile-edge compatibility table or a per-cell "does this look like a stroke break" score. It spends the refinement budget only on suspect cells.
- **Muse.** Chang et al., arXiv 2023 ([arXiv:2301.00704](https://arxiv.org/abs/2301.00704)). This is masked token modeling for text to image, conditioned on a frozen language model's embeddings. It claims efficiency over diffusion and autoregressive models through discrete tokens and parallel decoding.
- **Consistency models.** Song, Dhariwal, Chen and Sutskever, ICML 2023 ([arXiv:2303.01469](https://arxiv.org/abs/2303.01469)). The models produce one-step samples with an optional multistep refinement that trades compute for quality (one-step FID 3.55 on CIFAR-10). They can be distilled from a slower teacher. *Transfer:* the useful idea is the *contract*, not the continuous-noise machinery. The fast output must be a valid answer, and each extra step must improve it. A host-side "distill the quality pipeline into the fast predictor" loop is a direct analogue.

### 2.3 Strokes, vectors and programs as the output space

- **sketch-rnn.** Ha and Eck, arXiv 2017 ([arXiv:1704.03477](https://arxiv.org/abs/1704.03477), PDF read). A drawing is a sequence of points (dx, dy, p1, p2, p3), where the three pen bits mean draw, lift and end. A bidirectional RNN encoder feeds a VAE latent. In the experiments the encoder is an LSTM and the decoder is a HyperLSTM emitting a Gaussian mixture. The data uses 70K train, 2.5K validation and 2.5K test samples per Quick Draw class, simplified with Ramer-Douglas-Peucker at epsilon 2.0. *Transfer:* the stroke format is compact and renders cheaply on a 6502. The RNN decoder is too expensive to run per point at useful sizes (see 3.3).
- **Quick, Draw! dataset.** Google Creative Lab ([repository](https://github.com/googlecreativelab/quickdraw-dataset)). About 50 million drawings in 345 categories under **CC BY 4.0**. The "simplified" format aligns each drawing to its top-left corner, scales it into 0 to 255, resamples it at 1 px spacing and applies RDP at epsilon 2.0. This is the licensed source Imagine already uses.
- **Scones.** Huang, Schoop, Ha and Canny, IUI 2020 ([arXiv:2005.07781](https://arxiv.org/abs/2005.07781), PDF read). A transformer *composition proposer*, trained on CoDraw, places scene objects from text. Then Sketch-RNN *object generators*, conditioned on a mask and an aspect ratio, draw each object. **This is the closest published blueprint for the recommended layered pipeline:** layout first, then a per-object stroke generator constrained to a box.
- **CoDraw.** Kim et al., ACL 2019 ([arXiv:1712.05558](https://arxiv.org/abs/1712.05558)). About 10K dialogs in which one player describes a clip-art scene and another rebuilds it by placing clip-art objects. It shows that "text to arrangement of fixed parts" is a well-posed, learnable task.
- **DeepSVG.** Carlier, Danelljan, Alahi and Timofte, NeurIPS 2020 ([arXiv:2007.11301](https://arxiv.org/abs/2007.11301)). A hierarchical model separates shapes from the commands that draw each shape and predicts shapes non-autoregressively. **IconShop.** Wu, Su, Ma and Liao, arXiv 2023 ([arXiv:2304.14400](https://arxiv.org/abs/2304.14400)). It tokenizes SVG paths with text and generates icons autoregressively. *Transfer:* a two-level "set of parts, each a short command list" code suits a metasprite or metatile object.
- **CLIPDraw.** Frans, Soros and Witkowski, arXiv 2021 ([arXiv:2106.14843](https://arxiv.org/abs/2106.14843), PDF read). It optimizes vector strokes against CLIP with no training. The authors note that synthesis-through-optimization tends toward adversarial outputs without image augmentation. Their drawings sometimes write the prompt's words as letters inside the image, and negative prompts such as "Words and text" reduce this. *Caution for evaluation:* optimizing for a CLIP-style score produces pictures that game the score.
- **Graphics programs.** Ellis, Ritchie, Solar-Lezama and Tenenbaum, arXiv 2017 ([arXiv:1707.09627](https://arxiv.org/abs/1707.09627)): a CNN proposes drawing primitives, and program synthesis recovers LaTeX-subset graphics programs with loops and conditionals. **CSGNet.** Sharma et al., CVPR 2018 ([arXiv:1712.08290](https://arxiv.org/abs/1712.08290)): an RNN outputs constructive-solid-geometry programs, trainable with policy gradients without program labels. *Transfer:* programs with loops ("4 legs", "N windows") give compact, exact repetition, which is ideal for count prompts and for tile reuse.
- **Learning to Paint.** Huang, Heng and Zhou, ICCV 2019 ([arXiv:1903.04411](https://arxiv.org/abs/1903.04411)). Model-based RL with a neural renderer decomposes images into "hundreds of strokes". It is a possible host-side way to fit stroke programs to targets that have no stroke data.

### 2.4 Pixel art and palette-constrained generation

- **SD-piXL.** Binninger and Sorkine-Hornung, SIGGRAPH Asia 2024 ([arXiv:2410.06236](https://arxiv.org/abs/2410.06236)). The generator works on an H x W x n tensor, with one channel per palette color. Gumbel-softmax gives crisp, palette-exact output under score distillation. *Transfer:* treat every pixel as a categorical over palette indices, not as an intensity. Imagine's thresholds 17, 39 and 67 already quantize a continuous sum into two bits, which is exactly the averaging problem.
- **PAPify.** de Senneville and de Senneville, arXiv, 29 November 2026 ([arXiv:2611.40102](https://arxiv.org/abs/2611.40102)). This is a very recent preprint that has not been peer reviewed. It argues that general diffusion models already render pixel-art conventions but fail on grid alignment, grid size and palette. It projects intermediate predictions onto a fixed grid and palette during denoising. *Transfer:* a projection step inside each refinement iteration (snap to a legal metatile, palette and attribute state) is cheap and keeps every intermediate picture native.
- **Pixel art sprites with GANs.** Coutinho and Chaimowicz, arXiv 2022, submitted to SBGames ([arXiv:2208.06413](https://arxiv.org/abs/2208.06413)). A Pix2Pix variant generates a character facing another direction from a source pose. It was evaluated on small pixel-art datasets by inspection and FID. It shows that small-data sprite work is feasible but is pose transfer, not text conditioning.
- **No NES-specific neural work was found.** A search turned up only conversion tools (for example makechr and NesTiler) that split images into CHR, nametable, palette and attribute data. They are useful as rule-based encoders and checkers. This was one search and is not exhaustive.

### 2.5 Layout first and binding failures

- **Image generation from scene graphs.** Johnson, Gupta and Fei-Fei, CVPR 2018 ([arXiv:1804.01622](https://arxiv.org/abs/1804.01622)). Graph convolution predicts boxes and masks (a layout), which are then rendered. The motivation given is that text-to-image methods "struggle to faithfully reproduce complex sentences with many objects and relationships."
- **LayoutGPT.** Feng et al., NeurIPS 2023 ([arXiv:2305.15393](https://arxiv.org/abs/2305.15393)). An LLM writes layouts in a style-sheet language. With a downstream generator it outperforms text-to-image systems by 20 to 40% on numerical and spatial correctness, and it is comparable to human layout designers.
- **GLIGEN.** Li et al., arXiv 2023 ([arXiv:2301.07093](https://arxiv.org/abs/2301.07093)). It adds box grounding to a frozen generator through gated layers.
- **Attend-and-Excite.** Chefer, Alaluf, Vinker, Wolf and Cohen-Or, SIGGRAPH 2023 ([arXiv:2301.13826](https://arxiv.org/abs/2301.13826)). It names "catastrophic neglect" (a named subject is missing) and attribute misbinding (a color lands on the wrong subject) in Stable Diffusion.
- **ARO, "bags-of-words".** Yuksekgonul, Bianchi, Kalluri, Jurafsky and Zou, ICLR 2023 ([arXiv:2210.01936](https://arxiv.org/abs/2210.01936)). Contrastive vision-language models often mismatch objects and attributes and are largely insensitive to word order. *Direct consequence for Imagine:* hashed word and adjacent-character features are a literal bag of words. "Red cat, blue moon" and "blue cat, red moon" differ only in two cross-word features. Binding has to come from an explicit parse into clauses (the cartridge already splits on AND, BESIDE and so on) and from palette slots attached to objects.
- **GenEval.** Ghosh, Hajishirzi and Schmidt, arXiv 2023 ([arXiv:2310.11513](https://arxiv.org/abs/2310.11513)). An object-detection-based evaluation covers co-occurrence, position, count and color, with reported strong human agreement. Models remain weak on spatial relations and attribute binding. **T2I-CompBench.** Huang et al., arXiv 2023 with a 2025 journal version ([arXiv:2307.06350](https://arxiv.org/abs/2307.06350)). It has 8,000 compositional prompts across attribute binding, object relationships, numeracy and complex compositions. *Transfer:* copy the *task taxonomy* (single object, two objects, color, count, position) into a small NES prompt suite. Because the NES pipeline exposes its layout, most of these checks can be read straight from the scene plan and nametable instead of from a detector.

### 2.6 Small models, retrieval and procedural methods

- **SnapGen.** Hu et al., arXiv 2024 ([arXiv:2412.09619](https://arxiv.org/abs/2412.09619)). A roughly 379M-parameter text-to-image model produces 1024 by 1024 images in about 1.4 s on a phone. This is the published "small" end of neural text to image. It is about 3,000 times the 132,612 coefficient bytes Imagine already ships (379M / 132,612 is about 2,860, counting one byte per parameter). Shrinking published architectures will not reach the NES. The representation has to change.
- **KNN-Diffusion.** Sheynin et al., arXiv 2022 ([arXiv:2204.02849](https://arxiv.org/abs/2204.02849)). Large-scale nearest-neighbor retrieval lets a *substantially small* model train without text, and swapping the retrieval database changes the output domain at inference. *Transfer:* retrieval is a legitimate generator component, not a cheat. The ROM exemplar library is the database.
- **Wave Function Collapse.** Gumin ([repository](https://github.com/mxgmn/WaveFunctionCollapse)). It fills tilemaps under adjacency constraints learned from an example, repeatedly collapsing the lowest-entropy cell and propagating constraints. It credits Merrell's model synthesis (2009). It can hit contradictions and stops when it does. *Transfer:* an edge-compatibility table over the tile vocabulary gives a cheap critic and repair pass for stroke continuity across tile edges.

### 2.7 Evaluation

- **CLIPScore.** Hessel, Holtzman, Forbes, Le Bras and Choi, EMNLP 2021 ([arXiv:2104.08718](https://arxiv.org/abs/2104.08718)). A reference-free image-text score that correlates well with human captioning judgments and is weaker where context matters. Together with ARO and CLIPDraw, the lesson is to use CLIP-style scores only as a *secondary* signal and never as a training or selection target without a held-out human check.
- **Pick-a-Pic and PickScore.** Kirstain et al., arXiv 2023 ([arXiv:2305.01569](https://arxiv.org/abs/2305.01569)). Preferences collected from real users train a scorer that predicts human preference better than other automatic metrics. The scorer is trained on photographic-style generators, so its validity on 2-bit tile art is unknown.
- **Chatbot Arena.** Chiang et al., arXiv 2024 ([arXiv:2403.04132](https://arxiv.org/abs/2403.04132), PDF read). Pairwise votes (over 240K) are ranked with the Bradley-Terry model, with confidence intervals and an active pair-sampling rule. This is the right statistical template for comparing NES picture systems by human preference.

## 3. Candidate output representations with budgets

Shared constants: 29,780 cycles per frame x about 0.92 available is about **27,400 cycles per frame** for compute. The measured quarter-square kernel is **64.45 cycles per MAC** (`docs/math.md` 3.4, sim65, T0 exact). The MMC5 path measured 1.45x faster end to end on the language model; that ratio may not transfer. The vblank budget is about 2,200 cycles. **Estimate:** an unrolled `LDA abs / STA $2007` copy costs 8 cycles per byte, so the ceiling is 2,200 / 8 = 275 bytes per frame. After NMI overhead, assume **about 160 bytes per frame** of CHR or nametable upload during rendering. With rendering forced off, a whole frame of writes gives about 29,780 / 8 = 3,700 bytes, at the cost of a blank screen. All figures below are estimates unless marked measured.

### 3.1 R0, the current per-pixel intensity grid (baseline)
- ROM: 132,612 bytes (measured, `docs/math.md`).
- Compute: per clause, about 1,024 x (active features) signed adds. Controller submission to a visible picture: **34 to 108 frames measured**.
- Display: one tile per 2 by 2 logical block, using a fixed 4 KiB pattern table holding all 256 expansions, so there is no CHR upload.
- Weakness: averaging under a regression target, plus 4 px blocks. The prompt-independent control wins.

### 3.2 R1, exemplar retrieval of metatile objects (fast mode core)
- Object 64 by 64 px = 4 by 4 metatiles = **16 bytes** of metatile IDs per exemplar. Palette slot comes from the scene plan.
- Library: 58 classes x 16 exemplars = 928 x 16 = **14,848 bytes**. Using all 48 training drawings per class: 2,784 x 16 = **44,544 bytes**.
- Metatile table: 256 metatiles x 4 tile IDs = **1,024 bytes**. CHR for 256 tiles = **4,096 bytes**, which is one whole background pattern table (see Risk 3).
- Scoring: sparse hashed text features x exemplars. With about 30 active features and 928 exemplars, that is 27,840 signed byte adds. At an estimated 20 cycles per add, about 557K cycles, or **about 20 frames**. A per-class two-stage score (58 classes, then 16 exemplars) cuts this about 15 times.
- Display: 16 nametable bytes plus at most 4 attribute bytes per object, which fits one vblank.
- **Estimated first picture: under 30 frames (0.5 s)** after Start.
- Open question: the tile study shows 83.62% nonuniform-pixel retention with a 192-entry vocabulary on game screens. Line drawings have not been measured; Experiment 1 measures them.

### 3.3 R2, stroke programs rasterized into CHR-RAM
- Storage: points per Quick Draw drawing after RDP were not measured here. **Assume about 40**, packed in about 1.5 bytes each as 5-bit dx, 5-bit dy and pen bits, so about 60 bytes per drawing. 928 drawings are about **56 KB**; 2,784 are about **167 KB**.
- Rasterizing into a PRG-RAM shadow (32 KiB available): **assume about 50 cycles per plotted pixel**. Bresenham costs several dozen cycles per pixel in a tile-addressed 2-bit buffer. With about 400 lit pixels for a 64 by 64 object, that is about 20K cycles, **under 1 frame**.
- Upload: a 64 by 64 object is 64 tiles x 16 B = 1,024 B, about 7 frames at 160 B per frame, or under 1 frame with forced blanking. A full 128 by 128 canvas is 256 tiles, 4,096 B, about 26 frames.
- On-cart generation of new strokes with a tiny GRU (hidden 64, input about 8): about 3 x 64 x 72 = 13,824 MACs per point. That costs about 891K cycles, about 33 frames per point, and **about 22 s for 40 points**. This is quality-mode-only, and only if it beats edited retrieval.
- Cheap on-cart edits instead of generation: affine scale, mirror, jitter and stroke dropout. Each is O(points), about 1K to 5K cycles.

### 3.4 R3, scene plan with layout and palette binding
- Per object: subject (1 B), box on the 16 px grid (2 B), palette slot (2 bits), variant seed (1 B), so **about 4 to 5 bytes**. A scene with up to 3 colored objects plus background is about 16 bytes.
- Palette: choose from authored scene palette sets, for example 64 sets x 13 bytes = 832 B. Color words map to a palette slot ramp. The model never emits raw master-palette indices.
- Binding by construction: each object owns a palette slot, and boxes snap to 16 px attribute boundaries. This allows at most 3 differently colored objects on the background plus one neutral palette. Small accents use sprites with 4 sprite palettes, within the limit of 8 sprites per scanline.
- Compute: rules plus a tiny classifier, about thousands of cycles, **under 1 frame**.

### 3.5 R4, local masked metatile refiner (quality mode)
- Per cell input: 9 neighbors x 16-dim embedding plus a text bias, into a hidden layer of 16, for 144 MACs. The output uses a factorized head (16 shape classes x 16 variants, two 16 x 16 heads), for 512 MACs. That is about 700 MACs per cell.
- Sweep over a 64-cell object: 64 x 700 = 44,800 MACs x 64.45 = 2.89M cycles, about **105 frames (1.8 s)**. The MaskGIT 8 to 12 iteration sweet spot gives about 15 to 22 s per object.
- A full-attention alternative (d = 32, 2 layers, 64 tokens, 256-way head) is about 2.6M MACs per step, which is **about 100 s per step**. It is rejected.
- Weights: embeddings 256 x 16 = 4 KB, plus layers of about 2 to 4 KB.

### 3.6 R5, edge-compatibility critic and repair (quality mode)
- Table: for each tile, a signature of each of its 4 edges, with 8 border pixels mapped to an ink mask (1 B). Compatibility is a bitwise compare: 256 x 4 = **1 KB**.
- Critic sweep: 64 cells x 4 edges x about 30 cycles is about 8K cycles, **under 1 frame**. Candidate repair restricted by arc consistency costs about thousands of cycles per cell.

## 4. Ranked experimental program

All experiments run on the host first, using a Rust reference with exact integer parity to the planned 6502 code. Stimuli are rendered through the real NES pipeline (emulator capture), never as host-side mockups. The **standard controls** in every comparison are: (a) the fixed prompt-independent silhouette, (b) nearest-training retrieval by caption features (the existing control), (c) a random exemplar from a random class rendered in the same style (prompt-independent but crisp), and (d) the current Imagine decoder.

The **primary human metric** is *naming accuracy*: a viewer picks the subject from the 58 class names (chance is 1/58, about 1.7%), plus 2AFC preference ranked by Bradley-Terry. **Estimate of sample size:** to detect 60% vs 50% preference at alpha 0.05 two-sided with 80% power, n = (1.96 x 0.5 + 0.84 x sqrt(0.24))^2 / 0.1^2, which is about 194 judgments per pair.

**E1. Representation ceiling with oracle encoding (do first; gates everything).**
Hypothesis: held-out Quick Draw drawings encoded with an oracle into (i) R0 at 32 by 32 with 4 px blocks, (ii) R1 metatiles with 64, 128 or 256 entries, and (iii) R2 strokes at native resolution are named correctly by people at rates (iii) > (ii) > (i).
Metrics: naming accuracy, pixel retention, the stroke-break count across tile edges, unique tiles per object.
Kill: if (ii) at 256 entries is not named better than (i), drop metatiles as the object body and use R2 for all objects.

**E2. Fast-mode retrieval vs the current decoder.**
Hypothesis: text to exemplar ID (R1 or R2) beats the decoder and all prompt-independent controls on naming accuracy for new drawings of seen classes. It is preferred in 2AFC.
Kill: naming accuracy within the confidence interval of control (c). That would mean crispness, not prompt following, drives preference.

**E3. Does generation beat retrieval?**
Hypothesis: on-cart edits plus a tiny stroke or refiner model raise naming accuracy or 2AFC preference over pure top-1 retrieval. The benefit should show on paraphrases, unseen spellings and attribute prompts ("small", "facing left").
Controls: retrieval with seeded variation only.
Kill: no gain at n of about 200 per pair. Then ship retrieval plus authored edits and stop training generators.

**E4. Layout and palette-slot binding.**
Build a GenEval-style prompt suite: one object, two objects, color binding, position, and count of 2 or 3.
Hypothesis: the R3 scene plan with attribute-snapped boxes cuts binding and neglect errors versus the current per-clause placement.
Metric: exact checks read from the nametable and attribute table, plus human verification on a sample.
Kill: the error rate is not lower than with the current layout rules. In that case the parser, not the representation, is the bottleneck.

**E5. Learned constrained codebook vs greedy vocabulary.**
Hypothesis: a codebook learned with FSQ-style factorized codes and an edge-continuity loss beats the tile study's greedy 192-entry vocabulary on unseen nonuniform-pixel retention (71.53% baseline) and on stroke breaks, at equal CHR bytes.
Kill: a gain under 2 percentage points with no reduction in breaks.

**E6. Quality-mode refinement curve.**
Hypothesis: preference for refined over fast output rises monotonically over 1, 2, 4 and 8 sweeps (R4 plus R5). Control: R5 deterministic repair alone.
Kill: refined beats fast by less than 60% preference, or R5 alone matches R4 plus R5. In the second case, ship the non-learned repair.

**E7. Metric validation.**
Hypothesis: an automatic sketch classifier trained in Rust on Quick Draw, and optionally a CLIP-style score, rank systems the same way human naming does (Spearman rank correlation of at least 0.8 across E2 to E6 systems).
Kill: below that, keep humans as the only gate and report automatic scores as diagnostics only.

**Data and licensing.** Quick Draw is CC BY 4.0 with attribution, already pinned by the existing fetch. Tile art comes only from this project's own ROMs, as in the tile study. Do not use commercial NES art or third-party pixel-art sets without an explicit license review. Using large external generators to synthesize training data would bring in a Python or GPU toolchain and the output licensing of those models. That needs the owner's decision. Human studies run offline with consent and no telemetry; record each rater's setup.

## 5. Fast-mode design (target: first picture in under 30 frames, estimate)

1. **Parse** (under 1 frame): the existing clause splitter, color words, size words and relation words produce the scene plan skeleton (R3).
2. **Choose subjects** (about 5 to 20 frames): two-stage sparse scoring, first class and then exemplar. The seed picks among the top 3 for remix.
3. **Plan** (under 1 frame): snap boxes to the 16 px grid, assign palette slots and choose the scene palette set from the style.
4. **Show** (1 to 2 vblanks): write metatile nametable bytes and attribute bytes from the R1 exemplar. If the exemplar is a stroke program (R2), rasterize into PRG-RAM and upload about 1 KB per object over about 7 frames, revealing the object top-down.

The result is deterministic per seed, is checked by the existing tile, palette and pattern parity bench, and is cancelable with B.

## 6. Quality-mode design (player keeps control)

- Work runs in **slices of at most about 25K cycles per frame** in the main loop. NMI owns input and a dirty-cell upload queue, at most about 160 B per vblank. Each slice ends at a consistent state, so the screen always shows a valid picture.
- **Q1 sharpen:** re-render the chosen object from its stroke program at native 1 px lines (R2), replacing 4 px blocks. This costs seconds, mostly upload.
- **Q2 refine:** confidence-ranked resampling of metatile cells (R4) on a cosine schedule, 8 to 12 sweeps, each sweep projected onto legal states (PAPify-style projection). Each sweep takes about 1.8 s per object (estimate), and the player can accept at any time.
- **Q3 repair:** edge-compatibility critic and arc-consistent repair (R5) between sweeps, Token-Critic style.
- **Q4 accents:** sprite overlays (eyes, highlights) from a small authored set placed by the plan, within 8 sprites per scanline.
- **Controls:** A accepts the current picture, B cancels back to the fast picture, and Start continues refining.
- **Parity:** every slice is reproducible on the host, so T1 and T2-style receipts can hash each intermediate frame.

## 7. Risks and open questions

1. **Retrieval may be the whole win.** That is fine for players but weak as an ML claim. E3 decides this, and the docs must say so honestly.
2. **The ceiling is the dataset.** Quick Draw is crude by design. Excellent-looking output may need authored or commissioned NES-native art. That raises licensing and effort questions for the owner.
3. **Pattern table pressure.** A unique-tile 128 by 128 canvas uses all 256 background tiles. Text UI then needs sprites, a smaller canvas (96 by 96 is 144 tiles) or a mid-frame switch of the background pattern table. Confirm the SXROM CHR-RAM banking on this board before designing around it.
4. **Upload bandwidth, not compute, may bound quality mode.** The 160 B per frame figure is an estimate that needs measuring in the emulator. Forced blanking trades a black flash for speed.
5. **Bag-of-words text features cannot bind attributes.** Binding must come from parse structure. Free-form phrasing outside the parser will fail silently. The E4 suite must include phrasing outside the parser.
6. **Automatic metrics may not transfer to 2-bit art.** CLIP- and PickScore-style scorers were built on photographic-style images and are known to be gameable (CLIPDraw, ARO). E7 is a precondition for using them.
7. **Unverified items:** Quick Draw point counts after simplification, the per-pixel rasterization cost, vblank throughput and the MMC5 speedup for these kernels are all estimates and must be measured before any speed claim. Per the repository rules, speed claims need their parity tier beside them.
