.include "examples/bell_below_cart/video.inc"
.include "examples/bell_below_cart/audio.inc"
main:
    jsr load_ui
    ldx #0
    jsr load_scene
    lda #$88
    sta exit_ctrl
    lda #2
    ldy #126
    jsr show
    jsr fade_in
@l:
    jsr wait_frame
    jsr take_pad
    and #$80
    beq @l
    jsr ring_open
    jmp @l
