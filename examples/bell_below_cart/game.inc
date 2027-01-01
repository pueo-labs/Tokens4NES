; =============================================================================
; The case: flags, commands, rules, the clock and the endings.
; =============================================================================

; A = flag id. Returns nonzero (Z clear) if set. Keeps nothing.
has_flag:
    jsr flag_at
    lda st_flags,x
    and bit_mask,y
    rts
set_flag:
    jsr flag_at
    lda st_flags,x
    ora bit_mask,y
    sta st_flags,x
    rts
clear_flag:
    jsr flag_at
    lda bit_mask,y
    eor #$FF
    and st_flags,x
    sta st_flags,x
    rts
flag_at:
    sta tmp_flag
    and #7
    tay
    lda tmp_flag
    lsr a
    lsr a
    lsr a
    tax
    rts

; -----------------------------------------------------------------------------
main:
    jsr load_ui
    jsr load_game
title:
    jsr fade_out
    jsr song_title
    ldx #SC_TITLE
    jsr load_scene
    ; Menu on the near bank, under the water.
    at $2321                ; row 25
    lda st_live
    sta title_sel
    beq @new
    ptr16 p0, str_menu2
    jmp @m
@new:
    ptr16 p0, str_menu1
@m:
    jsr puts
    at $2361                ; row 27
    ptr16 p0, str_byline
    jsr puts
    jsr count_ends
    ora #'0'
    sta DATA
    ptr16 p0, str_of6
    jsr puts
    ; Everything under the water uses the lamp palette.
    at $23F0
    lda #$FF
    ldx #16
@at:
    sta DATA
    dex
    bne @at
    lda #$98
    sta exit_ctrl
    lda #0
    sta ui_mode
    sta hold_t
    sta toll_wait
    lda #2
    ldy #126
    jsr show
    jsr fade_in
@l:
    jsr wait_frame
    ; The town tolls for the first time two seconds in, then once for each time through the tune.
    inc hold_t
    lda hold_t
    cmp #150
    bne @nt
    dec toll_wait
    bpl @nt
    lda #9                  ; about forty seconds, once through the tune
    sta toll_wait
    lda ring_state
    bne @nt
    jsr ring_open
    jsr sfx_toll
@nt:
    jsr title_pointer
    jsr take_pad
    sta pressed
    lda st_live
    beq @go
    lda pressed
    and #BTN_LEFT|BTN_RIGHT|BTN_SELECT|BTN_UP|BTN_DOWN
    beq @go
    lda title_sel
    eor #1
    sta title_sel
    jsr sfx_move
@go:
    lda pressed
    and #BTN_A|BTN_START
    beq @l
    jsr sfx_click
    jsr fade_out
    jsr stop_song
    lda title_sel
    beq *+5
    jmp resume
    jsr new_night
    jsr intro
    jmp resume

title_pointer:
    lda #S_POINT
    sta OAM+5
    lda #0
    sta OAM+6
    lda #199
    sta OAM+4
    ldx #38
    lda st_live
    beq @p
    ldx #14
    lda title_sel
    bne @p
    ldx #126
@p:
    stx OAM+7
    rts

puts:
    ldy #0
@c:
    lda (p0),y
    beq @r
    sta DATA
    iny
    bne @c
@r:
    rts

count_ends:
    lda mt_ends
    ldx #0
@c:
    lsr a
    bcc @n
    inx
@n:
    cmp #0
    bne @c
    txa
    rts

new_night:
    ldx #mt_first-st-1
    lda #0
@z:
    sta st,x
    dex
    bpl @z
    ldx #3
@p:
    lda home,x
    sta np_place,x
    sta np_seen,x
    lda #1
    sta np_trust,x
    dex
    bpl @p
    ; What a newcomer already knows.
    ldx #first_words_n-1
@w:
    stx k0
    lda first_words,x
    jsr set_flag
    ldx k0
    dex
    bpl @w
    lda mt_ends
    and #%00111000          ; a night that named her leaves a mark
    beq @s
    lda #FL_BEFORE
    jsr set_flag
@s:
    lda #1
    sta st_live
    rts

intro:
    lda #0
    sta st_place
    ldx #SC_SHORE
    jsr stage
    lda #1
    jsr song_play
    jsr fade_in
    ldx #LN_INTRO1
    jsr say_line
    jmp fade_out

; Load picture X with the text area under it.
stage:
    jsr load_scene
    lda #$FF
    sta face_now
    ; Text rows take the lamp palette.
    at $23E0
    lda #$FF
    ldx #32
@a:
    sta DATA
    dex
    bne @a
    lda #$98
    sta exit_ctrl
    ldx t7
    lda scene_water,x
    beq @dry
    sec
    sbc #2
    tay
    lda #2
    jmp show
@dry:
    ldy #126
    lda #1
    jmp show

resume:
    jsr arrive
    jsr save_game
; -----------------------------------------------------------------------------
play:
    lda ending
    beq @on
    jmp finish
@on:
    jsr clear_text
    jsr draw_place
bar:
    lda #0
    sta cmd_verb
    sta cmd_who
    sta cmd_a
    sta cmd_b
    sta speaker
    jsr draw_cmd
    jsr draw_bar
    ptr16 p0, str_help_bar
    jsr help_line
    lda #1
    sta ui_mode
    lda #0
    sta pad_edge            ; a press meant for the text is not a choice
