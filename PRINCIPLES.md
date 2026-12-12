# Principles

## Goals

1. **Keep a published open checkpoint as the parity reference.** `stories260K` runs exactly as released, quantized by a rule written down in [docs/math.md](docs/math.md). If the rule changes, the receipts change with it. Models made for the console (students, the picture decoder, the pronunciation model, decision policies) sit beside it, are trained on the host by the Rust model maker, and are held to the same parity tiers.
2. **Prove every token.** The cartridge output must match a host integer reference bit for bit, and the integer reference must stay close to the float model by a published, measured margin. No speed number without its parity status next to it.
3. **Real hardware, honestly.** Real-hardware claims are made only after a run on a real console, with the board, mapper chip and flash or EPROM setup written down. Emulator results are labeled as emulator results.
4. **Period hardware only.** MMC1 (SXROM class) or MMC5 (EWROM class). Their capacities are taken from the commercial boards that existed, not from theoretical maxima.
5. **Readable 6502.** One person should be able to read the forward pass end to end. Every kernel has a comment block stating its contract, cycle count and the math it implements.
6. **Cartridge art direction.** Give each game an original palette suited to its setting. Reserve phosphor green and amber for the stock terminal and model inspectors. Keep clues, text and controller focus legible on the actual NES frame.
7. **A custom model has to earn its place.** A model made for the console ships only when held-out evals show it does its game job better than the stock checkpoint and an authored control at the same cartridge cost. Every game keeps an authored path that works with the model off.

## Non-goals

- Learning during play. The console runs inference only; training happens on the development computer.
- Retraining or modifying the stock reference. `stories260K` stays as published so the parity receipts keep meaning the same thing.
- Custom models that need GPU-scale training for now. They are deferred and tracked as issues labeled `later`.
- A chat assistant. It writes tiny stories, slowly, and that is the point.
- Speed records for their own sake. elya-nes is faster with a model designed for the console; Tokens4NES reports speed only beside its parity status, and judges its own console models by evals against the stock reference and authored controls.
- Any compute in the cartridge beyond the mapper ASIC.
- Emulator-only shortcuts that would not run on hardware (relying on emulator RAM sizes, unbuilt mapper wirings or timing that real boards do not have).
- Committing weights, ROM images or copyrighted firmware.
