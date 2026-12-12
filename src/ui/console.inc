; =============================================================================
; Tokens4NES Dual-View 60 Hz Phosphor CRT Console & Controller UI (6502 Assembly)
; =============================================================================
; Strict period-hardware look (PRINCIPLES.md):
;   - Phosphor Green ($0F black, $1A/$2A/$3A greens) OR
;   - Warm Amber     ($0F black, $17/$27/$37 ambers)
;   - Live-switchable with B button, persisted to battery-backed PRG-RAM.
;
; Zero-Flicker Hardware Dual Views (Horizontal Mirroring: NT0=$2000, NT2=$2800):
;   - View 0 (PPUCTRL $80 -> $2000): Story Terminal
;       Header, scrolling word-wrapped story viewport, live 60 Hz progress bar,
;       footer telemetry (TOK / SAT / CRC-16).
;   - View 1 (PPUCTRL $82 -> $2800): Live Model Inspector (SELECT toggles!)
;       Top-4 candidate token IDs & hex logits with live bar indicators,
;       KV cache position & PRG-RAM bank readout, residual/other saturation
;       counters, decoding mode (GRD/K04), rep penalty, LFSR seed, APU audio
;       toggle, and cold-boot ROM self-test badge.
;
; NMI Safety:
;   - Runs strictly inside the fixed bank ($C000-$FFFF).
;   - NEVER writes to MMC1/MMC5 mapper registers (100% NMI-safe on real MMC1!).
;   - Reads ONLY internal RAM ($0000-$07FF) and PPU/APU/Controller registers.
; =============================================================================

; Curated Receipt Presets (exact tok512 IDs matching tools/tokens4nes-cli/src/ref_model.rs)
preset_count = 5

preset_ptrs_lo:
    .byte <preset_0, <preset_1, <preset_2, <preset_3, <preset_4
preset_ptrs_hi:
    .byte >preset_0, >preset_1, >preset_2, >preset_3, >preset_4

; Preset 0: BOS only ([1])
preset_0:
    .byte 1
    .word 1
; Preset 1: "Once upon a time" ([1, 403, 407, 261, 378])
preset_1:
    .byte 5
    .word 1, 403, 407, 261, 378
; Preset 2: "One day, a little" ([1, 385, 328, 432, 261, 376])
preset_2:
    .byte 6
    .word 1, 385, 328, 432, 261, 376
; Preset 3: "Lily had a" ([1, 317, 381, 261])
preset_3:
    .byte 4
    .word 1, 317, 381, 261
; Preset 4: "Tim went to the" ([1, 326, 263, 377, 267, 265])
preset_4:
    .byte 6
    .word 1, 326, 263, 377, 267, 265

; Phosphor palettes (16 bytes BG + 4 bytes Sprite 0)
pal_green:
    .byte $0F, $1A, $2A, $3A        ; BG0: dark/mid/bright phosphor green
    .byte $0F, $0A, $1A, $2A        ; BG1: dim green borders
    .byte $0F, $1A, $2A, $3A
    .byte $0F, $1A, $2A, $3A
    .byte $0F, $1A, $2A, $3A        ; SP0: phosphor green cursor

pal_amber:
    .byte $0F, $17, $27, $37        ; BG0: dark/mid/bright warm amber
    .byte $0F, $07, $17, $27        ; BG1: dim amber borders
    .byte $0F, $17, $27, $37
    .byte $0F, $17, $27, $37
    .byte $0F, $17, $27, $37        ; SP0: warm amber cursor

hex_digits:
    .byte "0123456789ABCDEF"

str_header_sx:
    .byte "SX L:CARDS R:EDIT SEL:INSP  "
str_header_m5:
    .byte "M5 L:CARDS R:EDIT SEL:INSP  "
str_footer_lbl:
    .byte "TOK:00/54 SAT:0000 CRC:FFFF "
str_insp_hdr:
    .byte "MODEL INSPECTOR [SEL:TERM]  "
str_insp_sec1:
    .byte "TOP-4 CANDIDATE LOGITS (Q9) "
str_insp_row_tpl:
    .byte "#- ID:----  LOG:----        "
