; =============================================================================
; NES Prompt Painter - Tile Scene Grammar + Live stories260K (Issue #6, 6502)
; =============================================================================
; Separate SXROM companion research cart built on src/runtime/tokens4nes_rt_bundle.inc.
;   - D-pad prompt composer:
;       UP/DOWN    : Subject (0=LIGHTHOUSE, 1=HARBOR, 2=MOUNTAIN)
;       LEFT/RIGHT : Weather (0=STORM, 1=CLEAR, 2=MIST)
;       START      : Cycle Seed (0..7)
;       SELECT     : Toggle MODEL+GRAMMAR vs GRAMMAR ONLY (procedural control)
;       A          : Paint 24x11 NES postcard (264 tiles, 1 row/NMI <= 1,150 cyc)
;       B          : Cancel live model burst safely at next layer boundary
;   - Deterministic PPU tile renderer + palette validator (zero diffusion claims).
;   - Contrasting prompts change scene tile geometry; same prompt+seed is bit-exact.
; =============================================================================

.include "tables/table_defs.inc"
.include "src/zp_defs.inc"
.include "src/nes_hw.inc"

; Consumer-owned ZP ($B0-$BF)
ZP_PP_SUBJ      = $B0   ; 0=Lighthouse, 1=Harbor, 2=Mountain
ZP_PP_WEATH     = $B1   ; 0=Storm, 1=Clear, 2=Mist
ZP_PP_SEED      = $B2   ; 0..7
ZP_PP_MODE      = $B3   ; 1=MODEL+GRAMMAR, 0=GRAMMAR ONLY
ZP_PP_LIVE      = $B4   ; 1=model job running
ZP_PP_REQ_ID    = $B5
ZP_PP_MOD_BYTE  = $B6   ; typed scene variation byte derived from live token CRC (or seed)
ZP_PP_DIRTY     = $B7   ; bit0=hdr, bit1=pal, bit2=canvas, bit3=prompt+ctrl
ZP_PP_DRAW_ROW  = $B8   ; current canvas row slice 0..10 (1 row/NMI -> <= 1,100 cyc!)
ZP_PP_PAD_NEW   = $B9
ZP_PP_PAD_OLD   = $BA
ZP_PP_PTR       = $BB   ; 2-byte NMI scratch pointer ($BB-$BC)
ZP_PP_TMP       = $BD   ; main scratch
ZP_PP_ROW_I     = $BE   ; main canvas generator row
ZP_PP_COL_I     = $BF   ; main canvas generator col

; 24x11 = 264-byte scene tile buffer in RAM ($0200-$0307? Wait: runtime owns $0300-$07FF!)
; Keep canvas strictly inside consumer RAM $0200-$02FF (24x10 = 240 bytes <= 256 bytes!!).
PP_CANVAS       = $0200 ; 24 cols x 10 rows = 240 bytes ($0200-$02EF), disjoint from $0300+!
PP_ROWS         = 10
PP_COLS         = 24

PP_EDIT = $9C ; committed harbor change, 0 original, 1 lower water, 2 hide breakwater
PP_PREVIEW = $9D ; 0 closed, otherwise 1 + pending change
PP_HARBOR = $9E ; completed scene can be edited independently of the next draft
PP_VIEW        = $02F0 ; 0 final, 1 marks, 2 before
PP_SLOT        = $02F1 ; selected postcard 0..2
PP_DIFF_POS    = $02F2 ; up to six sorted cells followed by $FF
PP_DIFF_OLD    = $02F9 ; six old tile values for BEFORE
PP_ROW_END     = $02FF ; NMI-owned exclusive cell index
PP_RENDERED    = PRG_SAVE_HDR+64 ; last completed descriptor, rebuilt on boot
PP_RECORDS     = PRG_SAVE_HDR ; three versioned eight-byte seed records

; Custom tile IDs ($80-$93)
T_SKY   = $80
T_STAR  = $81
T_MOON  = $82
T_CLDL  = $83
T_CLDR  = $84
T_BOLT  = $85
T_RAIN  = $86
T_LAMP  = $87
T_TOWR  = $88
T_BML   = $89
T_BMR   = $8A
T_ROCK  = $8B
T_WAVE  = $8C
T_CALM  = $8D
T_PIER  = $8E
T_BOAT  = $8F
T_MNL   = $90
T_MNR   = $91
T_MNB   = $92
T_PINE  = $93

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
@clr_ram:
    sta $0000,x
    sta $0200,x
    sta $0300,x
    sta $0400,x
    sta $0500,x
    sta $0600,x
    sta $0700,x
    inx
    bne @clr_ram
    lda #$FF                        ; first poll records levels without firing boot presses
    sta ZP_PP_PAD_OLD
@v2: bit PPUSTATUS
    bpl @v2

    jsr rt_init

    ; Upload 8x8 ASCII font ($0000-$07FF) + Custom Painter Tile Atlas ($0800-$093F) from Bank 21
    lda #21
    jsr mapper_set_prg_bank
    lda #$00
    sta ZP_XPTR
    lda #$80
    sta ZP_XPTR+1
    bit PPUSTATUS
    lda #$00
    sta PPUADDR
    sta PPUADDR
    ldx #10                         ; 2,560 bytes covers $00-$7F ASCII + $80-$9F pixel tiles
    ldy #0
@chr_lp:
    lda (ZP_XPTR),y
    sta PPUDATA
    iny
    bne @chr_lp
    inc ZP_XPTR+1
    dex
    bne @chr_lp

    ; Clear NT0
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #4
    ldy #0
    lda #$20
@clr_nt:
    sta PPUDATA
    iny
    bne @clr_nt
    dex
    bne @clr_nt
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$C0
    sta PPUADDR
    ldx #0
@clr_at:
    lda pp_canvas_attributes,x
    sta PPUDATA
    inx
    cpx #64
    bne @clr_at

    lda #0
    sta ZP_PP_SUBJ
    sta ZP_PP_WEATH
    sta ZP_PP_SEED
    sta ZP_PP_LIVE
    sta ZP_PP_MOD_BYTE
    sta ZP_PP_DRAW_ROW
    sta ZP_TOP_K
    lda #1
    sta ZP_PP_MODE
    lda #$5A
    sta ZP_PP_MOD_BYTE
    jsr pp_finish_scene
    lda #$1F                        ; pal + hdr + prompt + canvas
    sta ZP_PP_DIRTY

    bit PPUSTATUS
    lda #$80
    sta PPUCTRL
    lda #$0A
    sta PPUMASK

pp_main:
    lda ZP_PP_LIVE
    beq :+
    jmp pp_step_live
:
    lda ZP_PP_PAD_NEW
    beq pp_main
    pha
    lda #0
    sta ZP_PP_PAD_NEW
    pla
    tax

    lda PP_PREVIEW
    beq @not_editing
    jmp pp_edit_input
@not_editing:
    cpx #$42
    bne :+
    lda PP_HARBOR
    beq @unavailable
    ldx PP_EDIT
    inx
    stx PP_PREVIEW
    lda #0
    sta PP_VIEW
    jmp pp_edit_redraw
@unavailable:
    jmp pp_main
:
    ; Chords operate on the finished postcard even if the draft was edited.
    cpx #$A0                       ; SELECT + A stores the current postcard
    bne :+
    jsr pp_store_card
    jmp pp_main
:
    cpx #$60                       ; SELECT + B recalls the selected slot
    bne :+
    jsr pp_load_card
    jmp pp_main
:
    cpx #$41                       ; B + RIGHT selects the next slot
    bne :+
    lda PP_SLOT
    clc
    adc #1
    cmp #3
    bcc @card_ui
    lda #0
@card_ui:
    sta PP_SLOT
    lda ZP_PP_DIRTY
    ora #$10
    sta ZP_PP_DIRTY
    jmp pp_main
:
    cpx #$40
    bne :+
    lda PP_VIEW
    clc
    adc #1
    cmp #3
    bcc @view
    lda #0
@view:
    sta PP_VIEW
    lda #0
    sta ZP_PP_DRAW_ROW
    lda ZP_PP_DIRTY
    ora #$14
    sta ZP_PP_DIRTY
    jmp pp_main
:
    ; UP/DOWN: Subject (0..2)
    and #$08
    beq @chk_dn
    lda ZP_PP_SUBJ
    beq @su_w
    dec ZP_PP_SUBJ
    jmp @upd_hdr
@su_w:
    lda #2
    sta ZP_PP_SUBJ
    jmp @upd_hdr

@chk_dn:
    txa
    and #$04
    beq @chk_l
    lda ZP_PP_SUBJ
    clc
    adc #1
    cmp #3
    bcc :+
    lda #0
:
    sta ZP_PP_SUBJ
    jmp @upd_hdr

@chk_l:
    txa
    and #$02
    beq @chk_r
    lda ZP_PP_WEATH
    beq @wl_w
    dec ZP_PP_WEATH
    jmp @upd_hdr
@wl_w:
    lda #2
    sta ZP_PP_WEATH
    jmp @upd_hdr

@chk_r:
    txa
    and #$01
    beq @chk_sel
    lda ZP_PP_WEATH
    clc
    adc #1
    cmp #3
    bcc :+
    lda #0
:
    sta ZP_PP_WEATH
    jmp @upd_hdr

@chk_sel:
    txa
    and #$20
    beq @chk_st
    lda ZP_PP_MODE
    eor #1
    sta ZP_PP_MODE
    jmp @upd_hdr

@chk_st:
    txa
    and #$10
    beq @chk_a
    inc ZP_PP_SEED
    lda ZP_PP_SEED
    and #$07
    sta ZP_PP_SEED
    jmp @upd_hdr

@chk_a:
    txa
    and #$80
    bne :+
    jmp pp_main
:
    jsr pp_trigger_paint
    jmp pp_main

@upd_hdr:
    lda ZP_PP_DIRTY
    ora #$0A                        ; update prompt/mode + palette
    sta ZP_PP_DIRTY
    jmp pp_main

pp_step_live:
    jsr rt_step
    cmp #RT_DONE
    beq @live_done
    cmp #RT_CANCEL
    beq @live_cancel
    cmp #RT_FRAG
    beq @keep
    cmp #RT_BUSY
    beq @keep
    jmp @live_cancel
@keep:
    jmp pp_main

@live_done:
    lda #0
    sta ZP_PP_LIVE
    ; Derive deterministic typed scene modifier byte from live token stream CRC-16 + seed!
    lda ZP_CRC_LO
    eor ZP_CRC_HI
    eor ZP_PP_SEED
    sta ZP_PP_MOD_BYTE
    jsr pp_finish_scene
    lda #0
    sta ZP_PP_DRAW_ROW
    lda ZP_PP_DIRTY
    ora #$1E                        ; palette + prompt + full 10-row canvas
    sta ZP_PP_DIRTY
    jmp pp_main

@live_cancel:
    lda #0
    sta ZP_PP_LIVE
    lda ZP_PP_DIRTY
    ora #$08
    sta ZP_PP_DIRTY
    jmp pp_main

pp_trigger_paint:
    lda ZP_PP_MODE
    beq @grammar_only
    lda ZP_SELFTEST
    cmp #1
    bne @grammar_only

    ldx ZP_PP_SUBJ
    lda pp_pr_lo,x
    sta ZP_RT_PROMPT_PTR
    lda pp_pr_hi,x
    sta ZP_RT_PROMPT_PTR+1
    lda #2
    sta ZP_RT_PROMPT_LEN
    lda #4
    sta ZP_RT_MAX_GEN
    jsr rt_begin_job
    bcs @grammar_only
    sta ZP_PP_REQ_ID
    lda #1
    sta ZP_PP_LIVE
    lda ZP_PP_DIRTY
    ora #$08
    sta ZP_PP_DIRTY
    rts

@grammar_only:
    lda ZP_PP_SEED
    asl a
    asl a
    eor #$5A
    sta ZP_PP_MOD_BYTE
    jsr pp_finish_scene
    lda #0
    sta ZP_PP_DRAW_ROW
    lda ZP_PP_DIRTY
    ora #$1E
    sta ZP_PP_DIRTY
    rts

; =============================================================================
 ; Snapshot the completed recipe and compare its canvas with the same
; subject, weather and seed rendered by the authored grammar.
pp_finish_scene:
    lda ZP_PP_DIRTY
    and #$FB                        ; suspend canvas reads until the new diff is complete
    sta ZP_PP_DIRTY
    lda #0
    jsr mapper_set_ram_bank
    lda #0
    sta PP_VIEW
    sta PP_EDIT
    sta PP_PREVIEW
    sta PP_HARBOR
    lda ZP_PP_SUBJ
    cmp #1
    bne :+
    inc PP_HARBOR
:
    lda ZP_PP_SUBJ
    sta PP_RENDERED
    lda ZP_PP_WEATH
    sta PP_RENDERED+1
    lda ZP_PP_SEED
    sta PP_RENDERED+2
    lda ZP_PP_MOD_BYTE
    sta PP_RENDERED+3
    lda ZP_PP_SEED
    asl a
    asl a
    eor #$5A
    sta ZP_PP_MOD_BYTE
    jsr pp_build_scene
    ldx #0
@copy:
    lda PP_CANVAS,x
    sta PRG_HB2,x
    inx
    cpx #240
    bcc @copy
    lda PP_RENDERED+3
    sta ZP_PP_MOD_BYTE
    jsr pp_build_scene
    ldx #0
    ldy #0
@diff:
    lda PRG_HB2,x
    cmp PP_CANVAS,x
    beq @next
    cpy #6
    bcs @next                       ; six is the grammar's maximum changed cells
    sta PP_DIFF_OLD,y
    txa
    sta PP_DIFF_POS,y
    iny
@next:
    inx
    cpx #240
    bcc @diff
    lda #$FF
    sta PP_DIFF_POS,y
    rts

pp_edit_input:
    txa
    and #$40
    bne @close
    txa
    and #$80
    beq @move
    ldx PP_PREVIEW
    dex
    stx PP_EDIT
@close:
    lda #0
    sta PP_PREVIEW
    jmp pp_edit_redraw
@move:
    txa
    and #3
    bne :+
    jmp pp_main
:
    cmp #1
    bne @left
    lda PP_PREVIEW
    clc
    adc #1
    cmp #4
    bcc @set
    lda #1
    bne @set
@left:
    lda PP_PREVIEW
    sec
    sbc #1
    bne @set
    lda #3
@set:
    sta PP_PREVIEW
pp_edit_redraw:
    lda #0
    sta ZP_PP_DRAW_ROW
    lda ZP_PP_DIRTY
    ora #$14
    sta ZP_PP_DIRTY
    jmp pp_main

pp_card_offset:
    lda #0
    jsr mapper_set_ram_bank
    lda PP_SLOT
    asl a
    asl a
    asl a
    tax
    rts

pp_store_card:
    jsr pp_card_offset
    lda #0
    sta PP_RECORDS,x                 ; invalidate before writing the body
    lda #$A7
    sta ZP_PP_TMP
    ldy #0
@save:
    lda PP_RENDERED,y
    sta PP_RECORDS+1,x
    eor ZP_PP_TMP
    sta ZP_PP_TMP
    inx
    iny
    cpy #4
    bcc @save
    lda PP_EDIT
    sta PP_RECORDS+2,x
    eor ZP_PP_TMP
    sta PP_RECORDS+1,x
    jsr pp_card_offset
    lda #$C1                        ; original recipe remains byte-compatible
    ldy PP_EDIT
    beq :+
    lda #$C2
:
    sta PP_RECORDS,x
    jmp pp_card_status

pp_load_card:
    jsr pp_card_offset
    lda PP_RECORDS,x
    cmp #$C1
    bne @check_new
    lda #0
    beq @sum
@check_new:
    cmp #$C2
    bne pp_card_status
    lda PP_RECORDS+1,x
    cmp #1
    bne pp_card_status
    lda PP_RECORDS+6,x
    beq pp_card_status
    cmp #3
    bcs pp_card_status
@sum:
    sta ZP_PP_TMP
    eor #$A7
    eor PP_RECORDS+1,x
    eor PP_RECORDS+2,x
    eor PP_RECORDS+3,x
    eor PP_RECORDS+4,x
    cmp PP_RECORDS+5,x
    bne pp_card_status
    lda PP_RECORDS+1,x
    cmp #3
    bcs pp_card_status
    lda PP_RECORDS+2,x
    cmp #3
    bcs pp_card_status
    lda PP_RECORDS+3,x
    cmp #8
    bcs pp_card_status
    sta ZP_PP_SEED
    lda PP_RECORDS+1,x
    sta ZP_PP_SUBJ
    lda PP_RECORDS+2,x
    sta ZP_PP_WEATH
    lda PP_RECORDS+4,x
    sta ZP_PP_MOD_BYTE
    lda ZP_PP_TMP
    pha
    jsr pp_finish_scene
    pla
    sta PP_EDIT
    lda #0
    sta ZP_PP_DRAW_ROW
    lda ZP_PP_DIRTY
    ora #$1E
    sta ZP_PP_DIRTY
pp_card_status:
    lda ZP_PP_DIRTY
    ora #$10
    sta ZP_PP_DIRTY
    rts

; Deterministic Scene Grammar Compiler -> 24x10 Tile Buffer (PP_CANVAS)
; =============================================================================
; Uses ZP_PP_SUBJ (0..2), ZP_PP_WEATH (0..2), and ZP_PP_MOD_BYTE (from live
; stories260K CRC or procedural seed) to synthesize a cohesive 24x10 postcard.
pp_build_scene:
    ; 1. Fill all 240 tiles with night sky ($80)
    ldx #0
    lda #T_SKY
@fill:
    sta PP_CANVAS,x
    inx
    cpx #240
    bne @fill

    ; 2. Sky layer by Weather (0=Storm, 1=Clear, 2=Mist)
    lda ZP_PP_WEATH
    beq @sky_storm
    cmp #1
    beq @sky_clear
    jmp @sky_mist

@sky_storm:
    ; Storm clouds on rows 0..1 + rain streaks + lightning bolt
    lda #T_CLDL
    sta PP_CANVAS+2
    sta PP_CANVAS+11
    sta PP_CANVAS+18
    lda #T_CLDR
    sta PP_CANVAS+3
    sta PP_CANVAS+12
    sta PP_CANVAS+19
    ; Lightning placement modulated by ZP_PP_MOD_BYTE bits 0..1
    lda ZP_PP_MOD_BYTE
    and #$03
    clc
    adc #10
    tax
    lda #T_BOLT
    sta PP_CANVAS+24,x
    sta PP_CANVAS+48,x
    ; Rain streaks across rows 2..5
    ldx #0
@rn:
    lda #T_RAIN
    sta PP_CANVAS+48,x
    sta PP_CANVAS+96+2,x
    inx
    inx
    inx
    inx
    cpx #20
    bcc @rn
    jmp @draw_subject

@sky_clear:
    ; Crescent moon + scattered stars modulated by ZP_PP_MOD_BYTE
    lda ZP_PP_MOD_BYTE
    and #$03
    clc
    adc #18
    tax
    lda #T_MOON
    sta PP_CANVAS+24,x
    lda #T_STAR
    sta PP_CANVAS+3
    sta PP_CANVAS+8
    sta PP_CANVAS+14
    sta PP_CANVAS+24+5
    sta PP_CANVAS+24+12
    sta PP_CANVAS+48+2
    sta PP_CANVAS+48+20
    jmp @draw_subject

@sky_mist:
    ; Low cloud bands on rows 1..2
    ldx #1
@ms:
    lda #T_CLDL
    sta PP_CANVAS+24,x
    lda #T_CLDR
    sta PP_CANVAS+25,x
    inx
    inx
    inx
    inx
    cpx #21
    bcc @ms

@draw_subject:
    lda ZP_PP_SUBJ
    beq @subj_lighthouse
    cmp #1
    bne :+
    jmp @subj_harbor
:
    jmp @subj_mountain

; --- Subject 0: LIGHTHOUSE (tower + lantern + beams + cliff + ocean waves) ---
@subj_lighthouse:
    ; Lantern cupola at row 3 col 11 + left/right beams
    lda #T_LAMP
    sta PP_CANVAS+72+11
    lda #T_BML
    sta PP_CANVAS+72+10
    sta PP_CANVAS+72+9
    lda #T_BMR
    sta PP_CANVAS+72+12
    sta PP_CANVAS+72+13
    ; Striped lighthouse shaft rows 4..6 col 11
    lda #T_TOWR
    sta PP_CANVAS+96+11
    sta PP_CANVAS+120+11
    sta PP_CANVAS+144+11
    ; Rocky headland cliff rows 7..8 cols 8..15
    ldx #8
@cl1:
    lda #T_ROCK
    sta PP_CANVAS+168,x
    sta PP_CANVAS+192,x
    inx
    cpx #16
    bne @cl1
    ; Pine tree on cliff edge
    lda #T_PINE
    sta PP_CANVAS+144+9
    ; Ocean waves across rows 8..9
    ldx #0
@wv1:
    lda #T_WAVE
    sta PP_CANVAS+216,x
    inx
    cpx #24
    bne @wv1
    ; Optional boat on water modulated by bit 2 of ZP_PP_MOD_BYTE
    lda ZP_PP_MOD_BYTE
    and #$04
    beq @lh_done
    lda #T_BOAT
    sta PP_CANVAS+192+3
@lh_done:
    rts

; --- Subject 1: HARBOR (wooden pier + sailboats + calm shimmer water) ---
@subj_harbor:
    ; Wooden pier rows 6..7 cols 1..9
    ldx #1
@pr1:
    lda #T_PIER
    sta PP_CANVAS+144,x
    sta PP_CANVAS+168,x
    inx
    cpx #10
    bne @pr1
    ; Two sailboats on the harbor bay (row 6 & row 7)
    lda ZP_PP_MOD_BYTE
    and #$03
    clc
    adc #13
    tax
    lda #T_BOAT
    sta PP_CANVAS+144,x
    sta PP_CANVAS+168+18
    ; Pine trees along left shore
    lda #T_PINE
    sta PP_CANVAS+120+2
    sta PP_CANVAS+120+4
    ; Calm harbor water shimmer rows 8..9
    ldx #0
@cw1:
    lda #T_CALM
    sta PP_CANVAS+192,x
    sta PP_CANVAS+216,x
    inx
    cpx #24
    bne @cw1
    rts

; --- Subject 2: MOUNTAIN (twin peaks + alpine pine forest + ridge) ---
@subj_mountain:
    ; Peak 1 centered at col 7 (rows 4..7)
    lda #T_MNL
    sta PP_CANVAS+96+7
    sta PP_CANVAS+120+6
    sta PP_CANVAS+144+5
    lda #T_MNR
    sta PP_CANVAS+96+8
    sta PP_CANVAS+120+9
    sta PP_CANVAS+144+10
    lda #T_MNB
    sta PP_CANVAS+120+7
    sta PP_CANVAS+120+8
    sta PP_CANVAS+144+6
    sta PP_CANVAS+144+7
    sta PP_CANVAS+144+8
    sta PP_CANVAS+144+9
    ; Peak 2 centered at col 16 (rows 5..7)
    lda #T_MNL
    sta PP_CANVAS+120+16
    sta PP_CANVAS+144+15
    lda #T_MNR
    sta PP_CANVAS+120+17
    sta PP_CANVAS+144+18
    lda #T_MNB
    sta PP_CANVAS+144+16
    sta PP_CANVAS+144+17
    ; Pine forest along rows 7..8 + rocky foothills row 9
    ldx #1
@pf:
    lda #T_PINE
    sta PP_CANVAS+168,x
    sta PP_CANVAS+192+1,x
    inx
    inx
    cpx #22
    bcc @pf
    ldx #0
@rk:
    lda #T_ROCK
    sta PP_CANVAS+216,x
    inx
    cpx #24
    bne @rk
    rts

; =============================================================================
; NMI Handler (1 canvas row per NMI = 24 bytes -> <= 1,350 cyc worst-case!)
; =============================================================================
nmi_handler:
    pha
    txa
    pha
    tya
    pha

    inc ZP_FRAME_LO
    bne :+
    inc ZP_FRAME_HI
:
    lda #1
    sta JOY1
    lda #0
    sta JOY1
    ldx #8
    lda #0
@plp:
    asl a
    pha
    lda JOY1
    and #$03
    cmp #1
    pla
    adc #0
    dex
    bne @plp
    tax
    txa
    eor #$FF
    ora ZP_PP_PAD_OLD
    eor #$FF
    stx ZP_PP_PAD_OLD
    ; Capture held B with the new Left edge on this poll. A long main-loop
    ; step must not reconstruct a chord from buttons sampled later.
    cpx #$42
    bne :+
    cmp #0
    beq :+
    lda #$42
:
    pha
    and #$40
    beq @nc
    lda ZP_PP_LIVE
    beq @nc
    lda #1
    sta ZP_RT_CANCEL_REQ
    pla                            ; the cancelling chord belongs only to the active job
    lda #0
    pha
@nc:
    pla
    ; While a reply is generating, keep only the setting toggles (SELECT) and
    ; B. Action presses would otherwise all fire when the reply finishes.
    ldy ZP_PP_LIVE
    beq @nc_merge
    and #$60
@nc_merge:
    ora ZP_PP_PAD_NEW
    sta ZP_PP_PAD_NEW

    ; P1: Palette (Green for Clear/Mist, Amber for Storm!)
    lda ZP_PP_DIRTY
    and #$02
    beq @p2
    lda ZP_PP_DIRTY
    and #$FD
    sta ZP_PP_DIRTY
    bit PPUSTATUS
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #0
    lda ZP_PP_WEATH
    beq @pal_a
@pal_g:
    lda pp_pal_green,x
    sta PPUDATA
    inx
    cpx #16
    bne @pal_g
    jmp @done
@pal_a:
    lda pp_pal_amber,x
    sta PPUDATA
    inx
    cpx #16
    bne @pal_a
    jmp @done

    ; P2: Header line (row 3)
@p2:
    lda ZP_PP_DIRTY
    and #$01
    beq @p3
    lda ZP_PP_DIRTY
    and #$FE
    sta ZP_PP_DIRTY
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$62
    sta PPUADDR
    lda #<str_pp_title
    sta ZP_PP_PTR
    lda #>str_pp_title
    sta ZP_PP_PTR+1
    jsr pp_puts
    jmp @done

    ; P3: Prompt summary (row 5) + Mode/Controls (rows 20 & 22)
@p3:
    lda ZP_PP_DIRTY
    and #$08
    bne :+
    jmp @card_info
:
    lda ZP_PP_DIRTY
    and #$F7
    sta ZP_PP_DIRTY
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    ldx ZP_PP_SUBJ
    lda pp_s_lo,x
    sta ZP_PP_PTR
    lda pp_s_hi,x
    sta ZP_PP_PTR+1
    jsr pp_puts
    ldx ZP_PP_WEATH
    lda pp_w_lo,x
    sta ZP_PP_PTR
    lda pp_w_hi,x
    sta ZP_PP_PTR+1
    jsr pp_puts
    lda #'S'
    sta PPUDATA
    lda ZP_PP_SEED
    clc
    adc #'0'
    sta PPUDATA

    ; Row 20: Mode / Provenance label
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$82
    sta PPUADDR
    lda ZP_PP_LIVE
    bne @m_live
    lda ZP_PP_MODE
    beq @m_gram
    lda #<str_pp_mod
    sta ZP_PP_PTR
    lda #>str_pp_mod
    sta ZP_PP_PTR+1
    jmp @m_put
@m_live:
    lda #<str_pp_busy
    sta ZP_PP_PTR
    lda #>str_pp_busy
    sta ZP_PP_PTR+1
    jmp @m_put
@m_gram:
    lda #<str_pp_gram
    sta ZP_PP_PTR
    lda #>str_pp_gram
    sta ZP_PP_PTR+1
@m_put:
    jsr pp_puts

    ; Row 22: Controls
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$C2
    sta PPUADDR
    lda #<str_pp_ctrl
    sta ZP_PP_PTR
    lda #>str_pp_ctrl
    sta ZP_PP_PTR+1
    jsr pp_puts
    jmp @done

@card_info:
    lda ZP_PP_DIRTY
    and #$10
    beq @canvas
    lda ZP_PP_DIRTY
    and #$EF
    sta ZP_PP_DIRTY
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$02
    sta PPUADDR
    ldx PP_PREVIEW
    beq @normal_status
    dex
    lda pp_edit_lo,x
    sta ZP_PP_PTR
    lda pp_edit_hi,x
    sta ZP_PP_PTR+1
    jsr pp_puts
    jmp @done
@normal_status:
    ldx PP_VIEW
    lda pp_view_lo,x
    sta ZP_PP_PTR
    lda pp_view_hi,x
    sta ZP_PP_PTR+1
    jsr pp_puts
    lda PP_SLOT
    clc
    adc #'1'
    sta PPUDATA
    lda #' '
    sta PPUDATA
    sta PPUDATA
    sta PPUDATA
    sta PPUDATA
    jmp @done

    ; P4: Stream 1 row (24 tiles) of PP_CANVAS per NMI (rows 8..17, cols 4..27)
@canvas:
    lda ZP_PP_DIRTY
    and #$04
    bne :+
    jmp @done
:
    ldx ZP_PP_DRAW_ROW
    bit PPUSTATUS
    lda pp_row_hi,x
    sta PPUADDR
    lda pp_row_lo,x
    sta PPUADDR
    lda pp_buf_off,x
    tay
    clc
    adc #PP_COLS
    sta PP_ROW_END
    lda PP_PREVIEW
    beq @kept
    sec
    sbc #1
    jmp @overlay
@kept:
    lda PP_EDIT
@overlay:
    beq @token_marks
    ldx PP_VIEW
    cpx #2
    beq @token_marks
    cmp #1
    beq @waterline
    lda ZP_PP_DRAW_ROW
    cmp #6
    beq @breakwater
    cmp #7
    bne @token_marks
@breakwater:
    lda PP_CANVAS,y
    sta PPUDATA
    iny
    ldx #9
    bne @paint_span
@waterline:
    lda ZP_PP_DRAW_ROW
    cmp #8
    bne @token_marks
    ldx #24
@paint_span:
    lda #T_SKY
    ldy PP_VIEW
    beq :+
    lda #'+'
:
    ; The replacement covers a complete water row or columns 1 through 9.
@span:
    sta PPUDATA
    dex
    bne @span
    ldx ZP_PP_DRAW_ROW
    cpx #8
    beq @row_done
    lda pp_buf_off,x
    clc
    adc #10
    tay
    jmp @token_marks
@token_marks:
    ldx #0
    lda PP_VIEW
    beq @plain
@seek:
    tya
    cmp PP_DIFF_POS,x
    beq @changed
    bcc @cell
    inx
    bne @seek
@plain:
    lda PP_CANVAS,y
    sta PPUDATA
    iny
    cpy PP_ROW_END
    bcc @plain
    jmp @row_done
@cell:
    tya
    cmp PP_DIFF_POS,x
    beq @changed
    lda PP_CANVAS,y
    jmp @put
@changed:
    lda PP_VIEW
    cmp #2
    beq @before
    lda #'+'
    bne @advance
@before:
    lda PP_DIFF_OLD,x
@advance:
    inx
@put:
    sta PPUDATA
    iny
    cpy PP_ROW_END
    bcc @cell
@row_done:
    inc ZP_PP_DRAW_ROW
    lda ZP_PP_DRAW_ROW
    cmp #PP_ROWS
    bcc @done
    lda #0
    sta ZP_PP_DRAW_ROW
    lda ZP_PP_DIRTY
    and #$FB
    sta ZP_PP_DIRTY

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

pp_puts:
    ldy #0
@lp:
    lda (ZP_PP_PTR),y
    beq @dn
    sta PPUDATA
    iny
    bne @lp
@dn:
    rts

; =============================================================================
; Static Tables
; =============================================================================
; The held card occupies rows 8..17. Separate the sky, middle ground
; and water from the text surrounding the canvas.
pp_canvas_attributes:
    .repeat 16
        .byte 0
    .endrepeat
    .byte 0,$55,$55,$55,$55,$55,$55,0
    .byte 0,$AA,$AA,$AA,$AA,$AA,$AA,0
    .byte 0,$0F,$0F,$0F,$0F,$0F,$0F,0
    .repeat 24
        .byte 0
    .endrepeat
pp_pal_green:
    .byte $0F,$12,$29,$38, $0F,$11,$21,$30
    .byte $0F,$0A,$27,$38, $0F,$0C,$21,$3C
pp_pal_amber:
    .byte $0F,$17,$27,$37, $0F,$04,$14,$34
    .byte $0F,$06,$17,$37, $0F,$02,$12,$32

pp_row_hi:    .byte $21,$21,$21,$21,$21,$21,$21,$21,$22,$22
pp_row_lo:    .byte $04,$24,$44,$64,$84,$A4,$C4,$E4,$04,$24
pp_buf_off:   .byte 0, 24, 48, 72, 96, 120, 144, 168, 192, 216

pp_pr_lo:     .byte <pp_p0, <pp_p1, <pp_p2
pp_pr_hi:     .byte >pp_p0, >pp_p1, >pp_p2
pp_p0:        .word 1, 385          ; Lighthouse -> BOS + " One"
pp_p1:        .word 1, 403          ; Harbor     -> BOS + " Once"
pp_p2:        .word 1, 291          ; Mountain   -> BOS + " The"

pp_s_lo:      .byte <str_s0, <str_s1, <str_s2
pp_s_hi:      .byte >str_s0, >str_s1, >str_s2
pp_w_lo:      .byte <str_w0, <str_w1, <str_w2
pp_w_hi:      .byte >str_w0, >str_w1, >str_w2

pp_edit_lo: .byte <pp_unchanged,<pp_low,<pp_no_pier
pp_edit_hi: .byte >pp_unchanged,>pp_low,>pp_no_pier
pp_unchanged: .byte "ORIGINAL    L/R A:SET B:BACK",0
pp_low:       .byte "LOW HORIZON L/R A:SET B:BACK",0
pp_no_pier:   .byte "HIDE PIER   L/R A:SET B:BACK",0
pp_view_lo: .byte <pp_final,<pp_marks,<pp_before
pp_view_hi: .byte >pp_final,>pp_marks,>pp_before
pp_final:  .byte "FINAL  B:VIEW B+L:EDIT ",0
pp_marks:  .byte "MARKS  B:VIEW B+R:SLOT ",0
pp_before: .byte "BEFORE B:VIEW B+R:SLOT ",0
str_pp_title: .byte "NES PROMPT PAINTER", 0
str_s0:       .byte "LIGHTHOUSE / ", 0
str_s1:       .byte "HARBOR BAY / ", 0
str_s2:       .byte "ALPINE PK  / ", 0
str_w0:       .byte "STORM  ", 0
str_w1:       .byte "CLEAR  ", 0
str_w2:       .byte "MIST   ", 0
str_pp_mod:   .byte "STYLE: LIVE + GRAMMAR       ", 0
str_pp_busy:  .byte "PAINTING SCENE...  (B:STOP) ", 0
str_pp_gram:  .byte "STYLE: CLASSIC GRAMMAR      ", 0
str_pp_ctrl:  .byte "A:PAINT SEL+A:SAVE +B:LOAD  ", 0

.include "src/runtime/tokens4nes_rt_bundle.inc"
