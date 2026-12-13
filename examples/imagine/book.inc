; Pip and Dot. The scene prompt stays editable and is the only text saved.
; 0 is ordinary free drawing. Pages 1..5 are local to this viewing session.
book_page = $031A

; Carry set when this press turns the page. A wrong lead rejoins at the pond.
book_turn:
    lda magic
    beq :+
    jmp magic_turn
:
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
    cmp #5
    bne :+
    lda edge
    and #8
    beq :+
    lda #1
    jmp magic_draw
:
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
found:  .byte "DOT SAYS","MY CLASS","CAN MEOW"," NOW!   ","D AGAIN ","U MAGIC "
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

; After the reunion, let the player swap the two swimmers and
; double their tails without retyping. Keep normal save and remix.
magic = $031C
magic_turn:
    lda edge
    and #12
    beq @idle
    cmp #8
    beq @swap
    lda magic
    sec
    sbc #1
    eor #2
    jmp @pick
@swap:
    lda magic
    sec
    sbc #1
    eor #1
@pick:
    clc
    adc #1
    jmp magic_draw
@idle:
    clc
    rts
magic_draw:
    sta magic
    tax
    lda #0
    sta book_page
    ldy magic_offsets-1,x
    ldx #0
@copy:
    lda magic_text,y
    beq @draw
    sta txt,x
    iny
    inx
    bne @copy
@draw:
    stx length
    jsr editor
    jsr im_begin
    sec
    rts
magic_keys:.byte "U SWAP ","D COUNT"
magic_offsets:.byte 0,swim-magic_text,fins-magic_text,curls-magic_text
magic_text:.asciiz "CAT WITH FISH TAIL"
swim:.asciiz "FISH WITH CAT TAIL"
fins:.asciiz "CAT WITH TWO FISH TAILS"
curls:.asciiz "FISH WITH TWO CAT TAILS"
.assert *-curls <= 25 .and curls-fins <= 25 .and fins-swim <= 25 .and swim-magic_text <= 25, error, "magic prompt too long"
