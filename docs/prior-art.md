# Prior art

Checked Dec 8, 2026 (PT) through GitHub, web search, and the projects' own pages. Star counts and dates change; they are recorded for context only.

## Language models on the NES

| project | what it is | hardware status (its own words) |
|---|---|---|
| [Scottcjn/elya-nes](https://github.com/Scottcjn/elya-nes) (Apache-2.0, 4 stars, pushed Aug 28, 2026) | Byte-level ternary transformer trained for the NES with quantisation-aware training, 446,464 ternary weights on an MMC5 cartridge, 0.634 s per token, verified token-exact against a host reference over 2,432 tokens | "Not yet. The ROM is built and verified under a cycle-exact emulator" ([project page](https://elyanlabs.ai/nes-llm.html)) |
| Seance by BX Foundry ([FAQ](https://www.bxfoundry.com/seance_nes/faq.html)) | A released NES game with a word-level GRU of about 405,000 parameters (ternary recurrent weights, 4-bit embeddings) trained for the game, on MMC3 with 512 KB PRG-ROM; an optional larger transformer runs on an FPGA vector engine inside a flash cartridge | The standard version was "tested in emulators and on a real NES console" with a flash cartridge |
| [erodola/bigram-nes](https://github.com/erodola/bigram-nes) (33 stars, pushed Apr 3, 2026) | Bigram character-name generators embedded in NES ROM hacks | Video of the romhacks "running on real hardware" in its README |

## The same checkpoint and related LLMs on other 8-bit machines

| project | what it is | speed / hardware notes |
|---|---|---|
| [gbc-transformer](https://github.com/topics/gameboy) (Game Boy Color, 8 MHz SM83) | Runs the same `stories260K` checkpoint on Game Boy Color using MBC5 flashcart + SRAM KV cache | ~0.0059 tok/s (~169 s/tok) on an 8 MHz SM83; Tokens4NES runs the unmodified `stories260K` checkpoint on a 1.79 MHz 6502 (4.5x slower clock) at **12.0 to 19.2 s/tok** (T2 exact in the Rust NES emulator, from the MMC5 70-token mean to the SXROM five-preset mean; about 9x to 14x faster in pure 6502 assembly) |
| [ytmytm/llama2.c64](https://github.com/ytmytm/llama2.c64) (98 stars) | `llama2.c` ported to a Commodore 64 with at least a 2 MB RAM expansion, running `stories260K` in float | "returns exactly the same results" as `llama2.c`; about one token every 8 minutes, by its own estimate |
| [MattBeton/BitNet6502](https://github.com/MattBeton/BitNet6502) (2 MHz 6502, BBC Micro / Apple II) | Custom-trained tiny ternary (`{-1, 0, +1}`) character-level Mamba/SSM-transformer hybrid inside 32 KB RAM using pure add/subtract 6502 loops | Custom-trained rather than an unmodified Llama checkpoint; strong inspiration for a future V2 6502-co-designed track because constant-state SSM layers avoid O(T) KV-cache growth |
| [bobbimanners/A2-Tiny-2.1](https://github.com/bobbimanners/A2-Tiny-2.1) (MIT, 4 stars, pushed Nov 28, 2026) | A different 367,000-parameter character model ported to an enhanced Apple IIe with RamWorks memory, signed-byte arithmetic with 24-bit assembly accumulators | Demonstrates 24-bit 6502 accumulation on Apple IIe RamWorks |
| [dbreunig/nesformer](https://github.com/dbreunig/nesformer) | The exact inverse: compiles a 6502 NES CPU into Qwen Transformer weights running on a modern GPU | Runs a NES inside a GPU transformer rather than a transformer inside a NES |
| [CTalkobt/sim6502](https://github.com/CTalkobt/sim6502) | 6502 CPU simulator with an MCP server bridge for agent-assisted assembly debugging | Useful tooling pattern alongside `tokens4nes-cli`'s `--json` CLI verbs |

## What is new here

1. **An unmodified open checkpoint as the reference.** `elya-nes`, Seance, and `BitNet6502` trained custom models shaped for 8-bit hardware (ternary weights, custom byte/word vocabularies, or recurrent/SSM states). That is the right call for raw speed and the wrong one for this project's primary question: can a 1985 NES run a standard open Llama checkpoint it was never designed for, exactly as published? Tokens4NES quantizes `stories260K` by a fixed rule and nothing else and keeps it as the parity reference. Since then it has also trained cartridge-fit models on the host (students, the Imagine decoder, the Pip pronunciation model and small policies) that run on the same kernels and must beat the stock checkpoint and an authored control in held-out evals ([platform overview](overview.md)). Console-native language model designs are tracked in [#78](https://github.com/pueo-labs/Tokens4NES/issues/78).
2. **Standard Llama architecture on the 2A03.** RMSNorm, rotary position embeddings, grouped-query attention and SwiGLU, as in the checkpoint, not a console-specific architecture.
3. **Two-sided parity + independent MesenCE 2.2.1 CI.** Token-exact against a host integer reference (like `elya-nes`), measured against the float model by held-out PPL (`5.737 vs 5.721`), top-1 agreement (`96.01%` on 66,296 positions from 300 held-out stories, 95% story-bootstrap interval 95.85% to 96.16%), and KL (`0.006405 nats` on the same set), and verified headless in official MesenCE 2.2.1.
4. **Period mapper chips, no compute in the cartridge.** Seance's larger model relies on an FPGA engine; Tokens4NES forbids it. Every ROM targets commercial SXROM (MMC1) or EWROM (MMC5) boards and stock 2A03 audio (including pure-6502 `$4011` 7-bit DAC speech and 4-channel EDM synthesis).
5. **Designed around the pace, not apologizing for it.** Rather than stopping at a bare hex terminal, Tokens4NES ships 26 NES 2.0 cartridge builds built around a 12 to 19 s/tok rhythm (T2 exact): a 2-act radio mystery (*Midnight Signal*), a cozy multi-day pond game (*TURTLE*), an endless LLM-mutated 2A03 groovebox (*PULSE DECK*), a Mini-Pi on-cart agent studio with D-pad keyboard, `tok512` encoder, `$4011` voice, and live benchmark (*6502 Agent Studio*), plus a reusable 6502 game-AI kit.

## What the agent runners actually do

The Rust [station runner](../tools/tokens4nes-cli/src/agent.rs) restores a KV snapshot for each eligible action, scores an authored phrase, and appends the selected phrase and its fixed observation. The cartridge [Agent Studio dispatcher](../examples/pi_harness/pi_harness.inc) uses the low two bits of a generated token ID to select dice, clock, chime or memory. Both use the upstream `stories260K` checkpoint. A valid dispatch demonstrates that a local model can trigger a bounded cartridge action. To establish intent recognition, replay matched requests with different desired actions, score the actions against a rules control, and count abstentions, incorrect actions and missed deadlines.

## Ideas Worth Adopting for Our V2 Track

- **Ternary arithmetic.** BitNet6502 and elya-nes motivated measuring low-bit layouts. This repository implements its own signed row decoder and four-trit table builder. See the [exact two-mapper comparison](math.md#packed-ternary-head-experiment).
- **From `sim6502` (Host Tooling):** `tokens4nes-cli` already emits machine-readable `--json` telemetry (`doctor`, `inspect`, `rom-check`, `run`, `agent`, `eval`); exposing those verbs behind an optional stdio MCP adapter is a clean future developer-experience addition without touching any ROM code.
