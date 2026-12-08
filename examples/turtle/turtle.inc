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
TR_PAL_AMBER    = $02C0 ; 0=pond phosphor green, 1=sunset amber (B when idle!)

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

    jsr rt_init
    jsr tr_sram_load

    ; Upload 8x8 phosphor font + 2bpp pixel-art turtle/pond tiles ($00-$7F)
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
    ldx #64
    lda #0
@at:
    sta PPUDATA
    dex
    bne @at

    lda #$09
    sta APU_STATUS

    lda #0
    sta ZP_TR_LIVE
    sta ZP_TR_TUCKED
    sta ZP_TOP_K
    lda #$3F                        ; hdr+sky + pal + clr_log + pond+turtle + status + zone($20)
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
    jsr tr_sram_save
    lda ZP_TR_DIRTY
    ora #$38                        ; redraw pond+turtle + status + zone
    sta ZP_TR_DIRTY
    jmp tr_main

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
    jsr tr_sram_save
    lda ZP_TR_DIRTY
    ora #$38
    sta ZP_TR_DIRTY
    jmp tr_main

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
    jsr tr_sram_save
    lda ZP_TR_DIRTY
    ora #$18
    sta ZP_TR_DIRTY
    jmp tr_main

@chk_dn:
    ; DOWN ($04): cozy shell tuck toggle!
    txa
    and #$04
    beq @chk_sel
    lda ZP_TR_TUCKED
    eor #1
    sta ZP_TR_TUCKED
    lda ZP_TR_DIRTY
    ora #$08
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
    ora #$10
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

    lda #<str_tr_live
    sta ZP_XPTR
    lda #>str_tr_live
    sta ZP_XPTR+1
    jsr tr_push_str
    ; Condition prompt on pond zone (left/mid/right)!
    lda ZP_TR_X
    cmp #6
    bcc @z0
    cmp #12
    bcc @z1
    ldx #2
    jmp @zset
@z0:
    ldx #0
    jmp @zset
@z1:
    ldx #1
@zset:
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
    sta ZP_TR_LIVE
    rts

@auth_thought:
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
    jsr tr_sram_save
    lda ZP_TR_DIRTY
    ora #$10
    sta ZP_TR_DIRTY
    jmp tr_main

@cancel:
    lda #0
    sta ZP_TR_LIVE
    sta ZP_TR_R_HEAD
    sta ZP_TR_R_TAIL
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
    lda PRG_SAVE_HDR+4
    sta ZP_TR_DAY
    lda PRG_SAVE_HDR+5
    cmp #19
    bcc :+
    lda #0
:
    sta ZP_TR_X
    lda PRG_SAVE_HDR+6
    sta ZP_TR_STEPS
    lda PRG_SAVE_HDR+7
    sta ZP_TR_CLOVER
    lda PRG_SAVE_HDR+8
    and #1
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
    lda #RICOHLM_ABI_VER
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
; Bounded 60 Hz NMI Handler (Zero Mapper Writes, < 1,400 Cycles)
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

    lda ZP_TR_LIVE
    beq @nl
    lda ZP_NMI_TMP1
    and #$40
    beq @np
    lda #1
    sta ZP_RT_CANCEL_REQ
    jmp @np
@nl:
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
    cpx #4
    bne @pl
    jmp @done
@pl_a:
    lda tr_pal_amber,x
    sta PPUDATA
    inx
    cpx #4
    bne @pl_a
    jmp @done

    ; P2: Clear pond journal row ($2262)
@p2:
    lda ZP_TR_DIRTY
    and #$04
    beq @p3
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

    ; P4a: Pond Zone Banner ($20 -> < 800 cyc VBlank!)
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
    lda #$02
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

    ; P4b: 2bpp Pixel-Art Turtle + Lily-Pad Pond Scene (~1,774 cyc < 2,273!)
@p4b:
    lda ZP_TR_DIRTY
    and #$08
    bne :+
    jmp @p5
