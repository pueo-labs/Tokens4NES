; =============================================================================
; NES Chat Int8 Tool-Intent Classifier Cartridge Harness (#138, SXROM MMC1)
; =============================================================================
.setcpu "6502"

.segment "NES2HDR"
    .byte "NES", $1A, 32, 0, $12, $08, $00, $00, $90, $07, $00, $00, $00, $00

.segment "BANK00"
    .include "intent_tables.inc"

.segment "FIXED_A"
.scope fixed_a
    .include "intent_6502.inc"
.endscope
.segment "VECTORS_A"
    .word fixed_a::nmi_handler
    .word fixed_a::reset_handler
    .word fixed_a::irq_handler

.segment "FIXED_B"
.scope fixed_b
    .include "intent_6502.inc"
.endscope
.segment "VECTORS_B"
    .word fixed_b::nmi_handler
    .word fixed_b::reset_handler
    .word fixed_b::irq_handler
