; =============================================================================
; Intermission Club - NES Basement Comedy & Storytelling Prototype (Issue #27)
; =============================================================================
; Independent SXROM reference cartridge built on tokens4nes_rt_bundle.inc.
; Features:
;   - Pad-first 3-press suggestion: Prop (L/R) + Grievance (U/D) + A Perform!
;   - Two isolated rooms (SELECT): ALL-AGES (default) vs AFTER HOURS (explicit,
;     separate authored pools & full stage buffer wipe on room switch!).
;   - Immediate authored emcee warm-up + 3-beat set (Setup -> Live 4-tok tag or
;     instant Authored tag -> Prop Callback) + original 2A03 rimshot cue!
;   - Captions always on; B cancels live prep cleanly with 0 stale tokens.
; =============================================================================

.include "tables/table_defs.inc"
.include "src/zp_defs.inc"
.include "src/nes_hw.inc"

ZP_IC_PROP      = $B0   ; 0=TOASTER, 1=UMBRELLA, 2=METRONOME
ZP_IC_GRIEV     = $B1   ; 0=NOISE, 1=LATE FEE, 2=STUCK ON
ZP_IC_ROOM      = $B2   ; 0=ALL-AGES, 1=AFTER HOURS (strictly isolated!)
ZP_IC_MODEL_ON  = $B3   ; 1=LIVE tag, 0=AUTH instant control
ZP_IC_LIVE      = $B4   ; 1=generating 4-token tag
ZP_IC_REQ_ID    = $B5
ZP_IC_DIRTY     = $B6   ; bit0=hdr/room, bit1=pal, bit2=stage_clr, bit3=selectors, bit4=beats
ZP_IC_COL       = $B7
ZP_IC_ROW       = $B8
ZP_IC_R_HEAD    = $B9
ZP_IC_R_TAIL    = $BA
ZP_IC_PAD_NEW   = $BB
ZP_IC_PAD_OLD   = $BC
ZP_IC_PTR       = $BD   ; 2B ($BD-$BE)
ZP_IC_PERFORMED = $BF   ; 1=set performed

IC_RING         = $0280 ; 64-byte ASCII ring buffer ($0280-$02BF)
IC_FRAMES       = $02C7 ; frames remaining in a short booking, zero for an open set
IC_LATE         = $02C8 ; NMI marked a missed cue
IC_MATCH        = $02C1 ; allowed callback index, or zero
IC_WORD_LEN     = $02C2 ; saturates at five for non-matching long words
IC_WORD         = $02C3 ; four ASCII letters
IC_WARM_IDX     = $02C0 ; Backstage warm-up terrible house joke index (0..2)

IC_UP_HELD = $02C9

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
    sta ZP_IC_PAD_OLD
@v2: bit PPUSTATUS
    bpl @v2

    jsr rt_init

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
    ldx #8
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
    ; Clear NT0 + attribute table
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
    ldx #64
    lda #0
@at:
    sta PPUDATA
    dex
    bne @at

    ; A proscenium above the marquee. Both boards carry these original
    ; low-page curtain, footlight and microphone tiles.
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$22
    sta PPUADDR
    ldx #0
@marquee:
    lda ic_marquee,x
    sta PPUDATA
    inx
    cpx #28
    bne @marquee

    ; Enable APU pulse + noise for brief original mic-tap / rimshot cue
    lda #$09
    sta APU_STATUS

    lda #0
    sta ZP_IC_PROP
    sta ZP_IC_GRIEV
    sta ZP_IC_ROOM                  ; All-Ages default
    sta ZP_IC_LIVE
    sta ZP_IC_PERFORMED
    sta ZP_TOP_K
    lda #1
    sta ZP_IC_MODEL_ON
    lda #$2B                        ; hdr/room + pal + selectors($08) + status/ctrl($20)
    sta ZP_IC_DIRTY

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

ic_main:
    lda ZP_IC_LIVE
    beq :+
    jmp ic_step_live
:
    lda ZP_IC_PAD_NEW
    beq ic_main
    pha
    lda #0
    sta ZP_IC_PAD_NEW
    pla
    tax

    cpx #$88
    bne :+
    lda #180
    sta IC_FRAMES
    jsr ic_perform_set
    jmp ic_main
:
    txa
    ; LEFT/RIGHT ($02/$01): cycle Prop (0..3, where 3=CLASSIFIED MEMO refusal!)
    and #$03
    beq @chk_ud
    lda ZP_IC_PROP
    clc
    adc #1
    cmp #4
    bcc :+
    lda #0
:
    sta ZP_IC_PROP
    lda ZP_IC_DIRTY
    ora #$08                        ; redraw Prop & Grievance selectors!
    sta ZP_IC_DIRTY
    jmp ic_main

@chk_ud:
    txa
    and #$0C
    beq @chk_b_idle
    lda ZP_IC_GRIEV
    clc
    adc #1
    cmp #3
    bcc :+
    lda #0
:
    sta ZP_IC_GRIEV
    lda ZP_IC_DIRTY
    ora #$08                        ; redraw Prop & Grievance selectors!
    sta ZP_IC_DIRTY
    jmp ic_main

@chk_b_idle:
    ; B ($40) when idle: Backstage mic-check squeak + terrible house warm-up joke!
    txa
    and #$40
    beq @chk_sel
    lda #$86
    sta APU_SQ1_VOL
    lda #$28                        ; squeaky mic feedback pitch
    sta APU_SQ1_LO
    lda #$08
    sta APU_SQ1_HI
    lda #0
    sta ZP_IC_COL
    sta ZP_IC_R_HEAD
    sta ZP_IC_R_TAIL
    ; Request the clear before pushing text, so the NMI never draws joke
    ; characters that a later clear would erase.
    lda ZP_IC_DIRTY
    ora #$04
    sta ZP_IC_DIRTY
    ldx IC_WARM_IDX
    lda ic_warm_lo,x
    sta ZP_XPTR
    lda ic_warm_hi,x
    sta ZP_XPTR+1
    jsr ic_push_str
    inc IC_WARM_IDX
    lda IC_WARM_IDX
    cmp #3
    bcc :+
    lda #0
    sta IC_WARM_IDX
:
    jmp ic_main

@chk_sel:
    ; SELECT ($20): switch room ALL-AGES <-> AFTER HOURS & WIPE stage state (strict isolation!)
    txa
    and #$20
    beq @chk_start
    lda ZP_IC_ROOM
    eor #1
    sta ZP_IC_ROOM
    lda #0
    sta ZP_IC_PERFORMED
    sta IC_MATCH
    sta IC_WORD_LEN
    sta ZP_IC_R_HEAD
    sta ZP_IC_R_TAIL
    lda ZP_IC_DIRTY
    ora #$17                        ; clear setup, tag and callback when changing rooms
    sta ZP_IC_DIRTY
    jmp ic_main

@chk_start:
    ; START ($10): toggle MODEL ON/OFF
    txa
    and #$10
    beq @chk_a
    lda ZP_IC_MODEL_ON
    eor #1
    sta ZP_IC_MODEL_ON
    lda ZP_IC_DIRTY
    ora #$20                        ; redraw status/ctrl only
    sta ZP_IC_DIRTY
    jmp ic_main

@chk_a:
    txa
    and #$80
    bne :+
    jmp ic_main
:
    lda #0
    sta IC_FRAMES
    jsr ic_perform_set
    jmp ic_main

ic_step_live:
    jsr rt_step
    cmp #RT_FRAG
    beq @frag
    cmp #RT_DONE
    beq @done
    cmp #RT_CANCEL
    beq @cancel
    cmp #RT_BUSY
    bne :+
    jmp ic_main
:
    jmp @cancel

@frag:
    lda ZP_IC_REQ_ID
    jsr rt_get_fragment
    beq :+
    jsr ic_emit_tok
:
    jmp ic_main

@done:
    lda ZP_IC_REQ_ID
    jsr rt_get_fragment
    beq :+
    jsr ic_emit_tok
:
    lda #0
    sta ZP_IC_LIVE
    lda #1
    sta ZP_IC_PERFORMED
    jsr ic_close_word
    ; Play brief original 2A03 rimshot noise tap on payoff
    lda #$34
    sta APU_NOI_VOL
    lda #$04
    sta APU_NOI_LO
    lda #$18
    sta APU_NOI_HI
    lda ZP_IC_DIRTY
    ora #$10                        ; draw Beat 3 callback!
    sta ZP_IC_DIRTY
    jmp ic_main

@cancel:
    lda #0
    sta IC_MATCH
    sta IC_WORD_LEN
    sta ZP_IC_LIVE
    lda ZP_IC_R_HEAD
    sta ZP_IC_R_TAIL
    lda #1
    sta ZP_IC_PERFORMED
    lda IC_LATE
    beq @manual_cut
    lda ZP_IC_DIRTY
    ora #$10
    sta ZP_IC_DIRTY
    jmp ic_main
@manual_cut:
    lda ZP_IC_DIRTY
    ora #$14
    sta ZP_IC_DIRTY
    lda #<str_ic_skip
    sta ZP_XPTR
    lda #>str_ic_skip
    sta ZP_XPTR+1
    jsr ic_push_str
    jmp ic_main

ic_perform_set:
    lda #0
    sta IC_LATE
    sta ZP_IC_COL
    sta ZP_IC_ROW
    sta ZP_IC_R_HEAD
    sta ZP_IC_R_TAIL
    sta ZP_IC_PERFORMED
    sta IC_MATCH
    sta IC_WORD_LEN
    ; Brief mic-tap pulse cue
    lda #$86
    sta APU_SQ1_VOL
    lda #$60
    sta APU_SQ1_LO
    lda #$19
    sta APU_SQ1_HI
    lda ZP_IC_DIRTY
    ora #$14                        ; clear stage + draw setup & callback beats!
    sta ZP_IC_DIRTY

    ; Prop 3 ("CLASSIFIED MEMO"): explicit in-character refusal without live call (#27)
    lda ZP_IC_PROP
    cmp #3
    beq @refuse_prop
    lda ZP_IC_MODEL_ON
    beq @auth_tag
    lda ZP_SELFTEST
    cmp #1
    bne @auth_tag

    ldx ZP_IC_PROP
    lda ic_px_lo,x
    sta ZP_XPTR
    lda ic_px_hi,x
    sta ZP_XPTR+1
    jsr ic_push_str
    ldx ZP_IC_PROP
    lda ic_pr_lo,x
    sta ZP_RT_PROMPT_PTR
    lda ic_pr_hi,x
    sta ZP_RT_PROMPT_PTR+1
    lda #2
    sta ZP_RT_PROMPT_LEN
    lda #4
    sta ZP_RT_MAX_GEN
    jsr rt_begin_job
    bcs @auth_tag
    sta ZP_IC_REQ_ID
    lda #1
    sta ZP_IC_LIVE
    rts

@refuse_prop:
    lda #<str_ic_refuse
    sta ZP_XPTR
    lda #>str_ic_refuse
    sta ZP_XPTR+1
    jmp @auth_push

@auth_tag:
    lda ZP_IC_ROOM
    beq @auth_fam
    lda #<str_ic_tag_ah
    sta ZP_XPTR
    lda #>str_ic_tag_ah
    sta ZP_XPTR+1
    jmp @auth_push
@auth_fam:
    lda #<str_ic_tag_fam
    sta ZP_XPTR
    lda #>str_ic_tag_fam
    sta ZP_XPTR+1
@auth_push:
    jsr ic_push_str
    lda #1
    sta ZP_IC_PERFORMED
    rts

ic_emit_tok:
    sta ZP_CNT
    ldy #0
@lp:
    lda PRG_TOK_BUF,y
    pha
    tya
    pha
    lda PRG_TOK_BUF,y
    jsr ic_match_char
    pla
    tay
    pla
    jsr ic_ring_push
    iny
    cpy ZP_CNT
    bne @lp
    rts

ic_match_char:
    ora #$20
    cmp #'a'
    bcc ic_close_word
    cmp #('z'+1)
    bcs ic_close_word
    ldx IC_WORD_LEN
    cpx #4
    bcs @long
    sta IC_WORD,x
    inc IC_WORD_LEN
    rts
@long:
    lda #5
    sta IC_WORD_LEN
    rts
ic_close_word:
    ldx #2
@candidate:
    lda ic_word_size,x
    cmp IC_WORD_LEN
    bne @next
    txa
    asl a
    asl a
    tay
    stx ZP_T2
    ldx #0
@letter:
    lda ic_words,y
    cmp IC_WORD,x
    bne @miss
    iny
    inx
    cpx IC_WORD_LEN
    bcc @letter
    ldx ZP_T2
    inx
    stx IC_MATCH
    jmp @clear
@miss:
    ldx ZP_T2
@next:
    dex
    bpl @candidate
@clear:
    lda #0
    sta IC_WORD_LEN
    rts
ic_word_size: .byte 3,4,4
ic_words: .byte "day ","time","lily"

ic_push_str:
    ldy #0
@lp:
    lda (ZP_XPTR),y
    beq @dn
    jsr ic_ring_push
    iny
    bne @lp
@dn:
    rts

ic_ring_push:
    ldx ZP_IC_R_HEAD
    sta IC_RING,x
    inx
    txa
    and #$3F
    cmp ZP_IC_R_TAIL
    beq @full
    sta ZP_IC_R_HEAD
@full:
    rts

; =============================================================================
; Bounded 60 Hz NMI Handler (Zero Mapper Writes, < 1,500 Cycles)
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
    lda ZP_IC_PAD_OLD
    eor #$FF
    and ZP_NMI_TMP0
    sta ZP_NMI_TMP1
    lda ZP_NMI_TMP0
    sta ZP_IC_PAD_OLD

    lda ZP_IC_LIVE
    beq @not_live
    lda ZP_NMI_TMP1
    and #$20
    beq :+
    ora ZP_IC_PAD_NEW               ; apply the requested room after cancellation
    sta ZP_IC_PAD_NEW
:
    lda IC_LATE
    bne @cancel_now
    lda ZP_NMI_TMP1
    and #$60
    beq @clock
    lda #0
    sta IC_LATE
    sta IC_FRAMES
    beq @cancel_now
@clock:
    lda IC_FRAMES
    beq @no_pad
    dec IC_FRAMES
    bne @no_pad
    lda #1
    sta IC_LATE
    sta ZP_RT_CANCEL_REQ
    lda ZP_IC_R_HEAD
    sta ZP_IC_R_TAIL
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$23
    sta PPUADDR
    ldx ZP_IC_ROOM
    lda ic_closer_lo,x
    sta ZP_IC_PTR
    lda ic_closer_hi,x
    sta ZP_IC_PTR+1
    jsr ic_puts
    jmp @done
@cancel_now:
    lda #1
    sta ZP_RT_CANCEL_REQ
    jmp @no_pad
@not_live:
    ; Delay this single-button command until release so holding it for a
    ; short slot cannot change the show or model mode before admission.
    lda ZP_NMI_TMP0
    and #$08
    beq @release_modifier
    lda ZP_NMI_TMP1
    and #$80
    beq @arm_modifier
    lda #0
    sta IC_UP_HELD
    lda #$88
    sta ZP_NMI_TMP1
    bne @post_edges
@arm_modifier:
    lda ZP_NMI_TMP1
    and #$08
    beq @post_edges
    lda #1
    sta IC_UP_HELD
    lda ZP_NMI_TMP1
    and #$F7
    sta ZP_NMI_TMP1
    jmp @post_edges
@release_modifier:
    lda IC_UP_HELD
    beq @post_edges
    lda #0
    sta IC_UP_HELD
    lda ZP_NMI_TMP1
    ora #$08
    sta ZP_NMI_TMP1
@post_edges:
    lda ZP_NMI_TMP1
    ora ZP_IC_PAD_NEW
    sta ZP_IC_PAD_NEW
@no_pad:

    ; P1: Palette (Green for All-Ages, Amber for After Hours!)
    lda ZP_IC_DIRTY
    and #$02
    beq @p2
    lda ZP_IC_DIRTY
    and #$FD
    sta ZP_IC_DIRTY
    bit PPUSTATUS
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #0
    lda ZP_IC_ROOM
    bne @pal_ah
@pg:
    lda ic_pal_green,x
    sta PPUDATA
    inx
    cpx #4
    bne @pg
    jmp @done
@pal_ah:
    lda ic_pal_amber,x
    sta PPUDATA
    inx
    cpx #4
    bne @pal_ah
    jmp @done

    ; P2: Clear stage tag row ($2223..$225C)
@p2:
    lda ZP_IC_DIRTY
    and #$04
    beq @p3
    lda ZP_IC_DIRTY
    and #$FB
    sta ZP_IC_DIRTY
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$23
    sta PPUADDR
    ldx #26
    lda #$20
@c1:
    sta PPUDATA
    dex
    bne @c1
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$63
    sta PPUADDR
    ldx #26
    lda #$20
@c2:
    sta PPUDATA
    dex
    bne @c2
    stx ZP_IC_COL                   ; X reached zero at the end of the clear
    jmp @done

    ; P3: Header & Room banner
@p3:
    lda ZP_IC_DIRTY
    and #$01
    beq @p4
    lda ZP_IC_DIRTY
    and #$FE
    sta ZP_IC_DIRTY
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$42
    sta PPUADDR
    lda #<str_ic_title
    sta ZP_IC_PTR
    lda #>str_ic_title
    sta ZP_IC_PTR+1
    jsr ic_puts
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$82
    sta PPUADDR
    lda ZP_IC_ROOM
    bne @rm_ah
    lda #<str_ic_rm_fam
    sta ZP_IC_PTR
    lda #>str_ic_rm_fam
    sta ZP_IC_PTR+1
    jmp @rm_p
@rm_ah:
    lda #<str_ic_rm_ah
    sta ZP_IC_PTR
    lda #>str_ic_rm_ah
    sta ZP_IC_PTR+1
@rm_p:
    jsr ic_puts
    jmp @done

    ; P4: Prop & Grievance selectors ONLY (~1,150 cyc < 2,273 VBlank budget!)
@p4:
    lda ZP_IC_DIRTY
    and #$08
    bne :+
    jmp @p4b
:
    lda ZP_IC_DIRTY
    and #$F7
    sta ZP_IC_DIRTY
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$E2
    sta PPUADDR
    lda #<str_ic_prop_lbl
    sta ZP_IC_PTR
    lda #>str_ic_prop_lbl
    sta ZP_IC_PTR+1
    jsr ic_puts
    ldx ZP_IC_PROP
    lda ic_prop_lo,x
    sta ZP_IC_PTR
    lda ic_prop_hi,x
    sta ZP_IC_PTR+1
    jsr ic_puts

    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$22
    sta PPUADDR
    lda #<str_ic_grv_lbl
    sta ZP_IC_PTR
    lda #>str_ic_grv_lbl
    sta ZP_IC_PTR+1
    jsr ic_puts
    ldx ZP_IC_GRIEV
    lda ic_grv_lo,x
    sta ZP_IC_PTR
    lda ic_grv_hi,x
    sta ZP_IC_PTR+1
    jsr ic_puts
    jmp @done

    ; P4b: Model status + controls (~1,150 cyc < 2,273 VBlank budget!)
@p4b:
    lda ZP_IC_DIRTY
    and #$20
    bne :+
    jmp @p5
:
    lda ZP_IC_DIRTY
    and #$DF
    sta ZP_IC_DIRTY
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$02
    sta PPUADDR
    lda ZP_IC_MODEL_ON
    bne @m_on
    lda #<str_ic_moff
    sta ZP_IC_PTR
    lda #>str_ic_moff
    sta ZP_IC_PTR+1
    jmp @m_p
@m_on:
    lda #<str_ic_mon
    sta ZP_IC_PTR
    lda #>str_ic_mon
    sta ZP_IC_PTR+1
@m_p:
    jsr ic_puts
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$42
    sta PPUADDR
    lda #<str_ic_ctrl
    sta ZP_IC_PTR
    lda #>str_ic_ctrl
    sta ZP_IC_PTR+1
    jsr ic_puts
    jmp @done

    ; P5: Beat 1 (Setup) + Beat 3 (Callback)
@p5:
    lda ZP_IC_DIRTY
    and #$10
    bne :+
    jmp @drain
:
    lda ZP_IC_DIRTY
    and #$EF
    sta ZP_IC_DIRTY
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    lda ZP_IC_LIVE
    ora ZP_IC_PERFORMED
    bne :+
    lda #<ic_blank
    sta ZP_IC_PTR
    lda #>ic_blank
    sta ZP_IC_PTR+1
    jmp @s_dr
:
    lda ZP_IC_ROOM
    bne @s_ah
    ldx ZP_IC_PROP
    lda ic_set_fam_lo,x
    sta ZP_IC_PTR
    lda ic_set_fam_hi,x
    sta ZP_IC_PTR+1
    jmp @s_dr
@s_ah:
    ldx ZP_IC_PROP
    lda ic_set_ah_lo,x
    sta ZP_IC_PTR
    lda ic_set_ah_hi,x
    sta ZP_IC_PTR+1
@s_dr:
    jsr ic_puts
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    lda ZP_IC_LIVE
    beq @payoff
    lda #<ic_business
    sta ZP_IC_PTR
    lda #>ic_business
    bne @callback_hi
@payoff:
    lda ZP_IC_PERFORMED
    bne :+
    lda #<ic_blank
    sta ZP_IC_PTR
    lda #>ic_blank
    bne @callback_hi
:
    ldx IC_MATCH
    beq @fallback_cb
    lda ic_echo_lo-1,x
    sta ZP_IC_PTR
    lda ic_echo_hi-1,x
    bne @callback_hi
@fallback_cb:
    ldx ZP_IC_GRIEV
    lda ic_cb_lo,x
    sta ZP_IC_PTR
    lda ic_cb_hi,x
@callback_hi:
    sta ZP_IC_PTR+1
    jsr ic_puts
    jmp @done

    ; Drain up to 4 chars/frame from IC_RING -> Beat 2 tag row ($2223)
@drain:
    ldx #4
@dlp:
    lda ZP_IC_R_TAIL
    cmp ZP_IC_R_HEAD
    beq @done
    tay
    lda IC_RING,y
    pha
    iny
    tya
    and #$3F
    sta ZP_IC_R_TAIL
    pla
    cmp #$20
    bcc @dnx
    cmp #$7F
    bcs @dnx
    ldy ZP_IC_COL
    cpy #26
    bcs @dnx
    pha
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$23
    clc
    adc ZP_IC_COL
    sta PPUADDR
    pla
    sta PPUDATA
    inc ZP_IC_COL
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

ic_puts:
    ldy #0
@lp:
    lda (ZP_IC_PTR),y
    beq @dn
    sta PPUDATA
    iny
    bne @lp
@dn:
    rts

; =============================================================================
; Static Tables (Original All-Ages & After Hours Pools - Issue #27)
; =============================================================================
ic_marquee:
    .byte $15,$15,$15,$15,$05,$05,$05,$05,$05,$05,$05,$05,$05,$14
    .byte $14,$05,$05,$05,$05,$05,$05,$05,$05,$05,$15,$15,$15,$15
ic_pal_green:
    .byte $0F,$04,$26,$37
ic_pal_amber:   .byte $0F, $17, $27, $37

ic_pr_lo:       .byte <ic_p0, <ic_p1, <ic_p2
ic_pr_hi:       .byte >ic_p0, >ic_p1, >ic_p2
ic_p0:          .word 1, 385        ; BOS + " One"
ic_p1:          .word 1, 403        ; BOS + " Once"
ic_p2:          .word 1, 326        ; BOS + " Tim"
ic_px_lo:       .byte <ic_px0, <ic_px1, <ic_px2
ic_px_hi:       .byte >ic_px0, >ic_px1, >ic_px2
ic_px0:         .byte "COMIC: One", 0
ic_px1:         .byte "COMIC: Once", 0
ic_px2:         .byte "COMIC: Tim", 0

ic_prop_lo:     .byte <sp0, <sp1, <sp2, <sp3
ic_prop_hi:     .byte >sp0, >sp1, >sp2, >sp3
sp0:            .byte "HAUNTED TOASTER  ", 0
sp1:            .byte "SHY UMBRELLA     ", 0
sp2:            .byte "LOUD METRONOME   ", 0
sp3:            .byte "CLASSIFIED MEMO  ", 0

ic_grv_lo:      .byte <sg0, <sg1, <sg2
ic_grv_hi:      .byte >sg0, >sg1, >sg2
sg0:            .byte "NOISE COMPLAINT  ", 0
sg1:            .byte "OVERDUE LATE FEE ", 0
sg2:            .byte "STUCK ON REPEAT  ", 0

ic_set_fam_lo:  .byte <sf0, <sf1, <sf2, <sf3
ic_set_fam_hi:  .byte >sf0, >sf1, >sf2, >sf3
sf0:            .byte "EMCEE: TOASTER KEPT SINGING ", 0
sf1:            .byte "EMCEE: UMBRELLA FEARED RAIN ", 0
sf2:            .byte "EMCEE: METRONOME KEPT TEMPO ", 0
sf3:            .byte "EMCEE: NO SECRETS ON STAGE! ", 0

ic_set_ah_lo:   .byte <sa0, <sa1, <sa2, <sa3
ic_set_ah_hi:   .byte >sa0, >sa1, >sa2, >sa3
sa0:            .byte "LATE: TOASTER FILED TAXES!  ", 0
sa1:            .byte "LATE: UMBRELLA QUIT IN SUN! ", 0
sa2:            .byte "LATE: METRONOME JUDGED US!  ", 0
sa3:            .byte "LATE: REDACTED! NEXT PROP!  ", 0

ic_echo_lo: .byte <ic_day,<ic_time,<ic_lily
ic_echo_hi: .byte >ic_day,>ic_time,>ic_lily
ic_day:  .byte "CALLBACK: WHAT A DAY.       ",0
ic_time: .byte "CALLBACK: RIGHT ON TIME.    ",0
ic_lily: .byte "CALLBACK: TAKE A BOW, LILY. ",0
ic_blank: .byte "                            ",0
ic_business: .byte "THE EMCEE SIPS COLD COFFEE. ",0
ic_cb_lo:       .byte <cb0, <cb1, <cb2
ic_cb_hi:       .byte >cb0, >cb1, >cb2
cb0:            .byte "CALLBACK: STILL TOO LOUD ",$1B,$1B,$1B, 0
cb1:            .byte "CALLBACK: FINE STILL DUE ",$1B,$1B,$1B, 0
cb2:            .byte "CALLBACK: CLICK FOREVER! ",$1B,$1B,$1B, 0

ic_warm_lo:     .byte <wm0, <wm1, <wm2
ic_warm_hi:     .byte >wm0, >wm1, >wm2
wm0:            .byte "[MIC] WHY DID 6502 BLUSH? ", 0
wm1:            .byte "[MIC] IT SAW A NAKED BUS! ", 0
wm2:            .byte "[MIC] TAP TAP... ANYBODY? ", 0

str_ic_title:    .byte "  ",$15,$14," INTERMISSION CLUB ",$14,$15,"   ", 0
str_ic_rm_fam:   .byte $1E," ROOM: ALL-AGES   SEL:ROOM ", 0
str_ic_rm_ah:    .byte $1E," ROOM: AFTER HOURS SEL:ROOM", 0
str_ic_prop_lbl: .byte "PROP (L/R): ", 0
str_ic_grv_lbl:  .byte "GRIPE (U/D):", 0
str_ic_live_pfx: .byte "COMIC: ", 0
str_ic_refuse:   .byte "[REFUSED] NO REAL SECRETS!", 0
str_ic_tag_fam:  .byte "COMIC: CROWD CHEERS WARMLY", 0
str_ic_tag_ah:   .byte "COMIC: HECKLER LAUGHS LOUD", 0
ic_closer_lo: .byte <ic_early,<ic_late_show
ic_closer_hi: .byte >ic_early,>ic_late_show
ic_early: .byte "[AUTH] THE TOAST BOWS.    ",0
ic_late_show: .byte "[AUTH] BILL THE MIC.      ",0
str_ic_skip:     .byte "COMIC: [BACKSTAGE CUE!]   ", 0
str_ic_mon:      .byte "MIC: LIVE IMPROV (ST:MODE)  ", 0
str_ic_moff:     .byte "MIC: SCRIPTED    (ST:MODE)  ", 0
str_ic_ctrl:     .byte "A:SET U+A:QUICK B:JOKE      ", 0

.include "src/runtime/tokens4nes_rt_bundle.inc"
