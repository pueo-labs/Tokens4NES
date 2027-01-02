; =============================================================================
; Text area, portraits, menus and the letter board.
; Row 16 is the status. Talk uses 17 for a name and every second row from 18 to
; 26. Choosing uses 17-22 for lists, 23 for a rule, 24 for the command being
; built and 27 for button help. Everything reaches the screen through the NMI queue.
; =============================================================================

QUEUE_MAX = 100            ; bytes one vertical blank can take with room to spare

; Make room for A bytes. The queue is held back while we add to it, and sent
; early if it would not fit one vertical blank.
q_room:
    sta t5
@again:
    lda #0
    sta q_ready
    lda q_len
    clc
    adc t5
    cmp #QUEUE_MAX
    bcc @r
    lda #1
    sta q_ready
@full:
    jsr wait_frame
    lda q_ready
    bne @full
    beq @again
@r:
    rts

; Open an entry at row cur_row, column cur_col for A bytes.
q_open:
    pha
    clc
    adc #3
    jsr q_room
    ldx q_len
    lda cur_row
    lsr a
    lsr a
    lsr a
    ora #$20
    sta queue,x
    lda cur_row
    asl a
    asl a
    asl a
    asl a
    asl a
    ora cur_col
    sta queue+1,x
    pla
    sta queue+2,x
    inx
    inx
    inx
    stx q_len
    rts
q_put:
    ldx q_len
    sta queue,x
    inc q_len
    rts
q_send:
    ldx q_len
    lda #0
    sta queue,x
    lda #1
    sta q_ready
    rts

; One character A at cur_row, cur_col. Advances the column.
put_char:
    pha
    lda #1
    jsr q_open
    pla
    jsr q_put
    inc cur_col
    jmp q_send

clear_line:
    ldx #31
    lda #0
@l:
    sta linebuf,x
    dex
    bpl @l
    rts

; Send linebuf columns 1-30 to row A.
send_line:
    sta cur_row
    lda #1
    sta cur_col
    lda #30
    jsr q_open
    ldy #1
@b:
    lda linebuf,y
    jsr q_put
    iny
    cpy #31
    bne @b
    jmp q_send

blank_row:
    pha
    jsr clear_line
    pla
    jmp send_line

; Clear everything under the status row.
clear_text:
    lda #17
    sta k0
@r:
    lda k0
    jsr blank_row
    inc k0
    lda k0
    cmp #28
    bne @r
    lda #$F8
    sta OAM+4
    sta OAM+8
    rts

; Copy the string at p0 into linebuf at X. Returns X after it.
line_str:
    ldy #0
@c:
    lda (p0),y
    beq @r
    sta linebuf,x
    inx
    iny
    bne @c
@r:
    rts

; A = noun id. Print its word into linebuf at X.
line_noun:
    tay
    lda noun_lo-1,y
    sta p0
    lda noun_hi-1,y
    sta p0+1
    jmp line_str

; A = 1-based verb.
line_verb:
    tay
    lda verb_lo-1,y
    sta p0
    lda verb_hi-1,y
    sta p0+1
    jmp line_str

; Amber instead of cream: for words that are labels.
line_amber:
    ldx #31
@l:
    lda linebuf,x
    cmp #'A'
    bcc @n
    cmp #'Z'+1
    bcs @n
    clc
    adc #$7F
    sta linebuf,x
@n:
    dex
    bpl @l
    rts

draw_status:
    lda #1
    ldx #30
@f:
    sta linebuf,x
    dex
    bne @f
    lda #2
    sta linebuf+1
    lda #3
    sta linebuf+30
    lda #0
    sta linebuf+2
    ldx view_place
    lda place_nouns,x
    ldx #3
    jsr line_noun
    lda #0
    sta linebuf,x
    lda #0
    sta linebuf+22
    sta linebuf+23
    sta linebuf+28
    sta linebuf+29
    ldx #24
    lda st_turn
    cmp #24                 ; from ten the hour has two figures
    bcc @clock
    dex
@clock:
    jsr line_time
    jsr line_amber
    lda #16
    jmp send_line

; A = turn. Print the time of it into linebuf at X: eight o'clock plus five
; minutes a turn.
line_time:
    ldy #8
@h:
    cmp #12
    bcc @m
    sbc #12
    iny
    bne @h
@m:
    sta t0
    tya
    cmp #10
    bcc @one
    sbc #10
    tay
    lda #'1'
    sta linebuf,x
    inx
    tya
@one:
    ora #'0'
    sta linebuf,x
    lda #':'
    sta linebuf+1,x
    lda t0
    asl a
    asl a
    clc
    adc t0                  ; minutes = turn in the hour x 5
    ldy #'0'
