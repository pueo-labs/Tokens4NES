.include "src/native_screen.inc"
.include "src/imagine/state.inc"
.include "src/imagine/table_macros.inc"
kx=$11
ky=$12
oldkey=$1D
tile=$30
bits=$31
quad=$33
patch=$34

game_boot:
    at $1000
    lda #<atlas
    sta ptr
    lda #>atlas
    sta ptr+1
    ldx #16
    ldy #0
@atlas:
    lda (ptr),y
    sta DATA
    iny
    bne @atlas
    inc ptr+1
    dex
    bne @atlas
    jsr im_cp_boot
    lda #$FF
    sta im_cur
    jsr editor
main:
    jsr im_companion
    jsr book_sound
    jsr im_ram_idle
    jsr vblank
    jsr im_ram_on
    jsr read_pad
    jsr im_note_flush
    jsr im_cp_vblank
    lda mode
    bne :+
    jmp @keys
:
    cmp #3
    bne :+
    jsr gallery
    jmp @show
:
    cmp #2
    beq @view
    lda edge
    and #$40
    beq @busy
    lda #0
    sta book_page
    sta magic
    jsr editor
    jmp @show
@busy:
    lda edge
    and #$80
    beq :+
    jsr cp_poke                 ; A during the wait: Nib looks up and waves
:
    lda cp_on
    beq :+
    jmp @show
:
    label_at $22E3,ink_label
    at $22EC
    lda index
    jsr hexprint
    jmp @show
@view:
    jsr book_turn
    bcc :+
    jmp @show
:
    lda edge
    and #$40
    beq :+
    lda #0
    sta book_page
    sta magic
    jsr editor
    jmp @show
:
    lda edge
    and #$80
    beq :+
    inc seed
    lda seed
    and #3
    sta seed
    jsr editor
    jsr im_begin
    jmp @show
:
    lda edge
    and #$10
    beq @gallery_keys
    jsr editor
    jsr im_begin
    jmp @show
@gallery_keys:
    jsr im_view_keys
    jmp @show
@keys:
    jsr edit_input
@show:
    lda #0
    sta $2003
    lda #2
    sta $4014
    lda #0
    sta SCROLL
    sta SCROLL
    lda mode
    cmp #2
    bne :+
    lda #$10
    bne @ctrl
:
    lda #0
@ctrl:
    sta PPUCTRL
    lda #$1E
    sta PPUMASK
    jsr im_service
    lda mode
    cmp #1
    beq :+
    jmp main
:
    jsr work
    jmp main

editor:
    jsr clear_screen
    lda #0
    sta mode
    ldx #0
    lda #$FF
@hide:
    sta $0200,x
    inx
    bne @hide
    at $3F00
    ldx #0
@palette:
    lda editor_palette,x
    sta DATA
    inx
    cpx #32
    bne @palette
    label_at $2064,title
    label_at $20C3,caption_label
    label_at $2283,keys_help
    label_at $22A3,send_help
    label_at $2303,view_help
    label_at $2323,sample_help
    ldx #0
@row:
    txa
    lsr
    lsr
    lsr
    tay
    lda key_hi,y
    sta ADDR
    lda key_lo,y
    sta ADDR
    ldy #8
@key:
    lda #' '
    sta DATA
    lda keys,x
    sta DATA
    lda #' '
    sta DATA
    inx
    dey
    bne @key
    cpx #40
    bne @row
    jsr draw_draft
    jmp draw_focus

edit_input:
    lda edge
    and #$10
    beq @editing
    lda length
    bne :+
    lda #2                      ; empty description: open the gallery
    sta im_req
    rts
:
    jmp im_begin
@editing:
    lda edge
    and #$20
    beq :+
    inc seed
    lda seed
    and #3
    sta seed
:
    lda edge
    and #2
    beq :+
    dec kx
:
    lda edge
    and #1
    beq :+
    inc kx
:
    lda kx
    and #7
    sta kx
    lda edge
    and #8
    beq :+
    ldx ky
    bne @up
    ldx #5
