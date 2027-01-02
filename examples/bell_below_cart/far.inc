; =============================================================================
; The far bank: everything that runs before, after or beside the night itself.
; The title, the notebook, the endings and the stone. rope.inc has the bell and
; board.inc the letter board. This code may call the fixed bank freely, but any
; routine there that maps a bank has to be called by its f_ name.
; =============================================================================
far_bank = 7

; A save that could not be read is worth a page before the title.
lost_pages:
    lda lost
    beq @r
    ldx #SC_HALL
    jsr f_stage
    jsr fade_in
    ldx #LN_LOST
    lda lost
    cmp #1
    beq @say
    ldx #LN_OLDER
@say:
    jsr f_say_line
@r:
    rts

title:
    jsr fade_out
    jsr song_title
    ldx #SC_TITLE
    jsr f_load_scene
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
    lda #5
    sta note_i              ; the record named last
    lda #0
    sta ext                 ; 1 while the saved night is at stake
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
    jsr sfx_toll_near
@nt:
    lda hold_t
    bne @nr
    jsr title_records
@nr:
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
    lda title_sel
    bne @keep
    lda st_live
    beq @leave
    lda ext
    bne @leave
    ; A new night over a saved one asks first, with the pointer on KEEP.
    inc ext
    inc title_sel
    ptr16 p0, str_menu3
    lda #25
    jsr title_row
    ptr16 p0, str_stake
@row:
    lda #27
    jsr title_row
    jmp @l
@keep:
    lda ext
    beq @leave
    dec ext
    ptr16 p0, str_menu2
    lda #25
    jsr title_row
    ptr16 p0, str_blank
    jmp @row
@leave:
    jsr fade_out
    jsr stop_song
    lda title_sel
    beq @fresh
    rts
@fresh:
    jsr new_night
    ldx #SC_SHORE
    jsr f_stage
    lda #1
    jsr song_play
    jsr fade_in
    ldx #LN_INTRO1
    jsr f_say_line
    jmp fade_out

; Write the string at p0 on row A, from column 1.
title_row:
    pha
    jsr clear_line
    ldx #1
    jsr line_str
    pla
    jmp send_line

; The bottom row tells the six records in turn, one for each time hold_t wraps.
title_records:
    lda ext
    bne @r
    ldx note_i
    inx
    cpx #6
    bne @n
    ldx #0
@n:
    stx note_i
    jsr record_line
    ptr16 p0, str_one
    ldx #1
    jsr line_str
    lda #27
    jmp send_line
@r:
    rts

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

; A fresh night. Night::new in sim.rs is the same list.
new_night:
    ldx #mt_first-st
    lda #0
@z:
    sta st-1,x
    dex
    bne @z
    ldx #3
@p:
    lda home,x
    sta np_place,x
    lda #1
    sta np_trust,x
    lda #$FF
    sta np_seen,x
    dex
    bpl @p
    lda #PL_BELFRY
    sta st_place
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
    lda mt_stone            ; and a line that was kept can be read
    beq @bare
    lda #FL_CUTLINE
    jsr set_flag
@bare:
    lda #1
    sta st_live
    rts

; -----------------------------------------------------------------------------
; Notebook: facts, then people, then the rules of ringing. A turns the page, B
; closes it: carry set. The caller adds the last page, a nudge.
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
    bcs @r
    jsr clear_text
    lda #0
    sta ext
    ptr16 p0, str_know
    jsr note_title
@room:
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
    jsr note_line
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
    jsr note_line
@any:
    jsr note_wait
    bcc @folk
@r:
    rts
@folk:
    jsr clear_text
    ptr16 p0, str_folk
    jsr note_title
    lda #0
    sta note_i
    sta ext
@p:
    jsr folk_line
    jsr note_line
    inc note_i
    lda note_i
    cmp #4
    bne @p
    jsr note_wait
    bcs @r
    jsr clear_text
    jsr rings_left          ; on the title row, after the title
    ptr16 p0, str_bell
    jsr note_title2
    lda #18
    sta cur_row
    jsr draw_peals
    jsr note_wait
    bcs @r
    jsr draw_status
    clc
    rts

