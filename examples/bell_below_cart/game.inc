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
; Code that is not needed every frame lives in the far bank. far calls it. A
; routine here that maps a bank of its own is called from there through one of
; the back doors below, which bring the far bank back.
; -----------------------------------------------------------------------------
; Map the far bank. Keeps A, X, Y and the flags.
map_far:
    php
    pha
    lda #far_bank
    jsr setbank
    pla
    plp
    rts
f_say_line:
    jsr say_line
    jmp map_far
f_say:
    jsr say
    jmp map_far
f_stage:
    jsr stage
    jmp map_far
f_load_scene:
    jsr load_scene
    jmp map_far
f_page_wait:
    jsr page_wait
    jmp map_far
f_save:
    jsr save_game
    jmp map_far
f_turns:
    jsr turns_pass
    jmp map_far
f_settle:
    jsr settle
    jmp map_far
f_arrive:
    jsr arrive_scene
    jmp map_far

; -----------------------------------------------------------------------------
main:
    jsr load_ui
    jsr load_game
    far lost_pages
to_title:
    far title               ; a night is waiting in st when this returns
    lda st_close
    bne play                ; the record was signed before the power went
    jsr arrive
    jsr save_game
; -----------------------------------------------------------------------------
play:
    lda ending
    bne @over
    lda st_close
    beq @live
    sta ending
    bne @over
@live:
    lda st_turn             ; the power went while the last stroke was written
    cmp #TURN_LAST
    bcc @on
    lda #1
    sta ending
@over:
    far finish
    jmp to_title
@on:
    jsr clear_text
    jsr draw_status
    jsr draw_rule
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
    far keyboard
    bcs @back
    far care_check          ; before anything reads it as a command
    bcs @back
    jsr parse
    bcs @back
    jsr wait_frame
    jsr draw_cmd
    jsr run_cmd
@back:
    jmp play
@notes:
    jsr leave_bar
    jsr cmd_notes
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

cmd_notes:
    lda #0
    sta prefix
    far notes
    bcs @r
    ; The last page is the first thing not done yet.
    lda #V_NUDGE
    sta cmd_verb
    lda #0
    sta cmd_a
    sta cmd_b
    jsr find_rule
    bcs @r
    jsr told_at
    lda st_told,x
    ora bit_mask,y
    sta st_told,x
    jsr rule_text
    jsr say
    jmp save_game           ; what was asked once is remembered
@r:
    rts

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
    lda cmd_verb
    cmp #V_SHOW
    beq @empty
    cmp #V_GIVE
    bne @none
@empty:
    ldx #LN_EMPTY_HANDS
@none:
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
    beq @held
    cmp #V_GIVE
    bne @t0
@held:
    jmp @items
@t0:
    cmp #V_GO
    bne @t2
    jmp @places
@t2:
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
    lda cmd_verb
    cmp #V_ASK
    bne @offer
    jsr can_answer          ; only what this person can talk about
    beq @skip
@offer:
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
@places:                    ; always all seven, so each keeps its spot
    ldx #0
@g:
    lda place_nouns,x
    jsr pick_add
    inx
    cpx #7
    bne @g
    rts
; Z clear if person cmd_who has anything to say about noun k0.
can_answer:
    lda k0
    ldx cmd_who
    jsr heard_at
    lda topic_bits,x
    and bit_mask,y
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
    bne *+5
    jmp @end
    cmp #' '
    bne @start
    inx
    bne @sp
@start:
    stx k3
    jsr wait_frame          ; the dictionary is long
    ldx k3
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
; A word nobody knows at k3. Offer the word it may have been meant for. If the
; whole sentence is none of the game's, it may be about the writer: then it
; gets a line that suits any meaning.
@unknown:
    jsr astray
    bcc @spell
    lda #SAY_QUIET
    sta care_ans
    far care_answered
    rts
