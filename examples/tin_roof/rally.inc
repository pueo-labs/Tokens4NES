.include "src/native_screen.inc"
roof_low_launch=$8000
roof_low_wind=$8003
roof_high_launch=$8006
roof_high_wind=$8009

mode=$10
player=$11
cover=$12
launch=$13
wind=$14
land=$15
aim=$16
guard=$17
age=$18
round_no=$19
home=$1A
away=$1B
saved=$1C
notice=$1D
rules=$1E
frames=$1F
swing=$20
best=$21
action=$22
total=$23
i=$24
return_kind=$29
return_age=$2A
return_from=$2B
return_to=$2C

game_boot:
    at $3F00
    ldx #0
@pal:
    lda colors,x
    sta DATA
    inx
    cpx #32
    bne @pal
    ; Original shuttle and four compact athletic silhouettes.
    at $1000
    ldx #0
@chr:
    lda actors,x
    sta DATA
    inx
    cpx #(actors_end-actors)
    bne @chr
    lda #<roof_chr
    sta ptr
    lda #>roof_chr
    sta ptr+1
    ldx #0
@art:
    lda roof_ids,x
    lsr
    lsr
    lsr
    lsr
    sta ADDR
    lda roof_ids,x
    asl
    asl
    asl
    asl
    sta ADDR
    ldy #0
@block:
    lda (ptr),y
    sta DATA
    iny
    cpy #16
    bne @block
    lda ptr
    clc
    adc #16
    sta ptr
    bcc :+
    inc ptr+1
:
    inx
    cpx #roof_tile_count
    bne @art
    jsr draw_title
@loop:
    jsr vblank
    jsr read_pad
    inc frames
    lda mode
    beq @title
    cmp #2
    beq @over
    jsr tick
    jmp @render
@title:
    lda edge
    and #$20
    beq :+
    jsr cycle_rules
    nop
    nop
    nop
    jsr draw_title
:
    lda edge
    and #$90
    beq @render
    jsr new_match
    jmp @render
@over:
    lda edge
    and #$40
    beq :+
    lda #0
    sta mode
    jsr draw_title
    jmp @render
:
    lda edge
    and #$10
    beq @render
    jsr new_match
@render:
    jsr finish_frame
    lda mode
    cmp #1
    bne @loop
    jsr sprites
    jmp @loop

draw_title:
    jsr clear_screen
    jsr paint_roof
    label_at $2046,title
    label_at $2085,subtitle
    label_at $22A3,intro1
    label_at $22C3,intro2
    label_at $22E3,intro3
    label_at $2303,intro4
    label_at $2344,start_text
    label_at $2364,partner_text
    lda rules
    bne @not_learn
    label_at $2370,learn_name
    rts
@not_learn:
    jmp draw_other_partner
    .res 19, $EA

new_match:
    lda #0
    sta home
    sta away
    sta round_no
    sta return_kind
    sta saved
    sta notice
    sta swing
    lda #1
    sta mode
    sta player
    sta aim
    jsr draw_court
    jmp serve

draw_court:
    jsr clear_screen
    label_at $2043,title
    label_at $2083,score_text
    label_at $20C3,aim_text
    label_at $22C3,help_text
    label_at $2303,cue_text
paint_roof:
    lda #<roof_picture
    sta ptr
    lda #>roof_picture
    sta ptr+1
    ldx #0
@paint_row:
    lda row_hi,x
    sta ADDR
    lda row_lo,x
    sta ADDR
    ldy #0
@tiles:
    lda (ptr),y
    sta DATA
    iny
    cpy #28
    bne @tiles
    lda ptr
    clc
    adc #28
    sta ptr
    bcc :+
    inc ptr+1
:
    inx
    cpx #13
    bne @paint_row
    at $23C0
    ldx #0
@attrs:
    lda roof_attrs,x
    sta DATA
    inx
    cpx #64
    bne @attrs
    rts

serve:
    inc round_no
    ldx round_no
    cpx #9
    bcc :+
    ldx #0
    stx round_no
:
    lda starts,x
    sta launch
    lda winds,x
    sta wind
    lda guards,x
    sta guard
    lda launch
    clc
    adc wind
    tax
    lda clamped,x
    sta land
    lda #0
    sta age
    sta swing
    lda rules
    beq @learn
    jmp non_learned_cover
    nop
    nop
@learn:
    ; Two learned ordinal boundaries predict the landing lane from the
    ; launch lane and the visible pennant. Tables contain feature terms.
    lda #0
    sta cover
    ldx launch
    ldy wind
    lda roof_low_launch,x
    clc
    adc roof_low_wind,y
    bmi :+
    inc cover
:
    lda roof_high_launch,x
    clc
    adc roof_high_wind,y
    bmi :+
    inc cover
:
    rts

tick:
    lda edge
    and #2
    beq :+
    lda player
    beq :+
    dec player
