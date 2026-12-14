; =============================================================================
; Field Tally - Editable Authored NES Utility (Pure ca65 6502 Assembly)
; =============================================================================
; Controls:
;   A      : +1 to tally (00..99)
;   UP     : +5 to tally (00..99)
;   DOWN   : -1 from tally (00..99)
;   B      : Press once to arm Clear, press B again to confirm (00)
;   START  : Save tally to battery PRG-RAM ("FT01" with CRC-16 + shadow slot)
; =============================================================================

PPUCTRL     = $2000
PPUMASK     = $2001
PPUSTATUS   = $2002
PPUSCROLL   = $2005
PPUADDR     = $2006
PPUDATA     = $2007

APU_SQ1_VOL = $4000
APU_SQ1_SWP = $4001
APU_SQ1_LO  = $4002
APU_SQ1_HI  = $4003
APU_STATUS  = $4015
JOY1        = $4016

SAVE_PRI    = $6F80
SAVE_SHD    = $6F90

ZP_PTR      = $10       ; 2B ($10-$11)
ZP_COUNT    = $12       ; current tally (0..99)
ZP_ARM_CLR  = $13       ; 0=normal, 1=clear armed (press B again to confirm)
ZP_STATUS   = $14       ; 0=FRESH, 1=LOADED, 2=SAVED, 3=CLEARED, 4=ARMED
ZP_DIRTY    = $15       ; bit0=count+status
ZP_PAD_OLD  = $16       ; previous frame buttons ($FF on boot to ignore held)
ZP_PAD_NEW  = $17       ; latched fresh button edges
ZP_TMP0     = $18
ZP_TMP1     = $19
ZP_CRC_LO   = $1A
ZP_CRC_HI   = $1B

reset_handler:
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
@v1: bit PPUSTATUS
    bpl @v1

    ; Zero CPU RAM ($0000-$07FF) so power-on RAM contents never leak into state.
    lda #0
    tax
@zr:
    sta $0000,x
    sta $0200,x
    sta $0300,x
    sta $0400,x
    sta $0500,x
    sta $0600,x
    sta $0700,x
    inx
    bne @zr

    lda #$FF                        ; suppress buttons held through power-on
    sta ZP_PAD_OLD

@v2: bit PPUSTATUS
    bpl @v2

    ; Initialize MMC1 (SXROM): vertical mirroring, 16K fixed $C000, 8K CHR-RAM, PRG-RAM enabled.
    lda #$80
    sta $8000
    lda #$0E
    jsr mmc1_ctrl
    lda #$00
    jsr mmc1_chr0
    lda #$00
    jsr mmc1_prg

    ; Upload 4 KiB 2bpp font from BANK00 ($8000-$8FFF) to PPU CHR-RAM ($0000).
    lda #$00
    sta ZP_PTR
    lda #$80
    sta ZP_PTR+1
    bit PPUSTATUS
    lda #$00
    sta PPUADDR
    sta PPUADDR
    ldx #16
    ldy #0
@chr:
    lda (ZP_PTR),y
    sta PPUDATA
    iny
    bne @chr
    inc ZP_PTR+1
    dex
    bne @chr

    ; Clear nametable 0 and attributes.
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #4
    ldy #0
    lda #$20
@nt:
    sta PPUDATA
    iny
    bne @nt
    dex
    bne @nt

    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$C0
    sta PPUADDR
    ldx #0
