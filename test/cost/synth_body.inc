; =============================================================================
; Synthetic-geometry cost harness: fixed-bank body (test glue, never in a ROM)
; =============================================================================
; Runs ONE job from a descriptor that the host writes into PRG-RAM bank 0, using
; the unmodified cartridge kernels from src/kernels/. The host patches weight
; banks into the linked image, runs it in the Rust NES emulator with the routine
; profiler attached, and reads results back from PRG-RAM. Kernel cycles come from
; the profiler's per-call samples, exactly as in `tokens4nes-cli profile`.
;
; Job kinds (SY_KIND):
;   1 = matvec: zero, one accumulate pass per weight bank, finish, rescale
;   2 = softmax_u8         (Bank 19 mapped)
;   3 = quantize_vec_i16   (Bank 19 mapped)
;   4 = swiglu_q11         (Bank 19 mapped)
;   5 = rope_inplace       (Bank 19 mapped)
; When the job ends the glue writes $A5 to SY_DONE and $FF to ZP_DIAG_SIG,
; which stops the emulator. NMI stays disabled for the whole run.
; =============================================================================

.include "src/zp_defs.inc"
.include "src/nes_hw.inc"
.include "tables/table_defs.inc"

.ifdef USE_MMC5
    .include "src/mapper_mmc5.inc"
.else
    .include "src/mapper_sxrom.inc"
.endif

.include "src/kernels/math_util.inc"
.ifdef USE_MMC5
    .include "src/kernels/matvec_mmc5.inc"
.else
    .include "src/kernels/matvec_qsq.inc"
.endif
.include "src/kernels/rescale.inc"
.include "src/kernels/rmsnorm.inc"
.include "src/kernels/rope.inc"
.include "src/kernels/softmax.inc"
.include "src/kernels/silu.inc"

; Job descriptor and buffers in PRG-RAM bank 0 (layout mirrored in synth_geometry.rs)
SY_KIND   = $6000
SY_ROWS   = $6001
SY_NPASS  = $6002
SY_MX     = $6003
SY_EX     = $6004
SY_OUTQ   = $6005
SY_LEN    = $6006
SY_POS    = $6007
SY_PBANK  = $6010                   ; 8 B: weight bank per pass
SY_PCOLS  = $6018                   ; 8 B: columns per pass
SY_PXOFF  = $6020                   ; 8 B: first column of each pass
SY_X      = $6100                   ; int8 activations (matvec)
SY_IN     = $6200                   ; int16 input vector
SY_IN2    = $6400                   ; second int16 input (swiglu hb2)
SY_SM     = $6600                   ; per-row scale mantissas
SY_SE     = $6700                   ; per-row scale exponents
SY_OUT    = $6800                   ; outputs
SY_OUT2   = $6A00                   ; (m_x, e_x) from quantize
SY_ACC0   = $6B00                   ; accumulator copies after the op
SY_ACC1   = $6C00
SY_ACC2   = $6D00
SY_DONE   = $6FFF

SYZ_PASS  = $E0                     ; harness-only zero page (unused by kernels)

irq_handler:
nmi_handler:
    rti

reset_handler:
    sei
    cld
    ldx #$FF
    txs
    inx
    stx PPUCTRL                     ; NMI off
    stx PPUMASK
    jsr mapper_init
.ifdef USE_MMC5
    jsr matvec_mmc5_init_stub
.else
    jsr matvec_qsq_init_stub
.endif
    lda #0
    sta ZP_PHASE
    sta ZP_OSAT_LO
    sta ZP_OSAT_HI
    sta ZP_SAT_LO
    sta ZP_SAT_HI
    lda SY_KIND
    cmp #1
    bne :+
    jsr sy_matvec
    jmp sy_done
:   pha
    lda #19
    jsr mapper_set_prg_bank         ; LUT bank for every other kernel
    pla
    cmp #2
    bne :+
    jsr sy_softmax
    jmp sy_done
:   cmp #3
    bne :+
    jsr sy_quantize
    jmp sy_done
:   cmp #4
    bne :+
    jsr sy_swiglu
    jmp sy_done
