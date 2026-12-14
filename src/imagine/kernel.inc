; Foreground text feature extraction, banked signed pixel sums and ink scores.
begin:
    jsr prepare_layout
    lda #0
    tax
@clear_final:
.repeat 4,Q
    sta final_pixels+256*Q,x
.endrepeat
    inx
    bne @clear_final
setup_part:
    jsr prepare_subject
.ifdef INK_LAYERS
    lda #8
    jsr bank
    jsr paint::read_brush
    jsr paint::head
.endif
    lda #1
    sta mode
    lda #0
    sta count
    sta hash
    sta previous
    sta index
    sta page
    tax
@clear:
    sta intlo,x
    sta intlo+$100,x
    sta intlo+$200,x
    sta intlo+$300,x
    sta inthi,x
    sta inthi+$100,x
    sta inthi+$200,x
    sta inthi+$300,x
    sta flags,x
    inx
    bne @clear
    lda first_start
    sta scan
@parse:
    ldx scan
    cpx limit
    beq @end
    inc scan
    lda txt,x
    cmp #' '
    beq @space
    sta letter
    lda hash
    asl
    asl
    clc
    adc hash
    clc
    adc letter
    sta hash
    lda previous
    beq @next
    asl
    asl
    clc
    adc previous
    eor letter
    jsr bucket
@next:
    lda letter
    sta previous
    jmp @parse
@space:
    jsr end_word
    jmp @parse
@end:
    jsr end_word
    lda seed
    clc
    adc #124
    jsr add_id
    lda #128
    jsr add_id
    rts
end_word:
    lda previous
    beq @done
    lda hash
    eor #$55
    jsr bucket
    ldx seed
    lda salts,x
    eor hash
    jsr bucket
    lda #0
    sta hash
    sta previous
@done:
    rts
bucket:
    and #127
    cmp #124
    bcc add_id
    sbc #124
add_id:
.ifdef INK_LAYERS
    jmp paint::mark
.else
    tax
    lda flags,x
    bne @done
    inc flags,x
    txa
    ldx count
    sta ids,x
    inc count
@done:
    rts

.endif
.ifdef INK_LAYERS
; Arithmetic right shifts implement floor(signed weight / 4).
soften:
    cmp #$80
    ror
    cmp #$80
    ror
    rts
.endif

bank:
    ldx #5
@write:
    sta $E000
    lsr
    dex
    bne @write
    rts

work:
    ldx index
    cpx count
    bcs quantize
    lda ids,x
.ifdef INK_LAYERS
    tay
    ldx flags,y
    stx letter
.endif
    pha
    lsr
    lsr
    lsr
    lsr
    jsr bank
    pla
    and #15
    asl
    asl
    clc
    adc page
    ora #$80
    sta src+1
    lda #0
    sta src
    jsr pointers
    ldy #0
@add:
    lda (src),y
.ifdef INK_LAYERS
    ldx letter
    cpx #2
    bcs :+
    jsr soften
:
.endif
    ldx #0
    cmp #$80
    bcc :+
    dex
:
    clc
    adc (lowptr),y
    sta (lowptr),y
    txa
    adc (highptr),y
    sta (highptr),y
    iny
    bne @add
    inc page
    lda page
    cmp #4
    bcc @done
    lda #0
    sta page
    inc index
@done:
    rts
pointers:
    lda #0
    sta lowptr
    sta highptr
    sta pixptr
    lda page
    ora #>intlo
    sta lowptr+1
    lda page
    ora #>inthi
    sta highptr+1
    lda page
    ora #>pixels
    sta pixptr+1
    rts
quantize:
.ifdef INK_LAYERS
    lda page
    cmp #4
    bcc :+
    lda #8
    jsr bank
    jsr paint::step
    inc page
    lda page
    cmp #28
    bcc @done
    jmp compose
:
.endif
    jsr pointers
    ldy #0
@pixel:
    lda (highptr),y
    bmi @dark
    bne @light
    lda (lowptr),y
    cmp #17
    bcc @dark
    cmp #39
    bcc @one
    cmp #67
    bcc @two
@light:
    lda #3
    bne @store
@two:
    lda #2
    bne @store
@one:
    lda #1
    bne @store
@dark:
    lda #0
@store:
    sta (pixptr),y
    iny
    bne @pixel
    inc page
    lda page
    cmp #4
    bcc @done
    jsr pick_ink
.ifdef INK_LAYERS
    rts
.endif
    jmp compose
@done:
    rts
pick_ink:
    lda #8
    jsr bank
    lda #0
    sta channel
    sta bestlo
    lda #$80
    sta besthi
@channel:
    ldx channel
    lda ink_lo,x
    sta src
    lda ink_hi,x
    sta src+1
    ldx #0
    stx sumlo
    stx sumhi
@term:
    ldy ids,x
.ifdef INK_LAYERS
    lda flags,y
    cmp #2
    lda (src),y
    bcs :+
    jsr soften
:
.else
    lda (src),y
.endif
    ldy #0
    cmp #$80
    bcc :+
    dey
:
    clc
    adc sumlo
    sta sumlo
    tya
    adc sumhi
    sta sumhi
    inx
    cpx count
    bne @term
    lda besthi
    eor #$80
    sta scratch
    lda sumhi
    eor #$80
    cmp scratch
    bcc @next
    bne @better
    lda sumlo
    cmp bestlo
    beq @next
    bcc @next
@better:
    lda channel
    sta hue
    lda sumlo
    sta bestlo
    lda sumhi
    sta besthi
@next:
    inc channel
    lda channel
    cmp #4
    bne @channel
    rts