@t:
    cmp #10
    bcc @u
    sbc #10
    iny
    bne @t
@u:
    ora #'0'
    sta linebuf+3,x
    tya
    sta linebuf+2,x
    rts

draw_rule:
    jsr clear_line
    ldx #29
    lda #4
@f:
    sta linebuf,x
    dex
    cpx #1
    bne @f
    lda #23
    jmp send_line

; The eleven verbs, in two rows.
draw_bar:
    lda #0
    sta k0
@row:
    jsr clear_line
    lda k0
    sta k1
@v:
    ldx k1
    lda bar_col,x
    pha
    lda bar_verb,x
    tay
    pla
    tax
    tya
    jsr line_verb
    inc k1
    lda k1
    cmp #6
    beq @end
    cmp #11
    bne @v
@end:
    lda k0
    beq @first
    jsr line_amber
    lda #21
    jmp send_line
@first:
    jsr line_amber
    lda #19
    jsr send_line
    lda #6
    sta k0
    bne @row

; Button help string at p0 on row 27.
help_line:
    jsr clear_line
    ldx #2
    jsr line_str
    jsr line_amber          ; buttons are capitals, so they alone turn amber
    lda #27
    jmp send_line

; Show the command being built on row 24.
draw_cmd:
    jsr clear_line
    lda #5
    sta linebuf+2
    ldx #4
    lda cmd_verb
    beq @send
    jsr line_verb
    inx
    lda cmd_who
    beq @a
    jsr line_noun
    inx
@a:
    lda cmd_a
    beq @send
    jsr line_noun
    inx
    lda cmd_b
    beq @send
    jsr line_noun
@send:
    lda #24
    jmp send_line

; -----------------------------------------------------------------------------
; Portraits. 36 tiles at $80 of the text page, shown at rows 17-22, column 2.
; -----------------------------------------------------------------------------
; Queue Y tiles (at most 4) from p0 to pattern address t2:t3.
send_tiles:
    sty t4
    lda #67
    jsr q_room
    ldy t4
    ldx q_len
    lda t3
    sta queue,x
    lda t2
    sta queue+1,x
    tya
    asl a
    asl a
    asl a
    asl a
    sta queue+2,x
    sta t4
    inx
    inx
    inx
    ldy #0
@b:
    lda (p0),y
    sta queue,x
    inx
    iny
    cpy t4
    bne @b
    stx q_len
    tya
    clc
    adc p0
    sta p0
    bcc @n
    inc p0+1
@n:
    tya
    clc
    adc t2
    sta t2
    bcc @r
    inc t3
@r:
    jmp q_send

; X = portrait 0-4. Loads it if needed, then places it.
show_face:
    cpx face_now
    beq @place
    stx face_now
    jsr face_ptr
    lda #<$1800
    sta t2
    lda #>$1800
    sta t3
    lda #9
    sta k0
@l:
    ldy #4
    jsr send_tiles
    dec k0
    bne @l
@place:
    lda #18
    sta cur_row
    lda #$80
    sta k0
@row:
    lda #2
    sta cur_col
    lda #6
    jsr q_open
    ldy #6
@t:
    lda k0
    jsr q_put
    inc k0
    dey
    bne @t
    jsr q_send
    inc cur_row
    lda cur_row
    cmp #24
    bne @row
    rts

; X = portrait: map its bank and point p0 at it.
face_ptr:
    lda face_lo,x
    sta p0
    lda face_hi,x
    sta p0+1
    lda face_bank,x
    jmp setbank

; A = patch set: 0 talking, 1 eyes shut, 2 at rest. Six tiles in three rows.
face_patch:
    sta t5
    ldx face_now
    cpx #5
    bcs @r
    lda q_len
    bne @r                  ; never make the text wait for a mouth
    ldx face_now
    jsr face_ptr
    ldx t5
    lda p0
    clc
    adc patch_lo,x
    sta p0
    lda p0+1
    adc patch_hi,x
    sta p0+1
    ldx #0
@row:
    stx t5
    lda patch_to,x
    sta t2
    lda #$18
    adc patch_to_hi,x
    sta t3
    ldx q_len
    lda t3
    sta queue,x
    lda t2
    sta queue+1,x
    lda #32
    sta queue+2,x
    inx
    inx
    inx
    ldy #0
@b:
    lda (p0),y
    sta queue,x
    inx
    iny
    cpy #32
    bne @b
    stx q_len
    lda p0
    clc
    adc #32
    sta p0
    bcc @n
    inc p0+1
@n:
    ldx t5
    inx
    cpx #3
    clc
    bne @row
    jsr q_send
    lda txt_bank
    jmp setbank
@r:
    rts

