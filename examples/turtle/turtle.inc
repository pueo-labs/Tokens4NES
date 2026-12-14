; =============================================================================
; TURTLE: A VERY SLOW JOURNEY - Cozy Diegetic Slow-LLM NES Cartridge
; =============================================================================
; Celebrates the 1.79 MHz 6502's 15-22 s/token pace as cozy slow gaming!
;   - 60 Hz Deterministic 6502 Supervisor: waddle across a 2bpp pixel-art pond
;     (L/R), nibble clover (UP), tuck into your shell (DOWN), watch fireflies!
;   - Battery-Backed Multi-Day Journal ("TR01" in $6F80): remembers your Day
;     count, Steps taken, and Clovers nibbled across power cycles so you can
;     play off and on all week!
;   - Slow Pond Narrator (A): generates a bounded 4-token live 6502 pond
;     thought ([LIVE 6502]) conditioned on your current meadow zone, with
;     instant SELECT authored fallback and safe B-cancel (0 stale tokens).
; =============================================================================

.include "tables/table_defs.inc"
.include "src/zp_defs.inc"
.include "src/nes_hw.inc"

ZP_TR_X         = $B0   ; turtle horizontal pond position (0..18)
ZP_TR_DAY       = $B1   ; persistent battery-SRAM day counter (1..99)
ZP_TR_CLOVER    = $B2   ; clovers nibbled (0..99)
ZP_TR_TUCKED    = $B3   ; 0=walking, 1=cozy tucked in shell
ZP_TR_MODEL_ON  = $B4   ; 1=LIVE 6502 journal, 0=AUTH instant control
ZP_TR_LIVE      = $B5   ; 1=generating pond thought
ZP_TR_REQ_ID    = $B6
ZP_TR_DIRTY     = $B7   ; bit0=hdr+sky, bit1=pal, bit2=clr_log, bit3=pond+turtle, bit4=status
ZP_TR_COL       = $B8
ZP_TR_R_HEAD    = $B9
ZP_TR_R_TAIL    = $BA
ZP_TR_PAD_NEW   = $BB
ZP_TR_PAD_OLD   = $BC
ZP_TR_PTR       = $BD   ; 2B ($BD-$BE)
ZP_TR_STEPS     = $BF   ; steps taken (0..99)

TR_RING         = $0280 ; 64-byte ASCII journal ring ($0280-$02BF)
TR_IDLE         = $02CE ; consecutive idle video frames, wraps naturally
TR_PAL_AMBER    = $02C0 ; 0=pond phosphor green, 1=sunset amber (B when idle!)

TR_HOP_ON       = $02C1 ; transient pond pastime, never written to the save
TR_HOP_CLOCK    = $02C2
TR_HOP_LOG      = $02C3 ; reed moves from column 15 toward the turtle at 3
TR_HOP_AIR      = $02C4 ; remaining airborne frames
TR_HOP_STREAK   = $02C5
TR_HOP_DRAW     = $02C6 ; redraw or clear the two playfield rows
TR_HOP_SPLASH   = $02C7
TR_HOP_HANDOFF  = $02C8 ; 1=live labels, 2=idle labels drawn, wait for release

TR_FLY_X        = $02C9 ; horizontal position in two-pixel steps
TR_FLY_DIR      = $02CA ; 0 east, 1 west
TR_FLY_CLOCK    = $02CB
TR_FLY_CALL     = $02CC ; remaining draw ticks to approach and hover
TR_FLY_OLD      = $02CD ; previous row-eight tile column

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
    sta ZP_TR_PAD_OLD
@v2: bit PPUSTATUS
    bpl @v2

    jsr rt_init
    jsr tr_sram_load

    ; Upload full 4 KiB 2bpp font + extended pixel-art atlas ($00-$FF) on CHR-RAM boards.
.ifndef USE_MMC5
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

    ; This cart alone reserves eight CHR-RAM tiles for the firefly.
    bit PPUSTATUS
    lda #$0D
    sta PPUADDR
    lda #0
    sta PPUADDR
    ldx #0
@wings:
    lda tr_wings,x
    sta PPUDATA
    inx
    cpx #128
    bne @wings
.else
    ; Sync to vblank before clearing NT0 so backdrop drawing always finishes
    ; mid-frame and never straddles the @vw vblank edge across soft reset.
    bit PPUSTATUS
@vm5: bit PPUSTATUS
    bpl @vm5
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

    ; Draw rich 2bpp willow/moon/hills/cattails/lotus-pond backdrop while PPU is off!
    jsr tr_draw_backdrop

    lda #$0B
    sta APU_STATUS

    lda #0
    sta ZP_TR_LIVE
    sta ZP_TR_TUCKED
    sta ZP_TOP_K
    lda #$3E                        ; pal($02) + clr_log($04) + turtle($08) + status($10) + zone($20)
    sta ZP_TR_DIRTY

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

tr_main:
    lda ZP_TR_LIVE
    beq :+
    jmp tr_step_live
:
    lda ZP_TR_PAD_NEW
    beq tr_main
    pha
    lda #0
    sta ZP_TR_PAD_NEW
    pla
    tax

    jsr tr_apply_motion
    bcc @chk_start
    jsr tr_sram_save
    jmp tr_main

@chk_start:
    ; START ($10): Cozy Pond Nap -> sleep peacefully into the next Day (+1 DAY, saved to TR01!)
    txa
    and #$10
    beq @chk_sel
    lda #1
    sta ZP_TR_TUCKED
    inc ZP_TR_DAY
    lda ZP_TR_DAY
    cmp #100
    bcc :+
    lda #1
    sta ZP_TR_DAY