str_insp_kv:
    .byte "KV POS:00/54  PRG-RAM:32K   "
str_insp_sat:
    .byte "RES SAT:0000  OTH SAT:0000  "
str_insp_cfg:
    .byte "MODE:GRD PEN:- SFX:0 PRE:0  "
str_insp_seed:
    .byte "LFSR SEED:0000  CRC:FFFF    "
str_insp_self_ok:
    .byte "ROM CRC SELF-TEST: PASS     "
str_insp_self_bd:
    .byte "ROM CRC SELF-TEST: FAIL     "
str_insp_hint:
    .byte "B:PAL A:K DN:-/R/D UP:SFX   "

; -----------------------------------------------------------------------------
; ppu_wait_vblank: Spin on PPUSTATUS bit 7 (cold boot only)
; -----------------------------------------------------------------------------
ppu_wait_vblank:
    bit PPUSTATUS
@lp:
    bit PPUSTATUS
    bpl @lp
    rts

; Helper: write 28-byte string from ZP_PLO to PPUADDR (hi=A, lo=X)
ppu_write_str28:
    bit PPUSTATUS
    sta PPUADDR
    stx PPUADDR
    ldy #0
@lp:
    lda (ZP_PLO),y
    sta PPUDATA
    iny
    cpy #28
    bne @lp
    rts

; Helper: draw 30-char '-' rule at PPUADDR (hi=A, lo=X)
ppu_draw_rule30:
    bit PPUSTATUS
    sta PPUADDR
    stx PPUADDR
    ldx #30
    lda #'-'
@lp:
    sta PPUDATA
    dex
    bne @lp
    rts

; -----------------------------------------------------------------------------
; ppu_init_console: Initialize BOTH NT0 ($2000 Terminal) & NT2 ($2800 Inspector)
; -----------------------------------------------------------------------------
ppu_init_console:
    lda #$00
    sta PPUCTRL
    sta PPUMASK

    ; Clear OAM ($0200-$02FF) off-screen ($FE)
    ldx #0
    lda #$FE
@clr_oam:
    sta $0200,x
    inx
    bne @clr_oam

    jsr ppu_load_palette

    ; Clear Nametable 0 ($2000-$23FF) with spaces
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldy #4
    ldx #0
    lda #$20
@clr_nt0:
    sta PPUDATA
    inx
    bne @clr_nt0
    dey
    bne @clr_nt0

    ; Clear Nametable 2 ($2800-$2BFF) with spaces (Model Inspector)
    bit PPUSTATUS
    lda #$28
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldy #4
    ldx #0
    lda #$20
@clr_nt2:
    sta PPUDATA
    inx
    bne @clr_nt2
    dey
    bne @clr_nt2

    ; --- Draw Story Terminal Chrome on NT0 ($2000) ---
.ifdef USE_MMC5
    lda #<str_header_m5
    sta ZP_PLO
    lda #>str_header_m5
    sta ZP_PLO+1
.else
    lda #<str_header_sx
    sta ZP_PLO
    lda #>str_header_sx
    sta ZP_PLO+1
