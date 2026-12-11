; Fixed-bank routines shared by small original CHR-RAM cartridges.
PPUCTRL=$2000
PPUMASK=$2001
PPUSTATUS=$2002
SCROLL=$2005
ADDR=$2006
DATA=$2007
PAD=$4016
ptr=$00
pad=$02
edge=$03
old=$04

vblank:
    bit PPUSTATUS
    bpl vblank
    rts
reset:
    sei
    cld
    ldx #$FF
    txs
    lda #0
    sta PPUCTRL
    sta PPUMASK
    lda #$40
    sta $4017
    lda #$80
    sta $8000
    lda #0
    ldx #5
@mapper:
    sta $E000
    dex
    bne @mapper
    jsr vblank
    jsr vblank
    lda #0
    tax
@clear:
    sta $00,x
    sta $0300,x
    inx
    bne @clear
    lda #$FF
    ldx #0
@oam:
    sta $0200,x
    inx
    bne @oam
    lda #0
    sta ADDR
    sta ADDR
    lda #<font
    sta ptr
    lda #>font
    sta ptr+1
    ldx #8
    ldy #0
@font:
    lda (ptr),y
    sta DATA
    iny
    bne @font
    inc ptr+1
    dex
    bne @font
    jmp game_boot

read_pad:
    lda pad
    sta old
    lda #1
    sta PAD
    lda #0
    sta PAD
    sta pad
    ldx #8
@read:
    lda PAD
    lsr
    rol pad
    dex
    bne @read
    lda old
    eor #$FF
    and pad
    sta edge
    rts

clear_screen:
    lda #0
    sta PPUMASK
    bit PPUSTATUS
    lda #$20
    sta ADDR
    lda #0
    sta ADDR
    ldx #4
    ldy #0
@fill:
    sta DATA
    iny
    bne @fill
    dex
    bne @fill
    rts

finish_frame:
    lda #0
    sta $2003
    lda #2
    sta $4014
    lda #0
    sta SCROLL
    sta SCROLL
    lda #$08
    sta PPUCTRL
    lda #$1E
    sta PPUMASK
    rts

print:
    ldy #0
@letter:
    lda (ptr),y
    beq @done
    sta DATA
    iny
    bne @letter
@done:
    rts
.macro at where
    lda #>where
    sta ADDR
    lda #<where
    sta ADDR
.endmacro
.macro label_at where, message
    at where
    lda #<message
    sta ptr
    lda #>message
    sta ptr+1
    jsr print
.endmacro
irq:
    rti
font:
    .include "src/font_chr.inc"