:
    lda #$86
    sta APU_SQ1_VOL
    lda #$9F
    sta APU_SQ1_LO
    lda #$29
    sta APU_SQ1_HI
    jsr tr_sram_save
    lda ZP_TR_DIRTY
    ora #$38
    sta ZP_TR_DIRTY
    jmp tr_main

@chk_sel:
    txa
    and #$20
    beq @chk_b_idle
    lda ZP_TR_MODEL_ON
    eor #1
    sta ZP_TR_MODEL_ON
    jsr tr_sram_save
    lda ZP_TR_DIRTY
    ora #$50                        ; status ($10) + verified TR01 fact line ($40)
    sta ZP_TR_DIRTY
    jmp tr_main

@chk_b_idle:
    ; B ($40) when idle: toggle Pond Green / Sunset Amber palette!
    txa
    and #$40
    beq @chk_a
    lda TR_PAL_AMBER
    eor #1
    sta TR_PAL_AMBER
    lda ZP_TR_DIRTY
    ora #$02
    sta ZP_TR_DIRTY
    jmp tr_main

@chk_a:
    txa
    and #$80
    bne :+
    jmp tr_main
:
    jsr tr_ponder_pond
    jmp tr_main

; Pure game state, APU and draw flags only. X holds current input edges.
; The live NMI and idle foreground share the same movement rules.
tr_apply_motion:
    txa
    ; RIGHT ($01): one unhurried turtle step east!
    and #$01
    beq @chk_l
    lda #0
    sta ZP_TR_TUCKED
    lda ZP_TR_X
    cmp #18
    bcs @step_wrap
    inc ZP_TR_X
    jmp @step_done
@step_wrap:
    lda #0
    sta ZP_TR_X
    inc ZP_TR_DAY
    lda ZP_TR_DAY
    cmp #100
    bcc @step_done
    lda #1
    sta ZP_TR_DAY
@step_done:
    inc ZP_TR_STEPS
    lda ZP_TR_STEPS
    cmp #100
    bcc :+
    lda #0
    sta ZP_TR_STEPS
:
    jsr tr_sfx_step
    lda ZP_TR_DIRTY
    ora #$38                        ; redraw pond+turtle + status + zone
    sta ZP_TR_DIRTY
    sec
    rts

@chk_l:
    txa
    and #$02
    beq @chk_up
    lda #0
    sta ZP_TR_TUCKED
    lda ZP_TR_X
    beq :+
    dec ZP_TR_X
:
    jsr tr_sfx_step
    lda ZP_TR_DIRTY
    ora #$38
    sta ZP_TR_DIRTY
    sec
    rts

@chk_up:
    ; UP ($08): nibble a clover (+1 clover, happy chirp!)
    txa
    and #$08
    beq @chk_dn
    lda #0
    sta ZP_TR_TUCKED
    inc ZP_TR_CLOVER
    lda ZP_TR_CLOVER
    cmp #100
    bcc :+
    lda #0
    sta ZP_TR_CLOVER
:
    lda #$85
    sta APU_SQ1_VOL
    lda #$55
    sta APU_SQ1_LO
    lda #$19
    sta APU_SQ1_HI
    lda ZP_TR_DIRTY
    ora #$18
    sta ZP_TR_DIRTY
    sec
    rts

@chk_dn:
    ; DOWN ($04): cozy shell tuck toggle!
    txa
    and #$04
    beq @no_motion
    lda ZP_TR_TUCKED
    eor #1
    sta ZP_TR_TUCKED
    lda #$44
    sta APU_SQ1_VOL
    lda #$D0
    sta APU_SQ1_LO
    lda #$19
    sta APU_SQ1_HI
    lda ZP_TR_DIRTY
    ora #$08
    sta ZP_TR_DIRTY
    sec
    rts

@no_motion:
    clc
    rts

tr_ponder_pond:
    lda #0
    sta ZP_TR_COL
    sta ZP_TR_R_HEAD
    sta ZP_TR_R_TAIL
    lda ZP_TR_DIRTY
    ora #$04
    sta ZP_TR_DIRTY

    lda ZP_TR_MODEL_ON
    beq @auth_thought
    lda ZP_SELFTEST
    cmp #1
    bne @auth_thought

    ; Condition prompt on saved TR01 facts only (day, clovers, steps).
    ; Volatile state (tucked flag, Reed Hop streak, pond X) never enters the prompt.
    ; Index = (day>=2)<<2 | (clover>=1)<<1 | (steps>=2), 0..7.
    lda #0
    ldx ZP_TR_DAY
    cpx #2
    bcc :+
    ora #$04
:
    ldx ZP_TR_CLOVER
    cpx #1
    bcc :+
    ora #$02
:
    ldx ZP_TR_STEPS
    cpx #2
    bcc :+
    ora #$01
:
    tax
    lda tr_px_lo,x
    sta ZP_XPTR
    lda tr_px_hi,x
    sta ZP_XPTR+1
    txa
    pha
    jsr tr_push_str
    pla
    tax
    lda tr_pr_lo,x
    sta ZP_RT_PROMPT_PTR
    lda tr_pr_hi,x
    sta ZP_RT_PROMPT_PTR+1
    lda #2
    sta ZP_RT_PROMPT_LEN
    lda #4
    sta ZP_RT_MAX_GEN
    jsr rt_begin_job
    bcs @auth_thought
    sta ZP_TR_REQ_ID
    lda #1
    sta TR_HOP_HANDOFF
    sta ZP_TR_LIVE
    lda ZP_TR_DIRTY
    ora #$10
    sta ZP_TR_DIRTY
    rts

