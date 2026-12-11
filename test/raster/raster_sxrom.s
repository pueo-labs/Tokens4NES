; =============================================================================
; Stroke rasterizer bench image, SXROM (MMC1) build. Test glue only: linked
; with cfg/sxrom.cfg by `tokens4nes-cli raster-bench`, never part of a
; cartridge. SXROM has 8 KiB CHR-RAM, so tiles reach the PPU through $2007.
; =============================================================================

.setcpu "6502"
.include "test/raster/stroke_raster_macros.inc"

.segment "NES2HDR"
    .byte "NES", $1A, 32, 0, $12, $08, $00, $00, $90, $07, $00, $00, $00, $00

.segment "FIXED_A"
.scope fixed_a
    .include "test/raster/raster_body.inc"
.endscope

.segment "VECTORS_A"
    .word fixed_a::nmi_handler
    .word fixed_a::reset_handler
    .word fixed_a::irq_handler

.segment "FIXED_B"
.scope fixed_b
    .include "test/raster/raster_body.inc"
.endscope

.segment "VECTORS_B"
    .word fixed_b::nmi_handler
    .word fixed_b::reset_handler
    .word fixed_b::irq_handler
