; Select swaps two independent draft, note and reply records, including the
; keyboard cursor and last valid value. No conversation memory survives reset.
swap:
    jsr ensure_cur_view
    ldx #15
@state:
    lda cur,x
    pha
    lda $0340,x
    sta cur,x
    pla
    sta $0340,x
    dex
    bpl @state
    ldx #25
@draft:
    lda draft,x
    pha
    lda $0360,x
    sta draft,x
    pla
    sta $0360,x
    dex
    bpl @draft
    ldx #25
@note:
    lda note_buf,x
    pha
    lda note_other,x
    sta note_buf,x
    pla
    sta note_other,x
    dex
    bpl @note
    ldx #63
@hist:
    lda hist_last,x
    pha
    lda hist_other,x
    sta hist_last,x
    pla
    sta hist_other,x
    dex
    bpl @hist
    lda note_len
    pha
    lda note_other_len
    sta note_len
    pla
    sta note_other_len
    lda speaker
    eor #1
    sta speaker
    jsr vblank
    lda #0
    sta PPUMASK
    jsr identity
    lda answer
    beq @edit
    jsr reply
    jmp refresh
@edit:
    jsr editor
    jmp refresh

; Push current completed exchange into hist_last (shifting prior hist_last -> hist_prev).
save_exchange:
    ldx #30
@shift:
    lda hist_last,x
    sta hist_prev,x
    dex
    bpl @shift
    ldx #25
@cp_d:
    lda draft,x
    sta hist_last,x
    dex
    bpl @cp_d
    lda len
    sta hist_last+26
    lda answer
    sta hist_last+27
    lda result
    sta hist_last+28
    lda rem_val
    sta hist_last+29
    lda topic
    sta hist_last+30
    lda #0
    sta scroll_view
    rts

ensure_cur_view:
    lda scroll_view
    beq @ecv_done
    jsr toggle_scroll
@ecv_done:
    rts

; Swap live exchange state with hist_prev for Up/Down scrollback without losing current turn.
toggle_scroll:
    ldx #25
@ts_d:
    lda draft,x
    pha
    lda hist_prev,x
    sta draft,x
    pla
    sta hist_prev,x
    dex
    bpl @ts_d
    lda len
    pha
    lda hist_prev+26
    sta len
    pla
    sta hist_prev+26
    lda answer
    pha
    lda hist_prev+27
    sta answer
    pla
    sta hist_prev+27
    lda result
    pha
    lda hist_prev+28
    sta result
    pla
    sta hist_prev+28
    lda rem_val
    pha
    lda hist_prev+29
    sta rem_val
    pla
    sta hist_prev+29
    lda topic
    pha
    lda hist_prev+30
    sta topic
    pla
    sta hist_prev+30
    lda scroll_view
    eor #1
    sta scroll_view
    rts
identity:
    lda speaker
    bne @other
    label_at $2055,name1
    ldx #23
@nib:
    lda nib,x
    sta $0200,x
    dex
    bpl @nib
    lda #255
    sta $0220
    sta $0224
    sta $0228
    rts
@other:
    label_at $2055,name2
    ldx #23
@host:
    lda host,x
    sta $0200,x
    dex
    bpl @host
    ldx #11
@extra:
    lda host+24,x
    sta $0220,x
    dex
    bpl @extra
    rts
host:
.repeat 9,I
    .byte 185+(I/3)*8,37+I,2,208+(I .mod 3)*8
.endrepeat
name1: .byte "NIB     ",0
name2: .byte "MARA    ",0
mara: .byte "MARA",0
warm: .byte "HEY THERE. I'M MARA.",0
invite: .byte "GOT A QUESTION FOR ME?",0
mcat1: .byte "CATS MOVE THEIR WHISKERS",0
mcat2: .byte "FORWARD WHEN CURIOUS.",0
follow: .byte "A  ASK WHY",0
fresh: .byte "A  NEW MESSAGE",0
double: .byte "A  DOUBLE THAT",0
; Reuse each font tile's low plane over an opaque blue key.
keycaps:
    ldx #0
@next:
    lda keys,x
    cmp #' '
    bne :+
    lda #'_'
:
    sta ptr
    lda #0
    sta ptr+1
.repeat 4
    asl ptr
    rol ptr+1
.endrepeat
    clc
    lda ptr
    adc #<font
    sta ptr
    lda ptr+1
    adc #>font
    sta ptr+1
    lda cap,x
    pha
    lsr
    lsr
    lsr
    lsr
    sta ADDR
    pla
    asl
    asl
    asl
    asl
    sta ADDR
    ldy #8
    lda #255
@ink:
    sta DATA
    dey
    bne @ink
@face:
    lda (ptr),y
    sta DATA
    iny
    cpy #8
    bne @face
    inx
    cpx #40
    bne @next
    rts
cap:
.repeat 32,I
    .byte 96+I
.endrepeat
.repeat 8,I
    .byte 6+I
.endrepeat
; A small second pose is a reaction to the displayed result, never a timer.
gesture:
    lda speaker
    bne @end
    lda tick
    and #$40
    beq @dim
    lda #2
    bne @light
@dim:
    lda #0
@light:
    sta $0201
    clc
    adc #1
    sta $0205
    ldx #14
    lda answer
    cmp #1
    bne @settle
    lda tick
    and #$7f
    cmp #25
    bcs @settle
    ldx #18
@settle:
    stx $0211
    inx
    stx $0215
@end:
    rts
mwhy1: .byte "IT HELPS THEM EXPLORE",0
mwhy2: .byte "THINGS RIGHT UP CLOSE.",0
clarify: .byte "WHAT SHOULD I DOUBLE?",0
big: .byte "THAT'S OVER MY 255 LIMIT.",0
example: .byte "TRY A SMALLER NUMBER.",0
which: .byte "WHY WHAT? ASK A CAT FACT.",0
sum1: .byte "THAT MAKES ",0
sum2: .byte "I GET ",0
small: .byte "TRY ANOTHER SUM.",0
