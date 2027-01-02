# The Bell Below (#140)

A mystery for one evening, on one NES cartridge. Last night the bell of Upper Venn rang by itself. It rings for the lost, and nobody can say who it rang for, because one line of the town's register has been scraped out. You are the county's clerk. You have until midnight to decide what goes in the book.

The finished cartridge is `examples/bell_below_cart/`. The earlier four-room prototype in `examples/bell_below/` stays as the research fixture for the small question classifier and is described at the end.

## Build, play, check

```sh
cargo t4n bell-cart build build/bell-cart   # writes TheBellBelow.nes
cargo t4n bell-cart check                   # everything below; add quick for fewer random nights
cargo t4n bell-cart truth 400000            # only the random nights that test every line
cargo t4n bell-cart search wide             # only the search for ways to the best ending
```

The full check takes about a quarter of an hour of processor time. The CI stage and `all` run the quick one: a tenth of the random nights and a narrower search, with everything else the same.

The image is NES 2.0, mapper 1 (SXROM), 512 KiB PRG with 9 of 32 banks in use besides the fixed bank, 8 KiB CHR-RAM, battery-backed PRG-RAM, NTSC. Nothing outside the console is used while playing. See [real-hardware.md](real-hardware.md) for cartridges.

## How to play

| Button | On the verb bar | In a word list | On the letter board |
| --- | --- | --- | --- |
| A | choose | choose | type the letter |
| B | | back, or let go of the rope | rub out, or leave when the line is empty |
| SELECT | open the letter board | add a second word | finish the word you started |
| START | open the notebook | | say the line |

There are eleven verbs on the bar (LOOK ASK GO RING THINK NOTES, then SHOW GIVE TAKE WAIT WRITE) and a few more that only work typed: HELP, ACCUSE, STOP, PRAY. Word lists hold only words you have met. The letter board knows the same words: letters that continue one are bright and SELECT completes it. `WHO RANG THE BELL`, `ASK ORIN ABOUT THE BELL` and picking ASK, BELL all run the same rule.

An act takes five minutes. The night runs from eight to midnight, forty-eight turns. Asking the same thing twice, a word the town does not know, and reading your notes cost nothing. NOTES opens with one nudge toward the first thing you have not found. The first time it is a question. Look again and it is the whole step.

## The bell

You may ring three times a night, and RING is an act you play. Each A, or Down, is one pull of the rope. Pulls close together make a group, about half a second of quiet starts the next group, and then a row of ten lights shows the time left: they go out over a little more than two seconds, and any pull before the last one goes on with the same peal. B before the first pull lets go and costs nothing; after it, B says that is all. The marks on the screen step apart as you hear it.

| Peal | What the town does |
| --- | --- |
| one, one, one | the call: Maren, Orin and Edda come to the SQUARE, for twenty minutes or until the talk runs out. Sable does not |
| two, two | supper: Maren, Orin and Sable sit down at the STOVE, for about half an hour. Edda does not |
| five or more on end | the flood: everyone runs to the YARD, and Sable to her wheel. It works once, and it costs you with all of them |
| three, one | what the water rings: Edda climbs to you, Orin goes down to the water, and the lake shows the street until it dies away |
| anything else | windows open. Maren comes up to see who is playing with her rope |

The picture cuts to the place you called and people walk in. That leaves other places empty: with Maren at supper the minutes lie open, and with Sable there the gate log does. The sign in the belfry teaches two peals and who stays away from each, people teach the third, and the lake the fourth. A wrong peal always brings somebody somewhere and never ends a night.

## Design