@wait:
    jsr bar_pointer
    jsr idle_frame
    jsr take_pad
    sta pressed
    beq @wait
    and #BTN_SELECT
    bne @type
    lda pressed
    and #BTN_START
    bne @notes
    lda pressed
    and #BTN_A
    bne @pick
    jsr bar_move
    jmp @wait
@type:
    jsr leave_bar
    lda #0
    sta kb_mode
    jsr keyboard
    bcs play
    jsr parse
    bcs @back
    jsr draw_cmd
    jsr run_cmd
@back:
    jmp play
@notes:
    jsr leave_bar
    jsr notes
    jmp play
@pick:
    jsr leave_bar
    ldx bar_cur
    lda bar_verb,x
    sta cmd_verb
    jsr choose
    bcs @back
    jsr run_cmd
    jmp play

leave_bar:
    lda #$F8
    sta OAM+4
    lda #0
    sta ui_mode
    jmp sfx_click

bar_pointer:
    ldx bar_cur
    lda bar_col,x
    asl a
    asl a
    asl a
    sec
    sbc #9
    sta OAM+7
    lda #151
    cpx #6
    bcc @y
    lda #167
@y:
    sta OAM+4
    lda #S_POINT
    sta OAM+5
    lda #0
    sta OAM+6
    rts

bar_move:
    lda pressed
    lsr a
    bcc @l
    inc bar_cur
    lda bar_cur
    cmp #11
    bcc @s
    lda #0
    beq @s
@l:
    lsr a
    bcc @v
    dec bar_cur
    bpl @q
    lda #10
    bne @s
@v:
    lda bar_cur
    cmp #6
    bcs @up
    adc #6
    cmp #11
    bcc @s
    lda #10
    bne @s
@up:
    sbc #6
@s:
    sta bar_cur
@q:
    jmp sfx_move

; -----------------------------------------------------------------------------
; Fill in the command for cmd_verb by picking words. Carry set if the player
; backed out.
; -----------------------------------------------------------------------------
choose:
    lda cmd_verb
    cmp #V_NOTES
    beq @now
    cmp #V_WAIT
    beq @now
    cmp #V_RING
    beq @now
    jsr draw_cmd
    lda cmd_verb
    cmp #V_ASK
    beq @person
    cmp #V_SHOW
    beq @person
    cmp #V_GIVE
    bne @words
@person:
    jsr list_people
    lda pick_n
    bne @some
    ldx #LN_NOBODY_HERE
    jsr say_line
    sec
    rts
@now:
    clc
    rts
@some:
    cmp #2
    bcc @only
    ptr16 p0, str_help_who
    jsr help_line
    jsr picker
    bcc *+5
    jmp @out
    bcc @got
@only:
    lda picks
@got:
    sta cmd_who
    jsr draw_cmd
@words:
    jsr list_words
    lda pick_n
    bne @any
    ldx #LN_NOTHING
    jsr say_line
    sec
    rts
@any:
    ptr16 p0, str_help_one
    lda cmd_verb
    cmp #V_ASK
    bne @help
    ptr16 p0, str_help_two
@help:
    jsr help_line
    jsr picker
    bcs @out
    sta cmd_a
    stx k0
    lda cmd_verb
    cmp #V_THINK
    beq @second
    cmp #V_ASK
    bne @now
    lda cmd_a
    beq @now
    lda k0
    and #BTN_SELECT
    beq @now
@second:
    jsr draw_cmd
    jsr list_words
    ptr16 p0, str_help_one
    jsr help_line
    jsr picker
    bcs @undo
    cmp cmd_a
    bne *+5
    jmp @now
    sta cmd_b
    jsr draw_cmd
    clc
    rts
@undo:
    lda #0
    sta cmd_a
    jsr draw_cmd
    jmp @words
@out:
    rts

; picks = the people here, as noun ids 1-4.
list_people:
    lda #0
    sta pick_n
    tax
@p:
    lda np_place,x
    cmp st_place
    bne @n
    ldy pick_n
    txa
    clc
    adc #1
    sta picks,y
    inc pick_n
@n:
    inx
    cpx #4
    bne @p
    rts

; picks = the words cmd_verb can use now.
list_words:
    lda #0
    sta pick_n
    lda cmd_verb
    cmp #V_LOOK
    beq @things
    cmp #V_TAKE
    beq @things
    cmp #V_SHOW
    beq @items
    cmp #V_GIVE
    beq @items
    cmp #V_GO
    beq @places
    ldy #8
    cmp #V_WRITE
    beq @class
    ldy #2
    cmp #V_THINK
    beq @class
    ldy #1
    lda cmd_a
    bne @class              ; a second topic cannot be a greeting
    lda #0
    jsr pick_add
    ldy #1
@class:
    sty k1
    lda #1
@n:
    sta k0
    tax
    lda noun_class-1,x
    and k1
    beq @skip
    lda k0
    cmp cmd_who
    beq @skip               ; nobody is their own subject
    jsr has_flag
    beq @skip
    lda k0
    jsr pick_add
@skip:
    lda k0
    clc
    adc #1
    cmp #NOUNS+1
    bne @n
    rts
@things:
    lda cmd_verb
    cmp #V_LOOK
    bne @t1
    lda #0
    jsr pick_add
@t1:
    lda st_place
    asl a
    asl a
    asl a
    sta k0
@t:
    ldx k0
    lda things,x
    beq @r
    jsr pick_add
    inc k0
    bne @t