@at:
    lda ft_attr,x
    sta PPUDATA
    inx
    cpx #64
    bne @at

    ; Load original palette (deep forest slate, warm cream, brass gold, crisp teal).
    bit PPUSTATUS
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #0
@pal:
    lda ft_pal,x
    sta PPUDATA
    inx
    cpx #16
    bne @pal

    ; Load saved tally from battery PRG-RAM (or recover cleanly to 00).
    jsr ft_sram_load

    ; Draw static layout while PPU is off.
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$62                        ; Row 3, col 2: editable title caption
    sta PPUADDR
    lda #<str_title
    sta ZP_PTR
    lda #>str_title
    sta ZP_PTR+1
    jsr ft_puts

    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$A2                        ; Row 5: divider
    sta PPUADDR
    lda #<str_rule
    sta ZP_PTR
    lda #>str_rule
    sta ZP_PTR+1
    jsr ft_puts

    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$42                        ; Row 18: controls line 1
    sta PPUADDR
    lda #<str_ctrl1
    sta ZP_PTR
    lda #>str_ctrl1
    sta ZP_PTR+1
    jsr ft_puts

    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$82                        ; Row 20: controls line 2
    sta PPUADDR
    lda #<str_ctrl2
    sta ZP_PTR
    lda #>str_ctrl2
    sta ZP_PTR+1
    jsr ft_puts

    lda #$01
    sta APU_STATUS
    lda #$01
    sta ZP_DIRTY

    bit PPUSTATUS
@vw: bit PPUSTATUS
    bpl @vw
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$80
    sta PPUCTRL
    lda #$0A
    sta PPUMASK

main_loop:
    lda ZP_PAD_NEW
    beq main_loop
    pha
    lda #0
    sta ZP_PAD_NEW
    pla
    tax

    ; B ($40): press once to arm clear, press again to confirm.
    txa
    and #$40
    beq @not_b
    lda ZP_ARM_CLR
    beq @arm_clear
    lda #0
    sta ZP_COUNT
    sta ZP_ARM_CLR
    lda #3                          ; CLEARED
    sta ZP_STATUS
    jsr ft_tone_low
    jmp @mark_dirty
@arm_clear:
    lda #1
    sta ZP_ARM_CLR
    lda #4                          ; CLEAR? PRESS B AGAIN
    sta ZP_STATUS
    jsr ft_tone_low
    jmp @mark_dirty

@not_b:
    ; Any non-B action cancels a pending clear confirmation.
    lda #0
    sta ZP_ARM_CLR

    ; A ($80): +1
    txa
    and #$80
    beq @chk_up
    lda ZP_COUNT
    cmp #99
    bcs @chk_up
    inc ZP_COUNT
    lda #0
    sta ZP_STATUS
    jsr ft_tone_hi
    jmp @mark_dirty

@chk_up:
    ; UP ($08): +5
    txa
    and #$08
    beq @chk_dn
    lda ZP_COUNT
    clc
    adc #5
    cmp #100
    bcc :+
    lda #99
:
    sta ZP_COUNT
    lda #0
    sta ZP_STATUS
    jsr ft_tone_hi
    jmp @mark_dirty

@chk_dn:
    ; DOWN ($04): -1
    txa
    and #$04
    beq @chk_start
    lda ZP_COUNT
    beq @chk_start
    dec ZP_COUNT
    lda #0
    sta ZP_STATUS
    jsr ft_tone_low
    jmp @mark_dirty

@chk_start:
    ; START ($10): save to battery PRG-RAM
    txa
    and #$10
    bne :+
    jmp main_loop
:
    jsr ft_sram_save
    lda #2                          ; SAVED TO BATTERY
    sta ZP_STATUS
    jsr ft_tone_hi

@mark_dirty:
    lda #$01
    sta ZP_DIRTY
    jmp main_loop

; -----------------------------------------------------------------------------
; Bounded 60 Hz NMI handler (< 750 cycles worst case)
; -----------------------------------------------------------------------------
nmi_handler:
    pha
    txa
    pha
    tya
    pha

    lda #$01
    sta JOY1
    lda #$00
    sta JOY1
    ldx #8
    lda #0
    sta ZP_TMP0
