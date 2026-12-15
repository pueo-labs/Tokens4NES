; Model-off chat interface study. The active conversation owns $10..$1F
; and 26 draft bytes. Select swaps both blocks with the inactive record.
; Rendering uses polled vblank. Full panel changes blank the display.
.include "src/native_screen.inc"
topic=$1e
rem_val=$1f
redraw=$22
speaker=$21
note_len=$23
note_other_len=$24
scroll_view=$25
live_step=$26
live_cnt=$27
sram_sum=$28
sram_xor=$29
sfx_timer=$2a
sfx_kind=$2b
diag_class=$2c
diag_ok=$2d
cur=$10
len=$11
preset=$12
answer=$13
tick=$14
val=$15
lhs=$16
rhs=$17
op=$18
valid=$19
result=$1a
place=$1b
column=$1c
count=$1d
draft=$0300
note_buf=$0380
note_other=$03a0
hist_last=$0400
hist_prev=$0420
hist_other=$0440
.macro bar row
    at ($2001+row*32)
    lda #$12
    sta DATA
    ldx #28
    lda #5
:
    sta DATA
    dex
    bne :-
    lda #$12
    sta DATA
.endmacro
game_boot:
    at $0800
    lda #<atlas
    sta ptr
    lda #>atlas
    sta ptr+1
    ldx #11
    ldy #0
@page:
    lda (ptr),y
    sta DATA
    iny
    bne @page
    inc ptr+1
    dex
    bne @page
    at $1250
    ldx #0
@copy_mara:
    lda font+$e00,x
    sta DATA
    inx
    cpx #144
    bne @copy_mara
    jsr keycaps
    at $3f00
    ldx #0
@palette:
    lda colors,x
    sta DATA
    inx
    cpx #28
    bne @palette
    jsr clear_screen
    at $23c0
    ldx #0
@attr:
    lda attrs,x
    sta DATA
    inx
    cpx #64
    bne @attr
    bar 1
    label_at $2043,title
    bar 3
    label_at $2082,you
    at $2200
    ldx #0
@art:
    lda sky,x
    sta DATA
    inx
    cpx #192
    bne @art
    bar 22
    bar 28
    jsr audio_init
    jsr sram_load
    jsr identity
    jsr editor
    jmp refresh
loop:
    jsr vblank
    lda redraw
    beq :+
    dec redraw
    jsr line
    jsr pointer
:
    inc tick
    jsr audio_tick
    jsr gesture
    lda speaker
    bne @sparkle
    lda tick
    and #$7f
    cmp #5
    ldx #4
    bcs :+
    ldx #6
:
    stx $0209
    inx
    stx $020d
@sparkle:
    lda tick
    lsr
    and #63
    tax
    lda #$20
    sta $0219
    lda #1
    sta $021a
    lda tick
    eor #255
    sta $021b
    txa
    lsr
    lsr
    clc
    adc #129
    sta $0218
    jsr finish_frame
    jsr read_pad
    lda live_step
    beq @no_live
    lda edge
    and #32
    beq @chk_stop_b
    lda #0
    sta live_step
    sta live_cnt
    jmp swap
@chk_stop_b:
    lda edge
    and #$40
    beq @tick_live
    lda #0
    sta live_step
    sta live_cnt
    lda #14
    sta answer
    jmp @redraw_reply
@tick_live:
    dec live_cnt
    beq @live_adv
    jmp loop
@live_adv:
    lda live_step
    cmp #4
    bcs @live_done
    inc live_step
    lda #10
    sta live_cnt
    jmp @redraw_reply
@live_done:
    lda #0
    sta live_step
    lda #15
    sta answer
    jsr save_exchange
    jmp @redraw_reply
@no_live:
    lda edge
    and #32
    beq :+
    jmp swap
:
    lda edge
    bne :+
    jmp loop
:
    lda answer
    beq @keys
    lda edge
    and #8
    beq @chk_down
    lda scroll_view
    bne @stay_ans
    lda hist_prev+27
    beq @stay_ans
    jsr toggle_scroll
    jmp @redraw_reply
@chk_down:
    lda edge
    and #4
    beq @chk_b
    lda scroll_view
    beq @stay_ans
    jsr toggle_scroll
@redraw_reply:
    jsr vblank
    lda #0
    sta PPUMASK
    jsr reply
    jmp refresh
@chk_b:
    lda edge
    and #$40
    bne @back_cur
    lda edge
    and #$80
    bne @new_msg
