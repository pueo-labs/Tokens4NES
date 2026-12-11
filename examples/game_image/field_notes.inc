.include "src/native_screen.inc"
.scope image
.include "src/imagine/component.inc"
.endscope

; The game owns the notebook, controls, VRAM and the following storage.
job=$40
selection=$41
stamps=$42
commits=$43
displayed=$44
tile_number=$45
tile_base=$46
plane_low=$47
plane_high=$48
out_row=$49
offset=$4A
source_ptr=$4B
tile_bytes=$0300
IDLE=0
GENERATE=1
UPLOAD=2
PUBLISH=3
STARTING=4

game_boot:
    jsr clear_screen
    lda #$FF
    sta displayed
    lda #$80
    sta tile_base
    jsr dress_notebook
    at $3F00
    ldx #0
@palette:
    lda notebook_palette,x
    sta DATA
    inx
    cpx #16
    bne @palette
    at $23C1
    .repeat 6
        lda #$55
        sta DATA
    .endrepeat
    ; The right half always uses palette three. For a single subject, its
    ; ramp matches palette two. The view starts on a 16x16 palette boundary.
    at $23D3
    lda #$A0
    sta DATA
    lda #$F0
    sta DATA
    at $23DB
    lda #$AA
    sta DATA
    lda #$FF
    sta DATA
    at $23E3
    lda #$0A
    sta DATA
    lda #$0F
    sta DATA
    label_at $2068,title
    label_at $20A8,chapter
    label_at $212B,top_mount
    label_at $224B,bottom_mount
    .repeat 8,R
        at ($214B+32*R)
        lda #FRAME_L
        sta DATA
        at ($2154+32*R)
        lda #FRAME_R
        sta DATA
    .endrepeat
    label_at $22E4,controls
    label_at $2304,actions
    jsr draw_choice
    jsr draw_book
    jsr idle_label
@frame:
    ; Prepare the next 16 pattern bytes while the PPU is scanning out.
    lda job
    cmp #UPLOAD
    bne :+
    jsr pack_tile
:
    jsr vblank
    jsr read_pad
    lda job
    beq @idle
    lda edge
    and #$40
    beq @pending
    jsr image::cancel
    lda #IDLE
    sta job
    jsr idle_label
    jmp @finish
@pending:
    lda job
    cmp #UPLOAD
    bne :+
    jsr upload_tile
    jmp @finish
:
    cmp #PUBLISH
    bne @finish
    jsr publish_card
    jmp @finish
@idle:
    lda edge
    and #3
    beq :+
    lda selection
    eor #1
    sta selection
    jsr draw_choice
:
    lda edge
    and #$80
    beq @finish
    lda #STARTING
    sta job
    label_at $2288,developing
@finish:
    jsr finish_frame
    lda job
    cmp #STARTING
    bne @compute
    jsr begin_card
    jmp @frame
@compute:
    cmp #GENERATE
    bne @frame
    jsr image::step
    lda image::mode
    cmp #3
    beq :+
    jmp @frame
:
    lda #0
    sta tile_number
    lda #UPLOAD
    sta job
    jmp @frame

begin_card:
    ldx selection
    lda caption_lo,x
    sta ptr
    lda caption_hi,x
    sta ptr+1
    ldy #0
@text:
    lda (ptr),y
    beq @send
    sta image::txt,y
    iny
    bne @text
@send:
    tya
    tax
    lda selection
    jsr image::start
    bcs @invalid
    lda #GENERATE
    sta job
    rts
@invalid:
    lda #IDLE
    sta job
    rts

; A tile covers 4x4 of the model's row-major samples. Each sample expands
; to a 2x2 square on screen. Keep both bitplanes in game-owned tile_bytes.
pack_tile:
    lda tile_number
    and #8
    asl
    asl
    asl
    asl
    sta source_ptr
    lda tile_number
    and #7
    asl
    asl
    ora source_ptr
    sta source_ptr
    lda tile_number
    lsr
    lsr
    lsr
    lsr
    clc
    adc #>image::final_pixels
    sta source_ptr+1
    ldx #0
    stx out_row
    stx offset
@row:
    lda #0
    sta plane_low
    sta plane_high
    ldy offset
