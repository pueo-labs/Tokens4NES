; =============================================================================
; Idea Forge - EWROM (Mapper 5, MMC5) NES 2.0 ROM (issue #82)
; =============================================================================
.setcpu "6502"
USE_MMC5 = 1

.segment "NES2HDR"
    .byte "NES", $1A, 32, 1, $52, $08, $00, $00, $90, $00, $00, $00, $00, $00

.segment "BANK00"
    .incbin "tables/bank_00.bin"
.segment "BANK01"
    .incbin "tables/bank_01.bin"
.segment "BANK02"
    .incbin "tables/bank_02.bin"
.segment "BANK03"
    .incbin "tables/bank_03.bin"
.segment "BANK04"
    .incbin "tables/bank_04.bin"
.segment "BANK05"
    .incbin "tables/bank_05.bin"
.segment "BANK06"
    .incbin "tables/bank_06.bin"
.segment "BANK07"
    .incbin "tables/bank_07.bin"
.segment "BANK08"
    .incbin "tables/bank_08.bin"
.segment "BANK09"
    .incbin "tables/bank_09.bin"
.segment "BANK10"
    .incbin "tables/bank_10.bin"
.segment "BANK11"
    .incbin "tables/bank_11.bin"
.segment "BANK12"
    .incbin "tables/bank_12.bin"
.segment "BANK13"
    .incbin "tables/bank_13.bin"
.segment "BANK14"
    .incbin "tables/bank_14.bin"
.segment "BANK16"
    .incbin "tables/bank_16.bin"
.segment "BANK17"
    .incbin "tables/bank_17.bin"
.segment "BANK18"
    .incbin "tables/bank_18.bin"
.segment "BANK19"
    .incbin "tables/bank_19.bin"
.segment "BANK20"
    .incbin "tables/bank_20.bin"

.segment "FIXED_B"
.scope fixed_b
    IF_PLANNER_HERE = 1
    .include "examples/idea_forge/idea_forge.inc"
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
    .include "src/ui/companion_chr.inc"   ; Nib at $1000, the sprite table
    .incbin "tables/idea_forge_chr.bin"   ; display text, read back by the NMI