@stay_ans:
    jmp loop
@new_msg:
    jsr ensure_cur_view
    lda #0
    sta len
    lda answer
    cmp #3
    bne :+
    lda #4
    bne @load
:
    cmp #1
    bne @back
    lda result
    bmi @back
    lda #2
@load:
    sta preset
    jsr recall
@back_cur:
    jsr ensure_cur_view
@back:
    lda #0
    sta answer
    jsr vblank
    lda #0
    sta PPUMASK
    jsr editor
    jmp refresh
@keys:
    lda edge
    and #$10
    beq @erase
    lda len
    beq @suggest
    jsr decide
    lda answer
    cmp #4
    beq :+
    lda #0
    sta topic
:
    lda answer
    cmp #13
    beq :+
    jsr save_exchange
    jsr sram_save
:
    jsr audio_for_reply
    lda #0
    sta tick
    jsr vblank
    lda #0
    sta PPUMASK
    jsr reply
    jmp refresh
@suggest:
    jsr recall
    jmp update
@erase:
    lda edge
    and #64
    beq @append
    lda len
    beq update
    dec len
    lda #2
    jsr audio_trigger
    jmp update
@append:
    lda edge
    and #128
    beq @arrow
    ldy len
    cpy #26
    bcs update
    ldx cur
    lda keys,x
    sta draft,y
    inc len
    lda #1
    jsr audio_trigger
    jmp update
@arrow:
    ldx cur
    lda edge
    and #1
    beq :+
    inx
:
    lda edge
    and #2
    beq :+
    dex
:
    txa
    ldx edge
    cpx #4
    bne :+
    clc
    adc #10
:
    cpx #8
    bne :+
    sec
    sbc #10
:
    cmp #128
    bcc :+
    clc
    adc #40
:
    cmp #40
    bcc :+
    sbc #40
:
    sta cur
update:
    lda #1
    sta redraw
    jmp loop
refresh:
    jsr line
    jsr vblank
    jsr finish_frame
    jmp loop

pointer:
    ldx #0
    lda cur
@r:
    cmp #10
    bcc @c
    sbc #10
    inx
    bne @r
@c:
    asl
    asl
    asl
    asl
    clc
    adc #40
    sta $021f
    txa
    asl
    asl
    asl
    asl
    clc
    adc #63
    sta $021c
    lda #36
    sta $021d
    lda #1
    sta $021e
    rts
line:
    at $20a2
    ldx #0
@letter:
    lda #' '
    cpx len
    bcc @char
    bne @put
    ldy answer
    bne @put
    lda #'_'
    bne @put
@char:
    lda draft,x
@put:
    sta DATA
    inx
    cpx #27
    bne @letter
    rts
wipe:
    at $20e0
    lda #0
    ldx #0
@l:
    sta DATA
    inx
    bne @l
    at $22e0
    lda #0
    ldx #160
@f:
    sta DATA
    dex
    bne @f
    rts
editor:
    jsr wipe
    ldx #0
    ldy #0
@row:
    lda #$21
    sta ADDR
    lda rows,y
    sta ADDR
    lda #10
    sta count
@key:
    lda cap,x
    sta DATA
    lda #0
    sta DATA
    inx
    dec count
    bne @key
    iny
    cpy #4
    bne @row
    label_at $22e2,how
    label_at $2322,hint
    label_at $2342,send
    jmp pointer
reply:
    jsr wipe
    lda #255
    sta $021c
    lda speaker
    bne :+
    label_at $2102,from
    jmp @identity_done
:
    label_at $2102,mara
@identity_done:
    lda answer
    cmp #1
    bne :+
    jmp @math
:
    cmp #2
    bne :+
    jmp @hello
:
    cmp #3
    bne :+
    jmp @cat
:
    cmp #4
    bne :+
    jmp @why
:
    cmp #6
    bne :+
    label_at $2142,clarify
    label_at $2182,try
    jmp @footer
:
    cmp #7
    bne :+
    label_at $2142,big
    label_at $2182,example
    jmp @footer
:
    cmp #8
    bne :+
    label_at $2142,noted1
    label_at $2182,noted2
    jmp @footer
:
    cmp #9
    bne :+
    jmp @show_note
:
    cmp #10
    bne :+
    label_at $2142,shared1
    label_at $2182,shared2
    jmp @footer
:
    cmp #11
    bne :+
    jmp @divmod
