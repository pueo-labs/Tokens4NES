; The Bell Below, the finished cartridge (#140). MMC1 SXROM, NTSC.
; Only PRG banks 0-15 hold anything that runs. Banks 16-31 repeat the fixed bank, so the
; same program also runs from a 256 KiB SNROM board.
.setcpu "6502"

.include "examples/bell_below_cart/defs.inc"

.segment "NES2HDR"
    .byte "NES", $1A, 32, 0, $12, $08, 0, 0, $90, $07, 0, 0, 0, 0

.segment "BANK00"
    .incbin "tables/bank0.bin"
.segment "BANK01"
    .incbin "tables/bank1.bin"
.segment "BANK02"
    .incbin "tables/bank2.bin"
.segment "BANK03"
    .incbin "tables/bank3.bin"
.segment "BANK04"
    .incbin "tables/bank4.bin"
.segment "BANK05"
    .incbin "tables/bank5.bin"
.segment "BANK06"
    .incbin "tables/bank6.bin"
.segment "BANK08"
    .incbin "tables/bank8.bin"

; The program proper, and the far bank that goes with it, twice.
.segment "FIXED_A"
.define FAR_SEGMENT "BANK07"
.scope fixed_a
    .include "examples/bell_below_cart/fixed.inc"
.endscope
.segment "VECTORS_A"
    .word fixed_a::nmi, fixed_a::reset, fixed_a::irq

.undefine FAR_SEGMENT
.segment "FIXED_B"
.define FAR_SEGMENT "BANK23"
.scope fixed_b
    .include "examples/bell_below_cart/fixed.inc"
.endscope
.segment "VECTORS_B"
    .word fixed_b::nmi, fixed_b::reset, fixed_b::irq
