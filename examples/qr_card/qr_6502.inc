; =============================================================================
; Pure 6502 On-Cartridge QR v2-L (25x25) PPU Renderer (#82)
; =============================================================================
; Unpacks a 25x25 QR matrix (25 rows x 4 bytes, MSB-first) from BANK00 onto
; the 2C02 PPU nametable at rows 2..26, columns 3..27 with a clean white quiet
; zone (Tile 0 = white $30, Tile 1 = black $0F).
; =============================================================================

PPUCTRL   = $2000
PPUMASK   = $2001
PPUSTATUS = $2002
PPUSCROLL = $2005
PPUADDR   = $2006
PPUDATA   = $2007

ZP_ROW    = $10
ZP_COL    = $11
ZP_BYTE   = $12
ZP_SRC    = $13         ; 2B pointer into qr_rows
ZP_NT_LO  = $15
ZP_NT_HI  = $16
ZP_BIT    = $17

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

    ; Upload 2bpp CHR-RAM tiles: Tile 0 = all 0 (light), Tile 1 = all 3 (dark).
    bit PPUSTATUS
    lda #$00
    sta PPUADDR
    sta PPUADDR
    ldx #16
    lda #$00
@chr0:
    sta PPUDATA
    dex
    bne @chr0
    ldx #16
    lda #$FF
@chr1:
    sta PPUDATA
    dex
    bne @chr1

    ; Set BG palette 0: color 0 = $30 (white quiet zone), color 3 = $0F (black module).
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    lda #$30
    sta PPUDATA
    lda #$10
    sta PPUDATA
    lda #$00
    sta PPUDATA
    lda #$0F
    sta PPUDATA

    ; Clear NT0 (960 tiles + 64 attribute bytes) to Tile 0 / Palette 0.
    lda #$20
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldy #4
    ldx #0
    lda #$00
@clr_nt:
    sta PPUDATA
    inx
    bne @clr_nt
    dey
    bne @clr_nt

    ; Unpack 25 rows x 25 modules into NT0 starting at row 2, col 3 ($2043).
    lda #<qr_rows
    sta ZP_SRC
    lda #>qr_rows
    sta ZP_SRC+1
    lda #$43
    sta ZP_NT_LO
    lda #$20
    sta ZP_NT_HI
    lda #$00
    sta ZP_ROW

@row_loop:
    lda ZP_ROW
    cmp #25
    bcc @do_row
    jmp @render_on

@do_row:
    ; Set PPUADDR to start of this row (row = 2 + ZP_ROW, col = 3).
    lda ZP_NT_HI
    sta PPUADDR
    lda ZP_NT_LO
    sta PPUADDR

    ; Emit 25 modules from 4 packed bytes (MSB-first).
    lda #$00
    sta ZP_COL
    ldy #$00
@byte_loop:
    lda (ZP_SRC),y
    sta ZP_BYTE
    lda #$08
    sta ZP_BIT
@bit_loop:
    lda ZP_COL
    cmp #25
    bcs @row_done
    asl ZP_BYTE                 ; shift MSB into carry
    lda #$00
    rol a                       ; A = 0 (white) or 1 (black)
    sta PPUDATA
    inc ZP_COL
    dec ZP_BIT
    bne @bit_loop
    iny
    cpy #$04
    bne @byte_loop

@row_done:
    ; Advance ZP_SRC by 4 bytes and ZP_NT by 32 tiles.
    clc
    lda ZP_SRC
    adc #$04
    sta ZP_SRC
    bcc @src_ok
    inc ZP_SRC+1
@src_ok:
    clc
    lda ZP_NT_LO
    adc #32
    sta ZP_NT_LO
    bcc @nt_ok
    inc ZP_NT_HI
@nt_ok:
    inc ZP_ROW
    jmp @row_loop

@render_on:
    ; Reset scroll to (0, 0) and enable background rendering.
    lda #$00
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$0E
    sta PPUMASK
    lda #'Q'
    sta $6000
    lda #'R'
    sta $6001
    lda #'0'
    sta $6002
    lda #'1'
    sta $6003

@idle:
    jmp @idle

nmi_handler:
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
