; Harbor Signal speaks a game call and records dispatched phones on its tape.
.include "src/native_screen.inc"

speech_length=$40
speech_pos=$41
speech_phase=$42
speech_tmp=$43
speech_ptr=$44
mode=$46                    ; Ready, sending, delivered, cut, tape full.
count=$47
call_id=$48
source=$49
event=$4B
hold=$4C
speech_text=$0380
speech_model=$8000
tape=$0500

game_boot:
    jsr clear_screen
    at $3F00
    ldx #0
@colors:
    lda colors,x
    sta DATA
    inx
    cpx #8
    bne @colors
    jsr draw_harbor
    label_at $2067,title
    label_at $21C5,output
    label_at $2245,tape_label
    label_at $22C5,control_a
    label_at $22E5,control_b
    jsr ready
@frame:
    jsr vblank
    jsr read_pad
    lda edge
    and #$20
    beq @send
    lda call_id
    eor #1
    sta call_id
    jsr ready
    jmp @render
@send:
    lda edge
    and #$90
    beq @cut
    jsr start
@cut:
    lda mode
    cmp #1
    bne @render
    lda edge
    and #$40
    beq @work
    lda #3
    sta mode
    jsr stop_audio
    jsr draw_status
@work:
    lda mode
    cmp #1
    bne @render
    jsr transmit
@render:
    jsr finish_frame
    jmp @frame

ready:
    jsr stop_audio
    lda #0
    sta mode
    sta count
    sta event
    ldx call_id
    at $2205
    lda name_lo,x
    sta ptr
    lda name_hi,x
    sta ptr+1
    jsr print
    jsr draw_event
    jmp draw_status

start:
    jsr stop_audio
    ldx call_id
    lda calls_lo,x
    sta source
    lda calls_hi,x
    sta source+1
    lda #0
    sta count
    sta speech_length
    sta speech_pos
    sta speech_phase
    lda #1
    sta mode
    jmp draw_status

transmit:
    lda hold
    beq @next
    dec hold
    rts
@next:
    jsr speech_next
    bcc @symbol
    ; Source is a chain of explicit byte lengths and complete-word chunks.
    ; Consecutive punctuation is significant and can be sent as its own chunk.
    ldy #0
    lda (source),y
    beq @complete
    sta speech_length
    tax
    iny
    lda #0
    sta speech_pos
    sta speech_phase
@copy:
    lda (source),y
    sta speech_text-1,y
    iny
    dex
    bne @copy
    tya
    bne :+
    inc source+1             ; A 255-byte payload and its length use one page.
:
    clc
    adc source
    sta source
    bcc @next
    inc source+1
    jmp @next
@symbol:
    sta event
    ldx count
    cpx #$FF
    beq @full
    sta tape,x
    inc count
    jsr draw_event
    ldx event
    bne play_phone
    jsr stop_audio
    lda #3
    sta hold
    rts
@complete:
    lda #2
    bne @stop
@full:
    lda #4
@stop:
    sta mode
    jsr stop_audio
    jmp draw_status

stop_audio:
    lda #0
    sta $4015
    sta hold
    rts

play_phone:
    speech_apu_player hold

draw_event:
    at $21D5
    lda event
    jsr hex_byte
    at $2255
    lda count
hex_byte:
    pha
    lsr
    lsr
    lsr
    lsr
    tax
    lda digits,x
    sta DATA
    pla
    and #15
    tax
    lda digits,x
    sta DATA
    rts

draw_harbor:
    at $0800
    lda #<harbor_tiles
    sta ptr
    lda #>harbor_tiles
    sta ptr+1
    ldx #>(harbor_tiles_end-harbor_tiles)
    ldy #0
@page:
    lda (ptr),y
    sta DATA
    iny
    bne @page
    inc ptr+1
    dex
    bne @page
@tail:
    cpy #<(harbor_tiles_end-harbor_tiles)
    beq @map
    lda (ptr),y
    sta DATA
    iny
    bne @tail
@map:
    at $2104
    ldx #0
@row:
    ldy #24
@tile:
    lda harbor_rows,x
    sta DATA
    inx
    dey
    bne @tile
    lda #0
    ldy #8
@gutter:
    sta DATA
    dey
    bne @gutter
    cpx #(24*6)
    bne @row
    at $23D1
    lda #$55
    ldx #6
@upper:
    sta DATA
    dex
    bne @upper
    at $23D9
    lda #$05
    ldx #6
@lower:
    sta DATA
    dex
    bne @lower
    rts

draw_status:
    at $2134
    ldx #0
    ldy mode
    cpy #2
    beq @lit
@dark:
    lda beacon_dark,x
    sta DATA
    inx
    cpx #4
    bne @dark
    beq @caption
@lit:
    lda beacon_lit,x
    sta DATA
    inx
    cpx #4
    bne @lit
@caption:
    at $2285
    lda caption_lo,y
    sta ptr
    lda caption_hi,y
    sta ptr+1
    jsr print
    at $20C5
    ldx mode
    lda status_lo,x
    sta ptr
    lda status_hi,x
    sta ptr+1
    jmp print

    speech_reader
    speech_apu_tables

title:.asciiz "HARBOR SIGNAL"
caption_lo:.byte <listening,<on_air,<answered,<lost,<overflow
caption_hi:.byte >listening,>on_air,>answered,>lost,>overflow
listening:.asciiz "PIER KEEPER LISTENING "
on_air:.asciiz    "CALLING THE NORTH BAY "
answered:.asciiz  "PIER BEACON ANSWERS!  "
lost:.asciiz      "THE HARBOR FALLS QUIET"
overflow:.asciiz  "CHANGE THE RADIO TAPE "
output:.asciiz "LAST PHONE"
tape_label:.asciiz "TAPE LENGTH"
control_a:.asciiz "A SEND     B CUT"
control_b:.asciiz "SELECT CHANGES CALL"
status_lo:.byte <armed,<sending,<delivered,<cut,<full
status_hi:.byte >armed,>sending,>delivered,>cut,>full
armed:.asciiz "CHANNEL READY"
sending:.asciiz "SENDING      "
delivered:.asciiz "DELIVERED    "
cut:.asciiz "SIGNAL CUT   "
full:.asciiz "TAPE FULL    "
name_lo:.byte <supply_name,<fog_name
name_hi:.byte >supply_name,>fog_name
supply_name:.asciiz "BLUE LANTERN DELIVERY"
fog_name:.asciiz    "FOG HORN CHECK       "
calls_lo:.byte <supply,<fog
calls_hi:.byte >supply,>fog
supply:
radio_chunk "SHIP "
radio_chunk "THE "
radio_chunk "BLUE "
radio_chunk "LANTERN "
radio_chunk "TO "
radio_chunk "THE "
radio_chunk "NORTH "
radio_chunk "PIER"
.byte 0
fog:
radio_chunk "FOG-"
radio_chunk "HORN?"
radio_chunk "!"
.byte 0
digits:.byte "0123456789ABCDEF"
colors:.byte $0C,$01,$11,$31, $0C,$11,$2B,$38
.include "examples/game_speech/harbor.inc"