; -----------------------------------------------------------------------------
; Speech. say_line: X = named line. say: text at txt in txt_bank.
; -----------------------------------------------------------------------------
say_line:
    lda line_lo,x
    sta txt
    lda line_hi,x
    sta txt+1
    lda line_bank,x
    sta txt_bank
say:
    ldx said_at
    lda txt
    sta said,x
    lda txt+1
    sta said+1,x
    lda txt_bank
    sta said+2,x
    inx
    inx
    inx
    cpx #30
    bcc @log
    ldx #0
@log:
    stx said_at
    lda #1
    sta busy
    lda txt_bank
    jsr setbank
    ldy #0
    lda (txt),y
    sta speaker
    jsr txt_next
@page:
    jsr clear_text
    lda speaker
    beq @plain
    tax
    dex
    jsr show_face
    lda txt_bank
    jsr setbank
    ; Name over the words.
    jsr clear_line
    ldx speaker
    lda speaker_lo-1,x
    sta p0
    lda speaker_hi-1,x
    sta p0+1
    ldx #0
    jsr line_str
    stx k1
    jsr line_amber
    lda #18
    sta cur_row
    lda #9
    sta cur_col
    lda k1
    jsr q_open
    ldy #0
@nm:
    lda linebuf,y
    jsr q_put
    iny
    cpy k1
    bne @nm
    jsr q_send
    lda #9
    ldx #20
    bne @col
@plain:
    lda #2
    ldx #19
@col:
    sta k2
    stx cur_row
    lda prefix
    beq @body
    lda speaker
    beq @body
    jsr say_prefix
@body:
    lda #0
    sta prefix
    lda k2
    sta cur_col
@char:
    ldy #0
    lda (txt),y
    beq @end
    jsr txt_next
    cmp #$0C
    beq @turn
    cmp #$0A
    bne @ink
    inc cur_row
    inc cur_row
    lda k2
    sta cur_col
    bne @char
@ink:
    cmp #'^'
    bne @plain_ink
    jsr say_unknown
    jmp @char
@plain_ink:
    jsr ink
    jmp @char
@turn:
    jsr page_wait
    jmp @page
@end:
    jsr txt_next
    ; Words this page taught.
@learn:
    ldy #0
    lda (txt),y
    beq @done
    jsr set_flag
    jsr txt_next
    jmp @learn
@done:
    jsr page_wait
    lda #0
    sta busy
    rts

txt_next:
    inc txt
    bne @r
    inc txt+1
@r:
    rts

; Print one character at a readable pace. A or B held hurries it.
ink:
    pha
    cmp #' '
    beq @quiet
    lda speaker
    beq @quiet
    lda cur_col
    and #1
    bne @quiet
    jsr sfx_voice
@quiet:
    pla
    jsr put_char
    lda pad_now
    and #BTN_A|BTN_B
    bne @r
    jsr wait_frame
    inc mouth
    lda mouth
    and #7
    bne @r
    lda mouth
    lsr a
    lsr a
    lsr a
    and #1
    asl a                   ; 0 open, 2 rest
    jsr face_patch
@r:
    rts

say_prefix:
    ldx speaker
    cpx #5
    bcs @r
    lda prefix
    cmp #1
    beq @again
    lda heard_lo-1,x
    sta p0
    lda heard_hi-1,x
    jmp @go
@again:
    lda again_lo-1,x
    sta p0
    lda again_hi-1,x
@go:
    sta p0+1
    dec cur_row             ; beside the name: the answer needs all its rows
    dec cur_row
    lda k1
    clc
    adc #10
    sta cur_col
    ldy #0
    sty k3
@c:
    ldy k3
    lda (p0),y
    beq @d
    jsr ink_keep
    inc k3
    bne @c
@d:
    inc cur_row
    inc cur_row
@r:
    rts
; ink, but keeps p0 safe: a talking mouth borrows it.
ink_keep:
    tay
    lda p0
    pha
    lda p0+1
    pha
    tya
    jsr ink
    pla
    sta p0+1
    pla
    sta p0
    rts

; The player's own words: the unknown word, or the line on the stone.
say_unknown:
    ldy #0
@c:
    sty k3
    lda unknown,y
    beq @r
    jsr ink
    ldy k3
    iny
    cpy #24
    bne @c
@r:
    rts

; Wait for A or B with the turning mark showing. pressed = the buttons.
page_wait:
    lda #2
    jsr face_patch
    lda #4
    sta ui_mode
    lda #0
    sta pad_edge
@l:
    jsr idle_frame
    lda frame
    and #16
    beq @hide
    lda #215
    bne @put
@hide:
    lda #$F8
