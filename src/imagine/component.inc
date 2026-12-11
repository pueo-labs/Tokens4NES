; Include in a private fixed-bank scope. Relational clauses and pixel output
; have the same representation as Imagine. The calling game owns its display.
.include "src/imagine/state.inc"

; A = style 0..3, X = byte length 1..24, caption at txt. Preserve state on
; malformed input. The caller may submit a new job over an unfinished one.
start:
    cmp #4
    bcs @bad
    cpx #1
    bcc @bad
    cpx #25
    bcs @bad
    sta seed
    stx length
    jsr begin
    clc
    rts
@bad:
    sec
    rts

; Call from the foreground. mode = 1 while busy, 3 when the canvas is ready.
step:
    lda mode
    cmp #1
    bne @done
    jmp work
@done:
    rts
cancel:
    lda #0
    sta mode
    rts

.include "src/imagine/kernel.inc"
.include "src/imagine/table_macros.inc"
salts:
    image_style_salts
.delmacro image_style_salts
ink_lo:
    image_ink_addresses 0
ink_hi:
    image_ink_addresses 8
.delmacro image_ink_addresses
.include "src/imagine/layout.inc"
