; =============================================================================
; Tokens4NES Complete 5-Layer Llama Forward Pass (100% 6502 Assembly)
; =============================================================================
; Bit-for-bit equivalent of tools/tokens4nes-cli/src/ref_model.rs::IntTransformer::forward.
; Works identically on both SXROM (quarter-squares) and EWROM/MMC5 ($5205/$5206).
;
; Inputs:
;   ZP_CUR_TOK_L:H = input token ID (0..511)
;   ZP_POS         = sequence position (0..83)
; Outputs:
;   PRG_LOGITS (Bank 0, $6800-$6BFF) = 512 signed int16 Q6.9 logits
;   T1 diagnostic hooks: after each layer l=0..4, copies RAM_RES_X (128 B) to
;   PRG_DIAG_DUMP ($6F00 in PRG-RAM Bank 0) and writes (l + 1) to ZP_DIAG_SIG ($4F).
; =============================================================================

; Layer bank bases in PRG-ROM: layers 0..4 -> banks 3, 6, 9, 12, 16 (skipping fixed bank 15)
layer_bank_base:
    .byte 3, 6, 9, 12, 16

; KV cache slot offsets within an 8 KiB PRG-RAM bank: idx * 340 for idx = 0..23
kv_pos_off_lo:
    .byte <(0*340),  <(1*340),  <(2*340),  <(3*340)
    .byte <(4*340),  <(5*340),  <(6*340),  <(7*340)
    .byte <(8*340),  <(9*340),  <(10*340), <(11*340)
    .byte <(12*340), <(13*340), <(14*340), <(15*340)
    .byte <(16*340), <(17*340), <(18*340), <(19*340)
    .byte <(20*340), <(21*340), <(22*340), <(23*340)

kv_pos_off_hi:
    .byte >(0*340),  >(1*340),  >(2*340),  >(3*340)
    .byte >(4*340),  >(5*340),  >(6*340),  >(7*340)
    .byte >(8*340),  >(9*340),  >(10*340), >(11*340)
    .byte >(12*340), >(13*340), >(14*340), >(15*340)
    .byte >(16*340), >(17*340), >(18*340), >(19*340)
    .byte >(20*340), >(21*340), >(22*340), >(23*340)

; Per-layer offset within a 340-byte KV slot: layer * 68
kv_layer_off_lo:
    .byte <(0*68), <(1*68), <(2*68), <(3*68), <(4*68)
kv_layer_off_hi:
    .byte >(0*68), >(1*68), >(2*68), >(3*68), >(4*68)

; -----------------------------------------------------------------------------
; kv_select_slot:
; Map PRG-RAM bank for position A (0..83) and compute ZP_WPTR = slot address
; for (pos=A, layer=ZP_LAYER). Preserves nothing in A/X/Y.
; -----------------------------------------------------------------------------
kv_select_slot:
    cmp #12
    bcc @b0
    cmp #36
    bcc @b1
    cmp #60
    bcc @b2
    ; Bank 3: pos 60..83, base $6000
    sec
    sbc #60
    tax
    lda #3
    jsr mapper_set_ram_bank
    lda #$60
    jmp @calc_addr
@b0:
    tax
    lda #0
    jsr mapper_set_ram_bank
    lda #$70                        ; Bank 0 KV starts at $7000
    jmp @calc_addr
@b1:
    sec
    sbc #12
    tax
    lda #1
    jsr mapper_set_ram_bank
    lda #$60
    jmp @calc_addr
@b2:
    sec
    sbc #36
    tax
    lda #2
    jsr mapper_set_ram_bank
    lda #$60
@calc_addr:
    ; ZP_WPTR = (A<<8) + kv_pos_off[x] + kv_layer_off[ZP_LAYER]
    sta ZP_WPTR+1
    lda kv_pos_off_lo,x
    sta ZP_WPTR
    clc
    lda ZP_WPTR+1
    adc kv_pos_off_hi,x
    sta ZP_WPTR+1

    ldy ZP_LAYER
    clc
    lda ZP_WPTR
    adc kv_layer_off_lo,y
    sta ZP_WPTR
    lda ZP_WPTR+1
    adc kv_layer_off_hi,y
    sta ZP_WPTR+1
    rts

; -----------------------------------------------------------------------------
; Helper: unified single-pass matvec (SXROM vs MMC5) + rescale
; Caller sets:
;   ZP_WPTR = matrix weights in currently mapped PRG-ROM bank
;   ZP_NIN, ZP_NOUT, ZP_XPTR, ZP_MX, ZP_EX, ZP_OUTQ
;   ZP_MPTR = scales_m address in currently mapped bank (or Bank A)
;   ZP_YPTR = destination int16 output buffer (in PRG-RAM Bank 0)
;   Note: scales_e is at ZP_MPTR + ZP_NOUT; row_sums (MMC5) is at ZP_MPTR + 2*ZP_NOUT.
; -----------------------------------------------------------------------------
run_matvec_single:
    lda ZP_MX
    bne @do_mv
    ; Fast path: zero activation -> zero output buffer
    lda ZP_NOUT
    sta ZP_IDX
    lda #0
    sta ZP_R0
    sta ZP_R1
    ldx #0
@z_lp:
    txa
    asl a
    tay
    bcs @z_hi
    lda #0
    sta (ZP_YPTR),y
    iny
    sta (ZP_YPTR),y
    jmp @z_nx
@z_hi:
    inc ZP_YPTR+1
    lda #0
    sta (ZP_YPTR),y
    iny
    sta (ZP_YPTR),y
    dec ZP_YPTR+1
@z_nx:
    inx
    cpx ZP_NOUT
    bne @z_lp
    rts

@do_mv:
    ; Save ZP_MPTR on stack (matvec_qsq clobbers ZP_PLO; matvec_mmc5 needs row_sums)
    lda ZP_MPTR
    pha
    lda ZP_MPTR+1
    pha