; Send linebuf as the next of four lines on a page.
note_line:
    lda ext
    asl a
    adc #19
    inc ext
    jmp send_line

; Who, where, when, and how they feel about you.
folk_line:
    jsr clear_line
    lda note_i
    clc
    adc #1
    ldx #2
    jsr line_noun
    ldy note_i
    ldx np_seen,y
    cpx #7
    bcc @seen
    ptr16 p0, str_not_seen
    ldx #10
    jmp line_str
@seen:
    lda place_nouns,x
    ldx #10
    jsr line_noun
    ldy note_i
    lda np_when,y
    ldx #19
    cmp #24
    bcc @one
    dex
@one:
    jsr line_time
    lda note_i              ; how a stranger feels is not known
    clc
    adc #FL_MET_M
    jsr has_flag
    bne @met
    rts
@met:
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
    ldx #25
    jmp line_str

note_title:
    jsr clear_line
note_title2:
    ldx #2
    jsr line_str
    jsr line_amber
    lda #16                 ; in place of the status, which play draws again
    jmp send_line

note_wait:
    ptr16 p0, str_help_notes
    jsr help_line
    jsr f_page_wait
    lda pressed
    and #BTN_B
    beq @on
    sec
    rts
@on:
    clc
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
; The stone, close up. The picture keeps one row clear for the player's line.
; -----------------------------------------------------------------------------
stone_scene:
    jsr fade_out
    ldx #SC_STONE
    jsr f_stage
    rts

; LOOK at it in the yard: the old letters, and whatever was cut above them.
stone_look:
    lda txt
    pha
    lda txt+1
    pha
    lda txt_bank
    pha
    jsr stone_scene
    lda #STONE_COLS
    sta cut_n
    ptr16 p0, mt_stone
    jsr stone_letters
    jsr fade_in
    pla
    sta txt_bank
    pla
    sta txt+1
    pla
    sta txt
    jsr f_say
    jsr fade_out
    jmp f_arrive

; The string at p0, cut into the stone as far as cut_n, and centered. Spaces are
; bare stone.
stone_letters:
    ldy #0
@n:
    lda (p0),y
    beq @len
    iny
    cpy #STONE_COLS
    bne @n
@len:
    sty k0
    lda #STONE_COLS
    sec
    sbc k0
    lsr a
    sta k1                  ; bare cells before the line
    lda #STONE_ROW
    sta cur_row
    lda #STONE_COL
    sta cur_col
    lda #STONE_COLS
    jsr q_open
    lda #0
    sta k2
    ldy #0
@c:
    lda k1
    beq @letter
    dec k1
@bare:
    lda #STONE_GLYPHS+27
    bne @put
@letter:
    cpy k0
    bcs @bare
    cpy cut_n
    bcs @bare
    lda (p0),y
    iny
    cmp #' '
    beq @bare
    cmp #$27
    bne @az
    lda #STONE_GLYPHS+26
    bne @put
@az:
    clc
    adc #STONE_GLYPHS-'A'
@put:
    jsr q_put
    inc k2
    lda k2
    cmp #STONE_COLS
    bne @c
    jmp q_send

; -----------------------------------------------------------------------------
; Endings.
; -----------------------------------------------------------------------------
finish:
    ldx ending
    lda end_bit-1,x
    ora mt_ends
    sta mt_ends
    lda ending
    sta st_close            ; the night stays live until the card is up
    jsr f_save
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
    jsr f_say_line
    lda ending
    cmp #6
    bne @stone
    ldx #SC_SLUICE
    jsr end_cut
    ldx #LN_END6A
    jsr f_say_line
    ldx #SC_STREET
    jsr end_cut
    lda #FL_MENDED
    jsr has_flag
    beq @walks
    lda #LN_END6M-LN_END6B
@walks:
    clc
    adc #LN_END6B
    tax
    jsr f_say_line
    lda #0                  ; what else came of tonight
    sta ending
@did:
    ldx ending
    lda did_lo,x
    ldy did_hi,x
    jsr found
    beq @not
    ldx ending
    lda did_line,x
    tax
    jsr f_say_line