@auth_thought:
    lda ZP_TR_DIRTY
    ora #$40                        ; draw verified TR01 fact line under authored thought
    sta ZP_TR_DIRTY
    lda ZP_TR_TUCKED
    bne @auth_tuck
    lda #<str_tr_au0
    sta ZP_XPTR
    lda #>str_tr_au0
    sta ZP_XPTR+1
    jmp tr_push_str
@auth_tuck:
    lda #<str_tr_au1
    sta ZP_XPTR
    lda #>str_tr_au1
    sta ZP_XPTR+1
    jmp tr_push_str

tr_end_hop:
    lda TR_HOP_ON
    beq @end
    lda #0
    sta TR_HOP_ON
    inc TR_HOP_DRAW
@end:
    rts

; Optional firefly crossing. Start enters or leaves. A fresh A edge hops.
; The narrator owns the foreground. The pastime uses only volatile game RAM.
tr_hop_tick:
    lda ZP_NMI_TMP1
    and #$10
    beq @advance
    lda TR_HOP_ON
    bne tr_end_hop
    lda #1
    sta TR_HOP_ON
    sta TR_HOP_DRAW
    lda #15
    sta TR_HOP_LOG
    lda #0
    sta TR_HOP_CLOCK
    sta TR_HOP_SPLASH
    sta TR_HOP_AIR
    sta TR_HOP_STREAK
    rts
@advance:
    lda TR_HOP_ON
    beq @end
    lda TR_HOP_AIR
    beq @launch
    dec TR_HOP_AIR
    bne @clock
    inc TR_HOP_DRAW
    jmp @clock
@launch:
    lda ZP_NMI_TMP1
    and #$80
    beq @clock
    lda #24
    sta TR_HOP_AIR
    inc TR_HOP_DRAW
@clock:
    inc TR_HOP_CLOCK
    lda TR_HOP_CLOCK
    and #7
    bne @end
    lda #1
    sta TR_HOP_DRAW
    lda TR_HOP_LOG
    bne @move
    lda #16
    sta TR_HOP_LOG
    lda #0
    sta TR_HOP_SPLASH
@move:
    dec TR_HOP_LOG
    lda TR_HOP_LOG
    cmp #3
    bne @end
    lda TR_HOP_AIR
    beq @miss
    lda TR_HOP_STREAK
    cmp #99
    bcs @end
    inc TR_HOP_STREAK
    rts
@miss:
    lda #1
    sta TR_HOP_SPLASH
    lda #0
    sta TR_HOP_STREAK
@end:
    rts

tr_draw_hop:
    lda #0
    sta TR_HOP_DRAW
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$AD                        ; row 21 above the turtle at column 13
    sta PPUADDR
    lda TR_HOP_ON
    beq @sky
    lda TR_HOP_AIR
    beq @sky
    lda #$A7
    bne @upper
@sky:
    lda #$20
@upper:
    sta PPUDATA
    lda #$22
    sta PPUADDR
    lda #$C2
    sta PPUADDR
    lda TR_HOP_ON
    bne @lane
    ldx #28
    lda #$20
@blank:
    sta PPUDATA
    dex
    bne @blank
    rts
@lane:
    ldx #0
@name:
    lda tr_hop_name,x
    sta PPUDATA
    inx
    cpx #8
    bne @name
    ldx #0
@cell:
    cpx #3
    bne @reed
    lda TR_HOP_AIR
    bne @reed
    lda TR_HOP_SPLASH
    beq @turtle
    lda #$0B                        ; ripple after a missed crossing
    bne @put
@turtle:
    lda #$A7
    bne @put
@reed:
    cpx TR_HOP_LOG
    bne @water
    lda #$B2                        ; approaching reed
    bne @put
@water:
    lda #'.'
@put:
    sta PPUDATA
    inx
    cpx #16
    bne @cell
    lda #$20
    sta PPUDATA
    lda TR_HOP_STREAK
    jmp tr_put_2d
; Four original two-cell wing poses, offset by two pixels per pose.
tr_wings:
    .byte $00,$24,$18,$10,$10,$00,$00,$00,$00,$00,$00,$38,$10,$00,$00,$00
    .byte $00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$0A,$02,$0C,$00,$00,$00,$00,$00,$00,$06,$06,$00,$00,$00
    .byte $00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$00,$06,$01,$01,$00,$00,$00,$00,$00,$00,$03,$01,$00,$00
    .byte $00,$00,$00,$C0,$00,$00,$00,$00,$00,$00,$00,$00,$80,$00,$00,$00
    .byte $00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$A0,$20,$C0,$00,$00,$00,$00,$00,$00,$60,$60,$00,$00,$00
tr_hop_name: .byte "REED HOP"
tr_hop_ctrl: .byte "SEL:CALL ST:HOP A:JUMP B:END",0

; A two-cell strip over the water. Motion yields to the journal and the hop
; redraw. The foreground never waits for an animation frame.
tr_firefly:
    inc TR_FLY_CLOCK
    lda TR_FLY_CLOCK
    and #3
    beq :+
    rts
:
    lda TR_FLY_CALL
    beq @drift
    lda ZP_TR_X
    asl a
    asl a
    clc
    adc #10                         ; just above the turtle's head
    cmp TR_FLY_X
    beq @hover
    bcc @west
    bcs @east
@hover:
    dec TR_FLY_CALL                 ; dwell starts only after arrival
    lda TR_FLY_CLOCK
    lsr a
    lsr a
    lsr a
    and #1
    clc
    adc TR_FLY_X
    tax
    jmp @paint