@spell:
    lda #0
    sta mean_id
    jsr spell
    lda mean_id
    beq @who_knows
    lda k3
    sta mean_at
    ldx #LN_MEAN
    jsr say_line
    lda mean_at
    sta k3
    lda pressed
    and #BTN_B
    bne @who_knows
    jsr respell
    bcs @who_knows
    jmp parse
@who_knows:
    ; Say which word it was.
    jsr wait_frame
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

; Carry set if the line is two words or more, nothing before the unknown word at
; k3 was a command, a question or a noun, and nothing after it is a noun or one
; slip away from one. story::astray is the same rule.
astray:
    lda cmd_verb
    ora noun_n
    ora saw_ask
    bne @no
    lda #0
    sta mean_n              ; other words
    ldx #0
@w:
    lda line,x
    beq @end
    cmp #' '
    beq @on
    cpx k3
    beq @skip
    inc mean_n
    stx mean_at
    jsr find_word
    bcc @known
    lda k3
    pha
    lda mean_at
    sta k3
    lda #0
    sta mean_id
    jsr spell
    pla
    sta k3
    lda mean_id
    beq @unread
@known:
    cmp #64
    bcc @no
@unread:
    lda #0
    sta mean_id
    ldx mean_at
@skip:
    lda line,x
    beq @end
    cmp #' '
    beq @on
    inx
    bne @skip
@on:
    inx
    bne @w
@end:
    lda mean_n
    beq @no
    sec
    rts
@no:
    clc
    rts

; The word at line+k3 is not in the dictionary. Find the first one that was
; almost surely meant. story::spell is the same rule and says which slips
; count. mean_id = its id, unknown = its letters.
spell:
    ldx k3                  ; words of the language were meant as they stand
    lda #rules_bank
    jsr setbank
    stx k0
    ptr16 dict, english
    jsr find_in
    bcs *+3
    rts
    jsr wait_frame
    ldx k3
    ldy #0
@len:
    lda line,x
    beq @whole
    cmp #' '
    beq @whole
    inx
    iny
    bne @len
@whole:
    sty t0                  ; letters typed
    stx t1                  ; and where they end
    cpy #3
    bcs *+3
    rts
    lda #rules_bank
    jsr setbank
    ptr16 dict, dict_addr
@entry:
    ldy #0
    lda (dict),y
    bne *+3
    rts
    sta k1
    cmp #4
    bcc @on
    tay
    iny
    lda (dict),y
    cmp #W_SKIP
    bcs @on
    lda k1
    sec
    sbc t0
    clc
    adc #1
    cmp #3
    bcs @on
    sta t2                  ; 0 a letter too many, 1 the same, 2 one too few
    ldx k3
    ldy #1
@same:
    cpx t1
    beq @split
    cpy k1
    beq @last
    bcs @split
@last:
    lda (dict),y
    cmp line,x
    bne @split
    inx
    iny
    bne @same
@on:
    jmp @next
@split:
    stx t5
    sty t6
    lda t2
    beq @extra
    iny
    cmp #2
    beq @tail
@extra:
    inx
@tail:
    stx t3
    sty t4
    jsr @rest
    bne @swap
    ; One letter. Which one decides if it was a slip.
    ldx t5
    ldy t6
    cpx k3
    beq @swap
    lda k1
    cmp #5
    bcc @short
    lda t2
    cmp #1
    bne @hit
    lda k1
    cmp #6
    bcs @hit
    lda line,x
    jsr @vowel
    bne @swap
    lda (dict),y
    jsr @vowel
    beq @hit
    bne @swap
@short:
    lda t2                  ; of a short word only a double letter
    beq @typed_twice
    cmp #2
    bne @swap
    lda (dict),y
    dey
    cmp (dict),y
    beq @hit
    bne @swap
@typed_twice:
    lda line,x
    cmp line-1,x
    beq @hit
@swap:
    lda t2
    cmp #1
    bne @next
    ldx t3                  ; two that changed places
    ldy t4
    cpx t1
    bcs @next
    lda (dict),y
    cmp line-1,x
    bne @next
    dey
    lda (dict),y
    cmp line,x
    bne @next
    inx
    iny
    iny
    jsr @rest
    beq @hit
