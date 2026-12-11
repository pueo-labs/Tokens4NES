; =============================================================================
; Tokens4NES SwiGLU / SiLU Kernel (100% 6502 Assembly)
; =============================================================================
; Exact bit-for-bit equivalent of ref_model.rs::swiglu_q11:
;   Given hb (w1*x) and hb2 (w3*x) in signed Q4.11 (length ZP_LEN = 172):
;     1. Find smallest exponent e in 0..7 so (max_abs(hb) >> (e + 4)) <= 127.
;     2. For each i:
;        idx = clamp(rshift_round_signed(hb[i], e + 4), -128, 127) & $FF
;        sig = sig_lut[e * 256 + idx]   (uint8 in [0..255])
;        silu_q11 = rshift_round_signed(hb[i] * sig, 8)
;        hb[i] = clamp_i16(rshift_round_signed(silu_q11 * hb2[i], 11))
;
; Inputs:
;   ZP_XPTR = pointer to hb[0..171] (modified in place!)
;   ZP_YPTR = pointer to hb2[0..171]
;   ZP_LEN  = 172 (supports up to 172!)
;   Bank 19 (LUTs) MUST be mapped at $8000-$BFFF.
; =============================================================================

swiglu_q11:
    ; 1. Find max_abs(hb) -> ZP_BEST_LO:HI
    lda #0
    sta ZP_BEST_LO
    sta ZP_BEST_HI
    sta ZP_IDX
@smax_lp:
    jsr load_xptr_i16_idx
    lda ZP_A1
    bpl @sp
    sec
    lda #0
    sbc ZP_A0
    sta ZP_A0
    lda #0
    sbc ZP_A1
    sta ZP_A1
@sp:
    lda ZP_A1
    cmp ZP_BEST_HI
    bcc @smax_nx
    bne @supd
    lda ZP_A0
    cmp ZP_BEST_LO
    bcc @smax_nx
    beq @smax_nx
@supd:
    lda ZP_A0
    sta ZP_BEST_LO
    lda ZP_A1
    sta ZP_BEST_HI
@smax_nx:
    inc ZP_IDX
    lda ZP_IDX
    cmp ZP_LEN
    bne @smax_lp

    ; 2. Find smallest e in 0..7 such that (max_abs >> (e + 4)) <= 127
    ; Start with tmp = max_abs >> 4
    ldx #4
@sh4:
    lsr ZP_BEST_HI
    ror ZP_BEST_LO
    dex
    bne @sh4

    lda #0
    sta ZP_CNT                      ; e = 0
@e_lp:
    lda ZP_CNT
    cmp #7
    beq @e_done
    lda ZP_BEST_HI
    bne @e_inc
    lda ZP_BEST_LO
    cmp #128
    bcc @e_done
@e_inc:
    lsr ZP_BEST_HI
    ror ZP_BEST_LO
    inc ZP_CNT
    jmp @e_lp

@e_done:
    ; ZP_CNT = e (0..7); sh = e + 4 stored in ZP_CNT2; LUT page = >LUT_SIG_LUT + e
    lda ZP_CNT
    clc
    adc #4
    sta ZP_CNT2
    lda ZP_CNT
    clc
    adc #>LUT_SIG_LUT
    sta ZP_PLO+1
    lda #<LUT_SIG_LUT
    sta ZP_PLO

    ; 3. Process each element i = 0..ZP_LEN-1
    lda #0
    sta ZP_IDX
@sw_lp:
    jsr load_xptr_i16_idx           ; ZP_A0:A1 = h1
    lda ZP_A0
    sta ZP_CUR_K_L                  ; save signed h1
    lda ZP_A1
    sta ZP_CUR_K_H
    sta ZP_SIGN
    bpl @h1_pos
    sec
    lda #0
    sbc ZP_A0
    sta ZP_R0
    lda #0
    sbc ZP_A1
    sta ZP_R1
    jmp @h1_mag
@h1_pos:
    lda ZP_A0
    sta ZP_R0
    lda ZP_A1
    sta ZP_R1
@h1_mag:
    ; Shift |h1| right by sh (ZP_CNT2, in 4..11) with half-up rounding
    ldx ZP_CNT2
    clc
@idx_sh:
    lsr ZP_R1
    ror ZP_R0
    dex
    bne @idx_sh
    bcc @idx_clmp
    inc ZP_R0
    bne @idx_clmp
    inc ZP_R1
@idx_clmp:
    bit ZP_SIGN
    bmi @idx_neg
    ; Positive: clamp to 127
    lda ZP_R1
    bne @idx_127
    lda ZP_R0
    cmp #127
    bcc @idx_ok
@idx_127:
    lda #127
    jmp @idx_ok
@idx_neg:
    ; Negative: clamp magnitude to 128 -> -128 ($80)
    lda ZP_R1
    bne @idx_m128
    lda ZP_R0
    cmp #128
    bcc @idx_neg_ok
@idx_m128:
    lda #$80
    jmp @idx_ok
@idx_neg_ok:
    eor #$FF
    clc
    adc #1
@idx_ok:
    tay
    lda (ZP_PLO),y                  ; sig in [0..255]
    sta ZP_T2

    ; silu_q11 = rshift_round_signed(h1 * sig, 8)
    ; |h1| * sig -> 24-bit unsigned in ZP_R0..R3
    lda ZP_CUR_K_H
    sta ZP_SIGN
    bpl @s_pos
    sec
    lda #0
    sbc ZP_CUR_K_L
    sta ZP_A0
    lda #0
    sbc ZP_CUR_K_H
    sta ZP_A1
    jmp @s_mul
@s_pos:
    lda ZP_CUR_K_L
    sta ZP_A0
    lda ZP_CUR_K_H
    sta ZP_A1
@s_mul:
    lda #0
    sta ZP_A2
    lda ZP_T2
    jsr mul24x8_u
    lda #8
    sta ZP_SHIFT
    jsr rshift32_round_u_to_i16     ; ZP_R0:R1 = silu_q11

    ; Load hb2[i] from ZP_YPTR[ZP_IDX] -> ZP_B0:B1
    lda ZP_R0
    sta ZP_A0
    lda ZP_R1
    sta ZP_A1
    lda ZP_IDX
    asl a
    tay
    bcs @hb2_hi
    lda (ZP_YPTR),y
    sta ZP_B0
    iny
    lda (ZP_YPTR),y
    sta ZP_B1
    jmp @do_gate
@hb2_hi:
    inc ZP_YPTR+1
    lda (ZP_YPTR),y
    sta ZP_B0
    iny
    lda (ZP_YPTR),y
    sta ZP_B1
    dec ZP_YPTR+1

@do_gate:
    jsr mul16x16_s
    lda #11
    sta ZP_SHIFT
    jsr rshift32_round_s_to_i16
    bcc :+
    inc ZP_OSAT_LO
    bne :+
    inc ZP_OSAT_HI
:
    ; Write gated result back into (ZP_XPTR)[ZP_IDX]
    lda ZP_IDX
    asl a
    tay
    bcs @st_hi
    lda ZP_R0
    sta (ZP_XPTR),y
    iny
    lda ZP_R1
    sta (ZP_XPTR),y
    jmp @sw_nx
@st_hi:
    inc ZP_XPTR+1
    lda ZP_R0
    sta (ZP_XPTR),y
    iny
    lda ZP_R1
    sta (ZP_XPTR),y
    dec ZP_XPTR+1

@sw_nx:
    inc ZP_IDX
    lda ZP_IDX
    cmp ZP_LEN
    beq @done
    jmp @sw_lp
@done:
    rts
