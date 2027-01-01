# Design guide for NES cartridges

House style for finished cartridges in this repository. The Bell Below is the worked example.

## Type

- One 8x8 face: cream letters with a one pixel brown shadow below and to the right, on black. Body text is in sentence case.
- CAPITALS mean something. In a story they are words the player can use. In button help they are the buttons, and only they are amber.
- Labels, menus and place names are amber. What a person says is cream.
- At most 28 columns, or 21 beside a portrait. Four or five lines to a page, with an empty row between lines of prose. Lists may be set solid. Keep text off the first and last rows and columns.

## Color

- Light does the work. Paint values from dark to light, then choose one of four ramps for each 16x16 block. Put strong edges on those block boundaries.
- Every picture has its own four ramps, and all of them share near black. A lamp ramp (`0F 07 27 37`) appears in every picture and is always the text color.
- Night is blue and violet. People are where the amber is.
- Two bit ordered dither, in quarter steps, so that pictures share tiles.
- No meaning is carried by hue alone. Pointers, pips and words repeat it.

## Motion

- Something small always moves: water, sparks, snow, a falling curtain of water, a blink.
- Scenes change through a four step fade, about a third of a second each way.
- One large effect for each cartridge, used at the moments that matter and given time.
- No flashing. Nothing large changes brightness more than three times a second.

## Sound

- Two pulses, triangle and noise. No writes to $4011, no samples unless a cartridge is about them.
- Every tune has a place in the story and loops without a seam. Effects borrow a channel and give it back.
- Each speaker has a pitch. Text ticks every other letter.
- Say in the docs whether a person has listened to it.

## Input

- Everything can be done with the pad and no typing. Typing, if offered, reaches the same commands.
- A confirms, B goes back and never loses work, START is the main second action, SELECT switches mode.
- A press is answered on the next frame with a sound or a moved pointer. Presses made during a busy frame are kept.
- Held A hurries text. A button held through power-on is ignored.
- Anything that cannot be undone asks once.

## Title and media

- The title shows the cartridge's best effect within three seconds, without a press.
- Only the title, the choices, the author line and the player's own record appear. No versions, hashes or debug text.
- A label should use the same title lettering, near black, and one lit window. Do not use platform holder names, seals or logos.
- Files are named after the cartridge in one word, such as `TheBellBelow.nes`.
