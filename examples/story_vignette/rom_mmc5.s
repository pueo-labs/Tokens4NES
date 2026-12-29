; =============================================================================
; Story Vignette (#154): Animated NES Story Vignette (MMC5 EWROM, 512 KiB + 8 KiB CHR)
; =============================================================================
.setcpu "6502"
MAPPER_MMC5 = 1
CUSTOM_TILE_ATLAS = 1

.segment "NES2HDR"
    ; Mapper 5 (MMC5 EWROM), 512 KiB PRG (32x16K), 8 KiB CHR-ROM (1x8K), 32 KiB battery PRG-RAM
    .byte "NES", $1A, 32, 1, $52, $08, $00, $00, $90, $00, $00, $00, $00, $00

.segment "FIXED_B"
.scope fixed_b
    .include "examples/story_vignette/vignette.inc"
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
    .include "src/font_chr.inc"
    .include "examples/story_vignette/belfry_chr.inc"
