; =============================================================================
; Tokens4NES Dynamic Vector Quantizer & RMSNorm Kernels (100% 6502 Assembly)
; =============================================================================
; Exact bit-for-bit equivalents of:
;   - quantize_vec_i16: signed int16 vector -> int8 [-127, 127] + (ZP_MX, ZP_EX)
;                       using LUT_RECIP128 and LUT_SCALE_M128 (zero division!)
;   - rmsnorm_quant   : signed Q4.11 residual x[0..63] + Q4.11 gain[0..63]
;                       -> quantized int8 RAM_XQ[0..63] + (ZP_MX, ZP_EX)
;                       using LUT_SQ256 and LUT_RSQRT.
;
; Note: Caller ensures Bank 19 (LUTs) is mapped at $8000-$BFFF before calling
;       quantize_vec_i16 or rmsnorm_quant! (Gains are copied into scratch RAM
;       or read before switching to Bank 19.)
; =============================================================================

; -----------------------------------------------------------------------------
; quantize_vec_i16:
; Inputs:
;   ZP_XPTR = pointer to signed int16 input vector (length ZP_LEN, <= 172)
;   ZP_YPTR = pointer to int8 output buffer (e.g. RAM_XQ)
;   ZP_LEN  = number of elements (1..172)
;   ZP_OUTQ = fractional bit count of input vector (11 for Q4.11, 9 for Q6.9)
; Outputs:
;   (ZP_YPTR)[0..ZP_LEN-1] = signed int8 in [-127, 127]
;   ZP_MX, ZP_EX = block-float scale (m_x, e_x)
; -----------------------------------------------------------------------------
quantize_vec_i16:
    ; Pass 1: Find max_abs (uint16) in ZP_BEST_LO:HI
    lda #0
    sta ZP_BEST_LO
    sta ZP_BEST_HI
    sta ZP_IDX
@max_loop:
    jsr load_xptr_i16_idx           ; loads signed int16 at ZP_XPTR[ZP_IDX] -> ZP_A0:A1
    ; abs(ZP_A0:A1)
    lda ZP_A1
    bpl @pos_a
    sec
    lda #0
    sbc ZP_A0
    sta ZP_A0
    lda #0
    sbc ZP_A1
    sta ZP_A1
@pos_a:
    ; if A > BEST, update BEST
    lda ZP_A1
    cmp ZP_BEST_HI
    bcc @max_next
    bne @upd_max
    lda ZP_A0
    cmp ZP_BEST_LO
    bcc @max_next
    beq @max_next
@upd_max:
    lda ZP_A0
    sta ZP_BEST_LO
    lda ZP_A1
    sta ZP_BEST_HI
@max_next:
    inc ZP_IDX
    lda ZP_IDX
    cmp ZP_LEN
    bne @max_loop

    ; Check if max_abs == 0
    lda ZP_BEST_LO
    ora ZP_BEST_HI
    bne @nonzero
    lda #0
    sta ZP_MX
    sta ZP_EX
    ldy ZP_LEN
@z_out:
    dey
    sta (ZP_YPTR),y
    cpy #0
    bne @z_out
    rts

@nonzero:
    ; Normalize BEST (nm) into [128, 255] tracking signed shift sh in ZP_CNT
    lda #0
    sta ZP_CNT                      ; sh = 0
@shr_nm:
    lda ZP_BEST_HI
    beq @chk_shl
    lsr ZP_BEST_HI
    ror ZP_BEST_LO
    inc ZP_CNT
    jmp @shr_nm

@chk_shl:
    lda ZP_BEST_LO
    bmi @nm_ready                   ; >= 128 -> in [128, 255]!
    asl ZP_BEST_LO
    dec ZP_CNT
    jmp @chk_shl

@nm_ready:
    ; idx = nm - 128 in [0..127]
    lda ZP_BEST_LO
    and #$7F
    tax
    lda LUT_RECIP128,x
    sta ZP_CNT2                     ; save recip in ZP_CNT2
    lda LUT_SCALE_M128,x
    sta ZP_MX

    ; e_x = q_bits + 7 - sh
    lda ZP_OUTQ
    clc
    adc #7
    sec
    sbc ZP_CNT
    sta ZP_EX

    ; Pass 2: For each element i:
    ;   vn = rshift_round_signed(v, sh)
    ;   qv = clamp(rshift_round_signed(vn * recip, 8), -127, 127)
    lda #0
    sta ZP_IDX