@pad:
    lda JOY1
    lsr a
    rol ZP_TMP0
    dex
    bne @pad
    lda ZP_PAD_OLD
    eor #$FF
    and ZP_TMP0
    ora ZP_PAD_NEW
    sta ZP_PAD_NEW
    lda ZP_TMP0
    sta ZP_PAD_OLD

    lda ZP_DIRTY
    beq @done
    lda #0
    sta ZP_DIRTY

    ; Row 9 ($2122): COUNT: XX
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$22
    sta PPUADDR
    lda #<str_count
    sta ZP_PTR
    lda #>str_count
    sta ZP_PTR+1
    jsr ft_puts
    lda ZP_COUNT
    jsr ft_put_2d

    ; Row 12 ($2182): Status caption (24 chars)
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$82
    sta PPUADDR
    ldx ZP_STATUS
    lda status_lo,x
    sta ZP_PTR
    lda status_hi,x
    sta ZP_PTR+1
    jsr ft_puts

@done:
    bit PPUSTATUS
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$80
    sta PPUCTRL
    pla
    tay
    pla
    tax
    pla
    rti

irq_handler:
    rti

; -----------------------------------------------------------------------------
; Battery-backed PRG-RAM save ("FT01", 8 bytes with CRC-16 + shadow slot)
; -----------------------------------------------------------------------------
ft_sram_load:
    lda #<SAVE_PRI
    sta ZP_PTR
    lda #>SAVE_PRI
    sta ZP_PTR+1
    jsr ft_verify_slot
    bcc @loaded
    lda #<SAVE_SHD
    sta ZP_PTR
    lda #>SAVE_SHD
    sta ZP_PTR+1
    jsr ft_verify_slot
    bcc @loaded
    lda #0
    sta ZP_COUNT
    sta ZP_STATUS                   ; FRESH TALLY
    rts
@loaded:
    ldy #4
    lda (ZP_PTR),y
    sta ZP_COUNT
    lda #1                          ; LOADED FROM BATTERY
    sta ZP_STATUS
    rts

; Verify 8-byte record at (ZP_PTR): "FT01", count(0..99), ver(1), crc_lo, crc_hi.
; Returns C=0 if valid, C=1 if damaged.
ft_verify_slot:
    ldy #0
    lda (ZP_PTR),y
    cmp #'F'
    bne @bad
    iny
    lda (ZP_PTR),y
    cmp #'T'
    bne @bad
    iny
    lda (ZP_PTR),y
    cmp #'0'
    bne @bad
    iny
    lda (ZP_PTR),y
    cmp #'1'
    bne @bad
    iny
    lda (ZP_PTR),y
    cmp #100
    bcs @bad
    iny
    lda (ZP_PTR),y
    cmp #1
    bne @bad
    jsr ft_crc_slot
    ldy #6
    lda (ZP_PTR),y
    cmp ZP_CRC_LO
    bne @bad
    iny
    lda (ZP_PTR),y
    cmp ZP_CRC_HI
    bne @bad
    clc
    rts
@bad:
    sec
    rts

ft_sram_save:
    ; Copy current primary to shadow if valid before modifying primary.
    lda #<SAVE_PRI
    sta ZP_PTR
    lda #>SAVE_PRI
    sta ZP_PTR+1
    jsr ft_verify_slot
    bcs @write_pri
    lda #0
    sta SAVE_SHD
    ldy #1
@cp:
    lda SAVE_PRI,y
    sta SAVE_SHD,y
    iny
    cpy #8
    bne @cp
    lda #'F'
    sta SAVE_SHD
@write_pri:
    lda #0
    sta SAVE_PRI
    lda #'T'
    sta SAVE_PRI+1
    lda #'0'
    sta SAVE_PRI+2
    lda #'1'
    sta SAVE_PRI+3
    lda ZP_COUNT
    sta SAVE_PRI+4
    lda #1
    sta SAVE_PRI+5
    lda #'F'
    sta SAVE_PRI
    lda #<SAVE_PRI
    sta ZP_PTR
    lda #>SAVE_PRI
    sta ZP_PTR+1
    jsr ft_crc_slot
    lda #0
    sta SAVE_PRI
    lda ZP_CRC_LO
    sta SAVE_PRI+6
    lda ZP_CRC_HI
    sta SAVE_PRI+7
    lda #'F'
    sta SAVE_PRI
    rts