:
    lda edge
    and #1
    beq :+
    lda player
    cmp #2
    bcs :+
    inc player
:
    lda edge
    and #8
    beq :+
    inc aim
    lda aim
    cmp #3
    bcc :+
    lda #0
    sta aim
:
    lda return_kind
    beq @incoming
    inc return_age
    lda return_age
    cmp #52
    bcs @at_net
    jmp paint
@at_net:
    lda return_kind
    cmp #1
    bne @new_bird
    lda #0
    sta return_kind
    inc home
    lda #1
    sta notice
    jmp point
@new_bird:
    lda #0
    sta return_kind
    jsr serve
    jmp paint
@incoming:
    lda frames
    and #1
    bne :+
    inc age
:
    lda edge
    and #$80
    beq @flight
    lda age
    cmp #44
    bcc @early
    cmp #70
    bcs @flight
    lda player
    cmp land
    bne @miss
    lda #1
    sta swing
    lda aim
    cmp guard
    beq @block
    lda #1
    sta return_kind
    sta notice
    jmp @send_back
@early:
    lda #2
    sta notice
    jsr chime
    jmp @flight
@miss:
    lda #3
    sta notice
    jsr chime
    jmp @flight
@block:
    lda #4
    sta notice
    lda #0
    sta saved
    lda #2
    sta return_kind
    jmp @send_back
@flight:
    lda age
    cmp #72
    bcc paint
    lda cover
    cmp land
    bne @lost
    lda saved
    bne @lost
    inc saved
    lda #5
    sta notice
    lda #3
    sta return_kind
@send_back:
    lda #0
    sta return_age
    ldx land
    lda positions,x
    sta return_from
    ldx aim
    lda positions,x
    sta return_to
    jsr chime
    jmp paint
@lost:
    inc away
    lda #6
    sta notice
point:
    lda home
    cmp #5
    bne :+
    jmp game_over
:
    lda away
    cmp #5
    bne :+
    jmp game_over
:
    lda #0
    sta saved
    jsr chime
    jsr serve
paint:
    at $2088
    lda home
    ora #'0'
    sta DATA
    at $2094
    lda away
    ora #'0'
    sta DATA
    at $20C8
    lda aim
    clc
    adc #'1'
    sta DATA
    at $20D1
    lda guard
    clc
    adc #'1'
    sta DATA
    at $20D9
    ldx wind
    lda arrows,x
    sta DATA
    at $2308
    ldx notice
    lda note_lo,x
    sta ptr
    lda note_hi,x
    sta ptr+1
    jsr print
    rts

; Sprite positions are plain RAM. The main loop builds them after the OAM DMA
; and scroll writes, so the return path loop never delays those past vblank.
sprites:
    ; Shuttle descends diagonally toward the marked receiving lane.
    lda return_kind
    beq @in_path
    lda return_from
    ldx return_age
@return_x:
    cmp return_to
    beq @returned
    bcc @right
    sec
    sbc #1
    jmp @next
@right:
    clc
    adc #1
@next:
    dex
    bpl @return_x
@returned:
    sta $0203
    lda #138
    sec
    sbc return_age
    jmp @set_y
@in_path:
    ldx launch
    lda positions,x
    sta $0203
    ldx land
    lda positions,x
    cmp $0203
    beq @ball
    lda age
    lsr
    cmp #29
    bcc :+
    lda #29
:
    asl
    sta i
    lda positions,x
    cmp $0203
    bcc @to_left
    lda $0203
    clc
    adc i
    jmp @set_x
@to_left:
    lda $0203
    sec
    sbc i
@set_x:
    sta $0203
@ball:
    lda age
    clc
    adc #72
@set_y:
    sta $0200
    lda #0
    sta $0201
    sta $0202
    ldx player
    lda positions,x
    sec
    sbc #6
    sta actor_x
    lda #125
    sta actor_y
    lda #1
    sta actor_tile
    sta actor_color
    ldx #4
    jsr actor
    ldx cover
    lda positions,x
    clc
    adc #8
    sta actor_x
    lda #139
    sta actor_y
    lda #5
    sta actor_tile
    lda #2
    sta actor_color
    ldx #20
    jsr actor
    ldx guard
    lda positions,x
    sec
    sbc #6
    sta actor_x
    lda #80
    sta actor_y
    lda #9
    sta actor_tile
    lda #3
    sta actor_color
    ldx #36
    jmp actor

actor_x=$25
actor_y=$26
actor_tile=$27
actor_color=$28
actor:
    ldy #0
@part:
    lda actor_y
    clc
    adc offsets_y,y
    sta $0200,x
    lda actor_tile
    sta $0201,x
    inc actor_tile
    lda actor_color
    sta $0202,x
    lda actor_x
    clc
    adc offsets_x,y
    sta $0203,x
    inx
    inx
    inx
    inx
    iny
    cpy #4
    bne @part
    rts

