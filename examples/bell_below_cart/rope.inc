; =============================================================================
; The rope. A pulls it. Quick pulls make a group, a pause starts the next, and
; the groups are what the town hears. ring_play listens to the hands, ring_cmd
; gives the peal its meaning. The pictures of the bell leaning are tile numbers
; in bell_tiles, three sets of eight rows by twelve.
; =============================================================================
GAP_GROUP = 32              ; frames of quiet that end a group
TICK      = 14              ; each tick of the wait after that
TICKS     = 10              ; and the peal is done when they have gone
SLACK     = 10              ; frames before the rope can be pulled again
PULLS     = 10
HANDS     = 156             ; the four sprites of the hands, in OAM

; Returns carry clear and A = the peal, or carry set if the rope was let go
; before the first pull.
ring_play:
    lda #0
    sta rg_n
    sta rg_total
    sta rg_split
    sta rg_left
    sta pad_edge
    sta speaker
    lda #255
    sta rg_gap
    sta swing_t
    lda #4
    sta rg_col
    lda #24
    sta cur_row
    lda #2
    sta cur_col
    lda #5
    jsr put_char
    jsr next_mark
    ptr16 p0, str_help_rope
    jsr help_line
    lda #7
    sta ui_mode
@l:
    jsr wait_frame
    jsr swing
    jsr take_pad
    sta pressed
    and #BTN_A|BTN_DOWN
    beq @quiet
    lda rg_total
    cmp #PULLS
    bcs @quiet
    lda rg_gap
    cmp #SLACK
    bcc @quiet
    jsr pull
    jmp @l
@quiet:
    lda rg_gap
    cmp #255
    bne @ringing
    lda pressed
    and #BTN_B
    beq @l
    jsr @leave
    sec
    rts
@ringing:
    inc rg_gap
    lda rg_gap
    lda pressed
    and #BTN_B|BTN_START
    bne @done
    lda rg_gap
    cmp #GAP_GROUP
    bcc @l
    beq @apart
    ; A light goes out. With the last one the peal is over.
    dec rg_tick
    bne @l
    lda #TICK
    sta rg_tick
    dec rg_left
    php
    jsr draw_ticks
    plp
    bne @l
    beq @done
@apart:
    lda #TICK
    sta rg_tick
    lda #TICKS
    sta rg_left
    jsr draw_ticks
    ; The next mark steps away, so the pause can be seen as well as heard.
    lda #1
    sta rg_split
    lda rg_col
    sta cur_col
    lda #24
    sta cur_row
    lda #0
    jsr put_char
    inc rg_col
    jsr next_mark
    jmp @l
@done:
    jsr @leave
    jsr peal_of
    clc
    rts
@leave:
    lda #0
    sta ui_mode
    lda #$F8
    sta OAM+HANDS
    sta OAM+HANDS+4
    sta OAM+HANDS+8
    sta OAM+HANDS+12
    rts

pull:
    lda rg_left             ; still time: put the lights away
    beq @in_time
    lda #0
    sta rg_left
    jsr draw_ticks
@in_time:
    lda rg_n
    beq @new
    lda rg_split
    bne @new
    ldx rg_n
    inc rg_groups-1,x
    bne @mark
@new:
    ldx rg_n
    lda #1
    sta rg_groups,x
    inc rg_n
    lda rg_total
    bne @mark
    ptr16 p0, str_help_done
    jsr help_line
@mark:
    inc rg_total
    lda #0
    sta rg_gap
    sta rg_split
    sta swing_t
    lda #24
    sta cur_row
    lda rg_col
    sta cur_col
    lda #6
    jsr put_char
    inc rg_col
; An empty pip where the next stroke will land.
next_mark:
    lda #24
    sta cur_row
    lda rg_col
    sta cur_col
    lda #7
    jmp put_char

; Which peal the groups make. story::peal is the same rule.
peal_of:
    lda rg_n
    cmp #1
    bne @table
    lda rg_groups
    cmp #5
    bcc @table
    lda #2
    rts
@table:
    ldx #0
@p:
    txa
    asl a
    asl a
    tay
    lda peal_groups,y
    cmp rg_n
    bne @next
    sta t0
    stx t1
    ldx #0
@g:
    iny
    lda peal_groups,y
    cmp rg_groups,x
    bne @differ
    inx
    cpx t0
    bne @g
    lda t1
    rts
@differ:
    ldx t1
@next:
    inx
    cpx #PEAL_ODD
    bne @p
    txa
    rts

; One frame of the bell: it tips away with the pull, speaks, and comes back.
swing:
    lda swing_t
    cmp #40
    bcs @still
    inc swing_t
    cmp #0
    beq @left
    cmp #4
    beq @strike
    cmp #9
    beq @middle
    cmp #14
    beq @right
    cmp #22
    bne @still
@middle:
    lda #1
    bne @frame
@left:
    lda #2
    bne @frame
