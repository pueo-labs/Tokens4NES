; Kite Hill: fly the kite with the pad and catch three stars. Then evening
; comes. All pictures are made by cargo t4 art from the PNG files in art/.

.setcpu "6502"

PPUCTRL   = $2000
PPUMASK   = $2001
PPUSTATUS = $2002
OAMADDR   = $2003
PPUSCROLL = $2005
PPUADDR   = $2006
PPUDATA   = $2007
SQ1_VOL   = $4000
SQ1_SWEEP = $4001
SQ1_LO    = $4002
SQ1_HI    = $4003
OAMDMA    = $4014
SND_CHN   = $4015
JOY1      = $4016

PAD_UP    = $08
PAD_DOWN  = $04
PAD_LEFT  = $02
PAD_RIGHT = $01

STARS     = 3                   ; stars to catch
EVENING   = $26                 ; the sky at the end

.segment "HEADER"
    .byte "NES", $1A, 2, 0, $10, $08, $00, $00, $00, $07, $00, $00, $00, $00

.segment "ZEROPAGE"
ptr:    .res 2
left:   .res 1                  ; where a picture of sprites goes
top:    .res 1
count:  .res 1
kite_x: .res 1
kite_y: .res 1
pad:    .res 1                  ; buttons held: A B Select Start Up Down Left Right
score:  .res 1                  ; stars caught
won:    .res 1                  ; 1 when all of them are
ticks:  .res 1                  ; time left for this picture of the kite
frame:  .res 1
shown:  .res 1                  ; 1 when a new picture has begun

.segment "OAMBUF"
oam:    .res 256

.segment "RODATA"
    .include "build/art/hill/hill.inc"
    .include "build/art/kite/kite.inc"
    .include "build/art/star/star.inc"

star_x: .byte 200, 40, 120      ; one place for each star
star_y: .byte  60, 40,  90

.segment "CODE"

reset:
    sei
    cld
    ldx #$40
    stx $4017
    ldx #$FF
    txs
    inx
    stx PPUCTRL
    stx PPUMASK
    stx $4010
    bit PPUSTATUS
:   bit PPUSTATUS
    bpl :-

    ; Memory holds noise at power on, so clear it all.
    lda #0
    tax
:   sta $0000,x
    sta $0100,x
    sta $0200,x
    sta $0300,x
    sta $0400,x
    sta $0500,x
    sta $0600,x
    sta $0700,x
    inx
    bne :-
:   bit PPUSTATUS
    bpl :-

    ; MMC1: the second half of the program stays at $C000, one picture table
    ; of 8 KiB, and two screens side by side.
    lda #$80
    sta $8000
    lda #$0E
    ldx #5
:   sta $8000
    lsr a
    dex
    bne :-

    jsr load_pictures
    lda #120
    sta kite_x
    lda #120
    sta kite_y
    lda #1
    sta ticks
    lda #$01
    sta SND_CHN
    jsr draw                    ; so that the first picture has its sprites

    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$88                    ; tell us when a picture is done; sprites use the second table
    sta PPUCTRL

main:
    lda #0
    sta shown
:   lda shown                   ; wait for the next picture
    beq :-
    jsr read_pad
    jsr move_kite
    jsr touch_star
    jsr draw
    jmp main

; The picture chip listens only between two pictures.
nmi:
    pha
    txa
    pha
    tya
    pha
    lda #0
    sta OAMADDR
    lda #>oam
    sta OAMDMA
    lda won
    beq :+
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    lda #EVENING
    sta PPUDATA
:   lda #0
    sta PPUADDR
    sta PPUADDR
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$1E
    sta PPUMASK
    lda #1
    sta shown
    pla
    tay
    pla
    tax
    pla
irq:
    rti

; Hold A for each button in turn, and shift it into pad.
read_pad:
    lda #1
    sta JOY1
    sta pad                     ; the 1 falls out after eight buttons
    lsr a
    sta JOY1
:   lda JOY1
    and #3
    cmp #1
    rol pad
    bcc :-
    rts

move_kite:
    lda pad
    and #PAD_RIGHT
    beq :+
    lda kite_x
    cmp #238
    bcs :+
    inc kite_x
    inc kite_x