@drift:
    lda TR_FLY_DIR
    bne @west
    lda TR_FLY_X
    cmp #92
    bcc @east
    inc TR_FLY_DIR
@west:
    lda TR_FLY_X
    beq @turn
    dec TR_FLY_X
    jmp @draw
@turn:
    sta TR_FLY_DIR
@east:
    inc TR_FLY_X
@draw:
    ldx TR_FLY_X
@paint:
    ; Restore only the visitor's old cells. Row eight is the open sky.
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda TR_FLY_OLD
    clc
    adc #2
    sta PPUADDR
    lda #$20
    sta PPUDATA
    sta PPUDATA
    lda #$21
    sta PPUADDR
    txa
    lsr a
    lsr a
    sta TR_FLY_OLD
    clc
    adc #2
    sta PPUADDR
    txa
    and #3
    asl a
    clc
    adc #$D0
    sta PPUDATA
    clc
    adc #1
    sta PPUDATA
    rts

tr_sfx_step:
    lda ZP_TR_X
    and #$07
    tay
    lda #$84
    sta APU_SQ1_VOL
    lda tr_penta_lo,y
    sta APU_SQ1_LO
    lda #$19
    sta APU_SQ1_HI
    rts
tr_penta_lo:
    .byte $FD, $E1, $D5, $BD, $A9, $9F, $8E, $7E

tr_step_live:
    jsr rt_step
    cmp #RT_FRAG
    beq @frag
    cmp #RT_DONE
    beq @done
    cmp #RT_CANCEL
    beq @cancel
    cmp #RT_BUSY
    bne :+
    jmp tr_main
:
    jmp @cancel

@frag:
    lda ZP_TR_REQ_ID
    jsr rt_get_fragment
    beq :+
    jsr tr_emit_tok
:
    jmp tr_main

@done:
    lda ZP_TR_REQ_ID
    jsr rt_get_fragment
    beq :+
    jsr tr_emit_tok
:
    lda #0
    sta ZP_TR_LIVE
    jsr tr_end_hop
    jsr tr_sram_save
    lda ZP_TR_DIRTY
    ora #$50                        ; status ($10) + verified TR01 fact line ($40)
    sta ZP_TR_DIRTY
    jmp tr_main

@cancel:
    lda #0
    sta ZP_TR_LIVE
    sta ZP_TR_R_HEAD
    sta ZP_TR_R_TAIL
    jsr tr_end_hop
    jsr tr_sram_save
    lda ZP_TR_DIRTY
    ora #$14                        ; schedule clear-row BEFORE pushing cancel string!
    sta ZP_TR_DIRTY
    lda #<str_tr_skip
    sta ZP_XPTR
    lda #>str_tr_skip
    sta ZP_XPTR+1
    jsr tr_push_str
    jmp tr_main

tr_emit_tok:
    sta ZP_CNT
    ldy #0
@lp:
    lda PRG_TOK_BUF,y
    jsr tr_ring_push
    iny
    cpy ZP_CNT
    bne @lp
    rts

tr_push_str:
    ldy #0
@lp:
    lda (ZP_XPTR),y
    beq @dn
    jsr tr_ring_push
    iny
    bne @lp
@dn:
    rts

tr_ring_push:
    ldx ZP_TR_R_HEAD
    sta TR_RING,x
    inx
    txa
    and #$3F
    cmp ZP_TR_R_TAIL
    beq @full
    sta ZP_TR_R_HEAD
@full:
    rts

; -----------------------------------------------------------------------------
; Multi-Day Battery SRAM Save ("TR01", $6F80, strictly disjoint from KV)
; -----------------------------------------------------------------------------
tr_sram_load:
    lda #0
    jsr mapper_set_ram_bank
    lda PRG_SAVE_HDR+0
    cmp #'T'
    bne @def
    lda PRG_SAVE_HDR+1
    cmp #'R'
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
    cpy #10
    bne @vl
    lda ZP_CRC_LO
    cmp PRG_SAVE_HDR+10
    bne @def
    lda ZP_CRC_HI
    cmp PRG_SAVE_HDR+11
    bne @def
    lda PRG_SAVE_HDR+9
    cmp #TOKENS4NES_ABI_VER
    bne @def
    lda PRG_SAVE_HDR+4
    beq @def
    cmp #100
    bcs @def
    sta ZP_TR_DAY
    lda PRG_SAVE_HDR+5
    cmp #19
    bcs @def
    sta ZP_TR_X
    lda PRG_SAVE_HDR+6
    cmp #100
    bcs @def
    sta ZP_TR_STEPS
    lda PRG_SAVE_HDR+7
    cmp #100
    bcs @def
    sta ZP_TR_CLOVER
    lda PRG_SAVE_HDR+8
    cmp #2
    bcs @def
    sta ZP_TR_MODEL_ON
    ; Each cold power-on advances Day +1 for multi-day slow play!
    inc ZP_TR_DAY
    lda ZP_TR_DAY
    cmp #100
    bcc @sv
    lda #1
    sta ZP_TR_DAY
@sv:
    jmp tr_sram_save
@def:
    lda #1
    sta ZP_TR_DAY
    sta ZP_TR_MODEL_ON
    lda #3
    sta ZP_TR_X
    lda #0
    sta ZP_TR_STEPS
    sta ZP_TR_CLOVER