@sample:
    lda (source_ptr),y
    tax
    lda plane_low
    asl
    asl
    ora doubled_low,x
    sta plane_low
    lda plane_high
    asl
    asl
    ora doubled_high,x
    sta plane_high
    iny
    tya
    and #3
    bne @sample
    ldx out_row
    lda plane_low
    sta tile_bytes,x
    sta tile_bytes+1,x
    lda plane_high
    sta tile_bytes+8,x
    sta tile_bytes+9,x
    inx
    inx
    stx out_row
    lda offset
    clc
    adc #32
    sta offset
    cpx #8
    bne @row
    rts

upload_tile:
    lda tile_number
    ora tile_base
    pha
    lsr
    lsr
    lsr
    lsr
    sta ADDR
    pla
    asl
    asl
    asl
    asl
    sta ADDR
    ldx #0
@byte:
    lda tile_bytes,x
    sta DATA
    inx
    cpx #16
    bne @byte
    inc tile_number
    lda tile_number
    cmp #64
    bne @done
    lda #PUBLISH
    sta job
@done:
    rts

publish_card:
    at $3F09
    lda image::first_hue
    jsr write_ink
    at $3F0D
    lda image::hue
    jsr write_ink
    ldx tile_base
    .repeat 8,R
        at ($214C+32*R)
        .repeat 8
            stx DATA
            inx
        .endrepeat
    .endrepeat
    lda tile_base
    eor #$40
    sta tile_base
    ldx selection
    stx displayed
    lda stamp_bits,x
    ora stamps
    sta stamps
    inc commits
    lda #IDLE
    sta job
    jsr draw_book
    jmp idle_label
write_ink:
    tax
    lda shadow,x
    sta DATA
    lda color,x
    sta DATA
    lda light,x
    sta DATA
    rts
draw_choice:
    ldx selection
    lda site_icons,x
    tax
    at $20C5
    stx DATA
    inx
    stx DATA
    at $20E5
    inx
    stx DATA
    inx
    stx DATA
    at $20E8
    ldx selection
    lda choice_lo,x
    sta ptr
    lda choice_hi,x
    sta ptr+1
    jmp print
draw_book:
    label_at $22A8,book
    ldx stamps
    lda totals,x
    sta DATA
    lda #'/'
    sta DATA
    lda #'2'
    sta DATA
    rts
idle_label:
    lda stamps
    cmp #3
    beq @full
    label_at $2288,ready
    rts
@full:
    label_at $2288,complete
    rts

title:.asciiz "DUSK FIELD NOTES"
chapter:.asciiz "CHOOSE A SIGHTING"
top_mount:.byte FRAME_TL,FRAME_T,FRAME_T,FRAME_T,FRAME_T,FRAME_T,FRAME_T,FRAME_T,FRAME_T,FRAME_TR,0
bottom_mount:.byte FRAME_BL,FRAME_B,FRAME_B,FRAME_B,FRAME_B,FRAME_B,FRAME_B,FRAME_B,FRAME_B,FRAME_BR,0
site_icons:.byte CAT_ICON,MOON_ICON
controls:.asciiz "LEFT/RIGHT  PICK A SITE"
actions:.asciiz "A  DEVELOP     B  CANCEL"
developing:.asciiz "MAKING THE PRINT "
ready:.asciiz "FIELD GLASS READY"
complete:.asciiz "SURVEY COMPLETE  "
book:.asciiz "FIELD BOOK  "
totals:.byte "0112"
choice_cat:.asciiz "01  THE ALLEY   "
choice_moon:.asciiz "02  TWILIGHT SKY"
choice_lo:.byte <choice_cat,<choice_moon
choice_hi:.byte >choice_cat,>choice_moon
cat:.asciiz "CAT"
twilight:.asciiz "SUN AND MOON"
caption_lo:.byte <cat,<twilight
caption_hi:.byte >cat,>twilight
stamp_bits:.byte 1,2
doubled_low:.byte 0,3,0,3
doubled_high:.byte 0,0,3,3
notebook_palette:.byte $0F,$0C,$28,$30,$0F,$08,$18,$28,$0F,$0C,$2C,$30,$0F,$0C,$2C,$30
shadow:.byte $06,$07,$09,$01
color:.byte $16,$17,$19,$21
light:.byte $36,$37,$39,$31

.include "examples/game_image/notebook_art.inc"
