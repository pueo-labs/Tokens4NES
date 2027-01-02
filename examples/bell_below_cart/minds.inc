; =============================================================================
; Townsfolk. Each is a small bounded agent. Once a turn it
;   reads state  ->  proposes one tool from a closed catalog  ->  the program
;   checks the proposal  ->  acts  ->  remembers the deed and its result.
;
; The policy is a table of authored rows, not a learned model. To try another
; policy, replace mind_policy and keep this contract:
;
;   in    mind = person 0-3. May read st_*, np_* and call has_flag.
;         May not write anything except m_tool, m_arg and its own scratch.
;   call  mind_first once, then mind_next for each further proposal.
;   out   carry clear: m_tool (0-6) and m_arg hold a proposal.
;         carry set:   nothing left to propose. The person stays put.
;
; Every proposal goes through tool_check. A bad one is refused, and
; the next is tried. STOP sets np_hold, and a held person proposes nothing.
; =============================================================================

minds_turn:
    lda #rules_bank         ; the habits are there
    jsr setbank
    lda #0
    sta mind
    ; People held by the bell go home when its time is up.
    lda st_turn
    cmp st_rung
    bcc @each
    ldx #PEALS-1
@free:
    stx k0
    lda peal_live,x
    jsr clear_flag
    ldx k0
    dex
    bpl @free
@each:
    lda st_turn             ; the last turn of it?
    clc
    adc #1
    cmp st_rung
    lda #FL_R_LAST
    bcc @not_last
    jsr set_flag
    jmp @step
@not_last:
    jsr clear_flag
@step:
    jsr mind_step
    inc mind
    lda mind
    cmp #4
    bne @step
    ; Who is away from home, and whether Maren and Edda are in one place.
    ldx #3
@out:
    stx k0
    lda np_place,x
    cmp home,x
    beq @in
    lda #FL_OUT_M
    clc
    adc k0
    jsr set_flag
    jmp @next
@in:
    lda #FL_OUT_M
    clc
    adc k0
    jsr clear_flag
@next:
    ldx k0
    dex
    bpl @out
    lda np_place
    cmp np_place+3
    beq @pair
    lda #FL_PAIR
    jsr clear_flag
    jmp @crowd
@pair:
    lda #FL_PAIR
    jsr set_flag
    ; Did the bell bring Maren or Sable and somebody else to where you are?
@crowd:
    ldy #0
    ldx #3
@here:
    lda np_place,x
    cmp st_place
    bne @far
    iny
@far:
    dex
    bpl @here
    cpy #2
    bcc @nobody
    lda st_place
    cmp np_place
    beq @rung
    cmp np_place+2
    bne @nobody
@rung:
    lda st_rings            ; talk, until the bell has called
    beq @hush
    lda #FL_HUSH
    jsr clear_flag
    lda #FL_CROWD
    jmp set_flag
@hush:
    lda #FL_CROWD
    jsr clear_flag
    lda #FL_HUSH
    jmp set_flag
@nobody:
    lda #FL_HUSH
    jsr clear_flag
    lda #FL_CROWD
    jmp clear_flag

mind_step:
    ldx mind
    lda #T_STAY
    sta m_tool
    sta m_arg
    lda np_hold,x
    beq @free
    dec np_hold,x
    lda #1                  ; held: asked to stop, and did
    bne @remember
@free:
    jsr mind_first
@try:
    bcs @idle
    jsr tool_check
    bcc @do
    jsr mind_next
    jmp @try
@idle:
    lda #T_STAY
    sta m_tool
    sta m_arg
    beq @remember
@do:
    jsr tool_do
    lda #0
@remember:
    ldx mind
    sta np_result,x
    lda m_tool
    sta np_tool,x
    lda m_arg
    sta np_arg,x
    ; Ring of the last eight deeds, for the notebook of whoever debugs this.
    ldy trace_at
    lda st_turn
    sta trace,y
    lda mind
    sta trace+1,y
    lda m_tool
    sta trace+2,y
    lda m_arg
    sta trace+3,y
    lda np_result,x
    sta trace+4,y
    tya
    clc
    adc #5
    cmp #40
    bcc @t
    lda #0
@t:
    sta trace_at
    rts

; --- the policy: first fitting row of the habit table -------------------------
; Row: who at from until need not alarm tool arg. 255 ends the table.
mind_first:
    ptr16 habit, habits
    jmp mind_scan
mind_next:
    lda habit
    clc
    adc #9
    sta habit
    bcc mind_scan
    inc habit+1
mind_scan:
    ldy #0
    lda (habit),y
    cmp #$FF
    bne @row
    sec
    rts
@row:
    cmp mind
    bne mind_next
    tax
    iny
    lda (habit),y
    cmp #$FF
    beq @time
    cmp np_place,x
    bne mind_next
@time:
    iny
    lda st_turn
    cmp (habit),y
    bcc mind_next
    iny
    cmp (habit),y
    bcs mind_next
    iny
    lda (habit),y
    beq @not
    jsr has_flag
    beq mind_next
