; -----------------------------------------------------------------------------
; Letter board. Letters that continue a word you know are bright, and the rest of
; that word shows after the line. SELECT takes it, START says the line, B rubs
; out, B on nothing leaves. Carry clear when a line was entered. In kb_mode 1 the
; line goes on the stone, and the picture above shows it as it is cut.
; -----------------------------------------------------------------------------
keyboard:
    lda #0
    sta kb_said
    sta kb_warn
    sta line_len
    sta line
    sta kb_cur
    sta speaker
    lda #16                 ; the letters start right below, so give them air
    jsr blank_row
    jsr clear_text
    lda #3
    sta ui_mode
    jsr kb_help
@redraw:
    lda kb_said
    beq @look
    dec kb_said
    bne @look
    jsr kb_help
@look:
    jsr suggest
    jsr idle_frame          ; looking words up is a frame of work by itself
    jsr draw_typed
    jsr idle_frame
    jsr draw_keys
@wait:
    jsr key_pointer
    jsr idle_frame
    jsr take_pad
    sta pressed
    beq @wait
    and #BTN_START
    beq @ns
@say:
    lda line_len
    bne @said
    lda kb_mode
    bne @bare
    jsr sfx_no
    ptr16 p0, str_say_what
    lda #1
    sta kb_said
    jsr help_line
    jmp @wait
@bare:
    lda kb_warn             ; twice means it
    bne @done
    inc kb_warn
    jsr sfx_no
    ptr16 p0, str_leave_bare
    lda #1
    sta kb_said
    jsr help_line
    jmp @wait
@said:
    lda kb_mode
    beq @done
    jsr care_scan           ; not everything typed here belongs on a stone
    beq @done
    jsr care_say
    jmp keyboard
@done:
    jsr kb_leave
    clc
    rts
@ns:
    lda pressed
    and #BTN_SELECT
    beq @nsel
    jsr complete
    jmp @redraw
@nsel:
    lda pressed
    and #BTN_B
    beq @nb
@rub:
    lda line_len
    beq @quit
    dec line_len
    ldx line_len
    lda #0
    sta line,x
    jsr sfx_click
    jmp @redraw
@quit:
    lda kb_mode
    beq @out
    jmp @wait
@out:
    jsr kb_leave
    sec
    rts
@nb:
    lda pressed
    and #BTN_A
    beq @dir
    ldx kb_cur
    cpx #27
    bcc @letter
    beq @space
    cpx #28
    beq @rub_soft
    jmp @say
@rub_soft:
    lda line_len
    bne @rub
    jmp @wait
@space:
    lda #' '
    bne @type
@letter:
    txa
    clc
    adc #'A'
    cpx #26
    bne @type
    lda #$27                ; apostrophe
@type:
    jsr type_char
    jmp @redraw
@dir:
    jsr kb_move
    jmp @wait

kb_help:
    ptr16 p0, str_help_type
    lda kb_mode
    beq @h
    ptr16 p0, str_help_stone
@h:
    jmp help_line

kb_leave:
    lda kb_mode             ; an ending has no status row to put back
    bne @bare
    jsr draw_status
@bare:
    lda #$F8
    sta OAM+4
    lda #0
    sta ui_mode
    jmp sfx_click

type_char:
    sta t0
    lda line_len
    ldy kb_mode
    cmp kb_max,y
    bcs @full
    tax
    lda t0
    sta line,x
    inx
    lda #0
    sta line,x
    stx line_len
    sta kb_warn             ; a new line gets a new warning
    jmp sfx_click
@full:
    jsr sfx_no
    lda #2
    sta kb_said
    ptr16 p0, str_line_full
    lda kb_mode
    beq @f
    ptr16 p0, str_stone_full
@f:
    jmp help_line

; 3 rows of 9, then SPACE, ERASE, SAY (27, 28, 29).
kb_move:
    jsr sfx_move
    lda pressed
    lsr a
    bcc @l
    inc kb_cur
    lda kb_cur
    cmp #30
    bcc @r
    lda #0
    sta kb_cur
@r:
    rts
@l:
    lsr a
    bcc @d
    dec kb_cur
    bpl @r
    lda #29
    sta kb_cur
    rts
@d:
    lsr a
    bcc @u
    lda kb_cur
    cmp #27
    bcs @top
    cmp #18
    bcs @to_bottom
    adc #9
    sta kb_cur
    rts
@top:
    sbc #27
    tax
    lda kb_up,x
    sec
    sbc #18
    sta kb_cur
    rts
@to_bottom:
    ldx #27
    cmp #21
    bcc @b
    inx
    cmp #24
    bcc @b
    inx
@b:
    stx kb_cur
    rts