.ifdef USE_MMC5
    jsr matvec_mmc5_zero_acc
    jsr matvec_mmc5_accum_pass
    ; Restore MPTR to compute row_sums = MPTR + 2 * NOUT
    pla
    sta ZP_MPTR+1
    pla
    sta ZP_MPTR
    pha
    lda ZP_MPTR+1
    pha
    ; row_sums offset = 2 * NOUT (16-bit since 2*172 = 344!)
    lda ZP_NOUT
    asl a
    sta ZP_T0
    lda #0
    rol a
    sta ZP_T1
    clc
    lda ZP_MPTR
    adc ZP_T0
    sta ZP_MPTR
    lda ZP_MPTR+1
    adc ZP_T1
    sta ZP_MPTR+1
    jsr matvec_mmc5_finish_corr
.else
    jsr matvec_zero_acc
    jsr matvec_qsq_accum_pass
    jsr matvec_qsq_finish_bias
.endif

    ; Restore ZP_MPTR (= scales_m), set ZP_PLO = scales_m + ZP_NOUT (= scales_e)
    pla
    sta ZP_MPTR+1
    pla
    sta ZP_MPTR
    clc
    lda ZP_MPTR
    adc ZP_NOUT
    sta ZP_PLO
    lda ZP_MPTR+1
    adc #0
    sta ZP_PLO+1
    jmp matvec_rescale_rows

; -----------------------------------------------------------------------------
; Helper: Add signed int16 vector at (ZP_XPTR)[0..63] into RAM_RES_X[0..63]
; Clamps signed int16 and increments ZP_SAT_LO:HI on any saturation!
; -----------------------------------------------------------------------------
add_to_residual_64:
    ldy #0
@add_lp:
    lda RAM_RES_X,y
    sta ZP_A0
    lda RAM_RES_X+1,y
    sta ZP_A1
    lda (ZP_XPTR),y
    sta ZP_B0
    iny
    lda (ZP_XPTR),y
    sta ZP_B1
    dey

    ; 16-bit signed add with overflow detection (V flag!)
    clc
    lda ZP_A0
    adc ZP_B0
    sta ZP_R0
    lda ZP_A1
    adc ZP_B1
    sta ZP_R1
    bvc @no_sat

    ; Signed overflow! Increment residual saturation counter!
    inc ZP_SAT_LO
    bne :+
    inc ZP_SAT_HI
:
    ; If result sign is negative (both inputs were positive), clamp to +32767 ($7FFF)
    lda ZP_R1
    bpl @clamp_neg
    lda #$FF
    sta ZP_R0
    lda #$7F
    sta ZP_R1
    jmp @no_sat
@clamp_neg:
    lda #$00
    sta ZP_R0
    lda #$80
    sta ZP_R1

@no_sat:
    lda ZP_R0
    sta RAM_RES_X,y
    iny
    lda ZP_R1
    sta RAM_RES_X,y
    iny
    cpy #128
    bne @add_lp
    rts

; -----------------------------------------------------------------------------
; Copy 128 bytes from (ZP_XPTR) to (ZP_YPTR)
; -----------------------------------------------------------------------------
copy_128:
    ldy #127
@cp:
    lda (ZP_XPTR),y
    sta (ZP_YPTR),y
    dey
    bpl @cp
    rts

; -----------------------------------------------------------------------------
; forward_pass: Full 5-layer integer forward pass
; -----------------------------------------------------------------------------
forward_pass:
    lda #PHASE_EMB
    sta ZP_PHASE
    lda #0
    jsr mapper_set_ram_bank

    ; === 1. Token Embedding Lookup (Banks 00, 01, 02 -> RAM_RES_X[0..63]) ===
    ; Load (m_w, e_w) for ZP_CUR_TOK from Bank 02 ($8000=scales_m[512], $8200=scales_e[512])
    lda #2
    jsr mapper_set_prg_bank
    lda ZP_CUR_TOK_L
    sta ZP_PLO
    lda ZP_CUR_TOK_H
    clc
    adc #$80
    sta ZP_PLO+1
    ldy #0
    lda (ZP_PLO),y
    sta ZP_MX                       ; save m_w in ZP_MX
    inc ZP_PLO+1
    inc ZP_PLO+1                    ; +$0200 -> scales_e
    lda (ZP_PLO),y
    sec
    sbc #11                         ; shift = e_w - Q_RES (11)
    sta ZP_SHIFT

    ; Read columns 0..31 from Bank 00 (stride 512 = +2 to hi byte per col)
    lda #0
    jsr mapper_set_prg_bank
    lda ZP_CUR_TOK_L
    sta ZP_WPTR
    lda ZP_CUR_TOK_H
    clc
    adc #$80
    sta ZP_WPTR+1
    lda #0
    sta ZP_IDX
    jsr @emb_read_32

    ; Read columns 32..63 from Bank 01
    lda #1
    jsr mapper_set_prg_bank
    lda ZP_CUR_TOK_L
    sta ZP_WPTR
    lda ZP_CUR_TOK_H
    clc
    adc #$80
    sta ZP_WPTR+1
    jsr @emb_read_32
    jmp @layers_start

@emb_read_32:
    lda #32
    sta ZP_CNT
@er_lp:
    ldy #0
    lda (ZP_WPTR),y                 ; w' = q + 128
    eor #$80                        ; signed int8 q in [-127..127]
    sta ZP_SIGN
    bpl @eq_pos
    eor #$FF
    clc
    adc #1
@eq_pos:
    ldy ZP_MX                       ; m_w
    jsr mul8x8_u                    ; ZP_R0:R1 = |q| * m_w
    lda #0
    sta ZP_R2
    sta ZP_R3
    jsr rshift32_round_u_to_i16
    bcc :+
    inc ZP_SAT_LO
    bne :+
    inc ZP_SAT_HI
:
    lda ZP_IDX
    asl a
    tax
    lda ZP_R0
    sta RAM_RES_X,x
    lda ZP_R1
    sta RAM_RES_X+1,x

    ; Advance ZP_WPTR by 512 ($0200)
    inc ZP_WPTR+1
    inc ZP_WPTR+1
    inc ZP_IDX
    dec ZP_CNT
    bne @er_lp
    rts

    ; === 2. Transformer Layers 0..4 ===
@layers_start:
    lda #0
    sta ZP_LAYER
