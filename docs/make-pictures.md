# Your first NES picture

In ten minutes you change a picture, see what the console makes of it, and play the game that shows it. You need this kit, Rust and the two cc65 tools `ca65` and `ld65`. `cargo t4 doctor` tells you whether they are there. The first `cargo t4` builds the tool itself, which takes a minute or two. After that the commands start at once.

The example is Kite Hill, a tiny game: fly a kite with the pad and catch three stars.

![Kite Hill](../starters/kite_hill/art/hill.png)

## 1. Take a copy

Type this in the kit's folder. The copy is yours to break.

```sh
cp -r starters/kite_hill ../my-game
```

Its `game.t4` names the pictures and what each one is for:

```text
art hill art/hill.png as background
  backdrop $21
art kite art/kite.png as sprite 16x16
  frame 0 ticks 16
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

`run` plays one route, the first of the project if you name none. It tells you what happened and when, and keeps pictures and sound in `build/run/`. To play by hand, open `build/game.nes` in any NES emulator.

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
- Let the tool do fix 1: `cargo t4 art hill --apply 144,192 --project ../my-game`. Your old picture is kept in `build/art/hill/`. Copy it from there before you delete `build/`. With `--apply all` it repairs every place it can, and with `--apply tiles` it only makes the closest tiles alike until they fit.
- Do nothing. Without `--apply`, no command changes your picture.

## 5. Check the whole game

The game holds the converted pictures, not your PNG files. So convert again, then build again as in step 3, and then play every route:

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

If you forget to convert or to build, `test` fails and names the file that the game was not built from. It looks at every file that could be part of a game, and at each one your program includes. The first time it sees a build it goes by dates, and after that by what the files hold. What it could not look at is listed under Not checked.

`expect picture evening` compares the screen with `tests/pictures/evening.png`. If you changed the hill on purpose, that picture is out of date and the test says so. Look at the new one, then store it:

```sh
cargo t4 run tests/evening.route --accept --project ../my-game
```

It is stored only if everything else in that route is right.

## 6. Add a second sprite

All sprites share one table of 256 tiles and four palettes, and each picture starts at tile 0 and palette 0 until you say otherwise. The tool finds a free place for you.

Draw a bird of 16 by 16 pixels with at most three colours and a clear background. Save it as `art/bird.png`, and add this line to `game.t4`, below the lines of the star:

```text
art bird art/bird.png as sprite 16x16
```

Convert it with `cargo t4 art bird --project ../my-game`:

```text
nes.sprites-together  bird would be loaded over kite
  Where   art bird, game.t4:15
  Found   both use tiles 0 to 2 and palette 0   Limit 256 tiles and 4 palettes for all sprites together   calculated
  Shows   The one loaded last replaces the other, and the game shows wrong tiles or colours.
  Fix 1   Put this under the line art bird in game.t4:
            reserve 6
            palette 2 $26 $27 $30
          Then convert again.  calculated
```

Copy the lines you get, because yours hold the colours of your bird. Convert again. Now it fits, and the report ends with what the program needs:

```text
  Next      main.s does not use it yet. Add these lines.
            Below .include "build/art/hill/hill.inc"
                .include "build/art/bird/bird.inc"
            Below copy kite_palette, $3F10, 4
                copy bird_tiles, $1000 + BIRD_TILE_BASE * 16, BIRD_TILE_COUNT * 16
                copy bird_palette + 8, $3F18, 4
            Below @hide:
                lda #100                ; pixels from the left
                sta left
                lda #80                 ; pixels from the top
                sta top
                lda bird_frames_lo
                sta ptr
                lda bird_frames_hi
                sta ptr+1
                jsr add_sprites
```

Put them where it says, build as in step 3 and play. The bird hangs in the air at 100,80. To make it fly, keep its place in memory as `main.s` does with `kite_x` and `kite_y`. The picture of the evening now has a bird in it, so `test` asks you to look at it and store it again.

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
apart boss              sprites: never loaded at the same time as the art boss
table $0000             sprites of 8 by 16: which picture table they are in, $1000 if you say nothing
pin 48 32 at 40         this square is always tile 40, for the game to change
reduce                  always use the nearest picture that fits
clear #ff00ff           sprites: this colour is clear
frame 0 ticks 8         sprites: how long a frame stays
hit 2 2 12 12           sprites: left, top, width and height that can be hit
```

`cargo t4 art`, `run` and `test` leave with 0 when all is well, 1 when something is wrong in the project, 2 when the command was written wrongly, 3 when a tool or emulator is missing and 4 when the fault is ours. Add `--json` to get the same answer for a program.

What these commands do not do yet: our own emulator draws no scrolling and no change part of the way down the screen. Nor does `art` know which backgrounds your game loads together, so give those a `reserve` yourself. When a game scrolls or splits the screen, `run` and `test` say so, and then only a libretro core of Mesen or Nestopia can judge its pictures.
