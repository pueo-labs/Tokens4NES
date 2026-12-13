; =============================================================================
; Museum of Missing Things - Kit Reference Game (Issue #13, 100% 6502 Assembly)
; =============================================================================
; Demonstrates an authored logic-mystery puzzle built on src/runtime/tokens4nes_rt_bundle.inc:
;   - 3 exhibits (SUNDIAL, GLASS OWL, IRON KEY); 1 missing object per case (0..5).
;   - Deterministic authored clue table guarantees the puzzle solves identically
;     with MODEL: ON or MODEL: OFF. The transformer has ZERO game-state authority.
;   - Controls:
;       UP/DOWN : Select exhibit (0..2)
;       A       : Inspect exhibit (shows authored forensic clue)
;       RIGHT   : Accuse / report selected exhibit as the missing item
;       START   : Request optional 4-token live curator caption (tokens4nes_rt)
;       B       : Cancel live caption cleanly (<= 1/5th token) / cycle case on solve
;       SELECT  : Toggle MODEL: ON / OFF (instant authored curator caption when OFF)
; =============================================================================

.include "tables/table_defs.inc"
.include "src/zp_defs.inc"
.include "src/nes_hw.inc"

; Consumer-owned ZP ($B0-$BF)
ZP_MM_CASE      = $B0   ; 0..5, six authored investigations
ZP_MM_CUR       = $B1   ; cursor 0..2
ZP_MM_MODEL_ON  = $B2   ; 1=ON, 0=OFF
ZP_MM_STATE     = $B3   ; 0=explore, 1=solved
ZP_MM_STATUS_ID = $B4   ; 0=intro, 1..3=clue0..2, 4=wrong, 5=solved
ZP_MM_DIRTY     = $B5   ; bit0=hdr+ex0, bit1=pal, bit2=clr_cap, bit3=status+ctrl, bit4=ex1+ex2
ZP_MM_LIVE      = $B6   ; 1=live curator job active
ZP_MM_REQ_ID    = $B7
ZP_MM_COL       = $B8
ZP_MM_ROW       = $B9
ZP_MM_R_HEAD    = $BA
ZP_MM_R_TAIL    = $BB
ZP_MM_PAD_NEW   = $BC
ZP_MM_PAD_OLD   = $BD
ZP_MM_PTR       = $BE   ; 2-byte NMI scratch pointer ($BE-$BF)

MM_INSPECTED    = $0200 ; current case evidence mask
MM_LAST_EXHIBIT = $0201 ; last inspected exhibit, separate from the cursor
MM_HINT_FACTS   = $0202 ; snapshot of inspected exhibits when START was pressed
MM_SOLVED       = $0203 ; validated MM01 mask, never read battery RAM from NMI
MM_RING         = $0280 ; 64-byte ASCII ring buffer ($0280-$02BF)

; =============================================================================
; Reset
; =============================================================================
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
    sta ZP_MM_PAD_OLD
@v2: bit PPUSTATUS
    bpl @v2

    jsr rt_init
    jsr mm_resume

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
    ldx #16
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
    ldx #64
    lda #0
@clr_at:
    sta PPUDATA
    dex
    bne @clr_at

    ; Draw crisp 2bpp warm amber gallery divider below exhibit list while PPU is off!
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$82
    sta PPUADDR
    ldx #28
    lda #$C1
@mm_div:
    sta PPUDATA
    dex
    bne @mm_div

    ; Install three exhibit silhouettes in unused upper CHR-RAM while blanked.
    bit PPUSTATUS
    lda #$0D
    sta PPUADDR
    lda #0
    sta PPUADDR
    ldx #0
@ex_chr:
    lda mm_silhouettes,x
    sta PPUDATA
    inx
    cpx #48
    bne @ex_chr
    ; The cases sit on one brass rail. The sundial, glass owl and iron
    ; key share the selectable exhibits' original silhouette tiles.
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$43
    sta PPUADDR
    ldx #0
@cases:
    lda mm_display_cases,x
    sta PPUDATA
    inx
    cpx #24
    bne @cases
    lda #0
    sta ZP_MM_CUR
    sta ZP_MM_STATE
    sta ZP_MM_STATUS_ID
    sta ZP_MM_LIVE
    sta ZP_TOP_K
    lda #1
    sta ZP_MM_MODEL_ON
    lda #$7B                        ; bit 6 draws the night and case notes
    sta ZP_MM_DIRTY

    bit PPUSTATUS
    lda #$80
    sta PPUCTRL
    lda #$0A
    sta PPUMASK

; =============================================================================
; Main Loop
; =============================================================================
mm_main:
    lda ZP_MM_LIVE
    beq :+
    jmp mm_step_live
:

    lda ZP_MM_PAD_NEW
    beq mm_main
    pha
    lda #0
    sta ZP_MM_PAD_NEW
    pla
    tax

    ; UP ($08)
    and #$08
    beq @chk_dn
    lda ZP_MM_CUR
    beq @up_wrap
    dec ZP_MM_CUR
    jmp @ui_refresh
@up_wrap:
    lda #2
    sta ZP_MM_CUR
    jmp @ui_refresh

@chk_dn:
    txa
    and #$04
    beq @chk_sel
    inc ZP_MM_CUR
    lda ZP_MM_CUR
    cmp #3
    bcs :+
    jmp @ui_refresh
:
    lda #0
    sta ZP_MM_CUR
    jmp @ui_refresh

@chk_sel:
    txa
    and #$20
    beq @chk_a
    lda ZP_MM_MODEL_ON
    eor #1
    sta ZP_MM_MODEL_ON
    lda ZP_MM_DIRTY
    ora #$08
    sta ZP_MM_DIRTY
    jmp mm_main

@chk_a:
    ; A ($80): Inspect exhibit -> authored deterministic clue
    ; A solved case keeps its SOLVED line until B moves on; A and RIGHT wait.
    lda ZP_MM_STATE
    bne @chk_start
    txa
    and #$80
    beq @chk_right
    ldx ZP_MM_CUR
    stx MM_LAST_EXHIBIT
    lda mm_case_bit,x
    ora MM_INSPECTED
    sta MM_INSPECTED
    lda #$40
    sta $4017
    lda #1
    sta $4015
    lda #$83
    sta $4000
    lda #0
    sta $4001
    lda #$80
    sta $4002
    lda #$08
    sta $4003
    txa
    clc
    adc #1                          ; status_id = 1..3 (clue for exhibit 0..2)
    sta ZP_MM_STATUS_ID
    lda ZP_MM_DIRTY
    ora #$59
    sta ZP_MM_DIRTY
    jmp mm_main

@chk_right:
    ; RIGHT ($01): Accuse selected exhibit as the missing item!
    txa
    and #$01
    beq @chk_start
    ldy ZP_MM_CASE
    lda mm_solution_tbl,y
    cmp ZP_MM_CUR
    beq @solved
    lda #4                          ; WRONG EXHIBIT
    sta ZP_MM_STATUS_ID
    lda ZP_MM_DIRTY
    ora #$08
    sta ZP_MM_DIRTY
    jmp mm_main
@solved:
    lda #1
    sta ZP_MM_STATE
    lda #5                          ; SOLVED!
    sta ZP_MM_STATUS_ID
    jsr mm_save_solved
    lda ZP_MM_DIRTY
    ora #$48
    sta ZP_MM_DIRTY
    jmp mm_main

@chk_start:
    ; START ($10): Optional live curator caption via tokens4nes_rt
    txa
    and #$10
    beq @chk_b
    jsr mm_start_caption
    jmp mm_main

@chk_b:
    ; B ($40) when solved: advance to the next of six cases
    txa
    and #$40
    bne :+
    jmp mm_main
:
    lda ZP_MM_STATE
    bne :+
    jmp mm_main
:
    lda ZP_MM_CASE
    clc
    adc #1
    cmp #6
    bcc :+
    lda #0
:
    sta ZP_MM_CASE
    lda #0
    sta MM_INSPECTED
    sta MM_HINT_FACTS
    sta MM_LAST_EXHIBIT
    sta ZP_MM_STATE
    sta ZP_MM_STATUS_ID
    lda ZP_MM_DIRTY
    ora #$7D
    sta ZP_MM_DIRTY
    jmp mm_main

@ui_refresh:
    lda ZP_MM_DIRTY
    ora #$11                        ; top + mid exhibit cursor rows
    sta ZP_MM_DIRTY
    jmp mm_main

mm_step_live:
    jsr rt_step
    cmp #RT_FRAG
    beq @got_frag
    cmp #RT_DONE
    beq @done
    cmp #RT_CANCEL
    beq @cancel
    cmp #RT_BUSY
    bne :+
    jmp mm_main
:
    jmp @cancel

@got_frag:
    lda ZP_MM_REQ_ID
    jsr rt_get_fragment
    beq :+
    jsr mm_emit_tok
:
    jmp mm_main

@done:
    lda ZP_MM_REQ_ID
    jsr rt_get_fragment
    beq :+
    jsr mm_emit_tok
:
    lda #0
    sta ZP_MM_LIVE
    lda ZP_MM_DIRTY
    ora #$08
    sta ZP_MM_DIRTY
    jmp mm_main

@cancel:
    lda #0
    sta ZP_MM_LIVE
    sta ZP_MM_R_HEAD
    sta ZP_MM_R_TAIL
    lda ZP_MM_DIRTY
    ora #$0C
    sta ZP_MM_DIRTY
    jmp mm_main

; -----------------------------------------------------------------------------
; mm_start_caption: Optional live 4-token curator flavor (or authored fallback)
; -----------------------------------------------------------------------------
mm_start_caption:
    lda #0
    sta ZP_MM_COL
    sta ZP_MM_ROW
    sta ZP_MM_R_HEAD
    sta ZP_MM_R_TAIL
    lda ZP_MM_DIRTY
    ora #$0C
    sta ZP_MM_DIRTY

    lda MM_INSPECTED
    sta MM_HINT_FACTS
    lda ZP_MM_DIRTY
    ora #$20
    sta ZP_MM_DIRTY
    lda MM_HINT_FACTS
    bne :+
    lda #<mm_no_clue
    sta ZP_XPTR
    lda #>mm_no_clue
    sta ZP_XPTR+1
    jmp @caption
:
    lda ZP_MM_MODEL_ON
    beq @authored
    lda ZP_SELFTEST
    cmp #1
    bne @authored

    ; Push prompt prefix into ring
    ldx MM_LAST_EXHIBIT
    lda mm_pfx_lo,x
    sta ZP_XPTR
    lda mm_pfx_hi,x
    sta ZP_XPTR+1
    ldy #0
@p_lp:
    lda (ZP_XPTR),y
    beq @p_dn
    jsr mm_ring_push
    iny
    bne @p_lp
@p_dn:
    ldx MM_LAST_EXHIBIT
    lda mm_prompt_lo,x
    sta ZP_RT_PROMPT_PTR
    lda mm_prompt_hi,x
    sta ZP_RT_PROMPT_PTR+1
    lda #2
    sta ZP_RT_PROMPT_LEN
    lda #4
    sta ZP_RT_MAX_GEN
    jsr rt_begin_job
    bcs @authored
    sta ZP_MM_REQ_ID
    lda #1
    sta ZP_MM_LIVE
    rts

@authored:
    ldx MM_LAST_EXHIBIT
    lda mm_cap_fb_lo,x
    sta ZP_XPTR
    lda mm_cap_fb_hi,x
    sta ZP_XPTR+1
@caption:
    ldy #0
@f_lp:
    lda (ZP_XPTR),y
    beq @f_dn
    jsr mm_ring_push
    iny
    bne @f_lp
@f_dn:
    rts

mm_emit_tok:
    sta ZP_T0
    ldy #0
@lp:
    lda PRG_TOK_BUF,y
    jsr mm_ring_push
    iny
    cpy ZP_T0
    bne @lp
    rts

mm_ring_push:
    ldx ZP_MM_R_HEAD
    sta MM_RING,x
    inx
    txa
    and #$3F
    cmp ZP_MM_R_TAIL
    beq @full
    sta ZP_MM_R_HEAD
@full:
    rts

; Only consecutive solved nights can be earned. Reject gaps, unknown bits
; and broken check bytes even if the four header bytes happen to match.
; X selects the primary ($00) or the previous record ($10). A=0 on failure.
mm_read_record:
    lda PRG_SAVE_HDR,x
    cmp #'M'
    bne @bad
    cmp PRG_SAVE_HDR+1,x
    bne @bad
    lda PRG_SAVE_HDR+2,x
    cmp #'0'
    bne @bad
    lda PRG_SAVE_HDR+3,x
    cmp #'1'
    bne @bad
    lda PRG_SAVE_HDR+4,x
    cmp #64
    bcs @bad
    adc #1                         ; carry clear
    and PRG_SAVE_HDR+4,x
    bne @bad
    lda PRG_SAVE_HDR+5,x
    eor #$5A
    cmp PRG_SAVE_HDR+4,x
    beq @done
@bad:
    lda #0
@done:
    cmp #0                         ; callers branch on the mask, not checksum equality
    rts

mm_resume:
    lda #0
    jsr mapper_set_ram_bank
    ldx #0
    jsr mm_read_record
    bne :+
    ldx #$10
    jsr mm_read_record
:
    sta MM_SOLVED
    ldx #0
@next:
    lsr a
    bcc @ready
    inx
    cpx #6
    bcc @next
    ldx #0                         ; full journal: replay from night one
@ready:
    stx ZP_MM_CASE
    rts

; Keep the old six-byte MM01 receipt at $6F80 for readers. A shadow at
; $6F90 survives reset while the primary is changing. Commit magic last.
mm_save_solved:
    lda #0
    jsr mapper_set_ram_bank
    ldx #0
    jsr mm_read_record
    beq @write                     ; never replace a good shadow with a torn primary
    lda #0
    sta PRG_SAVE_HDR+$10
    ldx #5
@copy:
    lda PRG_SAVE_HDR,x
    sta PRG_SAVE_HDR+$10,x
    dex
    bpl @copy
@write:
    lda #0
    sta PRG_SAVE_HDR
    lda #'M'
    sta PRG_SAVE_HDR+1
    lda #'0'
    sta PRG_SAVE_HDR+2
    lda #'1'
    sta PRG_SAVE_HDR+3
    ldx ZP_MM_CASE
    lda mm_case_bit,x
    ora MM_SOLVED
    sta MM_SOLVED
    sta PRG_SAVE_HDR+4
    eor #$5A
    sta PRG_SAVE_HDR+5
    lda #'M'
    sta PRG_SAVE_HDR
    rts

; =============================================================================
; NMI Handler (one UI slice per vblank, zero mapper writes)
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
@pad_lp:
    asl a
    pha
    lda JOY1
    and #$03
    cmp #1
    pla
    adc #0
    dex
    bne @pad_lp
    tax
    txa
    eor #$FF
    ora ZP_MM_PAD_OLD
    eor #$FF
    stx ZP_MM_PAD_OLD
    pha
    and #$40                        ; B cancels active curator job safely
    beq @no_c
    lda ZP_MM_LIVE
    beq @no_c
    lda #1
    sta ZP_RT_CANCEL_REQ
    pla
    lda #0
    pha
@no_c:
    pla
    ; While a reply is generating, keep only the setting toggles (SELECT) and
    ; B. Action presses would otherwise all fire when the reply finishes.
    ldy ZP_MM_LIVE
    beq @no_c_merge
    and #$60
@no_c_merge:
    ora ZP_MM_PAD_NEW
    sta ZP_MM_PAD_NEW

    ; Priority 1: Palette
    lda ZP_MM_DIRTY
    and #$02
    beq @chk_clr
    lda ZP_MM_DIRTY
    and #$FD
    sta ZP_MM_DIRTY
    bit PPUSTATUS
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #0
@pl:
    lda mm_pal,x
    sta PPUDATA
    inx
    cpx #4
    bne @pl
    jmp @nmi_done

    ; Priority 2: Clear 2-row curator caption box (rows 17..18)
@chk_clr:
    lda ZP_MM_DIRTY
    and #$04
    beq @chk_top
    lda ZP_MM_DIRTY
    and #$FB
    sta ZP_MM_DIRTY
    lda #0
    sta ZP_MM_COL
    sta ZP_MM_ROW
    ldy #0
@cr:
    bit PPUSTATUS
    lda mm_box_hi,y
    sta PPUADDR
    lda mm_box_lo,y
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
    jmp @nmi_done

    ; Priority 3a: Header + Exhibit 0
@chk_top:
    lda ZP_MM_DIRTY
    and #$01
    bne :+
    jmp @chk_mid
:
    lda ZP_MM_DIRTY
    and #$FE
    sta ZP_MM_DIRTY
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$62
    sta PPUADDR
    lda #<str_mm_title
    sta ZP_MM_PTR
    lda #>str_mm_title
    sta ZP_MM_PTR+1
    jsr mm_nmi_puts
    lda ZP_MM_CASE
    clc
    adc #'1'
    sta PPUDATA
    ldx #0
    jsr mm_draw_ex_row
    jmp @nmi_done

    ; Priority 3b: Exhibits 1 & 2
@chk_mid:
    lda ZP_MM_DIRTY
    and #$10
    bne :+
    jmp @chk_bot
:
    lda ZP_MM_DIRTY
    and #$EF
    sta ZP_MM_DIRTY
    ldx #1
    jsr mm_draw_ex_row
    ldx #2
    jsr mm_draw_ex_row
    jmp @nmi_done

    ; Priority 3c: Clue/verdict line + model status + controls
@chk_bot:
    lda ZP_MM_DIRTY
    and #$08
    bne :+
    jmp @chk_hint
:
    lda ZP_MM_DIRTY
    and #$F7
    sta ZP_MM_DIRTY

    ; Row 13: Deterministic authored clue or verdict
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    jsr mm_put_status_line

    ; Row 15: Model status
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$E2
    sta PPUADDR
    lda ZP_MM_MODEL_ON
    beq @moff
    lda ZP_MM_LIVE
    bne @mbusy
    lda #<str_mm_mon
    sta ZP_MM_PTR
    lda #>str_mm_mon
    sta ZP_MM_PTR+1
    jmp @mput
@mbusy:
    lda #<str_mm_mbusy
    sta ZP_MM_PTR
    lda #>str_mm_mbusy
    sta ZP_MM_PTR+1
    jmp @mput
@moff:
    lda #<str_mm_moff
    sta ZP_MM_PTR
    lda #>str_mm_moff
    sta ZP_MM_PTR+1
@mput:
    jsr mm_nmi_puts

    ; Row 22: Controls
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$C2
    sta PPUADDR
    lda #<str_mm_ctrl
    sta ZP_MM_PTR
    lda #>str_mm_ctrl
    sta ZP_MM_PTR+1
    jsr mm_nmi_puts
    jmp @nmi_done

    ; The curator relates only the exhibit marks held when START was pressed.
@chk_hint:
    lda ZP_MM_DIRTY
    and #$40
    beq @compare
    lda ZP_MM_DIRTY
    and #$BF
    sta ZP_MM_DIRTY
    jsr mm_draw_story
    jmp @nmi_done
@compare:
    lda ZP_MM_DIRTY
    and #$20
    beq @drain
    lda ZP_MM_DIRTY
    and #$DF
    sta ZP_MM_DIRTY
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$82
    sta PPUADDR
    lda MM_HINT_FACTS
    bne @marks
    lda #<mm_look
    sta ZP_MM_PTR
    lda #>mm_look
    sta ZP_MM_PTR+1
    jsr mm_nmi_puts
    jmp @nmi_done
@marks:
    lda #<mm_compare
    sta ZP_MM_PTR
    lda #>mm_compare
    sta ZP_MM_PTR+1
    jsr mm_nmi_puts
    ldx #0
@fact:
    lda mm_case_bit,x
    and MM_HINT_FACTS
    beq @blank
    txa
    clc
    ldy ZP_MM_CASE
    adc mm_case_offset,y
    tay
    lda mm_fact_tbl,y
    tay
    lda mm_mark,y
    jmp @put
@blank:
    lda #'-'
@put:
    sta PPUDATA
    lda #' '
    sta PPUDATA
    inx
    cpx #3
    bcc @fact
    ldx #7                          ; erase remainder of the 28-column prompt
@erase:
    sta PPUDATA
    dex
    bne @erase
    jmp @nmi_done

    ; Priority 4: Drain up to 4 chars/frame from MM_RING
@drain:
    ldx #4
@dl:
    lda ZP_MM_R_TAIL
    cmp ZP_MM_R_HEAD
    beq @nmi_done
    tay
    lda MM_RING,y
    pha
    iny
    tya
    and #$3F
    sta ZP_MM_R_TAIL
    pla
    cmp #$20
    bcc @dn
    cmp #$7F
    bcs @dn
    ldy ZP_MM_ROW
    cpy #2
    bcs @dn
    pha
    bit PPUSTATUS
    lda mm_box_lo,y
    clc
    adc ZP_MM_COL
    pha
    lda mm_box_hi,y
    adc #0
    sta PPUADDR
    pla
    sta PPUADDR
    pla
    sta PPUDATA
    inc ZP_MM_COL
    lda ZP_MM_COL
    cmp #26
    bcc @dn
    lda #0
    sta ZP_MM_COL
    inc ZP_MM_ROW
@dn:
    dex
    bne @dl

@nmi_done:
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

; One separate vblank slice. The hint text stays independent of live captions.
mm_draw_story:
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$82                        ; row 4
    sta PPUADDR
    ldx ZP_MM_CASE
    jsr mm_write_note
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$02                        ; row 24
    sta PPUADDR
    lda ZP_MM_STATE
    bne @reveal
    lda #<mm_night
    sta ZP_MM_PTR
    lda #>mm_night
    sta ZP_MM_PTR+1
    jsr mm_nmi_puts
    lda ZP_MM_CASE
    clc
    adc #'1'
    sta PPUDATA
    lda #<mm_search
    sta ZP_MM_PTR
    lda #>mm_search
    sta ZP_MM_PTR+1
    jsr mm_nmi_puts
    ldx MM_INSPECTED
    lda mm_counts,x
    sta PPUDATA
    lda #'/'
    sta PPUDATA
    lda #'3'
    sta PPUDATA
    rts
@reveal:
    lda ZP_MM_CASE
    clc
    adc #6
    tax
    cpx #11
    bne mm_write_note
    lda MM_INSPECTED
    cmp #7
    bne mm_write_note
    inx
mm_write_note:
    lda mm_note_lo,x
    sta ZP_MM_PTR
    lda mm_note_hi,x
    sta ZP_MM_PTR+1
    jmp mm_nmi_puts

mm_draw_ex_row:
    bit PPUSTATUS
    lda mm_ex_hi,x
    sta PPUADDR
    lda mm_ex_lo,x
    sta PPUADDR
    lda #$20
    cpx ZP_MM_CUR
    bne :+
    lda #'>'
:
    sta PPUDATA
    lda #$20
    sta PPUDATA
    txa
    clc
    adc #$D0
    sta PPUDATA
    lda mm_case_bit,x
    and MM_INSPECTED
    beq @unknown
    txa
    ldy ZP_MM_CASE
    clc
    adc mm_case_offset,y
    tay
    lda mm_fact_tbl,y
    tay
    lda mm_mark,y
    jmp @mark
@unknown:
    lda #'?'
@mark:
    sta PPUDATA
    lda #' '
    sta PPUDATA
    lda mm_ex_name_lo,x
    sta ZP_MM_PTR
    lda mm_ex_name_hi,x
    sta ZP_MM_PTR+1
    jmp mm_nmi_puts

mm_put_status_line:
    lda ZP_MM_STATUS_ID
    beq @st_intro
    cmp #4
    beq @st_wrong
    cmp #5
    beq @st_solved
    ; Clue for exhibit (STATUS_ID - 1) under current CASE
    sec
    sbc #1
    ldx ZP_MM_CASE
    clc
    adc mm_case_offset,x
    tax
    lda mm_fact_tbl,x
    tax
    lda mm_fact_lo,x
    sta ZP_MM_PTR
    lda mm_fact_hi,x
    sta ZP_MM_PTR+1
    jmp mm_nmi_puts
@st_intro:
    lda #<str_st_intro
    sta ZP_MM_PTR
    lda #>str_st_intro
    sta ZP_MM_PTR+1
    jmp mm_nmi_puts
@st_wrong:
    lda #<str_st_wrong
    sta ZP_MM_PTR
    lda #>str_st_wrong
    sta ZP_MM_PTR+1
    jmp mm_nmi_puts
@st_solved:
    lda #<str_st_solved
    sta ZP_MM_PTR
    lda #>str_st_solved
    sta ZP_MM_PTR+1
    jmp mm_nmi_puts

mm_nmi_puts:
    ldy #0
@lp:
    lda (ZP_MM_PTR),y
    beq @dn
    sta PPUDATA
    iny
    bne @lp
@dn:
    rts

; =============================================================================
; Authored Puzzle Tables (Deterministic, Zero Model Authority)
; =============================================================================
mm_display_cases:
    .byte $01,$05,$D0,$05,$02,$20,$20,$20,$20,$01,$05,$D1
    .byte $05,$02,$20,$20,$20,$20,$01,$05,$D2,$05,$02,$20
mm_pal:
    .byte $0F,$12,$28,$37
mm_solution_tbl: .byte 1, 2, 0, 2, 0, 1
mm_counts: .byte "01121223"
mm_night: .byte "NIGHT ",0
mm_search: .byte "/6        CHECKED ",0
mm_note_lo: .byte <mm_note0,<mm_note1,<mm_note2,<mm_note3,<mm_note4,<mm_note5,<mm_note6,<mm_note7,<mm_note8,<mm_note9,<mm_note10,<mm_note11,<mm_note12
mm_note_hi: .byte >mm_note0,>mm_note1,>mm_note2,>mm_note3,>mm_note4,>mm_note5,>mm_note6,>mm_note7,>mm_note8,>mm_note9,>mm_note10,>mm_note11,>mm_note12
mm_note0: .byte "EACH DAWN THE LOOT RETURNS. ",0
mm_note1: .byte "THE OWL TAPS THE VAULT.     ",0
mm_note2: .byte "A CHIRP BEHIND THE WALL!    ",0
mm_note3: .byte "THE OWL TRIES THE KEY AGAIN.",0
mm_note4: .byte "THE HATCH SLAMS SHUT.       ",0
mm_note5: .byte "A WING BEATS IN THE DARK.   ",0
mm_note6: .byte "THE OWL WAITS BY THE VAULT. ",0
mm_note7: .byte "THE KEY TURNS. A FAINT PEEP.",0
mm_note8: .byte "THE DIAL POINTS TO A HATCH. ",0
mm_note9: .byte "THE KEY FITS THE HATCH!     ",0
mm_note10: .byte "THE DIAL PROPS IT OPEN.     ",0
mm_note11: .byte "TWO GLASS OWLS FLY FREE.    ",0
mm_note12: .byte "MAMA OWL AND CHICK FLY HOME.",0
mm_case_bit:     .byte 1, 2, 4, 8, 16, 32
mm_case_offset:  .byte 0, 3, 6, 9, 12, 15
; Each case has one disturbed stand and two independent signs of continuity.
mm_fact_tbl: .byte 0,1,2, 2,0,3, 1,4,0, 4,2,5, 3,0,4, 2,5,4
mm_look:     .byte "FIND THE DISTURBED STAND.   ",0
mm_no_clue:  .byte "LOOK WITH A, THEN START.",0
mm_compare:  .byte "COMPARE MARKS: ",0
mm_mark:     .byte "LDWTSP"
mm_fact_lo:  .byte <mm_latch,<mm_dust,<mm_wax,<mm_track,<mm_silk,<mm_print
mm_fact_hi:  .byte >mm_latch,>mm_dust,>mm_wax,>mm_track,>mm_silk,>mm_print
mm_latch: .byte "L: LATCH STILL WIRED SHUT.  ",0
mm_dust:  .byte "D: OUTLINE IN VELVET DUST.  ",0
mm_wax:   .byte "W: WAX SEAL STILL UNBROKEN. ",0
mm_track: .byte "T: FRESH DRAG TRACK IN FELT.",0
mm_silk:  .byte "S: SILK TIE STILL KNOTTED.  ",0
mm_print: .byte "P: PRINT INSIDE EMPTY STAND.",0
mm_silhouettes:
    .byte $00,$04,$0C,$1C,$38,$70,$FE,$00, $00,$00,$04,$08,$10,$20,$00,$00
    .byte $42,$7E,$DB,$FF,$7E,$3C,$24,$00, $00,$00,$24,$18,$00,$00,$00,$00
    .byte $1C,$22,$22,$1C,$10,$18,$10,$1C, $00,$00,$00,$00,$00,$00,$00,$00

mm_ex_hi:         .byte $20, $21, $21
mm_ex_lo:         .byte $C2, $02, $42
mm_box_hi:        .byte $22, $22
mm_box_lo:        .byte $23, $43

mm_ex_name_lo:    .byte <str_ex0, <str_ex1, <str_ex2
mm_ex_name_hi:    .byte >str_ex0, >str_ex1, >str_ex2

mm_prompt_lo:     .byte <mm_p0, <mm_p1, <mm_p2
mm_prompt_hi:     .byte >mm_p0, >mm_p1, >mm_p2
mm_p0:            .word 1, 403      ; BOS + " Once" -> " upon a time,"
mm_p1:            .word 1, 385      ; BOS + " One"  -> " day, a little"
mm_p2:            .word 1, 291      ; BOS + " The"  -> "re was a big"

mm_pfx_lo:        .byte <str_mp0, <str_mp1, <str_mp2
mm_pfx_hi:        .byte >str_mp0, >str_mp1, >str_mp2
str_mp0:          .byte "Once", 0
str_mp1:          .byte "One", 0
str_mp2:          .byte "The", 0

mm_cap_fb_lo:     .byte <str_cf0, <str_cf1, <str_cf2
mm_cap_fb_hi:     .byte >str_cf0, >str_cf1, >str_cf2

str_mm_title:     .byte $FE," MUSEUM OF MISSING THINGS ", 0
str_ex0:          .byte "CASE A: BRASS SUNDIAL   ", 0
str_ex1:          .byte "CASE B: GLASS OWL       ", 0
str_ex2:          .byte "CASE C: IRON VAULT KEY  ", 0
str_st_intro:     .byte "WHICH CASE LOST ITS OBJECT? ", 0
str_st_wrong:     .byte "WRONG CASE - CHECK CLUES!   ", 0
str_st_solved:    .byte "SOLVED! CASE CLOSED (B:NEXT)", 0
str_mm_mon:       .byte "CURATOR: ON  (START=CAPTION)", 0
str_mm_mbusy:     .byte "CURATOR: WRITING... (B=STOP)", 0
str_mm_moff:      .byte "CURATOR: OFF (AUTHORED NOTE)", 0
str_mm_ctrl:      .byte "A:LOOK R:ACCUSE SEL:CURATOR ", 0
str_cf0:          .byte "NOTE: SUNDIAL DATED 1884.", 0
str_cf1:          .byte "NOTE: OWL BLOWN IN VENICE.", 0
str_cf2:          .byte "NOTE: KEY FORGED IN IRON.", 0

.include "src/runtime/tokens4nes_rt_bundle.inc"
