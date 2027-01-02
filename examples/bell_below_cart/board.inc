; -----------------------------------------------------------------------------
; Letter board. Letters that continue a word you know are bright, and the rest of
; that word shows after the line. SELECT takes it, START says the line, B rubs
; out, B on nothing leaves. Carry clear when a line was entered. In kb_mode 1 the
; line is meant for the stone. It is cut there only after START, and only if
; care_scan lets it pass: until then the picture shows bare stone.
; -----------------------------------------------------------------------------
keyboard:
    lda #0
    sta kb_said
    sta kb_warn
    sta care_ans
    sta line_len
    sta line
    sta kb_cur
    sta speaker
    lda #16                 ; the letters start right below, so give them air
    jsr blank_row
    jsr clear_text
    lda #3
    sta ui_mode
    ; Outside the story, in one place, for as long as anybody can type.
    jsr clear_line
    ptr16 p0, str_not_safe
    ldx #5
    jsr line_str
    lda #27
    jsr send_line
@redraw:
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
    jsr kb_note
    jmp @wait
@bare:
    lda kb_warn             ; twice means it
    bne @done
    inc kb_warn
    jsr sfx_no
    ptr16 p0, str_leave_bare
    jsr kb_note
    jmp @wait
@said:
    lda kb_mode
    beq @done
    jsr care_scan           ; not everything typed here belongs on a stone
    beq @done
    cmp #SAY_ROOM
    bne @page
    jsr sfx_click
    ptr16 p0, str_her_story
    jsr kb_note
    jmp @wait
@page:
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

; A word from the board, in place of its buttons until the next letter.
kb_note:
    jsr clear_line
    ldx #4
    jsr line_str
    lda #23
    jmp send_line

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
    inc kb_said
    ptr16 p0, str_line_full
    lda kb_mode
    beq kb_note
    ptr16 p0, str_stone_full
    jmp kb_note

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
    ldx #5                  ; and the button that takes it, if there is room
@room:
    lda linebuf+23,x
    bne @send
    dex
    bpl @room
    ldx #5
@button:
    lda str_select,x
    sta linebuf+24,x
    dex
    bpl @button
    bmi @send
@mark:
    lda #'_'
    sta linebuf+4,x
@send:
    lda #25
    jmp send_line

; What SELECT would add, in amber after the letters so far. X = line_len.
rest_of_word:
    lda kb_mode
    beq @word
    ptr16 p0, unknown
    ldy #0
    beq @c
@word:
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
    lda kb_said             ; a note stands there
    beq @buttons
    dec kb_said
    rts
@buttons:
    jsr clear_line
    ptr16 p0, str_keys
    lda kb_mode
    beq @say
    ptr16 p0, str_keys_stone
@say:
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
    lda kb_mode
    bne suggest_stone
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

; The same from the words the stone takes. Her name is not offered to somebody
; who does not have it. What SELECT would add goes to unknown.
suggest_stone:
    ptr16 p0, stone_words
    lda #FL_TRUENAME
    jsr has_flag
    bne @entry
    ptr16 p0, stone_words+STONE_NAMES
@entry:
    ldy #0
    lda (p0),y
    beq @r
    sta k0
    ldx word_at
@c:
    iny
    cpx line_len
    beq @fits
    lda (p0),y
    cmp line,x
    bne @next
    inx
    cpy k0
    bne @c
    beq @next               ; already whole
@fits:
    sty k1
    lda (p0),y
    jsr mask_letter
    lda word_at             ; no letters yet: no suggestion
    cmp line_len
    beq @next
    lda sug_n
    bne @next
    inc sug_n
    ldy k1
    ldx #0
@rest:
    lda (p0),y
    sta unknown,x
    inx
    cpy k0
    iny
    bcc @rest
    lda #0
    sta unknown,x
@next:
    jsr next_entry
    jmp @entry
@r:
    rts

; The key with letter A goes on with a word.
mask_letter:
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
    jsr mask_letter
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
    lda kb_mode
    bne complete_stone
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

complete_stone:
    ldx line_len
    ldy #0
@c:
    lda unknown,y
    beq @e
    cpx #STONE_COLS
    bcs @full
    sta line,x
    inx
    iny
    bne @c
@full:
    ldx line_len            ; the word does not fit
    lda #0
    sta line,x
    jmp sfx_no
@e:
    cpx #STONE_COLS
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
; What a typed line may be about, before anything reads it as a command. The
; writer's own words come before any word of the case. story::care is the same
; rule, and its tests have the sentences. Returns A = SAY_, 0 for the game.
; -----------------------------------------------------------------------------
care_scan:
    jsr @judge
    sta care_ans
    cmp #0
    rts
@judge:
    ldx line_len            ; the board leaves a space after a finished word