@r:
    rts
@items:
    ldx #0
@i:
    stx k0
    lda item_flag,x
    jsr has_flag
    beq @in
    ldx k0
    lda item_noun,x
    jsr pick_add
@in:
    ldx k0
    inx
    cpx #ITEMS
    bne @i
    rts
@places:
    ldx #0
@g:
    cpx st_place
    beq @gn
    lda place_nouns,x
    jsr pick_add
@gn:
    inx
    cpx #7
    bne @g
    rts
pick_add:
    ldy pick_n
    sta picks,y
    inc pick_n
    rts

; -----------------------------------------------------------------------------
; Read the typed line into the same command. Carry set if it made no sense, in
; which case the reason has been said and no time has passed.
; -----------------------------------------------------------------------------
parse:
    lda #0
    sta cmd_verb
    sta cmd_who
    sta cmd_a
    sta cmd_b
    sta noun_n
    sta saw_ask
    sta k3                  ; position in line
@word:
    ldx k3
@sp:
    lda line,x
    beq @end
    cmp #' '
    bne @start
    inx
    bne @sp
@start:
    stx k3
    jsr find_word
    bcs @unknown
    ldx word_len
    stx k3
    cmp #W_SKIP
    beq @word
    cmp #W_QUERY
    beq @query
    cmp #64
    bcs @verb
    ldy noun_n
    cpy #3
    bcs @word
    sta nouns_in,y
    inc noun_n
    bne @word
@query:
    inc saw_ask
    bne @word
@verb:
    sbc #63
    ldy cmd_verb
    bne @word
    sta cmd_verb
    beq @word
    bne @word
@unknown:
    ; Say which word it was.
    ldx k3
    ldy #0
@u:
    lda line,x
    beq @ud
    cmp #' '
    beq @ud
    sta unknown,y
    inx
    iny
    cpy #23
    bne @u
@ud:
    lda #0
    sta unknown,y
    ldx #LN_UNKNOWN
@fail:
    jsr say_line
    sec
    rts
@end:
    lda cmd_verb
    bne @nouns
    lda noun_n
    bne @guess
    lda saw_ask
    bne @guess
    ldx #LN_EMPTY
    bne @fail
@guess:
    ; A bare question or a bare noun: ask if someone is here, else look.
    jsr list_people
    ldx #V_ASK
    lda pick_n
    bne @gv
    ldx #LN_NOBODY_HERE
    lda saw_ask
    bne @fail
    ldx #V_LOOK
@gv:
    stx cmd_verb
@nouns:
    lda cmd_verb
    jsr wants_person
    bcc @plain
    ; First noun names the listener if it is a person who is here.
    lda noun_n
    beq @done
    lda nouns_in
    cmp #5
    bcs @plain
    tax
    lda np_place-1,x
    cmp st_place
    beq @here
    lda cmd_verb
    cmp #V_ACCUSE
    beq @absent
    cmp #V_STOP
    beq @absent
    lda noun_n
    cmp #2
    bcc @plain
@absent:
    ldx #LN_NOT_HERE
    bne @fail
@here:
    stx cmd_who
    lda nouns_in+1
    ldy nouns_in+2
    ldx noun_n
    dex
    jmp @store
@plain:
    lda nouns_in
    ldy nouns_in+1
    ldx noun_n
@store:
    cpx #0
    beq @done
    sta cmd_a
    cpx #1
    beq @done
    cpy cmd_a
    beq @done
    sty cmd_b
@done:
    clc
    rts

; A = verb. Carry set if it is said to a person.
wants_person:
    cmp #V_ASK
    beq @y
    cmp #V_SHOW
    beq @y
    cmp #V_GIVE
    beq @y
    cmp #V_ACCUSE
    beq @y
    cmp #V_STOP
    beq @y
    clc
    rts
@y:
    sec
    rts

; Look up the word at line,X. A = id, word_len = where it ended. Carry set if
; it is not in the dictionary. The dictionary is length, letters, id.
find_word:
    stx k0
    lda #rules_bank
    jsr setbank
    ptr16 dict, dict_addr
@entry:
    ldy #0
    lda (dict),y
    beq @none
    sta k1
    ldx k0
@c:
    iny
    lda (dict),y
    cmp line,x
    bne @next
    inx
    cpy k1
    bne @c
    lda line,x
    beq @hit
    cmp #' '
    beq @hit
@next:
    lda k1
    clc
    adc #2
    adc dict
    sta dict
    bcc @entry
    inc dict+1
    bne @entry
@hit:
    stx word_len
    iny
    lda (dict),y
    clc
    rts
@none:
    sec
    rts

; -----------------------------------------------------------------------------
; Carry out the command. Both input paths end here.
; -----------------------------------------------------------------------------
run_cmd:
    lda #0
    sta prefix
    sta ev_n
    lda cmd_verb
    cmp #V_GO
    bne @ng
    jmp cmd_go
@ng:
    cmp #V_NOTES
    bne @nn
    jmp notes
@nn:
    cmp #V_WAIT
    bne @nw
    jmp cmd_wait
@nw:
    cmp #V_WRITE
    bne @nr
    jmp cmd_write
@nr:
    jsr wants_person
    bcc @rule
    lda cmd_who
    bne @who
    jsr default_person
    bcs @alone
@who:
    lda cmd_who
    sta st_last
    jmp @rule
