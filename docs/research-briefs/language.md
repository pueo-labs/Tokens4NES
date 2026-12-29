# Console-native language models for Tokens4NES

> **Status:** brief written before Waves 76 and 80, kept as the plan of record. Current cycle and fidelity figures are in the [cycle cost model](../cost-model.md), [harness and evals](../harness-and-evals.md) and [math.md](../math.md); results so far are listed in the [briefs index](README.md).

Research brief, 2026-12-11. Scope: language models that run in 6502 assembly on stock NES cartridge hardware (SXROM/MMC1 and EWROM/MMC5), trained, quantized and packed by Rust host tools. Evidence tags: **[source]** a claim from a document opened for this brief and linked inline, **[repo]** a number taken from this repository's docs, **[derived]** arithmetic shown here, **[estimate]** a model prediction not yet measured on a cartridge.

## 1. Thesis in plain language

On this console the expensive things are multiplies, cached context positions and per-row bookkeeping. ROM is comparatively cheap. stories260K was trained for children's stories on a GPU and spends its cycles accordingly: a 512-token vocabulary, 8 attention heads of width 8, a 2.7x FFN and up to 84 cached positions. Game jobs are different. Replies are a few to a few dozen tokens about a small world, and the player waits for every token.

The central claim of this brief is that a console-native model should be *designed against a cycle budget rather than a parameter budget*. In practice that means fewer heads, one shared KV head, a shorter context, a smaller domain tokenizer, FFN capacity bought with ROM instead of cycles (token-routed experts), and constrained decoding that stops as soon as the output is decided. The cost model in section 4 estimates that a first custom geometry is about 1.75x faster than stock per token before any kernel work. A matched tokenizer also needs fewer tokens per line. The claim stays a hypothesis until it beats three controls on frozen game panels: stock stories260K (plain and fine-tuned), authored-line retrieval, and an n-gram model given the same ROM bytes. Section 5 is designed so that each step can fail cheaply.

## 2. Literature review by theme

### 2.1 How small can a useful language model be?

