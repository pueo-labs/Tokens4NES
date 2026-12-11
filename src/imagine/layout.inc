; Interpret placement words independently from the learned pixel decoder.
; layout 0 full, 1 small, 2 beside, 3 above, 4 under, 5 left, 6 right.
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
    cpy #4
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
    cpy #3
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
    adc #2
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
rel_lo:.byte <relation_and,<relation_beside,<relation_above,<relation_under
rel_hi:.byte >relation_and,>relation_beside,>relation_above,>relation_under
relations:.byte 2,2,3,4
small_word:.asciiz "SMALL "
left_word:.asciiz "LEFT "
right_word:.asciiz "RIGHT "
unary_lo:.byte <small_word,<left_word,<right_word
unary_hi:.byte >small_word,>left_word,>right_word
unary_mode:.byte 1,5,6
mini_x:.byte 0,0,8,8,0,16,8,8,8,8,0,0,16,16
mini_y:.byte 0,0,8,8,8,8,0,16,16,0,8,8,8,8
