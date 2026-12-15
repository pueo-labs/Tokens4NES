; =============================================================================
; Pure 6502 PAL 2C07/2A07 Verification Kernel (#79)
; =============================================================================
; - Sets Pulse 1 to the region-tuned A440 timer (235 = $00EB on 2A07 PAL vs
;   253 = $00FD on 2A03 NTSC).
; - On every NMI, performs OAM DMA ($4014) either immediately (clean PAL build,
;   completing well inside the 2,131-cycle 2C07 OAM refresh deadline) or after
;   a ~2,400-cycle delay loop (LATE_OAM_DMA=1 negative control, still inside
;   PAL's 7,459-cycle VBlank but past the 2C07 OAM deadline!).
; - Records "PL01" + 16-bit NMI count in PRG-RAM $6000..$6005.
; =============================================================================

PPUCTRL   = $2000
PPUMASK   = $2001
PPUSTATUS = $2002
OAMADDR   = $2003
OAMDMA    = $4014

ZP_FRM_LO = $10
ZP_FRM_HI = $11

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
@v1:
    bit PPUSTATUS
    bpl @v1
    lda #$00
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
@v2:
    bit PPUSTATUS
    bpl @v2

    ; Initialize MMC1 (SXROM): PRG bank 0 at $8000, PRG-RAM enabled at $6000.
    lda #$80
    sta $8000
    lda #$0E
    jsr mmc1_ctrl
    lda #$00
    jsr mmc1_chr0
    lda #$00
    jsr mmc1_prg

    ; Emit region-tuned A440 on Pulse 1.
    lda #$01
    sta $4015
    lda #$BF
    sta $4000
    lda #::A440_TIMER_LO
    sta $4002
    lda #$00
    sta $4003

    ; Write receipt magic "PL01" + initial frame count 0.
    lda #'P'
    sta $6000
    lda #'L'
    sta $6001
    lda #'0'
    sta $6002
    lda #'1'
    sta $6003
    lda #$00
    sta $6004
    sta $6005

    ; Enable rendering + NMI.
    lda #$1E
    sta PPUMASK
    lda #$80
    sta PPUCTRL

@idle:
    jmp @idle

nmi_handler:
    pha
    txa
    pha
    tya
    pha

.if ::LATE_OAM_DMA
    ; Planted negative control: burn ~2,400 CPU cycles inside PAL's 7,459-cycle
    ; VBlank before firing OAM DMA so DMA lands past the 2,131-cycle 2C07 OAM
    ; refresh deadline while still inside total VBlank!
    ldy #$04
@outer:
    ldx #$78
@inner:
    dex
    bne @inner
    dey
    bne @outer
.endif

    lda #$00
    sta OAMADDR
    lda #$02
    sta OAMDMA

    inc ZP_FRM_LO
    bne @no_hi
    inc ZP_FRM_HI
@no_hi:
    lda ZP_FRM_LO
    sta $6004
    lda ZP_FRM_HI
    sta $6005

    pla
    tay
    pla
    tax
    pla
    rti

irq_handler:
    rti

mmc1_ctrl:
    jsr mmc1_write
    sta $9FFF
    rts

mmc1_chr0:
    jsr mmc1_write
    sta $BFFF
    rts

mmc1_prg:
    jsr mmc1_write
    sta $FFFF
    rts

mmc1_write:
    sta $8000
    lsr a
    sta $8000
    lsr a
    sta $8000
    lsr a
    sta $8000
    lsr a
    rts