- **TinyStories** (Eldan and Li, arXiv 2023, [2305.07759](https://arxiv.org/abs/2305.07759)) showed that models under 10M parameters produce fluent, consistent stories when the data is restricted to a child's vocabulary, about 1,500 basic words used to prompt GPT-3.5/4 for the stories. They used the GPT-Neo tokenizer cut to its top 10K tokens. Three findings bear directly on geometry. Grammar is learned early and by small models, while consistency and creativity need more size. Story consistency "emerges when the hidden size of the model increases from 64 to 128". Facts depend more on embedding width and context tracking more on depth: a 1-layer model got some facts but no consistency prompts, and a width-64 model kept consistency but got no facts. Instruction following needed at least 2 layers. Read against stories260K's width of 64, those results predict good grammar, weak knowledge, and consistency that has to come from depth. That is the right profile for authored, state-conditioned game lines, which take their facts from the prompt rather than from the weights.
- **llama2.c** ([README](https://github.com/karpathy/llama2.c)) lists the TinyStories ladder: 260K (dim 64, 5 layers, val loss 1.297), 15M (1.072), 42M (0.847), 110M (0.760). The [stories260K model card](https://huggingface.co/karpathy/tinyllamas/blob/main/stories260K/readme.md) gives its recipe: 512-token custom tokenizer, batch 128, lr 1e-3, 100K iterations, dropout 0.05, 4 KV heads ("2X multiquery"). It also notes that greedy sampling is repetitive.
- **MobileLLM** (Liu et al., ICML 2024, [2402.14905](https://arxiv.org/html/2402.14905)) is the main evidence for deep-and-thin designs below 1B. At 125M, about 30 layers at width 512 beat shallower models, and models with fewer than 10 layers did poorly. Depth added 0.9 points of zero-shot accuracy at 125M and 1.1 at 350M. Tying input and output embeddings saved 16M of 135M parameters (11.8%) for a 0.2-point loss, which extra depth recovered. SwiGLU added 1.3 points at both sizes. GQA with 3 KV heads for 9 query heads added 0.4, and cutting 16 KV heads to 4 kept accuracy comparable. *Immediate block-wise layer sharing* (run each block twice in a row) added 0.4 to 0.6 points at zero parameter cost, and two repeats captured most of the benefit. The paper prefers the immediate repeat because the block's weights are still in SRAM cache. On a 6502 nothing is cached and every pass costs full cycles. Layer sharing therefore buys ROM, not speed. That is the reverse of the scarcity on this console.
- **ALBERT** (Lan et al., arXiv 2019, [1909.11942](https://arxiv.org/abs/1909.11942); PDF read) introduced factorized embeddings and cross-layer parameter sharing. ALBERT-large has 18M parameters against BERT-large's 334M. All-shared parameters cost 1.5 average points at embedding size 128 and 2.5 at 768.
- **SmolLM2** (Ben Allal et al., arXiv 2025, [2502.02737](https://arxiv.org/abs/2502.02737)) is a 1.7B model trained on about 11T tokens with staged, ablation-tuned data mixtures. It built new datasets because existing ones were too small or too noisy. What carries over is the method, small-scale data ablations, rather than the scale.
- **Super Tiny Language Models** (Hillier et al., arXiv 2024, [2405.14159](https://arxiv.org/abs/2405.14159)) proposes byte-level tokenization with pooling and weight tying for 10M to 100M models. The abstract reports targets and plans, not results. Cite it as a direction only.
- **BabyLM 2023 findings** (Warstadt et al., CoNLL 2023, [2504.08165](https://arxiv.org/abs/2504.08165)): under fixed small data budgets, more than 30 submissions found that LTG-BERT architectures, shorter training sequences and distillation from a pretrained teacher worked well. Curriculum learning, the most common approach, was "largely unsuccessful".
- **Data versus size.** Chinchilla (Hoffmann et al., arXiv 2022, [2203.15556](https://arxiv.org/abs/2203.15556)) argues that parameters and training tokens should scale equally under a fixed training compute budget. Here training compute is nearly free. The binding constraint is inference cycles, so the sensible regime is heavy overtraining of a small model, as SmolLM2 did at 1.7B.

**Below 1M parameters.** No opened source maps depth, width and vocabulary in this range for language. TinyStories ([2305.07759](https://arxiv.org/abs/2305.07759)) gives the nearest qualitative map. The Game Boy and NES projects in 2.7 supply most of the remaining data points. This gap is the strongest reason to run our own sweep (Experiment 4).

### 2.2 Architecture under a cycle budget

- **Grouped and multi-query attention.** MQA (Shazeer, arXiv 2019, [1911.02150](https://arxiv.org/abs/1911.02150)) shares one K/V across all heads to cut decode memory traffic with minor quality loss. GQA (Ainslie et al., EMNLP 2023, [2305.13245](https://arxiv.org/abs/2305.13245)) interpolates between MQA and full multi-head attention and gets close to multi-head quality. On the 6502, fewer KV heads shrink the K/V projections and the PRG-RAM per position. Score and value MACs per position equal the *query* width regardless of KV heads. The per-head softmax work scales with the *number of query heads* (section 4.1).
- **Weight tying.** Press and Wolf (EACL 2017, [1608.05859](https://arxiv.org/abs/1608.05859)) report lower perplexity with tied input and output embeddings. stories260K already ties them [repo].
- **Recurrent and linear-time alternatives.** Linear attention can be computed as an RNN with O(N) cost (Katharopoulos et al., ICML 2020, [2006.16236](https://arxiv.org/abs/2006.16236)). RWKV (Peng et al., arXiv 2023, [2305.13048](https://arxiv.org/abs/2305.13048)) claims constant compute and memory per token during inference. Mamba (Gu and Dao, arXiv 2023, [2312.00752](https://arxiv.org/abs/2312.00752)) uses input-dependent selective state spaces with linear scaling. minGRU and minLSTM (Feng et al., arXiv 2024, [2410.01201](https://arxiv.org/abs/2410.01201)) strip gates so training parallelizes. For short game replies the per-token cost advantage is the *removal of the per-position attention term*, which section 4.1 shows is large here. The model also has fixed state, with no KV growth, so a persona's state is a few hundred bytes of battery RAM.
- **Early exit.** CALM (Schuster et al., NeurIPS 2022, [2207.07061](https://arxiv.org/abs/2207.07061)) reports up to 3x speedups from per-token early exit. To fill skipped layers it copies the last computed hidden state upward, and copying projected K/V instead "caused a significant drop" (to 23.02 ROUGE-L). On a cartridge, an exited token still needs K/V for the skipped layers, so savings are smaller than the skipped MACs. A recurrent model avoids this problem.
- **Token-routed experts (prior art, not a paper).** elya-nes routes 8 FFN experts per layer through a 64-byte table keyed on token ID. It streams 102,400 weights per token from 446,464 stored. Validation loss falls from 1.3766 nats/char (dense, exact normalizer) to 1.1915 (8 experts) at about the same cycles per token ([elya-nes README](https://github.com/Scottcjn/elya-nes)). chatgbc uses 4 experts with one active ([chatgbc](https://github.com/crashtheuniverse/chatgbc)). This is the cleanest published case of trading cheap ROM for capacity without spending cycles.

### 2.3 Tokenizers for tiny domains

- Tao et al. (NeurIPS 2024, [2407.13623](https://arxiv.org/abs/2407.13623)) fit compute-optimal vocabulary size from 33M to 3B parameters and find that it grows with model size and compute. By that logic tiny models want small vocabularies. The paper's validated numbers are at 3B, so the small end must be measured.
- ByT5 (Xue et al., TACL 2022, [2105.13626](https://arxiv.org/abs/2105.13626)) shows byte-level models are competitive and more robust to noise and spelling. The price is longer sequences. On a console the length cost is direct: every extra token is a full forward pass.
- Karpathy reports that a 4,096-token TinyStories tokenizer gives about the same sequence length as Llama 2's 32,000 ([llama2.c](https://github.com/karpathy/llama2.c)). A domain-trained BPE compresses its domain far better than its size suggests.
- Seance uses a 4,096-word vocabulary with class-factored output: 64 classes, then 64 words within the class ([FAQ](https://www.bxfoundry.com/seance_nes/faq.html)). elya-nes uses 64 symbols, characters plus 64 BPE slots. BitNet6502 uses 27 characters ([repo](https://github.com/MattBeton/BitNet6502)). chatgbc uses a 1,024-piece BPE.
- **Implication [derived].** The classifier costs V x d MACs per generated token. The number of forward passes per line equals tokens per line. Seconds per line = tokens per line x seconds per token. That product is the quantity to minimize, not either factor alone. The display font also caps the base alphabet: a character the CHR font cannot draw is useless to the player. A domain BPE built on the font's glyph set, with every glyph kept as a fallback symbol, guarantees coverage without the 256 byte tokens that byte fallback would need.

### 2.4 Quantization for integer-only hardware

- **Integer-only inference.** Jacob et al. (arXiv 2017, [1712.05877](https://arxiv.org/abs/1712.05877)) co-design an integer-only inference scheme with a training procedure that preserves accuracy. I-BERT (Kim et al., ICML 2021, [2101.01321](https://arxiv.org/abs/2101.01321)) runs BERT/RoBERTa fully in integers with lightweight approximations for GELU, softmax and LayerNorm, matching or slightly beating full-precision GLUE accuracy. Tokens4NES already does the 6502 version: LUT softmax, SiLU and RoPE, RMSNorm via a reciprocal-sqrt LUT, block-float per-row scales [repo, docs/math.md].
- **PTQ.** GPTQ (Frantar et al., ICLR 2023, [2210.17323](https://arxiv.org/abs/2210.17323)) quantizes to 3 to 4 bits one-shot with little loss, with reasonable accuracy reported at 2-bit or ternary. stories260K's per-row int8 PTQ already measures 96.67% teacher-forced top-1 and 0.0048 nats mean KL [repo].
- **QAT.** LSQ (Esser et al., ICLR 2020, [1902.08153](https://arxiv.org/abs/1902.08153)) learns the quantizer step size with the weights and reports that 3-bit networks reach full-precision ImageNet accuracy.
- **Ternary.** BitNet b1.58 (Ma et al., arXiv 2024, [2402.17764](https://arxiv.org/html/2402.17764)) trains {-1, 0, +1} weights with absmean scaling and 8-bit activations. It matches full precision only "starting from a 3B size". At 700M perplexity is 12.87 against 12.33. Nielsen and Schneider-Kamp ([2407.09527](https://arxiv.org/abs/2407.09527), accepted at DeLTA) study 100K to 48M parameters and get state-of-the-art small language models with ternary QAT *when hidden sizes are doubled*. Working assumption: at our scale ternary roughly costs a 2x wider model. Ternary only pays where its per-weight cycle saving exceeds the extra width (section 4).
- **This repository's ternary kernel [repo].** The packed-head experiment in docs/math.md measures a 512x64 head: 1,581,510 cycles as signed bytes and 864,457 with the four-trit lookup, 48.3 and 26.4 cycles per weight including table build. At width 172 the lookup costs 25.4 cycles per weight.
- **Matching 6502 arithmetic in training.** elya-nes states that its trainer's forward pass matches the 6502's and that decoded trainer weights equal the ROM stream (max |dW| = 0). chatgbc keeps a "bit-exact integer twin" ([chatgbc](https://github.com/crashtheuniverse/chatgbc)). BitNet6502 uses fake quant with a straight-through estimator ([repo](https://github.com/MattBeton/BitNet6502)). Every published retro project that trains its own model converges on the same pattern: the training graph's forward pass must equal the cartridge's integer forward pass.

### 2.5 Distillation, constrained decoding, decoding at seconds per token

- **Distillation.** Hinton et al. (arXiv 2015, [1503.02531](https://arxiv.org/abs/1503.02531)) compress an ensemble's knowledge into one model. Sequence-level KD (Kim and Rush, EMNLP 2016, [1606.07947](https://arxiv.org/abs/1606.07947)) trains on the teacher's decoded outputs. It "appear[s] to remove the need for beam search", and the student ran about 10x faster than the teacher, +4.2 BLEU greedy over an undistilled baseline. Greedy decoding is the cartridge default, so this fits well. MiniLLM (Gu et al., ICLR 2024, [2306.08543](https://arxiv.org/abs/2306.08543)) argues for reverse KL so students avoid the teacher's low-probability regions. BabyLM ([2504.08165](https://arxiv.org/abs/2504.08165)) also found distillation useful at small data. Seance trained on about 95,000 dialogues written by gpt-oss-120b, with half its target from its own larger model ([FAQ](https://www.bxfoundry.com/seance_nes/faq.html)).
- **Constrained decoding.** Willard and Louf (arXiv 2023, [2307.09702](https://arxiv.org/abs/2307.09702)) compile regex/CFG constraints into an FSM index over the vocabulary with little overhead. Geng et al. (EMNLP 2023, [2305.13971](https://arxiv.org/abs/2305.13971)) show that grammar-constrained decoding, including input-dependent grammars, beats unconstrained LMs without finetuning and sometimes beats finetuned models. On a cartridge a mask is a ROM bitset or trie walk applied before the existing argmax. The repository already measured 0/1 valid JSON unconstrained and 4/4 constrained tool dispatch [repo, docs/harness-and-evals.md].
- **Retrieval.** kNN-LM (Khandelwal et al., ICLR 2020, [1911.00172](https://arxiv.org/abs/1911.00172)) interpolates an LM with nearest-neighbor retrieval and helps most on rare patterns and domain shift. For games, an authored-line table is the degenerate datastore.
- **Speculative decoding** (Leviathan et al., ICML 2023, [2211.17192](https://arxiv.org/abs/2211.17192)) gets 2x to 3x speedups because a parallel accelerator verifies several draft tokens in about the time of one. docs/next-frontier.md already notes that a scalar 6502 pays k passes to verify k tokens. At most, batched verification can share the per-row and per-column bookkeeping in section 4.1, so the gain is bounded by that overhead fraction.

### 2.6 Evaluation

The Pile (Gao et al., arXiv 2020, [2101.00027](https://arxiv.org/abs/2101.00027); PDF read) defines bits per UTF-8 byte as BPB = (L_T / L_B) x loss / ln 2. It prefers BPB because it is invariant to tokenization. That property matters here because candidate tokenizers differ. TinyStories ([2305.07759](https://arxiv.org/abs/2305.07759)) grades with GPT-4 on grammar, consistency and creativity. Any LLM-judge must be calibrated against blind human ratings before its scores count.

### 2.7 Prior art on retro hardware

| Project | Model | Measured |
|---|---|---|
| [elya-nes](https://github.com/Scottcjn/elya-nes) (NES, MMC5) | Ternary transformer, 4-bit activations, 8-bit accumulator, 64-symbol vocab, context 20, 8 token-routed FFN experts; 446,464 ternary weights stored, 102,400 streamed | 1,134,432 mean cycles/token (0.634 s); 2,432/2,432 tokens exact vs host; 1.1915 nats/char val; Mesen agrees with MAME cycle counts; QAT on TinyStories |
| [Seance](https://www.bxfoundry.com/seance_nes/faq.html) (NES, MMC3) | Word-level GRU, 176 units, about 405K params, ternary recurrent weights, 4-bit embeddings, 4,096 words, class-factored output | 1.1 to 1.2 s per word; bit-exact vs Python in MAME; run on a real NES via flash cart. Its 5-layer transformer variant needs an FPGA vector engine, which this project forbids |
| [chatgbc](https://github.com/crashtheuniverse/chatgbc) (Game Boy Color, MBC5) | 3-layer minGRU, dim 64, 4 FFN experts (1 active), ternary with power-of-two row scales, 1,024 BPE, 374K params | 0.46 s/token by hardware timers; 1.126 bits/char vs 1.123 fp32; real-hardware capture reported |
| [BitNet6502](https://github.com/MattBeton/BitNet6502) (BBC Micro, Apple II) | Mamba-style SSM, ternary, int8 activations, 27 characters, 32 KB RAM | Byte-exact vs Python under sim65; no speed or loss published |
| [llama2.c64](https://github.com/ytmytm/llama2.c64) (C64 + 2 MB REU) | stories260K in float | Same output as llama2.c; about 8 minutes per token by its own estimate |
| [Transformers on retro consoles](https://hackaday.io/project/206401-transformers-on-retro-game-consoles) (Hackaday) | Same author as elya-nes; ports to SNES, Genesis, N64, GBC | Mix of emulator and real-hardware figures with published corrections |

**Pattern.** The fastest projects run 1 to 2 orders of magnitude faster than Tokens4NES stock (0.46 to 1.2 s against 15 to 22 s per token). All of them use custom, co-designed models: ternary weights, a recurrence or a short context, tiny or factored vocabularies, and token-routed experts. None of them publishes a comparison against authored-line retrieval or an n-gram model on a game task. That missing control is where this project can contribute.

## 3. What dominates cycles today [repo, derived]

Measured 70-token SXROM run (docs/harness-and-evals.md 2.1): attention block (QKV, RoPE, GQA, Wo) 46.7%, FFN 43.6%, LM head 7.6%, NMI 4.18%. Mean 21.87 s/tok, so about 39.1M cycles per token.

- FFN: 0.436 x 39.1M / 165,120 MACs = **103 cycles per MAC in situ**. LM head: 0.076 x 39.1M / 32,768 = **91 cycles per MAC**. The T0 kernel measures 64.45. Roughly 30 to 40% of matvec time therefore goes to work other than the multiply-accumulate itself: per-row rescale and requantization, per-column stub patching, bank switches, SwiGLU.
- Per cached position: SXROM rises from 17.68 s/tok (bank 0, positions 1 to 11) to 26.02 s/tok (bank 3, positions 60 to 69). (26.02 - 17.68) / about 58.5 positions = **0.143 s, about 255K cycles, per cached position per generated token** over 5 layers. Only 640 x 64.45, about 41K cycles, of that is score and value MACs. The rest is per-(layer, head, position) work: exp LUT, normalization, block-float alignment and PRG-RAM bank switching. Divided across 5 layers x 8 heads, that is about **5,350 cycles per head-position** beyond the MACs. MMC5: (17.65 - 12.48) / 58.5 = 0.088 s per position, about 3,300 cycles per head-position.

**Consequence.** Context length and query-head count are first-class costs on this console. At 24 cached positions, stock pays about 6.4M cycles (3.6 s on SXROM) per token for attention bookkeeping alone. Cutting 8 query heads to 2 removes most of it without touching weight MACs.

## 4. Cost model for candidate geometries

### 4.1 Model [estimate, calibrated on the measurements above]

    W      = V*d + L*(2*d*q + 2*d*kv + 3*d*h)      weight MACs per token (q = heads*head_dim)
    P(t)   = L*(2*q*c_k + H*c_h)*(t+1)             attention per token at position t
    cycles = (W*c_w + P(t)) / 0.958                  0.958 = 1 - measured NMI share
    s/tok  = cycles / 1,789,773
    KV B/pos = L*(2*kv + 4)                          matches the repo's 340 B/pos for stock
    ROM bytes ~= W (int8) + 2 bytes per row (scales) + LUTs

SXROM: c_w = 111 all-in cycles per weight MAC (calibrated so stock positions 1 to 11 reproduce 17.68 s), c_k = 64.45, c_h = 5,350. MMC5: c_w = 78.8, c_k = 46 (docs/math.md estimate), c_h = 3,300. Ternary weights (superseded by Wave 81 / [#149](https://github.com/pueo-labs/Tokens4NES/issues/149)): the initial pre-Wave-76 row-major estimate was c_w = 25.4 + 46.5 = 72 to 73 on SXROM; with the measured Wave 81 group-major 3-trit / 4-trit lookup fits and Wave 80 `matvec_rescale_rows` in [docs/cost-model.md](../cost-model.md#group-major-ternary-op-fit-and-candidate-predictions-149), all-in ternary cost at `cn1` is **21.1 cycles/weight on SXROM and 19.0 on MMC5** (`14.9` with a shift-only rescale lower bound), and `cn1` ternary-FFN clears E5's `1.3x` speedup bar on both mappers (`1.40x` SXROM, `1.33x` MMC5 [predicted]). Check: stock on MMC5 at t = 24 predicts 14.3 s against a measured 15.08 s mean over 70 tokens (mean position about 35). The model is good to roughly 10% on the geometry it was fitted on. It extrapolates poorly to narrow models, whose rows-per-MAC ratio is higher. That is why Experiment 1 exists.

### 4.2 Candidates at t = 24 (a typical prompt plus reply)

| Candidate | V | d | L (unique) | heads x hd / KV width | FFN h | W (MACs/tok) | head % | FFN % | ROM weights | KV B/pos (max ctx in 28,560 B) | SXROM s/tok | MMC5 s/tok |
|---|---:|---:|---|---|---:|---:|---:|---:|---:|---|---:|---:|
| A stories260K | 512 | 64 | 5 | 8x8 / 32 | 172 | 259,328 | 12.6 | 63.7 | 259,328 | 340 (84) | 20.5 | 14.3 |
| B A with V=256 | 256 | 64 | 5 | 8x8 / 32 | 172 | 242,944 | 6.7 | 68.0 | 242,944 | 340 (84) | 19.5 | about 13.5 |
| C deep-thin | 256 | 48 | 8 | 6x8 / 16 | 128 | 208,896 | 5.9 | 70.6 | 208,896 | 288 (99) | 18.0 | n/c |
| D shared 3 blocks x2, MQA | 256 | 64 | 6 (3) | 4x16 / 16 | 172 | 275,968 | 5.9 | 71.8 | 146,176 | 216 (132) | 20.5 | n/c |
| E fast, 2 heads | 256 | 48 | 4 | 2x24 / 24 | 128 | 113,664 | 10.8 | 64.9 | 113,664 | 208 (137) | 8.3 | n/c |
| F ternary 2x-wide | 256 | 96 | 6 | 4x24 / 24 | 256 | 605,184 | 4.1 | 73.1 | 151,296 B packed | 312 (91) | 28.7 | n/c |
| G minGRU, no attention | 256 | 64 | 4 | none | 172 | 181,248 | 9.0 | 72.9 | 181,248 | 0 (state 256 B) | 11.7 | n/c |
| H tiny | 128 | 32 | 4 | 2x16 / 16 | 96 | 53,248 | 7.7 | 69.2 | 53,248 | 144 (198) | 4.3 | n/c |
| **cn1 (proposal, 6)** | 256 | 64 | 4 | 2x32 / 32 (MQA) | 128 | 163,840 | 10.0 | 60.0 | 163,840 | 272 (105) | **11.7** | **8.3** |

n/c = not computed. All s/tok values are **[estimate]**. Worked example for cn1: per layer 2*64*64 + 2*64*32 + 3*64*128 = 8,192 + 4,096 + 24,576 = 36,864. Times 4 layers plus 256*64 = 163,840. SXROM: 163,840 x 111 = 18.19M. Attention 4 x (2*64*64.45 + 2*5,350) x 25 = 1.89M. (18.19M + 1.89M) / 0.958 = 20.96M cycles = 11.7 s.

### 4.3 What the table says

1. **FFN dominates weight MACs (60 to 73%).** The FFN ratio h/d is the main dial. Token-routed experts keep FFN cycles fixed while multiplying FFN capacity with ROM. cn1 with 2 experts stores 262,144 weight bytes, the same ROM as stock, at the same cycles as dense cn1.
2. **Vocabulary is a secondary per-token cost** (6 to 13%) but a primary *per-line* cost through tokens per line. Halving V saves under 7% per token. A domain tokenizer that cuts tokens per line by 30% saves 30% per line.
3. **Layer sharing saves ROM, not cycles** (D). Use it only if ROM is the binding constraint for a particular game.
4. **Ternary at 2x width (F) and equal width (`cn1`) after Wave 81 / #149.** With the pre-Wave-76 row-major estimate (`c_w = 72`), F was projected at 28.7 s and equal-width ternary `cn1` at about 8.0 s. Under the measured Wave 81 group-major lookup fits in [docs/cost-model.md](../cost-model.md#group-major-ternary-op-fit-and-candidate-predictions-149) (`<= 0.76%` held-out CV on both mappers), all-ternary `cn1` drops to `5.37 s` SXROM / `4.43 s` MMC5 (`4.77` / `4.03 s` with shift-only rescale), ternary-FFN `cn1` reaches `7.33 s` (`1.40x`) SXROM / `5.68 s` (`1.33x`) MMC5 (clearing E5's `1.3x` gate), and 2x-wide F drops to `13.29 s` SXROM / `11.19 s` MMC5 [predicted]. Quality at `d = 64` still awaits E5 QAT training.
5. **Removing attention** (G) saves the per-position term entirely and frees PRG-RAM. A recurrent model needs no context cap, and its per-persona state fits in battery RAM.
6. **Head count** is the cheapest lever stock leaves on the table: E and cn1 use 2 query heads.

## 5. Ranked program of falsifiable experiments

Shared protocol: frozen train/dev/test splits per game job, split by state family as in docs/nes-student.md, with hashes recorded. Every on-cart number carries its parity tier (T1/T2) beside it. Three seeds minimum, reported per seed. Equal-cost comparison means each system is plotted at seconds per completed line on both mappers, or compared at a matched budget of seconds per line and ROM bytes.

Mandatory controls in every quality experiment:
- **(c1)** stock stories260K, and the existing stock-initialized student;
- **(c2)** authored-line retrieval: a state-keyed table, plus a keyword-overlap ranker for free-text prompts;
- **(c3)** an n-gram LM over the candidate tokenizer with modified Kneser-Ney smoothing, hashed and quantized to one byte per log-prob, packed into the same ROM bytes as the neural candidate. It runs through the same decoder, mask and trie.

**E1. Calibrate the cycle model and audit the 35% overhead (prerequisite).** Add phase counters to the Rust NES emulator for rows, columns, bank switches, head-positions and LUT calls. Fit cycles = a*MACs + b*rows + c*columns + d*head_positions + e*bank_switches. Fit on stock and 3 synthetic geometries (random weights are enough), then predict 2 held-out geometries. *Pass:* prediction within 10% on both mappers. *Kill/redirect:* if per-row or per-column terms explain over 25% of matvec time, run a kernel-overhead sprint before any architecture work, because it speeds up every model, stock included.

**E2. Do game jobs need a generative model at all?** Use the frozen panels that exist (Low Water scenes, Midnight Signal transmissions, guide answers), plus one free-text panel that has no authored answer. Run c1, c2 and c3. *Metrics:* exact authored line, task success (correct state facts in the line), held-out BPB, blind human acceptability. *Kill:* for any job class where c2 or c3 is within the 95% CI of the best neural system, ship retrieval or n-gram for that job and stop neural work on it. Expect retrieval to win closed-state jobs, as the Low Water authored lookup already scores 160/160. The neural case rests on the free-text and novel-combination panels.

**E3. Tokenizer sweep.** A Rust BPE trainer over the game corpus, with base symbols = the CHR font's glyph set and V in {64, 128, 256, 512}, against tok512. *Metrics:* tokens per line, BPB (tokenizer-invariant per [2101.00027](https://arxiv.org/abs/2101.00027)), and predicted then measured seconds per line. *Kill:* if tok512 is within 5% of the best on seconds per line at equal BPB, keep tok512 and skip tokenizer migration.

**E4. Geometry search at a fixed cycle budget.** Grid: d in {32, 48, 64, 96}, L in {2..8}, query heads in {1, 2, 4, 8}, KV heads in {1, 2}, h/d in {1.5, 2, 2.7}, experts in {1, 2, 4}, context in {32, 64}. Pretrain on TinyStories, then train on game corpora. Rank by held-out BPB against E1-predicted cycles. Build the top 3 Pareto points as cartridges. *Pass:* a candidate reaches equal or better held-out BPB and exact-line rate than the stock-initialized student at 60% or less of its seconds per line. *Kill:* no such point exists. Then the "custom is better" assumption is false at this scale, and the project keeps stories260K plus fine-tuning.

**E5. QAT matched to 6502 arithmetic versus PTQ.** Same cn1 geometry, three arms: float then fixed-rule PTQ (today's pipeline); QAT with the integer twin (6.3); ternary-FFN QAT with the lookup kernel. *Metrics:* float-to-integer KL, teacher-forced top-1, exact lines on cart (T2), cycles. *Kill:* drop QAT if it gains under 2 exact lines per 160 and does not reduce KL beyond seed spread. Drop ternary unless it is at least 1.3x faster at no worse BPB.

**E6. Constrained decoding with trie early stop and ROM KV prefixes.** Use a per-state output grammar, a trie of allowed lines and slot fillers, and stop when the trie prefix is unique: the remaining tokens are printed with no forward passes. Precompute persona-prefix KV at build time and copy it from ROM, extending the existing `RKV1` 3.60x prefill result to ROM-resident prefixes. *Metrics:* seconds to first visible character, seconds to completed line, malformed rate, mask cycles per token. *Kill:* mask and trie cost over 3% of token cycles, or a completed-line speedup under 1.3x on the panels.

**E7. Distillation versus authored-only data.** Use sequence-level KD (greedy teacher outputs, [1606.07947](https://arxiv.org/abs/1606.07947)) from an open-weight teacher whose license allows training on outputs, against authored-only data and a token-level KD arm. *Metrics:* blind pairwise human preference (Bradley-Terry, preregistered, at least 200 judged pairs per job, order randomized, raters see the game state and not the system), plus exact facts. *Kill:* no preference gain beyond the CI, or fact errors rise.

**E8. Recurrent versus attention at equal cycles.** minGRU (G) against cn1 at equal predicted s/tok, on lines of 32 tokens or fewer and a multi-turn panel that needs cross-turn memory. *Kill:* the recurrent model is worse on BPB by more than 0.05 at equal cycles and gives no PRG-RAM benefit a game needs.

## 6. Proposal: the first custom model (cn1) and its Rust tooling

**Model cn1 [proposal, estimates].**
- Glyph-based domain BPE, V = 256, every font glyph kept as a fallback symbol.
- d = 64, 4 layers, 2 query heads of width 32, 1 shared KV head (MQA), SwiGLU h = 128, tied classifier, RMSNorm, RoPE.
- Context cap 64.
- int8 per-row block-float weights, Q4.11 residual and the existing LUTs, so the 6502 kernels change only in head geometry.
- Cost: about 164K weight MACs per token, about 11.7 s SXROM and 8.3 s MMC5 at t = 24 against 20.5 and 14.3 for stock. That is about 1.75x per token before tokenizer savings.
- ROM: about 170 KB with scales. KV 272 B/pos.
- Variant cn1-x2: 2 token-routed FFN experts at the same cycles and stock ROM.
- Training: TinyStories pretraining (the stories260K route already shows warm-start beats scratch, 138 vs 52 exact lines in docs/nes-student.md), then game corpora with completion-only loss, then QAT.

**Tooling, all Rust in `tools/tokens4nes-cli`, no new dependencies required:**
1. **Geometry manifest.** Replace the converter's fixed-geometry check with a validated manifest: d, L, heads, KV heads, head_dim, h, V, experts, context. Each field is bounded by what the kernels support, such as head_dim a multiple of 8 and RAM layout limits. Fail closed on anything outside those bounds. Stock stays the default and keeps its hashes.
2. **`foundry tokenizer`.** A BPE trainer over a JSONL corpus with a fixed base alphabet read from the CHR font table. It emits a tok-format file plus a report of tokens per line and BPB.
3. **`foundry cost`.** The E1-fitted cycle and ROM/RAM model, shared by the search and printed in every manifest next to its parity tier. Its residuals against emulator runs go into CI as a receipt.
4. **`foundry search`.** A grid or successive-halving search over geometries that trains short runs, scores BPB on dev, and keeps the Pareto set by `foundry cost`.
5. **Integer twin for QAT.** A training forward pass that, in QAT mode, calls the same Rust integer routines as `ref_model.rs`: per-row block-float weight rounding, activation block scales, Q4.11 residual clamps, and the exp, SiLU and rsqrt LUTs. Gradients pass by straight-through estimation, with LSQ-style learned scales where a scale is free, mapped back to the block-float exponent and mantissa at export. CI invariant: the twin's logits equal `ref_model.rs` bit-for-bit on the panel, and `ref_model.rs` equals the cartridge (T2). This is the pattern elya-nes and chatgbc report, made a gate.
6. **Baselines as first-class builds.** `foundry ngram` (KN-smoothed, ROM-budgeted) and `foundry retrieve` (authored table plus ranker) emit receipts in the same schema as neural students, so E2 and every later experiment compare like with like.

## 7. Risks

- **Small data, small model.** Game corpora are thousands of lines. Overfitting can pass exact-line tests and fail on novel states. Mitigations are family-held-out splits and the free-text panel.
- **Retrieval may simply win.** That is a valid outcome. E2 is ranked second so the project learns it early.
- **Cost-model extrapolation.** Narrow models have more rows and columns per MAC. Until E1 passes, treat every s/tok in section 4 as an estimate. Do not quote speed numbers without the parity tier and status beside them.
- **Kernel generality.** New head widths, MQA and experts touch `forward.inc`, the RAM layout and RoPE tables. That needs a math.md update with bounds in the same PR and full T0 to T3 parity on both mappers.
- **Teacher licensing and provenance.** Distilled text inherits the teacher's terms. Record version, seed and license per the existing data rules. Distillation is optional, not on the critical path.
- **Human evaluation cost and bias.** Small rater pools and an author-rater overlap would compromise E7. Preregister and keep raters blind.
- **Ternary below 1M parameters.** The small-model evidence ([2407.09527](https://arxiv.org/abs/2407.09527)) needed doubled width. The NES prior art used ternary successfully but never reported a matched int8 control.
- **Losing the reference.** Custom models must not displace stories260K as the parity reference. Keep the stock build and its hashes untouched.