.endif
    lda #$20
    ldx #$22
    jsr ppu_write_str28
    lda #$20
    ldx #$41
    jsr ppu_draw_rule30
    lda #$23
    ldx #$21
    jsr ppu_draw_rule30
    lda #<str_footer_lbl
    sta ZP_PLO
    lda #>str_footer_lbl
    sta ZP_PLO+1
    lda #$23
    ldx #$62
    jsr ppu_write_str28

    jsr card_opening

    ; --- Draw Model Inspector Chrome on NT2 ($2800) ---
    lda #<str_insp_hdr
    sta ZP_PLO
    lda #>str_insp_hdr
    sta ZP_PLO+1
    lda #$28
    ldx #$22
    jsr ppu_write_str28
    lda #$28
    ldx #$41
    jsr ppu_draw_rule30

    lda #<str_insp_sec1
    sta ZP_PLO
    lda #>str_insp_sec1
    sta ZP_PLO+1
    lda #$28
    ldx #$82
    jsr ppu_write_str28

    ; Draw 4 candidate template rows at rows 6, 8, 10, 12 ($28C2, $2902, $2942, $2982)
    lda #<str_insp_row_tpl
    sta ZP_PLO
    lda #>str_insp_row_tpl
    sta ZP_PLO+1
    lda #$28
    ldx #$C2
    jsr ppu_write_str28
    lda #$29
    ldx #$02
    jsr ppu_write_str28
    lda #$29
    ldx #$42
    jsr ppu_write_str28
    lda #$29
    ldx #$82
    jsr ppu_write_str28

    lda #$29
    ldx #$C1
    jsr ppu_draw_rule30

    lda #<str_insp_kv
    sta ZP_PLO
    lda #>str_insp_kv
    sta ZP_PLO+1
    lda #$2A
    ldx #$02
    jsr ppu_write_str28

    lda #<str_insp_sat
    sta ZP_PLO
    lda #>str_insp_sat
    sta ZP_PLO+1
    lda #$2A
    ldx #$42
    jsr ppu_write_str28

    lda #<str_insp_cfg
    sta ZP_PLO
    lda #>str_insp_cfg
    sta ZP_PLO+1
    lda #$2A
    ldx #$82
    jsr ppu_write_str28

    lda #<str_insp_seed
    sta ZP_PLO
    lda #>str_insp_seed
    sta ZP_PLO+1
    lda #$2A
    ldx #$C2
    jsr ppu_write_str28

    lda ZP_SELFTEST
    cmp #1
    bne @st_fail
    lda #<str_insp_self_ok
    sta ZP_PLO
    lda #>str_insp_self_ok
    sta ZP_PLO+1
    jmp @draw_st
@st_fail:
    lda #<str_insp_self_bd
    sta ZP_PLO
    lda #>str_insp_self_bd
    sta ZP_PLO+1
@draw_st:
    lda #$2B
    ldx #$02
    jsr ppu_write_str28

    lda #<str_insp_hint
    sta ZP_PLO
    lda #>str_insp_hint
    sta ZP_PLO+1
    lda #$2B
    ldx #$62
    jsr ppu_write_str28

    ; Initialize terminal cursor (col 2, row 4) and ring buffer
    lda #2
    sta ZP_CURSOR_X
    lda #4
    sta ZP_CURSOR_Y
    lda #0
    sta ZP_RING_HEAD
    sta ZP_RING_TAIL
    sta ZP_UI_DIRTY
    sta ZP_SCROLL_Y

    ; Enable rendering + NMI
    bit PPUSTATUS
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$80
    sta PPUCTRL
    lda #$1E
    sta PPUMASK
    rts

ppu_load_palette:
    bit PPUSTATUS
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #0
    lda ZP_PAL_MODE
    bne @amber
@green:
    lda pal_green,x
    sta PPUDATA
    inx
    cpx #20
    bne @green
    rts
@amber:
    lda pal_amber,x
    sta PPUDATA
    inx
    cpx #20
    bne @amber
    rts

; -----------------------------------------------------------------------------
; NMI Handler (60 Hz VBlank, strictly fixed bank, zero mapper writes!)
; -----------------------------------------------------------------------------
nmi_handler:
    pha
    txa
    pha
    tya
    pha

    ; Increment 24-bit frame counter & current-token frame counter
    inc ZP_FRAME_LO
    bne :+
    inc ZP_FRAME_MID
    bne :+
    inc ZP_FRAME_HI
:
    lda ZP_RUNNING
    cmp #1
    bne @no_tok_cnt
    inc ZP_TOK_FRM_L
    bne @no_tok_cnt
    inc ZP_TOK_FRM_H
@no_tok_cnt:
    inc ZP_BLINK

    ; Update cursor sprite in OAM ($0200..$02FF) - hide when in Model Inspector!
    lda ZP_VIEW_MODE
    beq @cur_term
    lda #$FE
    sta $0200
    jmp @do_oam
@cur_term:
    lda ZP_CURSOR_Y
    asl a
    asl a
    asl a
    sec
    sbc #1
    sta $0200
    lda ZP_BLINK
    and #$20
    beq @cur_on
    lda #$20
    jmp @cur_tile
@cur_on:
    lda #$16
@cur_tile:
    sta $0201
    lda #$00
    sta $0202
    lda ZP_CURSOR_X
    asl a
    asl a
    asl a
    sta $0203

