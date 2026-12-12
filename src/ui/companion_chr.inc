; =============================================================================
; Nib, the wait companion: original 2bpp sprite art (36 tiles, 576 bytes)
; =============================================================================
; Drawn here as text so the art stays reviewable in source. '.' is transparent,
; 1 is the outline, 2 the knit cap and coat, 3 the face and hands. Each body
; strip is 16 pixels wide and 8 tall and becomes two tiles, left then right.
; A pose stacks a cap strip, a face strip and a body strip (16x24) and may add
; a prop and an effect tile. See src/ui/companion.inc for the pose tables.
;
; Tile order (offsets from the consumer's CP_TILE):
;   $00 cap      $02 cap, pom flopped
;   $04 face     $06 eyes shut     $08 looking up   $0A looking down
;   $0C humming
;   $0E body     $10 arm out       $12 arms up      $14 holding
;   $16 stepping $18 crouching
;   $1A pencil   $1B magnifier     $1C open book    $1D sketch sheet
;   $1E eraser   $1F note          $20 sparkle      $21 crate
;   $22 thought  $23 exclamation
; =============================================================================

.if .not .definedmacro(cp_plane)
.macro cp_plane s, o, p
    .local v
    v .set 0
    .repeat 8, I
        v .set (v * 2) + ((((.strat(s, o + I) >= '1') * (.strat(s, o + I) - '0')) >> p) & 1)
    .endrepeat
    .byte v
.endmacro

.macro cp_half o, r0, r1, r2, r3, r4, r5, r6, r7
    .repeat 2, P
        cp_plane r0, o, P
        cp_plane r1, o, P
        cp_plane r2, o, P
        cp_plane r3, o, P
        cp_plane r4, o, P
        cp_plane r5, o, P
        cp_plane r6, o, P
        cp_plane r7, o, P
    .endrepeat
.endmacro

; One 16x8 strip as two tiles.
.macro cp_strip r0, r1, r2, r3, r4, r5, r6, r7
    cp_half 0, r0, r1, r2, r3, r4, r5, r6, r7
    cp_half 8, r0, r1, r2, r3, r4, r5, r6, r7
.endmacro

; One 8x8 prop tile.
.macro cp_tile r0, r1, r2, r3, r4, r5, r6, r7
    cp_half 0, r0, r1, r2, r3, r4, r5, r6, r7
.endmacro
.endif

companion_chr:
; $00 knit cap, pom up
    cp_strip "...........11...", "........111331..", "......1122211...", "....11222221....", "...1222222221...", "..122222222221..", "..111111111111..", "..133333333331.."
; $02 knit cap, pom flopped to the left
    cp_strip "...11...........", "..133111........", "...1122211......", "....12222211....", "...1222222221...", "..122222222221..", "..111111111111..", "..133333333331.."
; $04 face, eyes open
    cp_strip ".13333333333331.", ".13313333331331.", ".13313333331331.", ".13333333333331.", ".13233333333231.", "..133311113331..", "...1133333311...", ".....111111....."
; $06 face, eyes shut and smiling
    cp_strip ".13333333333331.", ".13313333331331.", ".13131333313131.", ".13333333333331.", ".13233333333231.", "..133311113331..", "...1133333311...", ".....111111....."
; $08 face, looking up and to the side
    cp_strip ".13331333333131.", ".13331333333131.", ".13333333333331.", ".13333333333331.", ".13233333333231.", "..133331113331..", "...1133333311...", ".....111111....."
; $0A face, looking down at the work
    cp_strip ".13333333333331.", ".13333333333331.", ".13313333331331.", ".13313333331331.", ".13233333333231.", "..133331133331..", "...1133333311...", ".....111111....."
; $0C face, humming with eyes shut
    cp_strip ".13333333333331.", ".13333333333331.", ".13113333331131.", ".13333333333331.", ".13233311333231.", "..133313313331..", "...1133113311...", ".....111111....."
; $0E body, arms at the sides
    cp_strip "....11222211....", "...1222222221...", "..122222222221..", ".13122222222131.", ".11122222222111.", "...1222112221...", "...1221..1221...", "...1111..1111..."
; $10 body, right arm reaching out
    cp_strip "....11222211....", "...122222222111.", "..1222222222233.", ".1312222222211..", ".111222222221...", "...1222112221...", "...1221..1221...", "...1111..1111..."
; $12 body, both arms up
    cp_strip "33..11222211..33", "1311222222221131", ".11122222222111.", "...1222222221...", "...1222222221...", "...1222112221...", "..1221....1221..", "..111......111.."
; $14 body, hands together in front
    cp_strip "....11222211....", "...1222222221...", "..122222222221..", "..121133331121..", "..111222222111..", "...1222112221...", "...1221..1221...", "...1111..1111..."
; $16 body, stepping
    cp_strip "....11222211....", "...1222222221...", "..122222222221..", ".1312222222221..", ".1112222222131..", "...12221122211..", "..1221....1221..", ".1111......1111."
; $18 body, crouching over something
    cp_strip "................", "....11222211....", "...1222222221...", "..122222222221..", ".13122222222131.", ".11112211221111.", "...1221..1221...", "...1111..1111..."
; $1A pencil
    cp_tile "......13", ".....131", "....121.", "...121..", "..121...", ".121....", ".31.....", "1......."
; $1B magnifying glass
    cp_tile ".1111...", "133331..", "133331..", "133331..", ".1111...", ".....22.", "......22", ".......2"
; $1C open book
    cp_tile "........", "11....11", "13311331", "13311331", "13311331", "12211221", ".111111.", "........"
; $1D sketch sheet with a doodle
    cp_tile "11111111", "13333331", "13311331", "13133131", "13333331", "13331131", "13333331", "11111111"
; $1E eraser
    cp_tile "........", "........", "...1111.", "..12221.", ".122221.", "133331..", "13331...", "1111...."
; $1F music note
    cp_tile "...11...", "...1311.", "...1..31", "...1....", "...1....", ".1131...", "133331..", ".1111..."
; $20 sparkle
    cp_tile "...3....", "...3....", "..323...", "3332333.", "..323...", "...3....", "...3....", "........"
; $21 crate
    cp_tile "........", "11111111", "12222221", "11111111", "12122121", "12122121", "12122121", "11111111"
; $22 thought dots
    cp_tile ".....333", ".....333", ".....333", "..33....", "..33....", "........", "3.......", "........"
; $23 exclamation mark
    cp_tile "..111...", "..131...", "..131...", "..131...", "..111...", "........", "..111...", "..131..."
companion_chr_end:
CP_CHR_BYTES = companion_chr_end - companion_chr
.assert CP_CHR_BYTES = 36 * 16, error, "companion art must be 36 tiles"