@next:
    lda k1
    clc
    adc #2
    adc dict
    sta dict
    bcc @more
    inc dict+1
    jsr wait_frame          ; once in every 256 bytes of words
@more:
    jmp @entry
@hit:
    ldy k1
    iny
    lda (dict),y
    sta mean_id
    dey
    lda #0
    sta unknown,y
@copy:
    lda (dict),y
    sta unknown-1,y
    dey
    bne @copy
    rts
; Z set for a vowel.
@vowel:
    cmp #'A'
    beq @v
    cmp #'E'
    beq @v
    cmp #'I'
    beq @v
    cmp #'O'
    beq @v
    cmp #'U'
    beq @v
    cmp #'Y'
@v:
    rts
; Z set if the letters from X and Y on agree to the end.
@rest:
    cpx t1
    beq @r
    lda (dict),y
    cmp line,x
    bne @r
    inx
    iny
    bne @rest
@r:
    rts

; Put the word in unknown in place of the one at k3. Carry set if there is no
; room for it.
respell:
    ldx k3
    ldy #0
@w:
    lda unknown,y
    beq @wd
    sta linebuf,y
    iny
    bne @w
@wd:
    lda line,x
    beq @tail
    cmp #' '
    beq @tail
    inx
    bne @wd
@tail:
    lda line,x
    sta linebuf,y
    beq @fits
    inx
    iny
    cpy #31
    bne @tail
@full:
    sec
    rts
@fits:
    tya
    clc
    adc k3
    cmp #31
    bcs @full
    ldx k3
    ldy #0
@b:
    lda linebuf,y
    sta line,x
    beq @ok
    inx
    iny
    bne @b
@ok:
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
; The same in another table of this bank.
find_in:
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
    jmp cmd_notes
@nn:
    cmp #V_WAIT
    bne @nw
    jmp cmd_wait
@nw:
    cmp #V_RING
    bne @nb
    jmp cmd_ring
@nb:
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
    lda cmd_verb
    cmp #V_LOOK
    bne @ask
    lda cmd_b
    bne @ask
    lda cmd_a
    beq @round
    cmp #5
    bcs @ask
    ; A look at a person, if they are here to be looked at.
    tax
    lda np_place-1,x
    cmp st_place
    bne @away
    txa
    clc
    adc #LN_LOOK_M-1
    tax
    bne @one
@away:
    ldx #LN_NOT_HERE
@one:
    jmp say_line
@round:
    jsr @ask
    jmp who_is_here
@ask:
    lda cmd_a
    sta q_a
    lda cmd_b
    sta q_b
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

; Name everybody in the room.
who_is_here:
    jsr list_people
    jsr clear_line
    ldx #0
    stx k1
@p:
    ldy k1
    cpy pick_n
    beq @end
    lda picks,y
    jsr line_noun
    inx                     ; a clear line is zeros, and a space goes between
    inc k1
    bne @p
@end:
    lda k1
    bne @some
    ldx #LN_ALONE
    bne @say
@some:
    dex
    lda #0
    sta unknown,x
@c:
    dex
    bmi @named
    lda linebuf,x
    bne @put
    lda #' '
@put:
    sta unknown,x
    jmp @c
@named:
    ldx #LN_WITH
@say:
    jmp say_line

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
; Find the first rule that fits, in the rows for this person or place and then
; in the rows for anyone. Carry set if none does.
; Row: verb who a b, need x3, not x3, trust:cost, set x2, gain act bank lo hi,
; place, first turn, turn it ends. Rows are sorted, and rule_first says where
; each group begins and what number its first row has.
find_rule:
    lda #rules_bank
    jsr setbank
    lda cmd_verb
    jsr wants_person
    lda cmd_who
    bcs @slot
    lda st_place
    adc #1                  ; carry is clear here
@slot:
    sta r_slot
    jsr @group
    bcs @anywhere
    rts
@anywhere:
    lda r_slot
    beq @none
    lda #0
    sta r_slot