@do_oam:
    lda #$00
    sta OAMADDR
    lda #$02
    sta OAMDMA

    ; Live phosphor palette switch (Green <-> Amber) - uses this VBlank slot cleanly
    lda ZP_UI_DIRTY
    and #$01
    beq @no_pal
    lda ZP_UI_DIRTY
    and #$FE
    sta ZP_UI_DIRTY
    jsr ppu_load_palette
    jmp @finish_ppu
@no_pal:
    lda CARD_NAV
    cmp #1
    bne @normal_redraw
    inc CARD_NAV
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$C2
    sta PPUADDR
    ldx #0
@ack_card:
    lda card_opening_notice,x
    sta PPUDATA
    inx
    cpx #28
    bcc @ack_card
    jmp @finish_ppu
@normal_redraw:

    ; Always drain up to 3 characters/frame from RAM_UI_RING into NT0 ($2000)
    ; (180 chars/sec, keeping worst-case NMI well under 2,273-cycle NTSC VBlank!)
    lda #3
    sta ZP_NMI_TMP0
@ring_lp:
    lda ZP_RING_TAIL
    cmp ZP_RING_HEAD
    beq @ring_done
    tax
    lda RAM_UI_RING,x
    sta ZP_NMI_TMP1
    inx
    txa
    and #$3F
    sta ZP_RING_TAIL

    lda ZP_NMI_TMP1
    cmp #$0A
    beq @do_nl
    lda ZP_CURSOR_X
    cmp #30
    bcc @write_ch
@do_nl:
    lda #2
    sta ZP_CURSOR_X
    inc ZP_CURSOR_Y
    lda ZP_CURSOR_Y
    cmp #24
    bcc @chk_nl_ch
    lda #4
    sta ZP_CURSOR_Y
@chk_nl_ch:
    lda ZP_NMI_TMP1
    cmp #$0A
    beq @ring_nx
@write_ch:
    lda ZP_CURSOR_Y
    lsr a
    lsr a
    lsr a
    ora #$20
    sta ZP_NMI_PTR+1
    lda ZP_CURSOR_Y
    asl a
    asl a
    asl a
    asl a
    asl a
    ora ZP_CURSOR_X
    sta ZP_NMI_PTR

    bit PPUSTATUS
    lda ZP_NMI_PTR+1
    sta PPUADDR
    lda ZP_NMI_PTR
    sta PPUADDR
    lda ZP_NMI_TMP1
    sta PPUDATA
    inc ZP_CURSOR_X
@ring_nx:
    dec ZP_NMI_TMP0
    bne @ring_lp
@ring_done:

    ; Branch on active view for live HUD update (keeps VBlank < 1,900 cycles!)
    lda ZP_VIEW_MODE
    beq @upd_terminal
    jmp @upd_inspector

@upd_terminal:
    ; Live 60 Hz Progress Bar on Row 26 ($2342, 24 cells = phases 1..24)
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$42
    sta PPUADDR
    lda #'['
    sta PPUDATA
    ldx #1
@bar_lp:
    cpx ZP_PHASE
    bcc @bar_full
    beq @bar_full
    lda #'.'
    jmp @bar_put
@bar_full:
    lda #'#'
@bar_put:
    sta PPUDATA
    inx
    cpx #25
    bne @bar_lp
    lda #']'
    sta PPUDATA

    ; Live Footer Telemetry on Row 27 ($2366=POS, $2370=SAT, $2379=CRC)
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$66
    sta PPUADDR
    lda ZP_POS
    jsr nmi_put_hex_byte

    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$70
    sta PPUADDR
    lda ZP_SAT_HI
    jsr nmi_put_hex_byte
    lda ZP_SAT_LO
    jsr nmi_put_hex_byte

    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$79
    sta PPUADDR
    lda ZP_CRC_HI
    jsr nmi_put_hex_byte
    lda ZP_CRC_LO
    jsr nmi_put_hex_byte
    jmp @finish_ppu