:
    lda ZP_TR_DIRTY
    and #$F7
    sta ZP_TR_DIRTY
    ; Row 10 ($2142): Turtle Shell L ($0E) + Head/Shell R ($0F) at col ZP_TR_X
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$42
    sta PPUADDR
    ldx #0
@tw_lp:
    cpx ZP_TR_X
    beq @draw_tl
    lda ZP_TR_X
    clc
    adc #1
    sta ZP_NMI_TMP0
    cpx ZP_NMI_TMP0
    beq @draw_tr
    lda #$20
    jmp @tw_put
@draw_tl:
    lda #$0E                        ; 2bpp turtle shell left
    jmp @tw_put
@draw_tr:
    lda ZP_TR_TUCKED
    bne @tuck_r
    lda #$0F                        ; 2bpp turtle shell right + bright eye
    jmp @tw_put
@tuck_r:
    lda #$0E                        ; tucked shell!
@tw_put:
    sta PPUDATA
    inx
    cpx #24
    bne @tw_lp

    ; Row 11 ($2162): Pond waves + lily pads + turtle feet ($10)
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$62
    sta PPUADDR
    ldx #0
@pw_lp:
    cpx ZP_TR_X
    beq @draw_ft
    lda tr_pond_row,x
    jmp @pw_put
@draw_ft:
    lda ZP_TR_TUCKED
    bne @ft_lily
    lda #$10                        ; tiny turtle walking feet
    jmp @pw_put
@ft_lily:
    lda #$11                        ; tucked on lily pad
@pw_put:
    sta PPUDATA
    inx
    cpx #24
    bne @pw_lp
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
    lda #<str_tr_ctrl
    sta ZP_TR_PTR
    lda #>str_tr_ctrl
    sta ZP_TR_PTR+1
    jsr tr_puts
    jmp @done

@drain:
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
    lda #$12
@ff_wr:
    pha
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$A4
    sta PPUADDR
    pla
    sta PPUDATA
@dr_ring:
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
tr_pal:         .byte $0F, $1A, $2A, $3A
tr_pal_amber:   .byte $0F, $17, $27, $37

str_tr_z0:      .byte "ZONE: WEST MOSS SHORE       ", 0
str_tr_z1:      .byte "ZONE: LILY COVE SHALLOWS    ", 0
str_tr_z2:      .byte "ZONE: EAST REEDS SANCTUARY  ", 0

tr_pr_lo:       .byte <tr_p0, <tr_p1, <tr_p2
tr_pr_hi:       .byte >tr_p0, >tr_p1, >tr_p2
tr_p0:          .word 1, 403        ; West shore -> "Once"
tr_p1:          .word 1, 385        ; Mid pond -> "One"
tr_p2:          .word 1, 326        ; East reeds -> "Tim"

tr_pond_row:
    .byte $0A, $11, $0B, $0A, $11, $0B, $0A, $0B
    .byte $11, $0A, $0B, $11, $0A, $0B, $0A, $11
    .byte $0B, $0A, $11, $0B, $0A, $11, $0B, $0A

str_tr_title:   .byte $01,$05," TURTLE: SLOW JOURNEY ",$0E,$0F,$05,$02, 0
str_tr_sky:     .byte "  ",$12,"      ",$13,"      ",$12,"      ",$12,"   ", 0
str_tr_day:     .byte $1F,"DAY:", 0
str_tr_stp:     .byte "  STEP:", 0
str_tr_clv:     .byte "  ", $18, ":", 0
str_tr_live:    .byte "[SLOW AI] ", 0
str_tr_skip:    .byte "[NAP TIME - SKIPPED]      ", 0
str_tr_au0:     .byte "[AUTH] MOSS LOOKS COZY.   ", 0
str_tr_au1:     .byte "[AUTH] WARM INSIDE SHELL. ", 0
str_tr_mon:     .byte "PONDER: LIVE 6502 (SEL:OFF) ", 0
str_tr_moff:    .byte "PONDER: AUTH CTRL (SEL:ON)  ", 0
str_tr_ctrl:    .byte "L/R:WALK U:EAT D:TUCK A:LOG ", 0

.include "src/runtime/ricohlm_rt_bundle.inc"
