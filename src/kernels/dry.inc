; Stock terminal DRY sampler. PRG-RAM bank 0 is active after the classifier.
; At this point the FFN and activation buffers are dead until the next forward.
DRY_LOW   = PRG_HB2
DRY_HIGH  = PRG_HB2 + 84
DRY_BEST  = PRG_XB                  ; 512 one-byte levels, indexed by token

stock_apply_dry:
    ldy #0
    lda (ZP_DIAG_PTR),y
    sta ZP_LEN
    clc
    adc ZP_GEN_CNT
    bcs @invalid
    cmp #85
    bcs @invalid
    cmp #4
    bcc @invalid
    ldx #0
@prompt:
    cpx ZP_LEN
    beq @generated
    iny
    lda (ZP_DIAG_PTR),y
    sta DRY_LOW,x
    iny
    lda (ZP_DIAG_PTR),y
    sta DRY_HIGH,x
    inx
    bne @prompt
@generated:
    ldy #0
@copy:
    cpy ZP_GEN_CNT
    beq @ready
    lda PRG_HIST_L,y
    sta DRY_LOW,x
    lda PRG_HIST_H,y
    sta DRY_HIGH,x
    inx
    iny
    bne @copy
@ready:
    stx ZP_LEN
    jmp dry_penalize
@invalid:
    rts

; Input: ZP_LEN token IDs in DRY_LOW/HIGH, PRG_LOGITS in Q9.
; Disjoint matches of length 2..6 cost 420, 840, 1680, 3360, 6720.
; Each vocabulary ID receives its longest applicable penalty once.
dry_penalize:
    lda ZP_LEN
    cmp #4
    bcc @return
    cmp #85
    bcs @return
    ldx #0
    lda #0
@clear:
    sta DRY_BEST,x
    sta DRY_BEST+256,x
    inx
    bne @clear
    lda #1
    sta ZP_CNT                     ; last index of the earlier matching suffix
    jmp @candidate
@return:
    rts
@candidate:
    ldy ZP_LEN
    dey
    tya
    sec
    sbc ZP_CNT
    cmp #2
    bcc @return
    sta ZP_NIN                     ; maximum disjoint length
    ldx ZP_CNT
    lda #0
    sta ZP_CNT2
@match:
    lda DRY_LOW,x
    cmp DRY_LOW,y
    bne @matched
    lda DRY_HIGH,x
    cmp DRY_HIGH,y
    bne @matched
    inc ZP_CNT2
    lda ZP_CNT2
    cmp #6
    bcs @matched
    cmp ZP_NIN
    bcs @matched
    dey
    dex
    bpl @match
@matched:
    ldy ZP_CNT2
    cpy #2
    bcc @next
    dey
    sty ZP_NOUT                    ; level in 1..5
    ldx ZP_CNT
    inx
    lda DRY_HIGH,x
    cmp #2
    bcs @next
    clc
    adc #>DRY_BEST
    sta ZP_MPTR+1
    lda DRY_LOW,x
    sta ZP_MPTR
    ldy #0
    lda (ZP_MPTR),y
    cmp ZP_NOUT
    bcs @next
    tay                            ; old penalty level
    ldx ZP_NOUT
    sec
    lda dry_lo,x
    sbc dry_lo,y
    sta ZP_A0
    lda dry_hi,x
    sbc dry_hi,y
    sta ZP_A1
    ldy #0
    txa
    sta (ZP_MPTR),y
    ; Convert token address in DRY_BEST to a signed 16-bit logit address.
    lda ZP_MPTR+1
    sec
    sbc #>DRY_BEST
    tax
    lda ZP_MPTR
    asl a
    sta ZP_PLO
    txa
    rol a
    clc
    adc #>PRG_LOGITS
    sta ZP_PLO+1
    sec
    lda (ZP_PLO),y
    sbc ZP_A0
    tax
    iny
    lda (ZP_PLO),y
    sbc ZP_A1
    bvc @store
    lda #$80
    ldx #0
@store:
    sta (ZP_PLO),y
    dey
    txa
    sta (ZP_PLO),y
@next:
    inc ZP_CNT
    jmp @candidate

dry_lo: .byte 0,<420,<840,<1680,<3360,<6720
dry_hi: .byte 0,>420,>840,>1680,>3360,>6720