@trim:
    dex
    bmi @whole
    lda line,x
    cmp #' '
    bne @whole
    lda #0
    sta line,x
    stx line_len
    beq @trim
; Whole lines the game knows, whoever they are about.
@whole:
    lda kb_mode
    beq @plain
    ptr16 p0, kept_lines
    jsr whole_line
    bcs @r
@plain:
    ptr16 p0, plain_lines
    jsr whole_line
    bcc @phrases
    ldx kb_mode
    beq @r
    cmp #SAY_BOTH
    beq @care
@phrases:
    ptr16 p0, care_words
    jsr in_a_row
    bcs @care
    lda kb_mode
    beq @words
    ptr16 p0, care_stone
    jsr in_a_row
    bcc @words
@care:
    lda #SAY_CARE
@r:
    rts
; Every word by itself.
@words:
    ldx #0
    stx k2                  ; words so far
    stx care_or
    dex
    stx care_all            ; every word is of a kind that may stand
    inx
    ldy #W_SAFE|W_VERB
    lda kb_mode
    beq @kind
    ldy #S_FIT
@kind:
    sty care_mask
@word:
    lda line,x
    beq @end
    cmp #' '
    bne @look
    inx
    bne @word
@look:
    stx word_at
    jsr wait_frame
    ldx word_at
    jsr word_class
    pha
    ora care_or
    sta care_or
    pla
    ldy k2
    bne @more
    sta care_1
@more:
    inc k2
    and care_mask
    bne @word
    sta care_all
    beq @word
@end:
    lda kb_mode
    beq @typed
    lda care_all
    beq @room
    lda care_or
    and #S_HER
    bne @none
@room:
    lda #SAY_ROOM
    rts
@none:
    lda #0
    rts
@typed:
    lda care_or
    lsr a                   ; the writer
    bcc @others
    ; CAN I HAVE THE KEY, TELL ME ABOUT THE ROPE, I LOOK AT THE SIGN.
    lda care_all
    beq @quiet
    lda care_or
    and #W_VERB
    beq @quiet
    lda care_or
    and #W_NOUN
    beq @quiet
    lda care_or
    and #W_DARK
    beq @none
    lda care_or
    and #W_TALK
    bne @none
@quiet:
    lda #SAY_QUIET
    rts
@others:
    lda care_or             ; SISTER DROWNED
    bpl @real
    lda k2
    cmp #2
    bcc @none
    lda care_or
    and #W_VERB|W_TALK
    beq @quiet
@real:
    lda care_1              ; ARE YOU REAL
    and #W_VERB|W_SAFE
    cmp #W_VERB|W_SAFE
    bne @none
    lda care_or
    and #W_REAL
    beq @none
    lda #SAY_REAL
    rts

; The letter at line,X, over an apostrophe. Z set at the end.
line_at:
    lda line,x
    cmp #$27
    bne @r
    inx
    bne line_at
@r:
    cmp #0
    rts

; Is the line one of the entries at p0: length, letters, answer? Carry set and
; the answer in A if it is.
whole_line:
    ldy #0
    lda (p0),y
    beq @no
    sta k0                  ; letters
    ldx #0
@c:
    iny
    jsr line_at
    cmp (p0),y
    bne @next
    inx
    cpy k0
    bne @c
    jsr line_at
    bne @next
    iny
    lda (p0),y
    sec
    rts
@next:
    jsr next_entry
    jmp whole_line
@no:
    clc
    rts

; Does one of the entries at p0, length and letters, stand in the line as whole
; words? Carry set if it does.
in_a_row:
    dec care_n              ; the picture goes on moving meanwhile
    bpl @read
    lda #9
    sta care_n
    jsr wait_frame
@read:
    ldy #0
    lda (p0),y
    beq @no
    sta k0
    ldx #0
@from:
    stx k1
    ldy #0
@c:
    iny
    jsr line_at
    cmp (p0),y
    bne @along
    inx
    cpy k0
    bne @c
    jsr line_at
    beq @yes
    cmp #' '
    beq @yes
@along:
    ldx k1                  ; on to the next word of the line
@w:
    lda line,x
    beq @nx
    inx
    cmp #' '
    bne @w
    beq @from
@nx:
    lda k0                  ; no class byte in this table
    sec
    adc p0
    sta p0
    bcc in_a_row
    inc p0+1
    bne in_a_row
@yes:
    sec
    rts
@no:
    clc
    rts

; p0 on to the next entry of a table of length, letters, class.
next_entry:
    ldy #0
    lda (p0),y
    clc
    adc #2
    adc p0
    sta p0
    bcc @r
    inc p0+1
@r:
    rts

; The class of the word at line,X in A, 0 if it is in no table. X = its end.
; The stone has a table of its own.
word_class:
    stx word_at
    lda kb_mode
    beq @typed
    ptr16 p0, stone_words
    jmp @entry