tr_sram_save:
    lda #0
    jsr mapper_set_ram_bank
    lda ZP_CRC_LO
    pha
    lda ZP_CRC_HI
    pha
    lda #'T'
    sta PRG_SAVE_HDR+0
    lda #'R'
    sta PRG_SAVE_HDR+1
    lda #'0'
    sta PRG_SAVE_HDR+2
    lda #'1'
    sta PRG_SAVE_HDR+3
    lda ZP_TR_DAY
    sta PRG_SAVE_HDR+4
    lda ZP_TR_X
    sta PRG_SAVE_HDR+5
    lda ZP_TR_STEPS
    sta PRG_SAVE_HDR+6
    lda ZP_TR_CLOVER
    sta PRG_SAVE_HDR+7
    lda ZP_TR_MODEL_ON
    sta PRG_SAVE_HDR+8
    lda #TOKENS4NES_ABI_VER
    sta PRG_SAVE_HDR+9
    jsr crc16_init
    ldy #0
@sl:
    lda PRG_SAVE_HDR,y
    jsr crc16_update_byte
    iny
    cpy #10
    bne @sl
    lda ZP_CRC_LO
    sta PRG_SAVE_HDR+10
    lda ZP_CRC_HI
    sta PRG_SAVE_HDR+11
    pla
    sta ZP_CRC_HI
    pla
    sta ZP_CRC_LO
    rts

; =============================================================================
; Bounded 60 Hz NMI handler. Mapper selection stays on the main thread.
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
    lda ZP_TR_PAD_OLD
    eor #$FF
    and ZP_NMI_TMP0
    sta ZP_NMI_TMP1
    lda ZP_NMI_TMP0
    sta ZP_TR_PAD_OLD

    lda ZP_NMI_TMP0
    beq @still
    lda #0
    sta TR_IDLE
    jmp @motion
@still:
    inc TR_IDLE
    lda TR_IDLE
    cmp #128
    beq @pond_note
    cmp #202
    bne @motion
@pond_note:
    ldx #$D5
    cmp #128
    beq :+
    ldx #$FD
:
    ; Pulse 2 stays independent of the footsteps and shell on pulse 1.
    lda #$81
    sta $4004
    lda #0
    sta $4005
    stx $4006
    lda #$19
    sta $4007
@motion:
    lda ZP_TR_LIVE
    beq @nl
    lda ZP_NMI_TMP1
    and #$20
    beq :+
    lda #32
    sta TR_FLY_CALL
    lda #$82
    sta $4004
    lda #0
    sta $4005
    lda #$8E
    sta $4006
    lda #$19
    sta $4007
:
    jsr tr_hop_tick
    lda TR_HOP_ON
    bne @live_cancel
    ldx ZP_NMI_TMP1
    jsr tr_apply_motion
@live_cancel:
    lda ZP_NMI_TMP1
    and #$40
    beq @np
    lda #1
    sta ZP_RT_CANCEL_REQ
    jmp @np
@nl:
    lda TR_HOP_HANDOFF
    beq @idle_pad
    cmp #2
    bne @np
    lda TR_HOP_DRAW
    ora ZP_NMI_TMP0
    bne @np
    sta TR_HOP_HANDOFF               ; controls visible, field cleared, pad released
@idle_pad:
    lda ZP_NMI_TMP1
    ora ZP_TR_PAD_NEW
    sta ZP_TR_PAD_NEW
@np:

    ; P1: Palette
    lda ZP_TR_DIRTY
    and #$02
    beq @p2
    lda ZP_TR_DIRTY
    and #$FD
    sta ZP_TR_DIRTY
    bit PPUSTATUS
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #0
    lda TR_PAL_AMBER
    bne @pl_a
@pl:
    lda tr_pal,x
    sta PPUDATA
    inx
    cpx #16
    bne @pl
    jmp @done
@pl_a:
    lda tr_pal_amber,x
    sta PPUDATA
    inx
    cpx #16
    bne @pl_a
    jmp @done

    ; P2: Clear pond journal row ($2262)
@p2:
    lda ZP_TR_DIRTY
    and #$04
    beq @p2b
    lda ZP_TR_DIRTY
    and #$FB
    sta ZP_TR_DIRTY
    lda #0
    sta ZP_TR_COL                   ; reset cursor column atomically with row clear!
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
    jmp @done

    ; P2b: Verified TR01 fact line under the thought on Row 20 ($2282, ~450 cyc)
@p2b:
    lda ZP_TR_DIRTY
    and #$40
    beq @p3
    lda ZP_TR_DIRTY
    and #$BF
    sta ZP_TR_DIRTY
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$82
    sta PPUADDR
    lda #<str_tr_mem_d
    sta ZP_TR_PTR
    lda #>str_tr_mem_d
    sta ZP_TR_PTR+1
    jsr tr_puts
    lda ZP_TR_DAY
    jsr tr_put_2d
    lda #<str_tr_mem_s
    sta ZP_TR_PTR
    lda #>str_tr_mem_s
    sta ZP_TR_PTR+1
    jsr tr_puts
    lda ZP_TR_STEPS
    jsr tr_put_2d
    lda #<str_tr_mem_c
    sta ZP_TR_PTR
    lda #>str_tr_mem_c
    sta ZP_TR_PTR+1
    jsr tr_puts
    lda ZP_TR_CLOVER
    jsr tr_put_2d
    lda #' '
    sta PPUDATA
    jmp @done

    ; P3: Header & starry night sky over pond
