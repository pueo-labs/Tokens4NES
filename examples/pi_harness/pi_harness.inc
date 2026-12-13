; =============================================================================
; PI-6502 - Studio Agent Harness, System Prompt Maker, $4011 Voice & Benchmark
; =============================================================================
; Standalone SXROM NES cartridge built on src/runtime/tokens4nes_rt_bundle.inc.
; Features (100% hand-written 6502 assembly, stock 2A03 audio, zero expansion):
;   1. [CHAT] Studio prompt console + D-Pad On-Screen Keyboard:
;      Type custom prompts directly on the NES -> real on-cart 6502 tok512
;      ranked adjacent-pair encoder tokenizes (System Prompt + User Prompt) live from
;      Bank 22 -> runs stories260K -> dispatches optional Q9 Agent Tools ->
;      streams reply AND reads it aloud on stock 2A03 $4011 7-bit DAC speech!
;   2. [AGENT] System Prompt & Agent Maker ("PI01" Battery SRAM):
;      Pick Storyteller / Scout / Oracle or edit a CUSTOM System Prompt on the
;      keyboard, toggle Studio Tools (DICE/CLK/CHIME/MEM), toggle $4011 Voice
;      Read-Aloud, toggle Greedy/Top-4 sampling, persist in CRC-16 "PI01" SRAM!
;   3. [BENCH] Live On-Cart 6502 LLM Benchmark Suite:
;      Times exact 60 Hz NTSC frames to First Token (TTFT) and 4-token run,
;      displaying first and fourth token frames, rolling CRC-16 and saturation.
;   4. [SYS] Studio Context, SRAM, Tool Log & Green/Amber CRT Palette panel.
; =============================================================================

.include "tables/table_defs.inc"
.include "src/zp_defs.inc"
.include "src/nes_hw.inc"

; Consumer-owned Zero Page ($B0-$BF)
ZP_PI_TAB       = $B0   ; 0=CHAT, 1=AGENT, 2=BENCH, 3=SYS
ZP_PI_KX        = $B1   ; keyboard col 0..12 (or Agent row 0..4)
ZP_PI_KY        = $B2   ; keyboard row 0..2
ZP_PI_LIVE      = $B3   ; 0=idle, 1=chat inference, 2=bench inference
ZP_PI_REQ_ID    = $B4   ; active #22 runtime request ID
ZP_PI_DIRTY     = $B5   ; bit0=hdr/tab, bit1=pal, bit2=clr_out, bit3=kbd/panelA, bit4=input/panelB, bit5=bench
ZP_PI_COL       = $B6   ; reply column 0..25
ZP_PI_ROW       = $B7   ; reply row 0..1
ZP_PI_R_HEAD    = $B8
ZP_PI_R_TAIL    = $B9
ZP_PI_PAD_NEW   = $BA
ZP_PI_PAD_OLD   = $BB
ZP_PI_PTR       = $BC   ; 2B NMI scratch pointer ($BC-$BD)
ZP_PI_BM_F_LO   = $BE   ; live 60 Hz benchmark frame counter lo
ZP_PI_BM_F_HI   = $BF   ; live 60 Hz benchmark frame counter hi

; Consumer-owned CPU RAM ($0200-$02FF, sprites disabled)
PI_PROMPT_TOKS  = $0200 ; 40B (up to 20 x 16-bit LE token IDs for rt_begin_job)
PI_CLOCK_FRAME  = $0228 ; modulo 60 NTSC frames
PI_CLOCK_SEC    = $0229 ; uptime in seconds modulo 100
PI_BENCH_ENV    = $022A ; operator label: 0=unset, 1=emulator, 2=console
PI_HASH_BANK    = $022B ; 0..31 during scan, 32=ready
PI_HASH_PAGE    = $022C ; 0..63 within a PRG bank
PI_HASH_LO      = $022D
PI_HASH_HI      = $022E
PI_GUIDE_CMD     = $02BF ; NMI publishes one complete START chord while idle
PI_RESET_ARM    = $02BE ; 1 = SYS B pressed once; the next B restores defaults
PI_GUIDE_FACT    = $022F ; session harbor log: 0 unknown, 1 six, 2 nine
PI_TOK_CNT      = $0230 ; encoded prompt token count
PI_USER_BUF     = $0231 ; 16B user-typed ASCII prompt
PI_USER_LEN     = $0241 ; 0..15
PI_SYS_BUF      = $0242 ; 16B active System Prompt ASCII
PI_SYS_LEN      = $0252 ; 0..15
PI_CAT_BUF      = $0253 ; 32B concatenated SYS + USER ASCII
PI_CAT_LEN      = $0273 ; 0..31
PI_PRESET       = $0274 ; 0=STORY, 1=SCOUT, 2=ORACLE, 3=CUSTOM
PI_TOOLS_ON     = $0275 ; 1=Studio Q9 Tool Dispatch ON
PI_VOICE_ON     = $0276 ; 1=Read replies aloud via $4011 7-bit DAC
PI_SAMPLE_TOP4  = $0277 ; 0=Greedy, 1=Top-4
PI_PAL_AMBER    = $0278 ; 0=Phosphor Green, 1=Warm Amber
PI_EDIT_SYS     = $0279 ; 0=typing User Prompt, 1=editing Custom System Prompt
PI_LAST_TOOL    = $027A ; 0=NONE, 1=DICE, 2=CLK, 3=CHIME, 4=MEM
PI_TOOL_VAL     = $027B ; tool result byte (0..99)
PI_BM_TOKS      = $027C ; benchmark tokens received (0..4)
PI_BM_TTFT_LO   = $027D ; first token frame, low byte
PI_BM_TTFT_HI   = $027E ; frame count high byte
PI_BM_TOT_LO    = $027F ; fourth token frame, low byte
PI_BM_TOT_HI    = $0280 ; frame count high byte
PI_VOICE_BUF    = $0281 ; 31B reply text buffer for $4011 DAC speech
PI_VOICE_LEN    = $02A0 ; 0..30
PI_BM_DONE      = $02A1 ; 1=benchmark results ready
PI_UPTIME_LO    = $02A2 ; 60 Hz uptime counter lo
PI_UPTIME_HI    = $02A3 ; 60 Hz uptime counter hi
PI_ENC_POS      = $02A4 ; encoder scratch: current pos in PI_CAT_BUF
PI_RANK_LO      = $02A5 ; winning adjacent-pair priority, low byte
PI_ENC_BID_LO   = $02A6 ; merged token id, low byte
PI_ENC_BID_HI   = $02A7 ; merged token id, high byte
PI_RANK_HI      = $02A8 ; winning priority, high byte
PI_BM_CRC_LO    = $02A9 ; generated-token checksum, isolated from idle PRG scan
PI_BM_CRC_HI    = $02AA
PI_BM_MODE      = $02AB ; benchmark mode: 0=STD, 1=JOKE, 2=POEM, 3=TALE
PI_QUICK_IDX    = $02AC ; 1-tap quick-prompt preset index (0..4)
PI_SAVED_SYS    = $02AD ; 16-byte buffer plus length, saved on entry to Custom SYS
PI_RING         = $02C0 ; 64B ASCII reply ring buffer ($02C0-$02FF)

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
    sta ZP_PI_PAD_OLD
@v2: bit PPUSTATUS
    bpl @v2

    lda #$FF
    sta PI_HASH_LO
    sta PI_HASH_HI
    jsr rt_init
    jsr pi_sram_load

    ; Upload full 4 KiB 2bpp font + workstation pixel-art atlas ($00-$FF)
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

    ; Draw static 2bpp Workstation Frame & Controls while PPU is off!
    jsr pi_draw_frame

    lda #$09
    sta APU_STATUS

    lda #0
    sta ZP_PI_TAB
    sta ZP_PI_KX
    sta ZP_PI_KY
    sta ZP_PI_LIVE
    sta PI_EDIT_SYS
    sta PI_BM_DONE
    sta PI_LAST_TOOL
    ; Seed clean starter user prompt "Once" so user can immediately SEND or edit!
    jsr pi_seed_default_user
    jsr pi_sync_sampling
    jsr pi_encode_preview

    lda #$DF                        ; hdr/tab + pal + clr_out + kbd_r0($08) + kbd_r1($40) + kbd_r2($80) + input
    sta ZP_PI_DIRTY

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

pi_main:
    lda ZP_PI_LIVE
    beq :+
    jmp pi_step_live
:
    lda ZP_PI_PAD_NEW
    bne @pad_ready
    lda ZP_PI_TAB
    cmp #2
    bne pi_main
    lda PI_HASH_BANK
    cmp #32
    bcs pi_main
    jsr pi_hash_page
    jmp pi_main
@pad_ready:
    pha
    lda #0
    sta ZP_PI_PAD_NEW
    pla
    tax

    ; An intentional START chord in the user prompt reads or corrects the
    ; session log. The system editor and live jobs retain their own controls.
    lda ZP_PI_TAB
    ora PI_EDIT_SYS
    bne @tabs
    lda PI_GUIDE_CMD
    beq @tabs
    ldy #0
    sty PI_GUIDE_CMD
    cmp #2
    beq @record
    ldx PI_GUIDE_FACT
    jmp @guide_line
