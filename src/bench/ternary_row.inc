; One signed activation vector and one row are consumed per call.
; PTR and DEST advance to the next packed row and signed accumulator.
PTR = $08
DEST = $0A
SUM = $0C
INDEX = $0E
PACKED = $0F
LEFT = $10
.if !USE_LOOKUP
dot_row:
    lda #0
    sta SUM
    sta SUM+1
    sta INDEX
    ldy #0
@load:
    lda (PTR),y
    iny
.if GROUP > 1
    sta PACKED
    lda #GROUP
    sta LEFT
@digit:
    ldx PACKED
    lda quotient,x
    sta PACKED
    lda remainder,x
.endif
    ldx INDEX
    cmp #0
    beq @next
.if GROUP = 1
    bmi @minus
.else
    cmp #2
    beq @minus
.endif
    clc
    lda SUM
    adc activation,x
    sta SUM
    lda SUM+1
    adc extension,x
    jmp @store
@minus:
    sec
    lda SUM
    sbc activation,x
    sta SUM
    lda SUM+1
    sbc extension,x
@store:
    sta SUM+1
@next:
    inc INDEX
    ldx INDEX
    cpx #WIDTH
    beq store_row
.if GROUP > 1
    dec LEFT
    bne @digit
.endif
    jmp @load
.endif
store_row:
    tya
    clc
    adc PTR
    sta PTR
    bcc :+
    inc PTR+1
:
    ldy #0
    lda SUM
    sta (DEST),y
    iny
    lda SUM+1
    sta (DEST),y
    clc
    lda DEST
    adc #2
    sta DEST
    bcc :+
    inc DEST+1
:
    rts
.if GROUP > 1 && !USE_LOOKUP
.align 256
quotient:
.repeat 256,n
    .byte n / 3
.endrepeat
remainder:
.repeat 256,n
    .byte n .mod 3
.endrepeat
.endif
