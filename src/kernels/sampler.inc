; =============================================================================
; Tokens4NES Argmax, Top-4 Inspector & Deterministic LFSR-16 Sampler (6502)
; =============================================================================
; Exact bit-for-bit equivalents of ref_model.rs::sample_next & lfsr16_next:
;   - lfsr16_next       : 16-bit Galois LFSR (poly $B400, 0 -> $ACE1)
;   - argmax_512        : exact signed int16 argmax over 512 logits (tie: lowest ID)
;                         + populates RAM_TOP4_ID / RAM_TOP4_VAL for Model Inspector!
;   - apply_rep_penalty : optional repetition penalty on recent token IDs
;   - sample_topk_temp  : deterministic Top-K (4/8/16) + inverse-temp Q4 + LFSR-16
; =============================================================================

; -----------------------------------------------------------------------------
; lfsr16_next: Advance ZP_LFSR_LO:HI by one Galois step (poly $B400)
; -----------------------------------------------------------------------------
lfsr16_next:
    lda ZP_LFSR_LO
    ora ZP_LFSR_HI
    bne @nz
    lda #$E1
    sta ZP_LFSR_LO
    lda #$AC
    sta ZP_LFSR_HI
@nz:
    lsr ZP_LFSR_HI
    ror ZP_LFSR_LO
    bcc @done
    lda ZP_LFSR_HI
    eor #$B4
    sta ZP_LFSR_HI
@done:
    rts

; -----------------------------------------------------------------------------
; argmax_512:
; Input:  ZP_XPTR = pointer to 512 signed int16 logits (1024 bytes, page-aligned)
; Output: ZP_BEST_ID_L:H = winning token ID (0..511), ZP_BEST_LO:HI = winning logit
;         Also fills RAM_TOP4_ID[0..7] and RAM_TOP4_VAL[0..7] with descending top-4!
; -----------------------------------------------------------------------------
argmax_512:
    ; Initialize top-4 slots to (-32768, ID=0)
    ldx #0
@init4:
    lda #$00
    sta RAM_TOP4_VAL,x
    sta RAM_TOP4_ID,x
    lda #$80
    sta RAM_TOP4_VAL+1,x
    lda #$00
    sta RAM_TOP4_ID+1,x
    inx
    inx
    cpx #8
    bne @init4

    ; Save base pointer
    lda ZP_XPTR
    sta ZP_PLO
    lda ZP_XPTR+1
    sta ZP_PLO+1

    lda #0
    sta ZP_CUR_K_L                  ; token ID lo (0..255)
    sta ZP_CUR_K_H                  ; token ID hi (0..1)

@scan_loop:
    ldy #0
    lda (ZP_PLO),y
    sta ZP_A0
    iny
    lda (ZP_PLO),y
    sta ZP_A1

    ; Compare candidate ZP_A0:A1 against top-4 slot 3 (lowest of top-4)
    ; Signed A > slot3?
    sec
    lda RAM_TOP4_VAL+6
    sbc ZP_A0
    lda RAM_TOP4_VAL+7
    sbc ZP_A1
    bvc :+
    eor #$80
:
    bpl @next_tok                   ; slot3 >= A -> skip insertion

    ; Insert into sorted top-4 (slots 0..3 descending, tie-break: earlier ID kept)
    ldx #6                          ; start at slot 3
@ins_loop:
    cpx #0
    beq @place_slot
    ; Compare A against slot (x-2)
    sec
    lda RAM_TOP4_VAL-2,x
    sbc ZP_A0
    lda RAM_TOP4_VAL-1,x
    sbc ZP_A1
    bvc :+
    eor #$80
:
    bpl @place_slot                 ; slot(x-2) >= A -> place at slot x
    ; Shift slot(x-2) down to slot x
    lda RAM_TOP4_VAL-2,x
    sta RAM_TOP4_VAL,x
    lda RAM_TOP4_VAL-1,x
    sta RAM_TOP4_VAL+1,x
    lda RAM_TOP4_ID-2,x
    sta RAM_TOP4_ID,x
    lda RAM_TOP4_ID-1,x
    sta RAM_TOP4_ID+1,x
    dex
    dex
    jmp @ins_loop

@place_slot:
    lda ZP_A0
    sta RAM_TOP4_VAL,x
    lda ZP_A1
    sta RAM_TOP4_VAL+1,x
    lda ZP_CUR_K_L
    sta RAM_TOP4_ID,x
    lda ZP_CUR_K_H
    sta RAM_TOP4_ID+1,x

@next_tok:
    clc
    lda ZP_PLO
    adc #2
    sta ZP_PLO
    bcc :+
    inc ZP_PLO+1
:
    inc ZP_CUR_K_L
    bne @scan_loop
    inc ZP_CUR_K_H
    lda ZP_CUR_K_H
    cmp #2
    bne @scan_loop

    ; Winner is slot 0!
    lda RAM_TOP4_VAL+0
    sta ZP_BEST_LO
    lda RAM_TOP4_VAL+1
    sta ZP_BEST_HI
    lda RAM_TOP4_ID+0
    sta ZP_BEST_ID_L
    lda RAM_TOP4_ID+1
    sta ZP_BEST_ID_H
    rts

