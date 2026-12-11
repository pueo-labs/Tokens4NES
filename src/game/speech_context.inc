; Game-side spelling-to-phone lookup for the 13,312-byte Voice Booth model.
; Include once per translation unit, then emit the reader in a game scope.
; The game supplies speech_text, speech_length, speech_pos, speech_phase,
; speech_tmp, speech_ptr and a page-aligned speech_model CPU address.
; See docs/game-speech-component.md for the streaming contract.

; A nonzero model result falls through in A. End jumps to finished.
; A separator increments the text cursor and expands the game's boundary
; action. That action must leave this path with RTS or JMP.
.macro speech_decode finished, boundary
    .local again, letter, following, fetch, second, read
    .assert <speech_model = 0, error, "speech_model must be page aligned"
    .assert speech_model + 13312 <= $10000, error, "speech model would wrap"
    .assert speech_ptr < $FF, error, "speech_ptr requires two zero-page bytes"
again:
    ldx speech_pos
    cpx speech_length
    bcc :+
    jmp finished
:
    lda speech_text,x
    jsr speech_letter_id
    cmp #26
    bcc letter
    inc speech_pos
    lda #0
    sta speech_phase
    boundary
letter:
    clc
    adc #>speech_model
    sta speech_ptr+1
    lda #0
    sta speech_ptr
    sta speech_tmp
    cpx #0
    beq following
    lda speech_text-1,x
    jsr speech_class
    asl
    asl
    asl
    asl
    sta speech_tmp
following:
    inx
    cpx speech_length
    bcs fetch
    lda speech_text,x
    jsr speech_class
    ora speech_tmp
    sta speech_tmp
fetch:
    ldy speech_tmp
    lda speech_phase
    bne second
    inc speech_phase
    jmp read
second:
    lda speech_ptr+1
    clc
    adc #26
    sta speech_ptr+1
    inc speech_pos
    lda #0
    sta speech_phase
read:
    lda (speech_ptr),y
    beq again
.endmacro

.macro speech_helpers
speech_letter_id:
    sec
    sbc #'A'
    cmp #26
    bcc :+
    lda #26
:
    rts
speech_class:
    jsr speech_letter_id
    tay
    lda speech_classes,y
    rts
.endmacro

.macro speech_alphabet
speech_classes:
    .byte 1,8,9,10,2,11,9,12,3,9,9,13,8,14,4,8,9,13,15,10,5,11,6,15,7,15,0
.endmacro

; Conventional callable reader. Carry clear returns one phone or boundary.
; Carry set returns end. A zero table entry is skipped inside speech_decode.
.macro speech_return_boundary
    clc
    rts
.endmacro

.macro speech_reader
    .local finished
speech_next:
    speech_decode finished, speech_return_boundary
    clc
    rts
finished:
    sec
    rts
    speech_helpers
    speech_alphabet
.endmacro