@group:
    ldx cmd_verb
    dex
    txa
    asl a
    asl a
    asl a
    ora r_slot
    tax
    lda rule_first+128,x
    beq @none
    sta rule+1
    lda rule_first,x
    sta rule
    lda rule_first+256,x
    sta rule_id
    lda rule_first+384,x
    sta rule_hi
    jmp @row
@none:
    sec
    rts
@no:
    inc rule_id
    bne @s
    inc rule_hi
@s:
    lda rule
    clc
    adc #ROW
    sta rule
    bcc @row
    inc rule+1
@row:
    ldy #0
    lda (rule),y
    cmp cmd_verb
    bne @none
    iny
    lda (rule),y
    cmp r_slot
    bne @none
    jsr nouns_fit
    bcs @no
    ldy #4
@need:
    lda (rule),y
    beq @needed
    sty t3
    jsr has_flag
    beq @no
    ldy t3
@needed:
    iny
    cpy #7
    bne @need
@not:
    lda (rule),y
    beq @nn
    sty t3
    jsr has_flag
    bne @no
    ldy t3
@nn:
    iny
    cpy #10
    bne @not
    lda (rule),y            ; trust
    lsr a
    lsr a
    lsr a
    lsr a
    beq @at
    sta t0
    ldx cmd_who
    lda np_trust-1,x
    cmp t0
    bcc @no
@at:
    ldy #18
    lda (rule),y
    beq @when
    bmi @away
    sec
    sbc #1
    cmp st_place
    bne @no
    beq @when
@away:
    and #$7F
    sec
    sbc #1
    cmp st_place
    beq @no
@when:
    iny
    lda st_turn
    cmp (rule),y
    bcc @late
    iny
    cmp (rule),y
    bcs @late
    ldy #14
    lda (rule),y
    cmp #ACT_ONCE           ; a row that fits only until it has been said
    bne @fits
    jsr told_at
    bne @late
@fits:
    clc
    rts
@late:
    jmp @no

; Point the speech at the found rule. The rules bank is still mapped.
rule_text:
    ldy #15
    lda (rule),y
    sta txt_bank
    iny
    lda (rule),y
    sta txt
    iny
    lda (rule),y
    sta txt+1
    rts

; X, Y = byte and bit of the found rule in st_told. Z clear if it was told.
told_at:
    lda rule_hi
    lsr a
    lda rule_id
    ror a
    lsr a
    lsr a
    tax
    lda rule_id
    and #7
    tay
    lda st_told,x
    and bit_mask,y
    rts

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
    jmp say_line
@plain:
    ldx #LN_NOTHING
    jmp say_line

do_rule:
    ; Copy what we need before another bank is mapped.
    jsr rule_text
    ldy #10
    lda (rule),y
    and #$0F
    sta turns_left
    iny
    lda (rule),y
    sta r_set
    iny
    lda (rule),y
    sta r_set+1
    iny
    lda (rule),y
    sta r_gain
    iny
    lda (rule),y
    sta r_act
    ldy #4
    lda (rule),y
    sta ext
    ; Have we been told this before?
    jsr told_at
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
    ; They have heard the word, and not from you: somebody passed it on.
    ldx cmd_who
    jsr heard_at
    lda np_heard,x
    and bit_mask,y
    beq @flags
    lda np_asked,x
    and bit_mask,y
    bne @flags
    lda #2
    sta prefix
@flags:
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
    lda r_act
    cmp #ACT_HOLD           ; every time it is promised
    bne @once
    ldx cmd_who
    lda #6
    sta np_hold-1,x
@once:
    lda prefix
    cmp #1
    beq @say                ; consequences land once
    jsr rule_act
@say:
    lda r_act
    cmp #ACT_STONE
    bne @talk
    far stone_look
    jmp after_talk
@talk:
    jsr say
after_talk:
    jsr turns_pass
    jmp settle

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
@r:
    rts