@up:
    dex
    stx ky
:
    lda edge
    and #4
    beq :+
    inc ky
    lda ky
    cmp #5
    bcc :+
    lda #0
    sta ky
:
    lda edge
    and #$40
    beq :+
    lda length
    bne @erase
    jsr load_example
    lda seed
    clc
    adc #1
    sta book_page
    jmp @draw
@erase:
    lda #0
    sta book_page
    sta magic
    dec length
:
    lda edge
    and #$80
    beq @draw
    ldx length
    cpx #24
    bcs @draw
    lda ky
    asl
    asl
    asl
    ora kx
    tay
    lda keys,y
    cmp #'_'
    bne :+
    lda #' '
:
    sta txt,x
    lda #0
    sta book_page
    sta magic
    inc length
@draw:
    lda edge
    beq @done
    jsr draw_draft
    jsr draw_focus
@done:
    rts
draw_draft:
    at $2103
    ldx #0
@loop:
    lda #' '
    cpx length
    bcs :+
    lda txt,x
:
    sta DATA
    inx
    cpx #24
    bne @loop
    at $22BD
    lda seed
    clc
    adc #'1'
    sta DATA
    rts
draw_focus:
    ldx oldkey
    jsr focus_addr
    lda #' '
    sta DATA
    lda ky
    asl
    asl
    asl
    ora kx
    tax
    stx oldkey
    jsr focus_addr
    lda #'>'
    sta DATA
    rts
focus_addr:
    txa
    and #7
    sta scratch
    asl
    clc
    adc scratch
    sta scratch
    txa
    lsr
    lsr
    lsr
    tay
    lda key_hi,y
    sta ADDR
    lda key_lo,y
    clc
    adc scratch
    sta ADDR
    rts

.include "src/imagine/kernel.inc"
.include "examples/imagine/gallery.inc"
.include "examples/imagine/companion.inc"

; Rasterize any 32x32 two-bit output exactly. Every atlas tile represents
; four arbitrary palette indices at 4x magnification.
gallery:
    jsr clear_screen
    at $3F00
    lda im_restored
    beq @hues
    ldx #0
@saved_pal:
    lda SVB_PAL,x
    sta DATA
    inx
    cpx #16
    bne @saved_pal
    beq @sprite_pal
@hues:
    lda first_hue
    asl
    asl
    asl
    asl
    tax
    ldy #0
@pal:
    lda inks,x
    sta DATA
    inx
    iny
    cpy #8
    bne :+
    lda second_start
    beq :+
    lda hue
    asl
    asl
    asl
    asl
    tax
:
    cpy #16
    bne @pal
@sprite_pal:
    ldx #0
@sprites:
    lda editor_palette+16,x
    sta DATA
    inx
    cpx #16
    bne @sprites
    lda #0
    sta row
@row:
    ldx row
    lda canvas_hi,x
    sta ADDR
    lda canvas_lo,x
    sta ADDR
    txa
    and #3
    lsr
    ror
    ror
    and #$C0
    sta pixptr
    txa
    lsr
    lsr
    clc
    adc #$6C
    sta pixptr+1
    lda #0
    sta col
@tile:
    ldy col
    lda (pixptr),y
    sta tile
    iny
    lda (pixptr),y
    asl
    asl
    ora tile
    sta tile
    tya
    clc
    adc #32
    tay
    lda (pixptr),y
    asl
    asl
    asl
    asl
    asl
    asl
    ora tile
    sta tile
    dey
    lda (pixptr),y
    asl
    asl
    asl
    asl
    ora tile
    sta DATA
    inc col
    inc col
    lda col
    cmp #32
    bne @tile
    inc row
    lda row
    cmp #16
    bne @row
    lda im_restored
    beq @density_attrs
    ldx #0
    ldy #0
@saved_row:
    lda #$23
    sta ADDR
    lda attr_lo,x
    sta ADDR
.repeat 4
    lda SVB_ATTR,y
    sta DATA
    iny
.endrepeat
    inx
    cpx #4
    bne @saved_row
    lda #0
    sta im_restored
    jmp @attrs_done
