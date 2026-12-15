; =============================================================================
; NES Chat Int8 Tool-Intent Classifier Cartridge Harness (#138, MMC5 EWROM)
; =============================================================================
.setcpu "6502"
USE_MMC5 = 1

.segment "NES2HDR"
    ; Mapper 5 (MMC5), 512 KiB PRG (32x16K), 8 KiB CHR-ROM (1x8K), 32 KiB PRG-NVRAM
    .byte "NES", $1A, 32, 1, $52, $08, $00, $00, $90, $00, $00, $00, $00, $00

.segment "BANK00"
    .include "intent_tables.inc"

.segment "FIXED_B"
.scope fixed_m
    .include "intent_6502.inc"
.endscope

.segment "BOOT_E000"
mmc5_boot:
    sei
    lda #$01                ; Switch MMC5 to PRG Mode 1 (two 16 KiB banks)
    sta $5100
    lda #$FF                ; Map fixed 16 KiB bank at $C000-$FFFF
    sta $5117
    jmp fixed_m::reset_handler

.segment "VECTORS_B"
    .word fixed_m::nmi_handler
    .word mmc5_boot
    .word fixed_m::irq_handler

.segment "CHRROM"
    .byte 0