@alone:
    lda cmd_verb
    cmp #V_ACCUSE
    beq @aw
    ldx #LN_NOBODY_HERE
    jmp say_line
@aw:
    ldx #LN_ACCUSE_WHO
    jmp say_line
@rule:
    jsr find_rule
    bcc @found
    ; Two topics with no answer together: try each alone.
    lda cmd_verb
    jsr wants_person
    bcc @none
    lda cmd_b
    beq @none
    pha
    lda #0
    sta cmd_b
    jsr find_rule
    pla
    bcc @found
    sta cmd_a
    jsr find_rule
    bcc @found
@none:
    jmp no_rule
@found:
    jmp do_rule

; cmd_who = the person last spoken to if here, else the first one here.
default_person:
    ldx st_last
    beq @any
    lda np_place-1,x
    cmp st_place
    beq @x
@any:
    ldx #1
@l:
    lda np_place-1,x
    cmp st_place
    beq @x
    inx
    cpx #5
    bne @l
    sec
    rts
@x:
    stx cmd_who
    clc
    rts

; Find the first rule that fits. Carry set if none does.
; Row: verb who a b need need not trust:cost set set gain act bank lo hi pad.
find_rule:
    lda #rules_bank
    jsr setbank
    ptr16 rule, rules_addr
    lda #0
    sta rule_id
@row:
    ldy #0
    lda (rule),y
    bne @live
    sec
    rts
@live:
    cmp cmd_verb
    bne @no
    iny
    lda (rule),y
    beq @nouns
    sta t0
    lda cmd_verb
    jsr wants_person
    lda cmd_who
    bcs @cmp
    lda st_place
    adc #1                  ; carry is clear here
@cmp:
    cmp t0
    bne @no
@nouns:
    jsr nouns_fit
    bcs @no
    ldy #4
    lda (rule),y
    beq @n2
    jsr has_flag
    beq @no
@n2:
    ldy #5
    lda (rule),y
    beq @n3
    jsr has_flag
    beq @no
@n3:
    ldy #6
    lda (rule),y
    beq @tr
    jsr has_flag
    bne @no
@tr:
    ldy #7
    lda (rule),y
    lsr a
    lsr a
    lsr a
    lsr a
    beq @yes
    sta t0
    ldx cmd_who
    lda np_trust-1,x
    cmp t0
    bcc @no
@yes:
    clc
    rts
@no:
    inc rule_id
    lda rule
    clc
    adc #16
    sta rule
    bcc @row
    inc rule+1
    jmp @row

; Do the rule's two nouns match the command's, in either order?
nouns_fit:
    ldy #2
    lda (rule),y
    sta t1
    iny
    lda (rule),y
    sta t2
    lda cmd_a
    ldx cmd_b
    jsr @try
    bcc @r
    lda cmd_b
    ldx cmd_a
@try:
    ldy t1
    cpy #$FF
    bne @a
    cmp #0
    beq @bad
    bne @b
@a:
    cmp t1
    bne @bad
@b:
    txa
    ldy t2
    cpy #$FF
    bne @c
    cmp #0
    beq @bad
    clc
    rts
@c:
    cmp t2
    bne @bad
    clc
@r:
    rts
@bad:
    sec
    rts

; Nothing authored for this. Townsfolk shrug in their own way.
no_rule:
    lda cmd_verb
    jsr wants_person
    bcc @plain
    lda cmd_verb
    cmp #V_ASK
    bne @plain
    jsr hear_topics
    lda cmd_who
    asl a
    sec
    sbc #2
    sta k0
    lda frame
    and #1
    ora k0
    clc
    adc #LN_SHRUG
    tax
    jsr say_line
    jmp after_talk
@plain:
    ldx #LN_NOTHING
    jmp say_line

do_rule:
    ; The stone in the yard shows what an earlier night wrote there.
    ldx #23
@st:
    lda mt_stone,x
    sta unknown,x
    dex
    bpl @st
    ; Copy what we need before another bank is mapped.
    ldy #7
    lda (rule),y
    and #$0F
    sta turns_left
    ldy #12
    lda (rule),y
    sta txt_bank
    iny
    lda (rule),y
    sta txt
    iny
    lda (rule),y
    sta txt+1
    ldy #11
    lda (rule),y
    sta r_act
    dey
    lda (rule),y
    sta r_gain
    dey
    lda (rule),y
    sta r_set+1
    dey
    lda (rule),y
    sta r_set
    ldy #4
    lda (rule),y
    sta ext
    ; Have we been told this before?
    lda rule_id
    and #7
    tay
    lda rule_id
    lsr a
    lsr a
    lsr a
    tax
    lda st_told,x
    and bit_mask,y
    beq @fresh
    lda #1
    sta prefix
    lda #0
    sta turns_left          ; a repeat costs no time and wins no favor
    sta r_gain
    beq @flags
@fresh:
    lda st_told,x
    ora bit_mask,y
    sta st_told,x
    lda cmd_verb
    jsr wants_person
    bcc @flags
    lda cmd_a
    beq @flags
    ldx cmd_who
    jsr heard_noun
    beq @flags
    lda #2
    sta prefix
@flags:
    lda #0
    sta new_fact
    lda r_set
    beq @f1
    jsr gain_flag
@f1:
    lda r_set+1
    beq @f2
    jsr gain_flag