@q_loop:
    jsr load_xptr_i16_idx           ; ZP_A0:A1 = v
    lda ZP_A1
    sta ZP_SIGN
    bpl @v_pos
    sec
    lda #0
    sbc ZP_A0
    sta ZP_R0
    lda #0
    sbc ZP_A1
    sta ZP_R1
    jmp @v_mag_ok
@v_pos:
    lda ZP_A0
    sta ZP_R0
    lda ZP_A1
    sta ZP_R1
@v_mag_ok:
    lda #0
    sta ZP_R2
    sta ZP_R3

    ; Shift |v| by sh (ZP_CNT) with round-to-nearest half-up
    lda ZP_CNT
    beq @vn_done
    bmi @vn_lsh
    cmp #5
    bcc @vn_rsh
    cmp #9
    bcs @vn_rsh
    ; sh = 5..8: (|v| << (8 - sh)) >> 8 plus bit 7 of the low byte
    eor #$FF
    clc
    adc #9
    tax                             ; X = 8 - sh in 0..3
    lda #0
    cpx #0
    beq @vn_take
@vn_up_lp:
    asl ZP_R0
    rol ZP_R1
    rol a
    dex
    bne @vn_up_lp
@vn_take:
    tax
    asl ZP_R0                       ; C = round bit
    lda ZP_R1
    adc #0
    sta ZP_R0
    txa
    adc #0
    sta ZP_R1
    jmp @vn_done
@vn_rsh:
    tax
    clc
@vn_rsh_lp:
    lsr ZP_R1
    ror ZP_R0
    dex
    bne @vn_rsh_lp
    bcc @vn_done
    inc ZP_R0
    bne @vn_done
    inc ZP_R1
    jmp @vn_done
@vn_lsh:
    eor #$FF
    clc
    adc #1
    tax
@vn_lsh_lp:
    asl ZP_R0
    rol ZP_R1
    dex
    bne @vn_lsh_lp

@vn_done:
    ; Now ZP_R0:R1 is |vn| (<= 256). Multiply by recip (ZP_CNT2).
    lda ZP_R1
    bne @vn_wide
    ldy ZP_R0
    lda ZP_CNT2
    jsr mul8x8_u                    ; ZP_R0:R1 = |vn| * recip (|vn| < 256)
    jmp @vn_scaled
@vn_wide:
    lda ZP_R0
    sta ZP_A0
    lda ZP_R1
    sta ZP_A1
    lda #0
    sta ZP_A2
    lda ZP_CNT2
    jsr mul24x8_u                   ; ZP_R0..R3 = |vn| * recip
@vn_scaled:

    ; Divide by 256 with half-up rounding: (R0 >= 128 ? R1+1 : R1)
    lda ZP_R0
    asl a                           ; C = bit 7 of R0 (i.e. >= 128)
    lda ZP_R1
    adc #0
    bcs @clamp_127                  ; overflowed 255
    cmp #127
    bcc @mag_ok
@clamp_127:
    lda #127
@mag_ok:
    bit ZP_SIGN
    bpl @store_q
    eor #$FF
    clc
    adc #1
@store_q:
    ldy ZP_IDX
    sta (ZP_YPTR),y

    inc ZP_IDX
    lda ZP_IDX
    cmp ZP_LEN
    beq :+
    jmp @q_loop
:
    rts

; Helper: load signed int16 at ZP_XPTR[ZP_IDX] into ZP_A0:A1 (supports ZP_IDX up to 171!)
load_xptr_i16_idx:
    lda ZP_IDX
    asl a
    tay
    bcs @hi_pg
    lda (ZP_XPTR),y
    sta ZP_A0
    iny
    lda (ZP_XPTR),y
    sta ZP_A1
    rts
@hi_pg:
    inc ZP_XPTR+1
    lda (ZP_XPTR),y
    sta ZP_A0
    iny
    lda (ZP_XPTR),y
    sta ZP_A1
    dec ZP_XPTR+1
    rts

; -----------------------------------------------------------------------------
; rmsnorm_quant:
; Exact 6502 RMSNorm over 64-element Q4.11 residual x[0..63] with Q4.11 gains.
; Inputs:
;   ZP_XPTR = pointer to x_q11[0..63] (128 bytes, e.g. RAM_RES_X)
;   ZP_MPTR = pointer to gain_q11[0..63] (128 bytes, in RAM scratch buffer)
;   ZP_YPTR = pointer to temp 128-byte int16 buffer (y_q11, e.g. PRG-RAM xb)
;   Bank 19 (LUTs) MUST be mapped at $8000-$BFFF.
; Outputs:
;   RAM_XQ[0..63] = quantized int8 normalized activation
;   ZP_MX, ZP_EX  = block-float scale
; -----------------------------------------------------------------------------
rmsnorm_quant:
    ; 1. Find max_abs of x_q11[0..63]
    lda #0
    sta ZP_BEST_LO
    sta ZP_BEST_HI
    sta ZP_IDX
