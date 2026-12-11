; =============================================================================
; Tokens4NES Softmax Kernel (100% 6502 Assembly)
; =============================================================================
; Exact bit-for-bit equivalent of ref_model.rs::softmax_u8:
;   Input:  ZP_XPTR = signed int16 Q6 scores[0..ZP_LEN-1] (ZP_LEN in 1..84)
;           Bank 19 (LUTs) MUST be mapped at $8000-$BFFF.
;   Output: ZP_YPTR = uint8 probabilities[0..ZP_LEN-1] in [0..255]
;   Scratch: RAM_ACC0[0..83] (w_lo), RAM_ACC1[0..83] (w_hi)
; =============================================================================

softmax_u8:
    ; 1. Find signed 16-bit max score -> ZP_BEST_LO:HI
    ldy #0
    lda (ZP_XPTR),y
    sta ZP_BEST_LO
    iny
    lda (ZP_XPTR),y
    sta ZP_BEST_HI

    lda #1
    sta ZP_IDX
@max_lp:
    lda ZP_IDX
    cmp ZP_LEN
    beq @got_max
    asl a
    tay
    lda (ZP_XPTR),y
    sta ZP_A0
    iny
    lda (ZP_XPTR),y
    sta ZP_A1

    ; Signed compare A > BEST  <=>  BEST - A < 0 (N ^ V == 1)
    sec
    lda ZP_BEST_LO
    sbc ZP_A0
    lda ZP_BEST_HI
    sbc ZP_A1
    bvc @no_ov
    eor #$80
@no_ov:
    bpl @max_nx                     ; BEST >= A
    lda ZP_A0
    sta ZP_BEST_LO
    lda ZP_A1
    sta ZP_BEST_HI
@max_nx:
    inc ZP_IDX
    jmp @max_lp

@got_max:
    ; 2. For each t: delta = max_s - scores[t], w[t] = (delta >= 768 ? 0 : exp_lut[delta])
    ;    Accumulate 24-bit Z in ZP_B0..B2
    lda #0
    sta ZP_B0
    sta ZP_B1
    sta ZP_B2
    sta ZP_IDX
@exp_lp:
    lda ZP_IDX
    asl a
    tay
    sec
    lda ZP_BEST_LO
    sbc (ZP_XPTR),y
    sta ZP_A0
    iny
    lda ZP_BEST_HI
    sbc (ZP_XPTR),y
    sta ZP_A1

    ; delta = ZP_A1:A0 (unsigned >= 0, may exceed 767 = $02FF)
    lda ZP_A1
    cmp #3
    bcs @w_zero

    ; Lookup exp_lut[delta]: page = A1 (0..2), offset = A0
    clc
    adc #>LUT_EXP_LO
    sta ZP_PLO+1
    lda ZP_A0
    sta ZP_PLO
    ldy #0
    lda (ZP_PLO),y
    ldx ZP_IDX
    sta RAM_ACC0,x

    lda ZP_A1
    clc
    adc #>LUT_EXP_HI
    sta ZP_PLO+1
    lda (ZP_PLO),y
    sta RAM_ACC1,x

    ; Z += w[t]
    clc
    lda ZP_B0
    adc RAM_ACC0,x
    sta ZP_B0
    lda ZP_B1
    adc RAM_ACC1,x
    sta ZP_B1
    bcc @exp_nx
    inc ZP_B2
    jmp @exp_nx

@w_zero:
    ldx ZP_IDX
    lda #0
    sta RAM_ACC0,x
    sta RAM_ACC1,x

@exp_nx:
    inc ZP_IDX
    lda ZP_IDX
    cmp ZP_LEN
    bne @exp_lp

    ; Check Z == 0 (defensive fallback: p[0]=255, rest 0)
    lda ZP_B0
    ora ZP_B1
    ora ZP_B2
    bne @norm_start
    ldy ZP_LEN
    dey
    lda #0
@z_fb:
    sta (ZP_YPTR),y
    dey
    bpl @z_fb
    ldy #0
    lda #255
    sta (ZP_YPTR),y
    rts

@norm_start:
    ; 3. For each t: p[t] = min(255, (w[t] * 255 + (Z >> 1)) // Z)
    lda #0
    sta ZP_IDX
@norm_lp:
    ldx ZP_IDX
    lda RAM_ACC0,x
    sta ZP_A0
    lda RAM_ACC1,x
    sta ZP_A1
    ora ZP_A0
    beq @p_zero
    jsr div24_prob_u8
    jmp @p_store
@p_zero:
    lda #0
@p_store:
    ldy ZP_IDX
    sta (ZP_YPTR),y
    inc ZP_IDX
    lda ZP_IDX
    cmp ZP_LEN
    bne @norm_lp
    rts