@right:
    lda #3
@frame:
    sta bell_now
    bne @still
@strike:
    jsr sfx_ring
@still:
    jmp hands

; In the NMI: all 96 tiles of pose bell_now, so no frame shows half a swing.
bell_pose:
    ldx bell_now
    lda bell_set_lo-1,x
    sta n1
    lda bell_set_hi-1,x
    sta n2
    ldx #0
    stx bell_now
    ldy #0
@row:
    lda bell_at_hi,x
    sta ADDR
    lda bell_at_lo,x
    sta ADDR
    .repeat 12
    lda (n1),y
    sta DATA
    iny
    .endrepeat
    inx
    cpx #8
    bne @row
    rts
bell_set_lo: .byte <bell_tiles, <(bell_tiles+96), <(bell_tiles+192)
bell_set_hi: .byte >bell_tiles, >(bell_tiles+96), >(bell_tiles+192)
bell_at_lo:
    .repeat 8, I
    .byte <($2000+(BELL_ROW+I)*32+BELL_COL)
    .endrepeat
bell_at_hi:
    .repeat 8, I
    .byte >($2000+(BELL_ROW+I)*32+BELL_COL)
    .endrepeat

; The lights of the wait, one for each tick left, in place of the rings left.
draw_ticks:
    lda ending              ; nothing is counted when she is rung back
    bne @r
    lda rg_left
    beq @none
    jsr clear_line
    ptr16 p0, str_time
    ldx #3
    jsr line_str
    ldx rg_left
@c:
    lda #11
    sta linebuf+14,x
    dex
    bne @c
    beq @send
@none:
    jsr rope_left
@send:
    lda #22
    jmp send_line
@r:
    rts

; Two hands on the rope, down with the pull and up after it.
hands:
    lda swing_t
    lsr a
    lsr a
    tax
    cpx #hand_n
    bcc @t
    ldx #hand_n-1
@t:
    lda hand_y,x
    ldx #0
    stx t0
@s:
    ldy t0
    sta OAM+HANDS,x
    pha
    tya
    clc
    adc #S_HANDS
    sta OAM+HANDS+1,x
    lda #0
    sta OAM+HANDS+2,x
    tya
    and #1
    asl a
    asl a
    asl a
    adc #121
    sta OAM+HANDS+3,x
    pla
    cpy #1
    bne @same
    clc
    adc #8
@same:
    inx
    inx
    inx
    inx
    inc t0
    cpx #16
    bne @s
    rts
hand_y: .byte 90, 97, 100, 98, 94, 90, 87, 85, 84
hand_n = *-hand_y

; "Left tonight" and a mark for each ring, from column 3.
rope_left:
    jsr rings_left
    ptr16 p0, str_left
    ldx #3
    jmp line_str
; A mark for each ring left, from column 23 of a clear linebuf.
rings_left:
    jsr clear_line
    ldx #23
    lda #RINGS
    sec
    sbc st_rings
    tay
@p:
    dey
    bmi @r
    lda #6
    sta linebuf,x
    inx
    inx
    bne @p
@r:
    rts

; The known rules beside the rope: marks and who they call, two to a row.
rope_rules:
    lda #0
    sta k0
    lda #18
    sta k2
    jsr clear_line
    lda #3
    sta k1                  ; column of the next rule
@p:
    ldx k0
    lda peal_known,x
    jsr has_flag
    beq @n
    ldx k0
    lda peal_marks_lo,x
    sta p0
    lda peal_marks_hi,x
    sta p0+1
    ldx k1
    jsr line_str
    inx
    lda k0
    cmp #3
    bne @to
    lda #FL_RANGHOME        ; nobody has said where this one goes
    stx t2
    jsr has_flag
    php
    ldx t2
    plp
    bne @her
    lda #'?'
    sta linebuf,x
    bne @placed
@her:
    lda #4
    bne @noun
@to:
    ldy k0
    lda peal_to,y
    tay
    lda place_nouns,y
@noun:
    jsr line_noun
@placed:
    lda k1
    clc
    adc #14
    sta k1
    cmp #31
    bne @n
    lda k2
    jsr send_line
    jsr clear_line
    lda #20
    sta k2
    lda #3
    sta k1
@n:
    inc k0
    lda k0
    cmp #PEAL_ODD
    bne @p
    lda k1
    cmp #3
    beq @r
    lda k2
    jmp send_line
@r:
    rts

; The rules of ringing in the notebook, from row cur_row down.
draw_peals:
    lda cur_row
    sta k2
    lda #0
    sta k0
    sta k1                  ; how many are known
@p:
    ldx k0
    lda peal_known,x
    jsr has_flag
    beq @n
    inc k1
    jsr clear_line
    ldx k0
    lda peal_marks_lo,x
    sta p0
    lda peal_marks_hi,x
    sta p0+1
    ldx #3
    jsr line_str
    ldx k0
    lda peal_name_lo,x
    sta p0
    lda peal_name_hi,x
    sta p0+1
    cpx #3
    bne @name
    lda #FL_RANGHOME        ; nobody has said what this one is for
    jsr has_flag
    bne @name
    ptr16 p0, str_shore