@upd_inspector:
    ; Alternate Top-4 row update (even frames) and KV/SAT/CFG/CRC (odd frames)
    ; to keep worst-case NMI strictly well below 2,273 NTSC VBlank cycles!
    lda ZP_BLINK
    and #$01
    beq @insp_top4
    jmp @insp_stats

@insp_top4:
    lda ZP_BLINK
    lsr a
    and #$03
    sta ZP_NMI_TMP0                 ; slot s = 0..3
    tax
    lda insp_row_hi,x
    bit PPUSTATUS
    sta PPUADDR
    lda insp_row_lo,x
    sta PPUADDR

    ; "#<1..4> ID:<XXXX>  LOG:<XXXX>"
    lda #'#'
    sta PPUDATA
    lda ZP_NMI_TMP0
    clc
    adc #'1'
    sta PPUDATA
    lda #' '
    sta PPUDATA
    lda #'I'
    sta PPUDATA
    lda #'D'
    sta PPUDATA
    lda #':'
    sta PPUDATA
    lda ZP_NMI_TMP0
    asl a
    sta ZP_NMI_PTR                  ; preserve slot*2 across nmi_put_hex_byte (clobbers X!)
    tax
    lda RAM_TOP4_ID+1,x
    jsr nmi_put_hex_byte
    ldx ZP_NMI_PTR
    lda RAM_TOP4_ID+0,x
    jsr nmi_put_hex_byte
    lda #' '
    sta PPUDATA
    sta PPUDATA
    lda #'L'
    sta PPUDATA
    lda #'O'
    sta PPUDATA
    lda #'G'
    sta PPUDATA
    lda #':'
    sta PPUDATA
    ldx ZP_NMI_PTR
    lda RAM_TOP4_VAL+1,x
    jsr nmi_put_hex_byte
    ldx ZP_NMI_PTR
    lda RAM_TOP4_VAL+0,x
    jsr nmi_put_hex_byte
    jmp @finish_ppu

@insp_stats:
    ; Update KV POS ($2A09), SAT ($2A4A / $2A58), CFG ($2A87/$2A8F/$2A95/$2A9B), CRC ($2AD6)
    bit PPUSTATUS
    lda #$2A
    sta PPUADDR
    lda #$09
    sta PPUADDR
    lda ZP_POS
    jsr nmi_put_hex_byte

    bit PPUSTATUS
    lda #$2A
    sta PPUADDR
    lda #$4A
    sta PPUADDR
    lda ZP_SAT_HI
    jsr nmi_put_hex_byte
    lda ZP_SAT_LO
    jsr nmi_put_hex_byte

    bit PPUSTATUS
    lda #$2A
    sta PPUADDR
    lda #$58
    sta PPUADDR
    lda ZP_OSAT_HI
    jsr nmi_put_hex_byte
    lda ZP_OSAT_LO
    jsr nmi_put_hex_byte

    bit PPUSTATUS
    lda #$2A
    sta PPUADDR
    lda #$87
    sta PPUADDR
    lda ZP_TOP_K
    cmp #2
    bcs @show_k04
    lda #'G'
    sta PPUDATA
    lda #'R'
    sta PPUDATA
    lda #'D'
    sta PPUDATA
    jmp @show_flags
@show_k04:
    lda #'K'
    sta PPUDATA
    lda #'0'
    sta PPUDATA
    lda #'4'
    sta PPUDATA
@show_flags:
    bit PPUSTATUS
    lda #$2A
    sta PPUADDR
    lda #$8F
    sta PPUADDR
    ldx ZP_REP_PEN
    lda penalty_glyph,x
    sta PPUDATA

    bit PPUSTATUS
    lda #$2A
    sta PPUADDR
    lda #$95
    sta PPUADDR
    lda ZP_AUDIO_EN
    clc
    adc #'0'
    sta PPUDATA

    bit PPUSTATUS
    lda #$2A
    sta PPUADDR
    lda #$9B
    sta PPUADDR
    lda ZP_PRESET_ID
    clc
    adc #'0'
    sta PPUDATA

    bit PPUSTATUS
    lda #$2A
    sta PPUADDR
    lda #$CC
    sta PPUADDR
    lda ZP_LFSR_HI
    jsr nmi_put_hex_byte
    lda ZP_LFSR_LO
    jsr nmi_put_hex_byte

    bit PPUSTATUS
    lda #$2A
    sta PPUADDR
    lda #$D6
    sta PPUADDR
    lda ZP_CRC_HI
    jsr nmi_put_hex_byte
    lda ZP_CRC_LO
    jsr nmi_put_hex_byte

