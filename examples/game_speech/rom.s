.setcpu "6502"
.include "src/game/speech_context.inc"
.include "src/game/speech_apu.inc"

.macro radio_chunk text
    .assert .strlen(text) > 0 .and .strlen(text) <= 255, error, "radio chunk length"
    .byte .strlen(text), text
.endmacro

.segment "NES2HDR"
.byte "NES",$1A,32,0,$12,$08,0,0,$90,$07,0,0,0,0
.segment "BANK00"
.incbin "tables/voice_context.bin"

.segment "FIXED_A"
.scope fixed_a
.include "examples/game_speech/caller.inc"
.endscope
.delmacro label_at
.delmacro at
.segment "VECTORS_A"
.word fixed_a::irq,fixed_a::reset,fixed_a::irq

.segment "FIXED_B"
.scope fixed_b
.include "examples/game_speech/caller.inc"
.endscope
.delmacro label_at
.delmacro at
.segment "VECTORS_B"
.word fixed_b::irq,fixed_b::reset,fixed_b::irq
