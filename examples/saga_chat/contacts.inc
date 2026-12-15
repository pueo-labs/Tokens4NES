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
    lda #3
    jsr audio_trigger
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

; Battery SRAM persistence ("SC01" at $6000..$603F): saves Nib & Mara private
; notes and last confirmed calculation values with 2-byte integrity checksum.
SC_SRAM = $6000

sram_load:
    lda SC_SRAM
    cmp #'S'
    bne @sl_bad
    lda SC_SRAM+1
    cmp #'C'
    bne @sl_bad
    lda SC_SRAM+2
    cmp #'0'
    bne @sl_bad
    lda SC_SRAM+3
    cmp #'1'
    bne @sl_bad
    lda SC_SRAM+4
    cmp #27
    bcs @sl_bad
    lda SC_SRAM+31
    cmp #27
    bcs @sl_bad
    jsr sram_checksum
    lda sram_sum
    cmp SC_SRAM+62
    bne @sl_bad
    lda sram_xor
    cmp SC_SRAM+63
    bne @sl_bad
    ; Valid SC01 save: restore Nib (active at boot) and Mara (inactive at boot).
    lda SC_SRAM+4
    sta note_len
    ldx #25
@sl_nib:
    lda SC_SRAM+5,x
    sta note_buf,x
    dex
    bpl @sl_nib
    lda SC_SRAM+31
    sta note_other_len
    ldx #25
@sl_mara:
    lda SC_SRAM+32,x
    sta note_other,x
    dex
    bpl @sl_mara
    lda SC_SRAM+58
    sta valid
    lda SC_SRAM+59
    sta result
    lda SC_SRAM+60
    sta $0349
    lda SC_SRAM+61
    sta $034a
@sl_bad:
    rts

sram_save:
    lda #'S'
    sta SC_SRAM
    lda #'C'
    sta SC_SRAM+1
    lda #'0'
    sta SC_SRAM+2
    lda #'1'
    sta SC_SRAM+3
    lda speaker
    bne @ss_mara_active
    ; Nib is active, Mara is inactive.
    lda note_len
    sta SC_SRAM+4
    ldx #25
@ss_n0:
    lda note_buf,x
    sta SC_SRAM+5,x
    dex
    bpl @ss_n0
    lda note_other_len
    sta SC_SRAM+31
    ldx #25
@ss_m0:
    lda note_other,x
    sta SC_SRAM+32,x
    dex
    bpl @ss_m0
    lda valid
    sta SC_SRAM+58
    lda result
    sta SC_SRAM+59
    lda $0349
    sta SC_SRAM+60
    lda $034a
    sta SC_SRAM+61
    jmp @ss_finish
@ss_mara_active:
    ; Mara is active, Nib is inactive.
    lda note_other_len
    sta SC_SRAM+4
    ldx #25
@ss_n1:
    lda note_other,x
    sta SC_SRAM+5,x
    dex
    bpl @ss_n1
    lda note_len
    sta SC_SRAM+31
    ldx #25
@ss_m1:
    lda note_buf,x
    sta SC_SRAM+32,x
    dex
    bpl @ss_m1
    lda $0349
    sta SC_SRAM+58
    lda $034a
    sta SC_SRAM+59
    lda valid
    sta SC_SRAM+60
    lda result
    sta SC_SRAM+61
@ss_finish:
    jsr sram_checksum
    lda sram_sum
    sta SC_SRAM+62
    lda sram_xor
    sta SC_SRAM+63
    rts

sram_checksum:
    lda #0
    sta sram_sum
    lda #$A5
    sta sram_xor
    ldx #0
@sc_lp:
    lda SC_SRAM+4,x
    clc
    adc sram_sum
    sta sram_sum
    lda SC_SRAM+4,x
    eor sram_xor
    sta sram_xor
    inx
    cpx #58
    bne @sc_lp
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