@record:
    inc PI_GUIDE_FACT
    lda PI_GUIDE_FACT
    cmp #3
    bcc :+
    lda #0
    sta PI_GUIDE_FACT
:
    clc
    adc #3
    tax
@guide_line:
    lda #0
    sta ZP_PI_R_HEAD
    sta ZP_PI_R_TAIL
    lda ZP_PI_DIRTY
    ora #$04
    sta ZP_PI_DIRTY
    lda pi_guide_lo,x
    sta ZP_XPTR
    lda pi_guide_hi,x
    sta ZP_XPTR+1
    jsr pi_push_str
    jmp pi_main
@tabs:
    txa
    ; SELECT ($20): cycle Studio Tabs (CHAT -> AGENT -> BENCH -> SYS)
    and #$20
    beq @chk_start
    lda PI_EDIT_SYS
    beq @next_tab
    ; Select discards only this edit and returns to the Agent panel.
    ldx #16
@restore_sys:
    lda PI_SAVED_SYS,x
    sta PI_SYS_BUF,x
    dex
    bpl @restore_sys
    jsr pi_encode_preview
@next_tab:
    lda #0
    sta PI_EDIT_SYS
    sta PI_RESET_ARM
    sta ZP_PI_KX
    sta ZP_PI_KY
    inc ZP_PI_TAB
    lda ZP_PI_TAB
    and #$03
    sta ZP_PI_TAB
    lda ZP_PI_DIRTY
    ora #$FD                        ; redraw tab hdr + clear + panel A/B + kbd_r1($40) + kbd_r2($80) + bench
    sta ZP_PI_DIRTY
    jmp pi_main

@chk_start:
    ; START ($10): quick SEND on CHAT, quick RUN BENCH on BENCH, SAVE on AGENT
    txa
    and #$10
    beq @dispatch_tab
    lda ZP_PI_TAB
    beq @st_chat
    cmp #2
    beq @st_bench
    cmp #1
    bne @st_pal
    jsr pi_sram_save
    lda ZP_PI_DIRTY
    ora #$18
    sta ZP_PI_DIRTY
    jmp pi_main
@st_pal:
    lda PI_PAL_AMBER
    eor #1
    sta PI_PAL_AMBER
    jsr pi_sram_save
    lda ZP_PI_DIRTY
    ora #$02
    sta ZP_PI_DIRTY
    jmp pi_main
@st_chat:
    lda PI_EDIT_SYS
    bne @ignore_start
    jsr pi_send_chat
@ignore_start:
    jmp pi_main
@st_bench:
    jsr pi_start_bench
    jmp pi_main

@dispatch_tab:
    lda ZP_PI_TAB
    beq @tab_chat
    cmp #1
    bne :+
    jmp pi_pad_agent
:
    cmp #2
    bne :+
    jmp pi_pad_bench
:
    jmp pi_pad_sys

; -----------------------------------------------------------------------------
; TAB 0: [CHAT] Interactive On-Screen Keyboard + Live Prompt Composition
; -----------------------------------------------------------------------------
@tab_chat:
    ; RIGHT ($01)
    txa
    and #$01
    beq @ck_l
    inc ZP_PI_KX
    lda ZP_PI_KX
    cmp #13
    bcc :+
    lda #0
    sta ZP_PI_KX
:
    lda ZP_PI_DIRTY
    ora #$C8
    sta ZP_PI_DIRTY
    jmp pi_main
@ck_l:
    txa
    and #$02
    beq @ck_d
    lda ZP_PI_KX
    bne :+
    lda #13
:
    sec
    sbc #1
    sta ZP_PI_KX
    lda ZP_PI_DIRTY
    ora #$C8
    sta ZP_PI_DIRTY
    jmp pi_main
@ck_d:
    txa
    and #$04
    beq @ck_u
    inc ZP_PI_KY
    lda ZP_PI_KY
    cmp #3
    bcc :+
    lda #0
    sta ZP_PI_KY
:
    lda ZP_PI_DIRTY
    ora #$C8
    sta ZP_PI_DIRTY
    jmp pi_main
@ck_u:
    txa
    and #$08
    beq @ck_b
    lda ZP_PI_KY
    bne :+
    lda #3
:
    sec
    sbc #1
    sta ZP_PI_KY
    lda ZP_PI_DIRTY
    ora #$C8
    sta ZP_PI_DIRTY
    jmp pi_main
@ck_b:
    ; B ($40) when idle on keyboard: quick Backspace!
    txa
    and #$40
    beq @ck_a
    jsr pi_kbd_bksp
    jmp pi_main
@ck_a:
    txa
    and #$80
    bne :+
    jmp pi_main
:
    jsr pi_kbd_press
    jmp pi_main

; Handle key press at (ZP_PI_KY, ZP_PI_KX)
pi_kbd_press:
    lda ZP_PI_KY
    cmp #2
    beq @row2
    ; Row 0 (A-M) or Row 1 (N-Z)
    asl a                           ; *2
    sta ZP_T0
    asl a                           ; *4
    asl a                           ; *8
    adc ZP_T0                       ; *10
    clc
    adc ZP_PI_KY
    adc ZP_PI_KY
    adc ZP_PI_KY                    ; *13
    clc
    adc ZP_PI_KX
    clc
    adc #'A'
    ; Auto-lowercase letters after index 0 (or after a space) so tok512 matches real English!
    jsr pi_kbd_append_char
    rts
@row2:
    ; Row 2 special keys: 0='_'(space), 1='.', 2=',', 3='?', 4='!', 5='<'(BKSP), 6..7=GO, 8..10=NXT(quick prompt), 11..12=CL
    ldx ZP_PI_KX
    cpx #5
    bcs :+
    lda pi_punct,x
    jmp pi_kbd_append_raw
:
    bne :+
    jmp pi_kbd_bksp
:
    txa
    cmp #11
    bcc :+
    beq @hash_key
    jmp @k_clr
@hash_key:
    lda #'#'
    jmp pi_kbd_append_raw
:
    cmp #8
    bcs @k_nxt
    ; Keys 6..7 = [GO] (or [DONE] when editing Custom System Prompt!)
    lda PI_EDIT_SYS
    beq @do_snd
    lda #0
    sta PI_EDIT_SYS
    sta ZP_PI_KX
    sta ZP_PI_KY
    lda #1
    sta ZP_PI_TAB
    jsr pi_sram_save
    lda ZP_PI_DIRTY
    ora #$FD
    sta ZP_PI_DIRTY
    rts
@do_snd:
    jmp pi_send_chat
@k_nxt:
    ; Keys 8..10 = NXT: 1-tap cycle through 5 ready-to-run starter prompts!
    lda PI_EDIT_SYS
    beq :+
    rts
:
    inc PI_QUICK_IDX
    lda PI_QUICK_IDX
    cmp #5
    bcc :+
    lda #0
    sta PI_QUICK_IDX
:
    tax
    lda pi_qp_lo,x
    sta ZP_XPTR
    lda pi_qp_hi,x
    sta ZP_XPTR+1
    ldy #0
@qp_lp:
    lda (ZP_XPTR),y
    beq @qp_dn
    sta PI_USER_BUF,y
    iny
    cpy #15
    bne @qp_lp
@qp_dn:
    sty PI_USER_LEN
    jsr pi_encode_preview
    lda ZP_PI_DIRTY
    ora #$10
    sta ZP_PI_DIRTY
    rts
@k_clr:
    lda PI_EDIT_SYS
    bne @clr_sys
    lda #0
    sta PI_USER_LEN
    jmp @upd_in
@clr_sys:
    lda #0
    sta PI_SYS_LEN
@upd_in:
    jsr pi_encode_preview
    lda ZP_PI_DIRTY
    ora #$10
    sta ZP_PI_DIRTY
    rts

pi_kbd_append_char:
    pha
    lda PI_EDIT_SYS
    bne @ac_sys
    ldx PI_USER_LEN
    beq @ac_keep
    lda PI_USER_BUF-1,x
    cmp #' '
    beq @ac_keep
    pla
    ora #$20                        ; lowercase inside word!
    jmp pi_kbd_append_raw
@ac_sys:
    ldx PI_SYS_LEN
    beq @ac_keep
    lda PI_SYS_BUF-1,x
    cmp #' '
    beq @ac_keep
    pla
    ora #$20
    jmp pi_kbd_append_raw
@ac_keep:
    pla
pi_kbd_append_raw:
    pha
    lda PI_EDIT_SYS
    bne @ar_sys
    ldx PI_USER_LEN
    cpx #15
    bcs @ar_full
    pla
    sta PI_USER_BUF,x
    inc PI_USER_LEN
    jmp @ar_dn
@ar_sys:
    ldx PI_SYS_LEN
    cpx #15
    bcs @ar_full
    pla
    sta PI_SYS_BUF,x
    inc PI_SYS_LEN
    jmp @ar_dn
@ar_full:
    pla
    rts
@ar_dn:
    jsr pi_encode_preview
    lda ZP_PI_DIRTY
    ora #$10
    sta ZP_PI_DIRTY
    rts

