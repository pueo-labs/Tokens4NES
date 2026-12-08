; =============================================================================
; ricohlm RoPE Kernel (100% 6502 Assembly)
; =============================================================================
; Applies rotary position embeddings in-place using Q1.14 cos/sin tables in Bank 19:
;   v0' = round((v0 * c - v1 * s) / 16384)
;   v1' = round((v0 * s + v1 * c) / 16384)
;
; Inputs:
;   ZP_XPTR = pointer to vector (n_heads * 8 int16 values)
;   ZP_LEN  = n_heads (8 for Q, 4 for K)
;   ZP_POS  = sequence position (0..127)
;   Bank 19 (LUTs) MUST be mapped at $8000-$BFFF.
; =============================================================================

rope_inplace:
    ; Compute base byte offset in rope_cos / rope_sin: pos * 8 (4 pairs * 2 bytes)
    lda ZP_POS
    sta ZP_T0
    lda #0
    sta ZP_T1
    asl ZP_T0
    rol ZP_T1
    asl ZP_T0
    rol ZP_T1
    asl ZP_T0
    rol ZP_T1

    clc
    lda #<LUT_ROPE_COS
    adc ZP_T0
    sta ZP_PLO
    lda #>LUT_ROPE_COS
    adc ZP_T1
    sta ZP_PLO+1

    clc
    lda #<LUT_ROPE_SIN
    adc ZP_T0
    sta ZP_MLO
    lda #>LUT_ROPE_SIN
    adc ZP_T1
    sta ZP_MLO+1

    lda #0
    sta ZP_CNT                      ; head = 0
@head_loop:
    lda #0
    sta ZP_CNT2                     ; pair p = 0..3
@pair_loop:
    ; Load c = rope_cos[p] -> ZP_BEST_LO:HI, s = rope_sin[p] -> ZP_BEST_ID_L:H
    lda ZP_CNT2
    asl a
    tay
    lda (ZP_PLO),y
    sta ZP_BEST_LO
    lda (ZP_MLO),y
    sta ZP_BEST_ID_L
    iny
    lda (ZP_PLO),y
    sta ZP_BEST_HI
    lda (ZP_MLO),y
    sta ZP_BEST_ID_H

    ; Offset in ZP_XPTR: (head * 8 + p * 2) * 2 = head * 16 + p * 4
    lda ZP_CNT
    asl a
    asl a
    asl a
    asl a
    sta ZP_T2
    lda ZP_CNT2
    asl a
    asl a
    clc
    adc ZP_T2
    sta ZP_IDX                      ; byte offset to v0

    ; Save v0 -> ZP_CUR_K_L:H, v1 -> ZP_SUMXP_LO:HI (temp reuse)
    ldy ZP_IDX
    lda (ZP_XPTR),y
    sta ZP_CUR_K_L
    iny
    lda (ZP_XPTR),y
    sta ZP_CUR_K_H
    iny
    lda (ZP_XPTR),y
    sta ZP_SUMXP_LO
    iny
    lda (ZP_XPTR),y
    sta ZP_SUMXP_HI

    ; --- Compute n0 = (v0 * c - v1 * s) >> 14 ---
    ; Term 1: v0 * c -> save in RAM_ACC0[0..3] (safe scratch outside matvec!)
    lda ZP_CUR_K_L
    sta ZP_A0
    lda ZP_CUR_K_H
    sta ZP_A1
    lda ZP_BEST_LO
    sta ZP_B0
    lda ZP_BEST_HI
    sta ZP_B1
    jsr mul16x16_s
    lda ZP_R0
    sta RAM_ACC0+0
    lda ZP_R1
    sta RAM_ACC0+1
    lda ZP_R2
    sta RAM_ACC0+2
    lda ZP_R3
    sta RAM_ACC0+3

    ; Term 2: v1 * s -> ZP_R0..R3
    lda ZP_SUMXP_LO
    sta ZP_A0
    lda ZP_SUMXP_HI
    sta ZP_A1
    lda ZP_BEST_ID_L
    sta ZP_B0
    lda ZP_BEST_ID_H
    sta ZP_B1
    jsr mul16x16_s

    ; R = Term1 - Term2
    sec
    lda RAM_ACC0+0
    sbc ZP_R0
    sta ZP_R0
    lda RAM_ACC0+1
    sbc ZP_R1
    sta ZP_R1
    lda RAM_ACC0+2
    sbc ZP_R2
    sta ZP_R2
    lda RAM_ACC0+3
    sbc ZP_R3
    sta ZP_R3

    lda #14
    sta ZP_SHIFT
    jsr rshift32_round_s_to_i16
    bcc :+
    inc ZP_OSAT_LO
    bne :+
    inc ZP_OSAT_HI
:
    ldy ZP_IDX
    lda ZP_R0
    sta (ZP_XPTR),y
    iny
    lda ZP_R1
    sta (ZP_XPTR),y

    ; --- Compute n1 = (v0 * s + v1 * c) >> 14 ---
    lda ZP_CUR_K_L
    sta ZP_A0
    lda ZP_CUR_K_H
    sta ZP_A1
    lda ZP_BEST_ID_L
    sta ZP_B0
    lda ZP_BEST_ID_H
    sta ZP_B1
    jsr mul16x16_s
    lda ZP_R0
    sta RAM_ACC0+0
    lda ZP_R1
    sta RAM_ACC0+1
    lda ZP_R2
    sta RAM_ACC0+2
    lda ZP_R3
    sta RAM_ACC0+3

    lda ZP_SUMXP_LO
    sta ZP_A0
    lda ZP_SUMXP_HI
    sta ZP_A1
    lda ZP_BEST_LO
    sta ZP_B0
    lda ZP_BEST_HI
    sta ZP_B1
    jsr mul16x16_s

    clc
    lda RAM_ACC0+0
    adc ZP_R0
    sta ZP_R0
    lda RAM_ACC0+1
    adc ZP_R1
    sta ZP_R1
    lda RAM_ACC0+2
    adc ZP_R2
    sta ZP_R2
    lda RAM_ACC0+3
    adc ZP_R3
    sta ZP_R3

    lda #14
    sta ZP_SHIFT
    jsr rshift32_round_s_to_i16
    bcc :+
    inc ZP_OSAT_LO
    bne :+
    inc ZP_OSAT_HI
:
    ldy ZP_IDX
    iny
    iny
    lda ZP_R0
    sta (ZP_XPTR),y
    iny
    lda ZP_R1
    sta (ZP_XPTR),y

    inc ZP_CNT2
    lda ZP_CNT2
    cmp #4
    beq @next_head
    jmp @pair_loop

@next_head:
    inc ZP_CNT
    lda ZP_CNT
    cmp ZP_LEN
    beq @done
    jmp @head_loop
@done:
    rts
