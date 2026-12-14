; =============================================================================
; Nib, the wait companion: original 2bpp sprite art (36 tiles, 576 bytes)
; =============================================================================
; Drawn here as text so the art stays reviewable in source. '.' is transparent,
; 1 is the outline, 2 the helm, beard and tunic, 3 the face and hands. Each body
; strip is 16 pixels wide and 8 tall and becomes two tiles, left then right.
; A pose stacks a helm strip, a face strip and a body strip (16x24) and may add
; a prop and an effect tile. See src/ui/companion.inc for the pose tables.
;
; Tile order (offsets from the consumer's CP_TILE):
;   $00 helm     $02 helm, shifted glint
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
        .assert (.strat(s, o + I) = '.') .or ((.strat(s, o + I) >= '1') .and (.strat(s, o + I) <= '3')), error, "Nib pixel must be transparent or an ink from 1 to 3"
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
    .assert .strlen(r0)=16 .and .strlen(r1)=16 .and .strlen(r2)=16 .and .strlen(r3)=16, error, "Nib strip width"
    .assert .strlen(r4)=16 .and .strlen(r5)=16 .and .strlen(r6)=16 .and .strlen(r7)=16, error, "Nib strip width"
    cp_half 0, r0, r1, r2, r3, r4, r5, r6, r7
    cp_half 8, r0, r1, r2, r3, r4, r5, r6, r7
.endmacro

; One 8x8 prop tile.
.macro cp_tile r0, r1, r2, r3, r4, r5, r6, r7
    .assert .strlen(r0)=8 .and .strlen(r1)=8 .and .strlen(r2)=8 .and .strlen(r3)=8, error, "Nib prop width"
    .assert .strlen(r4)=8 .and .strlen(r5)=8 .and .strlen(r6)=8 .and .strlen(r7)=8, error, "Nib prop width"
    cp_half 0, r0, r1, r2, r3, r4, r5, r6, r7
.endmacro
.endif

companion_chr:
; $00 rounded iron helm with a raised ridge and riveted brow band
    cp_strip ".....111111.....", "...1122332211...", "..123213312221..", "..132213312221..", ".12222133122221.", ".12222133122221.", ".11111133111111.", ".12322333223221."
; $02 light catches the other side of the ridge
    cp_strip ".....111111.....", "...1122332211...", "..122213312321..", "..122213312231..", ".12222133122221.", ".12222133122221.", ".11111133111111.", ".12322333223221."
; $04 steady gaze under the nose guard
    cp_strip ".12111133111121.", ".12331322313321.", ".12331322313321.", ".12233333333221.", "..122122221221..", "..122211112221..", "..112222222211..", "...1222112221..."
; $06 eyes shut
    cp_strip ".12111133111121.", ".12333322333321.", ".12111322311121.", ".12233333333221.", "..122122221221..", "..122211112221..", "..112222222211..", "...1222112221..."
; $08 glancing up
    cp_strip ".12333133133321.", ".12331122113321.", ".12333322333321.", ".12233333333221.", "..122122221221..", "..122211112221..", "..112222222211..", "...1222112221..."
; $0A eyes down on the page
    cp_strip ".12111133111121.", ".12333322333321.", ".12331322313321.", ".12231333313221.", "..122122221221..", "..122211112221..", "..112222222211..", "...1222112221..."
; $0C humming
    cp_strip ".12111133111121.", ".12333322333321.", ".12111322311121.", ".12233333333221.", "..122122221221..", "..122211112221..", "...1222112221...", "...1222112221..."
; $0E mantle, beard rings, belt and boots
    cp_strip "..1331331133133.", ".133312211221331", ".122211211211221", ".122121111212221", ".133111331111331", ".11122211222111.", "...1221..1221...", "..11111..11111.."
; $10 reaching for a tool
    cp_strip "..1331331133133.", ".133312211221331", ".122211211211223", ".122121111211333", ".13311133111111.", ".111222112221...", "...1221..1221...", "..11111..11111.."
; $12 both arms raised
    cp_strip "33.3313311331.33", "1313312211221331", "1221211211212221", ".11222111122211.", "...1111331111...", "...1222112221...", "..1221....1221..", ".11111....11111."
; $14 holding the book
    cp_strip "..1331331133133.", ".133312211221331", ".122211211211221", ".122131111312221", "..113311113311..", "...1222112221...", "...1221..1221...", "..11111..11111.."
; $16 walking
    cp_strip "..1331331133133.", ".133312211221331", ".122211211211221", ".122121111212221", ".133111331111331", ".11122211222111.", "..1221....1221..", ".1111......1111."
; $18 leaning down into the crate
    cp_strip "...13133113313..", "..1331221122133.", ".122211211211221", ".133121111212331", ".11111133111111.", "...1222112221...", "..1221....1221..", ".11111....11111."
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