pi_kbd_bksp:
    lda PI_EDIT_SYS
    bne @bk_sys
    lda PI_USER_LEN
    beq @bk_ret
    dec PI_USER_LEN
    jmp @bk_dn
@bk_sys:
    lda PI_SYS_LEN
    beq @bk_ret
    dec PI_SYS_LEN
@bk_dn:
    jsr pi_encode_preview
    lda ZP_PI_DIRTY
    ora #$10
    sta ZP_PI_DIRTY
@bk_ret:
    rts

; -----------------------------------------------------------------------------
; TAB 1: [AGENT] System Prompt & Agent Maker
; -----------------------------------------------------------------------------
pi_pad_agent:
    ; UP/DOWN ($0C): select setting row 0..3 (all 4 rows visibly drawn!)
    txa
    and #$08
    beq @ag_dn
    lda ZP_PI_KX
    bne :+
    lda #4
:
    sec
    sbc #1
    sta ZP_PI_KX
    lda ZP_PI_DIRTY
    ora #$18
    sta ZP_PI_DIRTY
    jmp pi_main
@ag_dn:
    txa
    and #$04
    beq @ag_act
    inc ZP_PI_KX
    lda ZP_PI_KX
    cmp #4
    bcc :+
    lda #0
    sta ZP_PI_KX
:
    lda ZP_PI_DIRTY
    ora #$18
    sta ZP_PI_DIRTY
    jmp pi_main
@ag_act:
    ; A ($80) or L/R ($03): adjust selected agent parameter
    txa
    and #$83
    bne :+
    jmp pi_main
:
    lda ZP_PI_KX
    beq @ag_preset
    cmp #1
    beq @ag_tools
    cmp #2
    beq @ag_voice
    jmp @ag_samp
@ag_preset:
    ; If CUSTOM [SRAM] is already selected and user presses A ($80), open keyboard to edit SYS:!
    lda PI_PRESET
    cmp #3
    bne @ag_pr_cyc
    txa
    and #$80
    beq @ag_pr_cyc
    ldx #16
@backup_sys:
    lda PI_SYS_BUF,x
    sta PI_SAVED_SYS,x
    dex
    bpl @backup_sys
    lda #1
    sta PI_EDIT_SYS
    lda #0
    sta ZP_PI_TAB
    sta ZP_PI_KX
    sta ZP_PI_KY
    lda ZP_PI_DIRTY
    ora #$DD
    sta ZP_PI_DIRTY
    jmp pi_main
@ag_pr_cyc:
    inc PI_PRESET
    lda PI_PRESET
    and #$03
    sta PI_PRESET
    jsr pi_load_preset_sys
    jsr pi_encode_preview
    jsr pi_sram_save
    lda ZP_PI_DIRTY
    ora #$18
    sta ZP_PI_DIRTY
    jmp pi_main
@ag_tools:
    lda PI_TOOLS_ON
    eor #1
    sta PI_TOOLS_ON
    jsr pi_sram_save
    lda ZP_PI_DIRTY
    ora #$18
    sta ZP_PI_DIRTY
    jmp pi_main
@ag_voice:
    lda PI_VOICE_ON
    eor #1
    sta PI_VOICE_ON
    jsr pi_sram_save
    lda ZP_PI_DIRTY
    ora #$18
    sta ZP_PI_DIRTY
    jmp pi_main
@ag_samp:
    lda PI_SAMPLE_TOP4
    eor #1
    sta PI_SAMPLE_TOP4
    jsr pi_sync_sampling
    jsr pi_sram_save
    lda ZP_PI_DIRTY
    ora #$18
    sta ZP_PI_DIRTY
    jmp pi_main

; -----------------------------------------------------------------------------
; TAB 2: [BENCH] Live On-Cart 6502 LLM Benchmark Mode (STD / JOKE / POEM / TALE)
; -----------------------------------------------------------------------------
pi_pad_bench:
    txa
    and #$40
    beq @choose_mode
    inc PI_BENCH_ENV
    lda PI_BENCH_ENV
    cmp #3
    bcc :+
    lda #0
    sta PI_BENCH_ENV
:
    lda ZP_PI_DIRTY
    ora #$10
    sta ZP_PI_DIRTY
    jmp pi_main
@choose_mode:
    ; DOWN/RIGHT ($05): next benchmark mode (STD -> JOKE -> POEM -> TALE)
    txa
    and #$05
    beq @bm_prev
    inc PI_BM_MODE
    lda PI_BM_MODE
    and #$03
    sta PI_BM_MODE
    lda ZP_PI_DIRTY
    ora #$08
    sta ZP_PI_DIRTY
    jmp pi_main
@bm_prev:
    ; UP/LEFT ($0A): previous benchmark mode
    txa
    and #$0A
    beq @bm_go
    lda PI_BM_MODE
    sec
    sbc #1
    and #$03
    sta PI_BM_MODE
    lda ZP_PI_DIRTY
    ora #$08
    sta ZP_PI_DIRTY
    jmp pi_main
@bm_go:
    txa
    and #$80
    bne :+
    jmp pi_main
:
    jsr pi_start_bench
    jmp pi_main

; -----------------------------------------------------------------------------
; TAB 3: [SYS] Palette & SRAM Reset Panel
; -----------------------------------------------------------------------------
pi_pad_sys:
    ; Only a second B in a row resets. Any other button cancels the warning.
    txa
    and #$40
    bne @sy_keep
    lda PI_RESET_ARM
    beq @sy_keep
    lda #0
    sta PI_RESET_ARM
    lda ZP_PI_DIRTY
    ora #$08
    sta ZP_PI_DIRTY
@sy_keep:
    txa
    and #$80
    beq @sy_b
    lda PI_PAL_AMBER
    eor #1
    sta PI_PAL_AMBER
    jsr pi_sram_save
    lda ZP_PI_DIRTY
    ora #$1A
    sta ZP_PI_DIRTY
    jmp pi_main
@sy_b:
    txa
    and #$40
    bne :+
    jmp pi_main
:
    lda PI_RESET_ARM
    bne @sy_reset
    lda #1
    sta PI_RESET_ARM
    lda ZP_PI_DIRTY
    ora #$08
    sta ZP_PI_DIRTY
    jmp pi_main
@sy_reset:
    ; Reset defaults cleanly
    lda #0
    sta PI_RESET_ARM
    sta PI_PRESET
    sta PI_SAMPLE_TOP4
    sta PI_PAL_AMBER
    lda #1
    sta PI_TOOLS_ON
    sta PI_VOICE_ON
    jsr pi_load_preset_sys
    jsr pi_sync_sampling
    jsr pi_sram_save
    lda ZP_PI_DIRTY
    ora #$1A
    sta ZP_PI_DIRTY
    jmp pi_main

; -----------------------------------------------------------------------------
; Launch Chat Turn (Real On-Cart 6502 tok512 Encode -> stories260K -> Tools + $4011)
; -----------------------------------------------------------------------------
pi_send_chat:
    lda ZP_SELFTEST
    cmp #1
    beq :+
    rts
:
    jsr pi_encode_preview
    lda #0
    sta ZP_PI_R_HEAD
    sta ZP_PI_R_TAIL
    sta PI_VOICE_LEN
    sta PI_LAST_TOOL
    lda ZP_PI_DIRTY
    ora #$04                        ; schedule clear BEFORE pushing prefix!
    sta ZP_PI_DIRTY
    lda #<str_pi_ai
    sta ZP_XPTR
    lda #>str_pi_ai
    sta ZP_XPTR+1
    jsr pi_push_str
    ; Echo the user's prompt right after [AI] so base-model completion reads naturally!
    ldy #0
@ec_u:
    cpy PI_USER_LEN
    beq @ec_dn
    lda PI_USER_BUF,y
    jsr pi_ring_push
    iny
    jmp @ec_u
@ec_dn:

    lda #<PI_PROMPT_TOKS
    sta ZP_RT_PROMPT_PTR
    lda #>PI_PROMPT_TOKS
    sta ZP_RT_PROMPT_PTR+1
    lda PI_TOK_CNT
    sta ZP_RT_PROMPT_LEN
    lda #4
    sta ZP_RT_MAX_GEN
    jsr rt_begin_job
    bcs @sc_fail
    sta ZP_PI_REQ_ID
    lda #1
    sta ZP_PI_LIVE
@sc_fail:
    rts

; Launch Live Timed On-Cart Benchmark (0=STD Greedy, 1=JOKE/2=POEM/3=TALE Top-4)
pi_start_bench:
    lda ZP_SELFTEST
    cmp #1
    beq :+
    rts
:
    lda #0
    sta ZP_PI_BM_F_LO
    sta ZP_PI_BM_F_HI
    sta PI_BM_TOKS
    sta PI_BM_TTFT_LO
    sta PI_BM_TTFT_HI
    sta PI_BM_TOT_LO
    sta PI_BM_TOT_HI
    sta PI_BM_DONE
    sta PI_BM_CRC_LO
    sta PI_BM_CRC_HI
    sta PI_VOICE_LEN
    sta ZP_PI_R_HEAD
    sta ZP_PI_R_TAIL
    lda ZP_PI_DIRTY
    ora #$24                        ; clear output + refresh telemetry
    sta ZP_PI_DIRTY

    ldx PI_BM_MODE
    beq @bm_std_k
    ; Creative Joke/Poem/Tale modes use Top-4 seeded by 60 Hz uptime for unique runs!
    lda #4
    sta ZP_TOP_K
    lda PI_UPTIME_LO
    eor #$A5
    ora #$01
    sta ZP_LFSR_LO
    lda PI_UPTIME_HI
    eor #$5A
    sta ZP_LFSR_HI
    jmp @bm_set_p
