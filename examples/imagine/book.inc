; Pip and Dot. The scene prompt stays editable and is the only text saved.
; 0 is ordinary free drawing. Pages 1..5 are local to this viewing session.
book_page = $031A

; Carry set when this press turns the page. A wrong lead rejoins at the pond.
book_turn:
    lda book_page
    beq @idle
    cmp #2
    bne @down
    lda edge
    and #8
    bne @next
    lda edge
    and #4
    beq @idle
    inc book_page
    bne @next
@down:
    lda edge
    and #4
    beq @idle
    lda book_page
    cmp #5
    bne @next
    lda #0
    sta book_page
@next:
    inc book_page
    ldx book_page
    dex
    txa
    and #3
    sta seed
    jsr load_example
    jsr editor
    jsr im_begin
    sec
    rts
@idle:
    clc
    rts

; Only the 38 caption sprites before Nib are available. Each line has
; eight positions. Spaces advance X without consuming an OAM entry.
book_caption:
    ldx book_page
    dex
    lda book_lo,x
    sta ptr
    lda book_hi,x
    sta ptr+1
    ldx #0
@line:
    txa
    lsr
    lsr
    lsr
    tay
    lda book_y,y
    sta ypos
@char:
    txa
    tay
    lda (ptr),y
    cmp #' '
    beq @advance
    ldy row
    cpy #38*4
    bcs @done
    pha
    txa
    and #7
    asl
    asl
    asl
    clc
    adc #96
    sta xpos
    pla
    jsr glyph
@advance:
    inx
    cpx #48
    beq @done
    txa
    and #7
    beq @line
    bne @char
@done:
    lda #0
    sta book_tick
    lda #2
    sta mode
    rts

book_y:.byte 25,34,43,52,204,216
book_lo:.byte <hide,<seek,<doors,<chorus,<found
book_hi:.byte >hide,>seek,>doors,>chorus,>found
hide:   .byte "PIP AND ","DOT PLAY","HIDE AND"," SEEK!  ","D NEXT  ","B EDIT  "
seek:   .byte "SPLASH! "," THEN A "," MEOW..."," WHERE? ","U TOWN  ","D POND  "
doors:  .byte "3 HOUSES","NO DOT. ","WET PAW "," PRINTS!","D POND  ","B EDIT  "
chorus: .byte "4 FROGS ","MEOW IN "," A ROW. ","...DOT? ","D NEXT  ","B EDIT  "
found:  .byte "DOT SAYS","MY CLASS","CAN MEOW"," NOW!   ","D AGAIN ","B EDIT  "
.assert *-hide = 5*48, error, "book page size"

; Two short calls at the fork, a four-note roll call at the pond and
; the same four notes reversed on the way home. The text carries the clue
; with audio muted. Play once, with the envelope and length set by the APU.
book_tick = $031B
book_sound:
    lda book_page
    beq @quiet
    lda mode
    cmp #2
    bne @quiet
    lda book_tick
    cmp #32
    bcs @quiet
    inc book_tick
    and #7
    bne @quiet
    lda book_tick
    lsr
    lsr
    lsr
    sta scratch
    lda book_page
    sec
    sbc #1
    asl
    asl
    ora scratch
    tax
    lda book_notes,x
    beq @quiet
    tax
    lda #1
    sta $4015
    lda #$82
    sta $4000
    lda #0
    sta $4001
    stx $4002
    lda #$18
    sta $4003
@quiet:
    rts
book_notes:
    .byte 213,169,0,0
    .byte 142,0,169,0
    .byte 213,213,213,0
    .byte 213,169,142,106
    .byte 106,142,169,213