@n1:
    cmp #ACT_SCORN
    bne not_scorn
    ; Word of an accusation reaches everybody.
    lda #0
    sta np_trust-1,x
    inc np_alarm-1,x
    inc np_alarm-1,x
chill:
    ldx #3
@s:
    lda np_trust,x
    beq @sn
    dec np_trust,x
@sn:
    dex
    bpl @s
chilled:
    rts
not_scorn:
    cmp #ACT_GIVEN
    bne chilled
    lda ext
    jmp clear_flag

; X = person 1-4, A = noun: byte X and bit Y of their row in np_heard.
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

; The listener remembers what this player asked about, and the player now knows
; who they are.
hear_topics:
    lda cmd_who
    jsr set_flag            ; the first four nouns are the four people
    lda cmd_who
    clc
    adc #FL_MET_M-1
    jsr set_flag
    lda q_a
    jsr @one
    lda q_b
@one:
    beq @r
    pha
    jsr set_flag            ; a word you typed is a word you know
    pla
    ldx cmd_who
    jsr heard_at
    lda np_heard,x
    ora bit_mask,y
    sta np_heard,x
    lda np_asked,x
    ora bit_mask,y
    sta np_asked,x
@r:
    rts

; -----------------------------------------------------------------------------
; Time. turns_left turns pass, five minutes each, and the townsfolk act. An
; hour, the end, or something happening in the room cuts the time short.
; -----------------------------------------------------------------------------
turns_pass:
    lda turns_left
    beq @r
    dec turns_left
    inc st_turn
    jsr wait_frame          ; each turn of the town gets a frame of its own
    jsr minds_turn
    lda st_turn
    cmp #TURN_LAST
    bcs @stop
    ldx #3
@t:
    cmp toll_turn,x
    beq @toll
    dex
    bpl @t
    lda ev_n
    beq turns_pass
@stop:
    lda #0
    sta turns_left
@r:
    rts
@toll:
    lda #1
    sta tolled
    bne @stop

; The player sees everyone who is at place A.
mark_seen:
    ldx #3
@p:
    cmp np_place,x
    bne @n
    sta np_seen,x
    pha
    lda st_turn
    sta np_when,x
    pla
@n:
    dex
    bpl @p
    rts

; After a command: people come and go, what was seen, the hour, then the save.
settle:
    jsr settle_still
    jsr wait_frame
    jmp save_game
settle_still:
    lda st_place
    jsr mark_seen
    jsr people_move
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
    cmp #TURN_LAST
    bcc @w
    lda ending
    bne @w
    lda #1
    sta ending
@w:
    ; Has anyone alive owned to the early hour?
    lda #FL_CONFESS
    jsr has_flag
    bne @yes
    lda #FL_ORDERED
    jsr has_flag
    bne @yes
    lda #FL_NOTSTOP
    jsr has_flag
    bne @yes
    lda #FL_WITNESS
    jsr clear_flag
    jmp @two
@yes:
    lda #FL_WITNESS
    jsr set_flag
@two:
    ; Whoever has the name from Edda knows whose sister it was.
    lda #FL_TRUENAME
    jsr has_flag
    beq @hours
    lda #FL_SISTER
    jsr set_flag
@hours:
    lda ending
    bne @r
    lda #FL_EARLY
    jsr has_flag
    bne @both
    lda #FL_EIGHT
    jsr has_flag
    beq @both
    lda #FL_TOLDNINE
    jsr has_flag
    beq @both
    jsr two_times
@both:
    ; Two people have told it two ways: that can be written too.
    lda #N_BOTH
    jsr has_flag
    bne @r
    lda #FL_SAYSRANG
    jsr has_flag
    beq @r
    lda #FL_SAYSSTOP
    jsr has_flag
    beq @r
    ldx #LN_LEARN_BOTH
    jmp say_line
@r:
    rts
; Eight and nine do not agree, wherever they came from.
two_times:
    ldx #LN_SUM
    jsr say_line
    lda #FL_EARLY
    jmp gain_flag