:   cmp #5
    bne sy_done
    jsr sy_rope

sy_done:
    lda ZP_OSAT_LO
    sta SY_OUT2+2
    lda ZP_OSAT_HI
    sta SY_OUT2+3
    lda #$A5
    sta SY_DONE
    lda #$FF
    sta ZP_DIAG_SIG
@hang:
    jmp @hang

; -----------------------------------------------------------------------------
; Matvec in the same call sequence as run_matvec_single, with one accumulate
; pass per 16 KiB weight bank (the stock W2 split works the same way).
; -----------------------------------------------------------------------------
sy_matvec:
    lda SY_ROWS
    sta ZP_NOUT
.ifdef USE_MMC5
    jsr matvec_mmc5_zero_acc
.else
    jsr matvec_zero_acc
.endif
    lda #0
    sta SYZ_PASS
@pass:
    ldx SYZ_PASS
    lda SY_PBANK,x
    jsr mapper_set_prg_bank
    ldx SYZ_PASS
    lda SY_PCOLS,x
    sta ZP_NIN
    lda SY_PXOFF,x
    clc
    adc #<SY_X
    sta ZP_XPTR
    lda #>SY_X
    adc #0
    sta ZP_XPTR+1
    lda #$00
    sta ZP_WPTR
    lda #$80
    sta ZP_WPTR+1
.ifdef USE_MMC5
    jsr matvec_mmc5_accum_pass
.else
    jsr matvec_qsq_accum_pass
.endif
    inc SYZ_PASS
    lda SYZ_PASS
    cmp SY_NPASS
    bne @pass
.ifdef USE_MMC5
    jsr matvec_mmc5_finish_corr
.else
    jsr matvec_qsq_finish_bias
.endif
    lda SY_MX
    sta ZP_MX
    lda SY_EX
    sta ZP_EX
    lda SY_OUTQ
    sta ZP_OUTQ
    lda #<SY_SM
    sta ZP_MPTR
    lda #>SY_SM
    sta ZP_MPTR+1
    lda #<SY_SE
    sta ZP_PLO
    lda #>SY_SE
    sta ZP_PLO+1
    lda #<SY_OUT
    sta ZP_YPTR
    lda #>SY_OUT
    sta ZP_YPTR+1
    jsr matvec_rescale_rows
    ldx #0
@cp:
    lda RAM_ACC0,x
    sta SY_ACC0,x
    lda RAM_ACC1,x
    sta SY_ACC1,x
    lda RAM_ACC2,x
    sta SY_ACC2,x
    inx
    cpx ZP_NOUT
    bne @cp
    rts

sy_set_in_out:
    lda #<SY_IN
    sta ZP_XPTR
    lda #>SY_IN
    sta ZP_XPTR+1
    lda #<SY_OUT
    sta ZP_YPTR
    lda #>SY_OUT
    sta ZP_YPTR+1
    lda SY_LEN
    sta ZP_LEN
    rts

sy_softmax:
    jsr sy_set_in_out
    jmp softmax_u8

sy_quantize:
    jsr sy_set_in_out
    lda SY_OUTQ
    sta ZP_OUTQ
    jsr quantize_vec_i16
    lda ZP_MX
    sta SY_OUT2
    lda ZP_EX
    sta SY_OUT2+1
    rts

sy_swiglu:
    jsr sy_set_in_out
    lda #<SY_IN2
    sta ZP_YPTR
    lda #>SY_IN2
    sta ZP_YPTR+1
    jmp swiglu_q11

sy_rope:
    jsr sy_set_in_out
    lda SY_POS
    sta ZP_POS
    jmp rope_inplace

.ifndef USE_MMC5
.align 256
QSQ_B_LO: .incbin "tables/lut_qsq_biased_lo.bin"
QSQ_B_HI: .incbin "tables/lut_qsq_biased_hi.bin"
QSQ_P_LO: .incbin "tables/lut_qsq_plain_lo.bin"
QSQ_P_HI: .incbin "tables/lut_qsq_plain_hi.bin"
.endif
