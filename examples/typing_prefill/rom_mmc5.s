; =============================================================================
; Typing-Time Prefill & Progressive Letter Reveal ROM (EWROM MMC5, #146)
; =============================================================================
.setcpu "6502"
USE_MMC5 = 1
BAKED_PREFIX = 1

.segment "NES2HDR"
    ; Mapper 5 (MMC5 EWROM), 512 KiB PRG (32x16K), 8 KiB CHR-ROM (1x8K), 32 KiB battery PRG-RAM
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
.segment "BANK22"
    .incbin "tables/pad_encoder.bin"
.segment "BANK23"
    .assert * = $8000, lderror, "warm prefix bank already in use"
    .incbin "tables/prefix.bin"

.segment "FIXED_B"
.scope fixed_b
    .include "examples/typing_prefill/harness.inc"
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
    .res 4096, 0