toll:
    lda #0
    sta tolled
    jsr clear_text
    jsr draw_status
    lda st_place
    cmp #PL_SHORE
    bne @away
    jsr vision
    jmp @late
@away:
    jsr sfx_toll
    lda #70
    jsr wait_frames
@late:
    ldx #LN_TOLL_MIDNIGHT
    lda st_turn
    cmp #TURN_MIDNIGHT
    bcs @say
    lda st_place
    cmp #PL_SHORE
    beq @heard
    lda #FL_K_HOME
    jsr has_flag
    beq @first
    ldx #LN_TOLL_AGAIN
    bne @say
@first:
    ldx #LN_TOLL
    lda st_place
    cmp #PL_BELFRY
    bne @say
    ldx #LN_TOLL_BELFRY
@say:
    jsr say_line
@heard:
    lda #FL_K_HOME
    jmp set_flag

; The ring opens, and the water shows the town as it was.
vision:
    lda #1
    sta ring_keep
    jsr ring_open
    jsr sfx_toll
    lda #140
    jsr wait_frames
    lda #FL_LAMP
    jsr has_flag
    php
    lda #FL_LAMP
    jsr gain_flag
    plp
    beq @first
    ldx #LN_VISION_AGAIN
    bne @say
@first:
    jsr sfx_toll
    lda #60
    jsr wait_frames
    ldx #LN_VISION
@say:
    jsr say_line
    lda #FL_K_HOME
    jsr set_flag
; The ring stays open for as long as the peal for home is answered.
water_open:
    ldx #0
    lda view_place
    cmp #PL_SHORE
    bne @shut
    lda #FL_R_HOME
    jsr has_flag
    beq @shut0
    jsr ring_open
    ldx #1
    bne @shut
@shut0:
    ldx #0
@shut:
    stx ring_keep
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
    lda tolled
    pha
    jsr arrive
    jsr settle_still
    pla
    bne @save               ; the hour has just been heard
    ; It goes on ringing for one more turn, and midnight to the end. While the
    ; peal for home is answered the water is open as well.
    lda ending
    bne @save
    lda st_place
    cmp #PL_SHORE
    bne @save
    lda #FL_R_HOME
    jsr has_flag
    bne @open
    lda st_turn
    cmp #TURN_MIDNIGHT
    bcs @open
    ldx #2
@t:
    clc
    lda toll_turn,x
    adc #1
    cmp st_turn
    beq @open
    dex
    bpl @t
    bmi @save
@open:
    jsr clear_text
    jsr vision
@save:
    jmp save_game

; Show the current place, and describe it the first time.
arrive:
    jsr arrive_scene
    lda st_place
    jsr mark_seen
    lda #V_LOOK
    sta cmd_verb
    lda #0
    sta cmd_a
    sta cmd_b
    sta prefix
    jsr find_rule
    bcs @r
    jsr told_at
    bne @r
    lda st_told,x
    ora bit_mask,y
    sta st_told,x
    jsr rule_text
    jmp say
@r:
    rts
arrive_scene:
    ldx st_place
    stx view_place
    lda place_song,x
    jsr song_play
    ldx st_place
    cpx #PL_BELFRY
    bne @bar
    lda #0                  ; the pointer waits on RING for who came up for it
    ldy st_turn
    beq @point
    lda #3
@point:
    sta bar_cur
@bar:
    lda place_scene,x
    tax
    jsr stage
    jsr draw_place
    jsr water_open
    jmp fade_in

; -----------------------------------------------------------------------------
; People in the picture. Person k owns sprites 4+6k to 9+6k.
; draw_place puts everyone where they stand. people_move, after a turn, lets
; them walk in and out instead.
; -----------------------------------------------------------------------------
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
    stx walk_any
    stx flake+15
    ldx #3
@p:
    lda #0
    sta walk_dir,x
    sta walk_off,x
    sta drawn,x
    lda np_place,x
    cmp view_place
    bne @n
    inc drawn,x
    stx w_who
    txa
    pha
    jsr draw_person
    pla
    tax
