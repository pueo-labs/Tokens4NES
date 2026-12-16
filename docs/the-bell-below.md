# The Bell Below (#140)

A standalone, pure-6502 text-input mystery RPG prototype for stock MMC1 (SXROM) hardware. The bell in a mountain town rings for someone whose name has been scraped out of the register. Explore four rooms, inspect clues, question two disagreeing witnesses, and record what goes on the public sign.

## Build and verify

```sh
cargo t4n bell-below build/bell-below
```

Open `build/bell-below/BellBelow.nes` in MesenCE or on an SXROM flash cartridge. Running `cargo t4n bell-below` without an output directory runs the automated end-to-end controller-pad verification (also wired into `ci evals`).

## Controls

- **Shortcut & Room bar (Focus 0):** `UP`/`DOWN` walks between the four rooms (`0:SQUARE`, `1:HALL`, `2:BELFRY`, `3:STOVE`). `LEFT`/`RIGHT` moves across `LOOK`, `ASK`, `SHOW`, `BAG`, `LOG`. `A` inserts the selected verb into the editable command line.
- **On-screen keyboard (Focus 1):** Press `SELECT` to switch focus between the shortcut bar and the 10x3 keyboard (`A`-`Z`, `_` space, `<` backspace). `A` types a character, `B` erases, `START` submits the command line. Both shortcuts and keyboard typing feed the exact same submitted command buffer.

## Cartridge architecture (`examples/bell_below/`)

- **Deterministic 6502 engine (`bell.inc`):** Owns room location, discovered clue flags (`REGISTER`, `TORN SEAL`, `MAREN`, `ORIN`), inventory, and ending state.
- **Three distinct failure modes (zero penalty):**
  - Unknown word: `UNKNOWN WORD. TRY LOOK/ASK.`
  - Ambiguous target (e.g. bare `ASK`): `WHICH ONE? NAME A CLUE.`
  - Possible but failed action (e.g. `LOOK ROPE` in Square): `NOTHING HAPPENS HERE.`
- **Fact-withholding guard and bounded 6502 int8 question model (`q_intent.inc`):** Asking about or showing the seal before discovering it in the Belfry returns `YOU HAVE NOT SEEN A SEAL.`, and asking about the scraped register before checking the Hall returns `CHECK THE HALL REGISTER.` Once clues are discovered, the on-cartridge 198-byte quantized int8 classifier (3 classes x 64 `rotl8`-XOR features + 3 i16 biases, CRC-16 verified, margin-thresholded argmax) interprets novel player-written two-fact questions (such as `ASK WHY WAX ON BELL` and `ASK WHOSE NAME ERASED`) without relying on exact keyword pairs. Type `MODEL OFF` / `MODEL ON` to compare authored-only fallback against the learned 6502 classifier.
- **Battery SRAM persistence (`BB01` at `$6000..$6009`):** Room, discovered clues, recorded ending, and model toggle persist across power-off/reset with a 2-byte integrity checksum (`sum` + `xor`); damaged saves cleanly recover to fresh defaults.
- **Disagreeing witnesses and endings:** Showing the torn seal or asking a combined two-fact question (`ASK SEAL ROPE`) produces contrasting testimony from Maren (Hall) and Orin (Stove). Recording an ending at the Square (`RECORD MAREN`, `RECORD ORIN`, or `RECORD STRANGER`) updates the public sign, alters witness greetings, and rings a distinct 2A03 Pulse 1 + Triangle bell motif (zero `$4011` PCM writes).

## Verification receipt

`cargo t4n bell-below` (`tools/tokens4nes-cli/src/nes_emu/bell_below.rs`):
- SXROM ROM SHA-256: `9a5e27e93d412a2e` (NES 2.0 preflight passed, zero `$4011` writes).
- Verified via real controller-pad input: unknown word, `B` backspace edit, ambiguous target, fact-withholding guard (authored and learned phrasings), possible-but-failed action, shortcut + keyboard combined entry (`LOOK ` + `REGISTER`), Belfry `LOOK ROPE` clue discovery, `BAG` / `LOG`, `SHOW SEAL` + `ASK SEAL ROPE` + novel unseen phrasings (`ASK WHY WAX ON BELL`, `ASK WHOSE NAME ERASED`) with `MODEL ON` vs `MODEL OFF`, `BB01` cold-reboot SRAM persistence & damaged-SRAM recovery, and both `RECORD ORIN` (timer `168`) and `RECORD MAREN` (timer `225`) endings.
