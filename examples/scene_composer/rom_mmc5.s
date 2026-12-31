; =============================================================================
; Scene Composer Linked Example - EWROM (Mapper 5, MMC5) ExRAM Mode 1 (#145)
; =============================================================================
; Links the emitted scene.inc and scene_chr.inc for the opt-in MMC5 ExRAM
; mode 1 profile ($5104 = $01: per-8x8 palette and 4 KiB CHR bank selection)
; on a 512 KiB PRG-ROM + 8 KiB CHR-ROM + 32 KiB battery PRG-RAM EWROM board.
; =============================================================================
.setcpu "6502"

.segment "NES2HDR"
    ; Mapper 5 (MMC5 EWROM), 512 KiB PRG (32x16K), 8 KiB CHR-ROM (1x8K), 32 KiB battery PRG-RAM
    .byte "NES", $1A, 32, 1, $52, $08, $00, $00, $90, $00, $00, $00, $00, $00

.segment "BANK00"
    .include "scene.inc"

.segment "FIXED_B"
.scope fixed_b
    .include "viewer_mmc5.inc"
.endscope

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
    .include "scene_chr.inc"
