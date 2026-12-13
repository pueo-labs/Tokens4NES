; =============================================================================
; Midnight Desk - Compact Original-Character Chat Mode (Issue #10, 100% 6502)
; =============================================================================
; Standalone SXROM ROM built on src/runtime/tokens4nes_rt_bundle.inc.
;   - Deterministic host facts (HOST: MARA / 412KHZ) strictly separated from
;     generated text.
;   - 3 live stock-model quick-reply intents + 1 explicit unsupported request:
;       0: STORY STARTER  -> [LIVE] BOS + " Once"  (stories260K)
;       1: FRESH TITLE    -> [LIVE] BOS + " One"   (stories260K)
;       2: HOST TAKE      -> [LIVE] BOS + " She"   (stories260K)
;       3: WEATHER?       -> [AUTH] NO EXTERNAL FEED (bounded unsupported reply)
;   - Explicit turn numbering, [LIVE] vs [AUTH] tag, context meter (XX/84),
;     B layer-boundary cancel (0 stale output), START context reset, SELECT
;     MODEL ON/OFF toggle.
; =============================================================================

.include "tables/table_defs.inc"
.include "src/zp_defs.inc"
.include "src/nes_hw.inc"

; Consumer-owned ZP ($B0-$BF)
ZP_SC_CUR       = $B0   ; menu cursor 0..3
ZP_SC_MODEL_ON  = $B1   ; 1=ON, 0=OFF
ZP_SC_LIVE      = $B2   ; 1=active live job
ZP_SC_REQ_ID    = $B3
ZP_SC_TURN      = $B4   ; numbered turn counter (0..9)
ZP_SC_CTX_USED  = $B5   ; tokens used in current session (0..84)
ZP_SC_DIRTY     = $B6   ; bit0=hdr+m0..1, bit1=pal, bit2=clr_resp, bit3=m2..3, bit4=status+ctrl
ZP_SC_LAST_LIVE = $B7   ; 1=last reply was [LIVE], 0=[AUTH]
ZP_SC_COL       = $B8
ZP_SC_ROW       = $B9
ZP_SC_R_HEAD    = $BA
ZP_SC_R_TAIL    = $BB
ZP_SC_PAD_NEW   = $BC
ZP_SC_PAD_OLD   = $BD
ZP_SC_PTR       = $BE   ; 2-byte NMI scratch pointer ($BE-$BF)

SC_PLACE        = $67   ; current listener only: unknown, quay, hill, inn
SC_CALLSIGN     = $66   ; listener identity, independent of the story motif
SC_PREFIX_READY = $65   ; volatile: only a complete persona prefix may be reused
SC_PREFIX_LEN   = 3     ; BOS + "She said", shared by every live desk intent
SC_RING         = $C0   ; 64-byte ASCII ring buffer ($C0-$FF, unused by the runtime)
SC_MOTIF        = $60   ; player-pinned motif (0=BELL, 1=BOAT, 2=STAR, #26)
SC_MENU_OPEN    = $61   ; 0=Chat Desk, 1=START Desk Menu (never wipes on START!)
SC_MENU_CUR     = $62   ; Desk Menu cursor 0..3
SC_SAVE_ON      = $63   ; 0=volatile default, 1=remember motif+palette in MD01 SRAM
SC_PAL_AMBER    = $64   ; 0=phosphor green, 1=warm amber
ZP_ASSERT_FREE SC_MOTIF, 8, "Midnight Desk state $60-$67"
ZP_ASSERT_FREE SC_RING, 64, "Midnight Desk ring"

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
    sta ZP_SC_PAD_OLD
@v2: bit PPUSTATUS
    bpl @v2

    jsr rt_init
    jsr sc_sram_load
    jsr sc_cp_boot

.ifndef USE_MMC5
    ; Upload 8x8 ASCII font from Bank 21 -> CHR-RAM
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
    ldx #19                         ; font $0000-$0FFF, then Nib at $1000
    ldy #0
@chr_lp:
    lda (ZP_XPTR),y
    sta PPUDATA
    iny
    bne @chr_lp
    inc ZP_XPTR+1
    dex
    bne @chr_lp

.endif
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
    ldx #64
    lda #0
@clr_at:
    sta PPUDATA
    dex
    bne @clr_at

    ; Place the operator beside the bio while rendering is disabled.
    ldx #0
    ldy #$E0
@portrait:
    lda #$20
    sta PPUADDR
    lda sc_portrait_row,x
    sta PPUADDR
    sty PPUDATA
    iny
    sty PPUDATA
    iny
    sty PPUDATA
    iny
    inx
    cpx #3
    bne @portrait
    lda #0
    sta ZP_SC_CUR
    sta ZP_SC_LIVE
    sta ZP_SC_TURN
    sta ZP_SC_CTX_USED
    sta ZP_SC_LAST_LIVE
    sta ZP_TOP_K
    sta SC_MENU_OPEN
    sta SC_MENU_CUR
    lda #1
    sta ZP_SC_MODEL_ON
    lda #$3B                        ; pal + hdr/bio + opt0..1 + opt2..3 + status/ctrl
    sta ZP_SC_DIRTY

    bit PPUSTATUS
@vw: bit PPUSTATUS
    bpl @vw
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$88                        ; NMI on, sprites from the $1000 table
    sta PPUCTRL
    lda #$0A
    sta PPUMASK

sc_main:
    lda ZP_SC_LIVE
    beq :+
    jmp sc_step_live
:
    lda ZP_SC_PAD_NEW
    beq sc_main
    pha
    lda #0
    sta ZP_SC_PAD_NEW
    pla
    tax

    lda SC_MENU_OPEN
    beq @in_chat
    jmp sc_handle_menu

@in_chat:
    cpx #$40                        ; idle B changes listener callsign
    bne :+
    lda SC_CALLSIGN
    clc
    adc #1
    cmp #3
    bcc @call
    lda #0
@call:
    sta SC_CALLSIGN
    lda #0
    sta SC_PLACE
    sta ZP_SC_R_HEAD
    sta ZP_SC_R_TAIL
    lda ZP_SC_DIRTY
    ora #$04
    sta ZP_SC_DIRTY
    jsr sc_sram_sync
    jmp @bio
:
    ; UP ($08)
    txa
    and #$08
    beq @chk_dn
    lda ZP_SC_CUR
    beq @up_w
    dec ZP_SC_CUR
    jmp sc_ref_menu
@up_w:
    lda #3
    sta ZP_SC_CUR
    jmp sc_ref_menu

@chk_dn:
    txa
    and #$04
    beq @chk_lr
    inc ZP_SC_CUR
    lda ZP_SC_CUR
    cmp #4
    bcs :+
    jmp sc_ref_menu
:
    lda #0
    sta ZP_SC_CUR
    jmp sc_ref_menu

@chk_lr:
    ; LEFT/RIGHT ($02/$01): cycle pinned motif (0=BELL, 1=BOAT, 2=STAR, #26)
    txa
    and #$03
    beq @chk_sel
    lda SC_MOTIF
    clc
    adc #1
    cmp #3
    bcc :+
    lda #0
:
    sta SC_MOTIF
    jsr sc_sram_sync
@bio:
    lda ZP_SC_DIRTY
    ora #$01                        ; redraw header/motif bio bar
    sta ZP_SC_DIRTY
    jmp sc_main

@chk_sel:
    txa
    and #$20
    beq @chk_start
    lda ZP_SC_MODEL_ON
    eor #1
    sta ZP_SC_MODEL_ON
    lda ZP_SC_DIRTY
    ora #$10
    sta ZP_SC_DIRTY
    jmp sc_main

@chk_start:
    ; START ($10): Open safe Desk Menu (never silently wipes chat thread!)
    txa
    and #$10
    beq @chk_a
    lda #1
    sta SC_MENU_OPEN
    lda #0
    sta SC_MENU_CUR
    lda ZP_SC_DIRTY
    ora #$28                        ; draw Desk Menu items
    sta ZP_SC_DIRTY
    jmp sc_main

@chk_a:
    txa
    and #$80
    bne :+
    jmp sc_main
:
    jsr sc_submit_intent
    jmp sc_main

sc_handle_menu:
    ; B ($40) or START ($10): close Desk Menu safely without clearing anything
    txa
    and #$50
    beq @m_up
@m_close:
    lda #0
    sta SC_MENU_OPEN
    lda ZP_SC_DIRTY
    ora #$28
    sta ZP_SC_DIRTY
    jmp sc_main
@m_up:
    lda SC_MENU_OPEN
    cmp #2
    beq @vertical
    txa
    and #$01
    beq @vertical
    lda #2
    sta SC_MENU_OPEN
    lda SC_PLACE
    sta SC_MENU_CUR
    jmp sc_ref_menu
@vertical:
    txa
    and #$08
    beq @m_dn
    lda SC_MENU_CUR
    beq :+
    dec SC_MENU_CUR
    jmp sc_ref_menu
:
    lda #3
    sta SC_MENU_CUR
    jmp sc_ref_menu
@m_dn:
    txa
    and #$04
    beq @m_a
    inc SC_MENU_CUR
    lda SC_MENU_CUR
    cmp #4
    bcs :+
    jmp sc_ref_menu
:
    lda #0
    sta SC_MENU_CUR
    jmp sc_ref_menu
@m_a:
    txa
    and #$80
    bne :+
    jmp sc_main
:
    lda SC_MENU_OPEN
    cmp #2
    bne @desk_item
    lda SC_MENU_CUR
    sta SC_PLACE
    jsr sc_sram_sync
    lda #0
    sta ZP_SC_R_HEAD
    sta ZP_SC_R_TAIL
    sta SC_MENU_OPEN
    lda ZP_SC_DIRTY
    ora #$3D
    sta ZP_SC_DIRTY
    jmp sc_main
@desk_item:
    lda SC_MENU_CUR
    bne :+
    jmp @m_close
:
    cmp #1
    beq @m_save
    cmp #2
    beq @m_pal
    ; Item 3: Explicit Clear Thread
    lda #0
    sta ZP_SC_TURN
    sta ZP_SC_CTX_USED
    sta ZP_SC_R_HEAD
    sta ZP_SC_R_TAIL
    sta SC_MENU_OPEN
    sta SC_PLACE
    jsr sc_sram_sync
    lda ZP_SC_DIRTY
    ora #$3D                        ; clear reply + redraw chat + status
    sta ZP_SC_DIRTY
    jmp sc_main
@m_save:
    lda SC_SAVE_ON
    eor #1
    sta SC_SAVE_ON
    jsr sc_sram_sync
    lda ZP_SC_DIRTY
    ora #$29                        ; refresh menu + header SRAM badge
    sta ZP_SC_DIRTY
    jmp sc_main
@m_pal:
    lda SC_PAL_AMBER
    eor #1
    sta SC_PAL_AMBER
    jsr sc_sram_sync
    lda ZP_SC_DIRTY
    ora #$02
    sta ZP_SC_DIRTY
    jmp sc_main

sc_ref_menu:
    lda ZP_SC_DIRTY
    ora #$28                        ; redraw menu rows 0..1 ($20) and 2..3 ($08)
    sta ZP_SC_DIRTY
    jmp sc_main

sc_step_live:
    jsr rt_step
    pha
    lda ZP_POS
    cmp #SC_PREFIX_LEN
    bcc :+
    lda #1
    sta SC_PREFIX_READY
:
    pla
    cmp #RT_FRAG
    beq @frag
    cmp #RT_DONE
    beq @done
    cmp #RT_CANCEL
    beq @cancel
    cmp #RT_BUSY
    bne :+
    jmp sc_main
:
    jmp @cancel

@frag:
    lda ZP_SC_REQ_ID
    jsr rt_get_fragment
    beq :+
    jsr sc_emit_tok
:
    jmp sc_main

@done:
    lda ZP_SC_REQ_ID
    jsr rt_get_fragment
    beq :+
    jsr sc_emit_tok
:
    lda #0
    sta ZP_SC_LIVE
    ; Honest single-request token budget (#26): persona + suffix + 4 generated positions (not fake cumulative memory!)
    lda #(SC_PREFIX_LEN+1+4)
    sta ZP_SC_CTX_USED
    lda ZP_SC_DIRTY
    ora #$10
    sta ZP_SC_DIRTY
    jmp sc_main

@cancel:
    lda #0
    sta ZP_SC_LIVE
    sta ZP_SC_R_HEAD
    sta ZP_SC_R_TAIL
    lda ZP_SC_DIRTY
    ora #$14
    sta ZP_SC_DIRTY
    jmp sc_main

; Follow-up on a named place keeps the common persona and changes its last word.
sc_reply_index:
    lda ZP_SC_CUR
    cmp #1
    bne @motif
    ldx SC_PLACE
    beq @motif
    inx
    inx
    rts
@motif:
    clc
    adc SC_MOTIF
    cmp #3
    bcc :+
    sbc #3
:
    tax
    rts

sc_submit_intent:
    lda #0
    sta ZP_SC_COL
    sta ZP_SC_ROW
    sta ZP_SC_R_HEAD
    sta ZP_SC_R_TAIL
    inc ZP_SC_TURN
    lda ZP_SC_TURN
    cmp #10
    bcc :+
    lda #1
    sta ZP_SC_TURN
:
    lda ZP_SC_DIRTY
    ora #$14
    sta ZP_SC_DIRTY

    ; Intent 3 ("WEATHER?") is always an explicit bounded unsupported authored reply
    lda ZP_SC_CUR
    cmp #3
    beq @authored_reply
    lda ZP_SC_MODEL_ON
    beq @authored_reply
    lda ZP_SELFTEST
    cmp #1
    bne @authored_reply

    ; Live turn: motif genuinely conditions prompt index = (cur + motif) % 3 (#26)
    lda #1
    sta ZP_SC_LAST_LIVE
    lda #<str_tag_live
    sta ZP_XPTR
    lda #>str_tag_live
    sta ZP_XPTR+1
    jsr sc_push_str
    jsr sc_reply_index
    lda sc_pfx_lo,x
    sta ZP_XPTR
    lda sc_pfx_hi,x
    sta ZP_XPTR+1
    jsr sc_push_str

    jsr sc_reply_index
    lda sc_pr_lo,x
    sta ZP_RT_PROMPT_PTR
    lda sc_pr_hi,x
    sta ZP_RT_PROMPT_PTR+1
    lda #(SC_PREFIX_LEN+1)
    sta ZP_RT_PROMPT_LEN
    lda #4
    sta ZP_RT_MAX_GEN
    jsr rt_begin_job
    bcs @authored_reply
    sta ZP_SC_REQ_ID
.ifdef BAKED_PREFIX
    ; Poll B as a cancellation even on the first vblank of the ROM copy.
    lda #1
    sta ZP_SC_LIVE
.endif
    ; rt_begin_job has validated the full descriptor and reset per-turn state.
    ; Earlier KV positions are immutable during forward passes at later positions.
    lda SC_PREFIX_READY
.ifdef BAKED_PREFIX
    bne @resident
    jsr prefix_restore
    jmp @ready
@resident:
.else
    beq @ready
.endif
    lda #SC_PREFIX_LEN
    sta ZP_POS
@ready:
.ifndef BAKED_PREFIX
    lda #1
    sta ZP_SC_LIVE
.endif
    rts

@authored_reply:
    lda #0
    sta ZP_SC_LAST_LIVE
    sta ZP_SC_CTX_USED              ; honest: authored reply uses 0/84 model slots
    sta ZP_SC_R_HEAD
    sta ZP_SC_R_TAIL
    lda ZP_SC_CUR
    cmp #3
    beq @auth_unsp
    cmp #1
    bne @ordinary
    ldx SC_PLACE
    beq @ordinary
    dex
    lda sc_place_reply_lo,x
    sta ZP_XPTR
    lda sc_place_reply_hi,x
    sta ZP_XPTR+1
    jmp sc_push_str
@ordinary:
    ; Motif-aware authored response (#26): index = (cur + motif) % 3
    clc
    adc SC_MOTIF
    cmp #3
    bcc :+
    sec
    sbc #3
:
    tax
    jmp @auth_emit
@auth_unsp:
    ldx #3
@auth_emit:
    lda sc_fb_lo,x
    sta ZP_XPTR
    lda sc_fb_hi,x
    sta ZP_XPTR+1
    jmp sc_push_str

sc_push_str:
    ldy #0
@lp:
    lda (ZP_XPTR),y
    beq @dn
    jsr sc_ring_push
    iny
    bne @lp
@dn:
    rts

sc_emit_tok:
    sta ZP_T0
    ldy #0
@lp:
    lda PRG_TOK_BUF,y
    jsr sc_ring_push
    iny
    cpy ZP_T0
    bne @lp
    rts

sc_ring_push:
    ldx ZP_SC_R_HEAD
    sta SC_RING,x
    inx
    txa
    and #$3F
    cmp ZP_SC_R_TAIL
    beq @full
    sta ZP_SC_R_HEAD
@full:
    rts

; -----------------------------------------------------------------------------
; Player-Approved Profile SRAM ("MD01", $6F80, volatile by default!)
; Stores the selected motif, palette, listener and corrected place when enabled.
; -----------------------------------------------------------------------------
sc_sram_load:
    lda #0
    jsr mapper_set_ram_bank
    lda PRG_SAVE_HDR+0
    cmp #'M'
    bne @def
    lda PRG_SAVE_HDR+1
    cmp #'D'
    bne @def
    lda PRG_SAVE_HDR+2
    cmp #'0'
    bne @def
    lda PRG_SAVE_HDR+3
    cmp #'1'
    bne @def
    jsr crc16_init
    ldy #0
@vl:
    lda PRG_SAVE_HDR,y
    jsr crc16_update_byte
    iny
    cpy #8
    bne @vl
    lda ZP_CRC_LO
    cmp PRG_SAVE_HDR+8
    bne @def
    lda ZP_CRC_HI
    cmp PRG_SAVE_HDR+9
    bne @def
    lda PRG_SAVE_HDR+7
    cmp #TOKENS4NES_ABI_VER
    bne @def
    lda PRG_SAVE_HDR+6
    and #$3F
    cmp #1
    bne @def
    lda PRG_SAVE_HDR+6
    asl a
    rol a
    rol a
    and #3
    cmp #3
    bcs @def
    sta SC_CALLSIGN
    lda PRG_SAVE_HDR+4
    cmp #3
    bcc :+
    lda #0
:
    sta SC_MOTIF
    lda PRG_SAVE_HDR+5
    cmp #8
    bcs @def
    lsr a
    sta SC_PLACE
    lda PRG_SAVE_HDR+5
    and #1
    sta SC_PAL_AMBER
    lda #1
    sta SC_SAVE_ON
    rts
@def:
    lda #0
    sta SC_PLACE
    sta SC_CALLSIGN
    sta SC_MOTIF
    sta SC_PAL_AMBER
    sta SC_SAVE_ON
    rts

sc_sram_sync:
    lda #0
    jsr mapper_set_ram_bank
    lda SC_SAVE_ON
    bne @write
    ; Explicit FORGET: wipe magic bytes so battery SRAM stores nothing
    lda #0
    sta PRG_SAVE_HDR+0
    ldx #9
@forget:
    sta PRG_SAVE_HDR,x
    dex
    bne @forget
    rts
@write:
    lda ZP_CRC_LO
    pha
    lda ZP_CRC_HI
    pha
    lda #'M'
    sta PRG_SAVE_HDR+0
    lda #'D'
    sta PRG_SAVE_HDR+1
    lda #'0'
    sta PRG_SAVE_HDR+2
    lda #'1'
    sta PRG_SAVE_HDR+3
    lda SC_MOTIF
    sta PRG_SAVE_HDR+4
    lda SC_PLACE
    asl a
    ora SC_PAL_AMBER
    sta PRG_SAVE_HDR+5
    ldx SC_CALLSIGN
    lda sc_call_ver,x
    sta PRG_SAVE_HDR+6
    lda #TOKENS4NES_ABI_VER
    sta PRG_SAVE_HDR+7
    jsr crc16_init
    ldy #0
@sl:
    lda PRG_SAVE_HDR,y
    jsr crc16_update_byte
    iny
    cpy #8
    bne @sl
    lda ZP_CRC_LO
    sta PRG_SAVE_HDR+8
    lda ZP_CRC_HI
    sta PRG_SAVE_HDR+9
    pla
    sta ZP_CRC_HI
    pla
    sta ZP_CRC_LO
    rts

; =============================================================================
; NMI Handler (strict <= 1,600 cyc budget, zero mapper writes)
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
    ora ZP_SC_PAD_OLD
    eor #$FF
    stx ZP_SC_PAD_OLD
    pha
    and #$40
    beq @nc
    lda ZP_SC_LIVE
    beq @nc
    lda #1
    sta ZP_RT_CANCEL_REQ
    lda #CP_R_ERASE                 ; Nib starts erasing at once
    ldx #30
    jsr cp_react
    pla
    lda #0
    pha
@nc:
    pla
    ; While a reply is generating, keep only the setting toggles (SELECT) and
    ; B. Action presses would otherwise all fire when the reply finishes.
    ldy ZP_SC_LIVE
    beq @nc_merge
    cmp #$80                        ; A while a reply generates pokes Nib
    bcc @no_poke
    pha
    jsr cp_poke
    pla
@no_poke:
    and #$60
@nc_merge:
    ora ZP_SC_PAD_NEW
    sta ZP_SC_PAD_NEW

    ; P1: Palette
    lda ZP_SC_DIRTY
    and #$02
    beq @p2
    lda ZP_SC_DIRTY
    and #$FD
    sta ZP_SC_DIRTY
    bit PPUSTATUS
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #0
    lda SC_PAL_AMBER
    bne @pal_a
@pal:
    lda sc_pal,x
    sta PPUDATA
    inx
    cpx #4
    bne @pal
    jmp @done
@pal_a:
    lda sc_pal_amber,x
    sta PPUDATA
    inx
    cpx #4
    bne @pal_a
    jmp @done

    ; P2: Clear 2-row transcript reply box (rows 17..18)
@p2:
    lda ZP_SC_DIRTY
    and #$04
    beq @p3a
    lda ZP_SC_DIRTY
    and #$FB
    sta ZP_SC_DIRTY
    lda #0
    sta ZP_SC_COL
    sta ZP_SC_ROW
    ldy #0
@cr:
    bit PPUSTATUS
    lda sc_box_hi,y
    sta PPUADDR
    lda sc_box_lo,y
    sta PPUADDR
    lda #$20
    ldx #26
@cc:
    sta PPUDATA
    dex
    bne @cc
    iny
    cpy #2
    bne @cr
    jmp @done

    ; P3a: Header + Host Bio (56 chars -> <= 1,250 cyc)
@p3a:
    lda ZP_SC_DIRTY
    and #$01
    bne :+
    jmp @p3a2
:
    lda ZP_SC_DIRTY
    and #$FE
    sta ZP_SC_DIRTY
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$42
    sta PPUADDR
    lda #<str_sc_title
    sta ZP_SC_PTR
    lda #>str_sc_title
    sta ZP_SC_PTR+1
    jsr sc_puts
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$82
    sta PPUADDR
    lda #<str_sc_bio
    sta ZP_SC_PTR
    lda #>str_sc_bio
    sta ZP_SC_PTR+1
    jsr sc_puts
    ldx SC_CALLSIGN
    lda sc_call_lo,x
    sta ZP_SC_PTR
    lda sc_call_hi,x
    sta ZP_SC_PTR+1
    jsr sc_puts
    ldx SC_MOTIF
    lda sc_mot_lo,x
    sta ZP_SC_PTR
    lda sc_mot_hi,x
    sta ZP_SC_PTR+1
    jsr sc_puts
    jmp @done

    ; P3a2: Options 0 & 1 (52 chars -> <= 1,250 cyc)
@p3a2:
    lda ZP_SC_DIRTY
    and #$20
    bne :+
    jmp @p3b
:
    lda ZP_SC_DIRTY
    and #$DF
    sta ZP_SC_DIRTY
    ldx #0
    jsr sc_draw_opt
    ldx #1
    jsr sc_draw_opt
    jmp @done

    ; P3b: Options 2 & 3
@p3b:
    lda ZP_SC_DIRTY
    and #$08
    bne :+
    jmp @p3c
:
    lda ZP_SC_DIRTY
    and #$F7
    sta ZP_SC_DIRTY
    ldx #2
    jsr sc_draw_opt
    ldx #3
    jsr sc_draw_opt
    jmp @done

    ; P3c: Turn/CTX header + status + controls
@p3c:
    lda ZP_SC_DIRTY
    and #$10
    bne :+
    jmp @drain
:
    lda ZP_SC_DIRTY
    and #$EF
    sta ZP_SC_DIRTY
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$E2
    sta PPUADDR
    lda #<str_sc_turn
    sta ZP_SC_PTR
    lda #>str_sc_turn
    sta ZP_SC_PTR+1
    jsr sc_puts
    lda ZP_SC_TURN
    clc
    adc #'0'
    sta PPUDATA
    lda #<str_sc_ctx
    sta ZP_SC_PTR
    lda #>str_sc_ctx
    sta ZP_SC_PTR+1
    jsr sc_puts
    lda #'0'
    ldx SC_PREFIX_READY
    beq :+
    lda #'3'
:
    sta PPUDATA
    lda #<str_sc_req
    sta ZP_SC_PTR
    lda #>str_sc_req
    sta ZP_SC_PTR+1
    jsr sc_puts
    ; Print 2-digit ZP_SC_CTX_USED
    lda #'0'
    ldx ZP_SC_CTX_USED
@t10:
    cpx #10
    bcc @t10d
    clc
    adc #1
    pha
    txa
    sec
    sbc #10
    tax
    pla
    jmp @t10
@t10d:
    sta PPUDATA
    txa
    clc
    adc #'0'
    sta PPUDATA
    lda #'/'
    sta PPUDATA
    lda #'8'
    sta PPUDATA
    lda #'4'
    sta PPUDATA

    ; Row 21: mode
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    lda ZP_SC_MODEL_ON
    beq @moff
    lda ZP_SC_LIVE
    bne @mbusy
    lda #<str_sc_mon
    sta ZP_SC_PTR
    lda #>str_sc_mon
    sta ZP_SC_PTR+1
    jmp @mp
@mbusy:
    lda #<str_sc_mbusy
    sta ZP_SC_PTR
    lda #>str_sc_mbusy
    sta ZP_SC_PTR+1
    jmp @mp
@moff:
    lda #<str_sc_moff
    sta ZP_SC_PTR
    lda #>str_sc_moff
    sta ZP_SC_PTR+1
@mp:
    jsr sc_puts

    ; Row 23: controls
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$E2
    sta PPUADDR
    lda #<str_sc_ctrl
    sta ZP_SC_PTR
    lda #>str_sc_ctrl
    sta ZP_SC_PTR+1
    jsr sc_puts
    jmp @done

@drain:
    lda cp_dirty                    ; a changed status line takes this frame
    beq @ring
    jsr sc_cp_status
    jmp @quiet
@ring:
    lda ZP_SC_R_TAIL
    cmp ZP_SC_R_HEAD
    beq @cp                         ; nothing to print: animate this frame
    ldx #4
@dl:
    lda ZP_SC_R_TAIL
    cmp ZP_SC_R_HEAD
    beq @quiet
    tay
    lda SC_RING,y
    pha
    iny
    tya
    and #$3F
    sta ZP_SC_R_TAIL
    pla
    cmp #$20
    bcc @dn
    cmp #$7F
    bcs @dn
    ldy ZP_SC_ROW
    cpy #2
    bcs @dn
    pha
    bit PPUSTATUS
    lda sc_box_lo,y
    clc
    adc ZP_SC_COL
    pha
    lda sc_box_hi,y
    adc #0
    sta PPUADDR
    pla
    sta PPUADDR
    pla
    sta PPUDATA
    inc ZP_SC_COL
    lda ZP_SC_COL
    cmp #26
    bcc @dn
    lda #0
    sta ZP_SC_COL
    inc ZP_SC_ROW
@dn:
    dex
    bne @dl

@quiet:
    ; Printing frames keep the last pose: DMA only, no animation step.
    jsr sc_cp_vblank
    jsr sc_scroll
    jmp @exit
@cp:
    ; Frames without a dirty redraw also carry the companion: status, OAM
    ; DMA and sprite enable in vblank, then the RAM-only animation step.
    jsr sc_cp_vblank
    jsr sc_scroll
    jsr sc_cp_update
    jmp @exit
@done:
    jsr sc_scroll
@exit:
    pla
    tay
    pla
    tax
    pla
    rti

irq_handler:
    rti

sc_draw_opt:
    bit PPUSTATUS
    lda sc_opt_hi,x
    sta PPUADDR
    lda sc_opt_lo,x
    sta PPUADDR
    lda SC_MENU_OPEN
    bne @draw_menu_row
    lda #$20
    cpx ZP_SC_CUR
    bne :+
    lda #$1E
:
    sta PPUDATA
    lda #' '
    sta PPUDATA
    lda sc_opt_str_lo,x
    sta ZP_SC_PTR
    lda sc_opt_str_hi,x
    sta ZP_SC_PTR+1
    jmp sc_puts
@draw_menu_row:
    lda #$20
    cpx SC_MENU_CUR
    bne :+
    lda #$1E
:
    sta PPUDATA
    lda #' '
    ldy SC_MENU_OPEN
    cpy #2
    bne :+
    cpx SC_PLACE
    bne :+
    lda #'*'
:
    sta PPUDATA
    lda SC_MENU_OPEN
    cmp #2
    bne :+
    lda sc_places_lo,x
    sta ZP_SC_PTR
    lda sc_places_hi,x
    sta ZP_SC_PTR+1
    jmp sc_puts
:
    cpx #1
    bne @mr_std
    lda SC_SAVE_ON
    beq @mr_sv0
    lda #<str_dm1_on
    sta ZP_SC_PTR
    lda #>str_dm1_on
    sta ZP_SC_PTR+1
    jmp sc_puts
@mr_sv0:
    lda #<str_dm1_off
    sta ZP_SC_PTR
    lda #>str_dm1_off
    sta ZP_SC_PTR+1
    jmp sc_puts
@mr_std:
    lda sc_dm_lo,x
    sta ZP_SC_PTR
    lda sc_dm_hi,x
    sta ZP_SC_PTR+1
    jmp sc_puts

sc_puts:
    ldy #0
@lp:
    lda (ZP_SC_PTR),y
    beq @dn
    sta PPUDATA
    iny
    bne @lp
@dn:
    rts

; =============================================================================
; Static Tables
; =============================================================================
sc_portrait_row: .byte $9B,$BB,$DB
sc_pal:
    .byte $0F,$0C,$26,$3C
sc_pal_amber:   .byte $0F, $17, $27, $37
sc_opt_hi:      .byte $20, $21, $21, $21
sc_opt_lo:      .byte $E2, $22, $62, $A2
sc_box_hi:      .byte $22, $22
sc_box_lo:      .byte $23, $43

sc_opt_str_lo:  .byte <str_o0, <str_o1, <str_o2, <str_o3
sc_opt_str_hi:  .byte >str_o0, >str_o1, >str_o2, >str_o3

sc_dm_lo:       .byte <str_dm0, <str_dm1_off, <str_dm2, <str_dm3
sc_dm_hi:       .byte >str_dm0, >str_dm1_off, >str_dm2, >str_dm3
str_dm0:        .byte "RESUME DESK  >:SET PLACE", 0
str_dm1_off:    .byte "PREFS: VOLATILE (A:SAVE)", 0
str_dm1_on:     .byte "PREFS: SAVED (A:FORGET) ", 0
str_dm2:        .byte "PALETTE: TIDE / AMBER   ", 0
str_dm3:        .byte "CLEAR THREAD (EXPLICIT) ", 0

sc_pr_lo:       .byte <sc_p0, <sc_p1, <sc_p2, <sc_p3, <sc_p4, <sc_p5
sc_pr_hi:       .byte >sc_p0, >sc_p1, >sc_p2, >sc_p3, >sc_p4, >sc_p5
sc_p0:          .word 1,338,336,403 ; She said Once
sc_p1:          .word 1,338,336,385 ; She said One
sc_p2:          .word 1,338,336,338 ; She said She

sc_p3: .word 1,338,336,317
sc_p4: .word 1,338,336,326
sc_p5: .word 1,338,336,405
str_px3: .byte "Lily",0
str_px4: .byte "Tim",0
str_px5: .byte "Timmy",0

sc_places_lo: .byte <sc_none,<sc_quay,<sc_hill,<sc_inn
sc_places_hi: .byte >sc_none,>sc_quay,>sc_hill,>sc_inn
sc_none: .byte "NO PLACE   A:SET B:BACK ",0
sc_quay: .byte "LILY'S QUAY             ",0
sc_hill: .byte "TIM'S HILL              ",0
sc_inn:  .byte "TIMMY'S INN             ",0
sc_place_reply_lo: .byte <sc_q_reply,<sc_h_reply,<sc_i_reply
sc_place_reply_hi: .byte >sc_q_reply,>sc_h_reply,>sc_i_reply
sc_q_reply: .byte "[TAPE] LILY'S QUAY.",0
sc_h_reply: .byte "[TAPE] TIM'S HILL.",0
sc_i_reply: .byte "[TAPE] TIMMY'S INN.",0
sc_pfx_lo:      .byte <str_px0, <str_px1, <str_px2, <str_px3, <str_px4, <str_px5
sc_pfx_hi:      .byte >str_px0, >str_px1, >str_px2, >str_px3, >str_px4, >str_px5
str_px0:        .byte "Once", 0
str_px1:        .byte "One", 0
str_px2:        .byte "She", 0

sc_fb_lo:       .byte <str_f0, <str_f1, <str_f2, <str_f3
sc_fb_hi:       .byte >str_f0, >str_f1, >str_f2, >str_f3

sc_mot_lo:      .byte <str_m0, <str_m1, <str_m2
sc_mot_hi:      .byte >str_m0, >str_m1, >str_m2
str_m0:         .byte "BELL    ", 0
str_m1:         .byte "BOAT    ", 0
str_m2:         .byte "STAR    ", 0

str_sc_title:   .byte $FE," MIDNIGHT DESK   [ON AIR] ", 0
str_sc_bio:     .byte "MARA TO ", 0
sc_call_lo: .byte <sc_lark,<sc_wren,<sc_tern
sc_call_hi: .byte >sc_lark,>sc_wren,>sc_tern
sc_call_ver: .byte $01,$41,$81
sc_lark: .byte "LARK / ",0
sc_wren: .byte "WREN / ",0
sc_tern: .byte "TERN / ",0
str_o0:         .byte "1. STORY STARTER [LIVE] ", 0
str_o1:         .byte "2. FOLLOW-UP     [LIVE] ", 0
str_o2:         .byte "3. HOST TAKE     [LIVE] ", 0
str_o3:         .byte "4. WEATHER?      [AUTH] ", 0
str_sc_turn:    .byte "TURN #", 0
str_sc_req:     .byte " REQ:",0
str_sc_ctx:     .byte " P", 0
str_sc_mon:     .byte "MARA: LIVE ON AIR  SEL:TAPE ", 0
str_sc_mbusy:   .byte "MARA: THINKING...  (B=STOP) ", 0
str_sc_moff:    .byte "MARA: SCRIPTED MODE SEL:LIVE", 0
str_sc_ctrl:    .byte "A:ASK B:CALL R:MOTIF ST:MENU", 0
str_tag_live:   .byte "MARA: ", 0
str_f0:         .byte "[AUTH] BELL AT MIDNIGHT.  ", 0
str_f1:         .byte "[AUTH] BOAT IN HARBOR FOG.", 0
str_f2:         .byte "[AUTH] STAR OVER THE CAPE.", 0
str_f3:         .byte "[AUTH] NO EXTERNAL FEED.  ", 0

.include "src/runtime/tokens4nes_rt_bundle.inc"
.include "examples/signal_chat/companion.inc"

.ifdef BAKED_PREFIX
.include "src/runtime/prefix.inc"
.endif
