; Model-off chat interface study. The active conversation owns $10..$1F
; and 26 draft bytes. Select swaps both blocks with the inactive record.
; Rendering uses polled vblank. Full panel changes blank the display.
.include "src/native_screen.inc"
topic=$1e
redraw=$22
speaker=$21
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
    and #$40
    bne @back
    lda edge
    and #$80
    bne :+
    jmp loop
:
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
    label_at $2142,unknown
    label_at $2182,try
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
    jmp parse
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
    lda draft,y
    sta op
    iny
    jsr number
    bcc unsupported
    cpy len
    bne unsupported
    sta rhs
    lda op
    cmp #'X'
    beq multiply
    cmp #'+'
    bne unsupported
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
    bcs overflow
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
.include "examples/saga_chat/contacts.inc"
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