@typed:
    ; I V are the letters on the stone, and that I is not the player.
    lda line,x
    cmp #'I'
    bne @find
    lda line+1,x
    cmp #' '
    bne @find
    lda line+2,x
    cmp #'V'
    bne @find
    lda line+3,x
    beq @stone
    cmp #' '
    bne @find
@stone:
    inx
    lda #W_SAFE|W_NOUN
    rts
@find:
    ptr16 p0, writer_words
@entry:
    ldy #0
    lda (p0),y
    beq @none
    sta k0
    ldx word_at
@c:
    iny
    jsr line_at
    cmp (p0),y
    bne @next
    inx
    cpy k0
    bne @c
    jsr line_at
    beq @hit
    cmp #' '
    beq @hit
@next:
    jsr next_entry
    jmp @entry
@hit:
    iny
    lda (p0),y
    rts
@none:
    ldx word_at
@skip:
    lda line,x
    beq @r
    cmp #' '
    beq @r
    inx
    bne @skip
@r:
    lda #0
    rts

; Carry set if the typed line was answered out of the story. No time passes and
; the line is wiped. Carry clear: read the line, which may now be HELP, LOOK or
; ASK, with a name.
care_check:
    jsr care_scan
    beq @read
    cmp #SAY_BYE
    bne @not_bye
    jsr default_person      ; a goodbye to nobody is not the end of a talk
    lda #SAY_BYE
    bcc care_answered
    lda #SAY_QUIET
    sta care_ans
@not_bye:
    cmp #SAY_BOTH
    bcc care_answered
    bne @as_if
    lda #SAY_CARE           ; the writer first, and no advice about the game
    jsr care_answered
    jsr draw_status
    ldx #LN_GAMEHELP        ; only where it can be had
    jsr f_say_line
    sec
    rts
@as_if:
    sta k2
    jsr clear_line
    ldx #0
    lda k2
    cmp #SAY_HELP
    beq @help
    cmp #SAY_LOOK
    beq @look
    lda #V_ASK
    jsr line_verb
    lda k2
    cmp #SAY_GREET
    beq @cut
    ; WHO ARE YOU: ask whoever it is about themselves.
    stx k3
    jsr default_person
    bcs @alone
    ldx k3
    jsr @name
    jsr @name
    jmp @cut
@alone:
    jsr clear_line
    ldx #0
@look:
    lda #V_LOOK
    bne @verb
@help:
    lda #V_HELP
@verb:
    jsr line_verb
@cut:
    ldx #31
@copy:
    lda linebuf,x
    sta line,x
    dex
    bpl @copy
@read:
    clc
    rts
@name:
    lda #' '
    sta linebuf,x
    inx
    lda cmd_who
    jmp line_noun

; A = which answer.
care_answered:
    cmp #SAY_SORRY
    bcs @small
    jsr care_say
    ldx st_place
    lda place_song,x
    jsr song_play
    sec
    rts
@small:
    cmp #SAY_CLOCK
    bne @say
    jsr clock_word
    lda #SAY_CLOCK
@say:
    jsr care_line
    sec
    rts
; The music stops for it, and the top of the page says where it stands.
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
    sta ui_mode
    jsr clear_text
    jsr clear_line
    ptr16 p0, str_outside
    ldx #2
    jsr line_str
    jsr line_amber
    lda #16
    jsr send_line
    pla
care_line:
    clc
    adc #LN_CARE-1
    tax
    jmp f_say_line

; The hour as the word a page can print.
clock_word:
    jsr clear_line
    lda st_turn
    ldx #0
    jsr line_time
    ldx #5
@c:
    lda linebuf,x
    sta unknown,x
    dex
    bpl @c
    rts
str_outside:    .byte "OUTSIDE THE STORY", 0

kb_max:         .byte 26, 22
kb_up:          .byte 19, 22, 25
key_row:        .byte 0,0,0,0,0,0,0,0,0, 1,1,1,1,1,1,1,1,1, 2,2,2,2,2,2,2,2,2
key_col:        .byte 3,6,9,12,15,18,21,24,27, 3,6,9,12,15,18,21,24,27, 3,6,9,12,15,18,21,24,27
key_low:        .byte 4, 11, 20
str_not_safe:   .byte "NOT SAFE? TYPE HELP ME", 0
str_select:     .byte 'S'+$7F, 'E'+$7F, 'L'+$7F, 'E'+$7F, 'C'+$7F, 'T'+$7F
str_say_what:   .byte "Nothing typed yet", 0
str_leave_bare: .byte "START again leaves it bare", 0
str_her_story:  .byte "Room only for her story", 0
str_line_full:  .byte "No room for more", 0
str_stone_full: .byte "The stone is full", 0
str_keys:       .byte "  space  B erase  START say", 0
str_keys_stone: .byte "  space  B erase  START carve", 0
