; =============================================================================
; Story Vignette (#154): Animated NES Story Vignette (MMC1 SXROM, 512 KiB)
; =============================================================================
.setcpu "6502"
CUSTOM_TILE_ATLAS = 1

.segment "NES2HDR"
    ; Mapper 1 (MMC1 SXROM), 512 KiB PRG (32x16K), 8 KiB CHR-RAM, 32 KiB battery PRG-RAM
    .byte "NES", $1A, 32, 0, $12, $08, 0, 0, $90, $07, 0, 0, 0, 0

.segment "FIXED_A"
.scope bank_a
    .include "examples/story_vignette/vignette.inc"
.endscope
.segment "VECTORS_A"
    .word bank_a::nmi_handler
    .word bank_a::reset_handler
    .word bank_a::irq_handler

.segment "FIXED_B"
.scope bank_b
    .include "examples/story_vignette/vignette.inc"
.endscope
.segment "VECTORS_B"
    .word bank_b::nmi_handler
    .word bank_b::reset_handler
    .word bank_b::irq_handler
