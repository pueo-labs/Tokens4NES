; =============================================================================
; Minimal Pure-6502 Scene Viewer for Linked Scene Verification (#135)
; =============================================================================
PPUCTRL   = $2000
PPUMASK   = $2001
PPUSTATUS = $2002
PPUSCROLL = $2005
PPUADDR   = $2006
PPUDATA   = $2007

ZP_PTR    = $10         ; 2B
ZP_CNT    = $12         ; tile count remaining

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
@v2: bit PPUSTATUS
    bpl @v2

    ; Initialize MMC1 (SXROM): PRG bank 0 at $8000, fixed bank at $C000, 8K CHR-RAM.
    lda #$80
    sta $8000
    lda #$0E
    jsr mmc1_ctrl
    lda #$00
    jsr mmc1_chr0
    lda #$00
    jsr mmc1_prg

    ; Upload scene_chr (SCENE_TILE_COUNT * 16 bytes) to PPU CHR-RAM at SCENE_TILE_BASE * 16.
    bit PPUSTATUS
    lda #>(SCENE_TILE_BASE * 16)
    sta PPUADDR
    lda #<(SCENE_TILE_BASE * 16)
    sta PPUADDR
    lda #<scene_chr
    sta ZP_PTR
    lda #>scene_chr
    sta ZP_PTR+1
    lda #SCENE_TILE_COUNT
    sta ZP_CNT
@chr_tile:
    lda ZP_CNT
    beq @chr_done
    ldy #0
@chr_b:
    lda (ZP_PTR),y
    sta PPUDATA
    iny
    cpy #16
    bne @chr_b
    lda ZP_PTR
    clc
    adc #16
    sta ZP_PTR
    bcc :+
    inc ZP_PTR+1
:
    dec ZP_CNT
    jmp @chr_tile
@chr_done:

    ; Upload 960-byte nametable (scene_nam) to $2000.
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$00
    sta PPUADDR
    lda #<scene_nam
    sta ZP_PTR
    lda #>scene_nam
    sta ZP_PTR+1
    ldx #3                          ; 3 * 256 = 768 bytes
    ldy #0
@nam_pg:
    lda (ZP_PTR),y
    sta PPUDATA
    iny
    bne @nam_pg
    inc ZP_PTR+1
    dex
    bne @nam_pg
    ldy #0                          ; remaining 192 bytes (768 + 192 = 960)
@nam_tail:
    lda (ZP_PTR),y
    sta PPUDATA
    iny
    cpy #192
    bne @nam_tail

    ; Upload 64-byte attribute table (scene_atr) to $23C0.
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$C0
    sta PPUADDR
    ldx #0
@atr:
    lda scene_atr,x
    sta PPUDATA
    inx
    cpx #64
    bne @atr

    ; Upload 16-byte background palette (scene_pal) to $3F00.
    bit PPUSTATUS
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #0
@pal:
    lda scene_pal,x
    sta PPUDATA
    inx
    cpx #16
    bne @pal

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

@forever:
    jmp @forever

nmi_handler:
    pha
    bit PPUSTATUS
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$80
    sta PPUCTRL
    pla
    rti

irq_handler:
    rti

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
