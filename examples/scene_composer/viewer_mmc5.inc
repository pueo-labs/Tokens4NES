; =============================================================================
; Pure-6502 MMC5 ExRAM Mode 1 Scene Viewer (#145)
; =============================================================================
; Demonstrates safe VBlank MMC5 ExRAM updates:
;   1. Switch $5104 to mode 2 ($02, ordinary CPU RAM) before reading/writing
;      $5C00-$5FFF during boot or inside NMI VBlank.
;   2. Switch $5104 back to mode 1 ($01, per-8x8 extended attributes) before
;      rendering resumes.
; Controls:
;   START  - apply next_frame_tiles live in VBlank (nametable + safe ExRAM write)
;   SELECT - toggle $5104 between mode 1 (8x8 extended) and mode 2 (16x16 fallback)
; =============================================================================
PPUCTRL       = $2000
PPUMASK       = $2001
PPUSTATUS     = $2002
PPUSCROLL     = $2005
PPUADDR       = $2006
PPUDATA       = $2007
JOY1          = $4016

MMC5_PRG_MODE = $5100
MMC5_CHR_MODE = $5101
MMC5_RAM_PRO1 = $5102
MMC5_RAM_PRO2 = $5103
MMC5_EXRAM_MD = $5104
MMC5_NT_MAP   = $5105
MMC5_RAM_BANK = $5113
MMC5_PRG_8000 = $5115
MMC5_PRG_C000 = $5117
MMC5_CHR_A7   = $5127
MMC5_CHR_B3   = $512B
MMC5_EXRAM    = $5C00
MMC5_EXSCRATCH = $5FC0

ZP_PTR           = $10  ; 2B general source/dest pointer
ZP_DST           = $12  ; 2B ExRAM destination pointer
ZP_PAD_CUR       = $14  ; current frame controller 1 bitmask
ZP_PAD_PREV      = $15  ; previous frame controller 1 bitmask
ZP_PAD_NEW       = $16  ; rising-edge buttons
ZP_EXRAM_OK      = $20  ; $01 after mode 2 ExRAM upload + readback + scratch check
ZP_RENDER_EXMODE = $21  ; active render $5104 mode ($01 = 8x8 ext attr, $02 = 16x16 fallback)
ZP_APPLY_DIRTY   = $22  ; $01 = apply next_frame_tiles at start of next VBlank
ZP_DIRTY_APPLIED = $23  ; count of applied dirty batches
ZP_TOGGLE_MODE   = $24  ; $01 = flip ZP_RENDER_EXMODE at start of next VBlank
ZP_EXSCRATCH_OK  = $25  ; $01 after mode 2 $5FC0-$5FFF scratch canary verified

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

    ; Initialize MMC5 (EWROM): PRG mode 1, 8 KiB CHR-ROM, horizontal mirroring.
    lda #$01
    sta MMC5_PRG_MODE
    lda #$00
    sta $5200
    sta $5204
    sta $5106
    sta $5107
    sta $5010
    sta $5015
    sta $5130
    sta MMC5_CHR_MODE
    sta MMC5_CHR_A7
    sta MMC5_CHR_B3
    sta MMC5_RAM_BANK
    lda #$02
    sta MMC5_RAM_PRO1
    lda #$01
    sta MMC5_RAM_PRO2
    lda #$50
    sta MMC5_NT_MAP
    lda #$FF
    sta MMC5_PRG_C000
    lda #$80
    sta MMC5_PRG_8000

    ; Safe ExRAM upload: switch $5104 to mode 2 (ordinary CPU R/W RAM) first.
    lda #$02
    sta MMC5_EXRAM_MD

    ; Copy 960 bytes of scene_exram to $5C00-$5FBF (3 * 256 + 192 bytes).
    lda #<scene_exram
    sta ZP_PTR
    lda #>scene_exram
    sta ZP_PTR+1
    lda #<MMC5_EXRAM
    sta ZP_DST
    lda #>MMC5_EXRAM
    sta ZP_DST+1
    ldx #3
    ldy #0
@ex_pg:
    lda (ZP_PTR),y
    sta (ZP_DST),y
    iny
    bne @ex_pg
    inc ZP_PTR+1
    inc ZP_DST+1
    dex
    bne @ex_pg
    ldy #0
@ex_tail:
    lda (ZP_PTR),y
    sta (ZP_DST),y
    iny
    cpy #192
    bne @ex_tail

    ; Verify ExRAM mode 2 readback on first and last extended-attribute bytes.
    lda MMC5_EXRAM
    cmp scene_exram
    bne @ex_skip_ok
    lda MMC5_EXRAM + 959
    cmp scene_exram + 959
    bne @ex_skip_ok
    lda #$01
    sta ZP_EXRAM_OK
@ex_skip_ok:

    ; Verify the unused 64-byte tail ($5FC0-$5FFF) works as scratch RAM in mode 2.
    lda #$A5
    sta MMC5_EXSCRATCH
    lda #$5A
    sta MMC5_EXSCRATCH + 63
    lda MMC5_EXSCRATCH
    cmp #$A5
    bne @ex_scratch_done
    lda MMC5_EXSCRATCH + 63
    cmp #$5A
    bne @ex_scratch_done
    lda #$01
    sta ZP_EXSCRATCH_OK
@ex_scratch_done:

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
    ldx #3
    ldy #0
@nam_pg:
    lda (ZP_PTR),y
    sta PPUDATA
    iny
    bne @nam_pg
    inc ZP_PTR+1
    dex
    bne @nam_pg
    ldy #0
@nam_tail:
    lda (ZP_PTR),y
    sta PPUDATA
    iny
    cpy #192
    bne @nam_tail

    ; Upload 64-byte fallback 16x16 attribute table (scene_atr) to $23C0.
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

    ; Switch $5104 to mode 1 ($01, per-8x8 extended attributes) before rendering.
    bit PPUSTATUS
@vw: bit PPUSTATUS
    bpl @vw
    lda #$01
    sta ZP_RENDER_EXMODE
    sta MMC5_EXRAM_MD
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
    txa
    pha
    tya
    pha

    ; 1. Apply queued second-frame dirty tile + ExRAM edits at start of VBlank.
    lda ZP_APPLY_DIRTY
    beq @chk_toggle
    lda #0
    sta ZP_APPLY_DIRTY
    .if ::SCENE_DIRTY_COUNT > 0
        bit PPUSTATUS
        ldx #0
    @dirty_nt:
        lda scene_dirty_nt_hi,x
        sta PPUADDR
        lda scene_dirty_nt_lo,x
        sta PPUADDR
        lda scene_dirty_tile,x
        sta PPUDATA
        inx
        cpx #::SCENE_DIRTY_COUNT
        bne @dirty_nt

        ; Safe VBlank ExRAM update: switch $5104 -> mode 2, write $5C00+, restore mode 1.
        lda #$02
        sta MMC5_EXRAM_MD
        ldx #0
        ldy #0
    @dirty_ex:
        lda scene_dirty_ex_lo,x
        sta ZP_DST
        lda scene_dirty_ex_hi,x
        sta ZP_DST+1
        lda scene_dirty_ex_val,x
        sta (ZP_DST),y
        inx
        cpx #::SCENE_DIRTY_COUNT
        bne @dirty_ex
        lda ZP_RENDER_EXMODE
        sta MMC5_EXRAM_MD
        inc ZP_DIRTY_APPLIED
    .endif

@chk_toggle:
    lda ZP_TOGGLE_MODE
    beq @finish_ppu
    lda #0
    sta ZP_TOGGLE_MODE
    lda ZP_RENDER_EXMODE
    eor #$03                    ; flip $01 <-> $02
    sta ZP_RENDER_EXMODE
    sta MMC5_EXRAM_MD

@finish_ppu:
    bit PPUSTATUS
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$80
    sta PPUCTRL

    ; 2. Read Controller 1 after all PPU/ExRAM writes are complete.
    lda #1
    sta JOY1
    lda #0
    sta JOY1
    ldx #8
    lda #0
    sta ZP_PAD_CUR
@pad_lp:
    lda JOY1
    lsr a
    rol ZP_PAD_CUR
    dex
    bne @pad_lp

    lda ZP_PAD_PREV
    eor #$FF
    and ZP_PAD_CUR
    sta ZP_PAD_NEW
    lda ZP_PAD_CUR
    sta ZP_PAD_PREV

    ; START ($10) queues one-shot second-frame dirty update for next VBlank.
    lda ZP_PAD_NEW
    and #$10
    beq @chk_sel
    lda ZP_DIRTY_APPLIED
    bne @chk_sel
    lda #$01
    sta ZP_APPLY_DIRTY
@chk_sel:
    ; SELECT ($20) toggles $5104 between mode 1 (8x8) and mode 2 (16x16 fallback).
    lda ZP_PAD_NEW
    and #$20
    beq @nmi_done
    lda #$01
    sta ZP_TOGGLE_MODE

@nmi_done:
    pla
    tay
    pla
    tax
    pla
    rti

irq_handler:
    rti
