.setcpu "6502"
.segment "NES2HDR"
.byte "NES",$1A,32,0,$12,$08,0,0,$90,$07,0,0,0,0
.segment "BANK00"
.incbin "tables/roof_policy.bin"
.segment "FIXED_A"
.scope fixed_a
.include "examples/tin_roof/rally.inc"
.endscope
.delmacro label_at
.delmacro at
.segment "VECTORS_A"
.word fixed_a::irq,fixed_a::reset,fixed_a::irq
.segment "FIXED_B"
.scope fixed_b
.include "examples/tin_roof/rally.inc"
.endscope
.delmacro label_at
.delmacro at
.segment "VECTORS_B"
.word fixed_b::irq,fixed_b::reset,fixed_b::irq
