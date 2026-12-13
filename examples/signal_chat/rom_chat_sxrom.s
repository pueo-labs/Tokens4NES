; =============================================================================
; Midnight Desk (Signal Chat) - SXROM Reference ROM (Issue #10)
; =============================================================================
.setcpu "6502"
MIDNIGHT_DESK_ATLAS = 1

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

.segment "FIXED_A"
.scope fixed_a
    .include "examples/signal_chat/signal_chat.inc"
.endscope
.segment "VECTORS_A"
    .word fixed_a::nmi_handler
    .word fixed_a::reset_handler
    .word fixed_a::irq_handler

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
.segment "BANK21"
    .include "src/font_chr.inc"
    .include "src/ui/companion_chr.inc"   ; Nib, uploaded to CHR-RAM $1000
.assert companion_chr = $9000, error, "Nib must follow the 4 KiB font"

.segment "FIXED_B"
.scope fixed_b
    .include "examples/signal_chat/signal_chat.inc"
.endscope
.segment "VECTORS_B"
    .word fixed_b::nmi_handler
    .word fixed_b::reset_handler
    .word fixed_b::irq_handler

.ifdef BAKED_PREFIX
.segment "BANK23"
    .assert * = $8000, lderror, "fixed prompt bank already in use"
    .incbin "tables/prefix.bin"
.endif
