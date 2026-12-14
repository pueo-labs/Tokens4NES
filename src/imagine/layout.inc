; Interpret placement words independently from the learned pixel decoder.
; layout 0 full, 1 small, 2 beside, 3 above, 4 under, 5 left, 6 right, 7 pair, 8 trio, 9 quartet.
prepare_layout:
    lda #0
    sta layout
    sta part
    sta first_start
    sta second_start
    lda length
    sta limit
    ldx #0
@seek:
    cpx length
    beq @single
    lda txt,x
    cmp #' '
    bne @next
    cpx #0
    beq @next
    stx split_pos
    ldy #0
@op:
    lda rel_lo,y
    sta layout_ptr
    lda rel_hi,y
    sta layout_ptr+1
    sty opidx
    jsr match_word
    bcs @split
    ldy opidx
    iny
    cpy #7
    bne @op
@next:
    inx
    jmp @seek
@split:
    ; match_word leaves X at the first byte of the second clause.
    cpx length
    bcs @single
    stx second_start
    lda split_pos
    sta limit
    ldy opidx
    lda relations,y
    sta layout
    rts
@single:
    jsr tail_clause
    bcc :+
    rts
:
    ldy #0
@prefix:
    ldx #0
    lda unary_lo,y
    sta layout_ptr
    lda unary_hi,y
    sta layout_ptr+1
    sty opidx
    jsr match_word
    bcs @unary
    ldy opidx
    iny
    cpy #9
    bne @prefix
    rts
@unary:
    cpx length
    bcs @none
    stx first_start
    ldy opidx
    lda unary_mode,y
    sta layout
@none:
    rts
match_word:
    stx restore_x
    ldy #0
@cmp:
    lda (layout_ptr),y
    beq @yes
    cpx length
    bcs @no
    cmp txt,x
    bne @no
    inx
    iny
    bne @cmp
@yes:
    sec
    rts
@no:
    ldx restore_x
    clc
    rts

compose:
    lda opidx
    cmp #4
    bcs :+
    sta hue
:
    lda part
    bne :+
    lda hue
    sta first_hue
:
    lda layout
    bne @mini
    ldx #0
@copy:
.repeat 4,Q
    lda pixels+256*Q,x
    sta final_pixels+256*Q,x
.endrepeat
    inx
    bne @copy
    jmp @ready
@mini:
    asl
    ora part
    tax
    lda mini_x,x
    sta xpos
    lda mini_y,x
    sta ypos
    ; Destination address is base + origin Y * 32 + origin X.
    lda ypos
    and #7
    asl
    asl
    asl
    asl
    asl
    clc
    adc xpos
    sta lowptr
    lda ypos
    lsr
    lsr
    lsr
    clc
    adc #>final_pixels
    sta lowptr+1
    lda #0
    sta pixptr
    lda #>pixels
    sta pixptr+1
    lda #16
    sta row
@shrink_row:
    lda #0
    sta col
@shrink:
    lda col
    asl
    tay
    lda (pixptr),y
    iny
    clc
    adc (pixptr),y
    sta acc
    tya
    clc
    adc #32
    tay
    lda (pixptr),y
    dey
    clc
    adc (pixptr),y
    clc
    adc acc
    clc
.ifdef INK_LAYERS
    adc #3
.else
    adc #2
.endif
    lsr
    lsr
    ldy col
    sta (lowptr),y
    inc col
    lda col
    cmp #16
    bne @shrink
    lda pixptr
    clc
    adc #64
    sta pixptr
    bcc :+
    inc pixptr+1
:
    lda lowptr
    clc
    adc #32
    sta lowptr
    bcc :+
    inc lowptr+1
:
    dec row
    bne @shrink_row
    lda layout
    cmp #10
    bcc :+
    jsr attach_tail
    jmp @ready
:
    lda layout
    cmp #7
    bcc :+
    jsr repeat_patch
:
    lda second_start
    beq @ready
    lda part
    bne @ready
    inc part
    lda length
    sta limit
    lda second_start
    sta first_start
    jmp setup_part
@ready:
    lda #3
    sta mode
    rts