@bm_std_k:
    lda #0
    sta ZP_TOP_K
@bm_set_p:
    lda pi_bm_pfx_lo,x
    sta ZP_XPTR
    lda pi_bm_pfx_hi,x
    sta ZP_XPTR+1
    txa
    pha
    jsr pi_push_str
    pla
    tax
    lda pi_bm_plo,x
    sta ZP_RT_PROMPT_PTR
    lda pi_bm_phi,x
    sta ZP_RT_PROMPT_PTR+1
    lda pi_bm_plen,x
    sta ZP_RT_PROMPT_LEN
    lda #4
    sta ZP_RT_MAX_GEN
    jsr rt_begin_job
    bcs @bm_fail
    sta ZP_PI_REQ_ID
    lda #2                          ; bench mode!
    sta ZP_PI_LIVE
@bm_fail:
    rts

; -----------------------------------------------------------------------------
; Step Live Inference (Chat or Benchmark) + Studio Q9 Tool + $4011 Read-Aloud
; -----------------------------------------------------------------------------
pi_step_live:
    jsr rt_step
    cmp #RT_FRAG
    beq @frag
    cmp #RT_DONE
    beq @done
    cmp #RT_CANCEL
    bne :+
    jmp @cancel
:
    cmp #RT_BUSY
    bne :+
    jmp pi_main
:
    jmp @cancel

@frag:
    lda ZP_PI_REQ_ID
    jsr rt_get_fragment
    beq @frag_ret
    pha
    lda ZP_PI_LIVE
    cmp #2
    beq @bm_frag
    pla
    jsr pi_emit_tok
    ; If Studio Tools enabled and no tool dispatched yet on this turn, route via Q9 logit ID!
    lda PI_TOOLS_ON
    beq @frag_ret
    lda PI_LAST_TOOL
    bne @frag_ret
    jsr pi_dispatch_q9_tool
@frag_ret:
    jmp pi_main
@bm_frag:
    jsr pi_latch_bench_crc
    pla
    jsr pi_emit_tok
    inc PI_BM_TOKS
    lda PI_BM_TOKS
    cmp #1
    bne @bm_f_upd
    jsr pi_read_frames
    sta PI_BM_TTFT_LO
    stx PI_BM_TTFT_HI
@bm_f_upd:
    lda ZP_PI_DIRTY
    ora #$20
    sta ZP_PI_DIRTY
    jmp pi_main

@done:
    lda ZP_PI_REQ_ID
    jsr rt_get_fragment
    beq @dn_fin
    jsr pi_emit_tok
@dn_fin:
    lda ZP_PI_LIVE
    cmp #2
    beq @bm_done
    lda #0
    sta ZP_PI_LIVE
    ; Read generated reply aloud via stock 2A03 $4011 7-bit DAC formant speech!
    lda PI_VOICE_ON
    beq @dn_no_v
    lda #<PI_VOICE_BUF
    sta ZP_XPTR
    lda #>PI_VOICE_BUF
    sta ZP_XPTR+1
    lda PI_VOICE_LEN
    jsr dac_speak_ascii
@dn_no_v:
    lda ZP_PI_DIRTY
    ora #$10
    sta ZP_PI_DIRTY
    jmp pi_main

@bm_done:
    jsr pi_latch_bench_crc
    lda #4
    sta PI_BM_TOKS
    jsr pi_read_frames
    sta PI_BM_TOT_LO
    stx PI_BM_TOT_HI
    lda #1
    sta PI_BM_DONE
    lda #0
    sta ZP_PI_LIVE
    jsr pi_sync_sampling            ; restore Agent Maker sampling setting!
    ; On creative modes (JOKE/POEM/TALE), read the generated piece aloud if Voice ON!
    lda PI_BM_MODE
    beq @bm_no_v
    lda PI_VOICE_ON
    beq @bm_no_v
    lda #<PI_VOICE_BUF
    sta ZP_XPTR
    lda #>PI_VOICE_BUF
    sta ZP_XPTR+1
    lda PI_VOICE_LEN
    jsr dac_speak_ascii
@bm_no_v:
    lda ZP_PI_DIRTY
    ora #$30                        ; refresh BENCH telemetry + restore Row 15 status bar!
    sta ZP_PI_DIRTY
    jmp pi_main

@cancel:
    lda #0
    sta ZP_PI_LIVE
    sta ZP_PI_R_HEAD
    sta ZP_PI_R_TAIL
    sta PI_VOICE_LEN
    jsr pi_sync_sampling            ; a cancelled bench must not leave Top-4 on
    lda ZP_PI_DIRTY
    ora #$34                        ; clear output + restore Row 15 status bar!
    sta ZP_PI_DIRTY
    lda #<str_pi_can
    sta ZP_XPTR
    lda #>str_pi_can
    sta ZP_XPTR+1
    jsr pi_push_str
    jmp pi_main

; Studio On-Cart Tool Router: maps live stories260K top token ID (ZP_BEST_ID_L)
; to one of 4 deterministic 6502 NES tools (DICE, CLK, CHIME, MEM)!
pi_dispatch_q9_tool:
    lda ZP_BEST_ID_L
    and #$03
    clc
    adc #1                          ; 1=DICE, 2=CLK, 3=CHIME, 4=MEM
    sta PI_LAST_TOOL
    cmp #1
    beq @tl_dice
    cmp #2
    beq @tl_clk
    cmp #3
    beq @tl_chime
    ; Tool 4: [MEM] save agent state note to "PI01" SRAM
    lda PI_TOK_CNT
    sta PI_TOOL_VAL
    jsr pi_sram_save
    rts
@tl_dice:
    ; Tool 1: [DICE] deterministic d20 roll (1..20)
    lda ZP_CRC_LO
    eor PI_UPTIME_LO
@roll:
    cmp #20
    bcc :+
    sbc #20
    jmp @roll
:
    clc
    adc #1
    sta PI_TOOL_VAL
    rts
@tl_clk:
    ; Tool 2: [CLK] capture uptime seconds mod 100
    lda PI_CLOCK_SEC
    sta PI_TOOL_VAL
    rts
@tl_chime:
    ; Tool 3: [CHIME] play brief 2A03 confirmation beep
    lda #$86
    sta APU_SQ1_VOL
    lda #$52
    sta APU_SQ1_LO
    lda #$18
    sta APU_SQ1_HI
    lda #42
    sta PI_TOOL_VAL
    rts

; -----------------------------------------------------------------------------
; Ranked tok512 pair merges using the cartridge vocabulary index (Bank 22)
; Concatenates PI_SYS_BUF + PI_USER_BUF -> encodes using the generated byte and merge index
; tok512 vocabulary into exact 16-bit token IDs in PI_PROMPT_TOKS!
; -----------------------------------------------------------------------------
pi_encode_preview:
    ; 1. Prepend SentencePiece leading space (' ') + PI_SYS_BUF + PI_USER_BUF into PI_CAT_BUF
    lda #' '
    sta PI_CAT_BUF+0
    ldx #1
    ldy #0
@c_sys:
    cpy PI_SYS_LEN
    beq @c_usr_s
    lda PI_SYS_BUF,y
    sta PI_CAT_BUF,x
    inx
    iny
    cpx #31
    bcc @c_sys
@c_usr_s:
    ldy #0
@c_usr:
    cpy PI_USER_LEN
    beq @c_dn
    lda PI_USER_BUF,y
    sta PI_CAT_BUF,x
    inx
    iny
    cpx #31
    bcc @c_usr
@c_dn:
    stx PI_CAT_LEN

    jmp pad_encode

PAD_BYTES = PI_CAT_BUF
PAD_IDS = PI_PROMPT_TOKS
PAD_LENGTH = PI_CAT_LEN
PAD_COUNT = PI_TOK_CNT
PAD_RANK_LO = PI_RANK_LO
PAD_RANK_HI = PI_RANK_HI
PAD_PAIR = PI_ENC_POS
PAD_RESULT_LO = PI_ENC_BID_LO
PAD_RESULT_HI = PI_ENC_BID_HI
.include "src/kernels/pad_encoder.inc"

; -----------------------------------------------------------------------------
; Helpers: Defaults, Presets, Ring Buffer, and "PI01" Battery SRAM
; -----------------------------------------------------------------------------
pi_seed_default_user:
    ldx #0
@lp:
    lda str_def_user,x
    beq @dn
    sta PI_USER_BUF,x
    inx
    jmp @lp
@dn:
    stx PI_USER_LEN
    rts

pi_load_preset_sys:
    ldx PI_PRESET
    cpx #3
    beq @keep_custom
    lda pi_sys_lo,x
    sta ZP_XPTR
    lda pi_sys_hi,x
    sta ZP_XPTR+1
    ldy #0
