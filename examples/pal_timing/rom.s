; =============================================================================
; Authentic PAL 2C07/2A07 Timing, Early OAM DMA & Pitch Proof (#79, SXROM)
; =============================================================================
.setcpu "6502"
.include "pal_cfg.inc"

.segment "NES2HDR"
    ; Byte 12 = REGION_BYTE (0 = NTSC, 1 = PAL)
    .byte "NES", $1A, 32, 0, $12, $08, $00, $00, $90, $07, REGION_BYTE, $00, $00, $00

.segment "BANK00"
    .byte "PAL2C07", 0

.segment "FIXED_A"
.scope fixed_a
    .include "pal_6502.inc"
.endscope
.segment "VECTORS_A"
    .word fixed_a::nmi_handler
    .word fixed_a::reset_handler
    .word fixed_a::irq_handler

.segment "FIXED_B"
.scope fixed_b
    .include "pal_6502.inc"
.endscope
.segment "VECTORS_B"
    .word fixed_b::nmi_handler
    .word fixed_b::reset_handler
    .word fixed_b::irq_handler