ft_crc_slot:
    lda #$FF
    sta ZP_CRC_LO
    sta ZP_CRC_HI
    ldy #0
@lp:
    lda (ZP_PTR),y
    eor ZP_CRC_HI
    sta ZP_CRC_HI
    ldx #8
@bit:
    asl ZP_CRC_LO
    rol ZP_CRC_HI
    bcc @nx
    lda ZP_CRC_HI
    eor #$10
    sta ZP_CRC_HI
    lda ZP_CRC_LO
    eor #$21
    sta ZP_CRC_LO
@nx:
    dex
    bne @bit
    iny
    cpy #6
    bne @lp
    rts

; -----------------------------------------------------------------------------
; Helpers: MMC1 serial writes, text output, and APU ticks
; -----------------------------------------------------------------------------
mmc1_ctrl:
    ldx #5
@lp: sta $8000
    lsr a
    dex
    bne @lp
    rts
mmc1_chr0:
    ldx #5
@lp: sta $A000
    lsr a
    dex
    bne @lp
    rts
mmc1_prg:
    ldx #5
@lp: sta $E000
    lsr a
    dex
    bne @lp
    rts

ft_puts:
    ldy #0
@lp:
    lda (ZP_PTR),y
    beq @dn
    sta PPUDATA
    iny
    bne @lp
@dn:
    rts

ft_put_2d:
    tax
    lda #'0'
@d10:
    cpx #10
    bcc @d10d
    clc
    adc #1
    pha
    txa
    sec
    sbc #10
    tax
    pla
    jmp @d10
@d10d:
    sta PPUDATA
    txa
    clc
    adc #'0'
    sta PPUDATA
    rts

ft_tone_hi:
    lda #$84
    sta APU_SQ1_VOL
    lda #$00
    sta APU_SQ1_SWP
    lda #$9F
    sta APU_SQ1_LO
    lda #$18
    sta APU_SQ1_HI
    rts

ft_tone_low:
    lda #$84
    sta APU_SQ1_VOL
    lda #$00
    sta APU_SQ1_SWP
    lda #$E1
    sta APU_SQ1_LO
    lda #$18
    sta APU_SQ1_HI
    rts

ft_attr:
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $55,$55,$55,$55,$55,$55,$55,$55
    .byte $55,$55,$55,$55,$55,$55,$55,$55
    .byte $AA,$AA,$AA,$AA,$AA,$AA,$AA,$AA
    .byte $AA,$AA,$AA,$AA,$AA,$AA,$AA,$AA
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$00,$00,$00,$00,$00,$00

ft_pal:
    .byte $0F,$1C,$28,$30
    .byte $0F,$08,$27,$38
    .byte $0F,$0C,$1C,$2C
    .byte $0F,$17,$27,$38

str_title:  .byte "FIELD TALLY             ", 0
str_rule:   .byte "------------------------", 0
str_count:  .byte "COUNT: ", 0
str_ctrl1:  .byte "A:+1  UP:+5  DOWN:-1    ", 0
str_ctrl2:  .byte "B:CLEAR(2X)  START:SAVE ", 0

status_lo:  .byte <st_fresh, <st_loaded, <st_saved, <st_cleared, <st_armed
status_hi:  .byte >st_fresh, >st_loaded, >st_saved, >st_cleared, >st_armed
st_fresh:   .byte "STATUS: FRESH TALLY     ", 0
st_loaded:  .byte "STATUS: LOADED BATTERY  ", 0
st_saved:   .byte "STATUS: SAVED BATTERY   ", 0
st_cleared: .byte "STATUS: TALLY CLEARED   ", 0
st_armed:   .byte "CLEAR? PRESS B AGAIN    ", 0