@layer_loop:
    ; Safe bounded cancel boundary (<= 1/5th of a token worst-case latency!):
    ; If ZP_RT_CANCEL_REQ != 0, abort cleanly with Carry=1 (zero stale output).
    lda ZP_RT_CANCEL_REQ
    beq @no_cancel
    sec
    rts
@no_cancel:
    ; Update live progress bar phase: 2 + layer * 4
    lda ZP_LAYER
    asl a
    asl a
    clc
    adc #2
    sta ZP_PHASE
    lda #2
    sta ZP_SFX_REQ                  ; subtle layer boundary audio tick (if enabled)

    ; Bank A for current layer -> copy rms_att_gain to PRG_GAIN (Bank 0)
    lda #0
    jsr mapper_set_ram_bank
    ldx ZP_LAYER
    lda layer_bank_base,x
    jsr mapper_set_prg_bank
    lda #<OFF_RMS_ATT_GAIN
    sta ZP_XPTR
    lda #>OFF_RMS_ATT_GAIN
    sta ZP_XPTR+1
    lda #<PRG_GAIN
    sta ZP_YPTR
    lda #>PRG_GAIN
    sta ZP_YPTR+1
    jsr copy_128

    ; Switch to Bank 19 (LUTs) -> Attention RMSNorm
    lda #19
    jsr mapper_set_prg_bank
    lda #<RAM_RES_X
    sta ZP_XPTR
    lda #>RAM_RES_X
    sta ZP_XPTR+1
    lda #<PRG_GAIN
    sta ZP_MPTR
    lda #>PRG_GAIN
    sta ZP_MPTR+1
    lda #<PRG_XB
    sta ZP_YPTR
    lda #>PRG_XB
    sta ZP_YPTR+1
    jsr rmsnorm_quant               ; -> RAM_XQ[0..63], ZP_MX, ZP_EX

    ; Phase +1: Q, K, V projections in Layer Bank A
    inc ZP_PHASE
    ldx ZP_LAYER
    lda layer_bank_base,x
    jsr mapper_set_prg_bank

    ; wq (64x64 -> Q6.9 PRG_Q)
    lda #<OFF_WQ_COL
    sta ZP_WPTR
    lda #>OFF_WQ_COL
    sta ZP_WPTR+1
    lda #<RAM_XQ
    sta ZP_XPTR
    lda #>RAM_XQ
    sta ZP_XPTR+1
    lda #64
    sta ZP_NIN
    sta ZP_NOUT
    lda #9
    sta ZP_OUTQ
    lda #<OFF_WQ_META
    sta ZP_MPTR
    lda #>OFF_WQ_META
    sta ZP_MPTR+1
    lda #<PRG_Q
    sta ZP_YPTR
    lda #>PRG_Q
    sta ZP_YPTR+1
    jsr run_matvec_single

    ; wk (32x64 -> Q6.9 PRG_K)
    lda #<OFF_WK_COL
    sta ZP_WPTR
    lda #>OFF_WK_COL
    sta ZP_WPTR+1
    lda #<RAM_XQ
    sta ZP_XPTR
    lda #>RAM_XQ
    sta ZP_XPTR+1
    lda #64
    sta ZP_NIN
    lda #32
    sta ZP_NOUT
    lda #9
    sta ZP_OUTQ
    lda #<OFF_WK_META
    sta ZP_MPTR
    lda #>OFF_WK_META
    sta ZP_MPTR+1
    lda #<PRG_K
    sta ZP_YPTR
    lda #>PRG_K
    sta ZP_YPTR+1
    jsr run_matvec_single

    ; wv (32x64 -> Q4.11 PRG_V)
    lda #<OFF_WV_COL
    sta ZP_WPTR
    lda #>OFF_WV_COL
    sta ZP_WPTR+1
    lda #<RAM_XQ
    sta ZP_XPTR
    lda #>RAM_XQ
    sta ZP_XPTR+1
    lda #64
    sta ZP_NIN
    lda #32
    sta ZP_NOUT
    lda #11
    sta ZP_OUTQ
    lda #<OFF_WV_META
    sta ZP_MPTR
    lda #>OFF_WV_META
    sta ZP_MPTR+1
    lda #<PRG_V
    sta ZP_YPTR
    lda #>PRG_V
    sta ZP_YPTR+1
    jsr run_matvec_single

    ; Switch to Bank 19 -> RoPE on Q (8 heads) and K (4 heads)
    lda #19
    jsr mapper_set_prg_bank
    lda #<PRG_Q
    sta ZP_XPTR
    lda #>PRG_Q
    sta ZP_XPTR+1
    lda #8
    sta ZP_LEN
    jsr rope_inplace

    lda #<PRG_K
    sta ZP_XPTR
    lda #>PRG_K
    sta ZP_XPTR+1
    lda #4
    sta ZP_LEN
    jsr rope_inplace

    ; Quantize K (32, Q6.9) -> RAM_XQ[0..31], save (mk, ek) -> RAM_XQ[32..33]
    lda #<PRG_K
    sta ZP_XPTR
    lda #>PRG_K
    sta ZP_XPTR+1
    lda #<RAM_XQ
    sta ZP_YPTR
    lda #>RAM_XQ
    sta ZP_YPTR+1
    lda #32
    sta ZP_LEN
    lda #9
    sta ZP_OUTQ
    jsr quantize_vec_i16
    lda ZP_MX
    sta RAM_XQ+32
    lda ZP_EX
    sta RAM_XQ+33

    ; Quantize V (32, Q4.11) -> RAM_XQ[34..65], save (mv, ev) -> RAM_XQ[66..67]
    lda #<PRG_V
    sta ZP_XPTR
    lda #>PRG_V
    sta ZP_XPTR+1
    lda #<(RAM_XQ+34)
    sta ZP_YPTR
    lda #>(RAM_XQ+34)
    sta ZP_YPTR+1
    lda #32
    sta ZP_LEN
    lda #11
    sta ZP_OUTQ
    jsr quantize_vec_i16
    lda ZP_MX
    sta RAM_XQ+66
    lda ZP_EX
    sta RAM_XQ+67

    ; Write 68-byte KV cache entry (from internal RAM_XQ[0..67]) into 32 KiB PRG-RAM slot
    lda ZP_POS
    jsr kv_select_slot              ; maps KV bank & sets ZP_WPTR
    ldy #67