@u:
    lda kb_cur
    cmp #27
    bcs @from_bottom
    sec
    sbc #9
    bcs @s
    adc #27
    jmp @to_bottom
@from_bottom:
    sbc #27
    tax
    lda kb_up,x
@s:
    sta kb_cur
    rts

key_pointer:
    ldx kb_cur
    cpx #27
    bcs @low
    lda key_row,x
    asl a
    asl a
    asl a
    asl a
    adc #135
    sta OAM+4
    lda key_col,x
    bne @x
@low:
    lda #183
    sta OAM+4
    lda key_low-27,x
@x:
    asl a
    asl a
    asl a
    sec
    sbc #9
    sta OAM+7
    lda #S_POINT
    sta OAM+5
    lda #0
    sta OAM+6
    rts

draw_typed:
    jsr clear_line
    lda #5
    sta linebuf+2
    ldx #0
@c:
    cpx line_len
    beq @caret
    lda line,x
    sta linebuf+4,x
    inx
    bne @c
@caret:
    lda sug_n
    beq @mark
    jsr rest_of_word
    jmp @send
@mark:
    lda #'_'
    sta linebuf+4,x
@send:
    lda #25
    jsr send_line
    lda kb_mode
    beq @r
    ptr16 p0, line
    jmp stone_letters
@r:
    rts

; What SELECT would add, in amber after the letters so far. X = line_len.
rest_of_word:
    stx k0
    lda sugs
    cmp #64
    bcs @verb
    tay
    lda noun_lo-1,y
    sta p0
    lda noun_hi-1,y
    bne @go
@verb:
    sbc #63
    tay
    lda verb_lo-1,y
    sta p0
    lda verb_hi-1,y
@go:
    sta p0+1
    lda line_len
    sec
    sbc word_at
    tay
@c:
    lda (p0),y
    beq @e
    cpx #26
    bcs @e
    clc
    adc #$7F
    sta linebuf+4,x
    inx
    iny
    bne @c
@e:
    rts

draw_keys:
    lda #0
    sta k0                  ; key
    lda #17
    sta k2
@row:
    jsr clear_line
@k:
    ldx k0
    lda key_col,x
    tay
    cpx #26
    beq @apos
    txa
    jsr key_bright
    sta linebuf,y
    jmp @n
@apos:
    lda #$27
    sta linebuf,y
@n:
    inc k0
    lda k0
    cmp #9
    beq @send
    cmp #18
    beq @send
    cmp #27
    bne @k
@send:
    lda k2
    jsr send_line
    inc k2
    inc k2
    lda k2
    cmp #23
    bne @row
    jsr clear_line
    ptr16 p0, str_keys
    ldx #2
    jsr line_str
    jsr line_amber
    lda #23
    jmp send_line

; A = letter 0-25. Bright if a known word goes on with it. Keeps Y.
key_bright:
    sta t0
    lsr a
    lsr a
    lsr a
    tax
    lda kb_mask,x
    sta t1
    lda t0
    and #7
    tax
    lda bit_mask,x
    and t1
    beq @dim
    lda t0
    clc
    adc #'A'
    rts
@dim:
    lda t0
    clc
    adc #$C0
    rts

; Word ids: 1-63 nouns, 64+ verbs. Print at X.
line_word:
    cmp #64
    bcc @n
    sbc #63
    jmp line_verb
@n:
    jmp line_noun

; Work out which known words start with the last typed word.
suggest:
    lda #0
    sta sug_n
    sta kb_mask
    sta kb_mask+1
    sta kb_mask+2
    sta kb_mask+3
    lda kb_mode
    beq @cmd
    lda #$FF
    sta kb_mask
    sta kb_mask+1
    sta kb_mask+2
    sta kb_mask+3
    rts
@cmd:
    ; Start of the last word.
    ldx line_len
@b:
    dex
    bmi @s0
    lda line,x
    cmp #' '
    bne @b
@s0:
    inx
    stx word_at
    txa
    bne @nouns
    lda #1
@v:
    sta k3
    tax
    lda verb_lo-1,x
    sta p0
    lda verb_hi-1,x
    sta p0+1
    lda k3
    clc
    adc #63
    jsr try_word
    lda k3
    clc
    adc #1
    cmp #VERBS_SHOWN+1
    bne @v
    jsr wait_frame
@nouns:
    lda #1
@n:
    sta k3
    jsr has_flag
    beq @skip
    ldx k3
    lda noun_lo-1,x
    sta p0
    lda noun_hi-1,x
    sta p0+1
    lda k3
    jsr try_word
@skip:
    lda k3
    clc
    adc #1
    cmp #NOUNS+1
    bne @n
    rts

; A = word id, p0 = letters. Compare with line from word_at.
try_word:
    sta t2
    ldy #0
    ldx word_at