@lp:
    lda (ZP_XPTR),y
    beq @dn
    sta PI_SYS_BUF,y
    iny
    cpy #15
    bne @lp
@dn:
    sty PI_SYS_LEN
@keep_custom:
    rts

pi_sync_sampling:
    lda PI_SAMPLE_TOP4
    beq @grd
    lda #4
    sta ZP_TOP_K
    rts
@grd:
    lda #0
    sta ZP_TOP_K
    rts

pi_emit_tok:
    sta ZP_CNT
    ldy #0
@lp:
    lda PRG_TOK_BUF,y
    jsr pi_ring_push
    ldx PI_VOICE_LEN
    cpx #30
    bcs :+
    sta PI_VOICE_BUF,x
    inc PI_VOICE_LEN
:
    iny
    cpy ZP_CNT
    bne @lp
    rts

pi_push_str:
    ldy #0
@lp:
    lda (ZP_XPTR),y
    beq @dn
    jsr pi_ring_push
    iny
    bne @lp
@dn:
    rts

pi_ring_push:
    ldx ZP_PI_R_HEAD
    sta PI_RING,x
    inx
    txa
    and #$3F
    cmp ZP_PI_R_TAIL
    beq @full
    sta ZP_PI_R_HEAD
@full:
    rts

; Battery SRAM ("PI01", $6F80, strictly disjoint from $7000-$7FFF KV cache)
pi_sram_load:
    lda #0
    jsr mapper_set_ram_bank
    lda PRG_SAVE_HDR+0
    cmp #'P'
    bne @def
    lda PRG_SAVE_HDR+1
    cmp #'I'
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
    cpy #26
    bne @vl
    lda ZP_CRC_LO
    cmp PRG_SAVE_HDR+26
    bne @def
    lda ZP_CRC_HI
    cmp PRG_SAVE_HDR+27
    bne @def
    lda PRG_SAVE_HDR+4
    and #$03
    sta PI_PRESET
    lda PRG_SAVE_HDR+5
    and #1
    sta PI_TOOLS_ON
    lda PRG_SAVE_HDR+6
    and #1
    sta PI_VOICE_ON
    lda PRG_SAVE_HDR+7
    and #1
    sta PI_SAMPLE_TOP4
    lda PRG_SAVE_HDR+8
    and #1
    sta PI_PAL_AMBER
    lda PRG_SAVE_HDR+9
    cmp #16
    bcc :+
    lda #0
:
    sta PI_SYS_LEN
    ldy #0
@cs:
    lda PRG_SAVE_HDR+10,y
    sta PI_SYS_BUF,y
    iny
    cpy #16
    bne @cs
    rts
@def:
    lda #0
    sta PI_PRESET
    sta PI_SAMPLE_TOP4
    sta PI_PAL_AMBER
    lda #1
    sta PI_TOOLS_ON
    sta PI_VOICE_ON
    jsr pi_load_preset_sys
pi_sram_save:
    lda #0
    jsr mapper_set_ram_bank
    lda ZP_CRC_LO
    pha
    lda ZP_CRC_HI
    pha
    lda #'P'
    sta PRG_SAVE_HDR+0
    lda #'I'
    sta PRG_SAVE_HDR+1
    lda #'0'
    sta PRG_SAVE_HDR+2
    lda #'1'
    sta PRG_SAVE_HDR+3
    lda PI_PRESET
    sta PRG_SAVE_HDR+4
    lda PI_TOOLS_ON
    sta PRG_SAVE_HDR+5
    lda PI_VOICE_ON
    sta PRG_SAVE_HDR+6
    lda PI_SAMPLE_TOP4
    sta PRG_SAVE_HDR+7
    lda PI_PAL_AMBER
    sta PRG_SAVE_HDR+8
    lda PI_SYS_LEN
    sta PRG_SAVE_HDR+9
    ldy #0
@ws:
    lda PI_SYS_BUF,y
    sta PRG_SAVE_HDR+10,y
    iny
    cpy #16
    bne @ws
    jsr crc16_init
    ldy #0
@sl:
    lda PRG_SAVE_HDR,y
    jsr crc16_update_byte
    iny
    cpy #26
    bne @sl
    lda ZP_CRC_LO
    sta PRG_SAVE_HDR+26
    lda ZP_CRC_HI
    sta PRG_SAVE_HDR+27
    pla
    sta ZP_CRC_HI
    pla
    sta ZP_CRC_LO
    rts

; =============================================================================
; Bounded 60 Hz NMI Handler (Zero Mapper Writes, < 1,650 Cycles)
; =============================================================================
nmi_handler:
    pha
    txa
    pha
    tya
    pha

    ; Free-running 60 Hz uptime + live benchmark frame timer!
    inc PI_CLOCK_FRAME
    lda PI_CLOCK_FRAME
    cmp #60
    bcc @clock_done
    lda #0
    sta PI_CLOCK_FRAME
    inc PI_CLOCK_SEC
    lda PI_CLOCK_SEC
    cmp #100
    bcc @clock_done
    lda #0
    sta PI_CLOCK_SEC
@clock_done:
    inc PI_UPTIME_LO
    bne :+
    inc PI_UPTIME_HI
:
    lda ZP_PI_LIVE
    cmp #2
    bne @poll_pad
    inc ZP_PI_BM_F_LO
    bne @poll_pad
    inc ZP_PI_BM_F_HI

@poll_pad:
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
    lda ZP_PI_PAD_OLD
    eor #$FF
    and ZP_NMI_TMP0
    sta ZP_NMI_TMP1
    lda ZP_NMI_TMP0
    sta ZP_PI_PAD_OLD

    lda ZP_PI_LIVE
    beq @nl
    lda ZP_NMI_TMP1
    and #$40                        ; B cancels inference cleanly!
    beq @np
    lda #1
    sta ZP_RT_CANCEL_REQ
    jmp @np
@nl:
    lda ZP_NMI_TMP1
    and #$10
    beq @ordinary_pad
    lda ZP_PI_TAB
    ora PI_EDIT_SYS
    bne @ordinary_pad
    lda ZP_NMI_TMP0
    cmp #$11
    beq @lookup
    cmp #$18
    bne @ordinary_pad
    lda #2
    bne @queue_guide
@lookup:
    lda #1
@queue_guide:
    sta PI_GUIDE_CMD
    lda #$10
    ora ZP_PI_PAD_NEW
    sta ZP_PI_PAD_NEW
    jmp @np
@ordinary_pad:
    lda ZP_NMI_TMP1
    ora ZP_PI_PAD_NEW
    sta ZP_PI_PAD_NEW
@np:

    ; P1: Palette ($02)
    lda ZP_PI_DIRTY
    and #$02
    beq @p2
    lda ZP_PI_DIRTY
    and #$FD
    sta ZP_PI_DIRTY
    bit PPUSTATUS
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #0
    lda PI_PAL_AMBER
    bne @pa
@pg:
    lda pi_pal_green,x
    sta PPUDATA
    inx
    cpx #4
    bne @pg
    jmp @done
@pa:
    lda pi_pal_amber,x
    sta PPUDATA
    inx
    cpx #4
    bne @pa
    jmp @done

    ; P2: Clear 2-row reply/output box ($04, rows 9..10: $2122 & $2142)
@p2:
    lda ZP_PI_DIRTY
    and #$04
    beq @p3
    lda ZP_PI_DIRTY
    and #$FB
    sta ZP_PI_DIRTY
    lda #0
    sta ZP_PI_COL
    sta ZP_PI_ROW
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$22
    sta PPUADDR
    ldx #26
    lda #$20
@c1:
    sta PPUDATA
    dex
    bne @c1
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$42
    sta PPUADDR
    ldx #26
    lda #$20
@c2:
    sta PPUDATA
    dex
    bne @c2
    jmp @done

    ; P3: Tab Header Bar ($01, Row 4: $2082)
@p3:
    lda ZP_PI_DIRTY
    and #$01
    beq @p4
    lda ZP_PI_DIRTY
    and #$FE
    sta ZP_PI_DIRTY
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$82
    sta PPUADDR
    ldx ZP_PI_TAB
    lda PI_EDIT_SYS
    beq :+
    ldx #4
:
    lda pi_tab_lo,x
    sta ZP_PI_PTR
    lda pi_tab_hi,x
    sta ZP_PI_PTR+1
    jsr pi_puts
    ; The two hint rows describe the active tab only.
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$02
    sta PPUADDR
    ldx ZP_PI_TAB
    lda pi_keys_lo,x
    sta ZP_PI_PTR
    lda pi_keys_hi,x
    sta ZP_PI_PTR+1
    jsr pi_puts
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$42
    sta PPUADDR
    ldx ZP_PI_TAB
    lda pi_ctrl_lo,x
    sta ZP_PI_PTR
    lda pi_ctrl_hi,x
    sta ZP_PI_PTR+1
    jsr pi_puts
    jmp @done

    ; P4: Main Interactive Area - Keyboard on CHAT, Settings on AGENT, Stats on BENCH/SYS ($08)
@p4:
    lda ZP_PI_DIRTY
    and #$08
    bne :+
    jmp @p4b