@f2:
    lda cmd_verb
    jsr wants_person
    bcc @act
    jsr hear_topics
    ldx cmd_who
    lda np_trust-1,x
    clc
    adc r_gain
    bpl @t0
    lda #0
@t0:
    cmp #10
    bcc @t1
    lda #9
@t1:
    sta np_trust-1,x
@act:
    lda prefix
    cmp #1
    beq @say                ; consequences land once
    jsr rule_act
@say:
    jsr say
after_talk:
    jsr turns_pass
    jmp settle

; Set flag A. A new fact earns the chime.
gain_flag:
    pha
    jsr has_flag
    bne @old
    pla
    pha
    cmp #FIRST_FACT
    bcc @set
    cmp #FIRST_WORLD
    bcs @set
    lda #1
    sta new_fact
    jsr sfx_clue
@set:
    pla
    jmp set_flag
@old:
    pla
    rts

rule_act:
    lda r_act
    beq @r
    ldx cmd_who
    cmp #ACT_ALARM
    bne @n1
    inc np_alarm-1,x
    rts
@n1:
    cmp #ACT_SCORN
    bne @n2
    ; Word of an accusation reaches everybody.
    lda #0
    sta np_trust-1,x
    inc np_alarm-1,x
    inc np_alarm-1,x
    ldx #3
@s:
    lda np_trust,x
    beq @sn
    dec np_trust,x
@sn:
    dex
    bpl @s
    rts
@n2:
    cmp #ACT_RING
    bne @n3
    jsr sfx_toll
    lda st_turn
    clc
    adc #5
    sta st_rung
    rts
@n3:
    cmp #ACT_HOLD
    bne @n4
    lda #6
    sta np_hold-1,x
    rts
@n4:
    lda ext
    jmp clear_flag
@r:
    rts

; Nouns as heard bits: X = person 1-4, A = noun. Z clear if already heard.
heard_noun:
    jsr heard_at
    lda np_heard,x
    and bit_mask,y
    rts
heard_at:
    sta h_noun
    dex
    stx h_who
    txa
    asl a
    asl a
    adc h_who               ; five bytes each
    sta h_who
    lda h_noun
    lsr a
    lsr a
    lsr a
    clc
    adc h_who
    tax
    lda h_noun
    and #7
    tay
    rts
mark_heard:
    jsr heard_at
    lda np_heard,x
    ora bit_mask,y
    sta np_heard,x
    rts

; The listener remembers what this player asked about.
hear_topics:
    lda cmd_a
    beq @r
    jsr set_flag            ; a word you typed is a word you know
    lda cmd_a
    ldx cmd_who
    jsr mark_heard
    lda cmd_b
    beq @r
    jsr set_flag
    lda cmd_b
    ldx cmd_who
    jmp mark_heard
@r:
    rts

; -----------------------------------------------------------------------------
; Time. turns_left turns pass, five minutes each, and the townsfolk act.
; -----------------------------------------------------------------------------
turns_pass:
    lda turns_left
    beq @r
    dec turns_left
    inc st_turn
    jsr minds_turn
    lda st_turn
    cmp #48
    bcs @r
    ldx #2
@t:
    cmp toll_turn,x
    beq @toll
    dex
    bpl @t
    bmi turns_pass
@toll:
    lda #1
    sta tolled
    lda #0
    sta turns_left
@r:
    rts

; After a command: show who came and went, the toll, and the hour; then save.
settle:
    jsr draw_place
    ldx #0
@e:
    cpx ev_n
    beq @done
    stx ext
    lda events,x
    tax
    jsr say_line
    ldx ext
    inx
    bne @e
@done:
    lda #0
    sta ev_n
    lda tolled
    beq @nt
    jsr toll
@nt:
    lda st_turn
    cmp #48
    bcc @save
    lda ending
    bne @save
    lda #1
    sta ending
@save:
    jmp save_game

toll:
    lda #0
    sta tolled
    jsr clear_text
    jsr draw_status
    jsr sfx_toll
    lda st_place
    cmp #PL_SHORE
    beq @shore
    lda #70
    jsr wait_frames
    ldx #LN_TOLL
    lda st_place
    cmp #PL_BELFRY
    bne @say
    ldx #LN_TOLL_BELFRY
@say:
    jmp say_line
@shore:
    lda #1
    sta ring_keep
    jsr ring_open
    lda #140
    jsr wait_frames
    jsr sfx_toll
    lda #60
    jsr wait_frames
    ldx #LN_TOLL_SHORE
    jsr say_line
    lda #FL_LAMP
    jsr gain_flag
    lda #0
    sta ring_keep
    lda #2
    sta ring_hold
    rts

; -----------------------------------------------------------------------------
cmd_go:
    lda cmd_a
    bne @to
    ldx #LN_GO_WHERE
    jmp say_line
@to:
    sec
    sbc #PLACE_NOUN
    bcc @no
    cmp #7
    bcs @no
    cmp st_place
    bne @walk
    ldx #LN_SAME_PLACE
    jmp say_line
@no:
    ldx #LN_CANNOT_GO
    jmp say_line
@walk:
    pha
    jsr fade_out
    pla
    sta st_place
    lda #1
    sta turns_left
    jsr turns_pass
    lda #0
    sta ev_n
    jsr arrive
    jmp settle