@not:
    ldy #5
    lda (habit),y
    beq @alarm
    jsr has_flag
    bne mind_next
@alarm:
    ldx mind
    ldy #6
    lda np_alarm,x
    cmp (habit),y
    bcc mind_next
    iny
    lda (habit),y
    sta m_tool
    iny
    lda (habit),y
    sta m_arg
    ; Going where you already are is not a proposal, it is staying.
    lda m_tool
    cmp #T_WALK
    beq @here
    cmp #T_GATHER
    bne @yes
@here:
    lda m_arg
    cmp np_place,x
    bne @yes
    lda #T_STAY
    sta m_tool
@yes:
    clc
    rts

; --- the checks: carry set refuses --------------------------------------------
tool_check:
    ldx mind
    lda m_tool
    cmp #TOOLS
    bcs @no
    cmp #T_STAY
    beq @ok
    cmp #T_WALK
    beq @walk
    cmp #T_GATHER
    beq @walk
    cmp #T_TELL
    beq @tell
    cmp #T_SNATCH
    beq @snatch
    cmp #T_HIDE
    beq @hide
    ; KINDLE: in the yard, with the candle, once.
    lda np_place,x
    cmp #PL_YARD
    bne @no
    lda #FL_GAVECANDLE
    jsr has_flag
    beq @no
@ok:
    clc
    rts
@walk:
    lda m_arg
    cmp #7
    bcc @ok
@no:
    sec
    rts
@snatch:
    lda np_place,x
    cmp #PL_BELFRY
    bne @no
    lda #FL_SEALGONE
    jsr has_flag
    bne @no
    clc
    rts
@hide:
    lda np_place,x
    cmp #PL_HALL
    bne @no
    lda #FL_HAVEKEY
    jsr has_flag
    bne @no                 ; you hold the key, so she cannot
    clc
    rts
@tell:
    ; Somebody else here, and something they have not heard.
    ldy #0
@who:
    cpy mind
    beq @nw
    lda np_place,y
    cmp np_place,x
    bne @nw
    jsr fresh_news
    bcc @found
    ldx mind
@nw:
    iny
    cpy #4
    bne @who
    sec
    rts
@found:
    sty m_arg
    clc
    rts

; Is there a noun X has heard and Y has not? Carry clear and h_noun = byte
; offset if so. Keeps Y.
fresh_news:
    sty t4
    lda five,x
    sta t5
    lda five,y
    tay
    ldx t5
    lda #5
    sta t6
@b:
    lda np_heard,y
    eor #$FF
    and np_heard,x
    bne @yes
    inx
    iny
    dec t6
    bne @b
    ldy t4
    sec
    rts
@yes:
    sta t5                  ; the news itself
    sty t6
    ldy t4
    clc
    rts
five: .byte 0, 5, 10, 15

; --- the tools ------------------------------------------------------------------
tool_do:
    lda m_tool
    cmp #T_STAY
    bne *+5
    jmp @r
    cmp #T_WALK
    beq @walk
    cmp #T_GATHER
    beq @walk
    cmp #T_TELL
    beq @tell
    cmp #T_SNATCH
    beq @snatch
    cmp #T_HIDE
    beq @hide
    lda #FL_LITSTONE
    jsr set_flag
    lda #LN_KINDLE
    jmp seen_here
@hide:
    lda #FL_NOMINUTES
    jsr set_flag
    lda #LN_BURN
    jmp seen_here
@snatch:
    lda #FL_SEALGONE
    jsr set_flag
    ldx mind                ; done, and calmer for it
    dec np_alarm,x
    dec np_alarm,x
    lda #LN_SNATCH
    jmp seen_here
@walk:
    ldx mind
    lda m_arg
    sta np_place,x
    rts
@tell:
    ; Pass it all on. Standing travels too: a warm word lifts the listener a
    ; little, a cold one costs you.
    ldx t6
    lda np_heard,x
    ora t5
    sta np_heard,x
    ldx mind
    ldy m_arg
    lda np_trust,x
    beq @cold
    cmp #4
    bcc @told
    lda np_trust,y
    cmp #6
    bcs @told
    adc #1
    sta np_trust,y
    jmp @told
@cold:
    lda np_trust,y
    beq @told
    sec
    sbc #1
    sta np_trust,y
@told:
    lda #FL_GOSSIPED        ; worth a line once a night
    jsr has_flag
    bne @r
    ldx mind
    lda np_place,x
    cmp st_place
    bne @r
    lda #FL_GOSSIPED
    jsr set_flag
    lda #LN_GOSSIP
    jmp seen_here
@r:
    rts

; The player only learns of a deed by being there.
seen_here:
    ldx mind
    ldy np_place,x
    cpy st_place
    bne no_event
add_event:
    ldx ev_n
    cpx #10
    bcs no_event
    sta events,x
    inc ev_n
no_event:
    rts
