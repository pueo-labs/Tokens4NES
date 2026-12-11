; =============================================================================
; Tokens4NES MMC5 Hardware-Multiplier Matrix-Vector Kernel (100% 6502 Assembly)
; =============================================================================
; Uses the stock Nintendo MMC5 unsigned 8x8 -> 16-bit multiplier ($5205/$5206)
; with the exact sign-split zero-skipping identity (docs/math.md section 3.2):
;
;   sum_j x_j * (w'_ij - 128)
;     = sum_{x_j > 0} x_j * w'_ij - sum_{x_j < 0} |x_j| * w'_ij - 128 * sum_j x_j
;
; Advantages over unsigned offset-binary accumulation:
;   1. Exact zero-column skipping: x_j == 0 takes 0 cycles/MAC (major win on SwiGLU).
;   2. Row-sum-free scalar correction: -128 * sum_j x_j is a SINGLE 24-bit scalar
;      shared across all rows (no per-row ROM row_sums reads or 17-bit shifts).
;   3. RAM-resident 2x-unrolled add stub ($0790) and sub stub ($05B0) both use
;      4-cycle `lda wcol,x` loads and write $5205 ONCE per nonzero column.
; =============================================================================

MMC5_MUL_A   = $5205
MMC5_MUL_B   = $5206

; -----------------------------------------------------------------------------
; matvec_mmc5_init_stub: Copy 2x-unrolled add & sub stubs into internal RAM
; -----------------------------------------------------------------------------
matvec_mmc5_init_stub:
    ldx #(mmc5_add_end - mmc5_add_template - 1)
@cp_add:
    lda mmc5_add_template,x
    sta RAM_MATVEC_STUB,x
    dex
    bpl @cp_add

    ldx #(mmc5_sub_end - mmc5_sub_template - 1)
@cp_sub:
    lda mmc5_sub_template,x
    sta RAM_MMC5_SUB_STUB,x
    dex
    bpl @cp_sub
    rts

; Positive-column 2x-unrolled stub (67 bytes in RAM_MATVEC_STUB $0790-$07D2)
mmc5_add_template:
mmc5_add_ld0:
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
mmc5_add_ld1:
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
    bne mmc5_add_template
    rts
mmc5_add_end:

; Negative-column 2x-unrolled stub (67 bytes in RAM_MMC5_SUB_STUB $05B0-$05F2)
mmc5_sub_template:
mmc5_sub_ld0:
    lda $FFFF,x
    sta MMC5_MUL_B
    sec
    lda RAM_ACC0,x
    sbc MMC5_MUL_A
    sta RAM_ACC0,x
    lda RAM_ACC1,x
    sbc MMC5_MUL_B
    sta RAM_ACC1,x
    bcs :+
    dec RAM_ACC2,x
:
    inx
mmc5_sub_ld1:
    lda $FFFF,x
    sta MMC5_MUL_B
    sec
    lda RAM_ACC0,x
    sbc MMC5_MUL_A
    sta RAM_ACC0,x
    lda RAM_ACC1,x
    sbc MMC5_MUL_B
    sta RAM_ACC1,x
    bcs :+
    dec RAM_ACC2,x
:
    inx
    cpx ZP_NOUT
    bne mmc5_sub_template
    rts
mmc5_sub_end:

mmc5_add_patch0 = RAM_MATVEC_STUB   + (mmc5_add_ld0 - mmc5_add_template) + 1
mmc5_add_patch1 = RAM_MATVEC_STUB   + (mmc5_add_ld1 - mmc5_add_template) + 1
mmc5_sub_patch0 = RAM_MMC5_SUB_STUB + (mmc5_sub_ld0 - mmc5_sub_template) + 1
mmc5_sub_patch1 = RAM_MMC5_SUB_STUB + (mmc5_sub_ld1 - mmc5_sub_template) + 1

; -----------------------------------------------------------------------------
; matvec_mmc5_zero_acc: Zero 24-bit accumulators and signed 16-bit sum_x
; -----------------------------------------------------------------------------
matvec_mmc5_zero_acc:
    lda #0
    sta ZP_SUMXP_LO
    sta ZP_SUMXP_HI
    sta ZP_NZCOLS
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
; Skips x_j == 0 completely; dispatches positive columns to add stub and
; negative columns to sub stub while tracking exact signed 16-bit sum_j x_j.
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
    beq @skip_col                   ; exact zero-column skip: 0 cycles/MAC!
    bmi @neg_col

    ; Positive column: x_j in [1..127]
    sta MMC5_MUL_A                  ; write multiplicand ONCE for entire column
    clc
    adc ZP_SUMXP_LO
    sta ZP_SUMXP_LO
    bcc :+
    inc ZP_SUMXP_HI
:
    lda ZP_WPTR
    sta mmc5_add_patch0
    sta mmc5_add_patch1
    lda ZP_WPTR+1
    sta mmc5_add_patch0+1
    sta mmc5_add_patch1+1
    ldx #0
    jsr RAM_MATVEC_STUB
    jmp @skip_col

@neg_col:
    ; Negative column: x_j in [-127..-1] (two's complement $81..$FF)
    pha
    clc
    adc ZP_SUMXP_LO
    sta ZP_SUMXP_LO
    bcs :+
    dec ZP_SUMXP_HI                 ; sign-extension byte $FF borrows when C=0
:
    pla
    eor #$FF
    clc
    adc #1                          ; |x_j| = -x_j in [1..128]
    sta MMC5_MUL_A

    lda ZP_WPTR
    sta mmc5_sub_patch0
    sta mmc5_sub_patch1
    lda ZP_WPTR+1
    sta mmc5_sub_patch0+1
    sta mmc5_sub_patch1+1
    ldx #0
    jsr RAM_MMC5_SUB_STUB

@skip_col:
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
; Subtract signed 24-bit scalar (128 * sum_x) from every accumulator row.
; Requires no ROM row_sums table and no bank switch!
; -----------------------------------------------------------------------------
matvec_mmc5_finish_corr:
    lda ZP_SUMXP_HI
    ora ZP_SUMXP_LO
    beq @done

    ; Signed 24-bit bias = (sum_x << 7) = arithmetic_right_shift_1(sum_x << 8)
    lda ZP_SUMXP_HI
    cmp #$80                        ; C = sign bit of sum_x
    ror a                           ; ZP_B2 = (sign<<7) | (hi>>1), C = hi bit 0
    sta ZP_B2
    lda ZP_SUMXP_LO
    ror a                           ; ZP_B1 = (hi_bit0<<7) | (lo>>1), C = lo bit 0
    sta ZP_B1
    lda #0
    ror a                           ; ZP_B0 = lo_bit0 << 7
    sta ZP_B0

    ldx ZP_NOUT
@row_loop:
    dex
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
    cpx #0
    bne @row_loop
@done:
    rts
