.setcpu "6502"
.segment "NES2HDR"
.byte "NES",$1A,32,0,$12,$08,0,0,$90,$07,0,0,0,0
.include "src/imagine/model_banks.inc"

.segment "FIXED_A"
.scope fixed_a
.include "examples/game_image/field_notes.inc"
.endscope
.delmacro label_at
.delmacro at
.segment "VECTORS_A"
.word fixed_a::irq,fixed_a::reset,fixed_a::irq

.segment "FIXED_B"
.scope fixed_b
.include "examples/game_image/field_notes.inc"
.endscope
.delmacro label_at
.delmacro at
.segment "VECTORS_B"
.word fixed_b::irq,fixed_b::reset,fixed_b::irq
