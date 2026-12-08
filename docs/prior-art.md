# Prior art

Checked Dec 7, 2026 (PT) through the GitHub API and the projects' own pages. Star counts and dates change; they are recorded for context only.

## Language models on the NES

| project | what it is | hardware status (its own words) |
|---|---|---|
| [Scottcjn/elya-nes](https://github.com/Scottcjn/elya-nes) (Apache-2.0, 4 stars, pushed Aug 28, 2026) | Byte-level ternary transformer trained for the NES with quantisation-aware training, 446,464 ternary weights on an MMC5 cartridge, 0.634 s per token, verified token-exact against a host reference over 2,432 tokens | "Not yet. The ROM is built and verified under a cycle-exact emulator" ([project page](https://elyanlabs.ai/nes-llm.html)) |
| Seance by BX Foundry ([FAQ](http://www.bxfoundry.com/seance_nes/faq.html)) | A released NES game with a word-level GRU of about 405,000 parameters (ternary recurrent weights, 4-bit embeddings) trained for the game, on MMC3 with 512 KB PRG-ROM; an optional larger transformer runs on an FPGA vector engine inside a flash cartridge | The standard version was "tested in emulators and on a real NES console" with a flash cartridge |
| [erodola/bigram-nes](https://github.com/erodola/bigram-nes) (33 stars, pushed Apr 3, 2026) | Bigram character-name generators embedded in NES ROM hacks | Video of the romhacks "running on real hardware" in its README |

## The same checkpoint on other 8-bit machines

| project | what it is |
|---|---|
| [ytmytm/llama2.c64](https://github.com/ytmytm/llama2.c64) (98 stars) | llama2.c ported to a Commodore 64 with at least a 2 MB RAM expansion, running `stories260K` in float; "returns exactly the same results" as llama2.c; about one token every 8 minutes, by its own estimate |
| [bobbimanners/A2-Tiny-2.1](https://github.com/bobbimanners/A2-Tiny-2.1) (MIT, 4 stars, pushed Nov 28, 2026) | A different 367,000-parameter character model ported to an enhanced Apple IIe with RamWorks memory, signed-byte arithmetic with 24-bit assembly accumulators |

## What is new here

1. **No training, an unmodified open checkpoint.** elya-nes and Seance trained models shaped for the console (ternary weights, custom vocabularies). That is the right call for speed and the wrong one for this project's question: can the NES run a model it was never designed for, exactly as published? ricohlm quantizes `stories260K` by a fixed rule and nothing else.
2. **Standard Llama architecture on the 2A03.** RMSNorm, rotary position embeddings, grouped-query attention and SwiGLU, as in the checkpoint, not a console-specific architecture.
3. **Two-sided parity.** Token-exact against a host integer reference (like elya-nes), and the integer reference measured against the float model by top-1 agreement and KL (like fortransformer against llama.cpp), so the quantization cost is published, not just the arithmetic.
4. **Period mapper chips, no compute in the cartridge.** Seance's larger model relies on an FPGA engine; ricohlm forbids it. The real-hardware goal is a period mapper board, with the flash-cart question decided and written down before the run.
5. **Speed is not the pitch.** At an estimated 10 to 23 seconds per token ricohlm will be slower than elya-nes's 0.634 s. The pitch is fidelity to an open model on 1980s silicon.