:
    cmp #12
    bne :+
    label_at $2142,below1
    label_at $2182,below2
    jmp @footer
:
    cmp #13
    bne :+
    label_at $2142,step_pre
    lda live_step
    clc
    adc #'0'
    sta DATA
    label_at $2148,step_suf
    label_at $2182,step_sub
    jmp @footer
:
    cmp #14
    bne :+
    label_at $2142,stop1
    label_at $2182,stop2
    jmp @footer
:
    cmp #15
    bne :+
    label_at $2142,chk1
    label_at $2182,chk2
    jmp @footer
:
    cmp #16
    bne :+
    label_at $2112,tag_card
    label_at $2142,cnib1
    label_at $2182,cnib2
    jmp @footer
:
    cmp #17
    bne :+
    label_at $2112,tag_card
    label_at $2142,cmara1
    label_at $2182,cmara2
    jmp @footer
:
    cmp #18
    bne :+
    label_at $2112,tag_card
    label_at $2142,ccat1
    label_at $2182,ccat2
    jmp @footer
:
    cmp #19
    bne :+
    label_at $2112,tag_card
    label_at $2142,cnone1
    label_at $2182,cnone2
    jmp @footer
:
    cmp #20
    bne :+
    label_at $2112,calc
    label_at $2142,chelp1
    label_at $2182,chelp2
    jmp @footer
:
    cmp #21
    bne :+
    jmp @show_diag
:
    label_at $2142,unknown
    label_at $2182,try
    jmp @footer
@show_diag:
    label_at $2112,tag_diag
    label_at $2142,diag_pre
    ldx diag_class
    lda diag_lo,x
    sta ptr
    lda diag_hi,x
    sta ptr+1
    jsr print
    lda diag_ok
    cmp #$01
    bne @diag_err
    label_at $2182,diag_ok_txt
    jmp @footer
@diag_err:
    label_at $2182,diag_err_txt
    jmp @footer
@show_note:
    lda note_len
    bne @has_note
    label_at $2142,nonote
    jmp @footer
@has_note:
    at $2142
    ldx #0
@np:
    lda note_buf,x
    sta DATA
    inx
    cpx note_len
    bne @np
    label_at $2182,noted2
    jmp @footer
@divmod:
    label_at $2112,calc
    lda speaker
    beq :+
    label_at $2142,sum1
    jmp @dm_val
:
    label_at $2142,sum2
@dm_val:
    jsr decimal
    lda #' '
    sta DATA
    lda #'R'
    sta DATA
    lda rem_val
    clc
    adc #'0'
    sta DATA
    lda #46
    sta DATA
    label_at $2182,small
    jmp @footer
@math:
    label_at $2112,calc
    lda speaker
    beq :+
    label_at $2142,sum1
    jmp @total
:
    label_at $2142,sum2
@total:
    jsr decimal
    lda #46
    sta DATA
    lda result
    cmp #128
    bcc :+
    label_at $2182,small
    jmp @footer
:
    label_at $2182,twice
    jmp @footer
@hello:
    lda speaker
    beq :+
    label_at $2142,warm
    label_at $2182,invite
    jmp @footer
:
    label_at $2142,greet
    label_at $2182,offer
    jmp @footer
@cat:
    lda #1
    sta topic
    lda speaker
    beq :+
    label_at $2142,mcat1
    label_at $2182,mcat2
    jmp @footer
:
    label_at $2142,cat1
    label_at $2182,cat2
    jmp @footer
@why:
    lda topic
    bne :+
    label_at $2142,which
    jmp @footer
:
    lda speaker
    beq :+
    label_at $2142,mwhy1
    label_at $2182,mwhy2
    jmp @footer
:
    label_at $2142,why1
    label_at $2182,why2
@footer:
    lda answer
    cmp #1
    bne :+
    lda result
    bmi @new_button
    label_at $22e2,double
    jmp @buttons
:
    cmp #3
    bne :+
    label_at $22e2,follow
    jmp @buttons
:
@new_button:
    label_at $22e2,fresh
@buttons:
    label_at $2322,back
    label_at $2342,send
    rts
recall:
    ldx preset
    lda lows,x
    sta ptr
    lda highs,x
    sta ptr+1
    inc preset
    lda preset
    cmp #5
    bcc :+
    lda #0
    sta preset
:
    ldy #0
@copy:
    lda (ptr),y
    beq @done
    sta draft,y
    iny
    bne @copy