@finish_ppu:
    ; Hardware zero-flicker nametable switch: $80 = NT0 ($2000), $82 = NT2 ($2800)
    bit PPUSTATUS
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda ZP_VIEW_MODE
    beq @ctrl_nt0
    lda #$82
    jmp @set_ctrl
@ctrl_nt0:
    lda #$80
@set_ctrl:
    sta PPUCTRL

    ; Service optional 2A03 APU audio cues
    jsr apu_service_nmi

    ; Poll NES Controller 1 ($4016)
    jsr nmi_read_controller

    lda ZP_PAD_NEW
    and #BTN_LEFT
    beq :+
    lda #1
    sta CARD_NAV
    bne @edit
:
    ; RIGHT opens the pad editor. B returns an active custom turn to its draft.
    lda ZP_PAD_NEW
    and #BTN_RIGHT
    bne @edit
    lda STOCK_CUSTOM
    beq @palette_input
    lda ZP_VIEW_MODE                ; in the inspector B is the palette key
    bne @palette_input
    lda ZP_PAD_NEW
    and #BTN_B
    beq @palette_input
@edit:
    lda ZP_RT_CANCEL_REQ
    bmi @defer_cancel               ; main is committing a token (fixed_body.inc)
    lda #1
    sta ZP_RT_CANCEL_REQ
    jmp @pad_done
@defer_cancel:
    lda #$81                        ; applied by main right after the commit
    sta ZP_RT_CANCEL_REQ
    jmp @pad_done
@palette_input:
    ; B = live Phosphor Green <-> Warm Amber palette toggle
    lda ZP_PAD_NEW
    and #BTN_B
    beq @no_b
    lda ZP_PAL_MODE
    eor #1
    sta ZP_PAL_MODE
    lda ZP_UI_DIRTY
    ora #$01
    sta ZP_UI_DIRTY
@no_b:
    ; SELECT = zero-flicker Story Terminal <-> Model Inspector toggle
    lda ZP_PAD_NEW
    and #BTN_SELECT
    beq @no_sel
    lda ZP_VIEW_MODE
    eor #1
    sta ZP_VIEW_MODE
@no_sel:
    ; A = toggle Greedy (GRD) <-> Top-4 LFSR sampling (K04)
    lda ZP_PAD_NEW
    and #BTN_A
    beq @no_a
    lda ZP_TOP_K
    cmp #1
    beq @set_k4
    lda #1
    jmp @st_k
@set_k4:
    lda #4
@st_k:
    sta ZP_TOP_K
@no_a:
    ; DOWN = toggle repetition penalty (0/1)
    lda ZP_PAD_NEW
    and #BTN_DOWN
    beq @no_dn
    ldx ZP_REP_PEN
    inx
    cpx #3
    bcc :+
    ldx #0
:
    stx ZP_REP_PEN
@no_dn:
    ; UP = toggle optional 2A03 APU telemetry audio
    lda ZP_PAD_NEW
    and #BTN_UP
    beq @no_up
    lda ZP_AUDIO_EN
    eor #1
    sta ZP_AUDIO_EN
@no_up:
@pad_done:

    pla
    tay
    pla
    tax
    pla
    rti

insp_row_hi:
    .byte $28, $29, $29, $29
insp_row_lo:
    .byte $C2, $02, $42, $82

nmi_put_hex_byte:
    sta ZP_NMI_TMP1
    lsr a
    lsr a
    lsr a
    lsr a
    tax
    lda hex_digits,x
    sta PPUDATA
    lda ZP_NMI_TMP1
    and #$0F
    tax
    lda hex_digits,x
    sta PPUDATA
    rts

nmi_read_controller:
    lda ZP_PAD_CUR
    sta ZP_PAD_PREV
    lda #1
    sta JOY1
    lda #0
    sta JOY1
    ldx #8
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
    rts

penalty_glyph: .byte "-", "R", "D"
