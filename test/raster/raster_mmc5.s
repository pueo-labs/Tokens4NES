; =============================================================================
; Stroke rasterizer bench image, EWROM (MMC5) build. Test glue only: linked
; with cfg/mmc5.cfg by `tokens4nes-cli raster-bench`, never part of a
; cartridge. This repository's EWROM configuration has 8 KiB CHR-ROM and no
; CHR-RAM, so the upload's pattern writes do not land; CPU timing is still
; measured, and only the nametable and PRG-RAM output are checked.
; =============================================================================

.setcpu "6502"
.include "test/raster/stroke_raster_macros.inc"
USE_MMC5 = 1

.segment "NES2HDR"
    .byte "NES", $1A, 32, 1, $52, $08, $00, $00, $90, $00, $00, $00, $00, $00

.segment "FIXED_B"
.scope fixed_b
    .include "test/raster/raster_body.inc"
.endscope

; Same power-on Mode 3 boot stub as src/rom_mmc5.s.
.segment "BOOT_E000"
mmc5_boot_stub:
    sei
    cld
    lda #$FF
    sta $5117
    lda #$01
    sta $5100
    jmp fixed_b::reset_handler

.segment "VECTORS_B"
    .word fixed_b::nmi_handler
    .word mmc5_boot_stub
    .word fixed_b::irq_handler

.segment "CHRROM"
    .res $2000, $00
