; =============================================================================
; Scene Composer Linked Example - SXROM (Mapper 1, MMC1) Pure 6502 Assembly
; =============================================================================
; Links the emitted scene.inc (SCENE_TILE_BASE, SCENE_TILE_COUNT, scene_pal,
; scene_chr, scene_nam, scene_atr) and renders the scene on stock NES hardware.
; =============================================================================
.setcpu "6502"

.segment "NES2HDR"
    .byte "NES", $1A, 32, 0, $12, $08, $00, $00, $90, $07, $00, $00, $00, $00

.segment "BANK00"
    .include "scene.inc"

.segment "FIXED_A"
.scope fixed_a
    .include "viewer.inc"
.endscope
.segment "VECTORS_A"
    .word fixed_a::nmi_handler
    .word fixed_a::reset_handler
    .word fixed_a::irq_handler

.segment "FIXED_B"
.scope fixed_b
    .include "viewer.inc"
.endscope
.segment "VECTORS_B"
    .word fixed_b::nmi_handler
    .word fixed_b::reset_handler
    .word fixed_b::irq_handler