@p3:
    lda ZP_TR_DIRTY
    and #$01
    beq @p4
    lda ZP_TR_DIRTY
    and #$FE
    sta ZP_TR_DIRTY
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$42
    sta PPUADDR
    lda #<str_tr_title
    sta ZP_TR_PTR
    lda #>str_tr_title
    sta ZP_TR_PTR+1
    jsr tr_puts
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    lda #<str_tr_sky
    sta ZP_TR_PTR
    lda #>str_tr_sky
    sta ZP_TR_PTR+1
    jsr tr_puts
    jmp @done

    ; P4a: Pond Zone Banner on Row 13 ($21A2 -> < 700 cyc VBlank!)
@p4:
    lda ZP_TR_DIRTY
    and #$20
    beq @p4b
    lda ZP_TR_DIRTY
    and #$DF
    sta ZP_TR_DIRTY
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    lda ZP_TR_X
    cmp #6
    bcc @zn0
    cmp #12
    bcc @zn1
    lda #<str_tr_z2
    sta ZP_TR_PTR
    lda #>str_tr_z2
    sta ZP_TR_PTR+1
    jmp @zn_p
@zn0:
    lda #<str_tr_z0
    sta ZP_TR_PTR
    lda #>str_tr_z0
    sta ZP_TR_PTR+1
    jmp @zn_p
@zn1:
    lda #<str_tr_z1
    sta ZP_TR_PTR
    lda #>str_tr_z1
    sta ZP_TR_PTR+1
@zn_p:
    jsr tr_puts
    jmp @done

    ; P4b: Big 4x2 Shaded 2bpp Turtle on Rows 9-10 ($2122 & $2142, ~1,650 cyc < 2,273!)
@p4b:
    lda ZP_TR_DIRTY
    and #$08
    bne :+
    jmp @p5
:
    lda ZP_TR_DIRTY
    and #$F7
    sta ZP_TR_DIRTY
    ; Row 9 ($2122): Turtle Top (Shell L $A4, Crown $A5, Shell R $A6, Head $A7 or blank if tucked)
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$22
    sta PPUADDR
    ldx #0
@tw_top:
    txa
    sec
    sbc ZP_TR_X
    bcc @tt_sp
    cmp #4
    bcs @tt_sp
    cmp #3
    bne @tt_sh
    lda ZP_TR_TUCKED
    bne @tt_sp
    lda #$A7                        ; happy turtle head!
    jmp @tt_put
@tt_sh:
    clc
    adc #$A4                        ; $A4, $A5, $A6 shell crown
    jmp @tt_put
@tt_sp:
    lda #$20
@tt_put:
    sta PPUDATA
    inx
    cpx #24
    bne @tw_top

    ; Row 10 ($2142): Turtle Mid ($A8, $A9, $AA, $AB or tucked $B0)
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$42
    sta PPUADDR
    ldx #0
@tw_mid:
    txa
    sec
    sbc ZP_TR_X
    bcc @tm_sp
    cmp #4
    bcs @tm_sp
    cmp #3
    bne @tm_sh
    lda ZP_TR_TUCKED
    bne @tm_tk
    lda #$AB                        ; turtle smile + neck!
    jmp @tm_put
@tm_tk:
    lda #$B0                        ; cozy tucked shell rim!
    jmp @tm_put
@tm_sh:
    clc
    adc #$A8                        ; $A8, $A9, $AA shaded hexagonal scutes
    jmp @tm_put
@tm_sp:
    lda #$20
@tm_put:
    sta PPUDATA
    inx
    cpx #24
    bne @tw_mid
    jmp @done

    ; P5: Persistent Multi-Day Status + Controls
@p5:
    lda ZP_TR_DIRTY
    and #$10
    bne :+
    jmp @drain
:
    lda ZP_TR_DIRTY
    and #$EF
    sta ZP_TR_DIRTY
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$E2
    sta PPUADDR
    lda #<str_tr_day
    sta ZP_TR_PTR
    lda #>str_tr_day
    sta ZP_TR_PTR+1
    jsr tr_puts
    lda ZP_TR_DAY
    jsr tr_put_2d
    lda #<str_tr_stp
    sta ZP_TR_PTR
    lda #>str_tr_stp
    sta ZP_TR_PTR+1
    jsr tr_puts
    lda ZP_TR_STEPS
    jsr tr_put_2d
    lda #<str_tr_clv
    sta ZP_TR_PTR
    lda #>str_tr_clv
    sta ZP_TR_PTR+1
    jsr tr_puts
    lda ZP_TR_CLOVER
    jsr tr_put_2d

    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$02
    sta PPUADDR
    lda ZP_TR_MODEL_ON
    bne @mo
    lda #<str_tr_moff
    sta ZP_TR_PTR
    lda #>str_tr_moff
    sta ZP_TR_PTR+1
    jmp @mp
@mo:
    lda #<str_tr_mon
    sta ZP_TR_PTR
    lda #>str_tr_mon
    sta ZP_TR_PTR+1
@mp:
    jsr tr_puts
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$42
    sta PPUADDR
    lda ZP_TR_LIVE
    beq @idle_ctrl
    lda #<tr_hop_ctrl
    sta ZP_TR_PTR
    lda #>tr_hop_ctrl
    jmp @ctrl_hi
@idle_ctrl:
    lda TR_HOP_HANDOFF
    beq :+
    lda #2
    sta TR_HOP_HANDOFF
:
    lda #<str_tr_ctrl
    sta ZP_TR_PTR
    lda #>str_tr_ctrl
@ctrl_hi:
    sta ZP_TR_PTR+1
    jsr tr_puts
    jmp @done

@drain:
    lda TR_HOP_DRAW
    beq :+
    jsr tr_draw_hop
    jmp @done
