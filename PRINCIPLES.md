# Principles

## Goals

1. **Run a published open checkpoint with zero training.** `stories260K` exactly as released, quantized by a rule written down in [docs/math.md](docs/math.md). If the rule changes, the receipts change with it.
2. **Prove every token.** The cartridge output must match a host integer reference bit for bit, and the integer reference must stay close to the float model by a published, measured margin. No speed number without its parity status next to it.
3. **Real hardware, honestly.** Real-hardware claims are made only after a run on a real console, with the board, mapper chip and flash or EPROM setup written down. Emulator results are labeled as emulator results.
4. **Period hardware only.** MMC1 (SXROM class) or MMC5 (EWROM class). Their capacities are taken from the commercial boards that existed, not from theoretical maxima.
5. **Readable 6502.** One person should be able to read the forward pass end to end. Every kernel has a comment block stating its contract, cycle count and the math it implements.
6. **Cartridge art direction.** Give each game an original palette suited to its setting. Reserve phosphor green and amber for the stock terminal and model inspectors. Keep clues, text and controller focus legible on the actual NES frame.

## Non-goals

- Training, fine-tuning, distillation or "quantization-aware" retraining. Those would make it a different project.
- A chat assistant. It writes tiny stories, slowly, and that is the point.
- Speed records. elya-nes is faster with a model designed for the console; Tokens4NES optimizes only within the constraint of an unmodified open checkpoint.
- Any compute in the cartridge beyond the mapper ASIC.
- Emulator-only shortcuts that would not run on hardware (relying on emulator RAM sizes, unbuilt mapper wirings or timing that real boards do not have).
- Committing weights, ROM images or copyrighted firmware.