@not:
    inc ending
    lda ending
    cmp #DID
    bne @did
    lda #6
    sta ending
    ldx #LN_END6N
    jsr f_say_line
    ldx #LN_END6C
    jsr f_say_line
    jsr ring_her_back
@stone:
    lda ending
    cmp #4
    bcc @card
    ; The player's own line goes on the stone. The board gives back only a line
    ; about her, or none.
    jsr stone_scene
    jsr fade_in
    ldx #LN_FILLED
    jsr f_say_line
    lda #1
    sta kb_mode
    jsr keyboard
    lda #0
    sta kb_mode
    jsr clear_text
    lda line_len
    beq @bare
    lda #0                  ; letter by letter, as she did it
    sta cut_n
@cut:
    inc cut_n
    ptr16 p0, line
    jsr stone_letters
    jsr sfx_click
    lda #6
    jsr wait_frames
    lda cut_n
    cmp line_len
    bcc @cut
    ldx #LN_CUT
    jsr f_say_line
@bare:
    ldx #22
@c:
    lda line,x
    sta mt_stone,x
    dex
    bpl @c
    lda #0
    sta mt_stone+23
    jsr f_save
@card:
    inc mt_nights
    lda #0
    sta st_live
    sta st_close
    jsr f_save
@one:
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
    ptr16 p0, str_help_more
    lda #6
    jsr card_wait
    bcs @one
    jsr passed_by
    ; All six, by name or by the shape of the name.
@all:
    jsr clear_text
    jsr clear_line
    ptr16 p0, str_six
    jsr note_title2
    lda #0
    sta ending
    sta note_i
@six:
    jsr record_line
    lda note_i
    clc
    adc #18
    jsr send_line
    inc note_i
    lda note_i
    cmp #6
    bne @six
    ptr16 p0, str_help_card
    lda #4
    jsr card_wait
    bcs @all
    rts

; The foot of a card, p0 its button, A the ui_mode. No letter board can be
; reached from here, so SELECT opens the page with the emergency number. Carry
; set after that page: draw the card again.
card_wait:
    sta ext
    jsr help_line
    jsr clear_line
    ptr16 p0, str_not_safe2
    ldx #2
    jsr line_str
    lda #25
    jsr send_line
    lda ext
    sta ui_mode
    lda #0
    sta pad_edge
@w:
    jsr idle_frame
    jsr take_pad
    sta pressed
    and #BTN_SELECT
    bne @page
    lda pressed
    and #BTN_A|BTN_B|BTN_START
    beq @w
    lda #0
    sta ui_mode
    clc
    rts
@page:
    lda #SAY_CARE
    jsr care_say
    lda #16                 ; its title
    jsr blank_row
    sec
    rts

; One thing this night had and the player did not find. Each night starts at
; another row of the table.
passed_by:
    lda mt_nights
@mod:
    cmp #MISSED
    bcc @from
    sbc #MISSED
    bcs @mod
@from:
    sta note_i
    lda #MISSED
    sta ext
@row:
    ldx note_i
    lda missed_lo,x
    ldy missed_hi,x
    jsr found
    beq @say
    inc note_i
    lda note_i
    cmp #MISSED
    bcc @next
    lda #0
    sta note_i
@next:
    dec ext
    bne @row
    rts
@say:
    ldx note_i
    lda missed_line,x
    tax
    jmp f_say_line

; A sign that something was done, A low and Y high: a flag if Y is $FF, else the
; row of a page that was read. Z clear if it was.
found:
    cpy #$FF
    bne @page
    jmp has_flag
@page:
    sta k0
    tya
    lsr a
    lda k0
    ror a
    lsr a
    lsr a
    tay
    lda k0
    and #7
    tax
    lda st_told,y
    and bit_mask,x
    rts

; Record note_i, 0 to 5, into linebuf: its number, and its name if it has been
; written. If not, the shape of the name, one dot for each letter.
record_line:
    jsr clear_line
    ldx note_i
    lda end_lo,x
    sta p0
    lda end_hi,x
    sta p0+1
    txa
    clc
    adc #'1'
    sta linebuf+8
    ldx #11
    jsr line_str
    ldx note_i
    lda end_bit,x
    and mt_ends
    bne @named
    ldx #11