- **The case.** Seven places, four people, 38 nouns, 27 facts, 479 authored rules, 434 dictionary words. The best ending needs her name, the early hour, a witness, the light under the water, and one of those who know saying it where others can hear. Each can be reached in several ways, so no single missed hour ends a night. Edda gives the name only for something you worked out.
- **The bell decides the best ending.** What people own to alone with a clerk, they can take back in the morning, and the town says so. The best record therefore needs company that your bell brought: supper at the STOVE, the call in the SQUARE, the flood in the YARD, or Edda in the belfry after three and one. Any company counts once the bell has called that night, whoever it is and however long ago it rang, and whatever words are used. Before the first ring Maren and Sable lower their voices in company and say why. The search finds no way to it without a ring. Every other ending can be had without one.
- **The book says what is missing.** An hour that you have read or heard counts, from whatever page it came, whether or not you laid it beside the other. A refusal names the one thing that is not there: a source for the name, one hour, the other hour, a witness, company, or the light.
- **Combining.** THINK joins two clues; ASK can hold two words and people answer the pair. Eight in the gate log and nine in the minutes are only numbers until you put them together.
- **Consequences.** Push Maren and she climbs the tower and takes the evidence, or empties the cabinet. Accuse someone and the town cools. Edda lights the candle only if you brought it. Carry her message to Maren and bring the two together, and they speak. The best ending shows that, and one line for each of four other things you may have done.
- **The town's own words.** Every word the game prints is known to the board, answered by the program, or on a list of words that were looked at and left out (`LEFT_OUT` in `check.rs`). A new word fails the test until somebody decides. The person named is the one who is asked, shown or given to, wherever the name stands: GIVE SEAL TO MAREN is GIVE MAREN SEAL.
- **Hints are safe.** Whatever a person or the notebook tells you to do can be done, and doing it never costs you the night. At the hour, and for a few minutes after it, the SHORE shows what it shows. Midnight shows it too and leaves three acts to use it. A hint goes away once it is done or can no longer help, and none asks for a ring that would bring nothing. When two clues are named together by a person or a page, THINK has an answer of its own for the pair, whatever you know so far.
- **Six endings.** What you write, and what you can support, decides it. A name that you heard but cannot source is refused. Three endings let you write the line on the stone. The best one is rung by your own hands. The line is cut letter by letter when you have said it. It stays on the battery and is there on your next night.
- **Reason to return.** The title names the six records in turn. One that has not been written is shown as the shape of its name. The whole list follows every ending, after one line about something that this night had and you did not find. Townsfolk half remember a clerk who was here before.

## Words that are not about the story

**A person must read and approve this wording, and try it, before any public release.** That means every line from `CARE` to `GAMEHELP` in `LINES` (`story.rs`), `UNKNOWN`, `CUT` and `FILLED` there, the help page, the fixed lines on the letter board and the record card, the words the stone accepts, and the rule below. No person has done so yet.

The first rule does not depend on reading anything right: **wherever the player can type, in the story or on the stone, the line NOT SAFE? TYPE HELP ME stands under the letters.** HELP ME shows the page with the emergency number, and then one line that says where the help for the game is. The check watches every frame of the letter board for that line. On the record cards, where nothing can be typed, NOT SAFE? PRESS SELECT opens the same page.

What else happens depends on the line (`story::care`, and `care_scan` on the cartridge):

| The line | The answer |
| --- | --- |
| a strong match: one of a list of plain words and phrases for dying, hurting oneself or being hurt (`CARE_WORDS`), in a row anywhere in the line | the page comes by itself. The music stops, the top row reads OUTSIDE THE STORY, and the local emergency number comes first. 988 is named only with the countries it serves |
| a plain command, also with I, ME, CAN I, MAY I, LET ME or I WANT TO in front | the game reads it |
| I AM STUCK, EXCUSE ME, WHO ARE YOU and their kin (`PLAIN`) | the help, a look around, or the person in the room |
| DIE, HANG, JUMP, KILL, HURT, GOODBYE and their kin, whoever the line is about | the short line below, or the page. Never a character. GOODBYE with the name of somebody gets a nod if anyone is there |
| anything else about the writer | the short line, never a character and never a spelling guess: "This is only a story, and it cannot answer that well. If it is heavy, tell someone you trust. If you are not safe, type HELP ME." |
| YES, NO, SAVE, QUIT, WHERE IS EVERYONE | one plain line about the game |
| a word nobody knows | it is named back, with the way to HELP ME. A spelling is suggested only for a near certain slip, never for a word of plain English (`ENGLISH`) |