@done:
    sty len
    rts
decide:
    ldx #4
@next:
    lda lows,x
    sta ptr
    lda highs,x
    sta ptr+1
    ldy #0
@cmp:
    lda (ptr),y
    cpy len
    beq @end
    cmp draft,y
    bne @miss
    iny
    bne @cmp
@end:
    cmp #0
    beq @match
@miss:
    dex
    bpl @next
    jmp check_extra
@match:
    lda kind,x
    sta answer
    cmp #1
    bne @done
    cpx #2
    beq @double
    lda #6
    sta lhs
    lda #9
    sta rhs
    jmp multiply
@double:
    lda valid
    beq missing
    lda result
    asl
    bcs overflow
    jmp commit
@done:
    rts
overflow:
    lda #7
    sta answer
    rts
missing:
    lda #6
    sta answer
    rts
unsupported:
    lda #5
    sta answer
    rts
number:
    ldx #0
    stx val
@digit:
    cpy len
    beq @done
    lda draft,y
    cmp #'0'
    bcc @done
    cmp #'9'+1
    bcs @done
    cpx #2
    bcs @done
    sec
    sbc #'0'
    sta place
    lda val
    asl
    sta column
    asl
    asl
    adc column
    adc place
    sta val
    iny
    inx
    bne @digit
@done:
    lda val
    cpx #1
    rts
parse:
    ldy #0
    jsr number
    bcc unsupported
    sta lhs
    cpy len
    beq unsupported
    ; Check "<lhs> MINUS <rhs>"
    lda draft,y
    cmp #' '
    bne @compact
    ldx #0
@mc:
    cpy len
    beq @bad
    lda draft,y
    cmp cmd_minus,x
    bne @bad
    iny
    inx
    cpx #7
    bne @mc
    jsr number
    bcc @bad
    cpy len
    bne @bad
    sta rhs
    lda lhs
    cmp rhs
    bcc @underflow
    sec
    sbc rhs
    jmp commit
@underflow:
    lda #12
    sta answer
    rts
@bad:
    jmp unsupported
@compact:
    lda draft,y
    sta op
    iny
    jsr number
    bcc @bad
    cpy len
    bne @bad
    sta rhs
    lda op
    cmp #'X'
    beq multiply
    cmp #'+'
    bne @bad
    clc
    lda lhs
    adc rhs
    jmp commit
multiply:
    lda #0
    ldx rhs
    beq commit
@more:
    clc
    adc lhs
    bcc :+
    jmp overflow
:
    dex
    bne @more
commit:
    sta result
    lda #1
    sta answer
    sta valid
    rts
decimal:
    lda result
    ldx #'0'
@h:
    cmp #100
    bcc @tens
    sbc #100
    inx
    bne @h
@tens:
    cpx #'0'
    beq :+
    stx DATA
:
    stx place
    ldx #'0'
@t:
    cmp #10
    bcc @ones
    sbc #10
    inx
    bne @t
@ones:
    ldy place
    cpy #'0'
    bne @put
    cpx #'0'
    beq :+
@put:
    stx DATA
:
    clc
    adc #'0'
    sta DATA
    rts
check_extra:
    ; Check "NOTE <text>" (len >= 6)
    lda len
    cmp #6
    bcc @chk_mynote
    ldx #0
@nc:
    lda draft,x
    cmp cmd_note,x
    bne @chk_mynote
    inx
    cpx #5
    bne @nc
    ldy #0
    ldx #5
@ncp:
    cpx len
    beq @ndn
    lda draft,x
    sta note_buf,y
    inx
    iny
    bne @ncp
@ndn:
    sty note_len
    lda #8
    sta answer
    rts
@chk_mynote:
    lda len
    cmp #7
    bne @chk_share
    ldx #0
@mn:
    lda draft,x
    cmp cmd_mynote,x
    bne @chk_share
    inx
    cpx #7
    bne @mn
    lda #9
    sta answer
    rts
@chk_share:
    lda len
    cmp #10
    bne @chk_half
    ldx #0
@sh:
    lda draft,x
    cmp cmd_share,x
    bne @chk_half
    inx
    cpx #10
    bne @sh
    lda note_len
    bne @do_share
    lda #9
    sta answer
    rts
@do_share:
    ldx #0
@scp:
    lda note_buf,x
    sta note_other,x
    inx
    cpx note_len
    bne @scp
    lda note_len
    sta note_other_len
    lda #10
    sta answer
    rts