:
    jsr tr_firefly
    ; Gentle 60 Hz firefly twinkle in night sky every 32 frames (~75 cyc!)
    inc ZP_FRAME_LO
    lda ZP_FRAME_LO
    and #$1F
    bne @dr_ring
    lda ZP_FRAME_LO
    and #$20
    beq @ff_on
    lda #$20
    jmp @ff_wr
@ff_on:
    lda #$BE                        ; glowing 2bpp firefly!
@ff_wr:
    pha
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$89
    sta PPUADDR
    pla
    sta PPUDATA
@dr_ring:
    ; Live 60 Hz Pondering Progress Bar on Row 24 ($2302) while ZP_TR_LIVE != 0!
    lda ZP_TR_LIVE
    beq @dr_go
    lda ZP_FRAME_LO
    and #$0F
    bne @dr_go
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$02
    sta PPUADDR
    lda ZP_FRAME_LO
    and #$10
    beq @tl_dim
    lda #$FE
    jmp @tl_w
@tl_dim:
    lda #$1D
@tl_w:
    sta PPUDATA
    lda #<str_tr_thk
    sta ZP_TR_PTR
    lda #>str_tr_thk
    sta ZP_TR_PTR+1
    jsr tr_puts
    lda ZP_LAYER
    cmp #5
    bcc :+
    lda #4
:
    clc
    adc #'1'
    sta PPUDATA
    lda #<str_tr_thk2
    sta ZP_TR_PTR
    lda #>str_tr_thk2
    sta ZP_TR_PTR+1
    jsr tr_puts
    lda ZP_LAYER
    clc
    adc #1
    sta ZP_NMI_TMP0
    ldx #0
@tb_lp:
    cpx ZP_NMI_TMP0
    bcs @tb_dot
    lda #'#'
    jmp @tb_w
@tb_dot:
    lda #'.'
@tb_w:
    sta PPUDATA
    inx
    cpx #5
    bne @tb_lp
    lda #<str_tr_thk3
    sta ZP_TR_PTR
    lda #>str_tr_thk3
    sta ZP_TR_PTR+1
    jsr tr_puts
    jmp @done

@dr_go:
    ldx #4
@dlp:
    lda ZP_TR_R_TAIL
    cmp ZP_TR_R_HEAD
    beq @done
    tay
    lda TR_RING,y
    pha
    iny
    tya
    and #$3F
    sta ZP_TR_R_TAIL
    pla
    cmp #$20
    bcc @dnx
    cmp #$7F
    bcs @dnx
    ldy ZP_TR_COL
    cpy #26
    bcs @dnx
    pha
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$62
    clc
    adc ZP_TR_COL
    sta PPUADDR
    pla
    sta PPUDATA
    inc ZP_TR_COL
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

tr_draw_backdrop:
    ; Row 2 ($2042): Title Banner
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$42
    sta PPUADDR
    lda #<str_tr_title
    sta ZP_TR_PTR
    lda #>str_tr_title
    sta ZP_TR_PTR+1
    jsr tr_puts
    ; Row 4 ($2082): Willows + Fireflies + Moon Top
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$82
    sta PPUADDR
    lda #<tr_bg_r0
    sta ZP_TR_PTR
    lda #>tr_bg_r0
    sta ZP_TR_PTR+1
    jsr tr_puts
    ; Row 5 ($20A2): Moon Bottom + Clouds
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    lda #<tr_bg_r1
    sta ZP_TR_PTR
    lda #>tr_bg_r1
    sta ZP_TR_PTR+1
    jsr tr_puts
    ; Row 6 ($20C2): Cattails + Distant Hills
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$C2
    sta PPUADDR
    lda #<tr_bg_r2
    sta ZP_TR_PTR
    lda #>tr_bg_r2
    sta ZP_TR_PTR+1
    jsr tr_puts
    ; Row 7 ($20E2): Cattail Bases + Clover Patches
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$E2
    sta PPUADDR
    lda #<tr_bg_r3
    sta ZP_TR_PTR
    lda #>tr_bg_r3
    sta ZP_TR_PTR+1
    jsr tr_puts
    ; Row 11 ($2162): Lush Blooming Lotus Lily-Pad Pond!
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$62
    sta PPUADDR
    lda #<tr_bg_pond
    sta ZP_TR_PTR
    lda #>tr_bg_pond
    sta ZP_TR_PTR+1
    jsr tr_puts
    ; Row 17 ($2222): Framed Wooden Journal Bezel
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$22
    sta PPUADDR
    lda #<tr_bg_box
    sta ZP_TR_PTR
    lda #>tr_bg_box
    sta ZP_TR_PTR+1
    jmp tr_puts

tr_puts:
    ldy #0
@lp:
    lda (ZP_TR_PTR),y
    beq @dn
    sta PPUDATA
    iny
    bne @lp
@dn:
    rts

tr_put_2d:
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

; =============================================================================
; Static Tables & Pond Art
; =============================================================================
; Two-bit palette selections for the 16x16 background quadrants.
scene_attributes:
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $55,$55,$55,$55,$55,$55,$55,$55
    .byte $AA,$AA,$AA,$AA,$AA,$FA,$FF,$FF
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$00,$00,$00,$00,$00,$00
tr_pal:
    .byte $0F,$11,$29,$30
    .byte $0F,$0C,$2C,$38
    .byte $0F,$0A,$29,$37
    .byte $0F,$11,$21,$3B
tr_pal_amber:
    .byte $0F,$17,$26,$37
    .byte $0F,$06,$16,$38
    .byte $0F,$08,$28,$37
    .byte $0F,$04,$24,$36

