; =============================================================================
; Comet Dispatch - 60 Hz Real-Time Reference Game (Issue #14, 100% 6502)
; =============================================================================
; Proves the tokens4nes_rt.inc separation for real-time action games:
;   - During active orbital routing (3 waves), the transformer is NEVER invoked.
;     Every frame runs deterministic 60 Hz movement & controller capture with
;     0 dropped inputs and identical score whether MODEL is ON or OFF.
;   - Between shifts (INTERMISSION), an optional bounded 4-token radio sign-off
;     runs serially via tokens4nes_rt.inc (cancelable via B, disabled via SELECT).
; =============================================================================

.include "tables/table_defs.inc"
.include "src/zp_defs.inc"
.include "src/nes_hw.inc"

; Consumer-owned ZP ($B0-$BF)
ZP_CD_STATE     = $B0   ; 0=PLAY (60 Hz), 1=INTERMISSION
ZP_CD_LANE      = $B1   ; player beacon lane (0..2)
ZP_CD_WAVE      = $B2   ; current wave (0..2)
ZP_CD_COMET_X   = $B3   ; comet column (0..21 inside lane cols 4..25)
ZP_CD_TICK      = $B4   ; frame divider for comet speed
ZP_CD_SCORE     = $B5   ; shift score (0, 10, 20, 30)
ZP_CD_MODEL_ON  = $B6   ; 1=live radio sign-off, 0=authored sign-off only
ZP_CD_LIVE      = $B7   ; 1=intermission inference active
ZP_CD_REQ_ID    = $B8
ZP_CD_DIRTY     = $B9   ; bit0=hdr+score, bit1=pal, bit2=lanes, bit3=interm_clr, bit4=status
ZP_CD_R_HEAD    = $BA
ZP_CD_R_TAIL    = $BB
ZP_CD_PAD_NEW   = $BC
ZP_CD_PAD_OLD   = $BD
ZP_CD_PTR       = $BE   ; 2-byte NMI scratch pointer ($BE-$BF)

CD_MISSED       = $02C3 ; 0 for a perfect shift, else last missed lane 1..3
CD_CLOSE        = $02C7 ; a comet was routed in the final gate column
CD_ARMED        = $02C8 ; early tap in the two columns before the gate
CD_BEDS         = $02C9 ; three tile offsets: empty, home or still in orbit
CD_BAND         = $02C4 ; selected radio prompt for this shift
CD_RING         = $0280 ; 64-byte ASCII ring buffer ($0280-$02BF)
CD_BOX_COL      = $02C0 ; intermission cursor col
CD_LAST_FRAME   = $02C1 ; main-loop 60 Hz sync latch
CD_DRAW_LANE    = $02C2 ; current lane slice 0..2 for <= 1,000 cyc VBlank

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
    sta ZP_CD_PAD_OLD
@v2: bit PPUSTATUS
    bpl @v2

    jsr rt_init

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
@chr_lp:
    lda (ZP_XPTR),y
    sta PPUDATA
    iny
    bne @chr_lp
    inc ZP_XPTR+1
    dex
    bne @chr_lp

    ; Two original comet silhouettes, with a flared tail inside the gate.
    bit PPUSTATUS
    lda #$0d
    sta PPUADDR
    lda #0
    sta PPUADDR
    ldx #0
@comet_chr:
    lda cd_shapes,x
    sta PPUDATA
    inx
    cpx #cd_shapes_end-cd_shapes
    bcc @comet_chr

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
    lda scene_attributes,x
    sta PPUDATA
    inx
    cpx #64
    bne @clr_at

    lda #1
    sta ZP_CD_MODEL_ON
    lda #0
    sta ZP_TOP_K
    jsr cd_start_shift
    lda #$37                        ; pal + hdr + lanes + status + bunks
    sta ZP_CD_DIRTY

    bit PPUSTATUS
    ; Start rendering only on a fresh vblank after CHR and map upload.
@display_ready:
    bit PPUSTATUS
    bpl @display_ready
    lda #$80
    sta PPUCTRL
    lda #$0A
    sta PPUMASK

; =============================================================================
; Main Loop: Pure 60 Hz real-time play OR serial intermission sign-off
; =============================================================================
cd_main:
    lda ZP_CD_STATE
    beq :+
    jmp cd_intermission_loop
:

    ; Wait for next 60 Hz NMI frame tick (deterministic fixed timestep)
    lda ZP_FRAME_LO
    cmp CD_LAST_FRAME
    beq cd_main
    sta CD_LAST_FRAME

    ; Consume real-time controller edges (zero latency!)
    lda ZP_CD_PAD_NEW
    beq @queued
    pha
    lda #0
    sta ZP_CD_PAD_NEW
    pla
    tax

    ; SELECT ($20): Toggle MODEL ON/OFF anytime
    and #$20
    beq @chk_up
    lda ZP_CD_MODEL_ON
    eor #1
    sta ZP_CD_MODEL_ON
    lda ZP_CD_DIRTY
    ora #$10
    sta ZP_CD_DIRTY

@chk_up:
    txa
    and #$08
    beq @chk_dn
    lda ZP_CD_LANE
    beq @chk_dn
    dec ZP_CD_LANE
    lda ZP_CD_DIRTY
    ora #$04
    sta ZP_CD_DIRTY

@chk_dn:
    txa
    and #$04
    beq @chk_fire
    lda ZP_CD_LANE
    cmp #2
    bcs @chk_fire
    inc ZP_CD_LANE
    lda ZP_CD_DIRTY
    ora #$04
    sta ZP_CD_DIRTY

@chk_fire:
    txa
    and #$80
    bne @tap
@queued:
    lda CD_ARMED
    beq @step_comet
@tap:
    ldy ZP_CD_WAVE
    lda cd_wave_lane,y
    cmp ZP_CD_LANE
    beq @aimed
    lda #0                          ; steering away withdraws an early tap
    sta CD_ARMED
    beq @step_comet
@aimed:
    lda ZP_CD_COMET_X
    cmp #12
    bcc @step_comet
    cmp #14
    bcs @catch
    lda #1
    sta CD_ARMED
    bne @step_comet
@catch:
    lda #$D6
    sta CD_BEDS,y
    lda cd_home_period,y
    jsr cd_answer
    lda ZP_CD_COMET_X
    cmp #21
    bne :+
    lda #1
    sta CD_CLOSE
:
    ; Capture HIT! +10 points, advance wave immediately
    lda ZP_CD_SCORE
    clc
    adc #10
    sta ZP_CD_SCORE
    jmp cd_next_wave

@step_comet:
    inc ZP_CD_TICK
    lda ZP_CD_TICK
    cmp #3                          ; move 1 column every 3 frames (20 cols/sec)
    bcc @draw_play
    lda #0
    sta ZP_CD_TICK
    inc ZP_CD_COMET_X
    lda ZP_CD_COMET_X
    cmp #14
    bne :+
    lda #1
    sta $4015
    lda #$82
    sta $4000
    lda #0
    sta $4001
    ldy ZP_CD_WAVE
    lda cd_warning_period,y
    sta $4002
    lda #$08
    sta $4003
    jmp @draw_play
:
    cmp #22
    bcc @draw_play
    ldy ZP_CD_WAVE
    lda cd_wave_lane,y
    clc
    adc #1
    sta CD_MISSED
    lda #$DA
    sta CD_BEDS,y
    lda #$FF
    jsr cd_answer
    jmp cd_next_wave
@draw_play:
    lda ZP_CD_DIRTY
    ora #$04                        ; update active comet lanes in VBlank
    sta ZP_CD_DIRTY
    jmp cd_main

; A short answer on the second pulse leaves the gate chime intact.
cd_answer:
    pha
    lda #3
    sta $4015
    lda #$83
    sta $4004
    lda #0
    sta $4005
    pla
    sta $4006
    lda #$08
    sta $4007
    rts

cd_next_wave:
    lda #0
    sta CD_ARMED
    sta ZP_CD_COMET_X
    sta ZP_CD_TICK
    inc ZP_CD_WAVE
    lda ZP_CD_WAVE
    cmp #3
    bcs cd_enter_intermission
    lda ZP_CD_DIRTY
    ora #$25                        ; header/score + lanes + bunks
    sta ZP_CD_DIRTY
    jmp cd_main

cd_enter_intermission:
    lda #1
    sta ZP_CD_STATE
    jsr cd_save_score
    lda #0
    sta ZP_CD_R_HEAD
    sta ZP_CD_R_TAIL
    sta CD_BOX_COL
    lda ZP_CD_DIRTY
    ora #$3D                        ; hdr + lanes + clr box + status + bunks
    sta ZP_CD_DIRTY

    ; Pick a proved shift fact before either narrator runs.
    ldx #0
    lda ZP_CD_SCORE
    beq @band
    inx
    cmp #30
    bcc @band
    inx
@band:
    lda CD_CLOSE
    beq :+
    ldx #3
:
    stx CD_BAND
    jsr cd_queue_fact
    ; Serial intermission sign-off: live 4-token burst if MODEL=ON, else authored!
    lda ZP_CD_MODEL_ON
    beq cd_written
    lda ZP_SELFTEST
    cmp #1
    bne cd_written

    ; Push prefix "Once"
    ldx CD_BAND
    lda cd_prefix_lo,x
    sta ZP_XPTR
    lda cd_prefix_hi,x
    sta ZP_XPTR+1
    ldy #0
@px:
    lda (ZP_XPTR),y
    beq @px_dn
    jsr cd_ring_push
    iny
    bne @px
@px_dn:
    ldx CD_BAND
    lda cd_prompt_lo,x
    sta ZP_RT_PROMPT_PTR
    lda cd_prompt_hi,x
    sta ZP_RT_PROMPT_PTR+1
    lda #2
    sta ZP_RT_PROMPT_LEN
    lda #4
    sta ZP_RT_MAX_GEN
    jsr rt_begin_job
    bcs cd_written
    sta ZP_CD_REQ_ID
    lda #1
    sta ZP_CD_LIVE
    jmp cd_main

cd_written:
    lda #<str_cd_fb
    sta ZP_XPTR
    lda #>str_cd_fb
    sta ZP_XPTR+1
    ldy #0
@fb:
    lda (ZP_XPTR),y
    beq @fb_dn
    jsr cd_ring_push
    iny
    bne @fb
@fb_dn:
    jmp cd_main

; =============================================================================
; Intermission Loop (Serial Inference or Ready for Next Shift)
; =============================================================================
cd_intermission_loop:
    lda ZP_CD_LIVE
    bne @step_rt

    lda ZP_CD_PAD_NEW
    beq @back
    pha
    lda #0
    sta ZP_CD_PAD_NEW
    pla
    tax
    and #$20                        ; SELECT toggles MODEL ON/OFF
    beq @chk_st
    lda ZP_CD_MODEL_ON
    eor #1
    sta ZP_CD_MODEL_ON
    lda ZP_CD_DIRTY
    ora #$10
    sta ZP_CD_DIRTY
@chk_st:
    txa
    and #$10                        ; START launches next 60 Hz shift
    beq @back
    jsr cd_start_shift
    lda ZP_CD_DIRTY
    ora #$3D
    sta ZP_CD_DIRTY
@back:
    jmp cd_main

@step_rt:
    jsr rt_step
    cmp #RT_FRAG
    beq @got_frag
    cmp #RT_DONE
    beq @done
    cmp #RT_CANCEL
    beq @cancel
    cmp #RT_BUSY
    bne :+
    jmp cd_main
:
    jmp @cancel

@got_frag:
    lda ZP_CD_REQ_ID
    jsr rt_get_fragment
    beq :+
    jsr cd_emit_tok
:
    jmp cd_main

@done:
    lda ZP_CD_REQ_ID
    jsr rt_get_fragment
    beq :+
    jsr cd_emit_tok
:
    lda #0
    sta ZP_CD_LIVE
    lda ZP_CD_DIRTY
    ora #$10
    sta ZP_CD_DIRTY
    jmp cd_main

@cancel:
    lda #0
    sta ZP_CD_LIVE
    sta ZP_CD_R_HEAD
    sta ZP_CD_R_TAIL
    lda ZP_CD_DIRTY
    ora #$18
    sta ZP_CD_DIRTY
    ; Discard only the fragment. Preserve the actual rescue record,
    ; even when Select changed the radio setting during inference.
    jsr cd_queue_fact
    jmp cd_written

cd_start_shift:
    lda #$D2
    sta CD_BEDS
    sta CD_BEDS+1
    sta CD_BEDS+2
    lda #0
    sta CD_ARMED
    sta ZP_CD_STATE
    sta ZP_CD_LANE
    sta ZP_CD_WAVE
    sta ZP_CD_COMET_X
    sta ZP_CD_TICK
    sta ZP_CD_SCORE
    sta CD_MISSED
    sta CD_CLOSE
    sta ZP_CD_LIVE
    sta ZP_CD_R_HEAD
    sta ZP_CD_R_TAIL
    sta CD_BOX_COL
    rts

cd_queue_fact:
    ldx CD_MISSED
    lda cd_fact_lo,x
    sta ZP_XPTR
    lda cd_fact_hi,x
    sta ZP_XPTR+1
    ldy #0
@fact:
    lda (ZP_XPTR),y
    beq @fact_done
    jsr cd_ring_push
    iny
    bne @fact
@fact_done:
    lda CD_CLOSE
    beq @start_radio
    ldy #0
@close_line:
    lda cd_close_line,y
    beq @start_radio
    jsr cd_ring_push
    iny
    bne @close_line
@start_radio:
    lda #10
    jmp cd_ring_push
cd_emit_tok:
    sta ZP_T0
    ldy #0
@lp:
    lda PRG_TOK_BUF,y
    jsr cd_ring_push
    iny
    cpy ZP_T0
    bne @lp
    rts

cd_ring_push:
    ldx ZP_CD_R_HEAD
    sta CD_RING,x
    inx
    txa
    and #$3F
    cmp ZP_CD_R_TAIL
    beq @full
    sta ZP_CD_R_HEAD
@full:
    rts

; Save deterministic score in PRG-RAM Bank 0 $6F80 ("CD01" + score + xor)
cd_save_score:
    lda #0
    jsr mapper_set_ram_bank
    lda #'C'
    sta PRG_SAVE_HDR+0
    lda #'D'
    sta PRG_SAVE_HDR+1
    lda #'0'
    sta PRG_SAVE_HDR+2
    lda #'1'
    sta PRG_SAVE_HDR+3
    lda ZP_CD_SCORE
    sta PRG_SAVE_HDR+4
    eor #$A5
    sta PRG_SAVE_HDR+5
    rts

; =============================================================================
; NMI Handler (strict <= 1,700 cyc budget, zero mapper writes)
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
    ora ZP_CD_PAD_OLD
    eor #$FF
    stx ZP_CD_PAD_OLD
    pha
    and #$50                        ; B or START cancels intermission radio burst cleanly
    beq @no_c
    lda ZP_CD_LIVE
    beq @no_c
    lda #1
    sta ZP_RT_CANCEL_REQ
@no_c:
    pla
    ora ZP_CD_PAD_NEW
    sta ZP_CD_PAD_NEW

    ; Priority 1: Palette
    lda ZP_CD_DIRTY
    and #$02
    beq @chk_clr
    lda ZP_CD_DIRTY
    and #$FD
    sta ZP_CD_DIRTY
    bit PPUSTATUS
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #0
@pl:
    lda cd_pal,x
    sta PPUDATA
    inx
    cpx #16
    bne @pl
    jmp @nmi_done

    ; Priority 2: Clear intermission sign-off line (row 19, cols 3..28)
@chk_clr:
    lda ZP_CD_DIRTY
    and #$08
    beq @chk_hdr
    lda ZP_CD_DIRTY
    and #$F7
    sta ZP_CD_DIRTY
    lda #0
    sta CD_BOX_COL
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$63
    sta PPUADDR
    lda #$20
    ldx #58
@cl:
    sta PPUDATA
    dex
    bne @cl
    jmp @nmi_done

    ; Priority 3: Header + Score (row 3 & row 5)
@chk_hdr:
    lda ZP_CD_DIRTY
    and #$01
    beq @chk_status
    lda ZP_CD_DIRTY
    and #$FE
    sta ZP_CD_DIRTY
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$62
    sta PPUADDR
    lda #<str_cd_title
    sta ZP_CD_PTR
    lda #>str_cd_title
    sta ZP_CD_PTR+1
    jsr cd_puts
    ; Score digits at row 5 col 2: "SCORE: XX/30"
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    lda #<str_cd_score
    sta ZP_CD_PTR
    lda #>str_cd_score
    sta ZP_CD_PTR+1
    jsr cd_puts
    ; Convert ZP_CD_SCORE (0,10,20,30) -> two ASCII digits
    lda #'0'
    ldx ZP_CD_SCORE
@tens:
    cpx #10
    bcc @tens_dn
    clc
    adc #1
    pha
    txa
    sec
    sbc #10
    tax
    pla
    jmp @tens
@tens_dn:
    sta PPUDATA
    txa
    clc
    adc #'0'
    sta PPUDATA
    lda #'/'
    sta PPUDATA
    lda #'3'
    sta PPUDATA
    lda #'0'
    sta PPUDATA
    jmp @nmi_done

    ; Priority 4: Status & Controls (row 17 & row 22)
@chk_status:
    lda ZP_CD_DIRTY
    and #$10
    bne :+
    jmp @chk_lanes
:
    lda ZP_CD_DIRTY
    and #$EF
    sta ZP_CD_DIRTY
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$22
    sta PPUADDR
    lda ZP_CD_STATE
    beq @st_play
    lda ZP_CD_LIVE
    bne @st_live
    lda ZP_CD_MODEL_ON
    beq @st_off
    lda #<str_cd_int_done
    sta ZP_CD_PTR
    lda #>str_cd_int_done
    sta ZP_CD_PTR+1
    jmp @st_out
@st_live:
    lda #<str_cd_int_live
    sta ZP_CD_PTR
    lda #>str_cd_int_live
    sta ZP_CD_PTR+1
    jmp @st_out
@st_off:
    lda #<str_cd_int_off
    sta ZP_CD_PTR
    lda #>str_cd_int_off
    sta ZP_CD_PTR+1
    jmp @st_out
@st_play:
    lda ZP_CD_MODEL_ON
    beq @st_p_off
    lda #<str_cd_play_on
    sta ZP_CD_PTR
    lda #>str_cd_play_on
    sta ZP_CD_PTR+1
    jmp @st_out
@st_p_off:
    lda #<str_cd_play_off
    sta ZP_CD_PTR
    lda #>str_cd_play_off
    sta ZP_CD_PTR+1
@st_out:
    jsr cd_puts
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$C2
    sta PPUADDR
    lda ZP_CD_STATE
    beq @hint
    lda #<str_cd_retry
    sta ZP_CD_PTR
    lda #>str_cd_retry
    bne @hint_done
@hint:
    lda #<str_cd_ctrl
    sta ZP_CD_PTR
    lda #>str_cd_ctrl
@hint_done:
    sta ZP_CD_PTR+1
    jsr cd_puts
    jmp @nmi_done

    ; Priority 5: Draw 1 orbital lane per NMI (24 bytes -> <= 1,100 cyc!)
@chk_lanes:
    lda ZP_CD_DIRTY
    and #$20
    beq @lanes
    lda ZP_CD_DIRTY
    and #$DF
    sta ZP_CD_DIRTY
    bit PPUSTATUS
    ldx #2
@bed:
    lda #$23
    sta PPUADDR
    lda cd_bunk_col,x
    sta PPUADDR
    lda CD_BEDS,x
    sta PPUDATA
    clc
    adc #1
    sta PPUDATA
    lda #$23
    sta PPUADDR
    lda cd_bunk_col,x
    clc
    adc #32
    sta PPUADDR
    lda CD_BEDS,x
    clc
    adc #2
    sta PPUDATA
    adc #1
    sta PPUDATA
    dex
    bpl @bed
    lda #$23
    sta PPUADDR
    lda #$62
    sta PPUADDR
    ldx #0
    lda ZP_CD_STATE
    beq @caption
    inx
    lda ZP_CD_SCORE
    beq @caption
    inx
    cmp #20
    bcc @caption
    inx
    cmp #30
    bcc @caption
    inx
@caption:
    lda cd_bed_lo,x
    sta ZP_CD_PTR
    lda cd_bed_hi,x
    sta ZP_CD_PTR+1
    jsr cd_puts
    jmp @nmi_done
@lanes:
    lda ZP_CD_DIRTY
    and #$04
    bne :+
    jmp @drain
:
    ldx CD_DRAW_LANE
    bit PPUSTATUS
    lda cd_lane_hi,x
    sta PPUADDR
    lda cd_lane_lo,x
    sta PPUADDR
    ; Col 2: player beacon marker '>' or ' '
    lda #$20
    cpx ZP_CD_LANE
    bne :+
    lda #'>'
:
    sta PPUDATA
    lda #' '
    sta PPUDATA
    ; Determine if active comet is on this lane
    ldy ZP_CD_WAVE
    lda #$FF
    cpy #3
    bcs @no_c_lane
    lda cd_wave_lane,y
@no_c_lane:
    stx ZP_CD_PTR                   ; save current lane index
    cmp ZP_CD_PTR
    beq @has_comet
    lda #$FF
    jmp @draw_cols
@has_comet:
    lda ZP_CD_COMET_X
@draw_cols:
    sta ZP_CD_PTR+1                 ; comet col (or $FF if none)
    ldy #0
@col_lp:
    cpy ZP_CD_PTR+1
    beq @put_comet
    cpy #14
    beq @put_gate
    cpy #21
    beq @put_gate
    lda #'-'
    jmp @put_c
@put_gate:
    lda #'|'
    jmp @put_c
@put_comet:
    lda #$D0
    cpy #14
    bcc @put_c
    lda #$D1
@put_c:
    sta PPUDATA
    iny
    cpy #22
    bne @col_lp
    lda #' '
    sta PPUDATA
    lda cd_name1,x
    sta PPUDATA
    lda cd_name2,x
    sta PPUDATA
    lda cd_name3,x
    sta PPUDATA
    ; Put the catch cue directly above the gate. It is independent of
    ; sound and color. Keep the rail itself clear for the moving flare.
    lda cd_cue_hi,x
    sta PPUADDR
    lda cd_cue_lo,x
    sta PPUADDR
    ldy #7
    cpx ZP_CD_WAVE
    bne @cue
    lda ZP_CD_COMET_X
    cmp #14
    bcc @cue
    ldy #15
@cue:
    lda cd_cue,y
    sta PPUDATA
    dey
    tya
    and #7
    cmp #7
    bne @cue
    inc CD_DRAW_LANE
    lda CD_DRAW_LANE
    cmp #3
    bcc @nmi_done
    lda #0
    sta CD_DRAW_LANE
    lda ZP_CD_DIRTY
    and #$FB
    sta ZP_CD_DIRTY
    jmp @nmi_done

    ; Priority 6: Drain intermission radio text (up to 4 chars/frame)
@drain:
    ldx #4
@dl:
    lda ZP_CD_R_TAIL
    cmp ZP_CD_R_HEAD
    beq @nmi_done
    tay
    lda CD_RING,y
    pha
    iny
    tya
    and #$3F
    sta ZP_CD_R_TAIL
    pla
    cmp #10
    bne :+
    lda #26
    sta CD_BOX_COL
    bne @dn
:
    cmp #$20
    bcc @dn
    cmp #$7F
    bcs @dn
    ldy CD_BOX_COL
    cpy #52
    bcs @dn
    pha
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    tya
    cpy #26
    bcc :+
    adc #5                         ; carry set: skip the 6-column margin
:
    clc
    adc #$63
    sta PPUADDR
    pla
    sta PPUDATA
    inc CD_BOX_COL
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

cd_puts:
    ldy #0
@lp:
    lda (ZP_CD_PTR),y
    beq @dn
    sta PPUDATA
    iny
    bne @lp
@dn:
    rts

; =============================================================================
; Static Tables
; =============================================================================
; Two-bit palette selections for the 16x16 background quadrants.
scene_attributes:
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $55,$55,$55,$55,$55,$55,$55,$55
    .byte $AA,$AA,$AA,$AA,$AA,$AA,$AA,$AA
    .byte $FF,$FF,$FF,$FF,$FF,$FF,$FF,$FF
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$00,$00,$00,$00,$00,$00
cd_pal:
    .byte $0F,$11,$28,$30
    .byte $0F,$01,$21,$38
    .byte $0F,$02,$2C,$37
    .byte $0F,$03,$24,$36
cd_wave_lane:    .byte 0, 1, 2              ; Deterministic 3-wave orbital sequence
cd_lane_hi:      .byte $21, $21, $21
cd_lane_lo:      .byte $02, $62, $C2
cd_cue_hi:       .byte $20, $21, $21
cd_cue_lo:       .byte $F2, $52, $B2
cd_cue:          .byte "        < A PAT>"
cd_home_period:  .byte $7F,$5C,$48

cd_shapes:
    .byte $00,$80,$48,$3C,$1E,$0E,$04,$00,$00,$00,$00,$08,$0C,$04,$00,$00
    .byte $88,$50,$2C,$1E,$3F,$1E,$0C,$04,$00,$00,$08,$0C,$1E,$0C,$00,$00
    ; Empty basket, a kitten tucked in, or a star on its next orbit.
    .byte 0,0,0,0,0,0,0,0, 0,0,0,0,0,0,0,0
    .byte 0,0,0,0,0,0,0,0, 0,0,0,0,0,0,0,0
    .byte 0,0,$ff,$80,$40,$40,$3f,0, 0,0,0,$7f,$2a,$15,0,0
    .byte 0,0,$ff,$01,$02,$02,$fc,0, 0,0,0,$fe,$aa,$54,0,0
    .byte 0,$40,$60,$73,$7f,$7f,$ef,$ef, 0,$40,$60,$73,$7f,$7f,$ef,$ef
    .byte 0,$02,$06,$ce,$fe,$fe,$f7,$f7, 0,$02,$06,$ce,$fe,$fe,$f7,$f7
    .byte $fe,$7f,$ff,$80,$40,$40,$3f,0, $ff,$7f,0,$7f,$2a,$15,0,0
    .byte $7f,$fe,$ff,$01,$02,$02,$fc,0, $ff,$fe,0,$fe,$aa,$54,0,0
    .byte 0,0,0,0,0,0,0,0, 0,0,1,1,3,7,$3f,7
    .byte 0,0,0,0,0,0,0,0, 0,0,0,0,$80,$c0,$f8,$c0
    .byte 0,0,$ff,$80,$40,$40,$3f,0, 3,1,0,$7f,$2a,$15,0,0
    .byte 0,0,$ff,$01,$02,$02,$fc,0, $80,0,0,$fe,$aa,$54,0,0
cd_shapes_end:
cd_bunk_col: .byte 5,15,25
cd_name1: .byte "PDK"
cd_name2: .byte "IOI"
cd_name3: .byte "PTT"
cd_bed_lo: .byte <cd_waiting,<cd_none,<cd_one_cat,<cd_pair,<cd_purr
cd_bed_hi: .byte >cd_waiting,>cd_none,>cd_one_cat,>cd_pair,>cd_purr
cd_waiting: .byte "  BRING THE KITTENS HOME!   ",0
cd_none:    .byte " ALL THREE STILL IN ORBIT.  ",0
cd_one_cat: .byte " ONE PURR. TWO STILL ABOVE. ",0
cd_pair:    .byte " TWO HOME. ONE STAR TO GO.  ",0
cd_purr:    .byte " ALL THREE ASLEEP BY DAWN.  ",0
cd_warning_period: .byte $FE,$B8,$90
cd_prompt_lo: .byte <cd_lost,<cd_mixed,<cd_clean,<cd_rescue
cd_prompt_hi: .byte >cd_lost,>cd_mixed,>cd_clean,>cd_rescue
cd_rescue: .word 1,326
cd_close_line: .byte "LAST GATE! ",0
cd_lost:  .word 1,291
cd_mixed: .word 1,385
cd_clean: .word 1,403
cd_prefix_lo: .byte <cd_the,<cd_one,<cd_once,<cd_tim
cd_prefix_hi: .byte >cd_the,>cd_one,>cd_once,>cd_tim
cd_tim: .byte "Tim",0
cd_the:  .byte "The",0
cd_one:  .byte "One",0
cd_once: .byte "Once",0
cd_fact_lo: .byte <cd_all,<cd_miss1,<cd_miss2,<cd_miss3
cd_fact_hi: .byte >cd_all,>cd_miss1,>cd_miss2,>cd_miss3
cd_all:   .byte "ALL HOME. ",0
cd_miss1: .byte "LOST HIGH. ",0
cd_miss2: .byte "LOST MID. ",0
cd_miss3: .byte "LOST LOW. ",0
str_cd_fb: .byte "SHIFT LOGGED.",0

str_cd_title:    .byte "COMET DISPATCH   CAT RESCUE ", 0
str_cd_score:    .byte "SCORE: ", 0
str_cd_play_on:  .byte "A BETWEEN THE BARS  RADIO ON", 0
str_cd_play_off: .byte "A BETWEEN THE BARS RADIO OFF", 0
str_cd_int_live: .byte "BEDTIME RADIO      B:SKIP   ", 0
str_cd_int_done: .byte "SHIFT LOGGED   BEDTIME RADIO", 0
str_cd_int_off:  .byte "NIGHT LOG          RADIO OFF", 0
str_cd_ctrl:     .byte "U/D:LANE A:CATCH SEL:RADIO  ", 0
str_cd_retry:    .byte "START:FLY AGAIN    SEL:RADIO", 0

.include "src/runtime/tokens4nes_rt_bundle.inc"