:   lda pad
    and #PAD_LEFT
    beq :+
    lda kite_x
    cmp #4
    bcc :+
    dec kite_x
    dec kite_x
:   lda pad
    and #PAD_DOWN
    beq :+
    lda kite_y
    cmp #140
    bcs :+
    inc kite_y
    inc kite_y
:   lda pad
    and #PAD_UP
    beq :+
    lda kite_y
    cmp #18
    bcc :+
    dec kite_y
    dec kite_y
:   rts

; The kite catches a star when their middles are less than 12 pixels apart.
touch_star:
    ldy score
    cpy #STARS
    bcs @no
    lda kite_x
    clc
    adc #4
    sec
    sbc star_x,y
    bcs :+
    eor #$FF
    adc #1
:   cmp #12
    bcs @no
    lda kite_y
    clc
    adc #4
    sec
    sbc star_y,y
    bcs :+
    eor #$FF
    adc #1
:   cmp #12
    bcs @no
    inc score
    lda #$86                    ; a short bell
    sta SQ1_VOL
    lda #$08
    sta SQ1_SWEEP
    lda #$6A
    sta SQ1_LO
    lda #$08
    sta SQ1_HI
    lda score
    cmp #STARS
    bcc @no
    lda #1
    sta won
@no:
    rts

draw:
    ; The next picture of the kite, when its time has come.
    dec ticks
    bne :+
    ldx frame
    inx
    cpx #KITE_FRAMES
    bcc @same
    ldx #0
@same:
    stx frame
    lda kite_ticks,x
    sta ticks
:   ldx frame
    lda kite_frames_lo,x
    sta ptr
    lda kite_frames_hi,x
    sta ptr+1
    lda kite_x
    sta left
    lda kite_y
    sta top
    ldx #0
    jsr add_sprites

    ldy score
    cpy #STARS
    bcs @hide
    lda star_x,y
    sta left
    lda star_y,y
    sta top
    lda star_frames_lo
    sta ptr
    lda star_frames_hi
    sta ptr+1
    jsr add_sprites
@hide:
    lda #$FF                    ; the rest wait below the screen
:   sta oam,x
    inx
    bne :-
    rts

; Copy one frame made by cargo t4 art into the sprite list at x.
add_sprites:
    ldy #0
    lda (ptr),y
    sta count
@sprite:
    iny
    lda (ptr),y                 ; down, and sprites show one line late
    clc
    adc top
    sec
    sbc #1
    sta oam,x
    iny
    lda (ptr),y                 ; tile
    sta oam+1,x
    iny
    lda (ptr),y                 ; palette and flips
    sta oam+2,x
    iny
    lda (ptr),y                 ; right
    clc
    adc left
    sta oam+3,x
    inx
    inx
    inx
    inx
    dec count
    bne @sprite
    rts

; Copy pages and bytes from ptr to the picture chip.
.macro copy from, to, length
    lda #>(to)
    sta PPUADDR
    lda #<(to)
    sta PPUADDR
    lda #<(from)
    sta ptr
    lda #>(from)
    sta ptr+1
    ldx #>(length)
    ldy #<(length)
    jsr send
.endmacro

send:
    sty count
    ldy #0
    cpx #0
    beq @rest
:   lda (ptr),y
    sta PPUDATA
    iny
    bne :-
    inc ptr+1
    dex
    bne :-
@rest:
    cpy count
    beq @done
    lda (ptr),y
    sta PPUDATA
    iny
    bne @rest
@done:
    rts

load_pictures:
    copy hill_tiles, HILL_TILE_BASE * 16, HILL_TILE_COUNT * 16
    copy kite_tiles, $1000 + KITE_TILE_BASE * 16, KITE_TILE_COUNT * 16
    copy star_tiles, $1000 + STAR_TILE_BASE * 16, STAR_TILE_COUNT * 16
    copy hill_map, $2000, 960
    copy hill_colors, $23C0, 64
    copy kite_palette, $3F10, 4
    copy star_palette + 4, $3F14, 4
    copy hill_palette, $3F00, 16
    rts

.segment "VECTORS"
    .word nmi, reset, irq