str_tr_z0:      .byte "ZONE: WEST MOSS SHORE       ", 0
str_tr_z1:      .byte "ZONE: LILY COVE SHALLOWS    ", 0
str_tr_z2:      .byte "ZONE: EAST REEDS SANCTUARY  ", 0

; 8 prompts keyed to saved TR01 facts: (day>=2)<<2 | (clover>=1)<<1 | (steps>=2).
tr_pr_lo:       .byte <tr_p0, <tr_p1, <tr_p2, <tr_p3, <tr_p4, <tr_p5, <tr_p6, <tr_p7
tr_pr_hi:       .byte >tr_p0, >tr_p1, >tr_p2, >tr_p3, >tr_p4, >tr_p5, >tr_p6, >tr_p7
tr_p0:          .word 1, 403        ; Day 1, 0 clv, 0-1 stp -> "Once"
tr_p1:          .word 1, 385        ; Day 1, 0 clv, 2+ stp  -> "One"
tr_p2:          .word 1, 291        ; Day 1, 1+ clv, 0-1 stp -> "The"
tr_p3:          .word 1, 317        ; Day 1, 1+ clv, 2+ stp  -> "Lily"
tr_p4:          .word 1, 326        ; Day 2+, 0 clv, 0-1 stp -> "Tim"
tr_p5:          .word 1, 338        ; Day 2+, 0 clv, 2+ stp  -> "She"
tr_p6:          .word 1, 342        ; Day 2+, 1+ clv, 0-1 stp -> "They"
tr_p7:          .word 1, 405        ; Day 2+, 1+ clv, 2+ stp  -> "Timmy"
tr_px_lo:       .byte <str_tpx0, <str_tpx1, <str_tpx2, <str_tpx3, <str_tpx4, <str_tpx5, <str_tpx6, <str_tpx7
tr_px_hi:       .byte >str_tpx0, >str_tpx1, >str_tpx2, >str_tpx3, >str_tpx4, >str_tpx5, >str_tpx6, >str_tpx7
str_tpx0:       .byte "MOSS: Once", 0
str_tpx1:       .byte "MOSS: One", 0
str_tpx2:       .byte "MOSS: The", 0
str_tpx3:       .byte "MOSS: Lily", 0
str_tpx4:       .byte "MOSS: Tim", 0
str_tpx5:       .byte "MOSS: She", 0
str_tpx6:       .byte "MOSS: They", 0
str_tpx7:       .byte "MOSS: Timmy", 0
str_tr_mem_d:   .byte "MEM: DAY ", 0
str_tr_mem_s:   .byte "  ST ", 0
str_tr_mem_c:   .byte "  CL ", 0

tr_pond_row:
    .byte $0A, $11, $0B, $0A, $11, $0B, $0A, $0B
    .byte $11, $0A, $0B, $11, $0A, $0B, $0A, $11
    .byte $0B, $0A, $11, $0B, $0A, $11, $0B, $0A

tr_bg_r0:
    .byte $B3,$B4,$B5,$20,$80,$20,$20,$BE,$20,$20,$82,$83,$20,$20,$81,$20,$20,$20,$BE,$20,$20,$80,$20,$B3,$B4,$B5,$20,$20, 0
tr_bg_r1:
    .byte $20,$20,$20,$86,$87,$88,$20,$20,$20,$20,$84,$85,$20,$20,$20,$20,$86,$87,$88,$20,$20,$20,$20,$20,$20,$20,$20,$20, 0
tr_bg_r2:
    .byte $B1,$20,$20,$20,$BB,$BC,$BC,$BD,$20,$20,$20,$20,$20,$BB,$BC,$BC,$BC,$BD,$20,$20,$20,$20,$20,$20,$B1,$20,$B1,$20, 0
tr_bg_r3:
    .byte $B2,$BF,$20,$20,$20,$20,$20,$20,$20,$BF,$20,$20,$20,$20,$20,$20,$20,$20,$20,$BF,$20,$20,$20,$20,$B2,$BF,$B2,$20, 0
tr_bg_pond:
    .byte $B9,$B6,$B7,$BA,$B8,$B9,$B6,$B7,$B9,$BA,$B6,$B7,$B8,$B9,$BA,$B6,$B7,$B9,$B8,$BA,$B6,$B7,$B9,$BA,$B6,$B7,$B9,$BA, 0
tr_bg_box:
    .byte $C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1, 0

str_tr_title:   .byte "  TURTLE: A SLOW JOURNEY   ", 0
str_tr_sky:     .byte "  ",$12,"      ",$13,"      ",$12,"      ",$12,"   ", 0
str_tr_day:     .byte $1F,"DAY:", 0
str_tr_stp:     .byte "  STEP:", 0
str_tr_clv:     .byte "  ", $18, ":", 0
str_tr_skip:    .byte "MOSS: [THOUGHT CANCELLED] ", 0
str_tr_au0:     .byte "MOSS: POND LOOKS COZY.    ", 0
str_tr_au1:     .byte "MOSS: WARM INSIDE SHELL.  ", 0
str_tr_mon:     .byte "THOUGHTS: DREAM (SEL:CALM)  ", 0
str_tr_moff:    .byte "THOUGHTS: CALM  (SEL:DREAM) ", 0
str_tr_thk:     .byte " PONDERING  L", 0
str_tr_thk2:    .byte "/5 [", 0
str_tr_thk3:    .byte "] B ", 0
str_tr_ctrl:    .byte "L/R:WALK U:EAT A:LOG ST:NAP ", 0

.include "src/runtime/tokens4nes_rt_bundle.inc"
