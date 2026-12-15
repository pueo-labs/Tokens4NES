# Idea Forge

Idea Forge is a cartridge that makes game ideas on the console. Press START for a random seed, or type a few words on the controller keyboard. The cartridge plans ten idea cards, checks each card against six critics, revises what fails, and then drafts a title for each card with a small model trained in this repository. Flip through the cards, mark favorites, open one full screen and keep it in battery RAM. Nib, the wait companion, acts out the real step on the status line while the controller stays live.

This page is phase 1 of [#82](https://github.com/pueo-labs/Tokens4NES/issues/82): the design with measurements, the cartridge, the host reference, the checks and the evidence. Phase 2 builds one of the ideas as a second game. See [the plan](#phase-2).

| Typed words, card 5 of 10 (SXROM) | Card opened full screen and saved |
| :---: | :---: |
| [![Idea card MOON MEND: a life sim where a curious otter fixes broken machines on a quiet moon base](captures/idea-forge/sxrom-card-5.png)](captures/readme/4x/gallery/idea-forge/sxrom-card-5.png) | [![Card LAMP PATH chosen and saved to slot 1](captures/idea-forge/sxrom-chosen.png)](captures/readme/4x/gallery/idea-forge/sxrom-chosen.png) |
| Controller keyboard | Gallery after a power cycle |
| [![Keyboard with the words MOON OTTER BAKES typed](captures/idea-forge/sxrom-keyboard.png)](captures/readme/4x/gallery/idea-forge/sxrom-keyboard.png) | [![The saved card read back from battery RAM](captures/idea-forge/sxrom-gallery.png)](captures/readme/4x/gallery/idea-forge/sxrom-gallery.png) |

Native 256x240 frames from the Rust NES emulator, written by `idea-forge check --captures DIR`. More frames: [planned cards before any title job](captures/readme/4x/gallery/idea-forge/sxrom-planned.png), [drafting the first title](captures/readme/4x/gallery/idea-forge/sxrom-drafting.png) and [the MMC5 edition on card 5](captures/readme/4x/gallery/idea-forge/mmc5-card-5.png). The palette is Idea Forge's own: pale yellow header, amber labels, warm white values and a green status line on black.

## Controls

| Screen | Controls |
| --- | --- |
| Title | START forges ten cards from a seed taken from the frame counter. SELECT opens the keyboard. B opens the saved cards. |
| Keyboard | D-pad moves, A types, `_` is a space, `<` or B deletes. START forges from the words, SELECT goes back to the title. Up to 16 characters. |
| Cards | LEFT and RIGHT flip, UP marks a favorite (`*` in the header). While the cartridge works, B stops it and A pokes Nib. When it is done, A opens the card full screen. |
| Full screen | A encodes and displays a live 25x25 QR Version 2-L share card (`T4N1:` + 32 hex chars, GF(256) Reed-Solomon EC + CRC-16) in pure 6502 (B returns). SELECT saves the card to the next battery slot. B goes back to the cards. |
| Gallery | LEFT and RIGHT step through the saved cards, B returns to the title. |

The seed is shown on every card. The same seed, or the same typed words, gives the same ten cards and the same titles on both boards and in the host reference (`tokens4nes-cli idea-forge plan 87AC "MOON OTTER BAKES"`).

## Design

Each card has fourteen visible fields: title, a pitch in three lines (adjective and hero, verb phrase, setting phrase), genre, core loop, pad mapping on two lines, an AI feature on three lines, a twist on two lines, a win condition, a board with its bank use, the kit parts that would build it and the critic result. Every field comes from one of three sources.

| Source | Fields | What it is |
| --- | --- | --- |
| Retrieval of authored blocks | genre, verb with its loop, pads and win, setting, hero, adjective, twist, AI feature with its button, board and kit | 12 genres, 16 verbs, 16 settings, 16 heroes, 8 adjectives, 16 twists and 6 AI features written for this cartridge, with tags that say which combinations make sense. A seeded xorshift picks among the blocks a card may use. |
| Constrained generation | title | A custom student drafts a two-word title from a prompt made of the setting and verb keywords. A trie over 61 first words and 45 second words allows only tokens that spell a listed word, so every title fits the screen and the font. |
| Deterministic critics | check line, revisions | Six checks run on every card after planning and again after the title. |

**Critics.** Each critic is a bit in the card's critic mask. The first failing critic names the field to revise.

| Critic | Passes when | Revises |
| --- | --- | --- |
| FIT | The title is at most 13 characters, so the card fits one 28-column screen | title |
| BUTTONS | The verb and the AI feature fit the real NES pad: D-pad, A, B and SELECT, with at most one feature on B | verb or AI |
| AI | The AI feature runs on the board and the genre, and the game's 2 banks plus the feature's banks fit in 32 PRG banks | AI |
| CONSISTENT | The verb suits the setting (for example digging needs a wild or dark place) and the twist's needs and exclusions hold | verb or twist |
| ORIGINAL | Neither title word, nor the hero, is flagged, and the title's CRC-16 is not one of the 68 hashed commercial titles in [commercial-titles.txt](../test/idea-forge/commercial-titles.txt) | title |
| DISTINCT | No earlier card in the run has the same genre, verb and AI, the same title, or a title sharing a word | verb or title |

**Anytime controller.** Planning comes first and costs no model time, so ten complete cards are on screen 2.13 s after START. A card that still fails after 7 revisions takes its genre's authored fallback for the verb, AI and twist, which pass every critic except possibly DISTINCT, and is marked `FALLBACK`. The time that is left goes to titles, one card at a time in order. Each title job has up to 2 revisions: a title that fails a critic is drafted again from its first word with the rejected second word banned. A card keeps its template title (setting word plus verb word, marked `TEMPLATE TITLE`) until a model title passes, so B at any moment leaves ten complete cards. The status line shows the real step: `PLANNING CARD`, `CHECKING CARD`, `REVISING 2/7`, `DRAFTING TITLE 3/10`, `CHECKING TITLE`, `REVISING TITLE 1/2`, `DONE, MODEL TITLES 8/10` or `STOPPED, TITLES 2/10`.

**Typed words.** Each typed word of three or more letters is matched against keyword prefixes of three or four letters: `MOON` pins the setting, `OTTER` the hero, `BAKES` the verb, and genre names pin the genre. The seed is the CRC-16 of the typed text. A pinned verb is kept while some untried genre can use it; when every genre has been tried for a card, that card takes another verb of its genre, so typed words do not collapse ten cards into one.

**Decoding.** The title prompt is `BOS setting-keyword verb-keyword`. The decoder walks a trie of the 61 first words, then the 45 second words. At each step only the children of the current trie node are allowed, and the highest logit wins (ties go to the lowest token ID). It stops as soon as the remaining second-word subtree holds a single word, so most titles take 2 to 4 generated tokens. Prompt positions are prefilled once per job and the setting's positions are reused for the next card with the same setting. A job never passes position 11, so the KV cache stays in bank 0.

## Model

| Item | Value |
| --- | --- |
| Shape | stories260K, 260,032 parameters, `tok512` vocabulary, the stock cartridge kernels and number formats unchanged |
| Initialization | warm start from `models/stories260K.bin` |
| Corpus | [titles.txt](../test/idea-forge/titles.txt): 256 original two-word titles, one per setting and verb pair, written for this cartridge. No scraped text and no commercial names. 204 train, 28 dev and 24 test records by `(setting x 7 + verb x 3) mod 10`. |
| Training | full AdamW (`full-adamw-v1`), 600 updates, batch 16, peak learning rate 1e-4 with 30 warmup updates, seed 1337 |
| Student SHA-256 | `aa499ce48265e22528b513faa64eb9f7205ee65902820dfbde65b85d5a50d942` |
| Wall time | about 27 s on one desktop CPU core |

Nothing trained is committed. `build-all` (and `idea-forge train`) writes the corpus as JSONL, runs the in-repo Rust trainer with the settings above, checks the student's SHA-256 against its manifest, converts it with the stock converter into `build/idea-forge/tables` and generates the cartridge's word tries, strings and CHR text from [content.rs](../tools/tokens4nes-cli/src/idea_forge/content.rs). The default cache path includes the evaluation registry digest. Reuse requires the same registry, corpus hash, seed, updates, batch and initialization. Training writes its input in a private temporary directory. An existing incompatible destination is preserved and the command returns an error. Use a fresh path for a new run or a corpus export. The evidence receipt pins the student hash, so a trainer change that alters the weights fails `idea-forge evidence` until the receipt is reviewed and rewritten.

## Cartridge

| Item | SXROM (MMC1) | MMC5 (EWROM) |
| --- | --- | --- |
| Model banks | 0 to 14 and 16 to 20 | 0 to 14 and 16 to 20 |
| Fixed bank use | `$3ADA` of `$4000` (banks 15 and 31, identical) | `$32E0` of `$4000` |
| Planner, critics, screens, gallery | bank 22, `$1FD7` of `$4000`, called through a jump table at `$8000` | bank 22, the same code |
| Card text | 3,520 bytes of CHR at `$1240-$1FFF`, read back through `$2007` while a row is drawn | the same |
| Card table | 10 x 12 bytes at `$6F80` in PRG-RAM bank 0 | the same |
| Gallery | bank 3, 64 slots of 64 bytes, kind 4 | the same |

The title decoder runs inside the stock runtime through its action-head hook: after the language-model head, `model_try_select_action` maps bank 22 and picks the allowed token with the highest logit. Rows are drawn one per frame in vblank. On a frame that draws a row, Nib's animation step waits a frame, which keeps the worst NMI at 1,666 cycles on SXROM and 1,675 on MMC5 against the 2,273-cycle budget. The card record and the [save payload](save-format.md) are 12 bytes: genre, verb, setting, hero, adjective, twist, AI, critic mask, title word 1, title word 2, flags (1 model title, 2 fallback, 4 title tried) and revisions (plan revisions in the low nibble, title revisions in the high nibble).

## Timing

All times are from the Rust NES emulator at NTSC 60.0988 frames per second, from the START press. Parity tier **T2, pass**: every card record, every title token with its position and running CRC, and the card text on screen equal the host integer reference on both boards (`idea-forge check`).

| Typed words `MOON OTTER BAKES`, seed `87AC` | SXROM | MMC5 |
| --- | ---: | ---: |
| Ten planned cards on screen (template titles, critics run) | 2.13 s | 2.13 s |
| First model title on a card | 181.1 s | 133.4 s |
| All ten title jobs done (8 model titles, 88 model passes, 66 tokens) | 1,160.4 s (19.3 min) | 851.2 s (14.2 min) |
| Model pass, mean | 13.2 s | 9.7 s |

The frozen evidence set needs 72 to 111 passes for a full run (median 108), so a complete run takes about 16 to 24 minutes on SXROM and 12 to 18 minutes on MMC5 at the measured pass rates. These are estimates from the measured pass rate and the host pass counts, not separate runs. Most of the time is prompt prefill: each title job reprocesses the verb keyword, which takes 2 to 4 passes before the first decision.

## Evidence

`tokens4nes-cli idea-forge evidence` runs the host reference over a frozen set of 16 random seeds and 6 typed phrases (22 runs, 220 cards) and must reproduce [idea-forge.json](idea-forge.json) byte for byte. Every system below is scored with the same six critics.

| System, 220 cards | Valid (6/6) | Model titles | Distinct genres per 10 | Distinct verbs per 10 | Distinct AI per 10 | Distinct titles per 10 | Commercial hits |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Idea Forge (blocks, critics, revisions, model titles) | 219 | 217 | 9.32 | 8.05 | 5.32 | 10.0 | 0 |
| Retrieval baseline (same planner, template titles only) | 219 | 0 | 9.32 | 8.05 | 5.32 | 10.0 | 0 |
| Authored template (random blocks, no critics) | 20 | 0 | 7.00 | 6.91 | 5.09 | 9.41 | 0 |
| Authored template, best of N at equal time | 215 | 0 | 6.32 | 7.09 | 4.95 | 9.91 | 0 |

"Equal time" gives the template system as many draws per card as the full system spent model passes on that card, keeping the first draw that passes every critic. The full system has 331 planning revisions, 13 title revisions and 5 fallback cards over the 220 cards. The one invalid card in both critic systems fails DISTINCT.

What the model adds, and what it does not:

- **Validity and diversity come from the planner and critics, not the model.** The retrieval baseline already reaches 219 of 220 with the same diversity. The authored template without critics passes 20 of 220. With critics as a filter at equal time it reaches 215, with less genre diversity (6.32 against 9.32 per ten cards).
- **The model's titles are mostly corpus titles.** 209 of 217 model titles use the setting's or the verb's word, but only 32 of 220 full-system titles are not in the training corpus, against 160 for the template titles. On held-out setting and verb pairs, 25 of 28 dev and 20 of 24 test titles are relevant to the prompt and 16 and 14 copy a training title. None equals the authored title for the pair. Samples: `sea sort -> gull soar`, `city help -> neon seed`.
- **Originality.** 0 of 220 titles, in every system, matches one of the 68 hashed commercial titles, and the training corpus contains none (unit test). The list is short and hand-made, so this is a floor, not a proof.

**Human rating, for later.** No human ratings were collected. The protocol: draw 40 cards from the frozen seeds, 10 from each of the four systems above, render them as plain text cards with no system label and no CHECK line, shuffle with a fixed seed, and give each rater all 40 in that order. Each rater scores, from 1 to 5, "I would want to play this", "the parts fit together" and "the title fits the card", and marks any card that names an existing game. At least 5 raters who have not seen the cartridge. Report the mean and the 95% bootstrap interval per system and the pairwise difference between Idea Forge and the retrieval baseline. The success bar set before rating: Idea Forge at least 0.3 above the retrieval baseline on "the title fits the card", with no loss on the other two.

## Verification

| Check | Command | What it proves |
| --- | --- | --- |
| Unit tests | `cargo test idea_forge` | the RNG matches the 6502 xorshift, authored fallbacks pass every critic for every genre, every card row fits 28 columns, the corpus has no commercial title, dev and test splits, keyword pins, the keyboard route and the MesenCE live route taps |
| Evidence | `idea-forge evidence` | the receipt above, including the student hash |
| Card parity | `idea-forge check` | typed words on SXROM and MMC5: every card record, title token, position and running CRC equal the reference, both boards are byte-identical, every row of card 5 on screen equals `card_rows`, status line, NMI under 2,273 cycles |
| Stop and replay | `idea-forge check` | a random seed stopped with B during card 3: the drafted cards equal `forge` limited to 2 cards and the emitted tokens are a prefix of the 3-card run |
| Battery | `idea-forge check` | the chosen card saved to slot 1, read back after a power cycle with every row equal, and a slot with a flipped payload bit refused |
| Negative control | `idea-forge check` | the cartridge rebuilt with the embedding and classifier banks negated must not reproduce the reference title tokens; it fails as required |
| Receipt | `idea-forge check` | [idea-forge-cart.json](idea-forge-cart.json) holds the timings, token counts and final CRC and must be reproduced exactly |
| Controller variation | `playtest` | the authored (empty gallery) and cancel routes with 15 pad variations per board |
| MesenCE | `mesen-kit --cart idea_forge` | live, authored and cancel routes through the generic driver with verdicts in Rust, plus a wrong-CRC control |

CI runs the first five in the `idea-forge` stage (`cargo t4n ci idea-forge`), `playtest` in `preflight` and MesenCE in `mesen-kit`.

## Risks and limits

- The CHR text read-back uses `$2007` reads in vblank. The Rust emulator and MesenCE both model it on MMC1 and MMC5. It has not been tried on a real board.
- Planner and screen variables live in the unused low part of the stack page (`$0100-$019F`). The stack keeps `$01A0-$01FF`, and the runtime's deepest call chain is well inside it in every check, but there is no assembly-time guard.
- The trained student is reproducible from the corpus and seed with the in-repo trainer on the same platform. A different floating-point environment could produce a different student, which the receipts would catch.
- One card in 220 still fails DISTINCT after its revisions and fallback. The check line shows it as 5/6.
- Nib's sparkle can overlap the left edge of the CHECK label for a few frames.

## Next steps

- A live 25x25 QR Version 2-L code of the seed and card on the full-screen card: now built in pure 6502 (`examples/idea_forge/qr_screen.inc`, triggered with A in `MODE_FULL` and optically verified from rendered NES PPU RGB24 pixels on both SXROM and MMC5).
- Cache the setting and verb prompt for the whole run instead of per setting, which would cut most of the prefill passes.

## Phase 2

Pick one saved card from a frozen seed by the human-rating protocol above, build it as a cartridge from the kit parts its KIT line names, and add a route that replays the card's seed to the finished game, closing the loop from idea to playable cartridge.
