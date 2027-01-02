# Putting The Bell Below on real media

**Status: not yet tested on a console.** Everything below is what the image is built for and what emulators show. Please do not repeat it as a hardware result.

## What the image needs

| | |
| --- | --- |
| Board | SXROM class: MMC1, 512 KiB PRG-ROM, 32 KiB battery-backed PRG-RAM, 8 KiB CHR-RAM |
| Actually used | PRG banks 0 to 7, bank 23 (a copy of 7), the fixed bank, and the first 516 bytes of PRG-RAM |
| Mirroring | horizontal, set by the mapper |
| Console | NTSC (2C02). Timing of the water is counted for 113 2/3 cycles a line |
| Input | a standard controller in port 1, or the expansion port pad |
| Expansion sound | none |

## Flash cartridge

1. Build it: `cargo t4n bell-cart build build/bell-cart`.
2. Copy `build/bell-cart/TheBellBelow.nes` to the card. The header is NES 2.0. The cartridge must support mapper 1 with 512 KiB of PRG, CHR-RAM and battery PRG-RAM.
3. Some flash cartridges write the save to the card only after a reset or a return to their menu. Follow the maker's instructions before you switch off.

## Your own board

The image after its 16 byte header is raw PRG-ROM in bank order, 524,288 bytes, for a 4 megabit ROM or flash chip. CHR is RAM, so there is no second file. The fixed bank is present both at bank 15 and at bank 31 because PRG A18 is undefined until the program sets it. On a board that keeps its battery, write protection of PRG-RAM is switched off only for the moment of a save.

This repository ships no platform holder's logo, lockout code or firmware, and none is needed to build the image. A cartridge for a front loader needs a lockout part. That is a board matter and not part of this project.

## What to look at first

1. The title water: a clean mirror, with no sparkle at the right edge. The last write of each line is meant to land in horizontal blank. If pixels tear at either edge, note the console and board.
2. The line between picture and text at line 128. It should not jitter.
3. Save, switch off for a minute, and continue.
4. Hold RESET while you switch off, as with any battery cartridge, then check that the night is still there. The save is also meant to survive without that.
5. Listen to the bell stroke and the fifth song. They have been measured in emulators but nobody has listened to them.

## Known limits

- PAL and Dendy consoles are not supported. The water would be cut at the wrong place in each line, and music would run slow. The rest of the game does not depend on it.
- Composite video will soften the dither. The pictures were judged on RGB emulator output only.
- Rows 1 to 28 carry information. A set that hides more than eight lines at the top or bottom may cut the help line.