:
    lda ZP_PI_DIRTY
    and #$F7
    sta ZP_PI_DIRTY
    lda ZP_PI_TAB
    beq @draw_kbd
    cmp #1
    bne :+
    jmp @draw_agent_top
:
    cmp #2
    bne :+
    jmp @draw_bench_hdr
:
    jmp @draw_sys_top

@draw_kbd:
    ; Split Keyboard Draw: 1 row per VBlank (< 1,150 cyc/NMI!)
    ldy #0
    jsr pi_draw_kbd_row
    jmp @done

@draw_agent_top:
    ; Row 17 ($2222): Preset + Row 19 ($2262): Tools
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$22
    sta PPUADDR
    lda #' '
    ldx ZP_PI_KX
    bne :+
    lda #$1E
:
    sta PPUDATA
    lda #<str_ag_pr
    sta ZP_PI_PTR
    lda #>str_ag_pr
    sta ZP_PI_PTR+1
    jsr pi_puts
    ldx PI_PRESET
    lda pi_prn_lo,x
    sta ZP_PI_PTR
    lda pi_prn_hi,x
    sta ZP_PI_PTR+1
    jsr pi_puts

    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$62
    sta PPUADDR
    lda #' '
    lda ZP_PI_KX
    cmp #1
    bne :+
    lda #$1E
    jmp @ag_t1
:
    lda #' '
@ag_t1:
    sta PPUDATA
    lda PI_TOOLS_ON
    bne @ag_ton
    lda #<str_ag_toff
    sta ZP_PI_PTR
    lda #>str_ag_toff
    sta ZP_PI_PTR+1
    jmp @ag_tp
@ag_ton:
    lda #<str_ag_ton
    sta ZP_PI_PTR
    lda #>str_ag_ton
    sta ZP_PI_PTR+1
@ag_tp:
    jsr pi_puts
    jmp @done

@draw_bench_hdr:
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$22
    sta PPUADDR
    lda #<str_bm_hdr
    sta ZP_PI_PTR
    lda #>str_bm_hdr
    sta ZP_PI_PTR+1
    jsr pi_puts
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$62
    sta PPUADDR
    ldx PI_BM_MODE
    lda pi_bm_sub_lo,x
    sta ZP_PI_PTR
    lda pi_bm_sub_hi,x
    sta ZP_PI_PTR+1
    jsr pi_puts
    jmp @done

@draw_sys_top:
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$22
    sta PPUADDR
    lda #<str_sy_l1
    sta ZP_PI_PTR
    lda #>str_sy_l1
    sta ZP_PI_PTR+1
    jsr pi_puts
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$62
    sta PPUADDR
    lda #<str_sy_l2
    ldx #>str_sy_l2
    ldy PI_RESET_ARM
    beq :+
    lda #<str_sy_arm
    ldx #>str_sy_arm
:
    sta ZP_PI_PTR
    stx ZP_PI_PTR+1
    jsr pi_puts
    jmp @done

    ; P4b: Keyboard Row 1 ($40 -> ~1,100 cyc!)
@p4b:
    lda ZP_PI_DIRTY
    and #$40
    beq @p4c
    lda ZP_PI_DIRTY
    and #$BF
    sta ZP_PI_DIRTY
    lda ZP_PI_TAB
    bne @p4c
    ldy #1
    jsr pi_draw_kbd_row
    jmp @done

    ; P4c: Keyboard Row 2 ($80 -> ~1,100 cyc!)
@p4c:
    lda ZP_PI_DIRTY
    and #$80
    beq @p5
    lda ZP_PI_DIRTY
    and #$7F
    sta ZP_PI_DIRTY
    lda ZP_PI_TAB
    bne @p5
    ldy #2
    jsr pi_draw_kbd_row
    jmp @done

    ; P5: Input Prompt Bar + Token Count / Agent Bottom Rows ($10)
@p5:
    lda ZP_PI_DIRTY
    and #$10
    bne :+
    jmp @p6
:
    lda ZP_PI_DIRTY
    and #$EF
    sta ZP_PI_DIRTY
    lda ZP_PI_TAB
    cmp #1
    bne :+
    jmp @draw_agent_bot
:
    cmp #2
    bne @prompt_bar
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    ldx PI_BENCH_ENV
    lda pi_env_lo,x
    sta ZP_PI_PTR
    lda pi_env_hi,x
    sta ZP_PI_PTR+1
    jsr pi_puts
    lda PI_HASH_BANK
    cmp #32
    bcc @hash_busy
    lda PI_HASH_HI
    jsr pi_put_hex
    lda PI_HASH_LO
    jsr pi_put_hex
    jmp @done
@hash_busy:
    lda #'.'
    ldx #4
@dots:
    sta PPUDATA
    dex
    bne @dots
    jmp @done
@prompt_bar:
    ; Row 13 ($21A2): Active Input Bar (YOU: or SYS:) + TOKS:XX
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    lda PI_EDIT_SYS
    bne @in_sys
    lda #<str_in_you
    sta ZP_PI_PTR
    lda #>str_in_you
    sta ZP_PI_PTR+1
    jsr pi_puts
    ldx #0
@iu_lp:
    cpx PI_USER_LEN
    bcc @iu_ch
    beq @iu_cur
    lda #$20
    jmp @iu_w
@iu_cur:
    lda #'_'                        ; visible typing cursor!
    jmp @iu_w
@iu_ch:
    lda PI_USER_BUF,x
@iu_w:
    sta PPUDATA
    inx
    cpx #15
    bne @iu_lp
    jmp @in_toks
@in_sys:
    lda #<str_in_sys
    sta ZP_PI_PTR
    lda #>str_in_sys
    sta ZP_PI_PTR+1
    jsr pi_puts
    ldx #0
@is_lp:
    cpx PI_SYS_LEN
    bcc @is_ch
    beq @is_cur
    lda #$20
    jmp @is_w
@is_cur:
    lda #'_'
    jmp @is_w
@is_ch:
    lda PI_SYS_BUF,x
@is_w:
    sta PPUDATA
    inx
    cpx #15
    bne @is_lp
@in_toks:
    lda #' '
    sta PPUDATA
    lda #'T'
    sta PPUDATA
    lda #':'
    sta PPUDATA
    lda PI_TOK_CNT
    jsr pi_put_2d

    ; Row 15 ($21E2): Studio Tool Output / Status Line
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$E2
    sta PPUADDR
    ldx PI_LAST_TOOL
    lda pi_tl_lo,x
    sta ZP_PI_PTR
    lda pi_tl_hi,x
    sta ZP_PI_PTR+1
    jsr pi_puts
    lda PI_LAST_TOOL
    beq @p5_end
    lda PI_TOOL_VAL
    jsr pi_put_2d
    lda #' '                        ; clear trailing col 27 from THINKING bar!
    sta PPUDATA
@p5_end:
    jmp @done

@draw_agent_bot:
    ; Row 21 ($22A2): Voice $4011 + Row 23 ($22E2): Sampling / Custom Edit
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    lda ZP_PI_KX
    cmp #2
    bne :+
    lda #$1E
    jmp @ag_v1
:
    lda #' '
@ag_v1:
    sta PPUDATA
    lda PI_VOICE_ON
    bne @ag_von
    lda #<str_ag_voff
    sta ZP_PI_PTR
    lda #>str_ag_voff
    sta ZP_PI_PTR+1
    jmp @ag_vp
@ag_von:
    lda #<str_ag_von
    sta ZP_PI_PTR
    lda #>str_ag_von
    sta ZP_PI_PTR+1
@ag_vp:
    jsr pi_puts

    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$E2
    sta PPUADDR
    lda ZP_PI_KX
    cmp #3
    bne :+
    lda #$1E
    jmp @ag_s1
:
    lda #' '
@ag_s1:
    sta PPUDATA
    lda PI_SAMPLE_TOP4
    bne @ag_t4
    lda #<str_ag_grd
    sta ZP_PI_PTR
    lda #>str_ag_grd
    sta ZP_PI_PTR+1
    jmp @ag_sp
@ag_t4:
    lda #<str_ag_top4
    sta ZP_PI_PTR
    lda #>str_ag_top4
    sta ZP_PI_PTR+1
@ag_sp:
    jsr pi_puts
    jmp @done

    ; P6: Live Benchmark Telemetry Panel ($20, Row 21: $22A2 & Row 23: $22E2)
@p6:
    lda ZP_PI_DIRTY
    and #$20
    bne :+
    jmp @drain
:
    lda ZP_PI_DIRTY
    and #$DF
    sta ZP_PI_DIRTY
    lda ZP_PI_TAB
    cmp #2
    beq :+
    jmp @drain
