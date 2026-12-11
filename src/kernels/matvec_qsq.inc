; =============================================================================
; Tokens4NES Optimized Quarter-Squares Matrix-Vector Kernel (100% 6502 Assembly)
; =============================================================================
; Computes exact 24-bit signed dot products:
;   acc[i] = sum_{j=0..nin-1} x_q[j] * (w_col[j, i] - 128)   for i = 0..nout-1
;
; Optimizations (all proved exact in docs/math.md section 3.1):
;   1. Even-symmetry index sharing:
;      w' = w + 128, x' = x ^ $80, m_off = (256 - x') & $FF.
;      (plo/phi),y reads sq_biased[x' + w']; (mlo/mhi),y reads sq_plain[(256-x') + w'].
;      Same Y = w' for all four lookups (eliminates tya/eor #$ff/tay = 6 cyc/MAC).
;   2. Biased unsigned accumulation:
;      sq_biased[k] = floor((k-256)^2/4) + 16384, so diff = x*w + 16384 in [255..32513].
;      Strictly positive! Eliminates signed branch per MAC (bcc + inc acc2,x only ~25%).
;      End-of-matvec subtracts 16384 * nz_cols from acc1/acc2 ONLY (acc0 untouched!).
;   3. Zero-column skipping:
;      If x_q[j] == 0, skips entire column (0 cycles per MAC).
;   4. 2x-unrolled RAM-resident inner loop (RAM_MATVEC_STUB) with self-modified
;      column address (`ldy wcol,x`, 4 cyc) AND self-modified `abs,y` quarter-
;      square table pointers (4-5 cyc vs 5-6 cyc for `(zp),y`, saving 4 cyc/MAC).
;
; Requirements:
;   - QSQ_B_LO, QSQ_B_HI, QSQ_P_LO, QSQ_P_HI must be 256-byte page aligned.
;   - RAM_ACC0 ($0300), RAM_ACC1 ($0400), RAM_ACC2 ($0500) page aligned.
;   - Call `matvec_qsq_init_stub` once at boot before calling `matvec_qsq_run`.
;   - nout must be even and <= 172 (all stories260K dims: 32, 64, 128, 172 are multiples of 4).
;
; Inputs to matvec_qsq_run:
;   ZP_WPTR = address of first column of offset-binary weights (w_col[0, 0])
;   ZP_NIN  = number of input columns in this pass (1..172)
;   ZP_NOUT = number of output rows (even, 2..172)
;   ZP_XPTR = address of int8 input activation slice (e.g. RAM_XQ or RAM_XQ + offset)
;   Note: caller zeroes accumulators via `matvec_zero_acc` before first pass,
;         and calls `matvec_qsq_finish_bias` after final pass (for split-bank w2!).
; =============================================================================

; -----------------------------------------------------------------------------
; matvec_qsq_init_stub: Copy 2x-unrolled inner loop into RAM_MATVEC_STUB ($0790)
; -----------------------------------------------------------------------------
matvec_qsq_init_stub:
    ldx #(qsq_stub_end - qsq_stub_template - 1)
@cp:
    lda qsq_stub_template,x
    sta RAM_MATVEC_STUB,x
    dex
    bpl @cp
    rts

; Template copied to RAM_MATVEC_STUB ($0790)
; Processes 2 outputs per iteration (X = 0, 2, 4, ..., ZP_NOUT-2)
; Total size: 87 bytes (fits cleanly inside $0790-$07FF = 112 bytes!)
; High bytes of QSQ_B_LO/HI and QSQ_P_LO/HI are fixed (page-aligned 512B tables);
; only low bytes (x' and 256-x') are patched once per nonzero column!
qsq_stub_template:
qsq_ld0:
    ldy $FFFF,x
qsq_p0_lo:
    lda QSQ_B_LO,y
    sec
qsq_m0_lo:
    sbc QSQ_P_LO,y
    sta ZP_T0
qsq_p0_hi:
    lda QSQ_B_HI,y
qsq_m0_hi:
    sbc QSQ_P_HI,y
    tay
    lda ZP_T0
    clc
    adc RAM_ACC0,x
    sta RAM_ACC0,x
    tya
    adc RAM_ACC1,x
    sta RAM_ACC1,x
    bcc :+
    inc RAM_ACC2,x
:
    inx
qsq_ld1:
    ldy $FFFF,x
qsq_p1_lo:
    lda QSQ_B_LO,y
    sec
qsq_m1_lo:
    sbc QSQ_P_LO,y
    sta ZP_T0
qsq_p1_hi:
    lda QSQ_B_HI,y
qsq_m1_hi:
    sbc QSQ_P_HI,y
    tay
    lda ZP_T0
    clc
    adc RAM_ACC0,x
    sta RAM_ACC0,x
    tya
    adc RAM_ACC1,x
    sta RAM_ACC1,x
    bcc :+
    inc RAM_ACC2,x
:
    inx
    cpx ZP_NOUT
    bne qsq_stub_template
    rts
qsq_stub_end:

qsq_stub_patch0 = RAM_MATVEC_STUB + (qsq_ld0 - qsq_stub_template) + 1
qsq_stub_patch1 = RAM_MATVEC_STUB + (qsq_ld1 - qsq_stub_template) + 1
qsq_p0_lo_patch = RAM_MATVEC_STUB + (qsq_p0_lo - qsq_stub_template) + 1
qsq_m0_lo_patch = RAM_MATVEC_STUB + (qsq_m0_lo - qsq_stub_template) + 1
qsq_p0_hi_patch = RAM_MATVEC_STUB + (qsq_p0_hi - qsq_stub_template) + 1
qsq_m0_hi_patch = RAM_MATVEC_STUB + (qsq_m0_hi - qsq_stub_template) + 1
qsq_p1_lo_patch = RAM_MATVEC_STUB + (qsq_p1_lo - qsq_stub_template) + 1
qsq_m1_lo_patch = RAM_MATVEC_STUB + (qsq_m1_lo - qsq_stub_template) + 1
qsq_p1_hi_patch = RAM_MATVEC_STUB + (qsq_p1_hi - qsq_stub_template) + 1
qsq_m1_hi_patch = RAM_MATVEC_STUB + (qsq_m1_hi - qsq_stub_template) + 1

; -----------------------------------------------------------------------------
; matvec_zero_acc: Zero 24-bit accumulators for 0..ZP_NOUT-1 and reset ZP_NZCOLS
; -----------------------------------------------------------------------------
matvec_zero_acc:
    lda #0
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
; matvec_qsq_accum_pass:
; Accumulate ZP_NIN columns starting at ZP_WPTR, reading x from (ZP_XPTR),y.
; Supports multi-bank split matrices (e.g., w2 split across 3 banks) by calling
; `matvec_zero_acc` once, then `matvec_qsq_accum_pass` per bank, then
; `matvec_qsq_finish_bias` once at the end!
; Stride between columns is ZP_NOUT (or ZP_COL_STRIDE if different; here stride == ZP_NOUT,
; or use `matvec_qsq_accum_strided` with 16-bit stride in ZP_B0:B1 for 512-row classifier!).
; -----------------------------------------------------------------------------
matvec_qsq_accum_pass:
    lda ZP_NOUT
    sta ZP_B0
    lda #0
    sta ZP_B1
    ; fall through to strided entry

matvec_qsq_accum_strided:
    lda #0
    sta ZP_COL
@col_loop:
    ldy ZP_COL
    lda (ZP_XPTR),y
    beq @skip_col                   ; zero-column skip: 0 cycles/MAC!

    ; Non-zero column: x' = x ^ $80 in [1..255]
    inc ZP_NZCOLS
    eor #$80
    sta ZP_XP

    ; Patch low bytes of absolute,Y quarter-square pointers directly in RAM stub
    ; (high bytes >QSQ_B_LO/HI and >QSQ_P_LO/HI are fixed at stub init!)
    sta qsq_p0_lo_patch
    sta qsq_p0_hi_patch
    sta qsq_p1_lo_patch
    sta qsq_p1_hi_patch

    lda #0
    sec
    sbc ZP_XP                       ; 256 - x' in [1..255]
    sta qsq_m0_lo_patch
    sta qsq_m0_hi_patch
    sta qsq_m1_lo_patch
    sta qsq_m1_hi_patch

    ; Patch column base address into RAM stub (both unrolled slots share same base)
    lda ZP_WPTR
    sta qsq_stub_patch0
    sta qsq_stub_patch1
    lda ZP_WPTR+1
    sta qsq_stub_patch0+1
    sta qsq_stub_patch1+1

    ; Execute 2x-unrolled inner loop over X = 0..ZP_NOUT-1
    ldx #0
    jsr RAM_MATVEC_STUB

@skip_col:
    ; Advance ZP_WPTR by 16-bit column stride ZP_B0:B1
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
; matvec_qsq_finish_bias:
; Subtract 16384 * ZP_NZCOLS from each 24-bit accumulator (acc1 and acc2 only!).
; Result in RAM_ACC0..2 is exact 24-bit signed two's complement dot product.
; -----------------------------------------------------------------------------
matvec_qsq_finish_bias:
    lda ZP_NZCOLS
    beq @done
    ; bias1 = (nz & 3) << 6, bias2 = nz >> 2
    lsr a
    sta ZP_BIAS2
    lda #0
    ror a                           ; bit 7 = old bit 0
    lsr ZP_BIAS2                    ; C = old bit 1, ZP_BIAS2 = nz >> 2
    ror a                           ; bits 7..6 = (nz & 3) << 6
    sta ZP_BIAS1

    ldx ZP_NOUT
@sub_loop:
    dex
    sec
    lda RAM_ACC1,x
    sbc ZP_BIAS1
    sta RAM_ACC1,x
    lda RAM_ACC2,x
    sbc ZP_BIAS2
    sta RAM_ACC2,x
    cpx #0
    bne @sub_loop
@done:
    rts
