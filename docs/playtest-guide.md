# Hardware playtest guide

Use this guide to build every cartridge, play it on a console and write down what you notice. Each section says what to try, which buttons do what and what a good result looks like. The model is slow on a 1.79 MHz 6502: a first word takes about 10 to 25 seconds depending on the cartridge, mapper and prompt, and a four-word reply about a minute (stock model, T2 exact in the Rust NES emulator: 9.5 s on MMC5 and 12.9 s on SXROM from an empty prompt, 17.4 s and 23.8 s after a Midnight Signal confirm). Waiting is expected. A wait with no visible sign of progress is worth a note.

A flashcart run is a real-console smoke test with an emulated mapper. It does not stand in for the period-board proof in [#3](https://github.com/pueo-labs/Tokens4NES/issues/3). Record which one you used.

## Build the full set

Run one command from the repository root after the [quickstart](../README.md#quickstart) `doctor` check passes:

```bash
cargo t4n playtest-kit build/playtest-kit
```

It fetches the pinned stories260K checkpoint and tokenizer, Quick, Draw! drawings and CMUdict, each checked against its size and SHA-256, and never downloads a ROM. It then builds all 28 cartridges from this repository, runs `rom-check` on each and copies the ROMs into `build/playtest-kit/` with `MANIFEST.md`, `manifest.json` and `SHA256SUMS`. The manifest lists each ROM's SHA-256, mapper and board, PRG-RAM and battery, and the controls and things to try from this guide. The directory must be new or empty; pass `--force` to replace a previous kit there.

Copy the `.nes` files to the flash cart and keep `MANIFEST.md` with your notes so each comment points at an exact image. The ROM files stay local. See the [homebrew release policy](homebrew-release-policy.md) before giving one to anyone else.

After copying, run `cargo t4n playtest-kit --verify build/playtest-kit /path/to/copied-roms`. Keep the original build directory on your computer. Verification reads its manifest and checks the size, SHA-256 and NES header of each expected ROM on the card. It leaves other files, including saves, alone.

At power-on, release any held buttons before choosing an action. A button already down at the first poll should not start a game, change a setting or count toward an erase sequence.

Every cartridge needs mapper 1 (SXROM: 512 KiB PRG, 32 KiB battery PRG-RAM, 8 KiB CHR-RAM) or mapper 5 (EWROM: 512 KiB PRG, 32 KiB PRG-RAM, 8 KiB CHR-ROM). The file name ends in `_sxrom` or `_mmc5`.

## What to note on every cartridge

Copy this block once per cartridge.

```text
Cartridge and SHA-256 prefix:
Console, region, cart or flashcart, display:
Boot: time to first picture, anything odd:
Readability: text cut off at screen edges, hard-to-read colors:
Controls: anything that did not do what the hint said:
Waiting: did you know it was working, did cancel (B) feel prompt:
Companion (Imagine, Midnight Desk): did Nib make the wait feel shorter or longer, did the status match what was happening, did a poke (A) answer at once:
Sound: crackle, silence, too loud, speech you could understand:
Saves: settings or progress after power off and on:
Fun or useful: would you play it again, what would make it better:
Crashes or freezes, with the last thing you pressed:
```

## Cartridges

Common to the model cartridges: B cancels a reply in progress. Buttons are read once per press; holding does not repeat. Each section below is copied into the kit's `MANIFEST.md`, so keep one `Controls:` line and one `Try:` line per cartridge.

### Midnight Signal (`midnight_signal_sxrom`, `_mmc5`, `_ja_sxrom`)
A two-act radio mystery. In English, a ferry is about to follow an old all-clear into a wreck.

Controls: Title: A or Start plays, Up/Down turns the radio model on or off, Left/Right picks the channel, B switches night and amber colors, Select opens the model inspector at any time. Up or Down picks a lead and A confirms. In Act 1, Left or Right toggles sound and B goes back. During a live reply B stops listening. In Act 2, B compares the clues and A commits the choice.

Try: Play both Act 2 choices to see both endings, then check that the title counts `2/2` after a power cycle. Compare the Japanese edition's layout with the English one.

### Notice Board (`notice_board_sxrom`)
Post village rumors and ask the guide.

Controls: Up/Down picks a board, A posts a rumor (about a minute), Left asks who, Right asks when, Select turns the model on or off, Start changes colors.

Try: Post a rumor and ask who and when on each board. Pine Trail answers `NO MATCH IN THIS GUIDE` by design.

### Museum of Missing Things (`museum_sxrom`)
Each night one exhibit disappears. Every morning it comes back. Follow the glass owl across six nights to find out why.

Controls: Up/Down picks an exhibit, A looks at it, Right accuses it of losing its object, Start asks the curator for a caption, Select turns the curator on or off, B moves to the next case once solved.

Try: Inspect all three stands before accusing one. Follow the story at the bottom of the screen after each solve. Turn the console off after night one and check that you return on night two. Look for a different final line if you finish the last night with fewer clues.

### Comet Dispatch (`comet_dispatch_sxrom`)
Pip, Dot and Kit drifted off in a shower of comets. Three empty baskets are waiting on the night ferry. Bring the kittens aboard before dawn.

Controls: Follow the bright tail. Move the beacon with Up and Down. When **TAP A** appears over the two bars, press A. The chime marks the same gate. A tap up to two columns early counts when the comet arrives, unless you change lanes first. Each catch tucks a kitten in. A star means the kitten is still in orbit.

Try: Can you fill all three beds? For a closer call, wait for the last bar to earn **LAST GATE!**. Select changes the radio setting. B skips the bedtime fragment and Start flies again. The baskets and ending always follow your catches.

### Midnight Desk (`signal_chat_sxrom`, `_mmc5`)
Ask the night host Mara a question.

Controls: Up/Down picks, A asks, B changes your callsign, Right changes the motif, Select switches live and taped replies, Start opens the desk menu (resume, saved preferences, palette, clear thread, place picker). During a live reply A pokes Nib.

Try: Ask a live question and watch Nib, at the bottom left, show what the model is doing; poke him with A.

### Prompt Painter (`prompt_painter_sxrom`)
Paint a card from a subject, a weather and a seed.

Controls: Up/Down picks the subject, Left/Right the weather and Start the seed, then A paints. Select switches live and grammar-only painting. B cycles the final, marked and before views. Select+A saves, Select+B loads; press both on the same frame. On Harbor cards, hold B and press Left to edit the horizon.

Try: Paint a live and a grammar-only card, edit a Harbor horizon, then save a card and load it back.

### Signal Voice (`signal_voice_sxrom`)
Write and speak short radio lines.

Controls: Up/Down picks a voice, A writes and speaks a line, Right replays it, Start plays a chime, Select mutes, B stops.

Try: Note whether the spoken words are understandable.

### Intermission Club (`intermission_club_sxrom`, `_mmc5`)
A comedy club set built from a prop and a gripe.

Controls: Left/Right picks a prop and Down a gripe, then A starts a set. B tells a warm-up joke or cuts a live set. Hold Up and press A for a quick written set. Select switches rooms, Start switches live and scripted.

Try: Compare a live set with a scripted one, and try the quick written set.

### Low Water Village (`low_water_sxrom`, `_mmc5`)
A village walk where your choices shape the evening rumor.

Controls: Walk with Left/Right. A talks, or chooses the ferry at the gate. B places the lamp, or chooses the seed beds at the gate. After the gate, Up starts a night run. A lends the lamp and B keeps it. A braces, Right relays, B anchors and Down retreats. At the inn, A asks for the evening rumor. Select switches live and quiet gossip. Start twice in a row erases the village.

Try: Check that the evening rumor reflects your choices and that one Start press only warns. Power off and on to check the village remembers.

### Nowhere AM (`nowhere_am_sxrom`)
A radio with 64 editions.

Controls: A airs a segment, Left/Right tunes, Up or Down mutes and unmutes, Select jumps to edition 00, B opens the edition code editor, Start switches live and tape.

Try: Air segments on a few editions and open one by its code in the editor.

### Turtle (`turtle_sxrom`, `_mmc5`)
A slow pond walk whose thoughts are grounded in the days, steps and clovers saved in its battery journal (`TR01`).

Controls: Right/Left walks, Up eats clover, Down tucks into the shell, Start naps, A asks Moss for a thought (with the verified `TR01` fact line drawn directly underneath). While Moss thinks: Select calls the firefly, Start begins Reed Hop and A jumps. B ends the thought.

Try: Walk two steps, nibble a clover, nap or power-cycle to advance the day, then press A to see Moss's thought and `MEM: DAY/ST/CL` line reflect your saved pond history. Play Reed Hop while you wait.

### Pulse Deck (`pulse_deck_sxrom`)
A groovebox.

Controls: Left/Right changes the vibe, Up/Down the tempo, A drops, B turns AUTO-JAM on or off, Start mutes, Select changes colors. Select+A undoes, Select+Up pins. Select+Left saves the loop to the battery and Select+B loads the newest saved loop, then older ones (row 21 shows the result).

Try: Listen for clicks or dropped beats while the model works. Save a loop and load it back.

### Second Shift (`second_shift_sxrom`)
A 16-bar techno take.

Controls: Left or Right asks for a quiet draft for the next take. Hold Select while pressing Left/Right for a live draft, or hold B for a rules draft. After the take ends, Up/Down changes the hook and A replays. Start mutes during play.

Try: Compare a quiet, a live and a rules draft.

### Agent Studio (`pi_harness_sxrom`)
Four tabs, cycled with Select.

Controls: Chat: type with the D-pad and A, B erases, Start sends. Agent: pick settings. Bench: A or Start runs a timed benchmark, B sets the console label. SYS: A changes colors; B twice resets settings.

Try: Run the benchmark and write down the TTFT and 4-TOK frame counts with the console label set by B.

### Stock terminal (`tokens4nes_sxrom`, `tokens4nes_mmc5`)
The model writes a full 84-position story (about 20 minutes).

Controls: Left opens postcards, Right opens the prompt editor, Select switches terminal and inspector, Start begins the next story when one finishes.

Try: For the hardware baseline in #3, write down the first four token IDs and the CRC shown in the footer.

### Tin Roof Rally (`tin_roof_sxrom`)
Rooftop doubles to five.

Controls: Title: Select picks the learned or rules partner, Start plays. Left/Right moves, Up aims, A swings. After a match, Start plays again and B returns to the title to change partner.

Try: Play a match with each partner.

### Imagine (`imagine_sxrom`)
Draw CAT and then try STRIPED CAT or WIDE CAT. Does the smaller cat still read clearly in DOG BESIDE CAT?

Draw a picture or help Pip find Dot in a game of hide-and-seek.

Controls: On an empty draft B loads the story. Start draws. A types, B erases and Select changes style. While it draws, A pokes Nib at the bottom right. On the picture, A remixes, B edits the text and Select saves it to the battery. Start with an empty description opens the newest saved picture; Left and Right step through the others.

Try: From power on, tap B then Start. Press Down on the first page. Listen and look for a clue. Choose Up for town or Down for the pond. At the reunion press Up for Magic. Can you give the fish two cat tails? Up swaps the animals and Down changes the count. To make your own version, press B on a picture, change the caption and draw it again.

### Idea Forge (`idea_forge_sxrom`, `_mmc5`)
Ten game idea cards from a seed; a small model drafts each title (about 20 minutes on SXROM, 15 on MMC5).

Controls: Title: Start forges from a random seed, Select opens the keyboard, B opens saved cards. Keyboard: D-pad and A type, B erases, Start forges, Select goes back. Cards: Left/Right flips, Up marks a favorite; while it works B stops and A pokes Nib; when done A opens the card full screen, where Select saves it and B goes back.

Try: Type a few words such as `MOON OTTER BAKES`, watch the status line and Nib while the titles are drafted, then save a card, power off and on, and open it with B on the title.

### Dusk Field Notes (`game_image_sxrom`)
Develop prints of two field sites.

Controls: Left/Right picks a site, A develops the print, B cancels.

Try: Develop both sites to finish the field book.

### Pip's Radio Booth (`voice_booth_sxrom`)
Pip speaks the line you type.

Controls: Type a line, Start speaks, B erases or cuts the sound, Select loads a sample line.

Try: Listen for whether Pip says your words.

### Harbor Signal (`game_speech_sxrom`)
Send radio calls to the harbor beacon.

Controls: A sends a radio call, B cuts it, Select changes the call.

Try: Check that the beacon answers when a call is delivered.