relation_and:.asciiz " AND "
relation_beside:.asciiz " BESIDE "
relation_above:.asciiz " ABOVE "
relation_under:.asciiz " UNDER "
relation_next:.asciiz " NEXT TO "
relation_over:.asciiz " OVER "
relation_below:.asciiz " BELOW "
rel_lo:.byte <relation_and,<relation_beside,<relation_above,<relation_under,<relation_next,<relation_over,<relation_below
rel_hi:.byte >relation_and,>relation_beside,>relation_above,>relation_under,>relation_next,>relation_over,>relation_below
relations:.byte 2,2,3,4,2,3,4
.assert rel_hi-rel_lo = 7 .and relations-rel_hi = 7 .and *-relations = 7, error, "relation tables disagree"
small_word:.asciiz "SMALL "
left_word:.asciiz "LEFT "
right_word:.asciiz "RIGHT "
two_word:.asciiz "TWO "
three_word:.asciiz "THREE "
four_word:.asciiz "FOUR "
two_digit:.asciiz "2 "
three_digit:.asciiz "3 "
four_digit:.asciiz "4 "
unary_lo:.byte <small_word,<left_word,<right_word,<two_word,<three_word,<four_word,<two_digit,<three_digit,<four_digit
unary_hi:.byte >small_word,>left_word,>right_word,>two_word,>three_word,>four_word,>two_digit,>three_digit,>four_digit
unary_mode:.byte 1,5,6,7,8,9,7,8,9
.assert unary_hi-unary_lo = 9 .and unary_mode-unary_hi = 9 .and *-unary_mode = 9, error, "prefix tables disagree"
mini_x:.byte 0,0,8,8,0,16,8,8,8,8,0,0,16,16,0,0,8,0,0,0,4,4,4,4,4,4,4,4
mini_y:.byte 0,0,8,8,8,8,0,16,16,0,8,8,8,8,8,0,0,0,0,0,8,8,8,8,8,8,8,8

; Look only inside this clause. An ink word with no subject remains text.
; opidx is free once the placement instruction has been decoded.
prepare_subject:
    ldx first_start
    lda txt,x
    cmp #'A'
    bne @inks
    inx
    cpx limit
    bcs @inks
    lda txt,x
    cmp #' '
    bne @inks
    inx
    cpx limit
    bcs @inks
    stx first_start
@inks:
    ldy #0
@try:
    sty opidx
    lda color_lo,y
    sta layout_ptr
    lda color_hi,y
    sta layout_ptr+1
    ldx first_start
    jsr match_word
    bcc @next
    cpx limit
    bcs @next
    stx first_start
    jmp @plural
@next:
    ldy opidx
    iny
    cpy #4
    bne @try
    sty opidx                       ; 4 means use the learned ink
@plural:
    lda layout
    cmp #10
    bcs @done
    lda layout
    cmp #7
    bcc @done
    lda limit
    sec
    sbc first_start
    cmp #4
    bcc @done
    ldx limit
    lda txt-1,x
    cmp #'S'
    bne @done
    lda txt-2,x
    cmp #'S'
    beq @done
    cmp #'U'
    beq @done
    dec limit
@done:
    rts
red_word:.asciiz "RED "
gold_word:.asciiz "GOLD "
green_word:.asciiz "GREEN "
blue_word:.asciiz "BLUE "
color_lo:.byte <red_word,<gold_word,<green_word,<blue_word
color_hi:.byte >red_word,>gold_word,>green_word,>blue_word

; Copy an already reduced patch. Each 8-row half spans exactly one page.
; All origins fall on a palette quadrant boundary.
.macro copy_patch source, dest
    .local rows, cols
    ldx #0
rows:
    ldy #16
cols:
    lda final_pixels+source,x
    sta final_pixels+dest,x
    lda final_pixels+source+256,x
    sta final_pixels+dest+256,x
    inx
    dey
    bne cols
    txa
    clc
    adc #16
    tax
    bne rows
.endmacro
repeat_patch:
    cmp #8
    bcs repeat_more
    copy_patch 256,272
    rts
repeat_more:
    bne repeat_four
    copy_patch 8,512
    jmp repeat_last
repeat_four:
    copy_patch 0,16
    copy_patch 0,512
repeat_last:
    copy_patch 512,528
    rts
.delmacro copy_patch

.include "src/imagine/tails.inc"
