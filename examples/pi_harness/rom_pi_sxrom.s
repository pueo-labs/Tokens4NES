; =============================================================================
; Ricoh Agent Studio, On-Cart Keyboard, $4011 Voice & Bench (SXROM)
; =============================================================================
.setcpu "6502"
PAD_CHECK_INDEX = 1

.segment "NES2HDR"
    .byte "NES", $1A, 32, 0, $12, $08, $00, $00, $90, $07, $00, $00, $00, $00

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
.segment "BANK22"
    .incbin "tables/pad_encoder.bin"
.segment "BANK20"
    .incbin "tables/bank_20.bin"

.segment "BANK21"
    .include "src/font_chr.inc"

.segment "FIXED_A"
    .scope bank15
    .include "examples/pi_harness/pi_harness.inc"
    .endscope

.segment "VECTORS_A"
    .word bank15::nmi_handler
    .word bank15::reset_handler
    .word bank15::irq_handler

.segment "FIXED_B"
    .scope bank31
    .include "examples/pi_harness/pi_harness.inc"
    .endscope

.segment "VECTORS_B"
    .word bank31::nmi_handler
    .word bank31::reset_handler
    .word bank31::irq_handler
