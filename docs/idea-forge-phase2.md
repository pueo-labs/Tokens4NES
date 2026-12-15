# Idea Forge Phase 2: QR Round-Trip and Built Cartridge

Closes the loop from an Idea Forge card to a playable NES cartridge ([#82](https://github.com/pueo-labs/Tokens4NES/issues/82)).

## Workflow

1. **Plan and select with titles masked.** `idea_forge::plan` generates ten critic-passing cards from seed `0x4C48` (`RAINY LIGHTHOUSE`). Selection inspects genre, verb, setting, twist and AI fit without relying on drafted titles.
2. **Compact QR v2-L round-trip.** `encode_card_payload` packs the 2-byte seed, 12-byte canonical `Card` and 2-byte CRC-16 into a 37-character alphanumeric string (`T4N1:<32-hex>`). `encode_qr_v2` builds a 25x25 QR Version 2-L matrix with Reed-Solomon error correction over GF(256) and mask 0; `decode_qr_v2` unmasks the matrix, checks the 10 Reed-Solomon EC codewords and decodes the exact card back. Flipping any module in the QR matrix or any hex nibble in the payload fails closed.
3. **Build and replay through `game-maker`.** `card_to_game_spec` maps the decoded card into a `GameSpec`, `game_maker::scaffold_game` emits pure ca65 6502 assembly, and `game_maker::verify_game` runs the static 6502 audit, NES 2.0 header and preflight checks, live 4/4 token generation, authored fallback and cancellation under the 2,273-cycle NTSC VBlank budget.

## Reproduce

```sh
cargo t4n idea-forge phase2
```

CI runs `cargo t4n idea-forge phase2` inside the `idea-forge` stage on every push. In addition to the host QR matrix and CRC-16 round-trip, it compiles `examples/qr_card/rom.s` (`examples/qr_card/qr_6502.inc`, ROM `361528fafe285e4b`) to render the 25x25 QR v2-L matrix directly on the 6502 to the 2C02 PPU nametable, optically samples the rendered 256x240 RGB24 NES screen pixels (including the white quiet zone), and decodes back the exact `T4N1:` card payload through Reed-Solomon error correction before building the game cartridge.