@put:
    sta OAM+4
    lda #S_NEXT
    sta OAM+5
    lda #0
    sta OAM+6
    lda #240
    sta OAM+7
    jsr take_pad
    sta pressed             ; the caller may ask which button it was
    and #BTN_A|BTN_B|BTN_START
    beq @l
    lda #$F8
    sta OAM+4
    lda #0
    sta ui_mode
    jsr sfx_click
    rts

; One frame of waiting: moving picture, blinking eyes.
idle_frame:
    jsr wait_frame
    jsr animate
    inc hold_t
    lda hold_t
    cmp #200
    bne @open
    lda speaker
    beq @r
    lda #1
    jmp face_patch
@open:
    cmp #208
    bne @r
    lda #0
    sta hold_t
    lda speaker
    beq @r
    lda #2
    jmp face_patch
@r:
    rts

; -----------------------------------------------------------------------------
; Picker: words in three columns. picks[], pick_n filled by the caller.
; Returns carry clear and A = noun id, X = button (A or SELECT); carry set on B.
; -----------------------------------------------------------------------------
PICKS_SHOWN = 9
picker:
    lda #0
    sta pick_cur
    sta pick_top
    sta speaker
    lda #2
    sta ui_mode
@draw:
    jsr draw_picks
@wait:
    jsr pick_pointer
    jsr idle_frame
    jsr take_pad
    sta pressed
    beq @wait
    lda pressed
    and #BTN_B
    beq @nb
    jsr @leave
    sec
    rts
@nb:
    lda pressed
    and #BTN_A|BTN_SELECT
    beq @move
    tax
    jsr @leave
    ldy pick_cur
    lda picks,y
    clc
    rts
@leave:
    txa
    pha
    lda #$F8
    sta OAM+4
    sta OAM+8
    lda #0
    sta ui_mode
    jsr sfx_click
    pla
    tax
    rts
@move:
    lda pressed
    lsr a
    bcc @nr
    lda pick_cur
    clc
    adc #1
    jmp @try
@nr:
    lsr a
    bcc @nl
    lda pick_cur
    sec
    sbc #1
    jmp @try
@nl:
    lsr a
    bcc @nd
    lda pick_cur
    clc
    adc #3
    jmp @try
@nd:
    lsr a
    bcc @again
    lda pick_cur
    sec
    sbc #3
@try:
    cmp pick_n
    bcs @again              ; also catches going below zero
    sta pick_cur
    jsr sfx_move
    lda cmd_verb
    cmp #V_ASK
    bne @scroll
    lda cmd_who             ; not while it is the person who is picked
    beq @scroll
    jsr pick_help
@scroll:
    ; Scroll by whole rows of three, three rows at a time.
    lda pick_cur
    sec
    sbc pick_top
    bcc @up
    cmp #PICKS_SHOWN
    bcs @down
@again:
    jmp @wait
@down:
    lda pick_top
    clc
    adc #PICKS_SHOWN
    sta pick_top
    jmp @draw
@up:
    lda pick_top
    sec
    sbc #PICKS_SHOWN
    sta pick_top
    jmp @draw

draw_picks:
    lda #17
    jsr blank_row
    lda pick_top
    sta k1
    lda #18
    sta k2
@row:
    jsr clear_line
    lda k2                  ; a blank row between words, always
    lsr a
    bcs @line
    lda #0
    sta k3
@w:
    ldy k1
    cpy pick_n
    bcs @skip
    ldx k3
    lda pick_x,x
    tax
    lda picks,y
    jsr line_pick
@skip:
    inc k1
    inc k3
    lda k3
    cmp #3
    bne @w
@line:
    lda k2
    jsr send_line
    inc k2
    lda k2
    cmp #23
    bne @row
    rts

; Picks are noun ids, 0 for the plain choice.
line_pick:
    bne @noun
    ldy cmd_verb
    cpy #V_ASK
    beq @hello
    ptr16 p0, str_plain
    jmp line_str
@hello:
    ptr16 p0, str_hello
    jmp line_str
@noun:
    jmp line_noun

pick_pointer:
    ; A mark in the corner when there are more words below.
    ldx #$F8
    lda pick_top
    clc
    adc #PICKS_SHOWN
    cmp pick_n
    bcs @last
    ldx #182
@last:
    stx OAM+8
    lda #S_NEXT
    sta OAM+9
    lda #0
    sta OAM+10
    lda #240
    sta OAM+11
    lda pick_cur
    sec
    sbc pick_top
    ldx #0
@r:
    cmp #3
    bcc @c
    sbc #3
    inx
    bne @r
@c:
    tay
    txa
    asl a
    asl a
    asl a
    asl a
    clc
    adc #143
    sta OAM+4
    lda #S_POINT
    sta OAM+5
    lda #0
    sta OAM+6
    lda pick_x,y
    asl a
    asl a
    asl a
    sec
    sbc #9
    sta OAM+7
    rts

