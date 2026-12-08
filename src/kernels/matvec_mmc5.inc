; =============================================================================
; ricohlm MMC5 Hardware-Multiplier Matrix-Vector Kernel (100% 6502 Assembly)
; =============================================================================
; Uses the stock Nintendo MMC5 unsigned 8x8 -> 16-bit multiplier ($5205/$5206)
; with the offset-binary identity (docs/math.md section 3.2):
;
;   sum_j x_j * w_ij = sum_j x'_j * w'_ij - 128 * (sum_j x'_j + sum_j w'_ij) + 16384 * n
;
; Inner loop uses RAM-resident 2x-unrolled stub for 4-cycle `lda wcol,x` loads.
; Multiplier $5205 is written once per column (persists across $5206 writes on MMC5).
; =============================================================================

MMC5_MUL_A   = $5205
MMC5_MUL_B   = $5206

; -----------------------------------------------------------------------------
; matvec_mmc5_init_stub: Copy 2x-unrolled MMC5 inner loop to RAM_MATVEC_STUB
; -----------------------------------------------------------------------------
matvec_mmc5_init_stub:
    ldx #(mmc5_stub_end - mmc5_stub_template - 1)
@cp:
    lda mmc5_stub_template,x
    sta RAM_MATVEC_STUB,x
    dex
    bpl @cp
    rts

mmc5_stub_template:
mmc5_ld0:
    lda $FFFF,x
    sta MMC5_MUL_B
    lda MMC5_MUL_A
    clc
    adc RAM_ACC0,x
    sta RAM_ACC0,x
    lda MMC5_MUL_B
    adc RAM_ACC1,x
    sta RAM_ACC1,x
    bcc :+
    inc RAM_ACC2,x
:
    inx
mmc5_ld1:
    lda $FFFF,x
    sta MMC5_MUL_B
    lda MMC5_MUL_A
    clc
    adc RAM_ACC0,x
    sta RAM_ACC0,x
    lda MMC5_MUL_B
    adc RAM_ACC1,x
    sta RAM_ACC1,x
    bcc :+
    inc RAM_ACC2,x
:
    inx
    cpx ZP_NOUT
    bne mmc5_stub_template
    rts
mmc5_stub_end:

mmc5_stub_patch0 = RAM_MATVEC_STUB + (mmc5_ld0 - mmc5_stub_template) + 1
mmc5_stub_patch1 = RAM_MATVEC_STUB + (mmc5_ld1 - mmc5_stub_template) + 1

; -----------------------------------------------------------------------------
; matvec_mmc5_zero_acc: Zero accumulators + sum_xp + total n_cols counter
; -----------------------------------------------------------------------------
matvec_mmc5_zero_acc:
    lda #0
    sta ZP_SUMXP_LO
    sta ZP_SUMXP_HI
    sta ZP_NZCOLS                   ; tracks total n_in accumulated across passes
    ldx ZP_NOUT
@zloop:
    dex
    sta RAM_ACC0,x
    sta RAM_ACC1,x
    sta RAM_ACC2,x
    cpx #0
    bne @zloop
    rts

; -----------------------------------------------------------------------------
; matvec_mmc5_accum_pass / strided:
; Runs all ZP_NIN columns (no zero-skipping so precomputed ROM row_sums match exact n_in).
; -----------------------------------------------------------------------------
matvec_mmc5_accum_pass:
    lda ZP_NOUT
    sta ZP_B0
    lda #0
    sta ZP_B1

matvec_mmc5_accum_strided:
    lda #0
    sta ZP_COL
@col_loop:
    ldy ZP_COL
    lda (ZP_XPTR),y
    eor #$80                        ; x' = x + 128 in [1..255]
    sta MMC5_MUL_A                  ; write multiplicand ONCE for entire column!

    ; sum_xp += x'
    clc
    adc ZP_SUMXP_LO
    sta ZP_SUMXP_LO
    bcc :+
    inc ZP_SUMXP_HI
:
    inc ZP_NZCOLS

    ; Patch column pointer in RAM stub
    lda ZP_WPTR
    sta mmc5_stub_patch0
    sta mmc5_stub_patch1
    lda ZP_WPTR+1
    sta mmc5_stub_patch0+1
    sta mmc5_stub_patch1+1

    ldx #0
    jsr RAM_MATVEC_STUB

    clc
    lda ZP_WPTR
    adc ZP_B0
    sta ZP_WPTR
    lda ZP_WPTR+1
    adc ZP_B1
    sta ZP_WPTR+1

    inc ZP_COL
    lda ZP_COL
    cmp ZP_NIN
    bne @col_loop
    rts

; -----------------------------------------------------------------------------
; matvec_mmc5_finish_corr:
; Apply offset-binary correction per row i = 0..ZP_NOUT-1:
;   acc[i] = acc[i] - 128 * (sum_xp + row_sum[i]) + 16384 * total_n
; Input: ZP_MPTR points to uint16 row_sums[0..ZP_NOUT-1]
; -----------------------------------------------------------------------------
matvec_mmc5_finish_corr:
    ; Precompute +16384 * total_n in ZP_BIAS1 (byte 1) and ZP_BIAS2 (byte 2)
    lda ZP_NZCOLS
    lsr a
    sta ZP_BIAS2
    lda #0
    ror a
    lsr ZP_BIAS2
    ror a
    sta ZP_BIAS1

    ldx #0
    ldy #0
@row_loop:
    ; S = sum_xp + row_sum[i] (17-bit unsigned: T0=lo, T1=mid, T2=carry)
    lda #0
    sta ZP_T2
    clc
    lda ZP_SUMXP_LO
    adc (ZP_MPTR),y
    sta ZP_T0
    iny
    lda ZP_SUMXP_HI
    adc (ZP_MPTR),y
    sta ZP_T1
    rol ZP_T2
    iny
    bne :+
    inc ZP_MPTR+1
:

    ; Multiply S (T2:T1:T0) by 128 (= (S << 8) >> 1) into B2:B1:B0
    lda ZP_T2
    lsr a                           ; C = T2 bit 0
    lda ZP_T1
    ror a                           ; A = (T2<<7) | (T1>>1), C = T1 bit 0
    sta ZP_B2
    lda ZP_T0
    ror a                           ; A = (T1<<7) | (T0>>1), C = T0 bit 0
    sta ZP_B1
    lda #0
    ror a                           ; A = T0 << 7
    sta ZP_B0

    ; acc[x] = acc[x] - (S << 7) + (total_n << 14)
    sec
    lda RAM_ACC0,x
    sbc ZP_B0
    sta RAM_ACC0,x
    lda RAM_ACC1,x
    sbc ZP_B1
    sta RAM_ACC1,x
    lda RAM_ACC2,x
    sbc ZP_B2
    sta RAM_ACC2,x

    clc
    lda RAM_ACC1,x
    adc ZP_BIAS1
    sta RAM_ACC1,x
    lda RAM_ACC2,x
    adc ZP_BIAS2
    sta RAM_ACC2,x

    inx
    cpx ZP_NOUT
    bne @row_loop
    rts