@chk_half:
    lda len
    cmp #13
    bne @chk_check
    ldx #0
@hf:
    lda draft,x
    cmp cmd_half7,x
    bne @chk_check
    inx
    cpx #13
    bne @hf
    lda #3
    sta result
    lda #1
    sta rem_val
    sta valid
    lda #11
    sta answer
    rts
@chk_check:
    lda len
    cmp #7
    bcc @chk_card
    ldx #0
@ck:
    lda draft,x
    cmp cmd_check,x
    bne @chk_card
    inx
    cpx #6
    bne @ck
    lda #1
    sta live_step
    lda #10
    sta live_cnt
    lda #13
    sta answer
    rts
@chk_card:
    lda len
    cmp #6
    bcc @chk_calc
    ldx #0
@cd:
    lda draft,x
    cmp cmd_card,x
    bne @chk_calc
    inx
    cpx #5
    bne @cd
    ; Match CARD NIB (8), CARD MARA (9), CARD CAT (8), else unknown card (19).
    lda len
    cmp #8
    bne @cd_mara
    lda draft+5
    cmp #'N'
    bne @cd_cat
    lda draft+6
    cmp #'I'
    bne @cd_miss
    lda draft+7
    cmp #'B'
    bne @cd_miss
    lda #16
    sta answer
    rts
@cd_cat:
    cmp #'C'
    bne @cd_miss
    lda draft+6
    cmp #'A'
    bne @cd_miss
    lda draft+7
    cmp #'T'
    bne @cd_miss
    lda #18
    sta answer
    rts
@cd_mara:
    cmp #9
    bne @cd_miss
    lda draft+5
    cmp #'M'
    bne @cd_miss
    lda draft+6
    cmp #'A'
    bne @cd_miss
    lda draft+7
    cmp #'R'
    bne @cd_miss
    lda draft+8
    cmp #'A'
    bne @cd_miss
    lda #17
    sta answer
    rts
@cd_miss:
    lda #19
    sta answer
    rts
@chk_calc:
    lda len
    cmp #4
    bne @chk_diag
    ldx #0
@cl:
    lda draft,x
    cmp cmd_calc,x
    bne @chk_diag
    inx
    cpx #4
    bne @cl
    lda #20
    sta answer
    rts
@chk_diag:
    lda len
    cmp #6
    bcc @go_parse
    ldx #0
@dg:
    lda draft,x
    cmp cmd_diag,x
    bne @go_parse
    inx
    cpx #5
    bne @dg
    jsr saga_intent_classify
    lda #21
    sta answer
    rts
@go_parse:
    jmp parse
.include "examples/saga_chat/contacts.inc"
.include "examples/saga_chat/audio.inc"
.include "examples/saga_chat/intent_diag.inc"
audio_for_reply:
    lda answer
    cmp #1
    beq @ar_calc
    cmp #11
    beq @ar_calc
    cmp #21
    beq @ar_calc
    cmp #5
    beq @ar_ref
    cmp #6
    beq @ar_ref
    cmp #7
    beq @ar_ref
    cmp #12
    beq @ar_ref
    cmp #19
    beq @ar_ref
    lda speaker
    bne @ar_mara
    lda #4
    jmp audio_trigger
@ar_mara:
    lda #5
    jmp audio_trigger
@ar_calc:
    lda #6
    jmp audio_trigger
@ar_ref:
    lda #7
    jmp audio_trigger
