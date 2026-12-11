.include "src/native_screen.inc"
length=$10
cursor=$11
preset=$12
speaking=$13
countdown=$14
index=$15
phase=$16
phone=$17
shape=$18
events=$19
ktmp=$1A
address=$1C
draft=$0380

game_boot:
    at $3F00
    ldx #0
@colors:
    lda palette,x
    sta DATA
    inx
    cpx #16
    bne @colors
    at $0800
    lda #<portrait_tiles
    sta ptr
    lda #>portrait_tiles
    sta ptr+1
    ldx #>(portrait_end-portrait_tiles)
    ldy #0
@page:
    cpx #0
    beq @tail
@byte:
    lda (ptr),y
    sta DATA
    iny
    bne @byte
    inc ptr+1
    dex
    jmp @page
@tail:
    cpy #<(portrait_end-portrait_tiles)
    beq @ready
    lda (ptr),y
    sta DATA
    iny
    jmp @tail
@ready:
    jsr clear_screen
    label_at $2047,title
    at $23C0
    ldx #0
@attributes:
    lda room_colors,x
    sta DATA
    inx
    cpx #64
    bne @attributes
    label_at $2090,ready_label
    ldx #0
    ldy #0
@portrait:
    lda map_hi,y
    sta ADDR
    lda map_lo,y
    sta ADDR
    lda #14
    sta ktmp
@strip:
    lda portrait_map,x
    sta DATA
    inx
    dec ktmp
    bne @strip
    iny
    cpy #8
    bne @portrait
    label_at $22E3,controls
    label_at $2303,playback
    lda #0
    sta cursor
    sta preset
    sta shape
    jsr load_preset
    jsr display
    jsr paint_mouth
@frame:
    jsr vblank
    jsr read_pad
    lda speaking
    beq @editor
    lda edge
    and #$40
    beq @tick
    jsr silence
    jmp @end
@tick:
    jsr advance
    jmp @end
@editor:
    jsr edit
@end:
    jsr finish_frame
    jmp @frame

load_preset:
    ldx preset
    lda script_lo,x
    sta ptr
    lda script_hi,x
    sta ptr+1
    ldy #0
@loop:
    lda (ptr),y
    beq @done
    sta draft,y
    iny
    bne @loop
@done:
    sty length
    rts

edit:
    lda edge
    bne :+
    rts
:
    and #$10
    beq @keys
    lda length
    bne :+
    rts
:
    lda #0
    sta index
    sta phase
    sta events
    sta countdown
    lda #1
    sta speaking
    label_at $2090,station
    jmp advance
@keys:
    lda edge
    and #$20
    beq @move
    inc preset
    lda preset
    cmp #3
    bcc :+
    lda #0
    sta preset
:
    jsr load_preset
@move:
    lda edge
    and #1
    beq :+
    inc cursor
:
    lda edge
    and #2
    beq :+
    dec cursor
:
    lda edge
    and #4
    beq :+
    lda cursor
    clc
    adc #8
    sta cursor
:
    lda edge
    and #8
    beq :+
    lda cursor
    sec
    sbc #8
    sta cursor
:
    lda cursor
    and #31
    sta cursor
    lda edge
    and #$40
    beq :+
    lda length
    beq :+
    dec length
:
    lda edge
    and #$80
    beq @show
    ldy length
    cpy #24
    bcs @show
    ldx cursor
    lda keys,x
    sta draft,y
    inc length
@show:
    jmp display
@end:
    rts

display:
    at $21E3
    ldx #0
@text:
    lda #' '
    cpx length
    bcs :+
    lda draft,x
:
    sta DATA
    inx
    cpx #24
    bne @text
    ldx #0
@row:
    txa
    lsr
    lsr
    lsr
    tay
    lda key_hi,y
    sta ADDR
    lda key_lo,y
    sta ADDR
    ldy #8
@key:
    lda #' '
    cpx cursor
    bne :+
    lda #'>'
:
    sta DATA
    lda keys,x
    cmp #' '
    bne :+
    lda #'_'
:
    sta DATA
    inx
    dey
    bne @key
    cpx #32
    bne @row
    rts

