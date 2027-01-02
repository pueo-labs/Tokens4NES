# Your first NES picture

In ten minutes you change a picture, see what the console makes of it, and play the game that shows it. You need this kit, Rust and the two cc65 tools `ca65` and `ld65`. `cargo t4 doctor` tells you whether they are there.

The example is Kite Hill, a tiny game: fly a kite with the pad and catch three stars.

![Kite Hill](../examples/kite_hill/art/hill.png)

## 1. Take a copy

Type this in the kit's folder. The copy is yours to break.

```sh
cp -r examples/kite_hill ../my-game
```

Its `game.t4` names the pictures and what each one is for:

```text
art hill art/hill.png as background
  backdrop $21
art kite art/kite.png as sprite 16x16
```

## 2. Convert the pictures

```sh
cargo t4 art --project ../my-game
```

For each picture you get a short report. For the hill it starts like this:

```text
hill: art/hill.png fits, 256 by 240 pixels
  Backdrop  $21
  Palettes  0: $0A $1A $2A   1: $1A $2A $1B   2: $07 $27 $2A   3: $31 $38 $30
  Tiles     140 different, 820 of 960 squares repeat one
```

Open `build/art/hill/rebuilt-4x.png` in your project. It is made from the converted bytes alone, so it is what the console will show.

## 3. Build and play

```sh
cd ../my-game
ca65 -g main.s -o build/main.o
ld65 -C game.cfg build/main.o -o build/game.nes -Ln build/game.labels
cd -
cargo t4 run --project ../my-game
```

`run` plays the first route in `tests/`. It tells you what happened and when, and keeps pictures and sound in `build/run/`. To play by hand, open `build/game.nes` in any NES emulator.

## 4. Break a rule

Open `art/hill.png` in a paint program that keeps hard pixels. Paint a red flower box under the window of the house and save. Convert again:

```sh
cargo t4 art hill --project ../my-game
```

```text
hill: not converted.
  build/art/hill/problems.png marks the places

nes.block-colors  Too many colours in one 16 by 16 block
  Where   block at 144,192, art/hill.png
  Found   4 colours: $07 $16 $27 $2A   Limit 3, and the backdrop $21   calculated
  Shows   The NES gives each 16 by 16 block one palette, so the picture cannot be shown.
  Fix 1   Change 14 pixels of $16 #982220, the first at 145,202, to $07 #3c1800. The block then fits. Or let --apply 144,192 do it.  calculated
```

Your numbers depend on where you painted. You choose what happens next:

- Repaint it yourself. `problems.png` shows where.
- Let the tool do fix 1: `cargo t4 art hill --apply 144,192 --project ../my-game`. Your old picture is kept in `build/art/hill/`. Copy it from there before you delete `build/`.
- Do nothing. Without `--apply`, no command changes your picture.

## 5. Check the whole game

Build again as in step 3, then play every route:

```sh
cargo t4 test --project ../my-game
```

A route is a list of things to press and things that must be true. This is part of `tests/first-star.route`:

```text
first-change after right within 3
hold right+up 20
until score = 1 within 60
expect late = 0
```

`expect picture evening` compares the screen with `tests/pictures/evening.png`. If you changed the hill on purpose, that picture is out of date and the test says so. Look at the new one, then store it:

```sh
cargo t4 run tests/evening.route --accept --project ../my-game
```

## The limits, in short

| Limit | What it means for your drawing |
| --- | --- |
| 52 colours | The console has its own colours. Others become the nearest one, and the tool says which. |
| 16 by 16 blocks | Each block has one palette: the backdrop, which all blocks share, and 3 more colours. |
| 4 palettes | The whole background uses 4 palettes. Sprites have 4 of their own. |
| 256 tiles | A screen has 960 squares of 8 by 8, so most of them must repeat. |
| 3 colours in a sprite | The fourth colour of a sprite is clear. |
| 8 sprites on a line | The ninth is not drawn on that line. |

## A painting or a photo

Most pictures from elsewhere break all of these at once. Make one 256 by 240 pixels, then let the tool find the nearest picture that fits:

```sh
cargo t4 art art/photo.png --reduce --project ../my-game
```

Look at `build/art/photo/before.png`, `rebuilt.png` and `difference.png`. Large shapes and strong light work well. Small faces and writing do not. It is a start to paint over, not a finished picture.

## More options

These lines go under an `art` line in `game.t4`, two spaces in:

```text
backdrop $21            the colour behind everything
palette 2 $07 $17 $27   a palette that must keep its place and order
color #c06030 $17       what a colour of your picture means
reserve 32              the first 32 tiles belong to something else
pin 48 32 at 40         this square is always tile 40, for the game to change
reduce                  always use the nearest picture that fits
clear #ff00ff           sprites: this colour is clear
frame 0 ticks 8         sprites: how long a frame stays
hit 2 2 12 12           sprites: left, top, width and height that can be hit
```

`cargo t4 art`, `run` and `test` leave with 0 when all is well, 1 when something is wrong in the project, 2 when the command was written wrongly, 3 when a tool or emulator is missing and 4 when the fault is ours. Add `--json` to get the same answer for a program.

What these commands do not do yet: our own emulator draws no scrolling and no change part of the way down the screen. `run` and `test` say so when a game does that, and then only a libretro core of Mesen or Nestopia can judge its pictures.