@rmax_lp:
    jsr load_xptr_i16_idx
    lda ZP_A1
    bpl @rpos
    sec
    lda #0
    sbc ZP_A0
    sta ZP_A0
    lda #0
    sbc ZP_A1
    sta ZP_A1
@rpos:
    lda ZP_A1
    cmp ZP_BEST_HI
    bcc @rmax_nx
    bne @rupd
    lda ZP_A0
    cmp ZP_BEST_LO
    bcc @rmax_nx
    beq @rmax_nx
@rupd:
    lda ZP_A0
    sta ZP_BEST_LO
    lda ZP_A1
    sta ZP_BEST_HI
@rmax_nx:
    inc ZP_IDX
    lda ZP_IDX
    cmp #64
    bne @rmax_lp

    lda ZP_BEST_LO
    ora ZP_BEST_HI
    bne @r_nonzero
    lda #0
    sta ZP_MX
    sta ZP_EX
    ldx #63
@rz_lp:
    sta RAM_XQ,x
    dex
    bpl @rz_lp
    rts

@r_nonzero:
    ; Compute sh_u (signed in ZP_CNT) so max |u| in [64, 127] (sh_u >= -8)
    lda #0
    sta ZP_CNT
@rsh_r:
    lda ZP_BEST_HI
    bne @do_rsh_r
    lda ZP_BEST_LO
    cmp #128
    bcc @chk_rsh_l
@do_rsh_r:
    lsr ZP_BEST_HI
    ror ZP_BEST_LO
    inc ZP_CNT
    jmp @rsh_r
@chk_rsh_l:
    lda ZP_BEST_LO
    cmp #64
    bcs @shu_ready
    lda ZP_CNT
    cmp #$F8                        ; -8
    beq @shu_ready
    asl ZP_BEST_LO
    dec ZP_CNT
    jmp @chk_rsh_l

@shu_ready:
    ; 2. Compute u[0..63] (temporarily stored in RAM_XQ[0..63]) and 24-bit ss in ZP_B0..B2
    lda #0
    sta ZP_B0
    sta ZP_B1
    sta ZP_B2
    sta ZP_IDX
@u_loop:
    jsr load_xptr_i16_idx
    lda ZP_A1
    sta ZP_SIGN
    bpl @u_pos
    sec
    lda #0
    sbc ZP_A0
    sta ZP_R0
    lda #0
    sbc ZP_A1
    sta ZP_R1
    jmp @u_mag
@u_pos:
    lda ZP_A0
    sta ZP_R0
    lda ZP_A1
    sta ZP_R1
@u_mag:
    lda ZP_CNT
    beq @u_clmp
    bmi @u_lsh
    tax
    clc
@u_rsh_lp:
    lsr ZP_R1
    ror ZP_R0
    dex
    bne @u_rsh_lp
    bcc @u_clmp
    inc ZP_R0
    bne @u_clmp
    inc ZP_R1
    jmp @u_clmp
@u_lsh:
    eor #$FF
    clc
    adc #1
    tax
@u_lsh_lp:
    asl ZP_R0
    rol ZP_R1
    dex
    bne @u_lsh_lp
@u_clmp:
    lda ZP_R1
    bne @u_set127
    lda ZP_R0
    cmp #127
    bcc @u_mag_ok
@u_set127:
    lda #127
@u_mag_ok:
    ; A = |u[i]| in [0..127]; accumulate sq256[|u|] into 24-bit ss (ZP_B0..B2)
    tax
    clc
    lda ZP_B0
    adc LUT_SQ256_LO,x
    sta ZP_B0
    lda ZP_B1
    adc LUT_SQ256_HI,x
    sta ZP_B1
    bcc :+
    inc ZP_B2
:
    ; Apply sign and store u[i] into RAM_XQ[ZP_IDX]
    txa
    bit ZP_SIGN
    bpl @u_st
    eor #$FF
    clc
    adc #1
@u_st:
    ldx ZP_IDX
    sta RAM_XQ,x
    inc ZP_IDX
    lda ZP_IDX
    cmp #64
    beq :+
    jmp @u_loop
