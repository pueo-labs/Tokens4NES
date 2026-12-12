; =============================================================================
; Tokens4NES One-Line Runtime Bundle Include (Issue #12)
; =============================================================================
; Include this file inside your FIXED bank scope after your game code to link
; the complete stock 6502 transformer runtime (TOKENS4NES_ABI_VER = $01).
; Set USE_MMC5 before including to target MMC5 (EWROM); omit for SXROM (MMC1).
; =============================================================================

.ifdef USE_MMC5
    .include "src/mapper_mmc5.inc"
.else
    .include "src/mapper_sxrom.inc"
.endif

.include "src/kernels/crc16.inc"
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
.include "src/kernels/sampler.inc"
.include "src/kernels/tokenizer.inc"
.include "src/apu_sram.inc"
.include "src/model/forward.inc"
.include "src/runtime/tokens4nes_rt.inc"

.ifndef USE_MMC5
.align 256
QSQ_B_LO: .incbin "tables/lut_qsq_biased_lo.bin"
QSQ_B_HI: .incbin "tables/lut_qsq_biased_hi.bin"
QSQ_P_LO: .incbin "tables/lut_qsq_plain_lo.bin"
QSQ_P_HI: .incbin "tables/lut_qsq_plain_hi.bin"
.endif

; Shared integer math follows the page-aligned tables so that it fills the
; alignment gap's far side instead of pushing the tables to the next page.
.include "src/kernels/math_util.inc"
