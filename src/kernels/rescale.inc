; =============================================================================
; Tokens4NES MatVec Row Rescaler (100% 6502 Assembly)
; =============================================================================
; Converts signed 24-bit accumulators RAM_ACC0..2[0..ZP_NOUT-1] into signed
; int16 Q-format outputs at (ZP_YPTR), matching ref_model.rs::matvec_rescale
; bit for bit:
;   m_comb = (m_x * m_w + 128) >> 8
;   shift  = e_x + e_w - 8 - out_q
;   val    = sign(acc) * round_shift(|acc| * m_comb, shift)
;
; Inputs:
;   ZP_NOUT = number of output rows (1..172)
;   ZP_MX   = activation mantissa m_x (uint8; if 0, writes all zeros)
;   ZP_EX   = activation exponent e_x (uint8)
;   ZP_OUTQ = target fractional bits (11 for Q4.11, 9 for Q6.9)
;   ZP_MPTR = pointer to scales_m[0..ZP_NOUT-1]
;   ZP_PLO  = pointer to scales_e[0..ZP_NOUT-1] (reuses ZP_PLO safely after matvec)
;   ZP_YPTR = destination buffer for int16 outputs (2 * ZP_NOUT bytes)
; Clobbers: A, X, Y, ZP_A0..A3, ZP_R0..R3, ZP_SIGN, ZP_SHIFT, ZP_T0, ZP_T2
;           (and ZP_B3 on SXROM). ZP_A3 holds e_x - 8 - out_q for the call.
; =============================================================================

matvec_rescale_rows:
    ; shift = e_w + (e_x - 8 - out_q), modulo 256 exactly as before
    lda ZP_EX
    sec
    sbc #8
    sec
    sbc ZP_OUTQ
    sta ZP_A3
    lda #0
    sta ZP_IDX
    beq @row_loop
@write_zero:
    lda #0
    sta ZP_R0
    sta ZP_R1
    jmp @store_res
@row_loop:
    lda ZP_MX
    beq @write_zero
    ldy ZP_IDX
    lda (ZP_MPTR),y                 ; m_w
    beq @write_zero

    ; m_comb = (m_x * m_w + 128) >> 8 = hi + (lo >= 128), at most 255
.ifdef USE_MMC5
    sta $5205
    lda ZP_MX
    sta $5206
    lda $5205
    cmp #$80
    lda $5206
    adc #0
.else
    sta ZP_T0
    lda ZP_MX
    jsr qsq_mul8_core               ; A = hi, ZP_B3 = lo
    ldx ZP_B3
    cpx #$80
    adc #0
.endif
    sta ZP_T2                       ; m_comb

    ; |acc[x]| -> ZP_A0..A2, sign -> ZP_SIGN; zero accumulators write zero
    ldx ZP_IDX
    lda RAM_ACC0,x
    sta ZP_A0
    lda RAM_ACC1,x
    sta ZP_A1
    lda RAM_ACC2,x
    sta ZP_SIGN
    bpl @acc_pos
    sec
    lda #0
    sbc ZP_A0
    sta ZP_A0
    lda #0
    sbc ZP_A1
    sta ZP_A1
    lda #0
    sbc ZP_SIGN
    sta ZP_A2
    jmp @have_mag
@acc_pos:
    sta ZP_A2
    ora ZP_A1
    ora ZP_A0
    beq @write_zero

@have_mag:
    ; 32-bit unsigned product: |acc| * m_comb -> ZP_R0..R3
    lda ZP_T2
    jsr mul24x8_u

    ldy ZP_IDX
    lda (ZP_PLO),y                  ; e_w
    clc
    adc ZP_A3
    sta ZP_SHIFT

    ; Shift, round half-up, restore sign, clamp int16 -> ZP_R0:R1
    jsr rshift32_round_u_to_i16
    bcc @store_res
    inc ZP_OSAT_LO
    bne @store_res
    inc ZP_OSAT_HI
@store_res:
    lda ZP_IDX
    asl a
    tay
    ; Handle ZP_IDX >= 128 (up to 171 -> offset 256..342)!
    bcs @store_hi_page
    lda ZP_R0
    sta (ZP_YPTR),y
    iny
    lda ZP_R1
    sta (ZP_YPTR),y
@next_row:
    inc ZP_IDX
    lda ZP_IDX
    cmp ZP_NOUT
    bne @row_loop
    rts

@store_hi_page:
    inc ZP_YPTR+1
    lda ZP_R0
    sta (ZP_YPTR),y
    iny
    lda ZP_R1
    sta (ZP_YPTR),y
    dec ZP_YPTR+1
    jmp @next_row