@density_attrs:
    ; Choose each hardware quadrant palette from its 4x4 pixel ink density.
    lda #0
    sta row
@arow:
    ldx row
    lda #$23
    sta ADDR
    lda attr_lo,x
    sta ADDR
    lda #0
    sta col
@attr:
    lda #0
    sta bits
    lda #3
    sta quad
@quarter:
    lda col
    asl
    asl
    asl
    sta xpos
    lda quad
    and #1
    asl
    asl
    clc
    adc xpos
    sta xpos
    lda row
    asl
    asl
    asl
    sta ypos
    lda quad
    and #2
    asl
    clc
    adc ypos
    sta ypos
    jsr density
    ldx second_start
    beq @density_done
    lsr
    sta scratch
    lda layout
    cmp #2
    bne @vertical
    lda xpos
    jmp @which
@vertical:
    lda ypos
    ldx layout
    cpx #4
    bne @which
    eor #16
@which:
    and #16
    lsr
    lsr
    lsr
    ora scratch
@density_done:
    sta scratch
    lda bits
    asl
    asl
    ora scratch
    sta bits
    dec quad
    bpl @quarter
    lda bits
    sta DATA
    inc col
    lda col
    cmp #4
    bne @attr
    inc row
    lda row
    cmp #4
    beq :+
    jmp @arow
:
@attrs_done:
    lda #0
    sta row
    lda book_page
    beq :+
    jmp book_caption
:
    ldx #0
    lda #25
    sta ypos
    lda #0
    sta col
@caption:
    cpx length
    beq @hint
    lda txt,x
    cmp #' '
    bne @letter
    ; Wrap a complete following word if it fits on its own sprite line.
    txa
    tay
    lda col
    sta scratch
@look:
    iny
    cpy length
    beq @break_test
    lda txt,y
    cmp #' '
    beq @break_test
    inc scratch
    jmp @look
@break_test:
    lda scratch
    cmp #8
    bcc @letter
    jsr next_caption_line
    inx
    jmp @caption
@letter:
    lda col
    cmp #8
    bne :+
    jsr next_caption_line
:
    lda col
    asl
    asl
    asl
    clc
    adc #96
    sta xpos
    lda txt,x
    jsr glyph
    inc col
    inx
    jmp @caption
@hint:
    ldx #0
@legend:
    cpx #14
    beq @done
    txa
    cmp #7
    bcc @upper
    sbc #7
@upper:
    asl
    asl
    asl
    clc
    adc #100
    sta xpos
    lda #204
    cpx #7
    bcc :+
    lda #216
:
    sta ypos
    lda magic
    beq :+
    lda magic_keys,x
    jmp :++
:
    lda legend,x
:
    jsr glyph
    inx
    bne @legend
@done:
    lda #2
    sta mode
    rts
next_caption_line:
    lda #0
    sta col
    lda ypos
    clc
    adc #9
    sta ypos
    rts
glyph:
    ldy row
    sta $0201,y
    lda ypos
    sta $0200,y
    lda #0
    sta $0202,y
    lda xpos
    sta $0203,y
    iny
    iny
    iny
    iny
    sty row
    rts
density:
    lda ypos
    and #7
    asl
    asl
    asl
    asl
    asl
    clc
    adc xpos
    sta pixptr
    lda ypos
    lsr
    lsr
    lsr
    clc
    adc #$6C
    sta pixptr+1
    lda #0
    sta acc
    ldx #4
@line:
    ldy #0
@sum:
    lda (pixptr),y
    clc
    adc acc
    sta acc
    iny
    cpy #4
    bne @sum
    lda pixptr
    clc
    adc #32
    sta pixptr
    bcc :+
    inc pixptr+1
:
    dex
    bne @line
    lda acc
    cmp #8
    bcc @zero
    cmp #17
    bcc @one
    cmp #31
    bcc @two
    lda #3
    rts
@two: lda #2
    rts
@one: lda #1
    rts
@zero: lda #0
    rts