:

    ; Check ss == 0
    lda ZP_B0
    ora ZP_B1
    ora ZP_B2
    bne @ss_nz
    lda #0
    sta ZP_MX
    sta ZP_EX
    rts

@ss_nz:
    ; 3. Normalize ss (ZP_B0..B2) by even shift 2*k into M in [256..1023]
    lda #0
    sta ZP_CNT                      ; k = 0
@k_shr:
    lda ZP_B2
    bne @do_k_shr
    lda ZP_B1
    cmp #4                          ; >= 1024?
    bcc @k_shl
@do_k_shr:
    lsr ZP_B2
    ror ZP_B1
    ror ZP_B0
    lsr ZP_B2
    ror ZP_B1
    ror ZP_B0
    inc ZP_CNT
    jmp @k_shr
@k_shl:
    lda ZP_B1
    bne @k_ready                    ; >= 256 -> in [256..1023]!
    asl ZP_B0
    rol ZP_B1
    asl ZP_B0
    rol ZP_B1
    dec ZP_CNT
    jmp @k_shl

@k_ready:
    ; Lookup r = rsqrt[M - 256] (M = ZP_B1:B0 in [256..1023], offset = (B1-1)*256 + B0)
    lda ZP_B1
    sec
    sbc #1                          ; page offset 0, 1, or 2
    clc
    adc #>LUT_RSQRT_LO
    sta ZP_PLO+1
    lda ZP_B0
    sta ZP_PLO
    ldy #0
    lda (ZP_PLO),y
    sta ZP_BEST_LO                  ; r_lo

    lda ZP_B1
    sec
    sbc #1
    clc
    adc #>LUT_RSQRT_HI
    sta ZP_PLO+1
    lda (ZP_PLO),y
    sta ZP_BEST_HI                  ; r_hi

    ; 4. For each i = 0..63:
    ;    norm_q11 = rshift_round_signed(u[i] * r, k + 1)
    ;    y_q11[i] = clamp_i16(rshift_round_signed(norm_q11 * gain_q11[i], 11))
    lda #0
    sta ZP_IDX
@y_loop:
    ldx ZP_IDX
    lda RAM_XQ,x
    sta ZP_SIGN
    bpl @ui_pos
    eor #$FF
    clc
    adc #1
@ui_pos:
    ; |u[i]| (uint8) * r (uint16 in ZP_BEST_LO:HI) -> 24-bit unsigned in ZP_R0..R3
    ldy ZP_BEST_LO
    sty ZP_A0
    ldy ZP_BEST_HI
    sty ZP_A1
    ldy #0
    sty ZP_A2
    jsr mul24x8_u

    ; Shift by k + 1 -> signed int16 norm_q11 in ZP_R0:R1
    lda ZP_CNT
    clc
    adc #1
    sta ZP_SHIFT
    jsr rshift32_round_u_to_i16     ; ZP_R0:R1 = norm_q11

    ; Multiply norm_q11 (ZP_A0:A1) * gain_q11[i] (ZP_B0:B1) -> signed 32-bit ZP_R0..R3
    lda ZP_R0
    sta ZP_A0
    lda ZP_R1
    sta ZP_A1
    lda ZP_IDX
    asl a
    tay
    lda (ZP_MPTR),y
    sta ZP_B0
    iny
    lda (ZP_MPTR),y
    sta ZP_B1
    jsr mul16x16_s

    ; Shift right by 11 with half-up round + clamp int16
    lda #11
    sta ZP_SHIFT
    jsr rshift32_round_s_to_i16
    bcc :+
    inc ZP_OSAT_LO
    bne :+
    inc ZP_OSAT_HI
:
    ; Store y_q11[i] into (ZP_YPTR)
    lda ZP_IDX
    asl a
    tay
    lda ZP_R0
    sta (ZP_YPTR),y
    iny
    lda ZP_R1
    sta (ZP_YPTR),y

    inc ZP_IDX
    lda ZP_IDX
    cmp #64
    beq :+
    jmp @y_loop
:

    ; 5. Quantize y_q11[0..63] (at ZP_YPTR) -> RAM_XQ[0..63] + (ZP_MX, ZP_EX)
    lda ZP_YPTR
    sta ZP_XPTR
    lda ZP_YPTR+1
    sta ZP_XPTR+1
    lda #<RAM_XQ
    sta ZP_YPTR
    lda #>RAM_XQ
    sta ZP_YPTR+1
    lda #64
    sta ZP_LEN
    lda #11
    sta ZP_OUTQ
    jmp quantize_vec_i16