@n:
    dex
    bpl @p
    lda view_place
    cmp #PL_SHORE
    bne draw_candle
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
    ; Three planks, for anyone who comes down without a boat.
    ldx #11
@j:
    lda jetty,x
    sta OAM+156,x
    dex
    bpl @j
    rts
jetty: .byte 114, S_BOAT+7, 0, 0, 114, S_BOAT+7, 0, 8, 114, S_BOAT+7, 0, 16
draw_candle:
    lda view_place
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

people_move:
    jsr draw_status
    ldx #3
@p:
    lda np_place,x
    cmp view_place
    beq @here
    lda drawn,x
    beq @n
    lda #0
    sta drawn,x
    lda #2
    bne @go
@here:
    lda drawn,x
    bne @n
    jsr far_side
    sta walk_off,x
    lda #1
    sta drawn,x
@go:
    sta walk_dir,x
    lda #1
    sta walk_any
@n:
    dex
    bpl @p
    jsr water_open
    jmp draw_candle

; A = pixels from person X's place in the picture to the nearer edge, even.
far_side:
    txa
    sta w0
    lda view_place
    asl a
    asl a
    ora w0
    tay
    lda person_x,y
    bpl @left
    eor #$FF
    sec
    sbc #8
@left:
    and #$FE
    rts

; One step for everyone who is walking. wait_frame calls this, so it may touch
; nothing but its own scratch.
walk_step:
    txa
    pha
    tya
    pha
    lda #0
    sta walk_any
    ldx #3
@p:
    lda walk_dir,x
    beq @n
    cmp #1
    beq @in
    jsr far_side
    cmp walk_off,x
    bne @out
    lda #0
    sta walk_dir,x
    jsr hide_person
    jmp @n
@out:
    inc walk_off,x
    inc walk_off,x
    bne @draw
@in:
    lda walk_off,x
    bne @near
    sta walk_dir,x
    beq @n
@near:
    dec walk_off,x
    dec walk_off,x
@draw:
    inc walk_any
    stx w_who
    txa
    pha
    jsr draw_person
    pla
    tax
@n:
    dex
    bpl @p
    pla
    tay
    pla
    tax
    rts
hide_person:
    ldy person_oam,x
    lda #$F8
    sta OAM,y
    sta OAM+4,y
    sta OAM+8,y
    sta OAM+12,y
    sta OAM+16,y
    sta OAM+20,y
    rts
person_oam: .byte 16, 40, 64, 88

; Person w_who into their six sprites, walk_off pixels out from their place.
draw_person:
    ldx w_who
    lda view_place
    asl a
    asl a
    ora w_who
    tay
    lda person_x,y
    bmi @right_side
    sec
    sbc walk_off,x
    jmp @x
@right_side:
    clc
    adc walk_off,x
@x:
    sta w0
    ldy view_place
    lda person_y,y
    sta w1
    lda walk_off,x          ; a small step up and down
    lsr a
    lsr a
    lsr a
    bcc @flat
    dec w1
@flat:
    txa
    asl a
    sta w2
    asl a
    adc w2
    adc #S_PEOPLE
    sta w2
    lda person_oam,x
    tax
    ldy #6
@s:
    lda w1
    sta OAM,x
    lda w2
    sta OAM+1,x
    lda w_who
    sta OAM+2,x
    lda w0
    sta OAM+3,x
    inc w2
    tya
    and #1
    bne @right
    lda w0
    clc
    adc #8
    sta w0
    bne @nx
@right:
    lda w0
    sec
    sbc #8
    sta w0
    lda w1
    clc
    adc #8
    sta w1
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
    ldx #LN_WAITED
    lda #3
    ldy st_turn
    cpy #TURN_MIDNIGHT
    bcc @w
    ldx #LN_WAIT_LATE
    lda #1
@w:
    sta turns_left
    jsr say_line
    jmp after_talk

cmd_ring:
    ldx #LN_RING_WHERE
    lda st_place
    cmp #PL_BELFRY
    bne @say
    ldx #LN_RING_SPENT
    lda st_rings
    cmp #RINGS
    bcc @ring
