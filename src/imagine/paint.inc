; Re-select bank 8 on every paint call after pick_ink. The old
; accumulators now hold 128 extent bytes and the painted plane.
top=intlo
bottom=intlo+32
west=intlo+64
east=intlo+96

; Four rows per call. First block out the silhouette, then ink it.
step:
    lda page
    cmp #4
    bne :+
    ldx #31
@clear:
    lda #32
    sta top,x
    sta west,x
    lda #0
    sta bottom,x
    sta east,x
    dex
    bpl @clear
:
    lda page
    sec
    sbc #4
    asl
    tax
    lda stages,x
    sta src
    lda stages+1,x
    sta src+1
    jmp (src)
stages:
.repeat 24,I
    .word .ident(.sprintf("pass_%d", I))
.endrepeat
.repeat 24,I
    .ident(.sprintf("pass_%d", I)):
    .repeat 4,J
        .scope
        YROW = (I .mod 8)*4+J
        tile_row = pixels+32*YROW
        ldx #31
again:
.if I < 8
        lda tile_row,x
        cmp #2
        bcc skip
        lda #YROW
        sta bottom,x
        cmp top,x
        bcs :+
        sta top,x
:
        stx west+YROW
        cpx east+YROW
        bcc skip
        stx east+YROW
.elseif I < 16
        lda tile_row,x
        ; Raised ink outlines and highlights. Tint an enclosed empty
        ; cell only if all four rays crossed firm ink in the sketch.
        cmp #2
        bcs put
        cpx west+YROW
        bcc outside
        cpx east+YROW
        bcs outside
        lda #YROW
        cmp top,x
        bcc outside
        cmp bottom,x
        bcs outside
        ldy #YROW
        jsr tint
        jmp put
outside:
        lda #0
put:
        sta inthi+32*YROW,x
.else
        ; Scale the painted layer into its cell. Round halves toward ink.
        lda brush
        cmp #5
        beq squash
        cmp #6
        beq squeeze
        lda inthi+32*YROW,x
        jmp write
squash:
.if YROW >= 8 .and YROW < 24
        lda inthi+64*(YROW-8),x
        clc
        adc inthi+64*(YROW-8)+32,x
        jmp mean
.else
        jmp blank
.endif
squeeze:
        cpx #8
        bcc blank
        cpx #24
        bcs blank
        txa
        asl
        tay
        lda inthi+32*YROW-16,y
        clc
        adc inthi+32*YROW-15,y
mean:
        adc #1
        lsr
        jmp write
blank:
        lda #0
write:
        sta tile_row,x
.endif
skip:
        dex
        bpl again
        .endscope
    .endrepeat
    rts
.endrepeat
; One modifier after the optional ink. It applies equally to unrecognized
; nouns. Leave a lone modifier or partial word in the feature stream.
brush = split_pos
read_brush:
    ldy #0
    sty brush
@next:
    ldx first_start
    lda brush_offsets,y
    sty restore_x
    tay
@letter:
    lda brush_words,y
    beq @match
    cpx limit
    bcs @fail
    cmp txt,x
    bne @fail
    inx
    iny
    bne @letter
@fail:
    ldy restore_x
    iny
    cpy #6
    bcc @next
    rts
@match:
    cpx limit
    bcs @done
    stx first_start
    ldy restore_x
    iny
    sty brush
@done:
    rts
brush_offsets:.byte 0,solid-brush_words,stripes-brush_words,spots-brush_words,wide-brush_words,tall-brush_words
brush_words:.asciiz "HOLLOW "
solid:.asciiz "SOLID "
stripes:.asciiz "STRIPED "
spots:.asciiz "SPOTTED "
wide:.asciiz "WIDE "
tall:.asciiz "TALL "
.assert *-brush_words < 256, error, "brush words overflow"

; A sparse pattern only changes the underpainting. Keep predicted
; contours and features visible over every material.
tint:
    lda brush
    cmp #1
    beq @hollow
    cmp #2
    beq @bright
    cmp #3
    beq @stripe
    cmp #4
    bne @base
    tya
    and #3
    cmp #2
    bne @base
    txa
    and #3
    cmp #2
    beq @bright
@base:
    lda #1
    rts
@stripe:
    txa
    and #2
    beq @base
@bright:
    lda #2
    rts
@hollow:
    lda #0
    rts

; The last nonblank word is the subject. Earlier words contribute ink
; at lower weight. Reuse the parser's cursor after modifier matching.
head_start = restore_x
head:
    ldx limit
@trim:
    cpx first_start
    beq @found
    lda txt-1,x
    cmp #' '
    bne @word
    dex
    jmp @trim
@word:
    dex
    cpx first_start
    beq @found
    lda txt-1,x
    cmp #' '
    bne @word
@found:
    stx head_start
    rts

; Deduplicate across the whole clause. A subject hit promotes a context
; feature to full strength even when it is already in the active list.
mark:
    tax
    lda flags,x
    bne @existing
    lda #1
    sta flags,x
    txa
    ldy count
    sta ids,y
    inc count
@existing:
    cpx #124
    bcs @strong
    lda head_start
    cmp scan
    bcs @done
@strong:
    lda #2
    sta flags,x
@done:
    rts
