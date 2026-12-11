# Designing games with a model on the console

Start with the thing a player wants to do twice. Build the best small version you can without a model, then ask where understanding a player differently, remembering a real detail, or making an editable creative suggestion would improve it. The playable game is the product; the inspector is a separate tool. This is a design guide, not a claim that every example has shipped.

## Draw the boundary first

- **Rules and procedural generation:** Use them for legal moves, outcomes, clue truth, timing, saves, and things that need variation but not interpretation. A seeded generator may do these better than a model.
- **Model or bounded agent:** Give it a few relevant, current facts and a goal. Prefer one line or one small proposal with a scene/version ID over a long chat transcript. Trust neither its facts nor its implied actions. The game chooses what can be displayed or applied, and owns the consequences. A stale, late or rejected output never edits a new scene or save.
- **Player:** Keep controls, cancellation, and the good authored experience available. An intermission should be worth playing or watching even if the player never waits for a reply. A useful creative app also needs audition, reject, retry and undo where they fit.

[Smith, Whitehead and Mateas's Tanagra work](https://users.soe.ucsc.edu/~ejw/papers/smith-tanagra-fdg2010.pdf) is a useful non-LLM comparison: a design tool can propose possibilities while explicit constraints keep them usable. Borrow that division of labor, not its solver or software.

## Prove the addition, then prove it fits

Freeze a scenario and a strong authored control. Change **one meaningful fact or intent** while keeping the visual setup and word cues as similar as possible. Compare the outputs without labeling which came from the model. Count good, wrong, bland, late and missing responses; do not discard waits from the score. Keep a fair authored fallback when the model loses. Show human or player feedback for taste and legibility; a replay harness verifies continuity, timing and behavior, not delight.

Record exact ROM and model artifacts, target and emulator versions, normal-speed time to a useful reply, worst busy frame, controller-to-visible response, and audio continuity. Capture title, ordinary play, busy/cancel and the payoff with diagnostic overlays off. Plant wrong-scene/stale-output and no-model failures. Keep results from emulator and real hardware separate; label a proposed technique as a hypothesis until measured. Use original or properly cleared material and do not treat a playable build as permission to distribute it.

## NES worked design directions

| Example | Leave in rules | Make the model earn its wait |
| --- | --- | --- |
| Notice Board | Which notices exist, which paths are open, reward and progression | One short reaction that understands why a specific notice matters here. Swap the cause while leaving the posted nouns the same. Keep a good authored response. |
| Comet Dispatch | Flight control, collisions, rescue registration and score | After landing, a one-line debrief distinguishes a careful approach from a close save with the same score. Don't make pilots wait for a line while maneuvering. |
| Intermission Club | Stage blocking, the crowd beat, skip and the next act | A tag pays off the player's earlier choice rather than merely repeating its name. Compare delivery and timing against an authored callback; keep silent or use the authored beat if the live tag is late. |

Start with the [kit guide](kit-guide.md) and change one Notice Board interaction from a clean checkout. Keep 6502 code, Rust host tooling, board-specific CHR/mirroring and memory limits explicit. Measure NMI tile/attribute writes and sprite overlap on the busiest actual screen before cutting input or music. For palette, attribute and VBlank design constraints see the [NESdev PPU programmer reference](https://www.nesdev.org/wiki/PPU_programmer_reference). See [maker acceptance](https://github.com/pueo-labs/Tokens4NES/issues/51) for the controller routes and two-run verification.

## Design for a long wait

TURTLE gives the player three useful choices during a live journal entry. Leave the pond as a screensaver, keep walking, or start Reed Hop. The minigame advances on the display interrupt while the foreground runs inference. Its streak belongs to this wait and a miss costs nothing in the main game. The real layer indicator and cancel control stay visible. Finishing the journal automatically returns the space to the pond. Second Shift uses a different answer to the same constraint: a written arrangement keeps the music moving until a validated model edit can enter on a bar boundary. [Pond recording](captures.md#a-game-while-the-narrator-thinks) and [music session](captures.md#station-witness-and-continuous-dance-floor).

## Spend color where the player looks

The NES gives each 16x16 background region one of four three-color palettes and a shared backdrop. On a busy menu, arrange the palette regions around the clue, skyline and cursor before drawing details. In Midnight Signal the warm lamp stands out against the blue harbor, while the unlit text field stays legible. In Prompt Painter the sky, middle ground and water use separate color groups. TURTLE spends eight CHR tiles on four shifted wing poses and moves two occupied background cells at a time. Its motion yields to control and journal redraws. [NESdev palette reference](https://www.nesdev.org/wiki/PPU_palettes), [attribute layout](https://www.nesdev.org/wiki/PPU_attribute_tables) and [native gameplay samples](captures.md#cartridge-color-gallery).