@kv_st:
    lda RAM_XQ,y
    sta (ZP_WPTR),y
    dey
    bpl @kv_st

    ; Switch back to PRG-RAM Bank 0 -> Quantize Q (64, Q6.9) into internal RAM_XQ[0..63]
    lda #0
    jsr mapper_set_ram_bank
    lda #<PRG_Q
    sta ZP_XPTR
    lda #>PRG_Q
    sta ZP_XPTR+1
    lda #<RAM_XQ
    sta ZP_YPTR
    lda #>RAM_XQ
    sta ZP_YPTR+1
    lda #64
    sta ZP_LEN
    lda #9
    sta ZP_OUTQ
    jsr quantize_vec_i16
    lda ZP_MX
    sta ZP_Q_M
    lda ZP_EX
    sta ZP_Q_E

    ; --- Grouped-Query Attention (8 Q heads -> 4 KV heads, t = 0..ZP_POS) ---
    ; Find min_ev across t = 0..ZP_POS (only where mv != 0)
    lda #$FF
    sta ZP_MIN_EV
    lda #0
    sta ZP_COL                      ; t = 0
@minev_lp:
    lda ZP_COL
    jsr kv_select_slot
    ldy #66                         ; v_m
    lda (ZP_WPTR),y
    beq @minev_nx
    iny                             ; v_e (offset 67)
    lda (ZP_WPTR),y
    cmp ZP_MIN_EV
    bcs @minev_nx
    sta ZP_MIN_EV
@minev_nx:
    inc ZP_COL
    lda ZP_COL
    cmp ZP_POS
    bcc @minev_lp
    beq @minev_lp

    ; Zero PRG_ATT_OUT (128 B in Bank 0)
    lda #0
    jsr mapper_set_ram_bank
    ldx #127
    lda #0
@z_att:
    sta PRG_ATT_OUT,x
    dex
    bpl @z_att

    ; Loop over query heads h = 0..7
    lda #0
    sta ZP_HEAD
@head_loop:
    ; 1. Compute Q6 scores for t = 0..ZP_POS -> buffered in RAM_ACC0[t] (lo), RAM_ACC1[t] (hi)
    lda #0
    sta ZP_COL                      ; t = 0
@score_t_lp:
    lda ZP_COL
    jsr kv_select_slot              ; ZP_WPTR -> KV slot (k_q at +0..31, mk=+32, ek=+33)
    lda ZP_Q_M
    bne :+
    jmp @sc_zero
:
    ldy #32
    lda (ZP_WPTR),y                 ; mkt
    bne :+
    jmp @sc_zero
:
    sta ZP_KV_M
    iny
    lda (ZP_WPTR),y                 ; ekt
    sta ZP_KV_E

    ; 8-element signed dot product: q_q[h*8 + d] * k_q[kvh*8 + d] -> 24-bit signed ZP_A0..A2
    lda #0
    sta ZP_A0
    sta ZP_A1
    sta ZP_A2

    ; X = h * 8 (offset in RAM_XQ), Y = (h >> 1) * 8 (offset in KV slot)
    lda ZP_HEAD
    asl a
    asl a
    asl a
    sta ZP_T2                       ; q_off
    lda ZP_HEAD
    lsr a
    asl a
    asl a
    asl a
    sta ZP_T3                       ; k_off
    lda #8
    sta ZP_CNT
@dot8_lp:
    ldx ZP_T2
    lda RAM_XQ,x                    ; signed q_q
    sta ZP_SIGN
    bpl @dq_pos
    eor #$FF
    clc
    adc #1
@dq_pos:
    sta ZP_CUR_K_L                  ; |q|
    ldy ZP_T3
    lda (ZP_WPTR),y                 ; signed k_q
    tay
    eor ZP_SIGN
    sta ZP_SIGN                     ; product sign
    tya
    bpl @dk_pos
    eor #$FF
    clc
    adc #1
@dk_pos:
    tay
    lda ZP_CUR_K_L
    jsr mul8x8_u                    ; ZP_R0:R1 = |q| * |k|
    bit ZP_SIGN
    bpl @dot_add
    ; Subtract ZP_R0:R1 from 24-bit ZP_A0..A2
    sec
    lda ZP_A0
    sbc ZP_R0
    sta ZP_A0
    lda ZP_A1
    sbc ZP_R1
    sta ZP_A1
    lda ZP_A2
    sbc #0
    sta ZP_A2
    jmp @dot_nx
@dot_add:
    clc
    lda ZP_A0
    adc ZP_R0
    sta ZP_A0
    lda ZP_A1
    adc ZP_R1
    sta ZP_A1
    lda ZP_A2
    adc #0
    sta ZP_A2
@dot_nx:
    inc ZP_T2
    inc ZP_T3
    dec ZP_CNT
    bne @dot8_lp

    ; Scale dot (ZP_A0..A2 signed 24-bit):
    ; m_qk = (mq * mkt + 128) >> 8
    ; m_sc = (m_qk * 181 + 128) >> 8
    ; sh_sc = eq + ekt - 13
    lda ZP_A2
    sta ZP_SIGN
    bpl @dot_abs_ok
    sec
    lda #0
    sbc ZP_A0
    sta ZP_A0
    lda #0
    sbc ZP_A1
    sta ZP_A1
    lda #0
    sbc ZP_A2
    sta ZP_A2
@dot_abs_ok:
    ; Save |dot| in ZP_B0..B2 while computing m_sc
    lda ZP_A0
    sta ZP_B0
    lda ZP_A1
    sta ZP_B1
    lda ZP_A2
    sta ZP_B2

    lda ZP_Q_M
    ldy ZP_KV_M
    jsr mul8x8_u
    lda ZP_R0
    clc
    adc #128
    lda ZP_R1
    adc #0                          ; A = m_qk
    ldy #181
    jsr mul8x8_u
    lda ZP_R0
    clc
    adc #128
    lda ZP_R1
    adc #0                          ; A = m_sc
    pha
    lda ZP_B0
    sta ZP_A0
    lda ZP_B1
    sta ZP_A1
    lda ZP_B2
    sta ZP_A2
    pla
    jsr mul24x8_u                   ; ZP_R0..R3 = |dot| * m_sc

    lda ZP_Q_E
    clc
    adc ZP_KV_E
    sec
    sbc #13
    sta ZP_SHIFT
    jsr rshift32_round_u_to_i16
    bcc :+
    inc ZP_OSAT_LO
    bne :+
    inc ZP_OSAT_HI