; Show the current place, and describe it the first time.
arrive:
    ldx st_place
    lda place_song,x
    jsr song_play
    ldx st_place
    lda place_scene,x
    tax
    jsr stage
    jsr draw_place
    jsr fade_in
    lda #V_LOOK
    sta cmd_verb
    lda #0
    sta cmd_a
    sta cmd_b
    sta prefix
    jsr find_rule
    bcs @r
    lda rule_id
    and #7
    tay
    lda rule_id
    lsr a
    lsr a
    lsr a
    tax
    lda st_told,x
    and bit_mask,y
    bne @r
    lda st_told,x
    ora bit_mask,y
    sta st_told,x
    ldy #12
    lda (rule),y
    sta txt_bank
    iny
    lda (rule),y
    sta txt
    iny
    lda (rule),y
    sta txt+1
    jmp say
@r:
    rts

; Status row, people and boat. Notes where everyone here was last seen.
draw_place:
    jsr draw_status
    jsr draw_rule
    ldx #16
    lda #$F8
@h:
    sta OAM,x
    inx
    inx
    inx
    inx
    bne @h
    ldx #16                 ; sprites 4 and up
    lda #0
    sta k0
    sta people_n
@p:
    ldy k0
    lda np_place,y
    cmp st_place
    bne @n
    sta np_seen,y
    inc people_n
    jsr draw_person
@n:
    inc k0
    lda k0
    cmp #4
    bne @p
    lda st_place
    cmp #PL_SHORE
    bne @r
    ; The boat: five by two, behind its owner.
    ldx #16+96
    ldy #0
@b:
    tya
    cmp #5
    bcc @top
    sbc #5
    sta t0
    lda #120
    bne @by
@top:
    sta t0
    lda #112
@by:
    sta OAM,x
    tya
    clc
    adc #S_BOAT
    sta OAM+1,x
    lda #0
    sta OAM+2,x
    lda t0
    asl a
    asl a
    asl a
    adc #136
    sta OAM+3,x
    inx
    inx
    inx
    inx
    iny
    cpy #10
    bne @b
@r:
    lda #0
    sta flake+15
    lda st_place
    cmp #PL_YARD
    bne @q
    lda #FL_LITSTONE
    jsr has_flag
    beq @q
    ldx #3                  ; Edda's candle at the foot of the stone
@c:
    lda candle,x
    sta OAM+152,x
    dex
    bpl @c
@q:
    rts
candle: .byte 105, S_CANDLE, 0, 124

; Person k0 into six sprites at OAM,X.
draw_person:
    lda st_place
    asl a
    asl a
    ora k0
    tay
    lda person_x,y
    sta t0
    ldy st_place
    lda person_y,y
    sta t1
    lda k0
    asl a
    sta t2
    asl a
    adc t2
    adc #S_PEOPLE
    sta t2
    ldy #6
@s:
    lda t1
    sta OAM,x
    lda t2
    sta OAM+1,x
    lda k0
    sta OAM+2,x
    lda t0
    sta OAM+3,x
    inc t2
    tya
    and #1
    bne @right
    lda t0
    clc
    adc #8
    sta t0
    bne @nx
@right:
    lda t0
    sec
    sbc #8
    sta t0
    lda t1
    clc
    adc #8
    sta t1
@nx:
    inx
    inx
    inx
    inx
    dey
    bne @s
    rts

; -----------------------------------------------------------------------------
cmd_wait:
    lda #3
    sta turns_left
    ldx #LN_WAITED
    jsr say_line
    jmp after_talk

cmd_write:
    lda st_place
    cmp #PL_HALL
    beq @here
    ldx #LN_WRITE_WHERE
    jmp say_line
@here:
    lda cmd_a
    beq @who
    cmp #5
    bcc @blame
    beq @ilsa
    cmp #N_NOBODY
    beq @none
    cmp #N_BOTH
    beq @both
@who:
    ldx #LN_WRITE_WHO
    jmp say_line
@none:
    lda #2
    bne @sure
@blame:
    lda #3
    bne @sure
@both:
    lda #FL_SAYSRANG
    jsr has_flag
    beq @nb
    lda #FL_SAYSSTOP
    jsr has_flag
    beq @nb
    lda #4
    bne @sure
@nb:
    ldx #LN_WRITE_BOTH
    jmp say_line
@ilsa:
    lda #FL_TRUENAME
    jsr has_flag
    bne @known
    ldx #LN_WRITE_GUESS
    jmp say_line
@known:
    lda #FL_EARLY
    jsr has_flag
    beq @five
    lda #FL_CONFESS
    jsr has_flag
    bne @six
    lda #FL_ORDERED
    jsr has_flag
    bne @six
@five:
    lda #5
    bne @sure
@six:
    lda #6
@sure:
    pha
    ldx #LN_SURE
    jsr say_line
    pla
    tax
    lda pressed
    and #BTN_B
    bne @kept
    stx ending
    rts
@kept:
    ldx #LN_KEPT
    jmp say_line

; -----------------------------------------------------------------------------
; Notebook: facts, then people, then one nudge. A turns the page, B closes.
; -----------------------------------------------------------------------------
notes:
    lda #0
    sta speaker
    sta note_i
    sta ext                 ; lines on this page
    jsr clear_text
    ptr16 p0, str_know
    jsr note_title
@f:
    ldx note_i
    cpx #FACTS
    beq @people
    txa
    clc
    adc #FIRST_FACT
    jsr has_flag
    beq @nf
    lda ext
    cmp #4
    bne @room
    jsr note_wait
    bcc *+5
    jmp @r
    jsr clear_text
    lda #0
    sta ext
    ptr16 p0, str_know
    jsr note_title
