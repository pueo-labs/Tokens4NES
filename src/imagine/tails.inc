; Layouts 10..13 keep the body in the learned lane. Only consume a complete
; suffix. If any word fails, leave the ordinary free text decoder in charge.
tail_clause:
    ldx #1
@seek:
    cpx length
    bcs @none
    lda txt,x
    cmp #' '
    bne @next
    stx split_pos
    ldy #0
    jsr tail_word
    bcs @count
    ldy #1
    jsr tail_word
    bcs @count
@next:
    inx
    bne @seek
@none:
    clc
    rts
@count:
    ldy #2
@try:
    jsr tail_word
    bcs @got
    ldy opidx
    iny
    cpy #7
    bne @try
    lda #2
    sta opidx
@got:
    lda #10
    ldy opidx
    cpy #5
    bcc :+
    lda #12
:
    sta scratch
    ldy #7
    jsr tail_word
    bcs @end
    ldy #8
    jsr tail_word
    bcc @retry
    inc scratch
@end:
    lda scratch
    cmp #12
    bcc @check
    cpx length
    bcs @retry
    lda txt,x
    cmp #'S'
    bne @retry
    inx
@check:
    cpx length
    bne @retry
    lda scratch
    sta layout
    lda split_pos
    sta limit
    sec
    rts
@retry:
    ldx split_pos
    jmp @next
tail_word:
    sty opidx
    lda tail_lo,y
    sta layout_ptr
    lda tail_hi,y
    sta layout_ptr+1
    jmp match_word
tw_with:.asciiz " WITH "
tw_has:.asciiz " HAS "
tw_one:.asciiz "ONE "
tw_a:.asciiz "A "
tw_1:.asciiz "1 "
tw_cat:.asciiz "CAT TAIL"
tw_fish:.asciiz "FISH TAIL"
tail_lo:.byte <tw_with,<tw_has,<tw_one,<tw_a,<tw_1,<two_word,<two_digit,<tw_cat,<tw_fish
tail_hi:.byte >tw_with,>tw_has,>tw_one,>tw_a,>tw_1,>two_word,>two_digit,>tw_cat,>tw_fish
.assert tail_hi-tail_lo = 9 .and *-tail_hi = 9, error, "tail tokens"

; Find the nearest ink on the central scan line. Leave a blank canvas
; alone if there is no anchor. All part ink stays to the right of it.
attach_tail:
    ldx #19
@anchor:
    lda final_pixels+15*32,x
    bne @join
    dex
    cpx #4
    bcs @anchor
    rts
@join:
    lda #3
@link:
    inx
    sta final_pixels+15*32,x
    cpx #20
    bne @link
    lda layout
    cmp #12
    bcs @two
    lda #<(final_pixels+12*32+21)
    ldx #>(final_pixels+12*32+21)
    jmp tail_stamp
@two:
    lda #3
.repeat 11,I
    sta final_pixels+(10+I)*32+20
.endrepeat
    lda #<(final_pixels+7*32+21)
    ldx #>(final_pixels+7*32+21)
    jsr tail_stamp
    lda #<(final_pixels+17*32+21)
    ldx #>(final_pixels+17*32+21)
tail_stamp:
    sta lowptr
    stx lowptr+1
    lda layout
    and #1
    asl
    asl
    asl
    tax
@row:
    lda tail_bits,x
    sta acc
    ldy #7
@col:
    lsr acc
    bcc :+
    lda #3
    sta (lowptr),y
:
    dey
    bpl @col
    lda lowptr
    clc
    adc #32
    sta lowptr
    bcc :+
    inc lowptr+1
:
    inx
    txa
    and #7
    bne @row
    rts
tail_bits:
    .byte %00001110,%00011011,%00000011,%11000011
    .byte %01111110,%00000000,%00000000,%00000000
    .byte %00000011,%00001111,%00111110,%11111100
    .byte %00111100,%00011110,%00001111,%00000011
