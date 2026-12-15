; =============================================================================
; Pure 6502 Native Tile/Attribute Fast & Quality Renderer (#77)
; =============================================================================
; Computes native NES nametable tile IDs and 16x16 attribute palette bytes on
; the 6502 from compact 4-byte scene plans (subject, count, palette, quality).
; Fast mode stamps 16x16-aligned 2x2 metatiles + attribute bits. Quality mode
; refines the Fast buffer in place with flanking accent/outline tiles.
; Writes 72-byte receipts (64 NT + 8 ATTR) per scene to PRG-RAM ($6000 + s*72)
; and "NG01" + SCENE_COUNT at $6300, then uploads the last scene during NMI.
; =============================================================================

PPUCTRL   = $2000
PPUMASK   = $2001
PPUSTATUS = $2002
PPUADDR   = $2006
PPUDATA   = $2007

ZP_SCENE  = $10
ZP_SUBJ   = $11
ZP_COUNT  = $12
ZP_PAL    = $13
ZP_QUAL   = $14
ZP_IDX    = $15
ZP_COL    = $16
ZP_MT     = $17
ZP_OUT    = $18         ; 2B PRG-RAM receipt pointer
ZP_UPLOAD = $1A         ; 1 = upload NT_BUF/ATTR_BUF to PPU on next NMI
ZP_TMP    = $1B

NT_BUF    = $0300       ; 64 bytes: 2 nametable rows (rows 12 & 13, 32 cols each)
ATTR_BUF  = $0340       ; 8 bytes: attribute row covering rows 12..15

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

    lda #$00
    sta ZP_OUT
    lda #$60
    sta ZP_OUT+1
    lda #$00
    sta ZP_SCENE

@scene_loop:
    lda ZP_SCENE
    cmp #SCENE_COUNT
    bcc @do_scene
    jmp @all_done

@do_scene:
    ; Load 4-byte scene plan: subject, count, palette, quality.
    asl a
    asl a
    tax
    lda scene_plans,x
    sta ZP_SUBJ
    lda scene_plans+1,x
    sta ZP_COUNT
    lda scene_plans+2,x
    sta ZP_PAL
    lda scene_plans+3,x
    sta ZP_QUAL

    ; Clear NT_BUF (64B) and ATTR_BUF (8B).
    lda #$00
    ldx #$00
@clr_nt:
    sta NT_BUF,x
    inx
    cpx #64
    bne @clr_nt
    ldx #$00
@clr_at:
    sta ATTR_BUF,x
    inx
    cpx #8
    bne @clr_at

    ; Fast Pass: place ZP_COUNT 16x16-aligned 2x2 metatiles + attribute bits.
    lda #$00
    sta ZP_IDX
@fast_loop:
    lda ZP_IDX
    cmp ZP_COUNT
    bcs @fast_done

    ; Compute placement column from (count, idx).
    jsr get_place_col
    sta ZP_COL

    ; Stamp 2x2 metatile for ZP_SUBJ at (row0=NT_BUF+col, row1=NT_BUF+32+col).
    lda ZP_SUBJ
    asl a
    asl a
    sta ZP_MT

    ldx ZP_MT
    lda subject_metatiles,x
    ldy ZP_COL
    sta NT_BUF,y
    lda subject_metatiles+1,x
    sta NT_BUF+1,y
    lda subject_metatiles+2,x
    sta NT_BUF+32,y
    lda subject_metatiles+3,x
    sta NT_BUF+33,y

    ; Set 16x16 attribute palette bits for (row 12, ZP_COL).
    ; Row 12 is top-half of attribute block 3 (rows 12..15):
    ;   col/4 = attr block index (0..7)
    ;   (col & 2) == 0 -> top-left nibble (bits 1:0, shift 0)
    ;   (col & 2) != 0 -> top-right nibble (bits 3:2, shift 2)
    lda ZP_COL
    lsr a
    lsr a
    tax                         ; X = attribute byte index (0..7)
    lda ZP_COL
    and #$02
    bne @top_right
    lda ZP_PAL
    and #$03
    ora ATTR_BUF,x
    sta ATTR_BUF,x
    jmp @attr_done
@top_right:
    lda ZP_PAL
    and #$03
    asl a
    asl a
    ora ATTR_BUF,x
    sta ATTR_BUF,x
@attr_done:
    inc ZP_IDX
    jmp @fast_loop

@fast_done:
    ; Quality Pass (refines Fast result in place; never clears Fast!).
    lda ZP_QUAL
    beq @write_receipt

    lda #$00
    sta ZP_IDX
@qual_loop:
    lda ZP_IDX
    cmp ZP_COUNT
    bcs @write_receipt

    jsr get_place_col
    sta ZP_COL

    ; Flanking left & right crisp outline/accent tiles for ZP_SUBJ.
    lda ZP_SUBJ
    asl a
    tax
    lda subject_accents,x       ; left accent tile
    ldy ZP_COL
    dey
    sta NT_BUF,y
    lda subject_accents+1,x     ; right accent tile
    ldy ZP_COL
    iny
    iny
    sta NT_BUF,y

    inc ZP_IDX
    jmp @qual_loop

@write_receipt:
    ; Copy 64 NT bytes + 8 ATTR bytes = 72 bytes to (ZP_OUT).
    ldy #$00
@cp_nt:
    lda NT_BUF,y
    sta (ZP_OUT),y
    iny
    cpy #64
    bne @cp_nt
    ldx #$00
@cp_at:
    lda ATTR_BUF,x
    sta (ZP_OUT),y
    inx
    iny
    cpx #8
    bne @cp_at

    ; Advance ZP_OUT by 72.
    clc
    lda ZP_OUT
    adc #72
    sta ZP_OUT
    bcc @no_c
    inc ZP_OUT+1
@no_c:
    inc ZP_SCENE
    jmp @scene_loop

@all_done:
    ; Mark PRG-RAM completion receipt "NG01" + SCENE_COUNT at $6300.
    lda #'N'
    sta $6300
    lda #'G'
    sta $6301
    lda #'0'
    sta $6302
    lda #'1'
    sta $6303
    lda #SCENE_COUNT
    sta $6304

    ; Trigger one VBlank PPU upload of the final scene's NT+ATTR strip.
    lda #$01
    sta ZP_UPLOAD
    lda #$80
    sta PPUCTRL

@idle:
    jmp @idle

; Return 16x16-aligned column in A for (ZP_COUNT, ZP_IDX).
get_place_col:
    lda ZP_COUNT
    cmp #$01
    beq @c1
    cmp #$02
    beq @c2
    ; count == 3 -> columns 6, 14, 22
    ldx ZP_IDX
    lda place_cols_3,x
    rts
@c2:
    ; count == 2 -> columns 8, 20
    ldx ZP_IDX
    lda place_cols_2,x
    rts
@c1:
    ; count == 1 -> column 14
    lda #14
    rts

place_cols_2:
    .byte 8, 20
place_cols_3:
    .byte 6, 14, 22

nmi_handler:
    pha
    txa
    pha
    lda ZP_UPLOAD
    beq @nmi_end
    lda #$00
    sta ZP_UPLOAD

    ; Upload 64 nametable bytes to $2180 (row 12-13) and 8 attr bytes to $23D8.
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$80
    sta PPUADDR
    ldx #$00
@up_nt:
    lda NT_BUF,x
    sta PPUDATA
    inx
    cpx #64
    bne @up_nt

    lda #$23
    sta PPUADDR
    lda #$D8
    sta PPUADDR
    ldx #$00
@up_at:
    lda ATTR_BUF,x
    sta PPUDATA
    inx
    cpx #8
    bne @up_at

    ; Confirm PPU upload completed at $6305.
    lda #$01
    sta $6305
@nmi_end:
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