@name:
    ldx #13
    jsr line_str
    lda k2
    jsr send_line
    inc k2
    inc k2
@n:
    inc k0
    lda k0
    cmp #PEAL_ODD
    bne @p
    lda k1
    bne @r
    jsr clear_line
    ptr16 p0, str_no_rules
    ldx #3
    jsr line_str
    lda k2
    jmp send_line
@r:
    rts

; -----------------------------------------------------------------------------
; RING, in the belfry, with arms left. Night::ring in sim.rs is the same code.
; -----------------------------------------------------------------------------
ring_cmd:
    jsr stop_song
    jsr clear_text
    jsr rope_left
    lda #22
    jsr send_line
    jsr rope_rules
    jsr ring_play
    bcc @rang
    ldx #LN_RING_NONE
    jsr f_say_line
    lda #3
    jmp song_play
@rang:
    sta rg_kind
    inc st_rings
    lda st_rings
    cmp #RINGS
    bcc @arms
    lda #FL_SPENT
    jsr set_flag
@arms:
    ldx #PEALS-1
@free:
    stx k0
    lda peal_live,x
    jsr clear_flag
    ldx k0
    dex
    bpl @free
    ldx #3                  ; the bell outranks a promise to stay
@let:
    lda #0
    sta np_hold,x
    dex
    bpl @let
    lda np_place+3
    sta rg_edda
    ldx rg_kind
    lda peal_known,x
    beq @known
    jsr set_flag
@known:
    lda #0
    sta rg_twice
    lda rg_kind
    cmp #2
    bne @new
    lda #FL_CRIED
    jsr has_flag
    beq @new
    inc rg_twice            ; nobody runs for the same lie again
    lda #0
    sta st_rung
    beq @turn
@new:
    ldx rg_kind
    lda peal_hold,x
    sec                     ; the turn it takes to ring, and then the hold
    adc st_turn
    sta st_rung
    lda peal_live,x
    jsr set_flag
    lda rg_kind
    cmp #2
    bne @n2
    lda #FL_CRIED
    jsr set_flag
    jsr chill
    jmp @turn
@n2:
    cmp #3
    bne @n3
    lda #FL_RANGHOME
    jsr set_flag
    jmp @turn
@n3:
    cmp #PEAL_ODD
    bne @turn
    inc np_alarm
@turn:
    lda #1
    sta turns_left
    jsr f_turns
    lda rg_twice
    beq @once
    ldx #LN_RANG_TWICE
    bne @say
@once:
    lda rg_kind
    cmp #PEAL_ODD
    beq @odd
    cmp #3
    bne @cut
    ; The town below answers in its own voice.
    lda #30
    jsr wait_frames
    jsr sfx_toll
    lda #110
    jsr wait_frames
    ldx #LN_RANG3_ALONE
    lda np_place+3
    cmp #PL_BELFRY
    bne @say
    ldx #LN_RANG3_HERE
    cmp rg_edda
    beq @say
    ldx #LN_RANG3
    bne @say
@odd:
    ldx #LN_RANG4
@say:
    jsr f_say_line
    jsr f_settle
    lda #3
    jmp song_play
@cut:
    ; Go and see who came.
    tax
    lda peal_to,x
    jsr mark_seen
    jsr fade_out
    ldx rg_kind
    lda peal_to,x
    sta view_place
    tax
    lda place_scene,x
    tax
    jsr f_stage
    jsr draw_place
    jsr comers
    jsr fade_in
    lda #50
    jsr wait_frames
    ldx #LN_RANG_ALONE
    lda k3
    beq @line
    lda rg_kind
    clc
    adc #LN_RANG0
    tax
@line:
    jsr f_say_line
    jsr fade_out
    jsr f_arrive
    jmp f_settle

; Everyone in this picture who set out this turn starts from its edge.
; k3 = how many people are here at all.
comers:
    lda #0
    sta k3
    ldx #3
@p:
    lda drawn,x
    beq @n
    inc k3
    lda np_result,x
    bne @n
    lda np_tool,x
    cmp #T_WALK
    beq @walk
    cmp #T_GATHER
    bne @n
@walk:
    jsr far_side
    sta walk_off,x
    lda #1
    sta walk_dir,x
    sta walk_any
    jsr hide_person
@n:
    dex
    bpl @p
    rts

str_help_rope:  .byte "A pull the ROPE   B let go", 0
str_time:       .byte "Still time", 0
str_help_done:  .byte "A pull again   B that is all", 0
str_left:       .byte "Left for tonight", 0
str_shore:      .byte "AS THE SHORE RINGS", 0
str_no_rules:   .byte "You know no rules for it yet.", 0