:
    ldx ZP_COL
    lda ZP_R0
    sta RAM_ACC0,x
    lda ZP_R1
    sta RAM_ACC1,x
    jmp @sc_nx

@sc_zero:
    ldx ZP_COL
    lda #0
    sta RAM_ACC0,x
    sta RAM_ACC1,x

@sc_nx:
    inc ZP_COL
    lda ZP_COL
    cmp ZP_POS
    bcc @sc_cont
    beq @sc_cont
    jmp @sc_done
@sc_cont:
    jmp @score_t_lp

@sc_done:
    ; Copy scores from RAM_ACC0/1 -> PRG_ATT_SC in PRG-RAM Bank 0
    lda #0
    jsr mapper_set_ram_bank
    ldx #0
@cp_sc:
    txa
    asl a
    tay
    lda RAM_ACC0,x
    sta PRG_ATT_SC,y
    lda RAM_ACC1,x
    sta PRG_ATT_SC+1,y
    inx
    txa
    cmp ZP_POS
    bcc @cp_sc
    beq @cp_sc

    ; Run softmax_u8 (Bank 19 is STILL mapped!) -> output to RAM_XQ+64 (internal RAM!)
    lda #<PRG_ATT_SC
    sta ZP_XPTR
    lda #>PRG_ATT_SC
    sta ZP_XPTR+1
    lda #<(RAM_XQ+64)
    sta ZP_YPTR
    lda #>(RAM_XQ+64)
    sta ZP_YPTR+1
    lda ZP_POS
    clc
    adc #1
    sta ZP_LEN
    jsr softmax_u8                  ; probs[0..pos] now in RAM_XQ[64..64+pos]!

    ; 2. Weighted sum of cached V vectors -> PRG_ATT_OUT[h*8 .. h*8+7]
    lda ZP_MIN_EV
    cmp #$FF
    bne @do_vsum
    jmp @head_next

@do_vsum:
    ; Zero 8 x 24-bit signed accumulators in RAM_ACC0..2[0..7]
    ldx #7
    lda #0
@zv:
    sta RAM_ACC0,x
    sta RAM_ACC1,x
    sta RAM_ACC2,x
    dex
    bpl @zv

    lda #0
    sta ZP_COL                      ; t = 0
@vsum_t_lp:
    ldx ZP_COL
    lda RAM_XQ+64,x                 ; pt
    bne :+
    jmp @vsum_nx
:
    sta ZP_T2                       ; save pt
    lda ZP_COL
    jsr kv_select_slot              ; ZP_WPTR -> KV slot (v_q=+34..65, mv=+66, ev=+67)
    ldy #66
    lda (ZP_WPTR),y                 ; mvt
    bne :+
    jmp @vsum_nx
:
    sta ZP_KV_M
    iny
    lda (ZP_WPTR),y                 ; evt
    sec
    sbc ZP_MIN_EV                   ; ediff = evt - min_ev
    cmp #16
    bcc :+
    jmp @vsum_nx
:
    sta ZP_KV_E                     ; ediff in 0..15

    ; pw = ((pt * mvt) + (1 << (ediff + 7))) >> (ediff + 8)
    lda ZP_T2
    ldy ZP_KV_M
    jsr mul8x8_u                    ; ZP_R0:R1 = pt * mvt
    lda #0
    sta ZP_R2
    sta ZP_R3
    sta ZP_SIGN                     ; unsigned positive
    lda ZP_KV_E
    clc
    adc #8
    sta ZP_SHIFT
    jsr rshift32_round_u_to_i16     ; ZP_R0 = pw (0..255)
    lda ZP_R0
    bne :+
    jmp @vsum_nx
:
    sta ZP_T2                       ; save pw in ZP_T2

    ; Accumulate pw * v_q[kvh*8 + d] into RAM_ACC0..2[d] for d = 0..7
    lda ZP_HEAD
    lsr a
    asl a
    asl a
    asl a
    clc
    adc #34                         ; v_q offset inside KV slot
    sta ZP_T3
    lda #0
    sta ZP_IDX                      ; d = 0..7
@vd_lp:
    ldy ZP_T3
    lda (ZP_WPTR),y                 ; signed v_q
    sta ZP_SIGN
    bpl @vq_pos
    eor #$FF
    clc
    adc #1
@vq_pos:
    ldy ZP_T2                       ; pw
    jsr mul8x8_u                    ; ZP_R0:R1 = |v_q| * pw
    ldx ZP_IDX
    bit ZP_SIGN
    bpl @v_add
    sec
    lda RAM_ACC0,x
    sbc ZP_R0
    sta RAM_ACC0,x
    lda RAM_ACC1,x
    sbc ZP_R1
    sta RAM_ACC1,x
    lda RAM_ACC2,x
    sbc #0
    sta RAM_ACC2,x
    jmp @vd_nx
@v_add:
    clc
    lda RAM_ACC0,x
    adc ZP_R0
    sta RAM_ACC0,x
    lda RAM_ACC1,x
    adc ZP_R1
    sta RAM_ACC1,x
    lda RAM_ACC2,x
    adc #0
    sta RAM_ACC2,x
@vd_nx:
    inc ZP_T3
    inc ZP_IDX
    lda ZP_IDX
    cmp #8
    bne @vd_lp

@vsum_nx:
    inc ZP_COL
    lda ZP_COL
    cmp ZP_POS
    bcc @vsum_cont
    beq @vsum_cont
    jmp @vsum_done
@vsum_cont:
    jmp @vsum_t_lp