; -----------------------------------------------------------------------------
; sample_top4_temp:
; Deterministic Top-4 temperature sampler matching ref_model.rs::sample_next(top_k=4)
; Requires argmax_512 already ran (RAM_TOP4_ID/VAL populated) and Bank 19 mapped!
; Input:  ZP_INV_TEMP (Q4 inverse temperature, 16 = 1.0)
;         ZP_LFSR_LO:HI
; Output: ZP_BEST_ID_L:H = sampled token ID, ZP_LFSR_LO:HI updated
; -----------------------------------------------------------------------------
sample_top4_temp:
    ; max_v = RAM_TOP4_VAL[0]
    lda #0
    sta ZP_B0                       ; Z lo
    sta ZP_B1                       ; Z mid
    sta ZP_B2                       ; Z hi
    sta ZP_IDX
@w_loop:
    lda ZP_IDX
    asl a
    tax
    ; diff_q9 = max_v - val[i] (unsigned 16-bit >= 0)
    sec
    lda RAM_TOP4_VAL+0
    sbc RAM_TOP4_VAL,x
    sta ZP_A0
    lda RAM_TOP4_VAL+1
    sbc RAM_TOP4_VAL+1,x
    sta ZP_A1
    lda #0
    sta ZP_A2

    ; delta_q6 = (diff_q9 * inv_temp_q4 + 64) >> 7
    lda ZP_INV_TEMP
    jsr mul24x8_u                   ; ZP_R0..R3 = diff_q9 * inv_temp_q4
    clc
    lda ZP_R0
    adc #64
    sta ZP_R0
    lda ZP_R1
    adc #0
    sta ZP_R1
    lda ZP_R2
    adc #0
    sta ZP_R2
    ; >> 7  <=>  << 1 then take bytes R1:R2
    asl ZP_R0
    rol ZP_R1
    rol ZP_R2                       ; delta_q6 = ZP_R2:R1

    lda ZP_R2
    cmp #3
    bcs @w_zero
    clc
    adc #>LUT_EXP_LO
    sta ZP_PLO+1
    lda ZP_R1
    sta ZP_PLO
    ldy #0
    lda (ZP_PLO),y
    ldx ZP_IDX
    sta RAM_ACC0,x

    lda ZP_R2
    clc
    adc #>LUT_EXP_HI
    sta ZP_PLO+1
    lda (ZP_PLO),y
    sta RAM_ACC1,x

    clc
    lda ZP_B0
    adc RAM_ACC0,x
    sta ZP_B0
    lda ZP_B1
    adc RAM_ACC1,x
    sta ZP_B1
    bcc @w_nx
    inc ZP_B2
    jmp @w_nx

@w_zero:
    ldx ZP_IDX
    lda #0
    sta RAM_ACC0,x
    sta RAM_ACC1,x

@w_nx:
    inc ZP_IDX
    lda ZP_IDX
    cmp #4
    beq :+
    jmp @w_loop
:

    jsr lfsr16_next

    ; Check Z == 0
    lda ZP_B0
    ora ZP_B1
    ora ZP_B2
    bne @draw
    rts                             ; keep argmax slot 0

@draw:
    ; thresh = (lfsr16 * Z) >> 16  (24-bit Z <= 4*65535 = 262,140 fits in 18 bits!)
    ; Compute 40-bit? Wait: Z is 24-bit (B2:B1:B0), lfsr is 16-bit (L1:L0).
    ; (lfsr * Z) >> 16 = ((lfsr * B1:B0) >> 16) + lfsr * B2!
    ; Term 1: lfsr * B1:B0 -> 32-bit ZP_R0..R3; top 16 bits are ZP_R2:R3
    lda ZP_LFSR_LO
    sta ZP_A0
    lda ZP_LFSR_HI
    sta ZP_A1
    jsr mul16x16_u                  ; uses ZP_B0:B1! Result top 16 bits in ZP_R2:R3
    lda ZP_R2
    sta ZP_T0                       ; thresh lo
    lda ZP_R3
    sta ZP_T1                       ; thresh mid
    lda #0
    sta ZP_T2                       ; thresh hi

    ; Term 2: lfsr * B2 (8-bit, 0..3) added directly into thresh (T0..T2)!
    lda ZP_B2
    beq @cdf_start
    tax
@add_b2:
    clc
    lda ZP_T0
    adc ZP_LFSR_LO
    sta ZP_T0
    lda ZP_T1
    adc ZP_LFSR_HI
    sta ZP_T1
    bcc :+
    inc ZP_T2
:
    dex
    bne @add_b2

@cdf_start:
    ; Walk CDF: cdf += w[i]; if thresh < cdf -> pick slot i!
    lda #0
    sta ZP_A0
    sta ZP_A1
    sta ZP_A2
    sta ZP_IDX
