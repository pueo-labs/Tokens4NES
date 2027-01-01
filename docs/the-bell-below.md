# The Bell Below (#140)

A mystery for one evening, on one NES cartridge. Last night the bell of Upper Venn rang by itself. It rings for the lost, and nobody can say who it rang for, because one line of the town's register has been scraped out. You are the county's clerk. You have until midnight to decide what goes in the book.

The finished cartridge is `examples/bell_below_cart/`. The earlier four-room prototype in `examples/bell_below/` stays as the research fixture for the small question classifier and is described at the end.

## Build, play, check

```sh
cargo t4n bell-cart build build/bell-cart   # writes TheBellBelow.nes
cargo t4n bell-cart check                   # lint, six endings by controller, saves, sound
```

The image is NES 2.0, mapper 1 (SXROM), 512 KiB PRG with 7 of 32 banks in use besides the fixed bank, 8 KiB CHR-RAM, battery-backed PRG-RAM, NTSC. Nothing outside the console is used while playing. See [real-hardware.md](real-hardware.md) for cartridges.

## How to play

| Button | On the verb bar | In a word list | On the letter board |
| --- | --- | --- | --- |
| A | choose | choose | type the letter |
| B | | back | rub out, or leave when the line is empty |
| SELECT | open the letter board | add a second word | finish the word you started |
| START | open the notebook | | say the line |

There are eleven verbs on the bar (LOOK ASK SHOW GO THINK NOTES GIVE TAKE WAIT WRITE RING) and a few more that only work typed: HELP, ACCUSE, STOP, PRAY. Word lists hold only words you have met. The letter board knows the same words: letters that continue one are bright and SELECT completes it. `WHO RANG THE BELL`, `ASK ORIN ABOUT THE BELL` and picking ASK, BELL all run the same rule.

An act takes five minutes. The night runs from eight to midnight, forty-eight turns. Asking the same thing twice, a word the town does not know, and reading your notes cost nothing. NOTES ends with one nudge toward the first thing you have not found.

## Design

- **The case.** Seven places, four people, 36 nouns, 22 facts, 220 authored rules, about 230 dictionary words. Every important fact can be reached at least two ways, so no single missed hour ends a night.
- **Combining.** THINK joins two clues; ASK can hold two words and people answer the pair. Eight in the gate log and nine in the minutes are only numbers until you put them together.
- **Consequences.** Push Maren and she climbs the tower and takes the evidence, or empties the cabinet. Accuse someone and the town cools. Ring the bell and everyone comes to the square. Edda lights the candle only if you brought it.
- **Six endings.** What you write, and what you can support, decides it. A name that you heard but cannot source is refused. Three endings let you write the line on the stone. It stays on the battery and is there on your next night.
- **Reason to return.** The case book on the title screen counts the endings found, and townsfolk half remember a clerk who was here before.

## The townsfolk, and the policy interface

Maren, Orin, Sable and Edda are small bounded agents. Each turn, each one:

1. reads state: the clock, who is where, trust, alarm, what has been said to them;
2. proposes one act from a closed catalog: `STAY WALK TELL SNATCH HIDE KINDLE GATHER`;
3. has it checked by `tool_check`. A refused proposal is recorded and the next one is tried;
4. acts, and remembers the act and its result;
5. is seen doing it only if you are in the room.

TELL passes on every topic the speaker has been asked about, so people will have heard what you have been asking. STOP asks a person to stay put for six turns; a held person proposes nothing.

**The policy is a table of authored rules. It is not a learned model, and nothing here should be described as one.** It sits behind one routine so that something else could take its place (`examples/bell_below_cart/minds.inc`):

```
in    mind = person 0-3. May read st_*, np_* and call has_flag.
      May write only m_tool, m_arg and its own scratch.
call  mind_first once, then mind_next for each further proposal.
out   carry clear: m_tool (0-6) and m_arg hold a proposal.
      carry set:   nothing left to propose. The person stays put.
```

The checks, the tools and the memory do not trust the policy, so a bad one can be dull but cannot break the case. The last eight deeds (turn, person, tool, argument, result) are kept in RAM at `trace` for tests.

## The water

The NES can show a mirror image only by spending tiles on it, and it cannot bend one. This cartridge does neither. On every scanline below the waterline the program writes a complete scroll position (2006, 2005, 2005, 2006, the last write inside horizontal blank), so each line of glass can come from any line of either nametable. Reading lines upward gives a true reflection for free, a sine table bends it, and a ring that spreads from the bank switches lines to the second nametable, where the drowned street stands upright. It is the title, it is a clue, and it is how the case is solved.

| Item | Cost |
| --- | --- |
| Water | one line is 113 2/3 cycles and the loop uses all of it, for 48 lines at the SHORE and 64 on the title |
| CPU while the water shows | the NMI holds the CPU for those lines, so text runs in what is left of the frame |
| Extra tiles | none. Both pictures share 256 tiles |
| VRAM per frame | at most 107 queued bytes, or the palette, never both |

Nothing else may write to the PPU outside the NMI, so a long turn cannot tear the picture.

## Budget

| Part | Bytes |
| --- | --- |
| Nine pictures and two water pictures | about 52,000 in banks 0 to 3 |
| Rules, dictionary, notebook | about 5,600 in bank 4 |
| All text | about 26,000 in banks 5 and 6 |
| Program, sound, score, tables | about 15,500 of 16,378 in the fixed bank |
| Score | five songs, about 1,700 |
| Save | two slots of 136 bytes |

## Saves

The night is saved after every turn to two battery slots in turn. A slot carries a marker, a sequence number and a CRC-16. The marker is cleared first and written last, and PRG-RAM is write protected at all other times. If the newest slot is damaged, the one before it is used. If both are, the cartridge starts a fresh case book.

## What the check proves, and what it does not

`bell-cart check` lints the case (a rule that can never fire is an error), builds the image twice and compares, then plays the built file by controller from cold boot to all six endings in the in-repo core, and again in the Mesen and Nestopia libretro cores when they are installed. A missing core prints `skipped`. In the full cores it also requires that the raster split never lost sprite 0. An altered image whose rules cannot teach the name has to fail.

The in-repo core does not set the sprite 0 flag and draws whole frames, so it proves the rules and saves, not the water. No one has played this on a console, and the music has been measured but not listened to.

---

# The prototype

A standalone, pure-6502 text-input mystery RPG prototype for stock MMC1 (SXROM) hardware. Explore four rooms, inspect clues, question two disagreeing witnesses, and record what goes on the public sign.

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