rows: .byte 6,70,134,198
keys: .byte "QWERTYUIOPASDFGHJKL ZXCVBNM?+!1234567890"
title: .byte "SAGA CHAT    ",$12,0
you: .byte "YOU",0
from: .byte "NIB",0
how: .byte "A TYPE  B ERASE  _ SPACE",0
hint: .byte "START  SEND OR TRY",0
send: .byte "SELECT SWITCH CHAT",0
back: .byte "B  EDIT LAST MESSAGE",0
calc: .byte "[CALC]",0
twice: .byte "WANT ME TO DOUBLE IT?",0
greet: .byte "HI! I'M NIB.",0
offer: .byte "TRY A SUM OR A CAT FACT.",0
cat1: .byte "A CAT'S WHISKERS HELP IT",0
cat2: .byte "FEEL WHAT'S CLOSE BY.",0
why1: .byte "THEY PICK UP TINY SHIFTS",0
why2: .byte "IN THE AIR AROUND THEM.",0
unknown: .byte "I CAN'T ANSWER THAT YET.",0
try: .byte "TRY 6X9 OR 12+7.",0
noted1: .byte "NOTED PRIVATELY.",0
noted2: .byte "ASK MY NOTE ANYTIME.",0
nonote: .byte "NO NOTE SAVED YET.",0
shared1: .byte "SHARED NOTE SNAPSHOT.",0
shared2: .byte "LATER EDITS STAY PRIVATE.",0
below1: .byte "THAT'S BELOW ZERO.",0
below2: .byte "TRY A LARGER FIRST NUM.",0
step_pre: .byte "STEP ",0
step_suf: .byte "/4  B TO STOP",0
step_sub: .byte "CHECKING DRAFT...",0
stop1: .byte "STOPPED. DRAFT KEPT.",0
stop2: .byte "PRESS B TO EDIT AGAIN.",0
chk1: .byte "CHECKED: DRAFT READY.",0
chk2: .byte "4/4 STEPS VERIFIED.",0
tag_card: .byte "[CARD]",0
cnib1: .byte "NIB: GENERAL ASSISTANT.",0
cnib2: .byte "6502 TOOLS AND NOTES.",0
cmara1: .byte "MARA: HARBOR SCRIBE.",0
cmara2: .byte "KEEPS OWN PRIVATE NOTES.",0
ccat1: .byte "CAT: WHISKERS SENSE AIR",0
ccat2: .byte "SHIFTS IN THE DARK.",0
cnone1: .byte "NO CARD FOR THAT TOPIC.",0
cnone2: .byte "TRY CARD NIB, MARA, CAT.",0
chelp1: .byte "USE A+B, AXB, A MINUS B,",0
chelp2: .byte "HALF OF SEVEN, DOUBLE.",0
cmd_note: .byte "NOTE "
cmd_mynote: .byte "MY NOTE"
cmd_share: .byte "SHARE NOTE"
cmd_half7: .byte "HALF OF SEVEN"
cmd_minus: .byte " MINUS "
cmd_check: .byte "CHECK "
cmd_card: .byte "CARD "
cmd_calc: .byte "CALC"
cmd_diag: .byte "DIAG "
tag_diag: .byte "[DIAG]",0
diag_pre: .byte "INTENT: ",0
diag_ok_txt: .byte "INT8 330B CRC OK",0
diag_err_txt: .byte "WEIGHT CRC ERR",0
dc0: .byte "NO CALL",0
dc1: .byte "CALC",0
dc2: .byte "DOUBLE",0
dc3: .byte "CARD",0
dc4: .byte "NOTE",0
diag_lo: .lobytes dc0,dc1,dc2,dc3,dc4
diag_hi: .hibytes dc0,dc1,dc2,dc3,dc4
p0: .byte "HELLO",0
p1: .byte "SIX TIMES NINE",0
p2: .byte "DOUBLE THAT",0
p3: .byte "TELL ME A CAT FACT",0
p4: .byte "WHY?",0
lows: .lobytes p0,p1,p2,p3,p4
highs: .hibytes p0,p1,p2,p3,p4
kind: .byte 2,1,1,3,4
nib: .byte 185,0,0,211,185,1,0,219,193,4,0,211,193,5,0,219,201,14,0,211,201,15,0,219
colors: .byte $01,$0f,$27,$38, $01,$0c,$21,$31, $01,$11,$21,$30, $01,$0f,$22,$2c
.byte $01,$0f,$27,$38,$01,$16,$28,$38,$01,$16,$2c,$30
attrs: .byte $00,$00,$00,$00,$00,$00,$00,$00
.byte $af,$af,$af,$af,$af,$af,$af,$af
.byte $aa,$aa,$aa,$aa,$aa,$aa,$aa,$aa
.byte $aa,$aa,$aa,$aa,$aa,$aa,$aa,$aa
.byte $55,$55,$55,$55,$55,$55,$55,$55
.byte $05,$05,$05,$05,$05,$05,$05,$05
.byte $ff,$ff,$ff,$ff,$ff,$ff,$ff,$ff
.byte $00,$00,$00,$00,$00,$00,$00,$00
sky: .incbin "tables/saga_sky.map"
atlas: .incbin "tables/saga_sky.chr"
.include "src/ui/companion_chr.inc"
cp_tile "........","..3.....","..33....","..333...","..33....","..3.....","........","........"
.res 176,0