@say:
    jmp say_line
@ring:
    far ring_cmd
    rts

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
    jmp @sure
@blame:
    lda #3
    jmp @sure
@both:
    lda #0
    sta k1                  ; bit 0 Orin's account, bit 1 Maren's
    lda #FL_SAYSRANG
    jsr has_flag
    beq @nr
    inc k1
@nr:
    lda #FL_SAYSSTOP
    jsr has_flag
    beq @ns
    inc k1
    inc k1
@ns:
    ldy k1
    ldx want_account,y
    beq @four
    jmp say_line
@four:
    lda #4
    bne @sure
@ilsa:
    lda #FL_TRUENAME
    jsr has_flag
    bne @known
    ldx #LN_WRITE_GUESS
    jmp say_line
@known:
    ; What the player has read counts, laid side by side or not.
    ldx #2
    stx k1                  ; 0 neither hour, 1 nine, 2 eight
    lda #FL_NINE
    jsr has_flag
    bne @nine
    lda #FL_LASTCART
    jsr has_flag
    bne @nine
    lda #FL_TOLDNINE
    jsr has_flag
    bne @nine
    dec k1
    dec k1
    lda #FL_EIGHT
    jsr has_flag
    beq @hour
    inc k1
    inc k1
    bne @hour
@nine:
    dec k1
    lda #FL_EIGHT
    jsr has_flag
    beq @hour
    lda #FL_EARLY
    jsr has_flag
    bne @hour
    jsr two_times
@hour:
    ; What the record still lacks, before the pen is offered.
    ldy k1
    ldx want_hour,y
    lda #FL_EARLY
    jsr has_want
    beq @five
    ldx #LN_WANT_WITNESS
    lda #FL_WITNESS
    jsr has_want
    beq @five
    ldx #LN_WANT_ALOUD
    lda #FL_ALOUD
    jsr has_want
    beq @five
    ldx #LN_WANT_LAMP
    lda #FL_LAMP
    jsr has_want
    beq @five
    lda #6
    bne @sure
@five:
    lda #5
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
    stx st_close            ; from here on the night ends this way
    jmp save_game
@kept:
    ldx #LN_KEPT
    jmp say_line
want_account:   .byte LN_WRITE_BOTH, LN_WANT_MAREN, LN_WANT_ORIN, 0
want_hour:      .byte LN_WANT_HOURS, LN_WANT_EIGHT, LN_WANT_NINE
; Is flag A set? If not, say line X. Z set if it was missing.
has_want:
    stx k0
    jsr has_flag
    bne @r
    ldx k0
    jsr say_line
    lda #0
@r:
    rts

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
; strings the fixed program needs
str_plain:      .byte "AROUND", 0
str_hello:      .byte "HELLO", 0
str_help_bar:   .byte "A choose   SELECT type", 0
str_help_who:   .byte "Who?   A choose   B back", 0
str_help_one:   .byte "A choose   B back", 0
str_help_two:   .byte "A ask   SELECT add a word", 0
bit_mask:       .byte 1, 2, 4, 8, 16, 32, 64, 128
pick_x:         .byte 3, 13, 23
bar_col:        .byte 2, 7, 11, 14, 19, 25, 2, 7, 12, 17, 22
patch_lo:       .byte <576, <672, <768
patch_hi:       .byte >576, >672, >768
patch_to:       .byte $E0, $40, $A0
patch_to_hi:    .byte 0, 1, 1
toll_turn:      .byte 12, 24, 36, 48
home:           .byte PL_HALL, PL_STOVE, PL_SLUICE, PL_SHORE
place_scene:    .byte SC_SQUARE, SC_HALL, SC_BELFRY, SC_STOVE, SC_SHORE, SC_YARD, SC_SLUICE
place_song:     .byte 1, 5, 3, 2, 3, 3, 1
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
    .byte 24, 4, 220, 148
    .byte 88, 190, 60, 152
    .byte 44, 24, 214, 70
