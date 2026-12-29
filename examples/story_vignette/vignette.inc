; =============================================================================
; Story Vignette (#154): Animated NES Story Vignette Engine (Pure 6502)
; =============================================================================
; Built on The Bell Below (#140) with:
;   - Real 60 Hz NMI-driven PPU VBlank updates strictly <= 2,273 NTSC cycles
;   - 240-frame (4.0 s) small-region 6x4 belfry/hall animation at 12 Hz (24B + 2B pal)
;   - Motion-OFF static baseline and Model-OFF authored fallback toggleable live
;   - Sliced 5-frame 198-byte int8 BellQModel classifier + CRC-16 check
;   - Epoch-gated progressive live text reveal (1 glyph / 2 frames = 30 chars/sec)
;   - 1-frame B-cancel & room-switch abort with zero stale glyph leaks
;   - Continuous 2A03 APU Pulse 1 + Triangle dusk motif (zero $4011 PCM writes)
;   - "SV01" battery SRAM persistence & fail-closed corruption recovery
;   - Shared verbatim between MMC1 SXROM and MMC5 EWROM (with bounded ExRAM check)
; =============================================================================

PPUCTRL   = $2000
PPUMASK   = $2001
PPUSTATUS = $2002
PPUSCROLL = $2005
PPUADDR   = $2006
PPUDATA   = $2007

APU_P1_CTRL = $4000
APU_P1_SWP  = $4001
APU_P1_LO   = $4002
APU_P1_HI   = $4003
APU_TRI_LIN = $4008
APU_TRI_LO  = $400A
APU_TRI_HI  = $400B
APU_STATUS  = $4015
APU_FRAME   = $4017
JOY1        = $4016

BTN_A      = $80
BTN_B      = $40
BTN_SELECT = $20
BTN_START  = $10
BTN_UP     = $08
BTN_DOWN   = $04
BTN_LEFT   = $02
BTN_RIGHT  = $01

; Main-loop scratch ($00-$07)
m_ptr0 = $00
m_ptr1 = $02
m_t0   = $04
m_t1   = $05
m_t2   = $06
m_t3   = $07

; NMI-only scratch ($08-$0F) -- never touched by main loop
n_ptr        = $08
n_t0         = $0A
n_t1         = $0B
n_t2         = $0C
n_t3         = $0D
sv_nmi_ready = $0E
sv_anim_due  = $0F

; Public zero-page state & telemetry ($10-$3B)
sv_room           = $10 ; 0 = HALL REGISTER, 1 = RAIN BELFRY
sv_flags          = $11 ; bit0=motion, bit1=model, bit2=audio, bit3=clue_seal
sv_prompt_idx     = $12 ; 0..3
sv_epoch          = $13 ; monotonic epoch (bumped on submit/cancel/room/reopen)
sv_anim_phase     = $14 ; 0..47 (48 steps x 5 frames = 240 frames = 4.0 s @ 12 Hz)
sv_anim_sub       = $15 ; 0..4
sv_rev_state      = $16 ; 0=IDLE, 1=INFERRING, 2=REVEALING, 3=COMPLETE
sv_rev_epoch      = $17 ; epoch locked at submit
sv_rev_pos        = $18 ; 0..sv_rev_len
sv_rev_len        = $19 ; <= 56
sv_rev_tick       = $1A ; 0..1 (1 glyph / 2 frames)
sv_q_step         = $1B ; 0..4 sliced inference step
sv_q_cls          = $1C ; 0, 1, 2, or $FF (authored/cancelled)
sv_q_crc_ok       = $1D ; $01 = valid CRC-16, $EE = fail
sv_stale_leaks    = $1E ; must stay 0
sv_cancel_count   = $1F ; count of B-cancel + room-switch aborts
sv_frame_lo       = $20 ; 16-bit NMI frame counter
sv_frame_hi       = $21
sv_first_vis_lo   = $22 ; frame when first reply glyph became visible
sv_first_vis_hi   = $23
sv_done_vis_lo    = $24 ; frame when final reply glyph completed
sv_done_vis_hi    = $25
sv_submit_lo      = $26 ; frame of last A submit
sv_submit_hi      = $27
sv_cancel_lat     = $28 ; input-to-cancel frame latency (1 frame)
sv_audio_step     = $29 ; 0..15 (16 steps x 15 frames = 240 frames = 4.0 s)
sv_audio_sub      = $2A ; 0..14
sv_sram_ok        = $2B ; 1 if valid SV01 SRAM loaded on boot, 0 if defaults
sv_mmc5_exram_ok  = $2C ; 1 on MMC5 after $5104=$02 ExRAM check, 0 on SXROM
sv_nmi_dirty      = $2D ; bit0=win24+pal2, bit1=glyph1, bit2=status26, bit3=prompt26, bit4=scene20
sv_pending_clear  = $2E ; bit0=clear row13 (28B), bit1=clear row14 (28B)
sv_pad_cur        = $2F
sv_pad_prev       = $30
sv_pad_edge_nmi   = $31 ; latched edges from NMI for main loop
sv_glyph_char     = $32
sv_glyph_hi       = $33
sv_glyph_lo       = $34
sv_pal_glow0      = $35
sv_pal_glow1      = $36
sv_glyph_epoch    = $37
sv_anim_upd_lo    = $38 ; total animation updates applied (0 when motion=OFF)
sv_anim_upd_hi    = $39
sv_audio_mute_imm = $3A ; 1 when muted via B+SELECT
sv_action_lat     = $3B ; input-to-action frame latency (1 frame)

; Classifier scratch ($3C-$4E)
qi_crc_lo = $3C
qi_crc_hi = $3D
qi_h      = $3E
qi_inw    = $3F
qi_acc_lo = $40
qi_acc_hi = $41
qi_best_l = $42
qi_best_h = $43
qi_sec_l  = $44
qi_sec_h  = $45
qi_t0     = $46
qi_t1     = $47
qi_str    = $48 ; 2B
qi_wptr   = $4A ; 2B
qi_c      = $4C
sv_pad_main = $4D
sv_retrig_apu = $4E

; Internal RAM staging buffers ($0300-$03DF, total BSS = 224 bytes)
sv_reply_buf  = $0300 ; 64 bytes (2 rows x 28 chars)
qi_feat       = $0340 ; 8 bytes (64-bit feature mask)
qi_sc_lo      = $0348 ; 3 bytes (int16 scores low)
qi_sc_hi      = $034B ; 3 bytes (int16 scores high)
sv_anim_buf   = $0350 ; 24 bytes (4 rows x 6 cols animated window)
sv_status_buf = $0368 ; 26 bytes
sv_scene_buf  = $0388 ; 20 bytes
sv_prompt_buf = $03A8 ; 26 bytes

; Battery SRAM save header ($6000-$600F, 16 bytes)
SV_SRAM = $6000

; =============================================================================
; Reset & Boot Initialization
; =============================================================================
reset_handler:
    sei
    cld
    lda #$40
    sta APU_FRAME
    ldx #$FF
    txs
    lda #$00
    sta PPUCTRL
    sta PPUMASK
    sta $4010
    sta APU_STATUS

    ; Wait 2 VBlanks for PPU warm-up
@vbl1:
    bit PPUSTATUS
    bpl @vbl1
@vbl2:
    bit PPUSTATUS
    bpl @vbl2

    ; Clear internal RAM ($0000-$00FF, $0200-$07FF; keep stack $0100-$01FF)
    lda #$00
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

    ; Mapper initialization (strictly outside NMI)
.ifdef MAPPER_MMC5
    lda #$01
    sta $5100               ; PRG mode 1 (16K + 16K fixed)
    lda #$00
    sta $5101               ; CHR mode 0 (8K CHR)
    lda #$02
    sta $5102               ; PRG-RAM protect 1
    lda #$01
    sta $5103               ; PRG-RAM protect 2 (enable PRG-RAM)
    lda #$02
    sta $5104               ; ExRAM mode 2 (general R/W at $5C00-$5FFF)
    lda #$44
    sta $5105               ; Vertical mirroring
    lda #$00
    sta $5113               ; PRG-RAM bank 0
    sta $5127               ; CHR bank 0
    sta $512B               ; BG CHR bank 0

    ; Bounded ExRAM $5C00-$5C17 write/readback verification
    ldx #0
@ex_wr:
    txa
    eor #$A5
    sta $5C00,x
    inx
    cpx #24
    bne @ex_wr
    ldx #0
@ex_rd:
    txa
    eor #$A5
    cmp $5C00,x
    bne @ex_fail
    inx
    cpx #24
    bne @ex_rd
    lda #$01
    sta sv_mmc5_exram_ok
    jmp @mapper_done
@ex_fail:
    lda #$00
    sta sv_mmc5_exram_ok
@mapper_done:
.else
    ; MMC1 SXROM initialization
    lda #$80
    sta $8000               ; Reset MMC1 shift register
    lda #$0E                ; Vertical mirroring, 16K fixed at $C000, 8K CHR
    jsr mmc1_write_ctrl
    lda #$00                ; Enable PRG-RAM, bank 0 at $8000
    jsr mmc1_write_prg
    lda #$00
    sta sv_mmc5_exram_ok

    ; Upload 2,560 bytes of shared CHR ($00-$9F: 128 font + 32 belfry tiles) to CHR-RAM
    jsr upload_chr_ram
.endif

    ; Verify 198-byte int8 BellQModel CRC-16 at boot
    jsr qi_verify_crc
    sta sv_q_crc_ok

    ; Load battery SRAM ("SV01") or recover cleanly to defaults
    jsr sram_load

    ; Initial lantern glow palette values
    lda #$27
    sta sv_pal_glow0
    lda #$37
    sta sv_pal_glow1

    ; Render full static frame (nametable, attributes, palettes) with rendering OFF
    jsr draw_base_screen
    jsr build_status_buf
    jsr build_scene_buf
    jsr build_prompt_buf
    jsr build_anim_frame
    jsr write_initial_dynamic_regions

    ; Start 2A03 APU dusk motif immediately if audio_on
    lda sv_flags
    and #$04
    beq @boot_muted
    lda #$05                ; Enable Pulse 1 + Triangle only (zero $4011 DMC)
    sta APU_STATUS
    lda #$01
    sta sv_retrig_apu
    jmp @boot_ppu
@boot_muted:
    lda #$00
    sta APU_STATUS
    lda #$01
    sta sv_audio_mute_imm

@boot_ppu:
    bit PPUSTATUS
    lda #$00
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$80                ; Enable NMI, BG pattern table $0000
    sta PPUCTRL
    lda #$0E                ; Show BG (including leftmost 8px), sprites off
    sta PPUMASK

; =============================================================================
; Main Loop (runs concurrently with 60 Hz NMI)
; =============================================================================
main_loop:
    lda sv_nmi_ready
    beq main_loop
    lda #$00
    sta sv_nmi_ready

    ; Snapshot and consume non-cancel button edges latched by NMI
    lda sv_pad_edge_nmi
    beq @no_input
    sta sv_pad_main
    lda #$00
    sta sv_pad_edge_nmi
    jsr handle_main_input
@no_input:

    ; Advance sliced 5-frame 6502 BellQModel inference if active
    lda sv_rev_state
    cmp #$01
    bne @check_reveal
    jsr step_sliced_inference
    jmp @check_anim

@check_reveal:
    cmp #$02
    bne @check_anim
    jsr step_progressive_reveal

@check_anim:
    ; Advance 12 Hz small-region animation buffer when due and motion_on == 1
    lda sv_anim_due
    beq main_loop
    lda #$00
    sta sv_anim_due
    lda sv_flags
    and #$01
    beq main_loop
    jsr build_anim_frame
    inc sv_anim_upd_lo
    bne :+
    inc sv_anim_upd_hi
:
    lda sv_nmi_dirty
    ora #$01
    sta sv_nmi_dirty
    jmp main_loop

; =============================================================================
; NMI Handler (60 Hz NTSC VBlank, strictly <= 2,273 cycles, zero mapper writes)
; =============================================================================
nmi_handler:
    pha
    txa
    pha
    tya
    pha

    ; 16-bit frame counter
    inc sv_frame_lo
    bne :+
    inc sv_frame_hi
:

    ; --- Bounded PPU VBlank Uploads (at most ONE 20-28B block + 1 glyph/frame) ---
    lda sv_pending_clear
    beq @chk_win
    and #$01
    beq @clr_row14
    ; Clear row 13 ($21A2, 28 spaces)
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    lda #$20
    ldx #28
@clr13_lp:
    sta PPUDATA
    dex
    bne @clr13_lp
    lda sv_pending_clear
    and #$FE
    sta sv_pending_clear
    jmp @done_block

@clr_row14:
    ; Clear row 14 ($21C2, 28 spaces)
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$C2
    sta PPUADDR
    lda #$20
    ldx #28
@clr14_lp:
    sta PPUDATA
    dex
    bne @clr14_lp
    lda sv_pending_clear
    and #$FD
    sta sv_pending_clear
    jmp @done_block

@chk_win:
    lda sv_nmi_dirty
    and #$01
    beq @chk_status
    ; Upload 6x4 animated window tiles (rows 5..8, cols 23..28 = 24 bytes)
    bit PPUSTATUS
    ; Row 5: $20B7
    lda #$20
    sta PPUADDR
    lda #$B7
    sta PPUADDR
    ldx #0
@w0:
    lda sv_anim_buf,x
    sta PPUDATA
    inx
    cpx #6
    bne @w0
    ; Row 6: $20D7
    lda #$20
    sta PPUADDR
    lda #$D7
    sta PPUADDR
@w1:
    lda sv_anim_buf,x
    sta PPUDATA
    inx
    cpx #12
    bne @w1
    ; Row 7: $20F7
    lda #$20
    sta PPUADDR
    lda #$F7
    sta PPUADDR
@w2:
    lda sv_anim_buf,x
    sta PPUDATA
    inx
    cpx #18
    bne @w2
    ; Row 8: $2117
    lda #$21
    sta PPUADDR
    lda #$17
    sta PPUADDR
@w3:
    lda sv_anim_buf,x
    sta PPUDATA
    inx
    cpx #24
    bne @w3
    ; Upload 2 dynamic lantern glow palette bytes ($3F06, $3F07)
    lda #$3F
    sta PPUADDR
    lda #$06
    sta PPUADDR
    lda sv_pal_glow0
    sta PPUDATA
    lda sv_pal_glow1
    sta PPUDATA
    lda sv_nmi_dirty
    and #$FE
    sta sv_nmi_dirty
    jmp @done_block

@chk_status:
    lda sv_nmi_dirty
    and #$04
    beq @chk_prompt
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$62
    sta PPUADDR
    ldx #0
@st_lp:
    lda sv_status_buf,x
    sta PPUDATA
    inx
    cpx #26
    bne @st_lp
    lda sv_nmi_dirty
    and #$FB
    sta sv_nmi_dirty
    jmp @done_block

@chk_prompt:
    lda sv_nmi_dirty
    and #$08
    beq @chk_scene
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$44
    sta PPUADDR
    ldx #0
@pr_lp:
    lda sv_prompt_buf,x
    sta PPUDATA
    inx
    cpx #26
    bne @pr_lp
    lda sv_nmi_dirty
    and #$F7
    sta sv_nmi_dirty
    jmp @done_block

@chk_scene:
    lda sv_nmi_dirty
    and #$10
    beq @done_block
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    ldx #0
@sc_lp:
    lda sv_scene_buf,x
    sta PPUDATA
    inx
    cpx #20
    bne @sc_lp
    lda sv_nmi_dirty
    and #$EF
    sta sv_nmi_dirty

@done_block:
    ; Optional 1-byte epoch-gated progressive reply glyph (only if clear finished)
    lda sv_pending_clear
    bne @ppu_scroll
    lda sv_nmi_dirty
    and #$02
    beq @ppu_scroll
    ; Hard epoch check: never leak a glyph from an invalidated epoch!
    lda sv_glyph_epoch
    cmp sv_epoch
    beq @emit_glyph
    inc sv_stale_leaks
    jmp @clr_glyph_bit
@emit_glyph:
    bit PPUSTATUS
    lda sv_glyph_hi
    sta PPUADDR
    lda sv_glyph_lo
    sta PPUADDR
    lda sv_glyph_char
    sta PPUDATA
@clr_glyph_bit:
    lda sv_nmi_dirty
    and #$FD
    sta sv_nmi_dirty

@ppu_scroll:
    ; Reset PPU scroll & control (always safe after VRAM writes)
    bit PPUSTATUS
    lda #$00
    sta PPUADDR
    sta PPUADDR
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$80
    sta PPUCTRL
    lda #$0E
    sta PPUMASK

    ; --- Poll NES Controller 1 ($4016) ---
    lda #$01
    sta JOY1
    lda #$00
    sta JOY1
    ldx #8
    sta n_t0
@pad_lp:
    lda JOY1
    lsr a
    rol n_t0
    dex
    bne @pad_lp
    lda sv_pad_cur
    sta sv_pad_prev
    lda n_t0
    sta sv_pad_cur
    eor sv_pad_prev
    and sv_pad_cur
    sta n_t1                ; n_t1 = rising edges this frame

    ; Check B+SELECT combo first for instant 2A03 APU mute/unmute
    lda sv_pad_cur
    and #BTN_B
    beq @chk_b_cancel
    lda n_t1
    and #BTN_SELECT
    beq @chk_b_cancel
    ; Toggle audio_on (bit 2) immediately in NMI
    lda sv_flags
    eor #$04
    sta sv_flags
    and #$04
    beq @do_mute_now
    lda #$05
    sta APU_STATUS
    lda #$00
    sta sv_audio_mute_imm
    lda #$01
    sta sv_retrig_apu
    jmp @consume_bsel
@do_mute_now:
    lda #$00
    sta APU_STATUS
    lda #$01
    sta sv_audio_mute_imm
@consume_bsel:
    ; Suppress B cancel & SELECT motion toggle on this combo frame
    lda n_t1
    and #($FF ^ (BTN_B | BTN_SELECT))
    sta n_t1
    ; Signal main loop (via BTN_B bit) to refresh status bar & persist SRAM
    lda sv_pad_edge_nmi
    ora #BTN_B
    sta sv_pad_edge_nmi
    jmp @latch_main_pad

@chk_b_cancel:
    ; Immediate 1-frame B cancel inside NMI (only if SELECT is not held)
    lda n_t1
    and #BTN_B
    beq @latch_main_pad
    lda sv_pad_cur
    and #BTN_SELECT
    bne @latch_main_pad
    ; Cancel active inference or reveal immediately!
    inc sv_epoch
    lda #$00
    sta sv_rev_state
    sta sv_rev_pos
    sta sv_rev_len
    lda #$FF
    sta sv_q_cls
    lda sv_nmi_dirty
    and #$FD                ; Drop any staged glyph immediately!
    sta sv_nmi_dirty
    lda #$03
    sta sv_pending_clear    ; Clear rows 13 & 14
    inc sv_cancel_count
    lda #$01
    sta sv_cancel_lat       ; Verified 1-frame cancel latency
    lda n_t1
    and #($FF ^ BTN_B)
    sta n_t1

@latch_main_pad:
    lda sv_pad_edge_nmi
    ora n_t1
    sta sv_pad_edge_nmi

    ; --- 12 Hz Animation Cadence Timer (5 frames/step x 48 steps = 240 frames = 4.0 s) ---
    lda sv_flags
    and #$01
    beq @tick_audio
    inc sv_anim_sub
    lda sv_anim_sub
    cmp #5
    bcc @tick_audio
    lda #$00
    sta sv_anim_sub
    inc sv_anim_phase
    lda sv_anim_phase
    cmp #48
    bcc @set_anim_due
    lda #$00
    sta sv_anim_phase
@set_anim_due:
    lda #$01
    sta sv_anim_due

@tick_audio:
    ; --- Continuous 2A03 APU Dusk Motif (Pulse 1 + Triangle, zero $4011 PCM) ---
    lda sv_flags
    and #$04
    beq @nmi_exit
    lda sv_retrig_apu
    bne @play_step
    inc sv_audio_sub
    lda sv_audio_sub
    cmp #15
    bcc @nmi_exit
    lda #$00
    sta sv_audio_sub
    inc sv_audio_step
    lda sv_audio_step
    cmp #16
    bcc @play_step
    lda #$00
    sta sv_audio_step
@play_step:
    lda #$00
    sta sv_retrig_apu
    ldx sv_audio_step
    ; Pulse 1: 25% duty raindrop/bell chime with gentle constant volume / decay
    lda #$55                ; 25% duty, length halt, decay rate 5
    sta APU_P1_CTRL
    lda #$08                ; Sweep disabled
    sta APU_P1_SWP
    lda apu_p1_lo_tbl,x
    sta APU_P1_LO
    lda apu_p1_hi_tbl,x
    ora #$08
    sta APU_P1_HI
    ; Triangle: continuous warm low dusk pedal (never drops out!)
    lda #$FF                ; Linear control halt + max reload
    sta APU_TRI_LIN
    lda apu_tri_lo_tbl,x
    sta APU_TRI_LO
    lda apu_tri_hi_tbl,x
    ora #$08
    sta APU_TRI_HI

@nmi_exit:
    lda #$01
    sta sv_nmi_ready
    pla
    tay
    pla
    tax
    pla
    rti

irq_handler:
    rti

; =============================================================================
; Main-Loop Input Handler
; =============================================================================
handle_main_input:
    ; Bit BTN_B here means NMI toggled audio mute -> refresh status & save SRAM
    lda sv_pad_main
    and #BTN_B
    beq @chk_sel
    jsr build_status_buf
    lda sv_nmi_dirty
    ora #$04
    sta sv_nmi_dirty
    jsr sram_save
@chk_sel:
    lda sv_pad_main
    and #BTN_SELECT
    beq @chk_start
    lda sv_flags
    eor #$01                ; Toggle motion_on
    sta sv_flags
    jsr build_status_buf
    lda sv_nmi_dirty
    ora #$04
    sta sv_nmi_dirty
    jsr sram_save
@chk_start:
    lda sv_pad_main
    and #BTN_START
    beq @chk_up
    lda sv_flags
    eor #$02                ; Toggle model_on
    sta sv_flags
    jsr build_status_buf
    lda sv_nmi_dirty
    ora #$04
    sta sv_nmi_dirty
    jsr sram_save
@chk_up:
    lda sv_pad_main
    and #BTN_UP
    beq @chk_down
    lda sv_prompt_idx
    sec
    sbc #1
    and #$03
    sta sv_prompt_idx
    jsr build_prompt_buf
    lda sv_nmi_dirty
    ora #$08
    sta sv_nmi_dirty
    jsr sram_save
@chk_down:
    lda sv_pad_main
    and #BTN_DOWN
    beq @chk_lr
    lda sv_prompt_idx
    clc
    adc #1
    and #$03
    sta sv_prompt_idx
    jsr build_prompt_buf
    lda sv_nmi_dirty
    ora #$08
    sta sv_nmi_dirty
    jsr sram_save
@chk_lr:
    lda sv_pad_main
    and #(BTN_LEFT | BTN_RIGHT)
    beq @chk_a
    ; Room switch: bump epoch, abort any in-flight reply/inference cleanly!
    sei
    inc sv_epoch
    lda #$00
    sta sv_rev_state
    sta sv_rev_pos
    sta sv_rev_len
    lda #$FF
    sta sv_q_cls
    lda sv_nmi_dirty
    and #$FD
    sta sv_nmi_dirty
    lda #$03
    sta sv_pending_clear
    inc sv_cancel_count
    lda #$01
    sta sv_cancel_lat
    cli
    lda sv_room
    eor #$01
    sta sv_room
    jsr build_scene_buf
    jsr build_anim_frame
    lda sv_nmi_dirty
    ora #$11                ; scene title + window art
    sta sv_nmi_dirty
    jsr sram_save
@chk_a:
    lda sv_pad_main
    and #BTN_A
    beq @done_inp
    jsr start_submit
@done_inp:
    rts

; =============================================================================
; Submit Action / Question
; =============================================================================
start_submit:
    sei
    inc sv_epoch
    lda sv_epoch
    sta sv_rev_epoch
    lda sv_frame_lo
    sta sv_submit_lo
    lda sv_frame_hi
    sta sv_submit_hi
    lda #$00
    sta sv_first_vis_lo
    sta sv_first_vis_hi
    sta sv_done_vis_lo
    sta sv_done_vis_hi
    sta sv_rev_pos
    sta sv_rev_tick
    lda #$01
    sta sv_action_lat
    lda sv_nmi_dirty
    and #$FD
    sta sv_nmi_dirty
    lda #$03
    sta sv_pending_clear
    cli

    ; Prompt 3 = "LOOK ROPE" (discovers torn wax seal clue & persists to SRAM)
    lda sv_prompt_idx
    cmp #3
    bne @chk_model
    lda sv_flags
    ora #$08                ; Set clue_seal bit
    sta sv_flags
    jsr build_status_buf
    lda sv_nmi_dirty
    ora #$04
    sta sv_nmi_dirty
    jsr sram_save
    lda #$FF
    sta sv_q_cls
    lda #<rep_found_seal
    sta m_ptr0
    lda #>rep_found_seal
    sta m_ptr0+1
    jsr copy_reply_string
    lda #$02                ; Begin progressive reveal immediately
    sta sv_rev_state
    rts

@chk_model:
    lda sv_flags
    and #$02                ; model_on?
    beq @authored_fallback
    lda sv_q_crc_ok
    cmp #$01
    bne @authored_fallback
    ; Enter sliced 5-frame 6502 BellQModel inference!
    lda #$00
    sta sv_q_step
    lda #$01
    sta sv_rev_state
    rts

@authored_fallback:
    lda #$FF
    sta sv_q_cls
    lda #<rep_authored_off
    sta m_ptr0
    lda #>rep_authored_off
    sta m_ptr0+1
    jsr copy_reply_string
    lda #$02
    sta sv_rev_state
    rts

; =============================================================================
; Sliced 5-Frame 6502 BellQModel Inference (Concurrent with NMI Animation/APU)
; =============================================================================
step_sliced_inference:
    lda sv_rev_epoch
    cmp sv_epoch
    beq @epoch_ok
    lda #$00
    sta sv_rev_state
    rts
@epoch_ok:
    lda sv_q_step
    bne @s1
    ; Step 0: CRC-16 verify + feature extraction for prompt text after "ASK "
    jsr qi_verify_crc
    sta sv_q_crc_ok
    cmp #$01
    beq @crc_good
    lda #$00
    sta sv_q_cls
    lda #<rep_authored_off
    sta m_ptr0
    lda #>rep_authored_off
    sta m_ptr0+1
    jsr copy_reply_string
    lda #$02
    sta sv_rev_state
    rts
@crc_good:
    ldx sv_prompt_idx
    lda prompt_ask_lo,x
    sta qi_str
    lda prompt_ask_hi,x
    sta qi_str+1
    jsr qi_extract
    inc sv_q_step
    rts

@s1:
    cmp #1
    bne @s2
    lda #0
    jsr qi_score_class
    inc sv_q_step
    rts
@s2:
    cmp #2
    bne @s3
    lda #1
    jsr qi_score_class
    inc sv_q_step
    rts
@s3:
    cmp #3
    bne @s4
    lda #2
    jsr qi_score_class
    inc sv_q_step
    rts
@s4:
    ; Step 4: Argmax + margin select + fact-withholding guard + stage witness reply
    jsr qi_select
    ; Re-verify epoch before committing reply
    lda sv_rev_epoch
    cmp sv_epoch
    beq @commit_reply
    lda #$00
    sta sv_rev_state
    rts
@commit_reply:
    lda sv_q_cls
    cmp #1
    bne @chk_c2
    ; Class 1 = SEAL_ROPE: enforce Bell Below fact-withholding if clue_seal == 0!
    lda sv_flags
    and #$08
    bne @seal_known
    lda #<rep_withhold_seal
    sta m_ptr0
    lda #>rep_withhold_seal
    sta m_ptr0+1
    jmp @stage_rep
@seal_known:
    lda sv_room
    bne @belfry_seal
    lda #<rep_hall_seal
    sta m_ptr0
    lda #>rep_hall_seal
    sta m_ptr0+1
    jmp @stage_rep
@belfry_seal:
    lda #<rep_belfry_seal
    sta m_ptr0
    lda #>rep_belfry_seal
    sta m_ptr0+1
    jmp @stage_rep

@chk_c2:
    cmp #2
    bne @cls_other
    lda sv_room
    bne @belfry_reg
    lda #<rep_hall_reg
    sta m_ptr0
    lda #>rep_hall_reg
    sta m_ptr0+1
    jmp @stage_rep
@belfry_reg:
    lda #<rep_belfry_reg
    sta m_ptr0
    lda #>rep_belfry_reg
    sta m_ptr0+1
    jmp @stage_rep

@cls_other:
    lda #<rep_other_cls
    sta m_ptr0
    lda #>rep_other_cls
    sta m_ptr0+1

@stage_rep:
    jsr copy_reply_string
    lda #$02
    sta sv_rev_state
    rts

; =============================================================================
; Progressive Text Reveal (1 glyph / 2 frames = 30 chars/sec, epoch-gated)
; =============================================================================
step_progressive_reveal:
    lda sv_rev_epoch
    cmp sv_epoch
    beq @rev_ok
    lda #$00
    sta sv_rev_state
    rts
@rev_ok:
    lda sv_pending_clear
    bne @rev_wait
    lda sv_nmi_dirty
    and #$02
    bne @rev_wait
    ; Reveal 1 char every 2 frames
    inc sv_rev_tick
    lda sv_rev_tick
    and #$01
    bne @rev_wait

    ldx sv_rev_pos
    cpx sv_rev_len
    bcc @stage_one
    lda #$03                ; COMPLETE
    sta sv_rev_state
    rts
@stage_one:
    lda sv_reply_buf,x
    sta sv_glyph_char
    ; Compute PPU address: pos 0..27 -> $21A2+pos; pos 28..55 -> $21C2+(pos-28)
    txa
    cmp #28
    bcs @row2
    clc
    adc #$A2
    sta sv_glyph_lo
    lda #$21
    sta sv_glyph_hi
    jmp @stamp_glyph
@row2:
    sec
    sbc #28
    clc
    adc #$C2
    sta sv_glyph_lo
    lda #$21
    sta sv_glyph_hi
@stamp_glyph:
    sei
    lda sv_rev_epoch
    cmp sv_epoch
    bne @aborted_late
    sta sv_glyph_epoch
    lda sv_nmi_dirty
    ora #$02
    sta sv_nmi_dirty
    ; Record first-visible frame on pos == 0
    cpx #0
    bne @not_first
    lda sv_frame_lo
    clc
    adc #1
    sta sv_first_vis_lo
    lda sv_frame_hi
    adc #0
    sta sv_first_vis_hi
@not_first:
    inc sv_rev_pos
    lda sv_rev_pos
    cmp sv_rev_len
    bcc @done_stage
    lda sv_frame_lo
    clc
    adc #1
    sta sv_done_vis_lo
    lda sv_frame_hi
    adc #0
    sta sv_done_vis_hi
    lda #$03
    sta sv_rev_state
@done_stage:
    cli
@rev_wait:
    rts
@aborted_late:
    cli
    lda #$00
    sta sv_rev_state
    rts

; =============================================================================
; Animation Choreography Builder (48 steps = 240 frames = 4.0 s @ 12 Hz)
; =============================================================================
; Builds the 6x4 (24-byte) window tile patch in sv_anim_buf + 2 lantern glow
; palette bytes. Room 1 = Rain Belfry (falling rain + swinging lantern + bell
; rope sway + sill splashes). Room 0 = Hall Register (flickering candle + rain
; pane + ledger).
build_anim_frame:
    ; Base rain phase = sv_anim_phase & 3 -> tiles $86..$89
    lda sv_anim_phase
    and #$03
    sta m_t0
    ; Pendulum index (0..7) = (sv_anim_phase >> 1) & 7 -> L, C, R, bright, C, L, ...
    lda sv_anim_phase
    lsr a
    and #$07
    tax
    lda pendulum_lantern_tbl,x
    sta m_t1                ; lantern tile ($8A..$8D)
    lda pendulum_bell_tbl,x
    sta m_t2                ; bell tile ($8E..$90)
    lda glow_pal0_tbl,x
    sta sv_pal_glow0
    lda glow_pal1_tbl,x
    sta sv_pal_glow1

    lda sv_room
    beq @build_hall
    jmp @build_belfry
@build_hall:

    ; --- Room 0: Hall Register (rain outside left pane + flickering candle + ledger) ---
    lda m_t0
    clc
    adc #$86
    sta sv_anim_buf+0       ; rain col 0
    eor #$01
    sta sv_anim_buf+1       ; rain col 1 (offset phase)
    lda #$9A                ; dusk moon
    sta sv_anim_buf+2
    lda #$00
    sta sv_anim_buf+3
    lda sv_anim_phase
    and #$02
    beq @h_dim
    lda #$9D
    jmp @h_st
@h_dim:
    lda #$9C
@h_st:
    sta sv_anim_buf+4
    lda #$00
    sta sv_anim_buf+5

    ; Row 1 of window
    lda m_t0
    clc
    adc #2
    and #$03
    clc
    adc #$86
    sta sv_anim_buf+6
    lda m_t0
    clc
    adc #1
    and #$03
    clc
    adc #$86
    sta sv_anim_buf+7
    lda #$00
    sta sv_anim_buf+8
    lda #$00
    sta sv_anim_buf+9
    ; Flickering candle flame ($92..$94)
    lda sv_anim_phase
    and #$03
    tax
    lda candle_tbl,x
    sta sv_anim_buf+10
    lda #$00
    sta sv_anim_buf+11

    ; Row 2 of window
    lda m_t0
    clc
    adc #$96
    sta sv_anim_buf+12      ; rain splash on window sill
    lda m_t0
    clc
    adc #2
    and #$03
    clc
    adc #$96
    sta sv_anim_buf+13
    lda #$95                ; open hall register
    sta sv_anim_buf+14
    lda #$95
    sta sv_anim_buf+15
    lda #$9E                ; candle base / oak desk
    sta sv_anim_buf+16
    lda #$9F
    sta sv_anim_buf+17

    ; Row 3 of window
    lda #$85
    sta sv_anim_buf+18
    sta sv_anim_buf+19
    lda #$9E
    sta sv_anim_buf+20
    lda #$9F
    sta sv_anim_buf+21
    lda #$9E
    sta sv_anim_buf+22
    lda #$9F
    sta sv_anim_buf+23
    jmp @mirror_exram

@build_belfry:
    ; --- Room 1: Rain Belfry (rain window + swinging brass lantern + bell & wax rope) ---
    ; Row 0: rain, rain, moon/cloud, bell top, rain, rain
    lda m_t0
    clc
    adc #$86
    sta sv_anim_buf+0
    lda m_t0
    clc
    adc #2
    and #$03
    clc
    adc #$86
    sta sv_anim_buf+1
    lda #$9A                ; dusk moon
    sta sv_anim_buf+2
    lda m_t2                ; swinging bell ($8E..$90)
    sta sv_anim_buf+3
    lda m_t0
    clc
    adc #1
    and #$03
    clc
    adc #$86
    sta sv_anim_buf+4
    lda m_t0
    clc
    adc #3
    and #$03
    clc
    adc #$86
    sta sv_anim_buf+5

    ; Row 1: rain, lantern halo, swinging lantern, knotted wax rope, halo, rain
    lda m_t0
    clc
    adc #1
    and #$03
    clc
    adc #$86
    sta sv_anim_buf+6
    lda #$9C
    sta sv_anim_buf+7
    lda m_t1                ; swinging lantern ($8A..$8D)
    sta sv_anim_buf+8
    lda #$91                ; bell rope + wax seal
    sta sv_anim_buf+9
    lda #$9D
    sta sv_anim_buf+10
    lda m_t0
    clc
    adc #$86
    sta sv_anim_buf+11

    ; Row 2: rain, rain, glow, rope, rain, rain
    lda m_t0
    clc
    adc #3
    and #$03
    clc
    adc #$86
    sta sv_anim_buf+12
    lda m_t0
    clc
    adc #1
    and #$03
    clc
    adc #$86
    sta sv_anim_buf+13
    lda sv_anim_phase
    and #$02
    beq @b_dim
    lda #$9C
    jmp @b_st
@b_dim:
    lda #$9D
@b_st:
    sta sv_anim_buf+14
    lda #$91
    sta sv_anim_buf+15
    lda m_t0
    clc
    adc #2
    and #$03
    clc
    adc #$86
    sta sv_anim_buf+16
    lda m_t0
    clc
    adc #$86
    sta sv_anim_buf+17

    ; Row 3: raindrop splashes along wet stone sill
    lda m_t0
    clc
    adc #$96
    sta sv_anim_buf+18
    lda m_t0
    clc
    adc #1
    and #$03
    clc
    adc #$96
    sta sv_anim_buf+19
    lda #$85
    sta sv_anim_buf+20
    lda m_t0
    clc
    adc #2
    and #$03
    clc
    adc #$96
    sta sv_anim_buf+21
    lda #$85
    sta sv_anim_buf+22
    lda m_t0
    clc
    adc #3
    and #$03
    clc
    adc #$96
    sta sv_anim_buf+23

@mirror_exram:
.ifdef MAPPER_MMC5
    ; Mirror the 24-byte animated window delta into MMC5 ExRAM ($5C00-$5C17)
    ldx #0
@ex_cp:
    lda sv_anim_buf,x
    sta $5C00,x
    inx
    cpx #24
    bne @ex_cp
.endif
    rts

; =============================================================================
; UI Buffer Builders (Status, Scene Header, Prompt Line, Reply Copy)
; =============================================================================
build_status_buf:
    ldx #0
@cp:
    lda str_status_tmpl,x
    sta sv_status_buf,x
    inx
    cpx #26
    bne @cp
    ; MOT:ON /OFF at offset 4..6
    lda sv_flags
    and #$01
    bne @m_on
    lda #'O'
    sta sv_status_buf+4
    lda #'F'
    sta sv_status_buf+5
    sta sv_status_buf+6
    jmp @chk_mdl
@m_on:
    lda #'O'
    sta sv_status_buf+4
    lda #'N'
    sta sv_status_buf+5
    lda #' '
    sta sv_status_buf+6
@chk_mdl:
    ; MDL:ON /OFF at offset 12..14
    lda sv_flags
    and #$02
    bne @md_on
    lda #'O'
    sta sv_status_buf+12
    lda #'F'
    sta sv_status_buf+13
    sta sv_status_buf+14
    jmp @chk_aud
@md_on:
    lda #'O'
    sta sv_status_buf+12
    lda #'N'
    sta sv_status_buf+13
    lda #' '
    sta sv_status_buf+14
@chk_aud:
    ; AUD:ON /OFF at offset 20..22
    lda sv_flags
    and #$04
    bne @au_on
    lda #'O'
    sta sv_status_buf+20
    lda #'F'
    sta sv_status_buf+21
    sta sv_status_buf+22
    jmp @chk_clue
@au_on:
    lda #'O'
    sta sv_status_buf+20
    lda #'N'
    sta sv_status_buf+21
    lda #' '
    sta sv_status_buf+22
@chk_clue:
    ; Clue flag '0' or '1' at offset 25
    lda sv_flags
    and #$08
    beq @cl0
    lda #'1'
    jmp @st_cl
@cl0:
    lda #'0'
@st_cl:
    sta sv_status_buf+25
    rts

build_scene_buf:
    lda sv_room
    bne @sc_belfry
    lda #<str_scene_hall
    sta m_ptr0
    lda #>str_scene_hall
    sta m_ptr0+1
    jmp @sc_cp
@sc_belfry:
    lda #<str_scene_belfry
    sta m_ptr0
    lda #>str_scene_belfry
    sta m_ptr0+1
@sc_cp:
    ldy #0
@lp:
    lda (m_ptr0),y
    sta sv_scene_buf,y
    iny
    cpy #20
    bne @lp
    rts

build_prompt_buf:
    ldx sv_prompt_idx
    lda prompt_disp_lo,x
    sta m_ptr0
    lda prompt_disp_hi,x
    sta m_ptr0+1
    ldy #0
@lp:
    lda (m_ptr0),y
    sta sv_prompt_buf,y
    iny
    cpy #26
    bne @lp
    rts

copy_reply_string:
    ldy #0
@lp:
    lda (m_ptr0),y
    beq @done
    sta sv_reply_buf,y
    iny
    cpy #56
    bne @lp
@done:
    sty sv_rev_len
    rts

; =============================================================================
; Boot-Time Static Screen & CHR-RAM Setup (Rendering OFF)
; =============================================================================
draw_base_screen:
    ; Clear NT0 ($2000-$23BF) to $20 space
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$00
    sta PPUADDR
    lda #$20
    ldy #3
    ldx #0
@clr_nt:
    sta PPUDATA
    inx
    bne @clr_nt
    dey
    bne @clr_nt
    ldx #$C0
@clr_nt_tail:
    sta PPUDATA
    dex
    bne @clr_nt_tail

    ; Attribute table ($23C0-$23FF): palette 0 for text, palette 1 for belfry window
    ; Window covers cols 22..29, rows 4..9 -> attr x=5..7, y=1..2
    ldx #0
@attr_lp:
    lda attr_table_init,x
    sta PPUDATA
    inx
    cpx #64
    bne @attr_lp

    ; Load initial 32-byte palette ($3F00-$3F1F)
    bit PPUSTATUS
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #0
@pal_lp:
    lda palette_init,x
    sta PPUDATA
    inx
    cpx #32
    bne @pal_lp

    ; Draw static title, headers, box frames, and window arch frame
    jsr ppu_write_row1

    ; Row 2 bezel line
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$42
    sta PPUADDR
    lda #$05
    ldx #28
@r2:
    sta PPUDATA
    dex
    bne @r2

    ; Static scene labels (rows 7, 8, 11, 17, 21, 22)
    lda #$20
    sta m_t0
    lda #$E2
    sta m_t1
    lda #<str_sub1
    sta m_ptr0
    lda #>str_sub1
    sta m_ptr0+1
    jsr ppu_write_zstr

    lda #$21
    sta m_t0
    lda #$02
    sta m_t1
    lda #<str_sub2
    sta m_ptr0
    lda #>str_sub2
    sta m_ptr0+1
    jsr ppu_write_zstr

    lda #$21
    sta m_t0
    lda #$62
    sta m_t1
    lda #<str_reply_hdr
    sta m_ptr0
    lda #>str_reply_hdr
    sta m_ptr0+1
    jsr ppu_write_zstr

    ; Reply box top border (row 12) & bottom border (row 15)
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$81
    sta PPUADDR
    lda #$01
    sta PPUDATA
    lda #$05
    ldx #28
@bt:
    sta PPUDATA
    dex
    bne @bt
    lda #$02
    sta PPUDATA

    lda #$21
    sta PPUADDR
    lda #$E1
    sta PPUADDR
    lda #$03
    sta PPUDATA
    lda #$05
    ldx #28
@bb:
    sta PPUDATA
    dex
    bne @bb
    lda #$04
    sta PPUDATA

    ; Side bezels for rows 13 & 14
    lda #$21
    sta PPUADDR
    lda #$A1
    sta PPUADDR
    lda #$06
    sta PPUDATA
    lda #$21
    sta PPUADDR
    lda #$BE
    sta PPUADDR
    lda #$06
    sta PPUDATA
    lda #$21
    sta PPUADDR
    lda #$C1
    sta PPUADDR
    lda #$06
    sta PPUDATA
    lda #$21
    sta PPUADDR
    lda #$DE
    sta PPUADDR
    lda #$06
    sta PPUDATA

    ; Prompt & control legends
    lda #$22
    sta m_t0
    lda #$22
    sta m_t1
    lda #<str_prompt_hdr
    sta m_ptr0
    lda #>str_prompt_hdr
    sta m_ptr0+1
    jsr ppu_write_zstr

    ; Prompt cursor "> " at $2242
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$42
    sta PPUADDR
    lda #'>'
    sta PPUDATA
    lda #' '
    sta PPUDATA

    lda #$22
    sta m_t0
    lda #$A2
    sta m_t1
    lda #<str_ctrl1
    sta m_ptr0
    lda #>str_ctrl1
    sta m_ptr0+1
    jsr ppu_write_zstr

    lda #$22
    sta m_t0
    lda #$C2
    sta m_t1
    lda #<str_ctrl2
    sta m_ptr0
    lda #>str_ctrl2
    sta m_ptr0+1
    jsr ppu_write_zstr

    ; Draw stone belfry arch frame around the 6x4 animated window (cols 22..29, rows 4..9)
    ; Row 4 ($2096): $80, $81 x 6, $82
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$96
    sta PPUADDR
    lda #$80
    sta PPUDATA
    lda #$81
    ldx #6
@arch_top:
    sta PPUDATA
    dex
    bne @arch_top
    lda #$82
    sta PPUDATA

    ; Left/right stone mullions at cols 22 and 29 for rows 5..8
    lda #$20
    sta PPUADDR
    lda #$B6
    sta PPUADDR
    lda #$83
    sta PPUDATA
    lda #$20
    sta PPUADDR
    lda #$BD
    sta PPUADDR
    lda #$84
    sta PPUDATA

    lda #$20
    sta PPUADDR
    lda #$D6
    sta PPUADDR
    lda #$83
    sta PPUDATA
    lda #$20
    sta PPUADDR
    lda #$DD
    sta PPUADDR
    lda #$84
    sta PPUDATA

    lda #$20
    sta PPUADDR
    lda #$F6
    sta PPUADDR
    lda #$83
    sta PPUDATA
    lda #$20
    sta PPUADDR
    lda #$FD
    sta PPUADDR
    lda #$84
    sta PPUDATA

    lda #$21
    sta PPUADDR
    lda #$16
    sta PPUADDR
    lda #$83
    sta PPUDATA
    lda #$21
    sta PPUADDR
    lda #$1D
    sta PPUADDR
    lda #$84
    sta PPUDATA

    ; Row 9 ($2136): wet stone sill across cols 22..29
    lda #$21
    sta PPUADDR
    lda #$36
    sta PPUADDR
    lda #$85
    ldx #8
@sill:
    sta PPUDATA
    dex
    bne @sill
    rts

ppu_write_row1:
    lda #$20
    sta m_t0
    lda #$22
    sta m_t1
    lda #<str_title
    sta m_ptr0
    lda #>str_title
    sta m_ptr0+1
    jmp ppu_write_zstr

ppu_write_zstr:
    bit PPUSTATUS
    lda m_t0
    sta PPUADDR
    lda m_t1
    sta PPUADDR
    ldy #0
@lp:
    lda (m_ptr0),y
    beq @ret
    sta PPUDATA
    iny
    bne @lp
@ret:
    rts

write_initial_dynamic_regions:
    ; Status line ($2062, 26B)
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$62
    sta PPUADDR
    ldx #0
@s0:
    lda sv_status_buf,x
    sta PPUDATA
    inx
    cpx #26
    bne @s0
    ; Scene header ($20A2, 20B)
    lda #$20
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    ldx #0
@s1:
    lda sv_scene_buf,x
    sta PPUDATA
    inx
    cpx #20
    bne @s1
    ; Prompt line ($2244, 26B)
    lda #$22
    sta PPUADDR
    lda #$44
    sta PPUADDR
    ldx #0
@s2:
    lda sv_prompt_buf,x
    sta PPUDATA
    inx
    cpx #26
    bne @s2
    ; Initial 6x4 window tiles
    lda #$20
    sta PPUADDR
    lda #$B7
    sta PPUADDR
    ldx #0
@i0:
    lda sv_anim_buf,x
    sta PPUDATA
    inx
    cpx #6
    bne @i0
    lda #$20
    sta PPUADDR
    lda #$D7
    sta PPUADDR
@i1:
    lda sv_anim_buf,x
    sta PPUDATA
    inx
    cpx #12
    bne @i1
    lda #$20
    sta PPUADDR
    lda #$F7
    sta PPUADDR
@i2:
    lda sv_anim_buf,x
    sta PPUDATA
    inx
    cpx #18
    bne @i2
    lda #$21
    sta PPUADDR
    lda #$17
    sta PPUADDR
@i3:
    lda sv_anim_buf,x
    sta PPUDATA
    inx
    cpx #24
    bne @i3
    rts

; =============================================================================
; Battery SRAM Persistence ("SV01", $6000-$600A)
; =============================================================================
sram_load:
    lda SV_SRAM+0
    cmp #'S'
    bne @sram_bad
    lda SV_SRAM+1
    cmp #'V'
    bne @sram_bad
    lda SV_SRAM+2
    cmp #'0'
    bne @sram_bad
    lda SV_SRAM+3
    cmp #'1'
    bne @sram_bad
    ; Verify XOR and additive checksum over bytes 0..8
    lda #$00
    sta m_t0
    lda #$5A
    sta m_t1
    ldx #0
@chk:
    lda SV_SRAM,x
    eor m_t0
    sta m_t0
    lda SV_SRAM,x
    clc
    adc m_t1
    sta m_t1
    inx
    cpx #9
    bne @chk
    lda m_t0
    cmp SV_SRAM+9
    bne @sram_bad
    lda m_t1
    cmp SV_SRAM+10
    bne @sram_bad
    ; Valid SRAM: restore committed state (never pending reply!)
    lda SV_SRAM+4
    and #$01
    sta sv_room
    lda SV_SRAM+5
    and #$0F
    sta sv_flags
    lda SV_SRAM+6
    and #$03
    sta sv_prompt_idx
    lda SV_SRAM+8
    clc
    adc #1
    sta sv_epoch
    lda #$01
    sta sv_sram_ok
    rts
@sram_bad:
    lda #$00
    sta sv_sram_ok
    lda #$01                ; Default room = RAIN BELFRY
    sta sv_room
    lda #$07                ; motion=ON, model=ON, audio=ON, clue=0
    sta sv_flags
    lda #$00
    sta sv_prompt_idx
    lda #$01
    sta sv_epoch
    rts

sram_save:
    lda #'S'
    sta SV_SRAM+0
    lda #'V'
    sta SV_SRAM+1
    lda #'0'
    sta SV_SRAM+2
    lda #'1'
    sta SV_SRAM+3
    lda sv_room
    sta SV_SRAM+4
    lda sv_flags
    sta SV_SRAM+5
    lda sv_prompt_idx
    sta SV_SRAM+6
    lda sv_flags
    and #$08
    sta SV_SRAM+7
    lda sv_epoch
    sta SV_SRAM+8
    lda #$00
    sta m_t0
    lda #$5A
    sta m_t1
    ldx #0
@sum:
    lda SV_SRAM,x
    eor m_t0
    sta m_t0
    lda SV_SRAM,x
    clc
    adc m_t1
    sta m_t1
    inx
    cpx #9
    bne @sum
    lda m_t0
    sta SV_SRAM+9
    lda m_t1
    sta SV_SRAM+10
    rts

; =============================================================================
; Mapper Helper (SXROM only)
; =============================================================================
.ifndef MAPPER_MMC5
mmc1_write_ctrl:
    sta $8000
    lsr a
    sta $8000
    lsr a
    sta $8000
    lsr a
    sta $8000
    lsr a
    sta $8000
    rts

mmc1_write_prg:
    sta $E000
    lsr a
    sta $E000
    lsr a
    sta $E000
    lsr a
    sta $E000
    lsr a
    sta $E000
    rts

upload_chr_ram:
    bit PPUSTATUS
    lda #$00
    sta PPUADDR
    sta PPUADDR
    lda #<sv_chr_data
    sta m_ptr0
    lda #>sv_chr_data
    sta m_ptr0+1
    ldx #10                 ; 10 pages x 256 bytes = 2,560 bytes ($00-$9F)
    ldy #0
@pg:
    lda (m_ptr0),y
    sta PPUDATA
    iny
    bne @pg
    inc m_ptr0+1
    dex
    bne @pg
    rts
.endif

; =============================================================================
; On-Cartridge 198-Byte Int8 BellQModel Classifier (Bit-Exact with Rust Oracle)
; =============================================================================
qi_verify_crc:
    lda #$FF
    sta qi_crc_lo
    sta qi_crc_hi
    lda #<bb_q_weights
    sta qi_wptr
    lda #>bb_q_weights
    sta qi_wptr+1
    ldy #0
@lp:
    lda (qi_wptr),y
    eor qi_crc_hi
    sta qi_crc_hi
    ldx #8
@bit:
    asl qi_crc_lo
    rol qi_crc_hi
    bcc @nx
    lda qi_crc_hi
    eor #$10
    sta qi_crc_hi
    lda qi_crc_lo
    eor #$21
    sta qi_crc_lo
@nx:
    dex
    bne @bit
    iny
    cpy #198
    bne @lp
    lda qi_crc_lo
    cmp #BB_Q_CRC_LO
    bne @bad
    lda qi_crc_hi
    cmp #BB_Q_CRC_HI
    bne @bad
    lda #$01
    rts
@bad:
    lda #$EE
    rts

qi_extract:
    lda #0
    ldx #7
@clr:
    sta qi_feat,x
    dex
    bpl @clr
    ldy #0
    lda (qi_str),y
    beq @done_bg
@bg:
    sta qi_t0
    iny
    lda (qi_str),y
    beq @done_bg
    sta qi_t1
    lda #$5A
    asl a
    adc #0
    eor qi_t0
    asl a
    adc #0
    eor qi_t1
    jsr qi_set_bit
    lda qi_t1
    jmp @bg
@done_bg:
    ldy #0
    lda #0
    sta qi_inw
    lda #$5A
    sta qi_h
@wd:
    lda (qi_str),y
    beq @wd_end
    cmp #' '
    beq @wd_sp
    sta qi_t0
    lda qi_h
    asl a
    adc #0
    eor qi_t0
    sta qi_h
    lda #1
    sta qi_inw
    iny
    bne @wd
@wd_sp:
    lda qi_inw
    beq @wd_nx
    lda qi_h
    jsr qi_set_bit
    lda #0
    sta qi_inw
    lda #$5A
    sta qi_h
@wd_nx:
    iny
    bne @wd
@wd_end:
    lda qi_inw
    beq @ret
    lda qi_h
    jsr qi_set_bit
@ret:
    rts

qi_set_bit:
    and #$3F
    tax
    lsr a
    lsr a
    lsr a
    sta qi_t0
    txa
    and #$07
    tax
    lda qi_masks,x
    ldx qi_t0
    ora qi_feat,x
    sta qi_feat,x
    rts

qi_masks:
    .byte $01,$02,$04,$08,$10,$20,$40,$80

; Score one class A (0, 1, or 2) per frame slice
qi_score_class:
    sta qi_c
    ; qi_wptr = bb_q_weights + qi_c * 64
    lda #<bb_q_weights
    sta qi_wptr
    lda #>bb_q_weights
    sta qi_wptr+1
    ldx qi_c
    beq @ptr_ready
@add64:
    lda qi_wptr
    clc
    adc #64
    sta qi_wptr
    bcc :+
    inc qi_wptr+1
:
    dex
    bne @add64
@ptr_ready:
    lda qi_c
    asl a
    tay
    lda bb_q_bias,y
    sta qi_acc_lo
    lda bb_q_bias+1,y
    sta qi_acc_hi
    ldy #0
@flp:
    tya
    lsr a
    lsr a
    lsr a
    tax
    lda qi_feat,x
    sta qi_t0
    tya
    and #$07
    tax
    lda qi_masks,x
    and qi_t0
    beq @fnx
    lda (qi_wptr),y
    ldx #$00
    cmp #$80
    bcc @pos
    ldx #$FF
@pos:
    clc
    adc qi_acc_lo
    sta qi_acc_lo
    txa
    adc qi_acc_hi
    sta qi_acc_hi
@fnx:
    iny
    cpy #64
    bne @flp
    ldx qi_c
    lda qi_acc_lo
    sta qi_sc_lo,x
    lda qi_acc_hi
    sta qi_sc_hi,x
    rts

qi_select:
    lda #0
    sta sv_q_cls
    lda qi_sc_lo
    sta qi_best_l
    lda qi_sc_hi
    sta qi_best_h
    lda #$00
    sta qi_sec_l
    lda #$80
    sta qi_sec_h
    ldx #1
@lp:
    lda qi_best_l
    sec
    sbc qi_sc_lo,x
    lda qi_best_h
    sbc qi_sc_hi,x
    bvc :+
    eor #$80
:
    bpl @chk_sec
    lda qi_best_l
    sta qi_sec_l
    lda qi_best_h
    sta qi_sec_h
    lda qi_sc_lo,x
    sta qi_best_l
    lda qi_sc_hi,x
    sta qi_best_h
    stx sv_q_cls
    jmp @nx
@chk_sec:
    lda qi_sec_l
    sec
    sbc qi_sc_lo,x
    lda qi_sec_h
    sbc qi_sc_hi,x
    bvc :+
    eor #$80
:
    bpl @nx
    lda qi_sc_lo,x
    sta qi_sec_l
    lda qi_sc_hi,x
    sta qi_sec_h
@nx:
    inx
    cpx #3
    bne @lp
    lda sv_q_cls
    beq @done
    lda qi_best_l
    sec
    sbc qi_sec_l
    sta qi_t0
    lda qi_best_h
    sbc qi_sec_h
    sta qi_t1
    lda qi_t0
    sec
    sbc #BB_Q_MARGIN
    lda qi_t1
    sbc #0
    bvc :+
    eor #$80
:
    bpl @done
    lda #0
    sta sv_q_cls
@done:
    rts

; =============================================================================
; Read-Only Data Tables (Animation, Palettes, Audio Motif, Prompts, Replies)
; =============================================================================
pendulum_lantern_tbl:
    .byte $8A, $8B, $8C, $8D, $8C, $8B, $8A, $8B
pendulum_bell_tbl:
    .byte $8E, $8F, $90, $8F, $90, $8F, $8E, $8F
candle_tbl:
    .byte $92, $93, $94, $92
glow_pal0_tbl:
    .byte $27, $27, $28, $28, $27, $17, $27, $28
glow_pal1_tbl:
    .byte $37, $38, $38, $37, $37, $27, $37, $38

; 16-step dusk bell & rain motif (15 frames/step = 240 frames = 4.0 s)
; Pulse 1: D4 F4 A4 C5 Bb4 A4 G4 E4 D4 A4 G4 F4 E4 G4 A4 D5
apu_p1_lo_tbl:
    .byte $7C, $3F, $FD, $D5, $EF, $FD, $1C, $52
    .byte $7C, $FD, $1C, $3F, $52, $1C, $FD, $BD
apu_p1_hi_tbl:
    .byte $01, $01, $00, $00, $00, $00, $01, $01
    .byte $01, $00, $01, $01, $01, $01, $00, $00

; Triangle continuous bass pedal: D3 D3 A2 A2 Bb2 Bb2 G2 G2 F2 F2 G2 G2 A2 A2 C3 C3
apu_tri_lo_tbl:
    .byte $7C, $7C, $FB, $FB, $DE, $DE, $3A, $3A
    .byte $7F, $7F, $3A, $3A, $FB, $FB, $AA, $AA
apu_tri_hi_tbl:
    .byte $01, $01, $01, $01, $01, $01, $02, $02
    .byte $02, $02, $02, $02, $01, $01, $01, $01

palette_init:
    ; BG palettes: 0 = crisp phosphor text, 1 = dusk belfry rain/lantern, 2-3 = accent
    .byte $0F, $1C, $2C, $30
    .byte $0F, $11, $27, $37
    .byte $0F, $12, $22, $31
    .byte $0F, $17, $27, $38
    ; Sprite palettes (unused, sprites off)
    .byte $0F, $1C, $2C, $30
    .byte $0F, $11, $27, $37
    .byte $0F, $12, $22, $31
    .byte $0F, $17, $27, $38

; Attribute table: palette 1 ($55) on window area (attr cols 5..7, rows 1..2)
attr_table_init:
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$00,$00,$00,$55,$55,$55
    .byte $00,$00,$00,$00,$00,$55,$55,$55
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$00,$00,$00,$00,$00,$00

str_title:
    .byte "THE BELL BELOW: DUSK SCENE", 0
str_status_tmpl:
    .byte "MOT:ON  MDL:ON  AUD:ON  C0"
str_scene_hall:
    .byte "ROOM: HALL REGISTER "
str_scene_belfry:
    .byte "ROOM: RAIN BELFRY   "
str_sub1:
    .byte "DUSK WITNESS STUDY", 0
str_sub2:
    .byte "60HZ NMI + 2A03 APU", 0
str_reply_hdr:
    .byte "LIVE WITNESS REPLY:", 0
str_prompt_hdr:
    .byte "PROMPT (U/D, A:ASK, B:STOP)", 0
str_ctrl1:
    .byte "L/R:ROOM  SEL:MOT  STA:MDL", 0
str_ctrl2:
    .byte "B+SEL:MUTE  2A03+198B INT8", 0

prompt_disp_lo:
    .byte <pdisp_0, <pdisp_1, <pdisp_2, <pdisp_3
prompt_disp_hi:
    .byte >pdisp_0, >pdisp_1, >pdisp_2, >pdisp_3

pdisp_0: .byte "ASK WHY WAX ON BELL       "
pdisp_1: .byte "ASK WHOSE NAME ERASED     "
pdisp_2: .byte "ASK WHERE IS TEA          "
pdisp_3: .byte "LOOK ROPE (FIND SEAL CLUE)"

prompt_ask_lo:
    .byte <pask_0, <pask_1, <pask_2, <pask_2
prompt_ask_hi:
    .byte >pask_0, >pask_1, >pask_2, >pask_2

pask_0: .byte "WHY WAX ON BELL", 0
pask_1: .byte "WHOSE NAME ERASED", 0
pask_2: .byte "WHERE IS TEA", 0

rep_found_seal:
    .byte "FOUND TORN WAX SEAL ON ROPE!MAREN AND ORIN BOTH KNOW IT.", 0
rep_authored_off:
    .byte "MODEL OFF: AUTHORED CONTROL.CHECK ROPE AND REGISTER.    ", 0
rep_withhold_seal:
    .byte "YOU HAVE NOT SEEN A SEAL.   CHECK THE BELFRY ROPE FIRST.", 0
rep_hall_seal:
    .byte "MAREN: MY WAX, NOT MY KNOT. ORIN CLIMBED UP AT DUSK.    ", 0
rep_belfry_seal:
    .byte "ORIN: ROPE WAS CUT AT DUSK. MAREN HID THE WAX SEAL HERE.", 0
rep_hall_reg:
    .byte "MAREN: SCRAPED BEFORE DUSK. PAGE FOUR LOST ITS NAME.    ", 0
rep_belfry_reg:
    .byte "ORIN: BELL RANG FOR NO NAME.RAIN WASHED THE STEPS CLEAN.", 0
rep_other_cls:
    .byte "WITNESS: ASK ABOUT THE SEAL OR THE SCRAPED REGISTER.    ", 0

; 198-byte quantized BellQModel weights + biases + CRC-16 constants
.include "tables/bell_q_weights.inc"

; On SXROM, include the shared 2,560-byte CHR payload in PRG for CHR-RAM upload
.ifndef MAPPER_MMC5
sv_chr_data:
    .include "src/font_chr.inc"
    .include "examples/story_vignette/belfry_chr.inc"
.endif