No time passes for any of these but the command. The line with the strong match is wiped.

The stone carves only what is about her. A line is cut if every word of it is in `STONE_WORDS` and one of them names her, or if the whole line is in `KEPT`. No word for the writer is in the first list. Nothing is drawn on the stone while you type. Strong matches bring the page, here with HELP and a few more. Any other line is neither drawn nor kept: the board stays open and says "Room only for her story", with the help line under it. The check types such lines and reads the stone in every frame.

The strong matches are a list, so a heavy line can miss them, and then only the short line and the fixed line are there. This is not a safety system.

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
| VRAM per frame | at most 100 queued bytes, or the palette, or one pose of the bell (96 tiles) |
| Display update | at most 1,946 of 2,273 cycles of vertical blank on the route the check plays |

Nothing else may write to the PPU outside the NMI, so a long turn cannot tear the picture.

## Budget

| Part | Bytes |
| --- | --- |
| Ten pictures and two water pictures | about 52,000 in banks 0 to 3 |
| Rules, dictionary, habits | about 15,900 of 16,384 in bank 4 |
| All text | about 43,600 in banks 5, 6 and 8 |
| Title, notebook, rope, letter board, the book, endings | about 13,100 in bank 7, and again in bank 23 |
| Program, sound, score, tables | about 16,300 of 16,378 in the fixed bank |
| Score | six songs, about 2,900 |
| Save | two slots of 196 bytes and a four byte mark in four places |

## Saves

The night is saved after every turn to two battery slots in turn. A slot carries a marker, a sequence number and a CRC-16. The marker is cleared first and written last, and PRG-RAM is write protected at all other times. If the newest slot is damaged, the one before it is used. If both are, the cartridge starts a fresh case book. It says which of the two happened before the title. A mark in four places far apart says that something was saved once. If the whole memory was wiped, all four are gone, nothing tells it from a new cartridge, and the cartridge says nothing.

A record is saved when the pen comes down, and the night is over only when its card is on the screen. Cut the power in between and CONTINUE tells the ending again from its start. NEW NIGHT over a saved night asks first, with the pointer on KEEP IT.

## What the check proves, and what it does not

`bell-cart check` lints the case (a rule that can never fire is an error). Then it plays 400,000 random nights on a Rust copy of the rules (`sim.rs`). Each time a line is said, every claim it makes about the place, the clock, who is present and what has happened is tested against the night (`truth.rs`). A line that names a place or a moment with no claim behind it is an error, and so is a notebook line that nothing said supports.  The endings are tested the same way from where the player stands. Every line of the narrator that mentions a place, a time, a person or what the picture shows must have a claim, or be in `STANDING`, a list of lines read and found true at any time. Every hint, and every line that asks for a ring, is followed on the spot from the night in which it was said, and must bring something new (`FOLLOW` in `search.rs`). The pairs of clues that lines name together are collected and printed, and THINK must answer each. Twenty-one planted faults must all be found. The book is asked about every one of 12,288 combinations of evidence, and each refusal must name what is missing and nothing else. A search (`search.rs`) then looks for the best ending with each main source taken away, from random positions at several hours, and by players who have one habit or only follow hints.

It also plays random nights act by act on the cartridge and on the copy and compares all 160 bytes of the night, every message shown, and the whole text area under the picture, row by row, which is what lets the search speak for the cartridge. It builds the image twice and compares, then plays the built file by controller from cold boot to all six endings in the in-repo core, and again in the Mesen and Nestopia libretro cores when they are installed. A missing core prints `skipped`. In the full cores it also requires that the raster split never lost sprite 0. It counts missed frames and the worst display update. It also checks that no frame shows the bell in two poses, that the bell falls to silence, that three strokes two seconds apart are still the call, that the clock is told right, and that a signed record survives a power cut. An altered image whose rules cannot teach the name has to fail.

The in-repo core does not set the sprite 0 flag and draws whole frames, so it proves the rules and saves, not the water. The claims are written by hand, so a wrong line that no claim describes can still get through. No one has played this on a console, and the music has been measured but not listened to.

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