:
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    lda #<str_bm_ttft
    sta ZP_PI_PTR
    lda #>str_bm_ttft
    sta ZP_PI_PTR+1
    jsr pi_puts
    lda PI_BM_TTFT_HI
    jsr pi_put_hex
    lda PI_BM_TTFT_LO
    jsr pi_put_hex
    lda #'F'
    sta PPUDATA
    lda #<str_bm_tot
    sta ZP_PI_PTR
    lda #>str_bm_tot
    sta ZP_PI_PTR+1
    jsr pi_puts
    lda PI_BM_TOT_HI
    jsr pi_put_hex
    lda PI_BM_TOT_LO
    jsr pi_put_hex
    lda #<str_bm_pad1
    sta ZP_PI_PTR
    lda #>str_bm_pad1
    sta ZP_PI_PTR+1
    jsr pi_puts

    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$E2
    sta PPUADDR
    lda #<str_bm_crc
    sta ZP_PI_PTR
    lda #>str_bm_crc
    sta ZP_PI_PTR+1
    jsr pi_puts
    lda PI_BM_CRC_HI
    jsr pi_put_hex
    lda PI_BM_CRC_LO
    jsr pi_put_hex
    lda #<str_bm_sat
    sta ZP_PI_PTR
    lda #>str_bm_sat
    sta ZP_PI_PTR+1
    jsr pi_puts
    lda ZP_SAT_LO
    jsr pi_put_2d
    lda #<str_bm_pad2
    sta ZP_PI_PTR
    lda #>str_bm_pad2
    sta ZP_PI_PTR+1
    jsr pi_puts
    jmp @done

    ; P7: Live 60 Hz Thinking / Processing Progress Bar on Row 15 ($21E2) (~420 cyc!)
    ; Updates at ~4 Hz whenever ZP_PI_LIVE != 0 so the player ALWAYS sees active 6502 work!
@drain:
    lda ZP_PI_LIVE
    beq @drain_ring
    lda PI_UPTIME_LO
    and #$0F
    bne @drain_ring
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$E2
    sta PPUADDR
    ; Pulsing 2bpp LED ($FE bright / $1D dim)
    lda PI_UPTIME_LO
    and #$10
    beq @led_dim
    lda #$FE
    jmp @led_w
@led_dim:
    lda #$1D
@led_w:
    sta PPUDATA
    lda #<str_pi_thk
    sta ZP_PI_PTR
    lda #>str_pi_thk
    sta ZP_PI_PTR+1
    jsr pi_puts
    ; Live Layer digit ('1'..'5') from runtime ZP_LAYER
    lda ZP_LAYER
    cmp #5
    bcc :+
    lda #4
:
    clc
    adc #'1'
    sta PPUDATA
    lda #<str_pi_thk2
    sta ZP_PI_PTR
    lda #>str_pi_thk2
    sta ZP_PI_PTR+1
    jsr pi_puts
    ; 8-segment live progress bar (filled '#' for layer/phase progress, '.' remaining)
    lda ZP_LAYER
    clc
    adc #1
    ldy ZP_PHASE
    cpy #4
    bcc :+
    clc
    adc #2
:
    sta ZP_NMI_TMP0
    ldx #0
@bar_lp:
    cpx ZP_NMI_TMP0
    bcs @bar_dot
    lda #'#'
    jmp @bar_w
@bar_dot:
    lda #'.'
@bar_w:
    sta PPUDATA
    inx
    cpx #8
    bne @bar_lp
    lda #<str_pi_thk3
    sta ZP_PI_PTR
    lda #>str_pi_thk3
    sta ZP_PI_PTR+1
    jsr pi_puts
    jmp @done

    ; Drain up to 4 ASCII chars/frame from PI_RING -> Rows 9..10 ($2122 / $2142)
@drain_ring:
    ldx #4
@dlp:
    lda ZP_PI_R_TAIL
    cmp ZP_PI_R_HEAD
    beq @done
    tay
    lda PI_RING,y
    pha
    iny
    tya
    and #$3F
    sta ZP_PI_R_TAIL
    pla
    cmp #$20
    bcc @dnx
    cmp #$7F
    bcs @dnx
    ldy ZP_PI_ROW
    cpy #2
    bcs @dnx
    pha
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda pi_out_lo,y
    clc
    adc ZP_PI_COL
    sta PPUADDR
    pla
    sta PPUDATA
    inc ZP_PI_COL
    lda ZP_PI_COL
    cmp #26
    bcc @dnx
    lda #0
    sta ZP_PI_COL
    inc ZP_PI_ROW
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

; -----------------------------------------------------------------------------
; Boot Static 2bpp Studio Workstation Frame & Helpers (PPU off!)
; -----------------------------------------------------------------------------
pi_draw_frame:
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$42
    sta PPUADDR
    lda #<str_pi_hdr
    sta ZP_PI_PTR
    lda #>str_pi_hdr
    sta ZP_PI_PTR+1
    jsr pi_puts

    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$C2
    sta PPUADDR
    lda #<pi_box_top
    sta ZP_PI_PTR
    lda #>pi_box_top
    sta ZP_PI_PTR+1
    jsr pi_puts

    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$62
    sta PPUADDR
    lda #<pi_box_bot
    sta ZP_PI_PTR
    lda #>pi_box_bot
    sta ZP_PI_PTR+1
    jsr pi_puts

    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$02
    sta PPUADDR
    lda #<str_pi_guide_keys
    sta ZP_PI_PTR
    lda #>str_pi_guide_keys
    sta ZP_PI_PTR+1
    jsr pi_puts

    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$42
    sta PPUADDR
    lda #<str_pi_ctrl
    sta ZP_PI_PTR
    lda #>str_pi_ctrl
    sta ZP_PI_PTR+1
    jmp pi_puts

pi_latch_bench_crc:
    lda ZP_CRC_LO
    sta PI_BM_CRC_LO
    lda ZP_CRC_HI
    sta PI_BM_CRC_HI
    rts

; Read the NMI-owned frame counter consistently across a low-byte wrap.
pi_read_frames:
    ldx ZP_PI_BM_F_HI
    lda ZP_PI_BM_F_LO
    cpx ZP_PI_BM_F_HI
    bne pi_read_frames
    rts

; CRC-16/CCITT over the entire immutable 512 KiB PRG payload. Scan one page
; while Bench is idle. The next poll services input before another page.
pi_hash_page:
    lda ZP_CRC_LO
    pha
    lda ZP_CRC_HI
    pha
    lda PI_HASH_LO
    sta ZP_CRC_LO
    lda PI_HASH_HI
    sta ZP_CRC_HI
    lda PI_HASH_BANK
    jsr mapper_set_prg_bank
    lda PI_HASH_PAGE
    ora #$80
    sta ZP_XPTR+1
    lda #0
    sta ZP_XPTR
    tay
@byte:
    lda (ZP_XPTR),y
    jsr crc16_update_byte
    iny
    bne @byte
    lda ZP_CRC_LO
    sta PI_HASH_LO
    lda ZP_CRC_HI
    sta PI_HASH_HI
    pla
    sta ZP_CRC_HI
    pla
    sta ZP_CRC_LO
    inc PI_HASH_PAGE
    lda PI_HASH_PAGE
    cmp #64
    bcc @done
    lda #0
    sta PI_HASH_PAGE
    inc PI_HASH_BANK
    lda PI_HASH_BANK
    cmp #32
    bne @done
    lda ZP_PI_DIRTY
    ora #$10
    sta ZP_PI_DIRTY
@done:
    rts

pi_draw_kbd_row:
    bit PPUSTATUS
    lda pi_kr_hi,y
    sta PPUADDR
    lda pi_kr_lo,y
    sta PPUADDR
    tya
    pha
    cpy #2
    bne :+
    lda PI_EDIT_SYS
    beq :+
    iny
:
    lda pi_ks_lo,y
    sta ZP_PI_PTR
    lda pi_ks_hi,y
    sta ZP_PI_PTR+1
    ldx #0
@kc_lp:
    pla
    pha
    cmp ZP_PI_KY
    bne @kc_blank
    cpx ZP_PI_KX
    bne @kc_blank
    lda #$1E                        ; 2bpp bright keyboard cursor!
    jmp @kc_sp
@kc_blank:
    lda #' '
@kc_sp:
    sta PPUDATA
    txa
    tay
    lda (ZP_PI_PTR),y
    sta PPUDATA
    inx
    cpx #13
    bne @kc_lp
    ; Cover the two columns that wider AGENT and SYS rows leave behind.
    lda #' '
    sta PPUDATA
    sta PPUDATA
    pla
    cmp #2
    bne @kc_ret
    ; The CHAT tab has no row 23; wipe the BENCH and SYS CRC line.
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$E2
    sta PPUADDR
    lda #' '
    ldx #28
@kc_clr:
    sta PPUDATA
    dex
    bne @kc_clr
@kc_ret:
    rts

pi_puts:
    ldy #0
@lp:
    lda (ZP_PI_PTR),y
    beq @dn
    sta PPUDATA
    iny
    bne @lp
@dn:
    rts

pi_put_2d:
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

pi_put_hex:
    pha
    lsr a
    lsr a
    lsr a
    lsr a
    tax
    lda pi_hex,x
    sta PPUDATA
    pla
    and #$0F
    tax
    lda pi_hex,x
    sta PPUDATA
    rts

