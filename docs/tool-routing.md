# NES Chat Tool Routing and Intent Classifier

Versioned Rust reference (`tokens4nes.tool-routing.v1`) and 330-byte quantized int8 intent classifier for NES chat calculator, card lookup and note-reading calls ([#138](https://github.com/pueo-labs/Tokens4NES/issues/138)).

## Bounded arithmetic contract

- **Input operands:** `0..=99` (two-digit non-negative integers fitting the 26-character NES composer).
- **Committed results:** `0..=255` (one unsigned byte per thread in 6502 RAM).
- **Ordered operations:** addition, subtraction (`SUBTRACT 3 FROM 10` = `7`, `3 MINUS 10` = underflow refusal), multiplication, division with remainder (`HALF OF SEVEN` = `3 R1`, zero divisor refused), and `DOUBLE THAT` using the active thread's last confirmed number only (empty thread returns `MissingContext`).
- **Scratch vs commit:** calculations run in scratch first; cancellation or a draft edit before commit discards the pending result and leaves the thread unchanged.

## CLI workflow

```sh
# Fit the 330-byte int8 intent classifier on family-disjoint train traces
cargo t4n tool-route fit build/tool-intent.json --seed 42
cargo t4n tool-route inspect build/tool-intent.json

# Ask a single request and inspect signed integer scores + validated outcome
cargo t4n tool-route ask "HALF OF SEVEN"
cargo t4n tool-route ask "DOUBLE THAT" --last 54

# Compare strict rules vs int8 classifier + strict validator on held-out families
cargo t4n tool-route compare

# Assemble the pure-6502 SXROM intent harness and verify 11/11 bit-exact parity
cargo t4n tool-route cartridge-check
```

## 6502 cartridge parity

[intent_6502.inc](../examples/tool_intent/intent_6502.inc) implements the 64-bit `rotl8-XOR` feature extractor, 5x64 signed int8 dot products with int16 biases (330 bytes total), margin-thresholded argmax and CRC-16 weight check in pure 6502 assembly on SXROM ([rom.s](../examples/tool_intent/rom.s)). `cargo t4n tool-route cartridge-check` verifies 11/11 held-out cases bit-for-bit against Rust (64-bit feature mask, all five signed 16-bit scores and predicted class, ROM `860eba8b957e5f4d`) and verifies that flipping a single weight bit causes the 6502 CRC-16 guard to refuse dispatch on every case.

## Diagnostic gate

The strict rules parser remains the active dispatch control until a learned candidate improves held-out end-to-end accuracy at equal cartridge cost without increasing false calls or permitting unauthorized state changes. CI runs `cargo t4n tool-route check` in `evals` to verify the held-out comparison, four fail-closed host controls (substituted weight digest, stale draft edit, cancelled call and cross-contact isolation), and **dual-mapper 6502 parity** across all 11 held-out cases on both **SXROM** (`examples/tool_intent/rom.s`, ROM `860eba8b957e5f4d`) and **MMC5** (`examples/tool_intent/rom_mmc5.s`, ROM `4cba46a2b0b2374d`) with on-cartridge tampered-weight refusal on both boards.
