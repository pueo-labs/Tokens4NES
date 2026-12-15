; =============================================================================
; The Bell Below - Text-Input Mystery RPG Prototype (MMC1 SXROM, #140)
; =============================================================================
.setcpu "6502"

.segment "NES2HDR"
    .byte "NES", $1A, 32, 0, $12, $08, 0, 0, $90, $07, 0, 0, 0, 0

.segment "FIXED_A"
.scope bank_a
    .include "examples/bell_below/bell.inc"
.endscope
.delmacro at
.delmacro label_at
.segment "VECTORS_A"
    .word bank_a::irq, bank_a::reset, bank_a::irq

.segment "FIXED_B"
.scope bank_b
    .include "examples/bell_below/bell.inc"
.endscope
.segment "VECTORS_B"
    .word bank_b::irq, bank_b::reset, bank_b::irq
