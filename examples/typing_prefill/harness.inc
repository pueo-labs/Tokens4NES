; =============================================================================
; Typing-Time Prefill & Progressive Letter Reveal Benchmark Cartridge (#146)
; =============================================================================
; Dual-mapper (SXROM MMC1B & EWROM MMC5) generating cartridge running real
; unmodified stories260K (src/model/forward.inc) + Bank 22 tok512 pad_encode
; + optional Bank 23 #106 warm fixed-scene prefix + src/runtime/typing_prefill.inc.
;
; Controller (100% real NES pad $4016):
;   D-pad  : move 4x8 on-screen keyboard cursor (1-frame response in NMI!)
;   A      : append selected key (or '<' backspace) to live draft (1-frame echo!)
;   START  : explicit Send (commits draft; hits incremental/speculative KV if exact)
;   B      : cancel active generation/speculation & flush reveal ring immediately
;   SELECT : switch scene (0..3), flush reveal ring, invalidate cross-scene cache
; =============================================================================

.include "tables/table_defs.inc"
.include "src/zp_defs.inc"
.include "src/nes_hw.inc"

; Consumer-owned ZP ($B0-$BF)
PAD_PAIR          = $B0
PAD_RESULT_LO     = $B1
PAD_RESULT_HI     = $B2
PAD_RANK_LO       = $B3
PAD_RANK_HI       = $B4
PAD_LENGTH        = $B5
TP_NMI_DIRTY      = $B6  ; bit0=hdr, bit1=draft, bit2=cursor, bit3=clr_reply
TP_MAX_GEN_CFG    = $B7
TP_TURN_SEED_LO   = $B8
TP_TURN_SEED_HI   = $B9
TP_TOP_K_CFG      = $BA
TP_NMI_CH         = $BB
TP_NMI_IDX        = $BC
TP_NMI_OLD        = $BD
TP_CFG_LOADED     = $BE
TP_HEARTBEAT      = $BF

PAD_COUNT         = PRG_PROMPT
PAD_IDS           = PRG_PROMPT + 1
PAD_BYTES         = PRG_TOK_BUF

.include "src/kernels/pad_encoder.inc"
.include "src/runtime/typing_prefill.inc"

; -----------------------------------------------------------------------------
; Reset Entry Point
; -----------------------------------------------------------------------------
reset_handler:
    sei
    cld
    ldx #$40
    stx APU_FRAME
    ldx #$FF
    txs
    inx
    stx PPUCTRL
    stx PPUMASK
    stx $4010

    bit PPUSTATUS
@v1: bit PPUSTATUS
    bpl @v1

    ; Zero internal RAM ($0000-$00FF and $0200-$07FF)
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

    lda #$FF
    sta ZP_PAD_PREV

@v2: bit PPUSTATUS
    bpl @v2

    jsr rt_init
    jsr tp_init

    ; Default turn config (overridable via validated "TP14" SRAM config block)
    lda #4
    sta TP_MAX_GEN_CFG
    lda #1
    sta TP_TOP_K_CFG
    sta ZP_TOP_K
    lda #16
    sta ZP_INV_TEMP
    lda #0
    sta ZP_REP_PEN
    lda #$E1
    sta TP_TURN_SEED_LO
    sta ZP_LFSR_LO
    lda #$AC
    sta TP_TURN_SEED_HI
    sta ZP_LFSR_HI

    jsr tp_load_sram_cfg

.ifndef USE_MMC5
    ; Upload 4 KiB ASCII font from PRG-ROM Bank 21 -> CHR-RAM $0000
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
.endif

    ; Load clean phosphor palette
    bit PPUSTATUS
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #0
@pal:
    lda tp_palette,x
    sta PPUDATA
    inx
    cpx #16
    bne @pal

    ; Clear Nametable 0 ($2000-$23FF)
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #4
    ldy #0
    lda #' '
@clr_nt:
    sta PPUDATA
    iny
    bne @clr_nt
    dex
    bne @clr_nt

    ; Clear attributes ($23C0-$23FF)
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

    ; Draw static title and 4x8 on-screen keyboard grid
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$22
    sta PPUADDR
    ldx #0
@hdr:
    lda str_tp_title,x
    beq @keys
    sta PPUDATA
    inx
    bne @hdr

@keys:
    ldx #0
@krow:
    ldy tp_key_rows,x
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    sty PPUADDR
    ldy #8
@kcol:
    lda #' '
    sta PPUDATA
    lda tp_keys,x
    sta PPUDATA
    inx
    dey
    bne @kcol
    cpx #32
    bcc @krow

    ; Initial cursor marker '>' at key 0
    lda #0
    sta ZP_KB_X
    sta ZP_KB_Y
    sta TP_KB_OLD
    lda #$07                        ; hdr + draft + cursor dirty
    sta TP_NMI_DIRTY

    ; Wait for vblank and enable NMI + BG rendering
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

; -----------------------------------------------------------------------------
; Main Loop
; -----------------------------------------------------------------------------
tp_main:
    lda TP_SUBMIT_REQ
    beq @chk_ed
    ; Apply clean turn config before commit
    lda TP_TOP_K_CFG
    sta ZP_TOP_K
    lda TP_TURN_SEED_LO
    sta ZP_LFSR_LO
    lda TP_TURN_SEED_HI
    sta ZP_LFSR_HI
    jsr tp_commit_submit
    jmp tp_main

@chk_ed:
    lda TP_IN_EDITOR
    beq @post_done
    jsr tp_bg_prefill_step
    jmp tp_main

@post_done:
    ; After reply completes, B or SELECT returns to editor cleanly
    lda TP_CANCEL_FLAG
    beq @chk_sc_done
    lda #0
    sta TP_CANCEL_FLAG
    sta ZP_RT_CANCEL_REQ
    sta TP_REVEAL_HEAD
    sta TP_REVEAL_TAIL
    lda #1
    sta TP_IN_EDITOR
    lda #TP_ST_EDITING
    sta TP_STATE
    jmp tp_main
@chk_sc_done:
    lda TP_SCENE_CHANGED
    beq tp_main
    lda #0
    sta TP_SCENE_CHANGED
    sta ZP_RT_CANCEL_REQ
    sta TP_REVEAL_HEAD
    sta TP_REVEAL_TAIL
    jsr tp_invalidate_all
    lda #1
    sta TP_IN_EDITOR
    lda #TP_ST_EDITING
    sta TP_STATE
    jmp tp_main

; -----------------------------------------------------------------------------
; tp_load_sram_cfg:
; Optional validated "TP14" config header at PRG_SAVE_HDR ($6F80, 13 bytes):
;   +0..3 : "TP14"
;   +4    : TP_MODE
;   +5    : TP_REVEAL_CADENCE (1..8)
;   +6    : TP_IDLE_THRESH (1..255)
;   +7    : TP_TOP_K_CFG (1 or 4)
;   +8..9 : TP_TURN_SEED_LO/HI (16-bit LE)
;   +10   : TP_MAX_GEN_CFG (1..8)
;   +11..12: CRC-16/CCITT-FALSE over bytes 0..10
; -----------------------------------------------------------------------------
tp_load_sram_cfg:
    lda #0
    jsr mapper_set_ram_bank
    lda PRG_SAVE_HDR+0
    cmp #'T'
    bne @def
    lda PRG_SAVE_HDR+1
    cmp #'P'
    bne @def
    lda PRG_SAVE_HDR+2
    cmp #'1'
    bne @def
    lda PRG_SAVE_HDR+3
    cmp #'4'
    bne @def
    jsr crc16_init
    ldy #0
@cl:
    lda PRG_SAVE_HDR,y
    jsr crc16_update_byte
    iny
    cpy #11
    bne @cl
    lda ZP_CRC_LO
    cmp PRG_SAVE_HDR+11
    bne @def
    lda ZP_CRC_HI
    cmp PRG_SAVE_HDR+12
    bne @def

    lda PRG_SAVE_HDR+4
    and #$0F
    sta TP_MODE
    lda PRG_SAVE_HDR+5
    beq :+
    sta TP_REVEAL_CADENCE
:
    lda PRG_SAVE_HDR+6
    beq :+
    sta TP_IDLE_THRESH
:
    lda PRG_SAVE_HDR+7
    beq :+
    sta TP_TOP_K_CFG
    sta ZP_TOP_K
:
    lda PRG_SAVE_HDR+8
    sta TP_TURN_SEED_LO
    sta ZP_LFSR_LO
    lda PRG_SAVE_HDR+9
    sta TP_TURN_SEED_HI
    sta ZP_LFSR_HI
    lda PRG_SAVE_HDR+10
    beq :+
    sta TP_MAX_GEN_CFG
:
    lda #1
    sta TP_CFG_LOADED
    jsr crc16_init
    rts
@def:
    lda #0
    sta TP_CFG_LOADED
    rts

; =============================================================================
; NMI Handler (60 Hz, strictly <= 2,273 NTSC VBlank cycles, ZERO mapper writes)
; =============================================================================
nmi_handler:
    pha
    txa
    pha
    tya
    pha

    ; 1. 24-bit frame counter & animated busy-scene heartbeat
    inc ZP_FRAME_LO
    bne :+
    inc ZP_FRAME_MID
    bne :+
    inc ZP_FRAME_HI
:
    inc TP_HEARTBEAT

    ; 2. Poll Controller 1 ($4016)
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
    sta ZP_PAD_CUR
    eor #$FF
    ora ZP_PAD_PREV
    eor #$FF
    sta ZP_PAD_NEW
    lda ZP_PAD_CUR
    sta ZP_PAD_PREV

    ; 3. Global B (Cancel) and SELECT (Scene Switch) handling (immediate, 1-frame!)
    lda ZP_PAD_NEW
    and #BTN_B
    beq @chk_sel
    lda #1
    sta ZP_RT_CANCEL_REQ
    sta TP_CANCEL_FLAG
    inc TP_REVEAL_EPOCH             ; atomically gates off RAM_UI_RING!
    lda #0
    sta TP_REVEAL_HEAD
    sta TP_REVEAL_TAIL
    sta TP_REVEAL_TIMER
    sta TP_REVEAL_COL
    sta TP_REVEAL_ROW
    sta TP_IDLE_LO
    sta TP_IDLE_HI
    lda ZP_FRAME_LO
    sta TP_CANCEL_START_LO
    lda TP_NMI_DIRTY
    ora #$09                        ; clear reply box + refresh header
    sta TP_NMI_DIRTY
    jmp @ppu_work

@chk_sel:
    lda ZP_PAD_NEW
    and #BTN_SELECT
    beq @chk_editor
    inc TP_SCENE_ID
    lda TP_SCENE_ID
    and #$03
    sta TP_SCENE_ID
    lda #1
    sta ZP_RT_CANCEL_REQ
    sta TP_SCENE_CHANGED
    inc TP_REVEAL_EPOCH             ; atomically gates off RAM_UI_RING!
    lda #0
    sta TP_REVEAL_HEAD
    sta TP_REVEAL_TAIL
    sta TP_REVEAL_TIMER
    sta TP_REVEAL_COL
    sta TP_REVEAL_ROW
    sta TP_IDLE_LO
    sta TP_IDLE_HI
    lda ZP_FRAME_LO
    sta TP_CANCEL_START_LO
    lda TP_NMI_DIRTY
    ora #$09                        ; clear reply box + refresh header
    sta TP_NMI_DIRTY
    jmp @ppu_work

@chk_editor:
    lda TP_IN_EDITOR
    bne :+
    jmp @ppu_work
:
    ; --- Editor active: check START (explicit Send) ---
    lda ZP_PAD_NEW
    and #BTN_START
    beq @ed_move
    lda #1
    sta TP_SUBMIT_REQ
    lda TP_LIVE_REV
    sta TP_SUBMIT_REV
    lda #0
    sta TP_IN_EDITOR
    sta TP_IDLE_LO
    sta TP_IDLE_HI
    ; If speculating on a stale draft rev, cancel immediately; if same rev, let promote!
    lda TP_STATE
    cmp #TP_ST_SPECULATING
    bne @send_clr
    lda TP_LIVE_REV
    cmp TP_SPEC_REV
    beq @send_clr
    lda #1
    sta ZP_RT_CANCEL_REQ
@send_clr:
    lda TP_NMI_DIRTY
    ora #$09                        ; clear reply box + header
    sta TP_NMI_DIRTY
    jmp @ppu_work

@ed_move:
    lda ZP_PAD_NEW
    bne @has_pad
    ; No button press this frame: increment idle counter (clamped at 65535)
    inc TP_IDLE_LO
    bne @idle_done
    lda TP_IDLE_HI
    cmp #$FF
    beq @idle_done
    inc TP_IDLE_HI
@idle_done:
    jmp @ppu_work

@has_pad:
    lda #0
    sta TP_IDLE_LO
    sta TP_IDLE_HI

    ; D-pad movement (1-frame cursor update even while forward_pass runs!)
    lda ZP_PAD_NEW
    and #BTN_RIGHT
    beq :+
    inc ZP_KB_X
:
    lda ZP_PAD_NEW
    and #BTN_LEFT
    beq :+
    dec ZP_KB_X
:
    lda ZP_KB_X
    and #$07
    sta ZP_KB_X

    lda ZP_PAD_NEW
    and #BTN_DOWN
    beq :+
    inc ZP_KB_Y
:
    lda ZP_PAD_NEW
    and #BTN_UP
    beq :+
    dec ZP_KB_Y
:
    lda ZP_KB_Y
    and #$03
    sta ZP_KB_Y

    asl a
    asl a
    asl a
    ora ZP_KB_X
    sta TP_NMI_IDX
    lda TP_NMI_DIRTY
    ora #$04                        ; cursor dirty
    sta TP_NMI_DIRTY

    ; A button: type letter or '<' backspace directly into NMI-owned TP_LIVE_DRAFT!
    lda ZP_PAD_NEW
    and #BTN_A
    beq @ppu_work

    ldx TP_NMI_IDX
    lda tp_keys,x
    cmp #'<'
    bne @ed_append
    ldy TP_LIVE_LEN
    beq @ppu_work
    dec TP_LIVE_LEN
    inc TP_LIVE_REV
    lda TP_NMI_DIRTY
    ora #$02                        ; draft dirty
    sta TP_NMI_DIRTY
    ; Backspace aborts any in-flight speculative or background prefill pass!
    lda TP_STATE
    cmp #TP_ST_PREFILLING
    beq @abort_bg
    cmp #TP_ST_SPECULATING
    bne @ppu_work
@abort_bg:
    lda #1
    sta ZP_RT_CANCEL_REQ
    jmp @ppu_work

@ed_append:
    ldy TP_LIVE_LEN
    cpy #TP_MAX_DRAFT
    bcs @ppu_work
    ; First character stays uppercase; subsequent A-Z lowercased (matches prompt_editor.inc!)
    cpy #0
    beq @put_ch
    cmp #'A'
    bcc @put_ch
    cmp #('Z' + 1)
    bcs @put_ch
    ora #$20
@put_ch:
    sta TP_LIVE_DRAFT,y
    inc TP_LIVE_LEN
    inc TP_LIVE_REV
    lda TP_NMI_DIRTY
    ora #$02                        ; draft dirty
    sta TP_NMI_DIRTY
    ; Typing aborts any in-flight speculative first-reply pass immediately!
    lda TP_STATE
    cmp #TP_ST_SPECULATING
    bne @ppu_work
    lda #1
    sta ZP_RT_CANCEL_REQ

; --- Bounded VBlank PPU Updates (strict priority, well under 2,273 cycles!) ---
@ppu_work:
    ; Priority 1: Clear 3-row reply box (rows 12..14 = 84 bytes, ~760 cycles)
    lda TP_NMI_DIRTY
    and #$08
    beq @p2_draft
    lda TP_NMI_DIRTY
    and #$F7
    sta TP_NMI_DIRTY
    ldy #0
@clr_r:
    bit PPUSTATUS
    lda tp_reply_hi,y
    sta PPUADDR
    lda tp_reply_lo,y
    sta PPUADDR
    lda #' '
    ldx #28
@clr_c:
    sta PPUDATA
    dex
    bne @clr_c
    iny
    cpy #3
    bne @clr_r
    jmp @p_finish

    ; Priority 2: Redraw live draft line (row 2 = $2042, 30 bytes, ~320 cycles)
@p2_draft:
    lda TP_NMI_DIRTY
    and #$02
    beq @p3_cursor
    lda TP_NMI_DIRTY
    and #$FD
    sta TP_NMI_DIRTY
    lda TP_LIVE_REV
    sta TP_DRAFT_DRAWN_REV
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$42
    sta PPUADDR
    ldx #0
@dr_lp:
    lda #' '
    cpx TP_LIVE_LEN
    bcs :+
    lda TP_LIVE_DRAFT,x
:
    sta PPUDATA
    inx
    cpx #30
    bcc @dr_lp

    ; Priority 3: Update keyboard cursor marker '>' (2 writes, ~70 cycles)
@p3_cursor:
    lda TP_NMI_DIRTY
    and #$04
    beq @p4_reveal
    lda TP_NMI_DIRTY
    and #$FB
    sta TP_NMI_DIRTY
    ldx TP_KB_OLD
    jsr tp_nmi_key_addr
    lda #' '
    sta PPUDATA
    lda ZP_KB_Y
    asl a
    asl a
    asl a
    ora ZP_KB_X
    sta TP_KB_OLD
    tax
    jsr tp_nmi_key_addr
    lda #'>'
    sta PPUDATA

    ; Priority 4: Progressive Letter Reveal from RAM_UI_RING -> NT0 rows 12..14
    ; Strictly gated on: TP_IN_EDITOR == 0, TP_CANCEL_FLAG == 0,
    ; TP_MAIN_RING_EPOCH == TP_REVEAL_EPOCH!
@p4_reveal:
    lda TP_IN_EDITOR
    bne @p5_status
    lda TP_CANCEL_FLAG
    bne @p5_status
    lda TP_MAIN_RING_EPOCH
    cmp TP_REVEAL_EPOCH
    bne @p5_status
    lda TP_REVEAL_TAIL
    cmp TP_REVEAL_HEAD
    beq @p5_status

    ; Cadence check: staggered (bit 3 = 1 -> 1 glyph every TP_REVEAL_CADENCE frames)
    ; vs immediate burst (bit 3 = 0 -> up to 3 glyphs every frame).
    lda TP_MODE
    and #TP_MODE_STAGGER_REV
    beq @burst_rev
    lda TP_REVEAL_TIMER
    beq @pop_one
    dec TP_REVEAL_TIMER
    jmp @p5_status

@pop_one:
    lda #1
    sta ZP_NMI_TMP0
    lda TP_REVEAL_CADENCE
    sec
    sbc #1
    sta TP_REVEAL_TIMER
    jmp @rev_lp

@burst_rev:
    lda #3
    sta ZP_NMI_TMP0

@rev_lp:
    lda TP_REVEAL_TAIL
    cmp TP_REVEAL_HEAD
    beq @p5_status
    tax
    lda RAM_UI_RING,x
    sta TP_NMI_CH
    inx
    txa
    and #$3F
    sta TP_REVEAL_TAIL

    ldy TP_REVEAL_ROW
    cpy #3
    bcs @rev_nx
    bit PPUSTATUS
    lda tp_reply_hi,y
    sta PPUADDR
    lda tp_reply_lo,y
    clc
    adc TP_REVEAL_COL
    sta PPUADDR
    lda TP_NMI_CH
    sta PPUDATA
    inc TP_REVEAL_TOTAL
    inc TP_REVEAL_COL
    lda TP_REVEAL_COL
    cmp #28
    bcc @rev_nx
    lda #0
    sta TP_REVEAL_COL
    inc TP_REVEAL_ROW
@rev_nx:
    dec ZP_NMI_TMP0
    bne @rev_lp

    ; Priority 5: Compact status + animated busy-scene heartbeat (~180 cycles)
@p5_status:
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$2B
    sta PPUADDR
    lda #'S'
    sta PPUDATA
    lda TP_SCENE_ID
    clc
    adc #'0'
    sta PPUDATA
    lda #' '
    sta PPUDATA
    lda #'M'
    sta PPUDATA
    ldx TP_MODE
    lda tp_hex,x
    sta PPUDATA

    ; Animated scene heartbeat + live progress phase on row 16 ($2202)
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$02
    sta PPUADDR
    lda TP_HEARTBEAT
    lsr a
    lsr a
    and #$03
    tax
    lda tp_spin,x
    sta PPUDATA
    lda #' '
    sta PPUDATA
    ldx TP_STATE
    cpx #6
    bcc :+
    ldx #0
:
    lda tp_st_ch,x
    sta PPUDATA

@p_finish:
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$80
    sta PPUCTRL
    lda #$0A
    sta PPUMASK

    pla
    tay
    pla
    tax
    pla
    rti

tp_nmi_key_addr:
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    txa
    and #$07
    asl a
    clc
    adc tp_key_rows,x
    sta PPUADDR
    rts

irq_handler:
    rti

; --- Static Tables ---
tp_palette:
    .byte $0F, $1A, $2A, $3A
    .byte $0F, $0A, $1A, $2A
    .byte $0F, $1A, $2A, $3A
    .byte $0F, $1A, $2A, $3A

str_tp_title:
    .byte "TP146 CHAT ", 0

tp_keys:
    .byte "ABCDEFGHIJKLMNOPQRSTUVWXYZ ,?!.<"

tp_key_rows:
    .repeat 4, row
        .repeat 8
            .byte $82 + row*$20
        .endrepeat
    .endrepeat

; Reply box rows 12, 13, 14 in NT0 ($2182, $21A2, $21C2)
tp_reply_hi:
    .byte $21, $21, $21
tp_reply_lo:
    .byte $82, $A2, $C2

tp_hex:
    .byte "0123456789ABCDEF"
tp_spin:
    .byte "-/|+"
tp_st_ch:
    .byte "EPSGDX"

; Link complete stock 6502 transformer runtime bundle
.include "src/runtime/tokens4nes_rt_bundle.inc"