@c:
    cpx line_len
    beq @fits
    lda (p0),y
    beq @r
    cmp line,x
    bne @r
    inx
    iny
    bne @c
@fits:
    lda (p0),y
    beq @r                  ; already whole
    sec
    sbc #'A'
    sta t0
    lsr a
    lsr a
    lsr a
    tax
    lda t0
    and #7
    tay
    lda bit_mask,y
    ora kb_mask,x
    sta kb_mask,x
    cpx #4
    lda word_at
    cmp line_len
    beq @r                  ; no letters yet: no suggestion
    ldy sug_n
    cpy #3
    bcs @r
    lda t2
    sta sugs,y
    inc sug_n
@r:
    rts

; Put the first suggestion in place of the half word.
complete:
    lda sug_n
    bne @go
    jmp sfx_no
@go:
    jsr clear_line
    lda sugs
    ldx #0
    jsr line_word
    ldx word_at
    ldy #0
@c:
    lda linebuf,y
    beq @e
    cpx #27
    bcs @e
    sta line,x
    inx
    iny
    bne @c
@e:
    cpx #27
    bcs @z
    lda #' '
    sta line,x
    inx
@z:
    lda #0
    sta line,x
    stx line_len
    jmp sfx_click

; -----------------------------------------------------------------------------
; Words that may mean the person holding the pad is not all right. story::care
; is the same rule, and its tests have the sentences. Returns A = 0 nothing,
; 1 care, 2 sorrow for a death, 3 nobody here is real.
; -----------------------------------------------------------------------------
care_scan:
    lda #0
    sta care_met
    ptr16 p0, care_words
@entry:
    ldy #0
    lda (p0),y
    beq @judge
    sta k0                  ; letters in the phrase
    ldx #0
@from:
    stx k1
    ldy #1
@c:
    lda (p0),y
    cmp line,x
    bne @along
    inx
    cpy k0
    beq @whole
    iny
    bne @c
@whole:
    lda line,x
    beq @hit
    cmp #' '
    beq @hit
@along:
    ldx k1                  ; on to the next word of the line
@w:
    lda line,x
    beq @next
    inx
    cmp #' '
    bne @w
    beq @from
@hit:
    ldy k0
    iny
    lda (p0),y
    ora care_met
    sta care_met
@next:
    lda k0
    clc
    adc #2
    adc p0
    sta p0
    bcc @entry
    inc p0+1
    bne @entry
@judge:
    jsr @answer
    sta care_ans
    cmp #0
    rts
@answer:
    lda care_met
    lsr a                   ; a word that is enough by itself
    bcs @care
    bit care_met
    bmi @no                 ; I V, the letters on the stone
    lda care_met
    and #CARE_SELF|CARE_HARM
    cmp #CARE_SELF|CARE_HARM
    beq @care
    lda kb_mode
    bne @no                 ; a stone may speak of the dead
    lda care_met
    and #CARE_LOSS
    beq @away
    lda care_met
    and #CARE_SELF|CARE_KIN
    bne @sorry
@away:
    lda care_met
    and #CARE_AWAY
    beq @real
    lda care_met
    and #CARE_KIN
    bne @sorry
@real:
    bit care_met
    bvs @is_real
@no:
    lda #0
    rts
@care:
    lda #1
    rts
@sorry:
    lda #2
    rts
@is_real:
    lda #3
    rts

; Carry set if the typed line was answered out of the story. No time passes and
; the line is wiped.
care_check:
    jsr care_scan
    bne care_answered
    clc
    rts
care_answered:
    jsr care_say
    ldx st_place
    lda place_song,x
    jsr song_play
    sec
    rts
; A = which answer. The music stops for it.
care_say:
    pha
    jsr stop_song
    ldx #31
    lda #0
@z:
    sta line,x
    dex
    bpl @z
    sta line_len
    pla
    clc
    adc #LN_CARE-1
    tax
    jmp f_say_line

kb_max:         .byte 26, 22
kb_up:          .byte 19, 22, 25
key_row:        .byte 0,0,0,0,0,0,0,0,0, 1,1,1,1,1,1,1,1,1, 2,2,2,2,2,2,2,2,2
key_col:        .byte 3,6,9,12,15,18,21,24,27, 3,6,9,12,15,18,21,24,27, 3,6,9,12,15,18,21,24,27
key_low:        .byte 5, 14, 23
str_help_type:  .byte "START say it  SELECT finish", 0
str_help_stone: .byte "START carve it   B rub out", 0
str_say_what:   .byte "Nothing typed yet", 0
str_leave_bare: .byte "START again leaves it bare", 0
str_line_full:  .byte "No room for more", 0
str_stone_full: .byte "The stone is full", 0
str_keys:       .byte "   SPACE    ERASE    SAY", 0