@c:
    lda linebuf,x
    cmp #'A'
    bcc @n
    lda #11
    sta linebuf,x
@n:
    inx
    cpx #32
    bne @c
    rts
@named:
    jmp line_amber

end_cut:
    stx scene_now
    jsr fade_out
    ldx scene_now
end_stage:
    jsr f_stage
    jmp fade_in

; The best ending is rung by the player. Anything will do, and three and one
; is heard for what it is.
ring_her_back:
    jsr fade_out
    jsr stop_song
    ldx #SC_BELFRY
    jsr f_stage
    lda #PL_BELFRY
    sta view_place
    lda #3
    sta w_who
    lda #0
    sta walk_off+3
    jsr draw_person
    jsr fade_in
    ldx #LN_END6R
    jsr f_say_line
@again:
    jsr clear_text
    jsr ring_play
    bcs @again
    sta rg_kind
    lda #40
    jsr wait_frames
    jsr sfx_toll_near
    lda #90
    jsr wait_frames
    lda #4
    jsr song_play
    ldx #LN_END6D
    lda rg_kind
    cmp #3
    beq @say
    ldx #LN_END6E
@say:
    jmp f_say_line

str_help_notes: .byte "A more   B close", 0
str_not_safe2:  .byte "NOT SAFE? PRESS SELECT", 0
str_help_card:  .byte "A back to the shore", 0
str_help_more:  .byte "A go on", 0
str_know:       .byte "WHAT I KNOW", 0
str_folk:       .byte "WHO WAS WHERE, LAST SEEN", 0
str_bell:       .byte "WHAT THE BELL SAYS", 0
str_not_seen:   .byte "not seen tonight", 0
str_nothing_yet: .byte "Nothing yet.", 0
str_record:     .byte "RECORD   OF 6", 0
str_menu1:      .byte "     NEW NIGHT", 0
str_menu2:      .byte "  CONTINUE      NEW NIGHT", 0
str_menu3:      .byte "  KEEP IT       NEW NIGHT", 0
str_stake:      .byte " THE SAVED NIGHT WILL BE LOST", 0
str_blank:      .byte 0
str_one:        .byte "RECORD", 0
str_six:        .byte "THE SIX RECORDS", 0
str_byline:     .byte "   TOKENS4     RECORDS ", 0
str_of6:        .byte " OF 6", 0
end_scene:      .byte SC_HALL, SC_SHORE, SC_SQUARE, SC_SQUARE, SC_SQUARE, SC_HALL
end_song:       .byte 3, 3, 3, 1, 4, 4
end_bit:        .byte 1, 2, 4, 8, 16, 32
; WRITE, in the HALL. Night::write in sim.rs is the same code.
write_cmd:
    lda st_place
    cmp #PL_HALL
    beq @here
    ldx #LN_WRITE_WHERE
    jmp f_say_line
@here:
    lda cmd_b               ; ILSA HOLT is two people
    beq @one
    cmp #6
    bcs @one
    lda cmd_a
    cmp #6
    bcs @one
    ldx #LN_WRITE_ONE
    jmp f_say_line
@one:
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
    jmp f_say_line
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
    jmp f_say_line
@four:
    lda #4
    bne @sure
@ilsa:
    lda #FL_TRUENAME
    jsr has_flag
    bne @known
    ldx #LN_WRITE_GUESS
    jmp f_say_line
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
    jsr f_two_times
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
    jsr f_say_line
    pla
    tax
    lda pressed
    and #BTN_B
    bne @kept
    stx ending
    stx st_close            ; from here on the night ends this way
    jmp f_save
@kept:
    ldx #LN_KEPT
    jmp f_say_line
want_account:   .byte LN_WRITE_BOTH, LN_WANT_MAREN, LN_WANT_ORIN, 0
want_hour:      .byte LN_WANT_HOURS, LN_WANT_EIGHT, LN_WANT_NINE
; Is flag A set? If not, say line X. Z set if it was missing.
has_want:
    stx k0
    jsr has_flag
    bne @r
    ldx k0
    jsr f_say_line
    lda #0
@r:
    rts


.include "examples/bell_below_cart/rope.inc"
.include "examples/bell_below_cart/board.inc"
.include "tables/far.inc"