@vsum_done:
    ; Switch to PRG-RAM Bank 0 and shift acc_v[0..7] by (min_ev - 11) -> PRG_ATT_OUT[h*8..h*8+7]
    lda #0
    jsr mapper_set_ram_bank
    lda ZP_MIN_EV
    sec
    sbc #11
    sta ZP_SHIFT

    lda ZP_HEAD
    asl a
    asl a
    asl a
    asl a                           ; byte offset h * 16 in PRG_ATT_OUT
    sta ZP_T3

    lda #0
    sta ZP_IDX
@vout_lp:
    ldx ZP_IDX
    lda RAM_ACC0,x
    sta ZP_R0
    lda RAM_ACC1,x
    sta ZP_R1
    lda RAM_ACC2,x
    sta ZP_R2
    ; Sign-extend 24-bit to 32-bit
    lda #0
    bit ZP_R2
    bpl :+
    lda #$FF
:
    sta ZP_R3
    jsr rshift32_round_s_to_i16
    bcc :+
    inc ZP_OSAT_LO
    bne :+
    inc ZP_OSAT_HI
:
    ldy ZP_T3
    lda ZP_R0
    sta PRG_ATT_OUT,y
    lda ZP_R1
    sta PRG_ATT_OUT+1,y
    inc ZP_T3
    inc ZP_T3
    inc ZP_IDX
    lda ZP_IDX
    cmp #8
    bne @vout_lp

@head_next:
    inc ZP_HEAD
    lda ZP_HEAD
    cmp #8
    beq @att_done
    jmp @head_loop

@att_done:
    ; Quantize PRG_ATT_OUT[0..63] (Bank 19 is STILL mapped, Bank 0 RAM mapped!) -> RAM_XQ[0..63]
    lda #<PRG_ATT_OUT
    sta ZP_XPTR
    lda #>PRG_ATT_OUT
    sta ZP_XPTR+1
    lda #<RAM_XQ
    sta ZP_YPTR
    lda #>RAM_XQ
    sta ZP_YPTR+1
    lda #64
    sta ZP_LEN
    lda #11
    sta ZP_OUTQ
    jsr quantize_vec_i16

    ; Switch to Layer Bank A -> wo (64x64 -> Q4.11 PRG_WO_OUT) + Residual Add!
    ldx ZP_LAYER
    lda layer_bank_base,x
    jsr mapper_set_prg_bank
    lda #<OFF_WO_COL
    sta ZP_WPTR
    lda #>OFF_WO_COL
    sta ZP_WPTR+1
    lda #<RAM_XQ
    sta ZP_XPTR
    lda #>RAM_XQ
    sta ZP_XPTR+1
    lda #64
    sta ZP_NIN
    sta ZP_NOUT
    lda #11
    sta ZP_OUTQ
    lda #<OFF_WO_META
    sta ZP_MPTR
    lda #>OFF_WO_META
    sta ZP_MPTR+1
    lda #<PRG_WO_OUT
    sta ZP_YPTR
    lda #>PRG_WO_OUT
    sta ZP_YPTR+1
    jsr run_matvec_single

    lda #<PRG_WO_OUT
    sta ZP_XPTR
    lda #>PRG_WO_OUT
    sta ZP_XPTR+1
    jsr add_to_residual_64

    ; === FFN Sub-layer ===
    inc ZP_PHASE                    ; Phase +2: FFN RMSNorm + W1/W3
    ; Copy rms_ffn_gain from Layer Bank A (still mapped!) to PRG_GAIN
    lda #<OFF_RMS_FFN_GAIN
    sta ZP_XPTR
    lda #>OFF_RMS_FFN_GAIN
    sta ZP_XPTR+1
    lda #<PRG_GAIN
    sta ZP_YPTR
    lda #>PRG_GAIN
    sta ZP_YPTR+1
    jsr copy_128

    ; Also copy w1_meta (172*2=344 B) or switch back to Bank A for rescale after Bank B/C!
    ; Even cleaner: Bank B computes w1 accumulators, then switch to Bank A to finish/rescale!
    ; Switch to Bank 19 -> FFN RMSNorm
    lda #19
    jsr mapper_set_prg_bank
    lda #<RAM_RES_X
    sta ZP_XPTR
    lda #>RAM_RES_X
    sta ZP_XPTR+1
    lda #<PRG_GAIN
    sta ZP_MPTR
    lda #>PRG_GAIN
    sta ZP_MPTR+1
    lda #<PRG_XB
    sta ZP_YPTR
    lda #>PRG_XB
    sta ZP_YPTR+1
    jsr rmsnorm_quant               ; -> RAM_XQ[0..63], ZP_MX, ZP_EX

    ; --- W1 (172x64): weights in Layer Bank B, metadata in Layer Bank A ---
    ldx ZP_LAYER
    lda layer_bank_base,x
    clc
    adc #1                          ; Bank B
    jsr mapper_set_prg_bank
    lda #172
    sta ZP_NOUT
    lda #64
    sta ZP_NIN
    lda #<OFF_W1_COL
    sta ZP_WPTR
    lda #>OFF_W1_COL
    sta ZP_WPTR+1
    lda #<RAM_XQ
    sta ZP_XPTR
    lda #>RAM_XQ
    sta ZP_XPTR+1
.ifdef USE_MMC5
    jsr matvec_mmc5_zero_acc
    jsr matvec_mmc5_accum_pass
.else
    jsr matvec_zero_acc
    jsr matvec_qsq_accum_pass
    jsr matvec_qsq_finish_bias
.endif
    ; Switch to Bank A for W1 metadata & rescale -> PRG_HB
    ldx ZP_LAYER
    lda layer_bank_base,x
    jsr mapper_set_prg_bank
.ifdef USE_MMC5
    lda #<(OFF_W1_META + 344)
    sta ZP_MPTR
    lda #>(OFF_W1_META + 344)
    sta ZP_MPTR+1
    jsr matvec_mmc5_finish_corr
