; =============================================================================
; Village Notice Board - Minimal Example Consumer of tokens4nes_rt.inc (Issue #12)
; =============================================================================
; Completely independent of Midnight Signal. Demonstrates how any NES homebrew
; game integrates the reusable 6502 transformer runtime (TOKENS4NES_ABI_VER = $01):
;   1. Call rt_init once on boot (verifies ROM CRCs, sets RT_READY or RT_ERROR).
;   2. Keep all game state in ZP $B0-$BF; never touch mapper regs inside NMI.
;   3. On A press, call rt_begin_job (bounded 4-token rumor) or show authored
;      notice immediately when MODEL=OFF or RT_ERROR.
;   4. Poll rt_step in main loop; read decoded ASCII via rt_get_fragment.
;   5. On B press inside NMI, set ZP_RT_CANCEL_REQ = 1 for safe layer-boundary
;      cancel with zero stale tokens.
; =============================================================================

.include "tables/table_defs.inc"
.include "src/zp_defs.inc"
.include "src/nes_hw.inc"

; Consumer-owned zero-page variables ($B0-$BF)
ZP_NB_BOARD     = $B0   ; 0=Mill Square, 1=Harbor Pier, 2=Pine Trail
ZP_NB_MODEL_ON  = $B1   ; 1=live stories260K rumor, 0=authored notice only
ZP_NB_PAL       = $B2   ; 0=Green phosphor, 1=Amber phosphor
ZP_NB_REQ_ID    = $B3   ; active rt_begin_job request ID
ZP_NB_DIRTY     = $B4   ; bit0=screen redraw, bit1=palette, bit2=rumor clear
ZP_NB_LIVE      = $B5   ; 1=live job active
ZP_NB_COL       = $B6   ; rumor column (0..25)
ZP_NB_ROW       = $B7   ; rumor row (0..3)
ZP_NB_R_HEAD    = $B8   ; ASCII ring head
ZP_NB_R_TAIL    = $B9   ; ASCII ring tail
ZP_NB_PAD_NEW   = $BA
ZP_NB_PAD_OLD   = $BB
ZP_NB_PTR       = $BC   ; 2-byte NMI scratch pointer ($BC-$BD)
ZP_NB_COUNT     = $BE   ; completed live posts counter

MODEL_HAS_ACTION_HEAD = 1
NB_TIME_ID = 378
NB_PERSON_ID = 374
NB_ABSTAIN_ID = 450

NB_ASK          = $0200 ; 1=when, 2=who
NB_ASK_BOARD    = $0201 ; authoritative board at request admission
NB_PROPOSAL     = $0202 ; 0=abstain, 1=time, 2=person
NB_SCORE_LO     = $0203
NB_SCORE_HI     = $0204 ; signed high byte biased for comparison
NB_GUIDE_ARMED  = $0205 ; survives completion until input and display commit in NMI
NB_FACT_PENDING = $0206 ; 1..5 fixed passage, zero=none
NB_TIDE_CLOCK   = $0207 ; one optional water tile updated on otherwise idle frames
NB_SELECTED     = $0208 ; candidate index for this request, committed after validation
NB_RING = $0280         ; 64-byte ASCII ring buffer ($0280-$02BF)

; =============================================================================
; Reset Entry Point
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
    sta ZP_NB_PAD_OLD
@v2: bit PPUSTATUS
    bpl @v2

    ; Initialize reusable 6502 transformer runtime (mapper + matvec + ROM CRC)
    jsr rt_init

    ; Upload the 4 KiB common font and original village artwork from Bank 21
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
@chr_loop:
    lda (ZP_XPTR),y
    sta PPUDATA
    iny
    bne @chr_loop
    inc ZP_XPTR+1
    dex
    bne @chr_loop

    ; Clear Nametable 0 ($2000-$23FF)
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
@clr_attr:
    lda scene_attributes,x
    sta PPUDATA
    inx
    cpx #64
    bne @clr_attr

    ; Draw crisp 2bpp beveled notice frame around the posted notice while PPU is off!
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$C2
    sta PPUADDR
    ldx #0
@nb_ft:
    lda nb_box_top,x
    beq @nb_fb_s
    sta PPUDATA
    inx
    jmp @nb_ft
@nb_fb_s:
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$62
    sta PPUADDR
    ldx #0
@nb_fb:
    lda nb_box_bot,x
    beq @nb_fd
    sta PPUDATA
    inx
    jmp @nb_fb
@nb_fd:
    ; Place the village along the lower shore with rendering disabled.
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #0
@shore:
    lda nb_shore,x
    sta PPUDATA
    inx
    cpx #96
    bne @shore

    ; Two original harbor sprites share the second pattern table.
    bit PPUSTATUS
    lda #$10
    sta PPUADDR
    lda #0
    sta PPUADDR
    ldx #0
@silhouette:
    lda nb_sprites,x
    sta PPUDATA
    inx
    cpx #32
    bne @silhouette
    lda #0
    sta OAMADDR
    tax
    lda #$FF
@hide:
    sta OAMDATA
    inx
    bne @hide
    ldx #0
@place:
    lda nb_harbor_oam,x
    sta OAMDATA
    inx
    cpx #8
    bne @place
    lda #0
    sta OAMADDR

    ; Default game state
    lda #0
    sta ZP_NB_BOARD
    sta ZP_NB_PAL
    sta ZP_NB_LIVE
    sta ZP_NB_COL
    sta ZP_NB_ROW
    sta ZP_NB_R_HEAD
    sta ZP_NB_R_TAIL
    sta ZP_NB_COUNT
    lda #1
    sta ZP_NB_MODEL_ON
    lda #0
    sta ZP_TOP_K
    lda #$1B                        ; bit0=title+b0, bit1=pal, bit3=bot, bit4=b1+b2
    sta ZP_NB_DIRTY

    ; Enable NMI and background rendering
    bit PPUSTATUS
    lda #$88
    sta PPUCTRL
    lda #$1E
    sta PPUMASK

; =============================================================================
; Main Loop: Controller actions + cooperative rt_step
; =============================================================================
nb_main_loop:
    lda ZP_NB_LIVE
    beq :+
    jmp @step_live
:

    ; Idle: consume controller edges
    lda ZP_NB_PAD_NEW
    beq nb_main_loop
    pha
    lda #0
    sta ZP_NB_PAD_NEW
    pla

    ; UP ($08): previous board
    tax
    and #$08
    beq @chk_dn
    lda ZP_NB_BOARD
    beq @wrap_up
    dec ZP_NB_BOARD
    jmp @redraw
@wrap_up:
    lda #2
    sta ZP_NB_BOARD
    jmp @redraw

@chk_dn:
    txa
    and #$04
    beq @chk_sel
    inc ZP_NB_BOARD
    lda ZP_NB_BOARD
    cmp #3
    bcc @redraw
    lda #0
    sta ZP_NB_BOARD
    jmp @redraw

@chk_sel:
    txa
    and #$20
    beq @chk_start
    lda ZP_NB_MODEL_ON
    eor #1
    sta ZP_NB_MODEL_ON
    jmp @redraw

@chk_start:
    txa
    and #$10
    beq @chk_guide
    lda ZP_NB_PAL
    eor #1
    sta ZP_NB_PAL
    lda ZP_NB_DIRTY
    ora #$02
    sta ZP_NB_DIRTY
    jmp nb_main_loop

@chk_guide:
    txa
    and #$40
    beq :+
    jmp nb_main_loop
:
    txa
    and #$03
    beq @chk_a
    cmp #3
    beq nb_main_loop
    jsr nb_query_guide
    jmp nb_main_loop
@chk_a:
    txa
    and #$80
    beq nb_main_loop
    jsr nb_post_notice
    jmp nb_main_loop

@redraw:
    lda #0
    sta NB_GUIDE_ARMED
    sta NB_FACT_PENDING
    lda ZP_NB_R_HEAD
    sta ZP_NB_R_TAIL
    lda ZP_NB_DIRTY
    ora #$1D                        ; redraw all UI slices + clear rumor box
    sta ZP_NB_DIRTY
    jmp nb_main_loop

; Active live inference step
@step_live:
    jsr rt_step
    cmp #RT_FRAG
    beq @got_frag
    cmp #RT_DONE
    beq @live_done
    cmp #RT_CANCEL
    beq @live_cancel
    cmp #RT_BUSY
    bne :+
    jmp nb_main_loop
:
    ; RT_CTX_FULL / RT_ERROR -> finish cleanly
    jmp @live_cancel

@got_frag:
    lda ZP_NB_REQ_ID
    jsr rt_get_fragment
    beq :+
    jsr nb_emit_prg_tok
:
    jmp nb_main_loop

@live_done:
    lda ZP_NB_LIVE
    cmp #2
    bne :+
    jsr nb_complete_guide
    jmp nb_main_loop
:
    lda ZP_NB_REQ_ID
    jsr rt_get_fragment
    beq :+
    jsr nb_emit_prg_tok
:
    lda #0
    sta ZP_NB_LIVE
    inc ZP_NB_COUNT
    lda ZP_NB_DIRTY
    ora #$08                        ; update bottom status line
    sta ZP_NB_DIRTY
    jmp nb_main_loop

@live_cancel:
    lda #0
    sta NB_GUIDE_ARMED
    sta NB_FACT_PENDING
    sta ZP_NB_LIVE
    sta ZP_NB_R_HEAD
    sta ZP_NB_R_TAIL
    lda ZP_NB_DIRTY
    ora #$0C                        ; clear rumor box + update status line
    sta ZP_NB_DIRTY
    jmp nb_main_loop

; -----------------------------------------------------------------------------
; nb_post_notice: Trigger live stories260K burst or instant authored fallback
; -----------------------------------------------------------------------------
nb_post_notice:
    lda #0
    sta NB_GUIDE_ARMED
    sta NB_FACT_PENDING
    sta ZP_NB_COL
    sta ZP_NB_ROW
    sta ZP_NB_R_HEAD
    sta ZP_NB_R_TAIL
    lda ZP_NB_DIRTY
    ora #$0C                        ; clear rumor box + update status line
    sta ZP_NB_DIRTY

    ; If MODEL=OFF or runtime not healthy, emit authored fallback immediately
    lda ZP_NB_MODEL_ON
    beq @authored_only
    lda ZP_SELFTEST
    cmp #1
    bne @authored_only

    ; Push opening prefix word so the rumor reads as a complete phrase
    ldx ZP_NB_BOARD
    lda nb_pfx_lo,x
    sta ZP_XPTR
    lda nb_pfx_hi,x
    sta ZP_XPTR+1
    ldy #0
@pfx_lp:
    lda (ZP_XPTR),y
    beq @pfx_dn
    jsr nb_ring_push
    iny
    bne @pfx_lp
@pfx_dn:

    ; Select prompt pointer for current board (0..2)
    ldx ZP_NB_BOARD
    lda nb_prompt_lo,x
    sta ZP_RT_PROMPT_PTR
    lda nb_prompt_hi,x
    sta ZP_RT_PROMPT_PTR+1
    lda #2
    sta ZP_RT_PROMPT_LEN
    lda #4                          ; bounded 4-token village rumor
    sta ZP_RT_MAX_GEN
    jsr rt_begin_job
    bcs @authored_only
    sta ZP_NB_REQ_ID
    lda #1
    sta ZP_NB_LIVE
    rts

@authored_only:
    ldx ZP_NB_BOARD
    lda nb_fallback_lo,x
    sta ZP_XPTR
    lda nb_fallback_hi,x
    sta ZP_XPTR+1
    ldy #0
@fb_loop:
    lda (ZP_XPTR),y
    beq @fb_done
    jsr nb_ring_push
    iny
    bne @fb_loop
@fb_done:
    rts

; Read-only field guide. The model proposes a type. The board supplies
; the current fact, and owns every side effect of displaying a result.
nb_query_guide:
    sta NB_ASK
    lda #0
    sta NB_FACT_PENDING
    lda #1
    sta NB_GUIDE_ARMED
    lda ZP_NB_PAD_NEW
    and #$6C
    beq :+
    lda #0
    sta NB_GUIDE_ARMED
    rts
:
    lda ZP_NB_BOARD
    sta NB_ASK_BOARD
    lda ZP_NB_R_HEAD
    sta ZP_NB_R_TAIL
    lda ZP_NB_DIRTY
    ora #$0C
    sta ZP_NB_DIRTY
    lda NB_ASK_BOARD
    cmp #2
    bcs nb_no_record
    lda ZP_NB_MODEL_ON
    beq @authored
    lda ZP_SELFTEST
    cmp #1
    bne nb_no_record
    ldx NB_ASK
    lda nb_ask_lo-1,x
    sta ZP_RT_PROMPT_PTR
    lda nb_ask_hi-1,x
    sta ZP_RT_PROMPT_PTR+1
    lda nb_ask_len-1,x
    sta ZP_RT_PROMPT_LEN
    lda #1
    sta ZP_RT_MAX_GEN
    jsr rt_begin_job
    bcs nb_no_record
    sta ZP_NB_REQ_ID
    lda #2
    sta ZP_NB_LIVE
    lda NB_GUIDE_ARMED
    bne :+
    lda #1
    sta ZP_RT_CANCEL_REQ
:
    rts
@authored:
    lda NB_ASK
    sta NB_PROPOSAL
    jmp nb_read_fact
nb_no_record:
    ldx #4
    jmp nb_print_fact

nb_complete_guide:
    lda #0
    sta ZP_NB_LIVE
    lda ZP_NB_DIRTY
    ora #$08
    sta ZP_NB_DIRTY
    lda ZP_NB_REQ_ID
    jsr rt_get_fragment
    bne :+
    rts
:
    lda ZP_RT_CANCEL_REQ
    beq :+
    rts
:
    lda NB_ASK_BOARD
    cmp ZP_NB_BOARD
    bne nb_guide_discard
    ; The runtime retained the selected action beside its emitted token.
    lda NB_SELECTED
    sta NB_PROPOSAL
    cmp NB_ASK
    bne nb_no_record
nb_read_fact:
    lda NB_ASK_BOARD
    asl a
    clc
    adc NB_ASK
    tax
    dex
nb_print_fact:
    inx
    stx NB_FACT_PENDING
nb_guide_discard:
    rts

nb_when: .word 1,263,415,294,378 ; what time
nb_who:  .word 1,263,415,414,410,293 ; who is (stock model ranks friend over time)
nb_ask_lo: .byte <nb_when,<nb_who
nb_ask_hi: .byte >nb_when,>nb_who
nb_ask_len: .byte 5,6
nb_fact_lo: .byte <nb_mill_when,<nb_mill_who,<nb_pier_when,<nb_pier_who,<nb_unknown
nb_fact_hi: .byte >nb_mill_when,>nb_mill_who,>nb_pier_when,>nb_pier_who,>nb_unknown
nb_mill_who:  .byte "M2: ADA TENDS THE MILL.",0
nb_pier_when: .byte "P1: NETS DRY BY NOON.",0
nb_pier_who:  .byte "P2: JO MENDS THE NETS.",0
nb_unknown:   .byte "NO MATCH IN THIS GUIDE.",0

; Copy PRG_TOK_BUF (length in A) into NB_RING without clobbering loop counter!
nb_emit_prg_tok:
    sta ZP_T0
    ldy #0
@lp:
    lda PRG_TOK_BUF,y
    jsr nb_ring_push
    iny
    cpy ZP_T0
    bne @lp
    rts

nb_ring_push:
    ldx ZP_NB_R_HEAD
    sta NB_RING,x
    inx
    txa
    and #$3F
    cmp ZP_NB_R_TAIL
    beq @full
    sta ZP_NB_R_HEAD
@full:
    rts

; =============================================================================
; NMI Handler: Strict VBlank budget (<= 1,400 cyc), zero mapper writes!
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
    ; Read Controller 1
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
    tax                             ; current buttons in X
    ; rising edges = current & ~old
    txa
    eor #$FF
    ora ZP_NB_PAD_OLD
    eor #$FF
    stx ZP_NB_PAD_OLD
    pha
    ; If B ($40) pressed while live job active, signal safe cancel immediately!
    ldx NB_GUIDE_ARMED
    beq :+
    and #$6C
    beq @not_b_cancel
    ldx #0
    stx NB_GUIDE_ARMED
    stx NB_FACT_PENDING
    jmp @revoke_live
:
    and #$40
    beq @not_b_cancel
@revoke_live:
    lda ZP_NB_LIVE
    beq @not_b_cancel
    lda #1
    sta ZP_RT_CANCEL_REQ
@not_b_cancel:
    pla
    ; While a reply is generating, keep only the setting toggles (SELECT) and
    ; B. Action presses would otherwise all fire when the reply finishes.
    ; A press that withdrew the request (B, or a board move during a guide
    ; lookup) keeps its effect.
    ldy ZP_NB_LIVE
    beq @not_b_cancel_merge
    ldy ZP_RT_CANCEL_REQ
    bne @not_b_cancel_merge
    and #$60
@not_b_cancel_merge:
    ora ZP_NB_PAD_NEW
    sta ZP_NB_PAD_NEW

    ; Priority 1: Palette load
    lda ZP_NB_DIRTY
    and #$02
    beq @chk_clr
    lda ZP_NB_DIRTY
    and #$FD
    sta ZP_NB_DIRTY
    bit PPUSTATUS
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #0
    lda ZP_NB_PAL
    beq @pal_g
@pal_a:
    lda nb_pal_amber,x
    sta PPUDATA
    inx
    cpx #16
    bne @pal_a
    ldy #$37
    bne @sprite_pal
@pal_g:
    lda nb_pal_green,x
    sta PPUDATA
    inx
    cpx #16
    bne @pal_g
    ldy #$3A
@sprite_pal:
    bit PPUSTATUS
    lda #$3F
    sta PPUADDR
    lda #$13
    sta PPUADDR
    sty PPUDATA
    jmp @nmi_done

    ; Priority 2: Clear 4-row rumor box (rows 15..18, cols 3..28)
@chk_clr:
    lda ZP_NB_DIRTY
    and #$04
    beq @chk_ui
    lda ZP_NB_DIRTY
    and #$FB
    sta ZP_NB_DIRTY
    lda #0
    sta ZP_NB_COL
    sta ZP_NB_ROW
    ldy #0
@clr_row:
    bit PPUSTATUS
    lda nb_box_hi,y
    sta PPUADDR
    lda nb_box_lo,y
    sta PPUADDR
    lda #$20
    ldx #26
@clr_c:
    sta PPUDATA
    dex
    bne @clr_c
    iny
    cpy #4
    bne @clr_row
    jmp @nmi_done

    ; Priority 3a: Title + Board 0 (<= 1,400 cyc)
@chk_ui:
    ; Commit a validated passage only after this frame's pad revocations.
    ldx NB_FACT_PENDING
    beq @normal_ui
    lda #0
    sta NB_FACT_PENDING
    lda NB_GUIDE_ARMED
    beq @normal_ui
    lda #0
    sta NB_GUIDE_ARMED
    dex
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$E3
    sta PPUADDR
    lda nb_fact_lo,x
    sta ZP_NB_PTR
    lda nb_fact_hi,x
    sta ZP_NB_PTR+1
    jsr nmi_puts
    jmp @nmi_done
@normal_ui:
    lda ZP_NB_DIRTY
    and #$01
    bne :+
    jmp @chk_ui_mid
:
    lda ZP_NB_DIRTY
    and #$FE
    sta ZP_NB_DIRTY

    ; Row 3: Title
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$62
    sta PPUADDR
    lda #<str_nb_title
    sta ZP_NB_PTR
    lda #>str_nb_title
    sta ZP_NB_PTR+1
    jsr nmi_puts

    ldx #0
    jsr nmi_draw_board_row
    jmp @nmi_done

    ; Priority 3b: Boards 1 & 2 (<= 1,400 cyc)
@chk_ui_mid:
    lda ZP_NB_DIRTY
    and #$10
    bne :+
    jmp @chk_ui_bot
:
    lda ZP_NB_DIRTY
    and #$EF
    sta ZP_NB_DIRTY
    ldx #1
    jsr nmi_draw_board_row
    ldx #2
    jsr nmi_draw_board_row
    jmp @nmi_done

    ; Priority 3b: Bottom UI (status + controls, <= 1,000 cyc)
@chk_ui_bot:
    lda ZP_NB_DIRTY
    and #$08
    bne :+
    jmp @drain_ring
:
    lda ZP_NB_DIRTY
    and #$F7
    sta ZP_NB_DIRTY

    ; Row 13: Mode & status
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    lda ZP_NB_MODEL_ON
    beq @st_off
    lda ZP_NB_LIVE
    bne @st_busy
    lda #<str_nb_m_on
    sta ZP_NB_PTR
    lda #>str_nb_m_on
    sta ZP_NB_PTR+1
    jmp @st_put
@st_busy:
    lda #<str_nb_m_busy
    sta ZP_NB_PTR
    lda #>str_nb_m_busy
    sta ZP_NB_PTR+1
    jmp @st_put
@st_off:
    lda #<str_nb_m_off
    sta ZP_NB_PTR
    lda #>str_nb_m_off
    sta ZP_NB_PTR+1
@st_put:
    jsr nmi_puts

    ; Row 22: Controls
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$C2
    sta PPUADDR
    lda #<str_nb_ctrl
    sta ZP_NB_PTR
    lda #>str_nb_ctrl
    sta ZP_NB_PTR+1
    jsr nmi_puts
    jmp @nmi_done

    ; Priority 4: Drain up to 4 characters per frame from NB_RING into rumor box
@drain_ring:
    ldx #4
@dr_lp:
    lda ZP_NB_R_TAIL
    cmp ZP_NB_R_HEAD
    beq @tide
    tay
    lda NB_RING,y
    pha
    iny
    tya
    and #$3F
    sta ZP_NB_R_TAIL
    pla
    cmp #$20
    bcc @dr_next
    cmp #$7F
    bcs @dr_next
    ; Compute PPU address: box_row[ZP_NB_ROW] + ZP_NB_COL
    ldy ZP_NB_ROW
    cpy #4
    bcs @dr_next
    pha
    bit PPUSTATUS
    lda nb_box_lo,y
    clc
    adc ZP_NB_COL
    pha
    lda nb_box_hi,y
    adc #0
    sta PPUADDR
    pla
    sta PPUADDR
    pla
    sta PPUDATA
    inc ZP_NB_COL
    lda ZP_NB_COL
    cmp #26
    bcc @dr_next
    lda #0
    sta ZP_NB_COL
    inc ZP_NB_ROW
@dr_next:
    dex
    bne @dr_lp

    jmp @nmi_done
@tide:
    inc NB_TIDE_CLOCK
    lda NB_TIDE_CLOCK
    and #$1F
    bne @nmi_done
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$53
    sta PPUADDR
    lda NB_TIDE_CLOCK
    and #$20
    beq :+
    lda #$0B
    bne @wave
:
    lda #$0A
@wave:
    sta PPUDATA
    ; Gull crosses the harbor while the buoy rises and falls with the tide.
    lda #3
    sta OAMADDR
    lda NB_TIDE_CLOCK
    lsr a
    lsr a
    clc
    adc #112
    sta OAMDATA
    lda NB_TIDE_CLOCK
    and #$20
    beq :+
    lda #1
:
    clc
    adc #198
    sta OAMDATA
    lda #0
    sta OAMADDR
@nmi_done:
    bit PPUSTATUS
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$88
    sta PPUCTRL
    pla
    tay
    pla
    tax
    pla
    rti

irq_handler:
    rti

nmi_draw_board_row:
    bit PPUSTATUS
    lda nb_b_hi,x
    sta PPUADDR
    lda nb_b_lo,x
    sta PPUADDR
    lda #$20
    cpx ZP_NB_BOARD
    bne :+
    lda #'>'
:
    sta PPUDATA
    lda #$20
    sta PPUDATA
    lda nb_bname_lo,x
    sta ZP_NB_PTR
    lda nb_bname_hi,x
    sta ZP_NB_PTR+1
    jmp nmi_puts

nmi_puts:
    ldy #0
@lp:
    lda (ZP_NB_PTR),y
    beq @dn
    sta PPUDATA
    iny
    bne @lp
@dn:
    rts

; =============================================================================
; BEGIN EDITABLE SCENE & AUTHORED FALLBACK DATA (#23 - START HERE!)
; =============================================================================
; New NES developer on-ramp: edit any board name, authored fallback, or 2-token
; prompt below without touching any 6502 kernel or mapper bank offset!
; Title-safe width ruler (<= 26 chars inside notice box, <= 28 chars header):
;                    "1234567890123456789012345678"
str_nb_title:  .byte $FE," VILLAGE NOTICE BOARD     ", 0
str_b0:        .byte "MILL SQUARE  (BOARD 1)  ", 0
str_b1:        .byte "HARBOR PIER  (BOARD 2)  ", 0
str_b2:        .byte "PINE TRAIL   (BOARD 3)  ", 0
nb_mill_when:  .byte "M1: "
str_fb0:       .byte "MILL OPENS AT DAWN.", 0
str_fb1:       .byte "TIDE HIGH. NETS DRY BY NOON.", 0
str_fb2:       .byte "SOUTH BRIDGE REPAIRED TODAY.", 0
; 2-token prompts (BOS=1 + tok512 ID; budget = 2 prompt + 4 gen = 6/84 slots)
nb_p0:         .word 1, 385         ; BOS + " One"  -> " day, a little"
nb_p1:         .word 1, 326         ; BOS + " Tim"  -> " and Lily were"
nb_p2:         .word 1, 403         ; BOS + " Once" -> " upon a time,"
str_pfx0:      .byte "One", 0
str_pfx1:      .byte "Tim", 0
str_pfx2:      .byte "Once", 0
; =============================================================================
; END EDITABLE SCENE DATA
; =============================================================================

nb_sprites:
    .byte $00,$00,$81,$42,$3C,$18,$00,$00,$00,$00,$81,$42,$3C,$18,$00,$00
    .byte $10,$38,$10,$10,$38,$7C,$38,$00,$10,$38,$10,$10,$38,$7C,$38,$00
nb_harbor_oam: .byte 188,0,0,112,198,1,0,170

nb_shore:
    .byte $20,$20,$20,$DF,$20,$20,$20,$DD,$20,$20,$20,$20,$D9,$20,$20,$20,$20,$C4,$C5,$20,$20,$20,$20,$20,$D3,$D4,$D5,$20,$20,$20,$20,$20
    .byte $20,$20,$D3,$D4,$D5,$20,$20,$DE,$20,$20,$20,$20,$DA,$20,$20,$20,$20,$C6,$C7,$20,$20,$20,$20,$20,$D6,$D7,$D8,$20,$20,$20,$20,$20
    .byte $20,$20,$D6,$D7,$D8,$DB,$DB,$DB,$DC,$DC,$DC,$DC,$DC,$C8,$0B,$0A,$0B,$0A,$0B,$0A,$0B,$0A,$DC,$DC,$DB,$DB,$DB,$20,$20,$20,$20,$20

; Two-bit palette selections for the 16x16 background quadrants.
scene_attributes:
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $55,$55,$55,$55,$55,$55,$55,$55
    .byte $AA,$AA,$AA,$AA,$AA,$AA,$AA,$AA
    .byte $AA,$AA,$AA,$AA,$AA,$AA,$AA,$AA
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $FF,$FF,$FF,$FF,$FF,$FF,$FF,$FF
    .byte $00,$00,$00,$00,$00,$00,$00,$00
nb_pal_green:
    .byte $0F,$18,$27,$37
    .byte $0F,$0A,$29,$3A
    .byte $0F,$07,$17,$38
    .byte $0F,$0C,$21,$30
nb_pal_amber:
    .byte $0F,$17,$28,$38
    .byte $0F,$08,$27,$37
    .byte $0F,$06,$16,$36
    .byte $0F,$04,$24,$34

nb_b_hi:      .byte $20, $21, $21
nb_b_lo:      .byte $C2, $02, $42
nb_box_hi:    .byte $21, $22, $22, $22
nb_box_lo:    .byte $E3, $03, $23, $43

nb_bname_lo:  .byte <str_b0, <str_b1, <str_b2
nb_bname_hi:  .byte >str_b0, >str_b1, >str_b2

nb_prompt_lo: .byte <nb_p0, <nb_p1, <nb_p2
nb_prompt_hi: .byte >nb_p0, >nb_p1, >nb_p2

nb_pfx_lo:    .byte <str_pfx0, <str_pfx1, <str_pfx2
nb_pfx_hi:    .byte >str_pfx0, >str_pfx1, >str_pfx2

nb_fallback_lo: .byte <str_fb0, <str_fb1, <str_fb2
nb_fallback_hi: .byte >str_fb0, >str_fb1, >str_fb2

nb_box_top:    .byte $E0,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E2, 0
nb_box_bot:    .byte $E5,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E7, 0

str_nb_m_on:   .byte "POSTS: LIVE TOWN CRIER      ", 0
str_nb_m_busy: .byte "CRIER: WRITING...   (B:STOP)", 0
str_nb_m_off:  .byte "POSTS: ARCHIVE BOARD        ", 0
str_nb_ctrl:   .byte "A:POST L:WHO R:WHEN SEL:MODE", 0

; =============================================================================
; Include Reusable 6502 Transformer Runtime Bundle (One-Line Integration!)
; =============================================================================
.include "src/runtime/tokens4nes_rt_bundle.inc"

.include "examples/notice_board/guide_choice.inc"
.include "examples/notice_board/action_head.inc"
