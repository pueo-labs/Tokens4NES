; Four trits address one of 81 signed partial sums. Build all four stages
; from the current activation before evaluating any output row.
LUT_LO = $11
LUT_HI = $13
COL = $15
SPAN = $16
BASE = $17
VALUE = $18
SIGN = $19
TERM = $1A

lut_reset:
    lda #0
    sta LUT_LO
    lda #81
    sta LUT_HI
    lda #$64
    sta LUT_LO+1
    sta LUT_HI+1
    rts

lut_advance:
    clc
    lda LUT_LO
    adc #162
    sta LUT_LO
    bcc :+
    inc LUT_LO+1
:
    clc
    lda LUT_HI
    adc #162
    sta LUT_HI
    bcc :+
    inc LUT_HI+1
:
    rts

build_lookup:
    jsr lut_reset
    lda #0
    sta COL
@block:
    ldy #0
    tya
    sta (LUT_LO),y
    sta (LUT_HI),y
    lda #1
    sta SPAN
@stage:
    ldx COL
    lda activation,x
    sta VALUE
    lda extension,x
    sta SIGN
    inc COL
    lda #0
    sta BASE
@entry:
    ldy BASE
    lda (LUT_LO),y
    sta TERM
    lda (LUT_HI),y
    sta TERM+1
    tya
    clc
    adc SPAN
    tay
    clc
    lda TERM
    adc VALUE
    sta (LUT_LO),y
    lda TERM+1
    adc SIGN
    sta (LUT_HI),y
    tya
    clc
    adc SPAN
    tay
    sec
    lda TERM
    sbc VALUE
    sta (LUT_LO),y
    lda TERM+1
    sbc SIGN
    sta (LUT_HI),y
    inc BASE
    lda BASE
    cmp SPAN
    bne @entry
    asl a
    clc
    adc SPAN
    sta SPAN
    cmp #81
    bne @stage
    jsr lut_advance
    lda COL
    cmp #WIDTH
    bne @block
    rts

dot_row_lookup:
    jsr lut_reset
    lda #0
    sta INDEX
    sta SUM
    sta SUM+1
@group:
    ldy INDEX
    lda (PTR),y
    tay
    clc
    lda SUM
    adc (LUT_LO),y
    sta SUM
    lda SUM+1
    adc (LUT_HI),y
    sta SUM+1
    jsr lut_advance
    inc INDEX
    lda INDEX
    cmp #(WIDTH / 4)
    bne @group
    tay
    jmp store_row