game_over:
    lda #2
    sta mode
    jsr chime
    jsr clear_screen
    lda #$FF
    ldx #0
@hide:
    sta $0200,x
    inx
    bne @hide
    lda home
    cmp #5
    bne @loss
    label_at $2166,won_text
    jmp @again
@loss:
    label_at $2166,lost_text
@again:
    label_at $21A6,score_text
    at $21AB
    lda home
    ora #'0'
    sta DATA
    at $21B7
    lda away
    ora #'0'
    sta DATA
    label_at $2206,again_text
    label_at $2246,title_text
    rts
chime:
    lda #1
    sta $4015
    lda #$99
    sta $4000
    ldx notice
    lda tones,x
    sta $4002
    lda #$08
    sta $4003
    rts

positions: .byte 66,124,182
starts: .byte 1,0,2,1,0,2,0,1,2
winds: .byte 1,2,0,0,1,1,0,2,2
guards: .byte 1,2,0,2,1,0,2,1,0
clamped: .byte 0,0,1,2,2
arrows: .byte "<=>"
skyline: .byte $84,$85,$84,$85
tones: .byte 100,94,142,170,145,126,205
learn_name: .asciiz "LEARNED"
rule_name: .asciiz "RULES"
title: .asciiz "TIN ROOF RALLY"
subtitle: .asciiz "DOUBLES AT SUNSET"
intro1: .asciiz "LEFT RIGHT   MEET THE BIRD"
intro2: .asciiz "UP   AIM AT AN OPEN LANE"
intro3: .asciiz "A    SWING NEAR YOUR FEET"
intro4: .asciiz "PAL SAVES ONCE. FIRST TO 5"
start_text: .asciiz "START  PLAY"
partner_text: .asciiz "SELECT  PAL:"
score_text: .asciiz "HOME:0       CPU:0"
aim_text: .asciiz "AIM: 2   CPU: 1  WIND:  "
help_text: .asciiz "MOVE L/R   UP AIM   A HIT"
cue_text: .asciiz "CALL:"
won_text: .asciiz "ROOF CHAMPIONS!"
lost_text: .asciiz "VISITORS WIN"
again_text: .asciiz "START  PLAY AGAIN"
title_text: .asciiz "B      CHANGE PARTNER"
n0:.asciiz "WATCH THE PENNANT "
n1:.asciiz "CLEAN WINNER      "
n2:.asciiz "TOO EARLY         "
n3:.asciiz "MOVE TO THE BIRD  "
n4:.asciiz "BLOCKED! NEW BIRD "
n5:.asciiz "PAL SAVES!        "
n6:.asciiz "MISSED IT         "
note_lo:.byte <n0,<n1,<n2,<n3,<n4,<n5,<n6
note_hi:.byte >n0,>n1,>n2,>n3,>n4,>n5,>n6
colors:.byte $0F,$02,$2C,$30,$0F,$02,$16,$28,$0F,$0C,$1C,$39,$0F,$06,$16,$28
.byte $0F,$28,$30,$38,$0F,$06,$16,$36,$0F,$09,$29,$39,$0F,$02,$22,$32
row_lo:
.repeat 13,R
.byte <($20E2+32*R)
.endrepeat
row_hi:
.repeat 13,R
.byte >($20E2+32*R)
.endrepeat
.include "examples/tin_roof/skyline.inc"

offsets_x:.byte 0,8,0,8
offsets_y:.byte 0,0,8,8
.include "examples/tin_roof/actors.inc"

cycle_rules:
    inc rules
    lda rules
    cmp #3
    bcc :+
    lda #0
    sta rules
:
    rts

draw_other_partner:
    cmp #1
    beq @rule_lbl
    label_at $2370,imperfect_name
    rts
@rule_lbl:
    label_at $2370,rule_name
    rts

non_learned_cover:
    cmp #1
    bne @imp
    lda launch
    sta cover
    rts
@imp:
    ; Deliberately imperfect arm (rules == 2, #86): runs the learned ordinal
    ; boundaries, then misses opposite-edge wind extremes (0,2) and (2,0)
    ; by 1 lane (7/9 optimal).
    lda #0
    sta cover
    ldx launch
    ldy wind
    lda roof_low_launch,x
    clc
    adc roof_low_wind,y
    bmi :+
    inc cover
:
    lda roof_high_launch,x
    clc
    adc roof_high_wind,y
    bmi :+
    inc cover
:
    lda launch
    bne @chk_hi
    lda wind
    cmp #2
    bne @done
    lda #0
    sta cover
    rts
@chk_hi:
    cmp #2
    bne @done
    lda wind
    bne @done
    lda #2
    sta cover
@done:
    rts

imperfect_name: .asciiz "IMPERFECT"
