; =============================================================================
; Low Water - NES RPG Village That Remembers What You Did (Issue #28)
; =============================================================================
; Independent SXROM reference cart on tokens4nes_rt_bundle.inc.
;   - Walkable 4-spot village map (L/R moves player '@'):
;       0 = DOCK (Ferryman) | 1 = GARDENS (Seed Keeper)
;       2 = TIDE GATE (Dilemma!) | 3 = INN BOARD (Optional Live Rumor)
;   - Consequential decision at Tide Gate (A=Divert for Ferry, B=Save Seed Beds):
;       * Stored strictly in 6502 world flags & battery SRAM ("LW01" at $6F80).
;       * Visibly alters village map state AND both villagers' dialogue!
;       * Model NEVER has authority over world flags, items, or SRAM.
;   - Staged optional 4-token live rumor at Inn Board conditioned on actual
;     world history (Ferry vs Gardens -> distinct prompt tokens), with instant
;     MODEL OFF authored rumor and safe B-cancel.
; =============================================================================

.include "tables/table_defs.inc"
.include "src/zp_defs.inc"
.include "src/nes_hw.inc"

ZP_LW_LOC       = $B0   ; 0=DOCK, 1=GARDENS, 2=TIDE GATE, 3=INN BOARD
ZP_LW_DECISION  = $B1   ; 0=JAMMED, 1=FERRY SAVED, 2=SEED BEDS SAVED
ZP_LW_MODEL_ON  = $B2   ; 1=LIVE inn rumor, 0=AUTH instant control
ZP_LW_LIVE      = $B3   ; 1=generating inn rumor
ZP_LW_REQ_ID    = $B4
ZP_LW_DIRTY     = $B5   ; bit0=hdr+map, bit1=pal, bit2=clr_dlg, bit3=dlg_auth, bit4=status
ZP_LW_COL       = $B6
ZP_LW_R_HEAD    = $B7
ZP_LW_R_TAIL    = $B8
ZP_LW_PAD_NEW   = $B9
ZP_LW_PAD_OLD   = $BA
ZP_LW_PTR       = $BB   ; 2B ($BB-$BC)
ZP_LW_SPOKE     = $BD   ; bitmask of villagers spoken to after decision
ZP_LW_ARM       = $BE   ; 1 = START pressed once; the next START erases progress

LW_RING         = $0280 ; 64-byte ASCII ring buffer ($0280-$02BF)
LW_RUN          = $BF
LW_CARGO        = $02D2
LW_MISS         = $02D3
LW_CHIME        = $02D4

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
    lda #$FF                        ; first poll records levels without firing boot presses
    sta ZP_LW_PAD_OLD
@v2: bit PPUSTATUS
    bpl @v2

    jsr rt_init
    jsr lw_sram_load

.ifndef USE_MMC5
    ; Upload full 4 KiB 2bpp font + extended village skyline atlas ($00-$FF)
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
    ldx #16
    ldy #0
@chr:
    lda (ZP_XPTR),y
    sta PPUDATA
    iny
    bne @chr
    inc ZP_XPTR+1
    dex
    bne @chr

.endif
    ; Clear NT0 + attributes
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
    lda scene_attributes,x
    sta PPUDATA
    inx
    cpx #64
    bne @at

    ; Draw static 2bpp village night sky + roofs + bezel while PPU is off!
    jsr lw_draw_backdrop

    ; Enable stock 2A03 Pulse 1 + Noise for tactile village RPG SFX
    lda #$09
    sta APU_STATUS

    lda #0
    sta ZP_LW_LOC
    sta ZP_LW_LIVE
    sta ZP_TOP_K
    lda #$3B                        ; hero/water($01) + pal($02) + dlg($08) + status($10) + skyline($20)
    sta ZP_LW_DIRTY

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

lw_main:
    lda ZP_LW_LIVE
    beq :+
    jmp lw_step_live
:
    lda ZP_LW_PAD_NEW
    beq lw_main
    pha
    lda #0
    sta ZP_LW_PAD_NEW
    pla
    tax
    ldy LW_RUN
    bne :+
    cmp #8
    bne @walk
:
    jmp lw_cross_input
@walk:

    ; Any button other than START disarms a pending erase and restores the hint.
    and #$10
    bne @keep_arm
    lda ZP_LW_ARM
    beq @keep_arm
    lda #0
    sta ZP_LW_ARM
    lda ZP_LW_DIRTY
    ora #$10
    sta ZP_LW_DIRTY
@keep_arm:
    txa

    ; RIGHT ($01): walk right on village map
    and #$01
    beq @chk_l
    lda ZP_LW_LOC
    clc
    adc #1
    cmp #4
    bcc :+
    lda #0
:
    sta ZP_LW_LOC
    lda ZP_LW_DIRTY
    ora #$0D                        ; map + clear dlg + auth dlg
    sta ZP_LW_DIRTY
    jsr lw_sfx_step
    jmp lw_main

@chk_l:
    txa
    and #$02
    beq @chk_dn
    lda ZP_LW_LOC
    bne :+
    lda #4
:
    sec
    sbc #1
    sta ZP_LW_LOC
    lda ZP_LW_DIRTY
    ora #$0D
    sta ZP_LW_DIRTY
    jsr lw_sfx_step
    jmp lw_main

@chk_dn:
    ; DOWN ($04): inspect on-cartridge LW_CARD_V1 look-back state card (#128).
    txa
    and #$04
    beq @chk_sel
    lda ZP_LW_DIRTY
    ora #$84                        ; clear dialogue + draw state card
    sta ZP_LW_DIRTY
    jsr lw_sfx_talk
    jmp lw_main

@chk_sel:
    ; SELECT ($20): toggle MODEL ON/OFF for Inn Board rumor
    txa
    and #$20
    beq @chk_start
    lda ZP_LW_MODEL_ON
    eor #1
    sta ZP_LW_MODEL_ON
    jsr lw_sram_save
    lda ZP_LW_DIRTY
    ora #$10
    sta ZP_LW_DIRTY
    jmp lw_main

@chk_start:
    ; START ($10): erase the village decision. The first press only arms it and
    ; shows a warning; a second START in a row erases, any other button cancels.
    txa
    and #$10
    beq @chk_b
    lda ZP_LW_ARM
    bne @erase
    lda #1
    sta ZP_LW_ARM
    jsr lw_sfx_gate
    lda ZP_LW_DIRTY
    ora #$10
    sta ZP_LW_DIRTY
    jmp lw_main
@erase:
    lda #0
    sta ZP_LW_ARM
    sta ZP_LW_DECISION
    sta ZP_LW_SPOKE
    jsr lw_sram_save
    lda ZP_LW_DIRTY
    ora #$3D
    sta ZP_LW_DIRTY
    jmp lw_main

@chk_b:
    ; B ($40) at Tide Gate (loc==2): choose Option 2 = SAVE SEED BEDS!
    txa
    and #$40
    beq @chk_a
    lda ZP_LW_LOC
    cmp #2
    beq @gate_b
    bcs @outside
    ; Carry the storm lamp to the dock or beds. Preserve both witness bits.
    tax
    lda ZP_LW_SPOKE
    and #3
    ora lw_lamp_flags,x
    sta ZP_LW_SPOKE
    jsr lw_sram_save
    jsr lw_sfx_talk
    lda ZP_LW_DIRTY
    ora #$3D
    sta ZP_LW_DIRTY
@outside:
    jmp lw_main
@gate_b:
    lda #2
    bne lw_gate

@chk_a:
    txa
    and #$80
    bne :+
    jmp lw_main
:
    lda ZP_LW_LOC
    cmp #2
    beq @choose_ferry
    cmp #3
    beq lw_inn_rumor
    ; Dock (0) or Gardens (1): record villager conversation bit & refresh reaction
    tax
    lda ZP_LW_DECISION
    bne @greet
    lda lw_bit_tbl,x
    ora ZP_LW_SPOKE
    sta ZP_LW_SPOKE
    jsr lw_sram_save
@greet:
    jsr lw_sfx_talk
    lda ZP_LW_DIRTY
    ora #$0C
    sta ZP_LW_DIRTY
    jmp lw_main

@choose_ferry:
    ; A at Tide Gate: choose Option 1 = DIVERT FOR FERRY!
    lda #1
lw_gate:
    sta ZP_LW_DECISION
    lda ZP_LW_SPOKE
    and #$FB
    sta ZP_LW_SPOKE
    jsr lw_sfx_gate
    jsr lw_sram_save
    lda ZP_LW_DIRTY
    ora #$3D
    sta ZP_LW_DIRTY
    jmp lw_main

lw_inn_rumor:
    jsr lw_sfx_talk
    jsr lw_start_inn_rumor
    jmp lw_main

lw_sfx_step:
    lda #$33
    sta APU_NOI_VOL
    lda #$09
    sta APU_NOI_LO
    lda #$08
    sta APU_NOI_HI
    rts
lw_sfx_talk:
    lda #$85
    sta APU_SQ1_VOL
    lda #$A9
    sta APU_SQ1_LO
    lda #$19
    sta APU_SQ1_HI
    rts
lw_sfx_gate:
    lda #$37
    sta APU_NOI_VOL
    lda #$0E
    sta APU_NOI_LO
    lda #$20
    sta APU_NOI_HI
    lda #$87
    sta APU_SQ1_VOL
    lda #$FB
    sta APU_SQ1_LO
    lda #$29
    sta APU_SQ1_HI
    rts

lw_history_index:
    ldx ZP_LW_DECISION
    beq @ready
    lda ZP_LW_SPOKE
    and #$C0
    beq @ready                      ; compatible with LW01 villages before the lamp
    bmi @garden
    inx
    inx
    rts
@garden:
    txa
    clc
    adc #4
    tax
@ready:
    rts

lw_start_inn_rumor:
    lda #0
    sta ZP_LW_COL
    sta ZP_LW_R_HEAD
    sta ZP_LW_R_TAIL
    lda ZP_LW_DIRTY
    ora #$04
    sta ZP_LW_DIRTY

    lda ZP_LW_MODEL_ON
    beq @auth_rumor
    lda ZP_SELFTEST
    cmp #1
    bne @auth_rumor

    ; History-conditioned prompt: Ferry(1)->[1,338] "She", Gardens(2)->[1,346] "He", Jammed(0)->[1,403] "Once"
    jsr lw_history_index
.ifdef FOUNDRY_STUDENT
    cpx #0
    bne :+
    jmp @auth_rumor                  ; no observation supports a model reaction yet
:
    lda #0
    sta LW_DRAFT_LEN
    lda #<lw_student_line
    sta ZP_XPTR
    lda #>lw_student_line
.else
    lda lw_px_lo,x
    sta ZP_XPTR
    lda lw_px_hi,x
.endif
    sta ZP_XPTR+1
    jsr lw_push_str
    jsr lw_history_index
.ifdef FOUNDRY_STUDENT
    lda lw_student_offsets,x
    clc
    adc #<lw_student_prompts
    sta ZP_RT_PROMPT_PTR
    lda #>lw_student_prompts
    adc #0
    sta ZP_RT_PROMPT_PTR+1
    lda #5
    sta ZP_RT_PROMPT_LEN
    lda #9                        ; eight visible tokens and EOS
.else
    lda lw_pr_lo,x
    sta ZP_RT_PROMPT_PTR
    lda lw_pr_hi,x
    sta ZP_RT_PROMPT_PTR+1
    lda #2
    sta ZP_RT_PROMPT_LEN
    lda #4
.endif
    sta ZP_RT_MAX_GEN
    jsr rt_begin_job
    bcs @auth_rumor
    sta ZP_LW_REQ_ID
    lda #1
    sta ZP_LW_LIVE
.ifdef BAKED_PREFIX
    jsr prefix_restore
.endif
    rts

@auth_rumor:
    jsr lw_history_index
    lda lw_rm_lo,x
    sta ZP_XPTR
    lda lw_rm_hi,x
    sta ZP_XPTR+1
    jsr lw_push_str
    rts

lw_step_live:
    jsr rt_step
    cmp #RT_FRAG
    beq @frag
    cmp #RT_DONE
    beq @done
    cmp #RT_CANCEL
    beq @cancel
    cmp #RT_BUSY
    bne :+
    jmp lw_main
:
    jmp @cancel

@frag:
    lda ZP_LW_REQ_ID
    jsr rt_get_fragment
    beq :+
    jsr lw_emit_tok
:
    jmp lw_main

@done:
    lda ZP_LW_REQ_ID
    jsr rt_get_fragment
    beq :+
    jsr lw_emit_tok
:
.ifdef FOUNDRY_STUDENT
    jsr lw_publish_draft
    lda ZP_RT_CANCEL_REQ
    bne @cancel
.endif
    lda #0
    sta ZP_LW_LIVE
    lda ZP_LW_DIRTY
    ora #$10
    sta ZP_LW_DIRTY
    jmp lw_main

@cancel:
    lda #0
    sta ZP_LW_LIVE
    lda ZP_LW_R_HEAD
    sta ZP_LW_R_TAIL
    lda ZP_LW_DIRTY
    ora #$14
    sta ZP_LW_DIRTY
    lda #<str_lw_skip
    sta ZP_XPTR
    lda #>str_lw_skip
    sta ZP_XPTR+1
    jsr lw_push_str
    jmp lw_main

.ifdef FOUNDRY_STUDENT
lw_emit_tok:
    sta ZP_CNT
    ldx LW_DRAFT_LEN
    ldy #0
@append:
    cpx #15
    bcs @overflow
    lda PRG_TOK_BUF,y
    sta LW_DRAFT,x
    inx
    iny
    cpy ZP_CNT
    bne @append
    stx LW_DRAFT_LEN
    rts
@overflow:
    lda #$FF
    sta LW_DRAFT_LEN
    rts

lw_publish_draft:
    lda ZP_BEST_ID_H
    bne @reject
    lda ZP_BEST_ID_L
    cmp #2
    bne @reject
    ldx LW_DRAFT_LEN
    cpx #16
    bcs @reject
    lda #0
    sta LW_DRAFT,x
    jsr lw_history_index
    lda lw_safe_lo,x
    sta ZP_XPTR
    lda lw_safe_hi,x
    sta ZP_XPTR+1
    ldy #0
@compare:
    lda LW_DRAFT,y
    cmp (ZP_XPTR),y
    bne @reject
    cmp #0
    beq @accept
    iny
    bne @compare
@accept:
    jmp @arm
@reject:
    ldy #0
@copy:
    lda lw_abstain,y
    sta LW_DRAFT,y
    beq @arm
    iny
    bne @copy
@arm:
    lda #1
    sta LW_POST
@await:
    lda LW_POST
    bne @await
    rts
.else
lw_emit_tok:
    sta ZP_CNT
    ldy #0
@lp:
    lda PRG_TOK_BUF,y
    jsr lw_ring_push
    iny
    cpy ZP_CNT
    bne @lp
    rts

.endif

lw_push_str:
    ldy #0
@lp:
    lda (ZP_XPTR),y
    beq @dn
    jsr lw_ring_push
    iny
    bne @lp
@dn:
    rts

lw_ring_push:
    ldx ZP_LW_R_HEAD
    sta LW_RING,x
    inx
    txa
    and #$3F
    cmp ZP_LW_R_TAIL
    beq @full
    sta ZP_LW_R_HEAD
@full:
    rts

; -----------------------------------------------------------------------------
; Battery SRAM World-Memory Save ("LW01", $6F80, strictly disjoint from KV)
; -----------------------------------------------------------------------------
LW_PENDING = PRG_SAVE_HDR+10
LW_NEXT = PRG_SAVE_HDR+16

; A complete checksum-protected record is staged before the two-byte commit.
; Replaying that copy is idempotent even if power fails during recovery.
lw_sram_load:
    lda #0
    jsr mapper_set_ram_bank
    lda LW_PENDING
    cmp #$A6
    bne @primary
    lda LW_PENDING+1
    cmp #$59
    bne @primary
    ldx #16
    jsr lw_read_record
    bcs @primary
    jmp lw_install_record
@primary:
    ldx #0
    jsr lw_read_record
    bcs @def
    rts
@def:
    lda #0
    sta ZP_LW_DECISION
    sta ZP_LW_SPOKE
    lda #1
    sta ZP_LW_MODEL_ON
lw_sram_save:
    lda #0
    jsr mapper_set_ram_bank
    lda ZP_CRC_LO
    pha
    lda ZP_CRC_HI
    pha
    lda #0
    sta LW_PENDING
    lda #'L'
    sta LW_NEXT+0
    lda #'W'
    sta LW_NEXT+1
    lda #'0'
    sta LW_NEXT+2
    lda #'1'
    sta LW_NEXT+3
    lda ZP_LW_DECISION
    sta LW_NEXT+4
    lda ZP_LW_MODEL_ON
    sta LW_NEXT+5
    lda ZP_LW_SPOKE
    sta LW_NEXT+6
    lda #TOKENS4NES_ABI_VER
    sta LW_NEXT+7
    jsr crc16_init
    ldy #0
@sl:
    lda LW_NEXT,y
    jsr crc16_update_byte
    iny
    cpy #8
    bne @sl
    lda ZP_CRC_LO
    sta LW_NEXT+8
    lda ZP_CRC_HI
    sta LW_NEXT+9
    lda #$59
    sta LW_PENDING+1
    lda #$A6
    sta LW_PENDING
    jsr lw_install_record
    pla
    sta ZP_CRC_HI
    pla
    sta ZP_CRC_LO
    rts

lw_install_record:
    ldx #9
@copy:
    lda LW_NEXT,x
    sta PRG_SAVE_HDR,x
    dex
    bpl @copy
    lda #0
    sta LW_PENDING
    rts

; X selects the primary or staged record. Validate before accepting the flags.
lw_read_record:
    lda PRG_SAVE_HDR+0,x
    cmp #'L'
    bne @bad
    lda PRG_SAVE_HDR+1,x
    cmp #'W'
    bne @bad
    lda PRG_SAVE_HDR+2,x
    cmp #'0'
    bne @bad
    lda PRG_SAVE_HDR+3,x
    cmp #'1'
    bne @bad
    jsr crc16_init
    txa
    tay
@vl:
    lda PRG_SAVE_HDR,y
    jsr crc16_update_byte
    iny
    tya
    and #7
    bne @vl
    tya
    sec
    sbc #8
    tax
    lda ZP_CRC_LO
    cmp PRG_SAVE_HDR+8,x
    bne @bad
    lda ZP_CRC_HI
    cmp PRG_SAVE_HDR+9,x
    bne @bad
    lda PRG_SAVE_HDR+7,x
    cmp #TOKENS4NES_ABI_VER
    bne @bad
    lda PRG_SAVE_HDR+6,x
    and #$38
    bne @bad
    lda PRG_SAVE_HDR+6,x
    and #4
    beq :+
    lda PRG_SAVE_HDR+4,x
    beq @bad
    lda PRG_SAVE_HDR+6,x
    and #$40
    beq @bad
:
    lda PRG_SAVE_HDR+6,x
    and #$C0
    cmp #$80
    beq @bad                        ; valid lamp encodings: 00, 40, C0
    lda PRG_SAVE_HDR+4,x
    cmp #3
    bcs @bad
    sta ZP_LW_DECISION
    lda PRG_SAVE_HDR+5,x
    cmp #2
    bcs @bad
    sta ZP_LW_MODEL_ON
    lda PRG_SAVE_HDR+6,x
    sta ZP_LW_SPOKE
    clc
    rts
@bad:
    sec
    rts

; =============================================================================
; Bounded 60 Hz NMI Handler (Zero Mapper Writes)
; =============================================================================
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
    sta ZP_NMI_TMP0
@pad:
    lda JOY1
    lsr a
    rol ZP_NMI_TMP0
    dex
    bne @pad
    lda ZP_LW_PAD_OLD
    eor #$FF
    and ZP_NMI_TMP0
    sta ZP_NMI_TMP1
    lda ZP_NMI_TMP0
    sta ZP_LW_PAD_OLD

    ; During live Inn rumor, B ($40) OR walking away (L/R $03) cancels obsolete event cleanly (#28)!
    lda ZP_LW_LIVE
    beq @nl
    lda ZP_NMI_TMP1
    and #$43
    beq @np
    lda #1
    sta ZP_RT_CANCEL_REQ
    jmp @np
@nl:
    lda ZP_NMI_TMP1
    ora ZP_LW_PAD_NEW
    sta ZP_LW_PAD_NEW
@np:
    lda LW_CHIME
    beq :+
    dec LW_CHIME
    bne :+
    jsr lw_history_index
    lda lw_notes,x
    sta APU_SQ1_LO
    lda #$19
    sta APU_SQ1_HI
:
.ifdef FOUNDRY_STUDENT
    ; Poll this frame's pad before committing a completed draft to the display.
    lda LW_POST
    beq @no_post
    lda ZP_LW_REQ_ID
    cmp ZP_RT_REQ_ID
    beq :+
    lda #1
    sta ZP_RT_CANCEL_REQ
:
    lda ZP_RT_CANCEL_REQ
    bne @ack
    ldy #0
@publish:
    lda LW_DRAFT,y
    beq @ack
    jsr lw_ring_push
    iny
    bne @publish
@ack:
    lda #0
    sta ZP_LW_LIVE
    sta LW_POST
@no_post:
.endif

    ; P1: Palette
    lda ZP_LW_DIRTY
    and #$02
    beq @p2
    lda ZP_LW_DIRTY
    and #$FD
    sta ZP_LW_DIRTY
    bit PPUSTATUS
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #0
@pl:
    lda lw_pal,x
    sta PPUDATA
    inx
    cpx #16
    bne @pl
    jmp @done

    ; P2: Clear rumor box ($2262)
@p2:
    lda ZP_LW_DIRTY
    and #$04
    beq @p3
    lda ZP_LW_DIRTY
    and #$FB
    sta ZP_LW_DIRTY
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$62
    sta PPUADDR
    ldx #26
    lda #$20
@cl:
    sta PPUDATA
    dex
    bne @cl
    stx ZP_LW_COL                   ; X reached zero at the end of the clear
    jsr lw_channel
    jmp @done

    ; P3a: Dynamic Village Skyline Lower Row ($20C2) + Labels ($2142) (< 1,350 cyc)
@p3:
    lda ZP_LW_DIRTY
    and #$20
    beq @p3b
    lda ZP_LW_DIRTY
    and #$DF
    sta ZP_LW_DIRTY
    ; Refresh both lamp anchors, including the roof tile the lamp just left.
    ldx #0
@lamp:
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda lw_lamp_col,x
    sta PPUADDR
    lda ZP_LW_SPOKE
    and #$C0
    cmp lw_lamp_flags,x
    beq @lit
    ldy lw_lamp_offset,x
    lda lw_bg_roofs,y
    jmp @write_lamp
@lit:
    lda #$1F
@write_lamp:
    sta PPUDATA
    inx
    cpx #2
    bne @lamp
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$C2
    sta PPUADDR
    ldx ZP_LW_DECISION
    lda lw_sky_lo,x
    sta ZP_LW_PTR
    lda lw_sky_hi,x
    sta ZP_LW_PTR+1
    jsr lw_puts

    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$42
    sta PPUADDR
    ldx ZP_LW_DECISION
    lda lw_map_lo,x
    sta ZP_LW_PTR
    lda lw_map_hi,x
    sta ZP_LW_PTR+1
    jsr lw_puts
    jmp @done

    ; P3b: Walkable 2bpp RPG Hero ($D9/$DA) + Cobblestone Street ($20E2) + Dynamic Ocean Channel ($2102)
@p3b:
    lda ZP_LW_DIRTY
    and #$01
    bne :+
    jmp @p4
:
    lda ZP_LW_DIRTY
    and #$FE
    sta ZP_LW_DIRTY
    ; Row 7 ($20E2): Hero Head ($D9) on Cobblestone Street ($DB)
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$E2
    sta PPUADDR
    ldx #0
@ph:
    lda #$DB
    sta PPUDATA
    lda #$DB
    cpx ZP_LW_LOC
    bne :+
    lda #$D9                        ; 2bpp RPG Hero Head!
:
    sta PPUDATA
    lda #$DB
    sta PPUDATA
    ldy ZP_LW_DECISION
    txa
    cmp lw_worker_site,y
    beq :+
    lda #$DB
    bne @worker_head
:
    lda #$FC
@worker_head:
    sta PPUDATA
    lda #$DB
    sta PPUDATA
    sta PPUDATA
    sta PPUDATA
    inx
    cpx #4
    bne @ph

    ; Row 8 ($2102): Hero Body ($DA) + Dynamic Shaded Ocean Waves ($A1/$A2) or Dry Earth
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$02
    sta PPUADDR
    ldx #0
@pm:
    lda #$20
    sta PPUDATA
    lda #$A1
    cpx ZP_LW_LOC
    bne :+
    lda #$DA                        ; 2bpp RPG Hero Coat/Boots!
:
    sta PPUDATA
    ldy #5
    lda ZP_LW_DECISION
    cmp #1
    beq @w_ferry
    cmp #2
    beq @w_beds
    lda #$A1                        ; jammed tide pools
    jmp @w_fill
@w_ferry:
    cpx #1                          ; Gardens dry when Ferry channel opened!
    beq @w_dry
    lda #$A1
    jmp @w_fill
@w_beds:
    cpx #0                          ; Dock mud-dry when Seed Beds saved!
    beq @w_dry
    lda #$A2
    jmp @w_fill
@w_dry:
    lda #$20
@w_fill:
    cpy #4
    bne @terrain
    pha
    txa
    ldy ZP_LW_DECISION
    cmp lw_worker_site,y
    bne @no_worker
    lda #$FD
    sta PPUDATA
    pla
    ldy #3
    bne @w_fill
@no_worker:
    pla
    ldy #4
@terrain:
    sta PPUDATA
    dey
    bne @w_fill
    inx
    cpx #4
    bne @pm
    jmp @done

    ; P4: Witness-Aware Authored NPC Reaction (conditioned on BOTH ZP_LW_DECISION and ZP_LW_SPOKE!)
@p4:
    lda ZP_LW_DIRTY
    and #$08
    bne :+
    jmp @p5
:
    lda ZP_LW_DIRTY
    and #$F7
    sta ZP_LW_DIRTY
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    ldx LW_RUN
    beq @village
    lda #<lw_offer
    ldy #>lw_offer
    cpx #3
    bcc @route
    lda #<lw_team
    ldy #>lw_team
    ldx LW_MISS
    beq @route
    lda #<lw_retry
    ldy #>lw_retry
@route:
    sta ZP_LW_PTR
    sty ZP_LW_PTR+1
    jmp @put_dlg
@village:
    lda ZP_LW_SPOKE
    and #4
    beq @ordinary_talk
    lda ZP_LW_LOC
    cmp #2
    bcs @ordinary_talk
    lda #<lw_jar
    ldy #>lw_jar
    ldx ZP_LW_DECISION
    cpx #1
    beq @route
    lda #<lw_socks
    ldy #>lw_socks
    bne @route
@ordinary_talk:
    lda ZP_LW_LOC
    cmp #2
    bcs @base
    tax
    lda ZP_LW_SPOKE
    and #$C0
    beq @base
    bpl @lamp_line
    inx
    inx
@lamp_line:
    lda ZP_LW_DECISION
    bne @known_gate
    txa
    ora #8
    tax
    bne :+
@known_gate:
    cmp #2
    bne :+
    txa
    ora #4
    tax
:
    ldy ZP_LW_LOC
    lda lw_bit_tbl,y
    and ZP_LW_SPOKE
    beq @new_neighbor
    lda ZP_LW_DECISION
    beq @new_neighbor
    lda lw_return_lo,x
    sta ZP_LW_PTR
    lda lw_return_hi,x
    sta ZP_LW_PTR+1
    jmp @put_dlg
@new_neighbor:
    lda lw_lamp_lo,x
    sta ZP_LW_PTR
    lda lw_lamp_hi,x
    sta ZP_LW_PTR+1
    jmp @put_dlg
@base:
    ; Witness-memory special reactions (#28): same NPC remembers if you talked BEFORE throwing the gate!
    lda ZP_LW_LOC
    bne @chk_keep_wit
    lda ZP_LW_DECISION
    cmp #1
    bne @std_dlg
    lda ZP_LW_SPOKE
    and #$01
    beq @std_dlg
    lda #<d_dk1_wit
    sta ZP_LW_PTR
    lda #>d_dk1_wit
    sta ZP_LW_PTR+1
    jmp @put_dlg
@chk_keep_wit:
    cmp #1
    bne @std_dlg
    lda ZP_LW_DECISION
    cmp #2
    bne @std_dlg
    lda ZP_LW_SPOKE
    and #$02
    beq @std_dlg
    lda #<d_gd2_wit
    sta ZP_LW_PTR
    lda #>d_gd2_wit
    sta ZP_LW_PTR+1
    jmp @put_dlg
@std_dlg:
    ; Index = ZP_LW_LOC * 3 + ZP_LW_DECISION (0..11)
    lda ZP_LW_LOC
    asl a
    clc
    adc ZP_LW_LOC
    clc
    adc ZP_LW_DECISION
    tax
    lda lw_dlg_lo,x
    sta ZP_LW_PTR
    lda lw_dlg_hi,x
    sta ZP_LW_PTR+1
@put_dlg:
    lda ZP_LW_DIRTY
    ora #$40
    sta ZP_LW_DIRTY
    jsr lw_puts
    jmp @done

    ; P5: Status + Controls
@p5:
    lda ZP_LW_DIRTY
    and #$10
    beq @story
    lda ZP_LW_DIRTY
    and #$EF
    sta ZP_LW_DIRTY
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$02
    sta PPUADDR
    lda LW_RUN
    beq :+
    lda #<lw_cost
    ldx #>lw_cost
    ldy LW_RUN
    cpy #3
    bcc @actions
    lda #<lw_tools
    ldx #>lw_tools
@actions:
    sta ZP_LW_PTR
    stx ZP_LW_PTR+1
    jmp @mp
:
    lda ZP_LW_MODEL_ON
    bne @mo
    lda #<str_lw_moff
    sta ZP_LW_PTR
    lda #>str_lw_moff
    sta ZP_LW_PTR+1
    jmp @mp
@mo:
    lda #<str_lw_mon
    sta ZP_LW_PTR
    lda #>str_lw_mon
    sta ZP_LW_PTR+1
@mp:
    jsr lw_puts
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$42
    sta PPUADDR
    lda #<str_lw_ctrl
    ldx #>str_lw_ctrl
    ldy ZP_LW_DECISION
    beq :+
    lda #<lw_home
    ldx #>lw_home
    ldy LW_RUN
    beq :+
    lda #<lw_exit
    ldx #>lw_exit
:
    ldy ZP_LW_ARM
    beq :+
    lda #<str_lw_erase
    ldx #>str_lw_erase
:
    sta ZP_LW_PTR
    stx ZP_LW_PTR+1
    jsr lw_puts
    jmp @done

    ; A separate vblank pays for two rows of consequences. The story is
    ; derived entirely from the saved gate, lamp and two conversations.
@story:
    lda ZP_LW_DIRTY
    and #$40
    bne :+
    jmp @card_v1
:
    lda ZP_LW_DIRTY
    and #$BF
    sta ZP_LW_DIRTY
    jsr lw_cross_story
    bcs @draw_story
    lda ZP_LW_SPOKE
    and #3
    tax
    lda ZP_LW_DECISION
    beq @ending
    clc
    adc #3
    tay
    lda ZP_LW_SPOKE
    and #$C0
    beq @ordinary
    bmi @garden_lamp
    cpy #5
    bne @lit_dock
    cpx #3
    bne @lit_dock
    ldx #11
    bne @ending
@lit_dock:
    iny
    iny
    bne @ordinary
@garden_lamp:
    cpy #4
    bne @lit_beds
    cpx #3
    bne @lit_beds
    ldx #10
    bne @ending
@lit_beds:
    iny
    iny
    iny
    iny
@ordinary:
    tya
    tax
@ending:
    lda lw_story_lo,x
    sta ZP_LW_PTR
    lda lw_story_hi,x
    sta ZP_LW_PTR+1
@draw_story:
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$E2
    sta PPUADDR
    jsr lw_puts
    clc
    lda ZP_LW_PTR
    adc #29
    sta ZP_LW_PTR
    bcc :+
    inc ZP_LW_PTR+1
:
    lda #$22
    sta PPUADDR
    lda #$22
    sta PPUADDR
    jsr lw_puts
    jmp @done

@card_v1:
    lda ZP_LW_DIRTY
    and #$80
    beq @drain
    lda ZP_LW_DIRTY
    and #$7F
    sta ZP_LW_DIRTY
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    lda #<lw_c_hdr
    ldy #>lw_c_hdr
    jsr lw_puts_ay
    ldx ZP_LW_DECISION
    lda lw_c_gate_lo,x
    ldy lw_c_gate_hi,x
    jsr lw_puts_ay
    lda #<lw_c_lmp
    ldy #>lw_c_lmp
    jsr lw_puts_ay
    lda ZP_LW_SPOKE
    rol a
    rol a
    rol a
    and #3
    tax
    lda lw_c_lmp_lo,x
    ldy lw_c_lmp_hi,x
    jsr lw_puts_ay
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$E2
    sta PPUADDR
    lda #<lw_c_wit
    ldy #>lw_c_wit
    jsr lw_puts_ay
    lda ZP_LW_SPOKE
    and #3
    tax
    lda lw_c_wit_lo,x
    ldy lw_c_wit_hi,x
    jsr lw_puts_ay
    lda #<lw_c_own
    ldy #>lw_c_own
    jsr lw_puts_ay
    jmp @done

@drain:
    ldx #4
@dlp:
    lda ZP_LW_R_TAIL
    cmp ZP_LW_R_HEAD
    beq @done
    tay
    lda LW_RING,y
    pha
    iny
    tya
    and #$3F
    sta ZP_LW_R_TAIL
    pla
    cmp #$20
    bcc @dnx
    cmp #$7F
    bcs @dnx
    ldy ZP_LW_COL
    cpy #26
    bcs @dnx
    pha
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$62
    clc
    adc ZP_LW_COL
    sta PPUADDR
    pla
    sta PPUDATA
    inc ZP_LW_COL
@dnx:
    dex
    bne @dlp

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

lw_draw_backdrop:
    ; Row 2 ($2042): Title Banner
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$42
    sta PPUADDR
    lda #<str_lw_title
    sta ZP_LW_PTR
    lda #>str_lw_title
    sta ZP_LW_PTR+1
    jsr lw_puts
    ; Row 4 ($2082): Night Sky + Stars + Clouds + Chimney Smoke
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$82
    sta PPUADDR
    lda #<lw_bg_sky
    sta ZP_LW_PTR
    lda #>lw_bg_sky
    sta ZP_LW_PTR+1
    jsr lw_puts
    ; Row 5 ($20A2): Sailboat Sails | Greenhouse Roof | Gate Arch | Inn Gable Roof
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    lda #<lw_bg_roofs
    sta ZP_LW_PTR
    lda #>lw_bg_roofs
    sta ZP_LW_PTR+1
    jsr lw_puts
    ; Row 12 ($2182): Dialogue Bezel Top
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$82
    sta PPUADDR
    lda #<lw_bg_box
    sta ZP_LW_PTR
    lda #>lw_bg_box
    sta ZP_LW_PTR+1
    jmp lw_puts

lw_puts:
    ldy #0
@lp:
    lda (ZP_LW_PTR),y
    beq @dn
    sta PPUDATA
    iny
    bne @lp
@dn:
    rts

; =============================================================================
; Village Map & Memory-Reactive Dialogue Tables (Issue #28)
; =============================================================================
; Two-bit palette selections for the 16x16 background quadrants.
scene_attributes:
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $55,$55,$55,$55,$55,$55,$55,$55
    .byte $AA,$AA,$AA,$AA,$AA,$AA,$AA,$AA
    .byte $FF,$FF,$FF,$FF,$FF,$FF,$FF,$FF
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$00,$00,$00,$00,$00,$00
lw_pal:
    .byte $0F,$12,$28,$30
    .byte $0F,$02,$21,$32
    .byte $0F,$07,$17,$38
    .byte $0F,$0C,$2A,$39
lw_story_lo: .byte <lw_story_0,<lw_story_1,<lw_story_2,<lw_story_3,<lw_story_4,<lw_story_5,<lw_story_6,<lw_story_7,<lw_story_8,<lw_story_9,<lw_story_10,<lw_story_11
lw_story_hi: .byte >lw_story_0,>lw_story_1,>lw_story_2,>lw_story_3,>lw_story_4,>lw_story_5,>lw_story_6,>lw_story_7,>lw_story_8,>lw_story_9,>lw_story_10,>lw_story_11
lw_story_0:
    .byte "KIDS WAIT ACROSS THE BAY.   ",0
    .byte "A: HEAR BOTH BEFORE THE GATE",0
lw_story_1:
    .byte "FERRYMAN: BRING MY KIDS HOME",0
    .byte "TALK TO THE KEEPER AT BEDS. ",0
lw_story_2:
    .byte "KEEPER: OUR WINTER FOOD!    ",0
    .byte "TALK TO FERRYMAN AT DOCK.   ",0
lw_story_3:
    .byte "ONE TIDE. TWO PROMISES.     ",0
    .byte "THEN LIGHT THE LOSING SIDE. ",0
lw_story_4:
    .byte "THE FERRY BRINGS KIDS HOME. ",0
    .byte "SET LAMP WITH B AT THE BEDS.",0
lw_story_5:
    .byte "THE SEEDS WILL FEED US.     ",0
    .byte "SET LAMP WITH B AT THE DOCK.",0
lw_story_6:
    .byte "THE KIDS LAND BY LAMPLIGHT. ",0
    .byte "SALT CLAIMS THE WINTER CROP.",0
lw_story_7:
    .byte "THE BOAT SITS IN THE MUD.   ",0
    .byte "A LIT PATH LEADS INLAND.    ",0
lw_story_8:
    .byte "THE KIDS LAND IN MOONLIGHT. ",0
    .byte "WE SEARCH THE SALT FOR SEED.",0
lw_story_9:
    .byte "THE KIDS WAIT ACROSS THE BAY",0
    .byte "WE PLANT UNTIL MIDNIGHT.    ",0
lw_story_10:
    .byte "THE KIDS HELP DIG BY LAMP.  ",0
    .byte "WE FIND ONE DRY SEED JAR!   ",0
lw_story_11:
    .byte "KEEPER: I KNOW A FOOTPATH!  ",0
    .byte "BY LAMP WE WALK THEM HOME.  ",0
.assert * - lw_story_0 = 12 * 58, error, "each village scene needs two 28-column lines"
lw_worker_site: .byte 2,0,1 ; gate hand waits at the gate, then works at the chosen site
lw_lamp_col: .byte $A7,$AD
lw_lamp_offset: .byte 5,11
lw_lamp_flags: .byte $40,$C0
lw_lamp_lo: .byte <dock_lit,<beds_dark,<dock_dark,<beds_lit,<mud_lit,<seeds_dark,<mud_dark,<seeds_lit,<jam_lamp,<jam_moon,<jam_quay,<jam_rows
lw_lamp_hi: .byte >dock_lit,>beds_dark,>dock_dark,>beds_lit,>mud_lit,>seeds_dark,>mud_dark,>seeds_lit,>jam_lamp,>jam_moon,>jam_quay,>jam_rows
dock_lit:  .byte "A LAMP GUIDES THE FERRY.    ",0
beds_dark: .byte "KEEPER: BY MOONLIGHT THEN.  ",0
dock_dark: .byte "BOATMAN: ROW BY MOONLIGHT.  ",0
beds_lit:  .byte "A LAMP WARMS THE SEEDLINGS. ",0
mud_lit: .byte "I LIGHT AN EMPTY LANDING.   ",0
seeds_dark: .byte "WE SOW UNDER THE MOON.      ",0
mud_dark: .byte "EMPTY QUAY. I WALK HOME.    ",0
seeds_lit: .byte "WE SOW ANOTHER LIT ROW.     ",0
jam_lamp: .byte "I LIGHT THE JAMMED CHANNEL. ",0
jam_moon: .byte "MOONLIGHT ON THIRSTY ROWS.  ",0
jam_quay: .byte "I WAIT ON THE DARK QUAY.    ",0
jam_rows: .byte "MY LAMP WATCHES DRY ROWS.   ",0
lw_return_0: .byte "BACK! OUR FERRY HAS A LIGHT.",0
lw_return_1: .byte "KEEPER: TOO DARK TO DIG.    ",0
lw_return_2: .byte "BACK! WE SAIL BY MOONLIGHT. ",0
lw_return_3: .byte "KEEPER: TRY THE HIGH ROW!   ",0
lw_return_4: .byte "FERRYMAN: NO WAY ACROSS!    ",0
lw_return_5: .byte "BACK! WE SOW BY MOONLIGHT.  ",0
lw_return_6: .byte "FERRYMAN: NO LIGHT TO STEER.",0
lw_return_7: .byte "BACK! OUR LIT ROWS DRINK.   ",0
lw_return_lo: .byte <lw_return_0,<lw_return_1,<lw_return_2,<lw_return_3,<lw_return_4,<lw_return_5,<lw_return_6,<lw_return_7
lw_return_hi: .byte >lw_return_0,>lw_return_1,>lw_return_2,>lw_return_3,>lw_return_4,>lw_return_5,>lw_return_6,>lw_return_7
lw_bit_tbl:     .byte $01, $02

.ifdef FOUNDRY_STUDENT
lw_student_line: .byte "AT THE INN:",0
; A private draft is never read by NMI. Invalid or overlong answers abstain.
LW_DRAFT = $02C0                 ; 15 characters plus terminator
LW_POST = $02D1                  ; set by main, acknowledged once by NMI
LW_DRAFT_LEN = $02D0             ; $FF marks overflow
lw_safe_lo: .byte <lw_wait,<lw_slow,<lw_hold,<lw_go,<lw_stay,<lw_dark,<lw_boat
lw_safe_hi: .byte >lw_wait,>lw_slow,>lw_hold,>lw_go,>lw_stay,>lw_dark,>lw_boat
lw_wait: .byte " Hold on.",0
lw_slow: .byte " Go slow.",0
lw_hold: .byte " Wait here.",0
lw_go:   .byte " Go now.",0
lw_stay: .byte " Stay here.",0
lw_dark: .byte " Too dark.",0
lw_boat: .byte " No boat.",0
lw_abstain: .byte " [NO WORD]",0
lw_student_offsets: .byte 0,10,20,30,40,50,60
; tok512 cue Hut, followed by ferry access (+/-/?) and dock light (L/D/?).
lw_student_prompts:
    .word 1,320,323,450,450
    .word 1,320,323,496,450
    .word 1,320,323,464,450
    .word 1,320,323,496,438
    .word 1,320,323,464,438
    .word 1,320,323,496,455
    .word 1,320,323,464,455
.endif
lw_pr_lo:       .byte <lw_p0, <lw_p1, <lw_p2, <lw_p3, <lw_p4, <lw_p5, <lw_p6
lw_pr_hi:       .byte >lw_p0, >lw_p1, >lw_p2, >lw_p3, >lw_p4, >lw_p5, >lw_p6
lw_p0:          .word 1, 403        ; Jammed -> "Once"
lw_p1:          .word 1, 338        ; Ferry saved -> "She"
lw_p2:          .word 1, 346        ; Seed beds saved -> "He"

lw_bg_sky:
    .byte $20,$80,$20,$86,$87,$88,$20,$20,$20,$81,$20,$20,$80,$20,$20,$20,$20,$86,$87,$88,$20,$20,$DF,$20,$20,$80,$20,$20, 0
lw_bg_roofs:
    .byte $20,$C4,$C5,$20,$20,$DD,$20,$20,$C9,$CA,$C9,$CA,$20,$20,$20,$CD,$CE,$20,$20,$DD,$20,$D3,$D4,$D5,$20,$20,$20,$20, 0
lw_sky_lo:      .byte <sky_jam, <sky_fer, <sky_bed
lw_sky_hi:      .byte >sky_jam, >sky_fer, >sky_bed
sky_jam:
    .byte $20,$C6,$C7,$C8,$20,$DE,$20,$20,$CB,$CB,$CB,$CB,$20,$20,$20,$D1,$D2,$20,$20,$DE,$20,$D6,$D7,$D8,$20,$20,$20,$20, 0
sky_fer:
    .byte $20,$C6,$C7,$C8,$20,$DE,$20,$20,$CC,$CC,$CC,$CC,$20,$20,$20,$CF,$D0,$20,$20,$DE,$20,$D6,$D7,$D8,$20,$20,$20,$20, 0
sky_bed:
    .byte $20,$C6,$C7,$C8,$20,$DE,$20,$20,$CB,$CB,$CB,$CB,$20,$20,$20,$D1,$D2,$20,$20,$DE,$20,$D6,$D7,$D8,$20,$20,$20,$20, 0
lw_bg_box:
    .byte $C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1, 0

lw_map_lo:      .byte <m_jam, <m_fer, <m_bed
lw_map_hi:      .byte >m_jam, >m_fer, >m_bed
m_jam:          .byte $17,"DOCK  ",$18,"BEDS  ",$19,"GATE! ",$1A,"INN  ", 0
m_fer:          .byte $17,"FERRY ",$0A,"DRY   ",$19,"OPEN  ",$1A,"INN  ", 0
m_bed:          .byte $0B,"MUD   ",$18,"LUSH! ",$19,"SHUT  ",$1A,"INN  ", 0

lw_dlg_lo:
    .byte <d_dk0, <d_dk1, <d_dk2
    .byte <d_gd0, <d_gd1, <d_gd2
    .byte <d_gt0, <d_gt1, <d_gt2
    .byte <d_in0, <d_in1, <d_in2
lw_dlg_hi:
    .byte >d_dk0, >d_dk1, >d_dk2
    .byte >d_gd0, >d_gd1, >d_gd2
    .byte >d_gt0, >d_gt1, >d_gt2
    .byte >d_in0, >d_in1, >d_in2

d_dk0:     .byte "KIT: I COUNT SHOES IN PAIRS.", 0
d_dk1:     .byte "FERRYMAN: YOU SAVED MY RUN! ", 0
d_dk1_wit: .byte "FERRYMAN: YOU KEPT YOUR WORD", 0
d_dk2:     .byte "FERRYMAN: BOAT STUCK IN MUD.", 0

d_gd0:     .byte "NELL: SALT IN MY SEED JARS! ", 0
d_gd1:     .byte "KEEPER: SALT BURNT THE BEDS.", 0
d_gd2:     .byte "KEEPER: YOU SAVED THE SEEDS!", 0
d_gd2_wit: .byte "KEEPER: JUST AS YOU PROMISED", 0

d_gt0: .byte "TIDE GATE: A:FERRY  B:SEEDS ", 0
d_gt1: .byte "GATE OPEN -> FERRY CHANNEL. ", 0
d_gt2: .byte "GATE SHUT -> SEED BEDS SAFE.", 0

d_in0: .byte "INN BOARD: A:HEAR RUMOR     ", 0
d_in1: .byte "INN: FERRY SAVED! (A:RUMOR) ", 0
d_in2: .byte "INN: SEEDS SAVED! (A:RUMOR) ", 0

lw_rm_lo:       .byte <rm0, <rm1, <rm2, <lw_rm3, <lw_rm4, <lw_rm5, <lw_rm6
lw_rm_hi:       .byte >rm0, >rm1, >rm2, >lw_rm3, >lw_rm4, >lw_rm5, >lw_rm6
rm0:            .byte "[AUTH] TIDE STILL RISING. ", 0
rm1:            .byte "[AUTH] FERRY BELLS RING!  ", 0
rm2:            .byte "[AUTH] GREEN SHOOTS SPROUT", 0

lw_px_lo:        .byte <lw_px0, <lw_px1, <lw_px2, <lw_px3, <lw_px4, <lw_px5, <lw_px6
lw_px_hi:        .byte >lw_px0, >lw_px1, >lw_px2, >lw_px3, >lw_px4, >lw_px5, >lw_px6
lw_px0:          .byte "INN: Once", 0
lw_px1:          .byte "INN: She", 0
lw_px2:          .byte "INN: He", 0

lw_rm3: .byte "[AUTH] FERRY BY LAMPLIGHT.",0
lw_px3: .byte "DOCK LIT: One",0
lw_p3: .word 1,385
lw_rm4: .byte "[AUTH] DOCK LIT, BEDS SAFE",0
lw_px4: .byte "DOCK LIT: Tim",0
lw_p4: .word 1,326
lw_rm5: .byte "[AUTH] FERRY UP. BEDS LIT.",0
lw_px5: .byte "BEDS LIT: Once",0
lw_p5: .word 1,403
lw_rm6: .byte "[AUTH] GREEN BEDS GLOW.",0
lw_px6: .byte "BEDS GLOW: The",0
lw_p6: .word 1,291
str_lw_title:    .byte "    LOW WATER VILLAGE   ",$1F,"   ", 0
str_lw_skip:     .byte "INN: [QUIET NIGHT TONIGHT]", 0
str_lw_mon:      .byte "GOSSIP: LIVE (SEL:QUIET)    ", 0
str_lw_moff:     .byte "GOSSIP: QUIET (SEL:LIVE)    ", 0
str_lw_ctrl:     .byte "L/R:WALK A:TALK B:LAMP/GATE ", 0
str_lw_erase:    .byte "START AGAIN = ERASE VILLAGE ", 0

; A two-tile boat moves past the three shoals under the current hazard.
; Always clear the sail row when leaving, even on a mid-run retreat.
lw_channel:
    lda #$22
    sta PPUADDR
    lda #$82
    sta PPUADDR
    ldx #26
    lda #$20
    ldy LW_RUN
    cpy #3
    bcc :+
    lda #$A1
:
    sta PPUDATA
    dex
    bne :-
    cpy #3
    bcc @done
    lda #$22
    sta PPUADDR
    lda lw_station-3,y
    sta PPUADDR
    lda #$C4
    sta PPUDATA
    lda #$C5
    sta PPUDATA
    lda #$22
    sta PPUADDR
    lda lw_station-3,y
    clc
    adc #32
    sta PPUADDR
    lda #$C6
    sta PPUDATA
    lda #$C7
    sta PPUDATA
@done:
    rts
lw_puts_ay:
    sta ZP_LW_PTR
    sty ZP_LW_PTR+1
    jmp lw_puts
lw_c_hdr: .byte "CARD V1 ",0
lw_c_lmp: .byte " LAMP:",0
lw_c_wit: .byte "WIT:",0
lw_c_own: .byte "  6502 FLAGS ONLY",0
lw_g0: .byte "JAMMED",0
lw_g1: .byte "FERRY ",0
lw_g2: .byte "BEDS  ",0
lw_w0: .byte "NONE",0
lw_w1: .byte "DOCK",0
lw_w2: .byte "BEDS",0
lw_w3: .byte "BOTH",0
lw_c_gate_lo: .lobytes lw_g0,lw_g1,lw_g2
lw_c_gate_hi: .hibytes lw_g0,lw_g1,lw_g2
lw_c_lmp_lo:  .lobytes lw_w0,lw_w1,lw_w0,lw_w2
lw_c_lmp_hi:  .hibytes lw_w0,lw_w1,lw_w0,lw_w2
lw_c_wit_lo:  .lobytes lw_w0,lw_w1,lw_w2,lw_w3
lw_c_wit_hi:  .hibytes lw_w0,lw_w1,lw_w2,lw_w3
lw_station: .byte $65,$6E,$77,$77,$6E,$65

.include "src/runtime/tokens4nes_rt_bundle.inc"

.ifdef BAKED_PREFIX
.include "src/runtime/prefix.inc"
.endif

.include "examples/low_water/crossing.inc"