.endif
    lda #<OFF_W1_META
    sta ZP_MPTR
    lda #>OFF_W1_META
    sta ZP_MPTR+1
    lda #<(OFF_W1_META + 172)
    sta ZP_PLO
    lda #>(OFF_W1_META + 172)
    sta ZP_PLO+1
    lda #<PRG_HB
    sta ZP_YPTR
    lda #>PRG_HB
    sta ZP_YPTR+1
    lda #11
    sta ZP_OUTQ
    jsr matvec_rescale_rows

    ; --- W3 (172x64): weights in Layer Bank C, metadata in Layer Bank A ---
    ldx ZP_LAYER
    lda layer_bank_base,x
    clc
    adc #2                          ; Bank C
    jsr mapper_set_prg_bank
    lda #172
    sta ZP_NOUT
    lda #64
    sta ZP_NIN
    lda #<OFF_W3_COL
    sta ZP_WPTR
    lda #>OFF_W3_COL
    sta ZP_WPTR+1
    lda #<RAM_XQ
    sta ZP_XPTR
    lda #>RAM_XQ
    sta ZP_XPTR+1
.ifdef USE_MMC5
    jsr matvec_mmc5_zero_acc
    jsr matvec_mmc5_accum_pass
.else
    jsr matvec_zero_acc
    jsr matvec_qsq_accum_pass
    jsr matvec_qsq_finish_bias
.endif
    ldx ZP_LAYER
    lda layer_bank_base,x
    jsr mapper_set_prg_bank
.ifdef USE_MMC5
    lda #<(OFF_W3_META + 344)
    sta ZP_MPTR
    lda #>(OFF_W3_META + 344)
    sta ZP_MPTR+1
    jsr matvec_mmc5_finish_corr
.endif
    lda #<OFF_W3_META
    sta ZP_MPTR
    lda #>OFF_W3_META
    sta ZP_MPTR+1
    lda #<(OFF_W3_META + 172)
    sta ZP_PLO
    lda #>(OFF_W3_META + 172)
    sta ZP_PLO+1
    lda #<PRG_HB2
    sta ZP_YPTR
    lda #>PRG_HB2
    sta ZP_YPTR+1
    lda #11
    sta ZP_OUTQ
    jsr matvec_rescale_rows

    ; --- SwiGLU + Quantize (Bank 19) ---
    inc ZP_PHASE                    ; Phase +3: SwiGLU + W2
    lda #19
    jsr mapper_set_prg_bank
    lda #<PRG_HB
    sta ZP_XPTR
    lda #>PRG_HB
    sta ZP_XPTR+1
    lda #<PRG_HB2
    sta ZP_YPTR
    lda #>PRG_HB2
    sta ZP_YPTR+1
    lda #172
    sta ZP_LEN
    jsr swiglu_q11

    lda #<PRG_HB
    sta ZP_XPTR
    lda #>PRG_HB
    sta ZP_XPTR+1
    lda #<RAM_XQ
    sta ZP_YPTR
    lda #>RAM_XQ
    sta ZP_YPTR+1
    lda #172
    sta ZP_LEN
    lda #11
    sta ZP_OUTQ
    jsr quantize_vec_i16

    ; --- W2 (64x172 split across Bank A [16 cols], Bank B [84 cols], Bank C [72 cols]) ---
    lda #64
    sta ZP_NOUT
.ifdef USE_MMC5
    jsr matvec_mmc5_zero_acc
.else
    jsr matvec_zero_acc
.endif
    ; Part 0: Bank A cols 0..15
    ldx ZP_LAYER
    lda layer_bank_base,x
    jsr mapper_set_prg_bank
    lda #<OFF_W2_PART0
    sta ZP_WPTR
    lda #>OFF_W2_PART0
    sta ZP_WPTR+1
    lda #<RAM_XQ
    sta ZP_XPTR
    lda #>RAM_XQ
    sta ZP_XPTR+1
    lda #16
    sta ZP_NIN
.ifdef USE_MMC5
    jsr matvec_mmc5_accum_pass
.else
    jsr matvec_qsq_accum_pass
.endif

    ; Part 1: Bank B cols 16..99 (84 cols)
    ldx ZP_LAYER
    lda layer_bank_base,x
    clc
    adc #1
    jsr mapper_set_prg_bank
    lda #<OFF_W2_PART1
    sta ZP_WPTR
    lda #>OFF_W2_PART1
    sta ZP_WPTR+1
    lda #<(RAM_XQ + 16)
    sta ZP_XPTR
    lda #>(RAM_XQ + 16)
    sta ZP_XPTR+1
    lda #84
    sta ZP_NIN
.ifdef USE_MMC5
    jsr matvec_mmc5_accum_pass
.else
    jsr matvec_qsq_accum_pass
.endif

    ; Part 2: Bank C cols 100..171 (72 cols)
    ldx ZP_LAYER
    lda layer_bank_base,x
    clc
    adc #2
    jsr mapper_set_prg_bank
    lda #<OFF_W2_PART2
    sta ZP_WPTR
    lda #>OFF_W2_PART2
    sta ZP_WPTR+1
    lda #<(RAM_XQ + 100)
    sta ZP_XPTR
    lda #>(RAM_XQ + 100)
    sta ZP_XPTR+1
    lda #72
    sta ZP_NIN
.ifdef USE_MMC5
    jsr matvec_mmc5_accum_pass
.else
    jsr matvec_qsq_accum_pass
    jsr matvec_qsq_finish_bias
.endif

    ; Switch back to Bank A for W2 correction + rescale -> PRG_WO_OUT
    ldx ZP_LAYER
    lda layer_bank_base,x
    jsr mapper_set_prg_bank
.ifdef USE_MMC5
    lda #<(OFF_W2_META + 128)
    sta ZP_MPTR
    lda #>(OFF_W2_META + 128)
    sta ZP_MPTR+1
    jsr matvec_mmc5_finish_corr