; =============================================================================
; Static Tables, Keyboard Layout & System Prompt Presets
; =============================================================================
pi_pal_green:   .byte $0F, $1A, $2A, $3A
pi_pal_amber:   .byte $0F, $17, $27, $37
pi_hex:         .byte "0123456789ABCDEF"
pi_out_lo:      .byte $22, $42
pi_bm_plo:      .byte <pi_bm_p0, <pi_bm_p1, <pi_bm_p2, <pi_bm_p3
pi_bm_phi:      .byte >pi_bm_p0, >pi_bm_p1, >pi_bm_p2, >pi_bm_p3
pi_bm_plen:     .byte 2, 6, 5, 4
pi_bm_p0:       .word 1, 403                         ; STD:  BOS + " Once"
pi_bm_p1:       .word 1, 291, 272, 379, 416, 422     ; JOKE: "The funny"
pi_bm_p2:       .word 1, 291, 284, 414, 289          ; POEM: "The moon"
pi_bm_p3:       .word 1, 385, 328, 261               ; TALE: "One day a"

pi_bm_sub_lo:   .byte <str_bm_s0, <str_bm_s1, <str_bm_s2, <str_bm_s3
pi_bm_sub_hi:   .byte >str_bm_s0, >str_bm_s1, >str_bm_s2, >str_bm_s3
pi_bm_pfx_lo:   .byte <str_bm_x0, <str_bm_x1, <str_bm_x2, <str_bm_x3
pi_bm_pfx_hi:   .byte >str_bm_x0, >str_bm_x1, >str_bm_x2, >str_bm_x3

pi_kr_hi:       .byte $22, $22, $22
pi_kr_lo:       .byte $22, $62, $A2
pi_ks_lo:       .byte <ks_r0, <ks_r1, <ks_r2, <ks_sys
pi_ks_hi:       .byte >ks_r0, >ks_r1, >ks_r2, >ks_sys
pi_punct:       .byte " .,?!"
ks_r0:          .byte "ABCDEFGHIJKLM"
ks_r1:          .byte "NOPQRSTUVWXYZ"
ks_r2:          .byte "_.,?!<GONXT#C"
ks_sys:         .byte "_.,?!<OK   #C"

pi_qp_lo:       .byte <qp0, <qp1, <qp2, <qp3, <qp4
pi_qp_hi:       .byte >qp0, >qp1, >qp2, >qp3, >qp4
qp0:            .byte "Once", 0
qp1:            .byte "Hi!", 0
qp2:            .byte "The moon", 0
qp3:            .byte "One day,", 0
qp4:            .byte "Hello,", 0

pi_tab_lo:      .byte <tb0, <tb1, <tb2, <tb3, <tb_edit
pi_tab_hi:      .byte >tb0, >tb1, >tb2, >tb3, >tb_edit
tb_edit:        .byte "EDIT SYS  OK:SAVE SEL:CANCEL", 0
tb0:            .byte "[CHAT]  AGENT   BENCH   SYS ", 0
tb1:            .byte " CHAT  [AGENT]  BENCH   SYS ", 0
tb2:            .byte " CHAT   AGENT  [BENCH]  SYS ", 0
tb3:            .byte " CHAT   AGENT   BENCH  [SYS]", 0

pi_sys_lo:      .byte <sy0, <sy1, <sy2
pi_sys_hi:      .byte >sy0, >sy1, >sy2
sy0:            .byte "", 0          ; STORYTELLER: clean direct prompt
sy1:            .byte "One ", 0      ; SCOUT: adventure prefix
sy2:            .byte "She ", 0      ; ORACLE: narrator prefix

pi_prn_lo:      .byte <pn0, <pn1, <pn2, <pn3
pi_prn_hi:      .byte >pn0, >pn1, >pn2, >pn3
pn0:            .byte "STORYTELLER    ", 0
pn1:            .byte "SCOUT (One)    ", 0
pn2:            .byte "ORACLE (She)   ", 0
pn3:            .byte "CUSTOM [SRAM]  ", 0

pi_tl_lo:       .byte <tl0, <tl1, <tl2, <tl3, <tl4
pi_tl_hi:       .byte >tl0, >tl1, >tl2, >tl3, >tl4
tl0:            .byte "AGENT: READY ($4011 + Q9)   ", 0
tl1:            .byte "[TOOL:DICE] 6502 D20 ROLL:", 0
tl2:            .byte "[TOOL:CLK]  NTSC UPTIME  :", 0
tl3:            .byte "[TOOL:CHIME] 2A03 PING OK:", 0
tl4:            .byte "[TOOL:MEM]  PI01 SAVED T:", 0

pi_box_top:
    .byte $E0,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E2, 0
pi_box_bot:
    .byte $E5,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E7, 0

str_def_user:   .byte "Once", 0
str_pi_hdr:     .byte $FE," 6502 AGENT STUDIO    ",$1B," ",$1F,"  ", 0
str_pi_thk:     .byte " THINKING L", 0
str_pi_thk2:    .byte "/5 [", 0
str_pi_thk3:    .byte "] B", 0
str_pi_ai:      .byte "[AI] ", 0
str_pi_can:     .byte "[CANCELLED - READY]       ", 0
str_in_you:     .byte "YOU:", 0
str_in_sys:     .byte "SYS:", 0
str_ag_pr:      .byte "SYS PROMPT: ", 0
str_ag_ton:     .byte "AGENT TOOLS: ON  [Q9]      ", 0
str_ag_toff:    .byte "AGENT TOOLS: OFF           ", 0
str_ag_von:     .byte "READ ALOUD: $4011 DAC ON   ", 0
str_ag_voff:    .byte "READ ALOUD: MUTED          ", 0
str_ag_grd:     .byte "DECODE: GREEDY (A:TOP-4)   ", 0
str_ag_top4:    .byte "DECODE: TOP-4  (A:GREEDY)  ", 0
pi_env_lo: .byte <pi_unset,<pi_emu,<pi_console
pi_env_hi: .byte >pi_unset,>pi_emu,>pi_console
pi_unset:   .byte "B:UNSET    PRG CRC16:",0
pi_emu:     .byte "B:EMULATOR PRG CRC16:",0
pi_console: .byte "B:CONSOLE  PRG CRC16:",0
str_bm_hdr:     .byte $1E," LIVE 6502 BENCH (U/D, A)   ", 0
str_bm_s0:      .byte "MODE: STD  (BOS+Once) [GRD] ", 0
str_bm_s1:      .byte "MODE: JOKE (The funny) [T4] ", 0
str_bm_s2:      .byte "MODE: POEM (The moon)  [T4] ", 0
str_bm_s3:      .byte "MODE: TALE (One day a) [T4] ", 0
str_bm_x0:      .byte "[STD] ", 0
str_bm_x1:      .byte "[JOKE] The funny", 0
str_bm_x2:      .byte "[POEM] The moon", 0
str_bm_x3:      .byte "[TALE] One day a", 0
str_bm_ttft:    .byte "TTFT:", 0
str_bm_tot:     .byte "  4-TOK:", 0
str_bm_pad1:    .byte "F   ", 0
str_bm_crc:     .byte "CRC:0x", 0
str_bm_sat:     .byte "   RES SAT:", 0
str_bm_pad2:    .byte "      ", 0
str_sy_l1:      .byte "2A03 1.79MHZ BASE STORY LLM ", 0
str_sy_l2:      .byte "A:PALETTE  B:RESET SETTINGS ", 0
str_sy_arm:     .byte "B AGAIN = RESET ALL SETTINGS", 0
pi_guide_lo: .byte <pi_no_fact,<pi_six,<pi_nine,<pi_clear_fact,<pi_log_six,<pi_log_nine
pi_guide_hi: .byte >pi_no_fact,>pi_six,>pi_nine,>pi_clear_fact,>pi_log_six,>pi_log_nine
pi_no_fact: .asciiz "GUIDE: NO BELL TIME FILED."
pi_six: .asciiz "HARBOR LOG: BELL AT SIX."
pi_nine: .asciiz "HARBOR LOG: BELL AT NINE."
pi_clear_fact: .asciiz "HARBOR LOG CLEARED."
pi_log_six: .asciiz "FILED: BELL AT SIX."
pi_log_nine: .asciiz "CORRECTED: BELL AT NINE."
str_pi_guide_keys: .asciiz "CHAT ST+UP:LOG ST+R:LOOKUP  "
str_pi_ctrl:    .byte "SEL:TAB A:KEY ST:SEND B:BS  ", 0
str_pi_blank:   .byte "                            ", 0
str_pi_ctrl1:   .byte "SEL:TAB U/D:ROW A/L/R:CHANGE", 0
str_pi_ctrl2:   .byte "SEL:TAB A:RUN B:LABEL D:MODE", 0
str_pi_ctrl3:   .byte "SEL:TAB A:PALETTE B:RESET   ", 0
pi_keys_lo: .byte <str_pi_guide_keys, <str_pi_blank, <str_pi_blank, <str_pi_blank
pi_keys_hi: .byte >str_pi_guide_keys, >str_pi_blank, >str_pi_blank, >str_pi_blank
pi_ctrl_lo: .byte <str_pi_ctrl, <str_pi_ctrl1, <str_pi_ctrl2, <str_pi_ctrl3
pi_ctrl_hi: .byte >str_pi_ctrl, >str_pi_ctrl1, >str_pi_ctrl2, >str_pi_ctrl3

.include "src/kernels/dac_speech.inc"
.include "src/runtime/tokens4nes_rt_bundle.inc"