@room:
    lda #rules_bank
    jsr setbank
    jsr clear_line
    ldx note_i
    lda fact_lo,x
    sta p0
    lda fact_hi,x
    sta p0+1
    lda #11
    sta linebuf+1
    ldx #2
    jsr line_str
    lda ext
    asl a
    adc #19
    jsr send_line
    inc ext
@nf:
    inc note_i
    bne @f
@people:
    lda ext
    bne @any
    jsr clear_line
    ptr16 p0, str_nothing_yet
    ldx #2
    jsr line_str
    lda #19
    jsr send_line
@any:
    jsr note_wait
    bcc *+5
    jmp @r
    jsr clear_text
    ptr16 p0, str_folk
    jsr note_title
    lda #0
    sta note_i
@p:
    jsr clear_line
    lda note_i
    clc
    adc #1
    ldx #2
    jsr line_noun
    ldy note_i
    ldx np_seen,y
    lda place_nouns,x
    ldx #10
    jsr line_noun
    ldy note_i
    lda np_trust,y
    lsr a
    cmp #4
    bcc @tw
    lda #3
@tw:
    tax
    lda trust_lo,x
    sta p0
    lda trust_hi,x
    sta p0+1
    ldx #21
    jsr line_str
    lda note_i
    asl a
    adc #19
    jsr send_line
    inc note_i
    lda note_i
    cmp #4
    bne @p
    jsr note_wait
    bcs @r
    jsr draw_status
    ldx #0
@h:
    stx k0
    lda hint_flag,x
    jsr has_flag
    beq @nudge
    ldx k0
    inx
    cpx #HINTS
    bne @h
    ldx #LN_HINT_WRITE
    jmp say_line
@nudge:
    ldx k0
    lda hint_line,x
    tax
    jmp say_line
@r:
    rts

note_title:
    jsr clear_line
    ldx #2
    jsr line_str
    jsr line_amber
    lda #16                 ; in place of the status, which play draws again
    jmp send_line

note_wait:
    ptr16 p0, str_help_notes
    jsr help_line
    jsr page_wait
    lda pressed
    and #BTN_B
    beq @on
    sec
    rts
@on:
    clc
    rts

; -----------------------------------------------------------------------------
; Endings.
; -----------------------------------------------------------------------------
finish:
    ldx ending
    lda end_bit-1,x
    ora mt_ends
    sta mt_ends
    inc mt_nights
    lda #0
    sta st_live
    jsr save_game
    jsr fade_out
    ldx ending
    lda end_song-1,x
    jsr song_play
    ldx ending
    lda end_scene-1,x
    tax
    jsr end_stage
    lda ending
    clc
    adc #LN_END1-1
    tax
    jsr say_line
    lda ending
    cmp #6
    bne @stone
    ldx #SC_STREET
    jsr end_cut
    ldx #LN_END6B
    jsr say_line
    ldx #LN_END6C
    jsr say_line
    ldx #LN_END6D
    jsr say_line
@stone:
    lda ending
    cmp #4
    bcc @card
    ; The player's own line goes on the stone, and stays there.
    ldx #SC_YARD
    jsr end_cut
    ldx #LN_FILLED
    jsr say_line
    lda #1
    sta kb_mode
    jsr keyboard
    lda #0
    sta kb_mode
    ldx #22
@c:
    lda line,x
    sta mt_stone,x
    dex
    bpl @c
    lda #0
    sta mt_stone+23
    jsr save_game
    jsr clear_text
    jsr clear_line
    ; Centered under the stone.
    lda #32
    sec
    sbc line_len
    lsr a
    tax
    ptr16 p0, mt_stone
    jsr line_str
    lda #20
    jsr send_line
    lda #200
    jsr wait_frames
@card:
    jsr clear_text
    jsr clear_line
    ptr16 p0, str_record
    ldx #11
    jsr line_str
    lda ending
    ora #'0'
    sta linebuf+18
    lda #18
    jsr send_line
    jsr clear_line
    ldx ending
    lda end_lo-1,x
    sta p0
    lda end_hi-1,x
    sta p0+1
    lda end_x-1,x
    tax
    jsr line_str
    jsr line_amber
    lda #20
    jsr send_line
    ptr16 p0, str_help_card
    jsr help_line
    lda #6
    sta ui_mode
    lda #0
    sta pad_edge
@w:
    jsr idle_frame
    jsr take_pad
    and #BTN_A|BTN_START
    beq @w
    lda #0
    sta ending
    jmp title

end_cut:
    stx scene_now
    jsr fade_out
    ldx scene_now
end_stage:
    stx scene_now
    jsr stage
    jmp fade_in

; -----------------------------------------------------------------------------
; Small life in each picture. Runs while the cartridge waits.
; -----------------------------------------------------------------------------
animate:
    lda fade
    bne @r
    lda t7                  ; picture on screen
    cmp #SC_STOVE
    beq @fire
    cmp #SC_SLUICE
    beq @fall
    cmp #SC_SQUARE
    beq @snow
    cmp #SC_YARD
    beq @snow
@r:
    rts
@fire:
    lda frame
    and #7
    bne @sparks
    lda frame
    lsr a
    lsr a
    lsr a
    and #3
    tax
    lda fire_mid,x
    sta pal_now+10
    lda fire_hot,x
    sta pal_now+11
    lda #1
    sta pal_dirty
