# Hardware playtest guide

Use this guide to build every cartridge, play it on a console and write down what you notice. Each section says what to try, which buttons do what and what a good result looks like. The model is slow on a 1.79 MHz 6502: a first word takes 12 to 17 seconds and a four-word reply about a minute. Waiting is expected. A wait with no visible sign of progress is worth a note.

A flashcart run is a real-console smoke test with an emulated mapper. It does not stand in for the period-board proof in [#3](https://github.com/pueo-labs/Tokens4NES/issues/3). Record which one you used.

## Build the full set

Run these from the repository root after the [quickstart](../README.md#quickstart) `doctor` check passes.

```bash
cli="cargo run --release --manifest-path tools/tokens4nes-cli/Cargo.toml --"
$cli build-all                      # 22 transformer cartridges into build/
work=build/playtest-models
$cli imagine fetch $work/drawings   # pinned public drawings, SHA-256 checked
$cli imagine train $work/drawings $work/decoder
curl -fsSL --max-filesize 3618488 -o $work/dict \
  https://raw.githubusercontent.com/cmusphinx/cmudict/74790861f652b15e4ac49015a90074ad62a27690/cmudict.dict
for t in imagine game-image; do $cli build --target $t --image-model $work/decoder --out-dir build --force; done
for t in voice-booth game-speech; do $cli build --target $t --voice-dictionary $work/dict --out-dir build --force; done
sha256sum build/*.nes > build/playtest-SHA256SUMS
```

Keep `build/playtest-SHA256SUMS` with your notes so each comment points at an exact image. The ROM files stay local. See the [homebrew release policy](homebrew-release-policy.md) before giving one to anyone else.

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

Common to the model cartridges: B cancels a reply in progress. Buttons are read once per press; holding does not repeat.

### Midnight Signal (`midnight_signal_sxrom`, `_mmc5`, `_ja_sxrom`)
A two-act radio mystery with two endings. Title: A or Start plays, Up/Down turns the radio model on or off, Left/Right picks the channel, B switches night and amber colors, Select opens the model inspector at any time. Act screens: Up/Down picks, A confirms, Left/Right toggles sound, B goes back. During a live reply B stops listening. Try both Act 2 choices to see both endings, then check that the title counts `2/2` after a power cycle. Compare the Japanese edition's layout with the English one.

### Notice Board (`notice_board_sxrom`)
Post village rumors and ask the guide. Up/Down picks a board, A posts a rumor (about a minute), Left asks who, Right asks when, Select turns the model on or off, Start changes colors. Pine Trail answers `NO MATCH IN THIS GUIDE` by design.

### Museum of Missing Things (`museum_sxrom`)
Six small cases. Up/Down picks an exhibit, A looks at it, Right accuses it of losing its object, Start asks the curator for a caption, Select turns the curator on or off, B moves to the next case once solved.

### Comet Dispatch (`comet_dispatch_sxrom`)
An action game. Up/Down moves the beacon between lanes and A catches a comet in the gate. Select turns the radio sign-off on or off. Between shifts Start flies the next shift. The score should reach 30/30 whether or not the radio is on.

### Midnight Desk (`signal_chat_sxrom`, `_mmc5`)
Ask the night host Mara a question. Up/Down picks, A asks, B changes your callsign, Right changes the motif, Select switches live and taped replies, Start opens the desk menu (resume, saved preferences, palette, clear thread, place picker). During a live reply Nib, at the bottom left, shows what the model is doing; A pokes him.

### Prompt Painter (`prompt_painter_sxrom`)
Pick a subject (Up/Down), weather (Left/Right) and seed (Start), then A paints. Select switches live and grammar-only painting. B cycles the final, marked and before views. Select+A saves, Select+B loads; press both on the same frame. On Harbor cards, hold B and press Left to edit the horizon.

### Signal Voice (`signal_voice_sxrom`)
Up/Down picks a voice, A writes and speaks a line, Right replays it, Start plays a chime, Select mutes, B stops. Note whether the spoken words are understandable.

### Intermission Club (`intermission_club_sxrom`, `_mmc5`)
Pick a prop (Left/Right) and a gripe (Down), then A starts a set. B tells a warm-up joke or cuts a live set. Hold Up and press A for a quick written set. Select switches rooms, Start switches live and scripted.

### Low Water Village (`low_water_sxrom`, `_mmc5`)
Walk with Left/Right. A talks, or chooses the ferry at the gate. B places the lamp, or chooses the seed beds at the gate. At the inn, A asks for the evening rumor, which reflects your choices. Select switches live and quiet gossip. Start twice in a row erases the village; check that one press only warns. Power off and on to check the village remembers.

### Nowhere AM (`nowhere_am_sxrom`)
A radio with 64 editions. A airs a segment, Left/Right tunes, Up or Down mutes and unmutes, Select jumps to edition 00, B opens the edition code editor, Start switches live and tape.

### Turtle (`turtle_sxrom`)
A slow pond walk. Right/Left walks, Up eats clover, Down tucks into the shell, Start naps, A asks Moss for a thought. While Moss thinks: Select calls the firefly, Start begins Reed Hop and A jumps. B ends the thought.

### Pulse Deck (`pulse_deck_sxrom`)
A groovebox. Left/Right changes the vibe, Up/Down the tempo, A drops, B turns AUTO-JAM on or off, Start mutes, Select changes colors. Select+A undoes, Select+Up pins. Select+Left saves the loop to the battery and Select+B loads the newest saved loop, then older ones (row 21 shows the result). Listen for clicks or dropped beats while the model works.

### Second Shift (`second_shift_sxrom`)
A 16-bar techno take. Left or Right asks for a quiet draft for the next take. Hold Select while pressing Left/Right for a live draft, or hold B for a rules draft. After the take ends, Up/Down changes the hook and A replays. Start mutes during play.

### Agent Studio (`pi_harness_sxrom`)
Four tabs, cycled with Select. Chat: type with the D-pad and A, B erases, Start sends. Agent: pick settings. Bench: A or Start runs a timed benchmark; write down the TTFT and 4-TOK frame counts with the console label set by B. SYS: A changes colors; B twice resets settings.

### Stock terminal (`tokens4nes_sxrom`, `tokens4nes_mmc5`)
The model writes a full 84-position story (about 20 minutes). Left opens postcards, Right opens the prompt editor, Select switches terminal and inspector, Start begins the next story when one finishes. For the hardware baseline in #3, write down the first four token IDs and the CRC shown in the footer.

### Tin Roof Rally (`tin_roof_sxrom`)
Rooftop doubles to five. Title: Select picks the learned or rules partner, Start plays. Left/Right moves, Up aims, A swings. After a match, Start plays again and B returns to the title to change partner.

### Imagine (`imagine_sxrom`)
Type a short description with the keyboard (A types, B erases), Select changes style, Start draws. While it draws, Nib at the bottom right shows the step; A pokes him. On the picture, A remixes, B edits the text and Select saves it to the battery. Start with an empty description opens the newest saved picture; Left and Right step through the others. Power off and on, then check the pictures are still there.

### Dusk Field Notes (`game_image_sxrom`)
Left/Right picks a site, A develops the print, B cancels. Develop both sites to finish the field book.

### Pip's Radio Booth (`voice_booth_sxrom`)
Type a line, Start speaks, B erases or cuts the sound, Select loads a sample line. Listen for whether Pip says your words.

### Harbor Signal (`game_speech_sxrom`)
A sends a radio call, B cuts it, Select changes the call. The beacon answers when a call is delivered.
