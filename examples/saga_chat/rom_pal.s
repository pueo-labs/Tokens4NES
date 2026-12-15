.setcpu "6502"
MIDNIGHT_DESK_ATLAS=1
PAL_REGION=1
.segment "NES2HDR"
; NES 2.0 byte 12 = $01 (PAL 2C07/2A07 Europe)
.byte "NES",$1A,32,0,$12,$08,0,0,$90,$07,$01,0,0,0
.segment "FIXED_A"
.scope left
.include "examples/saga_chat/chat.inc"
.endscope
.delmacro at
.delmacro label_at
.delmacro bar
.segment "VECTORS_A"
.word left::irq,left::reset,left::irq
.segment "FIXED_B"
.scope right
.include "examples/saga_chat/chat.inc"
.endscope
.segment "VECTORS_B"
.word right::irq,right::reset,right::irq