; Bank zero has one 256-byte page per center letter, then a second
; copy for the optional next phone. The context nibbles select its byte.
advance:
    lda countdown
    beq @new
    dec countdown
    rts
@new:
    ldx index
    cpx length
    bcc :+
    jmp silence
:
    lda draft,x
    jsr letter_id
    cmp #26
    bcc @letter
    inc index
    lda #0
    sta phase
    jsr quiet
    lda #3
    sta countdown
    rts
@letter:
    clc
    adc #$80
    sta address+1
    lda #0
    sta address
    sta ktmp
    cpx #0
    beq @next
    lda draft-1,x
    jsr class
    asl
    asl
    asl
    asl
    sta ktmp
@next:
    inx
    cpx length
    bcs @fetch
    lda draft,x
    jsr class
    ora ktmp
    sta ktmp
@fetch:
    ldy ktmp
    lda phase
    bne @second
    inc phase
    jmp @read
@second:
    lda address+1
    clc
    adc #26
    sta address+1
    inc index
    lda #0
    sta phase
@read:
    lda (address),y
    beq @new
    sta phone
    tax
    inc events
    lda poses,x
    sta shape
    jsr paint_mouth
    ldx phone
    lda noise,x
    beq @voiced
    sta $400E
    lda #8
    sta $4015
    lda #$34
    sta $400C
    lda #$08
    sta $400F
    lda #2
    sta countdown
    rts
@voiced:
    lda #3
    sta $4015
    lda #$B7
    sta $4000
    lda #$31
    sta $4004
    lda pitch,x
    sta $4002
    lda formant,x
    sta $4006
    lda #$09
    sta $4003
    lda #$08
    sta $4007
    lda #4
    sta countdown
    rts
letter_id:
    sec
    sbc #'A'
    cmp #26
    bcc :+
    lda #26
:
    rts
class:
    jsr letter_id
    tay
    lda classes,y
    rts
silence:
    lda #0
    sta speaking
    label_at $2090,ready_label
quiet:
    lda #0
    sta phone
    sta shape
    sta $4015
paint_mouth:
    at $214F
    lda shape
    asl
    tay
    lda mouth_tiles,y
    sta DATA
    lda mouth_tiles+1,y
    sta DATA
    rts

title:.asciiz "PIP / THE RADIO BOOTH"
station:.asciiz "ON AIR"
ready_label:.asciiz "READY "
controls:.asciiz "A TYPE  B ERASE  SEL LINE"
playback:.asciiz "START SPEAK   B CUT SOUND"
keys:.byte "ABCDEFGHIJKLMNOPQRSTUVWXYZ .?!-'"
classes:.byte 1,8,9,10,2,11,9,12,3,9,9,13,8,14,4,8,9,13,15,10,5,11,6,15,7,15,0
script_lo:.byte <first,<second,<third
script_hi:.byte >first,>second,>third
first:.asciiz "MOON BEAM"
second:.asciiz "FIVE FISH"
third:.asciiz "QUIET NOW"
map_lo:
.repeat 8,R
.byte <($20A9+32*R)
.endrepeat
map_hi:
.repeat 8,R
.byte >($20A9+32*R)
.endrepeat
key_lo:.byte $46,$66,$86,$A6
key_hi:.byte $22,$22,$22,$22
palette:.byte $0F,$01,$21,$30,$0F,$02,$2C,$38,$0F,$06,$17,$37,$0F,$0C,$19,$39
.include "examples/voice_booth/sounds.inc"
.include "examples/voice_booth/art.inc"

room_colors:
.byte $50,$50,$50,$50,$50,$50,$50,$50
.byte $00,$00,$AA,$5A,$5A,$FF,$00,$00
.byte $00,$00,$AA,$55,$55,$FF,$00,$00
.byte $00,$00,$0A,$0A,$0A,$0F,$00,$00
.byte $00,$00,$00,$00,$00,$00,$00,$00
.byte $00,$00,$00,$00,$00,$00,$00,$00
.byte $00,$00,$00,$00,$00,$00,$00,$00
.byte $00,$00,$00,$00,$00,$00,$00,$00