@cdf_lp:
    ldx ZP_IDX
    clc
    lda ZP_A0
    adc RAM_ACC0,x
    sta ZP_A0
    lda ZP_A1
    adc RAM_ACC1,x
    sta ZP_A1
    bcc :+
    inc ZP_A2
:
    ; Compare thresh (T2:T1:T0) < cdf (A2:A1:A0)
    lda ZP_T2
    cmp ZP_A2
    bcc @picked
    bne @cdf_nx
    lda ZP_T1
    cmp ZP_A1
    bcc @picked
    bne @cdf_nx
    lda ZP_T0
    cmp ZP_A0
    bcc @picked
@cdf_nx:
    inc ZP_IDX
    lda ZP_IDX
    cmp #3
    bne @cdf_lp
    ; Fallback to slot 3
    lda #3
    sta ZP_IDX
@picked:
    lda ZP_IDX
    asl a
    tax
    lda RAM_TOP4_ID,x
    sta ZP_BEST_ID_L
    lda RAM_TOP4_ID+1,x
    sta ZP_BEST_ID_H
    rts

; -----------------------------------------------------------------------------
; apply_rep_penalty:
; Exact bit-for-bit match to ref_model.rs repetition penalty on PRG_LOGITS[0..511].
; Walks PRG_HIST_L/H[0..ZP_GEN_CNT-1], deduplicating via a 64-byte bitmap in
; RAM_ACC0[0..63] (512 bits = 64 bytes!), and scales each unique recent token's
; logit by 213/256 (if positive) or 307/256 (if negative).
; -----------------------------------------------------------------------------
apply_rep_penalty:
    lda ZP_REP_PEN
    bne :+
    rts
:
    lda ZP_GEN_CNT
    bne :+
    rts
:

    ; Clear 64-byte seen-token bitmap in RAM_ACC0[0..63]
    ldx #63
    lda #0
@clr:
    sta RAM_ACC0,x
    dex
    bpl @clr

    lda #0
    sta ZP_IDX
@hist_lp:
    ldx ZP_IDX
    lda PRG_HIST_L,x
    sta ZP_T0                       ; tid lo
    lda PRG_HIST_H,x
    sta ZP_T1                       ; tid hi (0 or 1)
    cmp #2
    bcc :+
    jmp @hist_nx
:

    ; Compute bitmap byte index = (tid >> 3) in [0..63], bit mask = 1 << (tid & 7)
    lda ZP_T0
    and #$07
    tay
    lda rep_bit_mask,y
    sta ZP_T2
    lda ZP_T1
    lsr a                           ; C = bit 8
    lda ZP_T0
    ror a
    lsr a
    lsr a                           ; A = tid >> 3 in [0..63]
    tax
    lda RAM_ACC0,x
    and ZP_T2
    bne @hist_nx                    ; already penalized
    lda RAM_ACC0,x
    ora ZP_T2
    sta RAM_ACC0,x

    ; Address of PRG_LOGITS[tid] = $6800 + tid * 2
    lda ZP_T0
    asl a
    sta ZP_PLO
    lda ZP_T1
    rol a
    clc
    adc #>PRG_LOGITS
    sta ZP_PLO+1

    ldy #0
    lda (ZP_PLO),y
    sta ZP_A0
    iny
    lda (ZP_PLO),y
    sta ZP_A1
    ora ZP_A0
    beq @hist_nx

    lda ZP_A1
    sta ZP_SIGN
    bpl @pos_pen
    ; Negative logit: -(((-v) * 307) >> 8) = -((-v) + ((-v) * 51 >> 8))
    sec
    lda #0
    sbc ZP_A0
    sta ZP_A0
    lda #0
    sbc ZP_A1
    sta ZP_A1
    lda #0
    sta ZP_A2
    lda #51                         ; 307 = 256 + 51
    jsr mul24x8_u                   ; ZP_R0..R2 = |v| * 51
    clc
    lda ZP_A0
    adc ZP_R1
    sta ZP_R0
    lda ZP_A1
    adc ZP_R2
    sta ZP_R1
    ; Negate back
    sec
    lda #0
    sbc ZP_R0
    sta ZP_R0
    lda #0
    sbc ZP_R1
    sta ZP_R1
    jmp @store_pen

@pos_pen:
    ; Positive logit: (v * 213) >> 8
    lda #0
    sta ZP_A2
    lda #213
    jsr mul24x8_u                   ; result >> 8 is ZP_R1:R2
    lda ZP_R1
    sta ZP_R0
    lda ZP_R2
    sta ZP_R1

@store_pen:
    ldy #0
    lda ZP_R0
    sta (ZP_PLO),y
    iny
    lda ZP_R1
    sta (ZP_PLO),y

@hist_nx:
    inc ZP_IDX
    lda ZP_IDX
    cmp ZP_GEN_CNT
    beq @done
    jmp @hist_lp
@done:
    rts

rep_bit_mask:
    .byte $01, $02, $04, $08, $10, $20, $40, $80