hexprint:
    pha
    lsr
    lsr
    lsr
    lsr
    tax
    lda hex,x
    sta DATA
    pla
    and #15
    tax
    lda hex,x
    sta DATA
    rts
title:.asciiz "IMAGINE / PIXEL STUDIO"
caption_label:.asciiz "DESCRIPTION / 24 CHAR MAX"
keys_help:.asciiz "A TYPE   B ERASE   _ SPACE"
send_help:.asciiz "START DRAW   SELECT STYLE"
sample_help:.asciiz "BLANK: B STORY  START LOAD"
view_help:.asciiz "PICTURE: B EDIT  A REMIX"
ink_label:.asciiz "INK PASS "
legend:.byte "A REMIX","B EDIT "
keys:.byte "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_!?."
hex:.byte "0123456789ABCDEF"
salts:
    image_style_salts
.delmacro image_style_salts
key_lo:.byte $44,$84,$C4,$04,$44
key_hi:.byte $21,$21,$21,$22,$22
canvas_lo:
.repeat 16,R
.byte <($2108+32*R)
.endrepeat
canvas_hi:
.repeat 16,R
.byte >($2108+32*R)
.endrepeat
attr_lo:.byte $D2,$DA,$E2,$EA
ink_lo:
    image_ink_addresses 0
ink_hi:
    image_ink_addresses 8
.delmacro image_ink_addresses
editor_palette:.byte $0F,$0C,$2C,$30,$0F,$02,$12,$32,$0F,$06,$16,$26,$0F,$07,$17,$27
.byte $0F,$10,$20,$30,$0F,$09,$19,$29,$0F,$01,$21,$31,$0F,$02,$22,$37
inks:
.ifdef INK_LAYERS
.byte $0F,$06,$16,$36,$0F,$06,$26,$36,$0F,$06,$26,$37,$0F,$06,$26,$30
.byte $0F,$07,$27,$37,$0F,$07,$27,$38,$0F,$07,$27,$37,$0F,$07,$27,$30
.byte $0F,$09,$29,$39,$0F,$09,$29,$3A,$0F,$09,$2A,$39,$0F,$09,$2A,$30
.byte $0F,$02,$21,$31,$0F,$02,$21,$32,$0F,$02,$2C,$31,$0F,$02,$21,$30
.else
.byte $0F,$06,$16,$36,$0F,$07,$16,$26,$0F,$06,$26,$37,$0F,$16,$27,$30
.byte $0F,$07,$17,$27,$0F,$08,$18,$28,$0F,$07,$27,$38,$0F,$17,$28,$30
.byte $0F,$09,$19,$29,$0F,$0A,$1A,$2A,$0F,$09,$29,$39,$0F,$19,$2A,$30
.byte $0F,$01,$11,$21,$0F,$02,$12,$22,$0F,$0C,$2C,$31,$0F,$11,$21,$30
.endif
.include "src/imagine/layout.inc"
.include "src/ui/companion_chr.inc"
atlas:
.repeat 256,T
  .repeat 2,P
    .repeat 8,LINE
        .byte ($F0*((T >> (P+4*(LINE/4))) & 1)) | ($0F*((T >> (P+2+4*(LINE/4))) & 1))
    .endrepeat
  .endrepeat
.endrepeat

; Empty draft only. Select changes the style and its example. Samples use
; the ordinary caption buffer, so every letter can be edited before drawing.
load_example:
    ldx seed
    lda example_lo,x
    sta ptr
    lda example_hi,x
    sta ptr+1
    ldy #0
@letter:
    lda (ptr),y
    beq @done
    sta txt,y
    iny
    cpy #24
    bne @letter
@done:
    sty length
    rts
example_lo:.byte <twins,<night,<town,<pond
example_hi:.byte >twins,>night,>town,>pond
twins:.asciiz "TWO BLUE CATS"
night:.asciiz "GOLD MOON OVER BLUE CAT"
town:.asciiz "THREE RED HOUSES"
pond:.asciiz "FOUR GREEN FROGS"
.include "examples/imagine/book.inc"