@sparks:
    lda #0
    beq @drift
@fall:
    lda frame
    and #7
    bne @r
    lda frame
    lsr a
    lsr a
    lsr a
    and #3
    tax
    lda fall_dark,x
    sta pal_now+9
    lda fall_mid,x
    sta pal_now+10
    lda #1
    sta pal_dirty
    rts
@snow:
    lda #1
@drift:
    sta t1                  ; 1 falls, 0 rises
    lda flake+15
    bne @go
    ldx #7
@seed:
    lda flake_x,x
    sta flake,x
    lda flake_y,x
    sta flake+8,x
    dex
    bpl @seed
@go:
    ldx #7
    ldy #220
@f:
    lda t1
    beq @rise
    inc flake+8,x
    lda frame
    and #7
    bne @y
    inc flake,x
@y:
    lda flake+8,x
    cmp #126
    bcc @draw
    lda #2
    sta flake+8,x
    bne @draw
@rise:
    lda frame
    and #1
    beq @draw
    dec flake+8,x
    lda flake+8,x
    cmp #8
    bcs @draw
    lda #96
    sta flake+8,x
@draw:
    lda flake+8,x
    sta OAM,y
    lda #S_FLAKE
    sta OAM+1,y
    lda #$20                ; behind walls and people's outlines
    sta OAM+2,y
    lda t1
    beq @mid
    lda flake,x
    jmp @px
@mid:
    lda flake,x
    and #31
    clc
    adc #112
@px:
    sta OAM+3,y
    iny
    iny
    iny
    iny
    dex
    bpl @f
    rts

; strings the program itself needs
str_plain:      .byte "AROUND", 0
str_hello:      .byte "HELLO", 0
str_help_bar:   .byte "A choose   SELECT type", 0
str_help_who:   .byte "Who?   A choose   B back", 0
str_help_one:   .byte "A choose   B back", 0
str_help_two:   .byte "A ask   SELECT add a word", 0
str_help_type:  .byte "START say it  SELECT finish", 0
str_help_stone: .byte "START carve it   B rub out", 0
str_help_notes: .byte "A more   B close", 0
str_help_card:  .byte "A back to the shore", 0
str_keys:       .byte "   SPACE    ERASE    SAY", 0
str_know:       .byte "WHAT I KNOW", 0
str_folk:       .byte "WHO WAS WHERE", 0
str_nothing_yet: .byte "Nothing yet.", 0
str_record:     .byte "RECORD   OF 6", 0
str_menu1:      .byte "     NEW NIGHT", 0
str_menu2:      .byte "  CONTINUE      NEW NIGHT", 0
str_byline:     .byte "   TOKENS4     RECORDS ", 0
str_of6:        .byte " OF 6", 0
bit_mask:       .byte 1, 2, 4, 8, 16, 32, 64, 128
pick_x:         .byte 3, 13, 23
bar_verb:       .byte V_LOOK, V_ASK, V_SHOW, V_GO, V_THINK, V_NOTES, V_GIVE, V_TAKE, V_WAIT, V_WRITE, V_RING
bar_col:        .byte 2, 7, 11, 16, 19, 25, 2, 7, 12, 17, 23
kb_max:         .byte 26, 22
kb_up:          .byte 19, 22, 25
key_row:        .byte 0,0,0,0,0,0,0,0,0, 1,1,1,1,1,1,1,1,1, 2,2,2,2,2,2,2,2,2
key_col:        .byte 3,6,9,12,15,18,21,24,27, 3,6,9,12,15,18,21,24,27, 3,6,9,12,15,18,21,24,27
key_low:        .byte 5, 14, 23
patch_lo:       .byte <576, <672, <768
patch_hi:       .byte >576, >672, >768
patch_to:       .byte $E0, $40, $A0
patch_to_hi:    .byte 0, 1, 1
toll_turn:      .byte 12, 24, 36
home:           .byte PL_HALL, PL_STOVE, PL_SLUICE, PL_SHORE
place_scene:    .byte SC_SQUARE, SC_HALL, SC_BELFRY, SC_STOVE, SC_SHORE, SC_YARD, SC_SLUICE
place_song:     .byte 1, 2, 3, 2, 3, 3, 1
end_scene:      .byte SC_HALL, SC_SHORE, SC_SQUARE, SC_SQUARE, SC_SQUARE, SC_SLUICE
end_song:       .byte 3, 3, 3, 1, 4, 4
end_bit:        .byte 1, 2, 4, 8, 16, 32
fire_mid:       .byte $16, $17, $16, $16
fire_hot:       .byte $27, $37, $27, $27
fall_dark:      .byte $0C, $0C, $1C, $0C
fall_mid:       .byte $1C, $2C, $0C, $1C
flake_x:        .byte 14, 50, 91, 120, 160, 189, 214, 243
flake_y:        .byte 10, 70, 40, 100, 20, 88, 54, 113
person_y:       .byte 100, 100, 95, 100, 90, 98, 101
person_x:
    .byte 70, 176, 164, 84
    .byte 212, 28, 48, 232
    .byte 92, 176, 60, 148
    .byte 60, 166, 200, 30
    .byte 24, 44, 220, 148
    .byte 88, 190, 60, 152
    .byte 44, 24, 214, 70
