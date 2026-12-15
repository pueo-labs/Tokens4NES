; =============================================================================
; Attention-Sink + KV-Ring Multi-Wrap Cartridge Harness (#108, SXROM MMC1)
; =============================================================================
.setcpu "6502"
.include "ring_cfg.inc"

.segment "NES2HDR"
    .byte "NES", $1A, 32, 0, $12, $08, $00, $00, $90, $07, $00, $00, $00, $00

.segment "BANK00"
    .byte "KVRING84", 0

.segment "FIXED_A"
.scope fixed_a
    .include "ring_6502.inc"
.endscope
.segment "VECTORS_A"
    .word fixed_a::nmi_handler
    .word fixed_a::reset_handler
    .word fixed_a::irq_handler

.segment "FIXED_B"
.scope fixed_b
    .include "ring_6502.inc"
.endscope
.segment "VECTORS_B"
    .word fixed_b::nmi_handler
    .word fixed_b::reset_handler
    .word fixed_b::irq_handler