.endif
    lda #<OFF_W2_META
    sta ZP_MPTR
    lda #>OFF_W2_META
    sta ZP_MPTR+1
    lda #<(OFF_W2_META + 64)
    sta ZP_PLO
    lda #>(OFF_W2_META + 64)
    sta ZP_PLO+1
    lda #<PRG_WO_OUT
    sta ZP_YPTR
    lda #>PRG_WO_OUT
    sta ZP_YPTR+1
    lda #11
    sta ZP_OUTQ
    jsr matvec_rescale_rows

    ; Residual add
    lda #<PRG_WO_OUT
    sta ZP_XPTR
    lda #>PRG_WO_OUT
    sta ZP_XPTR+1
    jsr add_to_residual_64

    ; --- T1 Layer Diagnostic Dump Hook ---
    ; Copy RAM_RES_X (128 B) to PRG_DIAG_DUMP ($6F00 in Bank 0) and pulse ZP_DIAG_SIG ($4F)
    lda #<RAM_RES_X
    sta ZP_XPTR
    lda #>RAM_RES_X
    sta ZP_XPTR+1
    lda #<PRG_DIAG_DUMP
    sta ZP_YPTR
    lda #>PRG_DIAG_DUMP
    sta ZP_YPTR+1
    jsr copy_128
    ldx ZP_LAYER
    inx                             ; 1..5 = layer done
    stx ZP_DIAG_SIG

    inc ZP_LAYER
    lda ZP_LAYER
    cmp #5
    beq @final_norm
    jmp @layer_loop

    ; === 3. Final RMSNorm (gain in Layer 4 Bank A = Bank 16) ===
@final_norm:
    lda ZP_SKIP_LOGITS
    beq @do_final_norm
    clc                             ; Prefill-only fast exit: KV cache already populated
    rts
@do_final_norm:
    lda #PHASE_FINAL
    sta ZP_PHASE
    lda #16
    jsr mapper_set_prg_bank
    lda #<OFF_RMS_FINAL_GAIN
    sta ZP_XPTR
    lda #>OFF_RMS_FINAL_GAIN
    sta ZP_XPTR+1
    lda #<PRG_GAIN
    sta ZP_YPTR
    lda #>PRG_GAIN
    sta ZP_YPTR+1
    jsr copy_128

    lda #19
    jsr mapper_set_prg_bank
    lda #<RAM_RES_X
    sta ZP_XPTR
    lda #>RAM_RES_X
    sta ZP_XPTR+1
    lda #<PRG_GAIN
    sta ZP_MPTR
    lda #>PRG_GAIN
    sta ZP_MPTR+1
    lda #<PRG_XB
    sta ZP_YPTR
    lda #>PRG_XB
    sta ZP_YPTR+1
    jsr rmsnorm_quant               ; -> RAM_XQ[0..63], ZP_MX, ZP_EX

    ; === 4. Tied 512x64 Classifier (4 chunks of 128 outputs across Banks 00, 01, 02) ===
    lda #PHASE_LOGITS
    sta ZP_PHASE
.ifdef MODEL_HAS_ACTION_HEAD
    ; A consumer may supply an exact masked classifier for a bounded action job.
    jsr model_try_action_head
    bcc :+
    jmp @cls_done
:
.endif
    lda #0
    sta ZP_LAYER                    ; reuse ZP_LAYER as chunk index c = 0..3
@cls_chunk:
    lda #128
    sta ZP_NOUT
.ifdef USE_MMC5
    jsr matvec_mmc5_zero_acc
.else
    jsr matvec_zero_acc
.endif
    ; Row byte offset within 512-byte column: c * 128 -> lo=(c&1)<<7, hi=c>>1
    lda ZP_LAYER
    lsr a
    sta ZP_T1
    lda #0
    ror a
    sta ZP_T0

    ; Bank 00: cols 0..31, stride 512 ($0200)
    lda #0
    jsr mapper_set_prg_bank
    lda ZP_T0
    sta ZP_WPTR
    lda ZP_T1
    clc
    adc #$80
    sta ZP_WPTR+1
    lda #<RAM_XQ
    sta ZP_XPTR
    lda #>RAM_XQ
    sta ZP_XPTR+1
    lda #32
    sta ZP_NIN
    lda #$00
    sta ZP_B0
    lda #$02
    sta ZP_B1
.ifdef USE_MMC5
    jsr matvec_mmc5_accum_strided
.else
    jsr matvec_qsq_accum_strided
.endif

    ; Bank 01: cols 32..63, stride 512 ($0200)
    lda #1
    jsr mapper_set_prg_bank
    lda ZP_LAYER
    lsr a
    sta ZP_T1
    lda #0
    ror a
    sta ZP_T0
    sta ZP_WPTR
    lda ZP_T1
    clc
    adc #$80
    sta ZP_WPTR+1
    lda #<(RAM_XQ + 32)
    sta ZP_XPTR
    lda #>(RAM_XQ + 32)
    sta ZP_XPTR+1
    lda #32
    sta ZP_NIN
    lda #$00
    sta ZP_B0
    lda #$02
    sta ZP_B1
.ifdef USE_MMC5
    jsr matvec_mmc5_accum_strided
.else
    jsr matvec_qsq_accum_strided
    jsr matvec_qsq_finish_bias
.endif

    ; Bank 02: emb_meta (scales_m at $8000, scales_e at $8200, row_sums at $8400)
    lda #2
    jsr mapper_set_prg_bank
.ifdef USE_MMC5
    ; row_sums offset = $8400 + c * 256 (clobbers ZP_T0/T1)
    lda #$00
    sta ZP_MPTR
    lda #$84
    clc
    adc ZP_LAYER
    sta ZP_MPTR+1
    jsr matvec_mmc5_finish_corr
.endif
    ; Compute row_base = c * 128 -> ZP_T0 (lo), ZP_T1 (hi)
    lda ZP_LAYER
    lsr a
    sta ZP_T1
    lda #0
    ror a
    sta ZP_T0
    ; scales_m = $8000 + row_base, scales_e = $8200 + row_base
    sta ZP_MPTR
    sta ZP_PLO
    lda ZP_T1
    clc
    adc #$80
    sta ZP_MPTR+1
    lda ZP_T1
    clc
    adc #$82
    sta ZP_PLO+1

    ; Output to PRG_LOGITS ($6800) + c * 256!
    lda #$00
    sta ZP_YPTR
    lda #>PRG_LOGITS
    clc
    adc ZP_LAYER
    sta ZP_YPTR+1
    lda #9
    sta ZP_OUTQ
    jsr matvec_rescale_rows

    inc ZP_LAYER
    lda ZP_LAYER
    cmp #4
    beq @cls_done
    jmp @cls_chunk

@cls_done:
    lda #PHASE_SAMPLE
    sta ZP_PHASE
    clc                             ; Carry=0 indicates normal completion (not cancelled)
    rts
