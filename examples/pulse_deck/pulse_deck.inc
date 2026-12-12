; =============================================================================
; PULSE DECK - Endless LLM-Driven 2A03 Electronica Groovebox (100% 6502)
; =============================================================================
; Independent SXROM NES cartridge built on src/runtime/tokens4nes_rt_bundle.inc.
; Architecture:
;   - 60 Hz NMI Real-Time 4-Channel 2A03 Synthesizer (ZERO mapper writes!):
;       Pulse 1  ($4000-$4003): Lead synth / acid line / chord stabs
;       Pulse 2  ($4004-$4007): Detuned fifth harmony / rolling trance arps
;       Triangle ($4008-$400B): Pumping sub-bassline following chord root
;       Noise    ($400C-$400F): Electronic kick punch, claps, 16th hi-hats
;   - Continuous Background 6502 stories260K Music Director:
;       While the 60 Hz groove pumps uninterrupted in NMI (and live 2bpp
;       spectrum VU bars + 16-step LED playhead dance on screen), the main
;       CPU continuously runs stories260K inference. Each real generated token
;       mutates the active 16-step melody, chord progression, and drum energy
;       strictly inside the active genre's harmonic scale -- just leave it
;       playing for endless evolving 8-bit electronica!
;   - Controls:
;       L/R    : Switch vibe (HOUSE / TRANCE / CHILL / TECHNO) on the fly
;       U/D    : Adjust BPM tempo (faster / slower)
;       A      : Instant synth drop / energy fill + remix
;       B      : Toggle AUTO-JAM (cancels/pauses LLM while beat keeps playing)
;       SELECT : Club Phosphor Green / Warm Amber toggle
;       START  : Mute / Unmute 2A03 audio
; =============================================================================

.include "tables/table_defs.inc"
.include "src/zp_defs.inc"
.include "src/nes_hw.inc"

APU_TRI_CTRL    = $4008
APU_TRI_LO      = $400A
APU_TRI_HI      = $400B

ZP_PD_GENRE     = $B0   ; 0=HOUSE, 1=TRANCE, 2=CHILL, 3=TECHNO
ZP_PD_STEP      = $B1   ; 0..15 current 16th-note step (NMI-owned)
ZP_PD_TICK      = $B2   ; frame countdown to next step (NMI-owned)
ZP_PD_TEMPO     = $B3   ; frames per 16th-note step (5..12)
ZP_PD_BAR       = $B4   ; 0..3 current bar index (NMI-owned)
ZP_PD_LIVE      = $B5   ; 1=stories260K generating next mutation
ZP_PD_REQ_ID    = $B6   ; active #22 runtime request ID
ZP_PD_DIRTY     = $B7   ; bit0=hdr/genre, bit1=pal, bit2=clr_tok, bit3=vu+leds, bit4=status
ZP_PD_COL       = $B8   ; token ticker column 0..25
ZP_PD_R_HEAD    = $B9
ZP_PD_R_TAIL    = $BA
ZP_PD_PAD_NEW   = $BB
ZP_PD_PAD_OLD   = $BC
ZP_PD_PTR       = $BD   ; 2B NMI scratch pointer ($BD-$BE)
ZP_PD_MUTED     = $BF   ; 0=audio ON, 1=muted

PD_MEL          = $0200 ; 16B Lead melody scale indices (0..15, $FF=rest)
PD_ARP          = $0210 ; 16B Harmony / arp scale indices (0..15, $FF=rest)
PD_BASS         = $0220 ; 16B Sub-bass scale indices (0..7, $FF=rest)
PD_DRUM         = $0230 ; 16B Drum hits (bit0=kick, bit1=clap, bit2=hat)
PD_CHORD        = $0240 ; 4B Bar chord root transpose (0..5)
PD_VU           = $0244 ; 8B Live 8-band spectrum analyzer heights (0..3)
PD_AUTO_JAM     = $0250 ; 1=continuous autonomous LLM evolution ON
PD_PAL_AMBER    = $0251 ; 0=club green, 1=club amber
PD_EVOLVES      = $0252 ; live LLM mutation counter (0..99)
PD_PHRASE       = $0253 ; rotating prompt phrase index (0..3)
PD_DROP_CNT     = $0254 ; active drop/fill bar flag
PD_P1_VOL       = $0255 ; 60 Hz software envelope volume for Pulse 1 (0..15)
PD_P2_VOL       = $0256 ; 60 Hz software envelope volume for Pulse 2 (0..15)
PD_NOI_VOL      = $0257 ; 60 Hz software envelope volume for Noise drums (0..15)
PD_KICK_F       = $0258 ; 808 Triangle pitch-drop kick frame counter (0..3)
PD_PENDING      = $0259 ; published last, consumed before the downbeat
PD_EDIT_STEP    = $025A ; one offbeat under the locked lead and bass
PD_EDIT_NOTE    = $025B
PD_LAST_STEP    = $025C
PD_LAST_NOTE    = $025D
PD_UNDO_READY   = $025E
PD_TOKEN_LO     = $025F
PD_TOKEN_HI     = $0260
PD_LAST_TOKEN   = $0261 ; 2B accepted token ID
PD_SCORE_REV    = $0263
PD_BARS         = $0264
PD_FINISHED     = $0265
PD_SEED         = $0266
PD_RULES        = $0267
PD_EPOCH        = $0268
PD_JOB_EPOCH    = $0269
PD_EDIT_EPOCH   = $026A
PD_PIN          = $026B
PD_NEW_SEED     = $026C
PD_UNDO_REQ     = $026D
PD_RING         = $0280 ; 64B ASCII ticker ring ($0280-$02BF)
PD_PROMPT_LEN   = 2             ; KV positions per phrase: prompt plus generated tokens
PD_MAX_GEN      = 4

.ifdef SECOND_SHIFT
MODEL_HAS_ACTION_HEAD = 1
SS_RULE_BRIEF = $02D2          ; 1 space or 2 lift for the written arranger
SS_COVER = $02D1               ; four-bar extension budget, 0 for quiet draft
SS_HOOK = $02D0                ; original rise, descending hook, repeated note
SS_REQUEST = $026E              ; 1 space, 2 lift
SS_ACTIVE = $026F
SS_ARMED = $0270
SS_MODEL_TAKE = $0271
SS_BRIEF = $0272
SS_REV = $0273
SS_COUNT = $0274
SS_CHOICE = $0275
SS_BEST_HI = $0276
SS_OPS = $0277                  ; staged pair
SS_ACCEPTED = $0279
SS_PROMPT = $02C0               ; three 16-bit IDs
SS_TAKE_OPS = $02C6             ; immutable pair for the playing take
SS_CLEAR_PROGRESS = $02CF       ; erase completed progress on its own vblank
SS_ARMED_REV = $02CE             ; immutable revision of the published draft
SS_CONSUMED = $02CD             ; last request revision acknowledged by main
SS_REVERT = $02C8
SS_SAVED_LANE = $02C9           ; four offbeats before the return edit
.endif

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

    ; Upload full 4 KiB 2bpp font + synth groovebox console atlas ($00-$FF)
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

    ; Draw static 2bpp DJ Groovebox / Synth Console chassis while PPU is off!
    jsr pd_draw_deck

    ; Enable all 4 stock 2A03 synth channels (Pulse1 + Pulse2 + Triangle + Noise)
    lda #$0F
    sta APU_STATUS

    lda #0
    sta ZP_PD_GENRE                 ; default: HOUSE (128 BPM)
    sta ZP_PD_STEP
    sta ZP_PD_BAR
    sta ZP_PD_LIVE
    sta ZP_PD_MUTED
    sta ZP_TOP_K
    sta PD_PAL_AMBER
    sta PD_EVOLVES
    sta PD_PHRASE
    sta PD_DROP_CNT
    lda #1
    sta ZP_PD_TICK
    sta PD_AUTO_JAM                 ; autonomous endless LLM evolution ON!
    jsr pd_load_genre_preset

.ifdef SECOND_SHIFT
    lda #$1B                        ; hdr/genre($01) + pal($02) + vu/leds($08) + status($10)
    sta ZP_PD_DIRTY
.else
    lda #1                          ; gallery hint on row 21
    sta PD_SV_NOTE
    lda #$3B                        ; as above, plus the gallery note ($20)
    sta ZP_PD_DIRTY
.endif
    lda #$FF                        ; first pad sample seeds levels without firing held controls
    sta ZP_PD_PAD_OLD

    bit PPUSTATUS
@vw: bit PPUSTATUS
    bpl @vw
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
.ifdef SECOND_SHIFT
    lda #1
    sta PD_RULES
    lda #3
    sta ZP_PD_GENRE
    jsr pd_load_genre_preset
    lda #0
    sta PD_AUTO_JAM
.endif
    lda #$80
    sta PPUCTRL
    lda #$0A
    sta PPUMASK
.ifndef SECOND_SHIFT
    jsr pd_begin_ai_phrase
.endif

pd_main:
.ifdef SECOND_SHIFT
    jsr ss_service
.endif
    lda PD_NEW_SEED
    beq :+
    lda #0
    sta PD_NEW_SEED
    lda PD_SEED
    sta PD_PHRASE
    jsr pd_load_genre_preset
:
    ; Always service pad presses first so genre/BPM/drop/mute feel instant!
    lda ZP_PD_PAD_NEW
    beq @check_ai
    pha
    lda #0
    sta ZP_PD_PAD_NEW
    pla
    tax
    jsr pd_handle_pad

@check_ai:
    lda ZP_PD_LIVE
    bne @do_step
    lda PD_AUTO_JAM
.ifdef SECOND_SHIFT
    beq pd_main
.else
    bne @jam
    lda PD_SV_REQ
    beq :+
    jsr pd_gallery_service
:
    jsr pd_ram_lock             ; idle: PRG-RAM off until the next job or save
    jmp pd_main
@jam:
    jsr pd_ram_unlock
.endif
    jsr pd_begin_ai_phrase
    jmp pd_main

@do_step:
    jsr rt_step
    cmp #RT_FRAG
    beq @frag
    cmp #RT_DONE
    beq @done
    cmp #RT_CANCEL
    beq @cancel
    cmp #RT_BUSY
    bne :+
    jmp pd_main
:
    jmp @cancel

@frag:
    lda ZP_PD_REQ_ID
    jsr rt_get_fragment
    beq :+
.ifdef SECOND_SHIFT
    jsr ss_capture_action
.else
    jsr pd_apply_live_token
.endif
:
    jmp pd_main

@done:
    lda ZP_PD_REQ_ID
    jsr rt_get_fragment
    beq :+
.ifdef SECOND_SHIFT
    jsr ss_capture_action
.else
    jsr pd_apply_live_token
.endif
:
    lda #0
    sta ZP_PD_LIVE
.ifdef SECOND_SHIFT
    jsr ss_finish_draft
.endif
    inc PD_PHRASE
    lda PD_PHRASE
    and #$03
    sta PD_PHRASE
    lda ZP_PD_DIRTY
    ora #$10
    sta ZP_PD_DIRTY
    jmp pd_main

@cancel:
    lda #0
.ifdef SECOND_SHIFT
    sta SS_ACTIVE
.endif
    sta ZP_PD_LIVE
    sta ZP_PD_R_HEAD
    sta ZP_PD_R_TAIL
    lda ZP_PD_DIRTY
    ora #$14
    sta ZP_PD_DIRTY
    lda #<str_pd_paused
    sta ZP_XPTR
    lda #>str_pd_paused
    sta ZP_XPTR+1
    jsr pd_push_str
    jmp pd_main

; -----------------------------------------------------------------------------
; Pad Controls (Responsive anytime!)
; -----------------------------------------------------------------------------
pd_handle_pad:
.ifdef SECOND_SHIFT
    lda PD_FINISHED
    bne @ignore
    txa
    and #$10
    beq @ignore
    jmp pd_toggle_mute
@ignore:
    rts
ss_restart:
    lda #0
    sta PD_BARS
    sta SS_ACCEPTED
    sta SS_REVERT
    sta ZP_PD_STEP
    sta ZP_PD_BAR
    sta PD_EVOLVES
    sta PD_SCORE_REV
    sta PD_UNDO_REQ
    sta ZP_PD_MUTED
    sta PD_P1_VOL
    sta PD_P2_VOL
    sta PD_NOI_VOL
    sta PD_KICK_F
    ldx #7
@clear_vu:
    sta PD_VU,x
    dex
    bpl @clear_vu
    jsr pd_load_genre_preset
    jsr ss_apply_hook
    lda #1
    sta ZP_PD_TICK
    lda #$0F
    sta APU_STATUS
    lda #$1B
    sta ZP_PD_DIRTY
    lda #0
    sta PD_FINISHED
    rts
.endif
@ordinary:
    ; RIGHT ($01): next electronica genre
    txa
    and #$01
    beq @chk_l
    lda ZP_PD_GENRE
    clc
    adc #1
    and #$03
    sta ZP_PD_GENRE
    jsr pd_load_genre_preset
    lda ZP_PD_DIRTY
    ora #$11
    sta ZP_PD_DIRTY
    rts

@chk_l:
    txa
    and #$02
    beq @chk_up
    lda ZP_PD_GENRE
    sec
    sbc #1
    and #$03
    sta ZP_PD_GENRE
    jsr pd_load_genre_preset
    lda ZP_PD_DIRTY
    ora #$11
    sta ZP_PD_DIRTY
    rts

@chk_up:
    ; UP ($08): faster BPM (decrease frames/step down to 5)
    txa
    and #$08
    beq @chk_dn
    lda ZP_PD_TEMPO
    cmp #6
    bcc @up_dn
    dec ZP_PD_TEMPO
@up_dn:
    lda ZP_PD_DIRTY
    ora #$01
    sta ZP_PD_DIRTY
    rts

@chk_dn:
    ; DOWN ($04): slower BPM (increase frames/step up to 12)
    txa
    and #$04
    beq @chk_sel
    lda ZP_PD_TEMPO
    cmp #12
    bcs @dn_dn
    inc ZP_PD_TEMPO
@dn_dn:
    lda ZP_PD_DIRTY
    ora #$01
    sta ZP_PD_DIRTY
    rts

@chk_sel:
    ; SELECT ($20): Club Phosphor Green / Warm Amber toggle
    txa
    and #$20
    beq @chk_st
    lda PD_PAL_AMBER
    eor #1
    sta PD_PAL_AMBER
    lda ZP_PD_DIRTY
    ora #$02
    sta ZP_PD_DIRTY
    rts

@chk_st:
pd_toggle_mute = *
    ; START ($10): Mute / Unmute 2A03 audio
    txa
    and #$10
    beq @chk_b
    lda ZP_PD_MUTED
    eor #1
    sta ZP_PD_MUTED
    beq @unmute
    lda #$00
    sta APU_STATUS
    jmp @st_dr
@unmute:
    lda #$0F
    sta APU_STATUS
@st_dr:
    lda ZP_PD_DIRTY
    ora #$10
    sta ZP_PD_DIRTY
    rts

@chk_b:
    ; B ($40): Toggle AUTO-JAM ON/OFF (if paused while idle, restart cleanly!)
    txa
    and #$40
    beq @chk_a
    lda PD_RULES
    bne @pad_ret
    lda PD_AUTO_JAM
    eor #1
    sta PD_AUTO_JAM
    lda ZP_PD_DIRTY
    ora #$10
    sta ZP_PD_DIRTY
    rts

@chk_a:
    ; A ($80): Instant Drop / Energy Fill + Pattern Remix!
    txa
    and #$80
    beq @pad_ret
    lda #16
    sta PD_DROP_CNT
    jsr pd_remix_fill
    lda ZP_PD_DIRTY
    ora #$10
    sta ZP_PD_DIRTY
@pad_ret:
    rts

; -----------------------------------------------------------------------------
; Load Genre Musical Preset (16-step Melody, Arp, Bass, Drums, Chord Root, BPM)
; -----------------------------------------------------------------------------
pd_load_genre_preset:
    lda #0
    sta PD_PENDING
    sta PD_UNDO_REQ
    sta PD_UNDO_READY
    ldx ZP_PD_GENRE
    lda pd_genre_tempo,x
    sta ZP_PD_TEMPO
    ; Offset = genre * 16
    txa
    asl a
    asl a
    asl a
    asl a
    tay
    ldx #0
@cp:
    lda pd_mel_presets,y
    sta PD_MEL,x
    lda pd_arp_presets,y
    sta PD_ARP,x
    lda pd_bass_presets,y
    sta PD_BASS,x
    lda pd_drum_presets,y
    sta PD_DRUM,x
    iny
    inx
    cpx #16
    bne @cp

    ; Load 4-bar chord root progression for active genre
    lda ZP_PD_GENRE
    asl a
    asl a
    tay
    ldx #0
@cc:
    lda pd_chord_presets,y
    sta PD_CHORD,x
    iny
    inx
    cpx #4
    bne @cc
    rts

; Instant energy fill / remix triggered by A button
pd_remix_fill:
    ldx #0
@rf:
    lda PD_MEL,x
    cmp #$FF
    beq @rf_nxt
    clc
    adc #2
    and #$0F
    sta PD_MEL,x
@rf_nxt:
    lda PD_DRUM,x
    ora #$04                        ; boost 16th hi-hats on drop!
    sta PD_DRUM,x
    inx
    cpx #16
    bne @rf
    rts

; -----------------------------------------------------------------------------
; Autonomous Background stories260K Phrase Launcher
; -----------------------------------------------------------------------------
pd_begin_ai_phrase:
    lda PD_EPOCH
    sta PD_JOB_EPOCH
    lda PD_RULES
    bne @skip_ai
    lda ZP_SELFTEST
    cmp #1
    bne @skip_ai
    lda #0
    sta ZP_PD_R_HEAD
    sta ZP_PD_R_TAIL
    lda ZP_PD_DIRTY
    ora #$04                        ; clear ticker before pushing prefix
    sta ZP_PD_DIRTY
    lda #<str_pd_ai_pfx
    sta ZP_XPTR
    lda #>str_pd_ai_pfx
    sta ZP_XPTR+1
    jsr pd_push_str

    ; Prompt selected from (genre + phrase) & 3 for rich musical variety
    lda ZP_PD_GENRE
    clc
    adc PD_PHRASE
    and #$03
    tax
    lda pd_pr_lo,x
    sta ZP_RT_PROMPT_PTR
    lda pd_pr_hi,x
    sta ZP_RT_PROMPT_PTR+1
    lda #PD_PROMPT_LEN
    sta ZP_RT_PROMPT_LEN
    lda #PD_MAX_GEN
    sta ZP_RT_MAX_GEN
    jsr rt_begin_job
    bcs @skip_ai
    sta ZP_PD_REQ_ID
    lda #1
    sta ZP_PD_LIVE
    lda PD_JOB_EPOCH
    cmp PD_EPOCH
    beq @skip_ai
    lda #1
    sta ZP_RT_CANCEL_REQ
@skip_ai:
    rts

; -----------------------------------------------------------------------------
; Live LLM Token -> Harmonic Pattern Evolution!
; Maps real stories260K output bytes + running CRC-16 into smooth in-key
; melody/arp/chord mutations without breaking the 60 Hz groove.
; -----------------------------------------------------------------------------
pd_apply_live_token:
    sta ZP_CNT
    ; 1. Stream decoded token text to on-screen [AI JAM] ticker
    ldy #0
@tk_lp:
    lda PRG_TOK_BUF,y
    jsr pd_ring_push
    iny
    cpy ZP_CNT
    bne @tk_lp

    ; Propose a single offbeat harmony edit. Timing, lead, bass and drums
    ; belong to the written groove. Publish the candidate only after its data.
    lda PD_PIN
    ora PD_PENDING
    bne @queued
    lda PD_JOB_EPOCH
    sta PD_EDIT_EPOCH
    lda ZP_EMIT_TOK
    sta PD_TOKEN_LO
    eor PD_SEED
    and #3
    asl a
    clc
    adc #9
    sta PD_EDIT_STEP
    lda ZP_EMIT_HI
    sta PD_TOKEN_HI
    lda PRG_TOK_BUF
    eor ZP_CRC_HI
    and #7
    clc
    adc #3
    ldx PD_EDIT_STEP
    cmp PD_ARP,x
    bne :+
    eor #1
:
    sta PD_EDIT_NOTE
    lda #1
    sta PD_PENDING
@queued:
    rts

; Called by NMI only, exactly before step zero. No bank switching.
pd_pad_chords:
    ; A chord requires buttons held in this poll and a fresh constituent edge.
    lda ZP_NMI_TMP0
    and #$20
    beq @ret
    lda ZP_NMI_TMP1
    beq @ret
    and #$20
    beq :+
    lda ZP_NMI_TMP0
    bne @match
:
    lda ZP_NMI_TMP1
@match:
    tax
    and #$08
    beq @try_rules
    lda PD_PIN
    eor #1
    sta PD_PIN
    lda #0
    sta PD_PENDING
.ifdef SECOND_SHIFT
    jsr pd_revoke
    lda #0
    sta SS_REQUEST
    sta SS_ARMED
    sta SS_COVER
    sta SS_RULE_BRIEF
.endif
    jmp @handled
@try_rules:
.ifndef SECOND_SHIFT
    txa
    and #$04
    beq @try_seed
    lda PD_RULES
    eor #1
    sta PD_RULES
    eor #1
    sta PD_AUTO_JAM
    jsr pd_revoke
    jmp @handled
@try_seed:
    txa
    and #1
    beq @try_undo
    lda PD_SEED
    clc
    adc #1
    and #3
    sta PD_SEED
    lda #1
    sta PD_NEW_SEED
    jsr pd_revoke
    jmp @handled
@try_undo:
    txa
    and #$80
    beq @try_gallery
    lda PD_UNDO_READY
    sta PD_UNDO_REQ
    jmp @handled
@try_gallery:
    jsr pd_gallery_chord
    bcc @ret
.else
    rts
.endif
@handled:
    lda #0
    sta ZP_NMI_TMP1
    lda ZP_PD_DIRTY
    ora #$10
    sta ZP_PD_DIRTY
@ret:
    rts

pd_revoke:
    inc PD_EPOCH
    lda #0
    sta PD_PENDING
    sta PD_UNDO_REQ
    lda #1
    sta ZP_RT_CANCEL_REQ
    rts

pd_bar_boundary:
    inc PD_BARS
.ifdef SECOND_SHIFT
    lda PD_BARS
    cmp #17
    bcc @arrange
    jsr ss_extend_song
    bcs @arrange
    lda #1
    sta PD_FINISHED
    lda ZP_PD_DIRTY
    ora #$10
    sta ZP_PD_DIRTY
    lda #0
    sta PD_AUTO_JAM
    sta PD_PENDING
    sta APU_STATUS
    rts
@arrange:
    jsr ss_undo_return
    lda ZP_PD_DIRTY
    ora #$10
    sta ZP_PD_DIRTY
    lda PD_BARS
    ; The written break leaves the lead hook intact and thins the answer.
    cmp #5
    bne :+
    lda #$FF
    sta PD_ARP+11
    sta PD_ARP+15
:
    lda PD_BARS
    cmp #9
    bne :+
    lda #5
    sta PD_ARP+11
    lda #8
    sta PD_ARP+15
    jsr ss_rules_return
    jsr ss_commit_return
:
    lda PD_BARS
    cmp #13
    bne :+
    jsr ss_coda
:
.endif
    lda PD_UNDO_REQ
    beq @rules_producer
    lda #0
    sta PD_UNDO_REQ
    lda PD_UNDO_READY
    bne :+
    rts
:
    lda PD_LAST_STEP
    sta PD_EDIT_STEP
    lda PD_LAST_NOTE
    sta PD_EDIT_NOTE
    lda PD_EPOCH
    sta PD_EDIT_EPOCH
    lda #2
    sta PD_PENDING
    bne @user_edit
@rules_producer:
    lda PD_RULES
    beq @user_edit
    lda PD_PENDING
    ora PD_PIN
    bne @user_edit
    lda PD_BARS
    and #3
    bne @user_edit
    lda PD_BARS
    lsr a
    and #3
    asl a
    ora #9
    sta PD_EDIT_STEP
    tax
    lda PD_MEL,x
    clc
    adc #2
    and #7
.ifdef SECOND_SHIFT
    ldy SS_ACCEPTED
    beq @original_lane
    ; Advance the rules-only shadow as well. A late revert must retain
    ; the rules producer's later bar edits, including its equal-note toggle.
    pha
    txa
    sec
    sbc #9
    lsr a
    tay
    pla
    pha
    cmp SS_SAVED_LANE,y
    bne :+
    eor #1
:
    sta SS_SAVED_LANE,y
    pla
@original_lane:
.endif
    cmp PD_ARP,x
    bne :+
    eor #1
:
    sta PD_EDIT_NOTE
    lda PD_EPOCH
    sta PD_EDIT_EPOCH
    lda #3
    sta PD_PENDING
@user_edit:
    lda PD_PENDING
    beq @done
    cmp #1
    bne :+
    lda PD_PIN
    ora PD_RULES
    bne @discard
:
    lda PD_EDIT_EPOCH
    cmp PD_EPOCH
    bne @discard
    ldx PD_EDIT_STEP
    lda PD_ARP,x
    sta PD_LAST_NOTE
    stx PD_LAST_STEP
    lda PD_EDIT_NOTE
    sta PD_ARP,x
    inc PD_SCORE_REV
    lda PD_PENDING
    cmp #2
    beq @undone
    cmp #3
    beq @rule_commit
    lda PD_TOKEN_LO
    sta PD_LAST_TOKEN
    lda PD_TOKEN_HI
    sta PD_LAST_TOKEN+1
    lda #1
    sta PD_UNDO_READY
    inc PD_EVOLVES
    lda PD_EVOLVES
    cmp #100
    bcc @redraw
    lda #0
    sta PD_EVOLVES
    beq @redraw
@rule_commit:
    lda #$FF
    sta PD_LAST_TOKEN
    sta PD_LAST_TOKEN+1
    lda #1
    sta PD_UNDO_READY
    bne @redraw
@undone:
    lda #0
    sta PD_UNDO_READY
@redraw:
@discard:
    lda #0
    sta PD_PENDING
    lda ZP_PD_DIRTY
    ora #$10
    sta ZP_PD_DIRTY
@done:
    rts

pd_push_str:
    ldy #0
@lp:
    lda (ZP_XPTR),y
    beq @dn
    jsr pd_ring_push
    iny
    bne @lp
@dn:
    rts

pd_ring_push:
    ldx ZP_PD_R_HEAD
    sta PD_RING,x
    inx
    txa
    and #$3F
    cmp ZP_PD_R_TAIL
    beq @full
    sta ZP_PD_R_HEAD
@full:
    rts

; =============================================================================
; 60 Hz Real-Time 2A03 Electronica Sequencer & Bounded PPU NMI Handler
; ZERO mapper writes! Strictly < 1,650 cycles so audio & LEDs never stutter
; even while stories260K matvec_qsq runs continuously in main loop!
; =============================================================================
nmi_handler:
    pha
    txa
    pha
    tya
    pha

    ; 1. Poll Controller 1 ($4016)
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
    lda ZP_PD_PAD_OLD
    eor #$FF
    and ZP_NMI_TMP0
    sta ZP_NMI_TMP1
    lda ZP_NMI_TMP0
    sta ZP_PD_PAD_OLD

    ; B ($40) while live cancels inference cleanly & toggles AUTO-JAM off!
    jsr pd_pad_chords
.ifdef SECOND_SHIFT
    jsr ss_request_pad
    jsr ss_transport
    bcc :+
    jmp @done
:
.endif
    lda ZP_NMI_TMP1
    and #$03
    beq @try_cancel
    jsr pd_revoke
@try_cancel:
    lda ZP_NMI_TMP1
    and #$40
    beq @pad_q
    lda ZP_PD_LIVE
    beq @pad_q
    jsr pd_revoke
    lda #0
    sta PD_AUTO_JAM
    lda ZP_NMI_TMP1
    and #$BF
    sta ZP_NMI_TMP1
@pad_q:
.ifndef SECOND_SHIFT
    ; A model step can hold the main loop for seconds. Tempo and mute only
    ; touch RAM and the APU, so they take effect here on the press frame.
    lda ZP_NMI_TMP1
    and #$0C
    beq :+
    tax
    jsr pd_handle_pad
:
    lda ZP_NMI_TMP1
    and #$10
    beq :+
    tax
    jsr pd_handle_pad
:
    lda ZP_NMI_TMP1
    and #$E3
    sta ZP_NMI_TMP1
.endif
    lda ZP_NMI_TMP1
    ora ZP_PD_PAD_NEW
    sta ZP_PD_PAD_NEW

    ; 2. 60 Hz Smooth Envelopes + 808 Triangle Kick Sweep + 16th-Note Sequencer
.ifdef SECOND_SHIFT
    lda PD_FINISHED
    beq :+
    jmp @ppu_start
:
.endif
    jsr pd_tick_envelopes
    dec ZP_PD_TICK
    beq @do_step
    jmp @ppu_start

@do_step:
    lda ZP_PD_TEMPO
    sta ZP_PD_TICK
    lda ZP_PD_STEP
    bne :+
    jsr pd_bar_boundary
:
.ifdef SECOND_SHIFT
    lda PD_FINISHED
    bne @ppu_start
.endif
    jsr pd_step_2a03_synth
    ; Advance step (0..15) and bar (0..3)
    inc ZP_PD_STEP
    lda ZP_PD_STEP
    and #$0F
    sta ZP_PD_STEP
    bne :+
    inc ZP_PD_BAR
    lda ZP_PD_BAR
    and #$03
    sta ZP_PD_BAR
:
    lda PD_DROP_CNT
    beq :+
    dec PD_DROP_CNT
:
    lda ZP_PD_DIRTY
    ora #$08                        ; refresh 8 VU spectrum bars + 16-step LED playhead!
    sta ZP_PD_DIRTY

@ppu_start:
    ; P1: Palette ($02)
    lda ZP_PD_DIRTY
    and #$02
    beq @p2
    lda ZP_PD_DIRTY
    and #$FD
    sta ZP_PD_DIRTY
    bit PPUSTATUS
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #0
    lda PD_PAL_AMBER
    bne @pal_a
@pal_g:
    lda pd_pal_green,x
    sta PPUDATA
    inx
    cpx #4
    bne @pal_g
    jmp @done
@pal_a:
    lda pd_pal_amber,x
    sta PPUDATA
    inx
    cpx #4
    bne @pal_a
    jmp @done

    ; P2: Clear live AI token ticker ($04)
@p2:
    lda ZP_PD_DIRTY
    and #$04
    beq @p3
    lda ZP_PD_DIRTY
    and #$FB
    sta ZP_PD_DIRTY
    lda #0
    sta ZP_PD_COL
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

    ; P3: Live 8-Band 2bpp Spectrum Analyzer VU Bars ($20A9) + 16-Step LED Playhead ($2164) (~750 cyc!)
@p3:
    lda ZP_PD_DIRTY
    and #$08
    beq @p4
    lda ZP_PD_DIRTY
    and #$F7
    sta ZP_PD_DIRTY
    ; Write 8 live VU bars centered inside the Synth Console ($20AC..$20B3)
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$AC
    sta PPUADDR
    ldx #0
@vu_lp:
    lda PD_VU,x
    and #$03
    tay
    lda pd_vu_tiles,y
    sta PPUDATA
    inx
    cpx #8
    bne @vu_lp

    ; Write 16-step LED playhead bar ($2168..$2177)
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$68
    sta PPUADDR
    ldx #0
@led_lp:
    cpx ZP_PD_STEP
    beq @led_cur
    lda PD_MEL,x
    cmp #$FF
    beq @led_off
    lda #$1D                        ; dim lit active note pip
    jmp @led_w
@led_off:
    lda #$2D                        ; '-' rest step
    jmp @led_w
@led_cur:
    lda #$FE                        ; glowing bright playhead LED!
@led_w:
    sta PPUDATA
    inx
    cpx #16
    bne @led_lp
    jmp @done

    ; P4: Genre Selector + BPM Readout ($01, ~950 cyc!)
@p4:
    lda ZP_PD_DIRTY
    and #$01
    beq @p5
    lda ZP_PD_DIRTY
    and #$FE
    sta ZP_PD_DIRTY
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$C2
    sta PPUADDR
    ldx ZP_PD_GENRE
    lda pd_gn_lo,x
    sta ZP_PD_PTR
    lda pd_gn_hi,x
    sta ZP_PD_PTR+1
    jsr pd_puts
    ; Print BPM string indexed by (ZP_PD_TEMPO - 5) in 0..7
    lda ZP_PD_TEMPO
    sec
    sbc #5
    and #$07
    tax
    lda pd_bpm_lo,x
    sta ZP_PD_PTR
    lda pd_bpm_hi,x
    sta ZP_PD_PTR+1
    jsr pd_puts
    jmp @done

    ; P5: AI Jam Status + Evolution Counter ($10, ~1,100 cyc!)
@p5:
    lda ZP_PD_DIRTY
    and #$10
    bne :+
.ifdef SECOND_SHIFT
    jmp @p5_live
.else
    jmp @p6
.endif
:
    lda ZP_PD_DIRTY
    and #$EF
    sta ZP_PD_DIRTY
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$02
    sta PPUADDR
    lda ZP_PD_MUTED
    bne @st_mut
.ifdef SECOND_SHIFT
    ldx #0
    lda SS_ACTIVE
    bne @draft_label
    lda SS_MODEL_TAKE
    beq @transport_label
    inx
    bne @transport_label
@draft_label:
    ldx #2
@transport_label:
    lda ss_status_lo,x
    sta ZP_PD_PTR
    lda ss_status_hi,x
    sta ZP_PD_PTR+1
    jmp @st_p
.endif
    lda PD_RULES
    beq :+
    lda #<pd_rules_mode
    sta ZP_PD_PTR
    lda #>pd_rules_mode
    sta ZP_PD_PTR+1
    jmp @st_p
:
    lda PD_AUTO_JAM
    bne @st_on
    lda #<str_pd_joff
    sta ZP_PD_PTR
    lda #>str_pd_joff
    sta ZP_PD_PTR+1
    jmp @st_p
@st_mut:
    lda #<str_pd_mute
    sta ZP_PD_PTR
    lda #>str_pd_mute
    sta ZP_PD_PTR+1
    jmp @st_p
@st_on:
    lda #<str_pd_jon
    sta ZP_PD_PTR
    lda #>str_pd_jon
    sta ZP_PD_PTR+1
@st_p:
    jsr pd_puts
    ; Show the committed revision for the arranger, and live edits on Pulse.
.ifdef SECOND_SHIFT
    lda PD_SCORE_REV
.else
    lda PD_EVOLVES
.endif
    jsr pd_put_2d
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$C2
    sta PPUADDR
.ifdef SECOND_SHIFT
    lda PD_BARS
    ldx #0
    cmp #5
    bcc @section
    inx
    cmp #9
    bcc @section
    inx
    cmp #13
    bcc @section
    inx
    cmp #17
    bcc @section
    inx
@section:
    lda SS_COVER
    beq :+
    lda SS_MODEL_TAKE
    beq @written_floor
    lda #<ss_redraft
    sta ZP_PD_PTR
    lda #>ss_redraft
    jmp @section_ptr
@written_floor:
    lda #<ss_covering
    sta ZP_PD_PTR
    lda #>ss_covering
    jmp @section_ptr
:
    lda SS_ACTIVE
    beq @mode
    lda #<ss_drafting
    sta ZP_PD_PTR
    lda #>ss_drafting
    jmp @section_ptr
@mode:
    lda SS_MODEL_TAKE
    beq @base_section
    cpx #4
    beq @base_section
    lda ss_sections_lo,x
    sta ZP_PD_PTR
    lda ss_sections_hi,x
    jmp @section_ptr
@base_section:
    lda pd_sections_lo,x
    sta ZP_PD_PTR
    lda pd_sections_hi,x
@section_ptr:
    sta ZP_PD_PTR+1
    jsr pd_puts
    lda PD_PIN
    beq :+
    lda #'P'
    bne @floor_pin
:
    lda #' '
@floor_pin:
    sta PPUDATA
    ldx SS_HOOK
    lda ss_hook_names,x
    sta PPUDATA
.else
    lda #<pd_answer
    sta ZP_PD_PTR
    lda #>pd_answer
    sta ZP_PD_PTR+1
    jsr pd_puts
    lda PD_LAST_STEP
    jsr pd_put_2d
    lda #' '
    sta PPUDATA
    lda PD_PIN
    beq :+
    lda #'P'
    bne @tag
:
    lda #'#'
@tag:
    sta PPUDATA
    lda PD_LAST_TOKEN+1
    jsr pd_hex
    lda PD_LAST_TOKEN
    pha
    lsr a
    lsr a
    lsr a
    lsr a
    jsr pd_hex
    pla
    jsr pd_hex
    lda #' '
    sta PPUDATA
    lda #'S'
    sta PPUDATA
    lda PD_SEED
    jsr pd_hex
.endif
    jmp @done

.ifndef SECOND_SHIFT
    ; P6: Gallery note on row 21 ($20)
@p6:
    lda ZP_PD_DIRTY
    and #$20
    beq @p5_live
    lda ZP_PD_DIRTY
    and #$DF
    sta ZP_PD_DIRTY
    jsr pd_print_note
    jmp @done
.endif
@p5_live:
.ifdef SECOND_SHIFT
    lda SS_ACTIVE
    bne @layer
    lda SS_CLEAR_PROGRESS
    bne :+
    jmp @drain
:
    lda #0
    sta SS_CLEAR_PROGRESS
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    sta PPUADDR
    lda #' '
    ldx #27
@clear_progress:
    sta PPUDATA
    dex
    bne @clear_progress
    jmp @done
@layer:
    lda #1
    sta SS_CLEAR_PROGRESS
.endif
    ; Live 60 Hz LLM Evolution Progress Bar on Row 17 ($2222) while AUTO-JAM is active!
    lda ZP_PD_LIVE
    beq @drain
    lda ZP_PD_STEP
    and #$03
    bne @drain
    lda ZP_PD_TICK
    cmp ZP_PD_TEMPO
    bne @drain
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$22
    sta PPUADDR
    lda #$FE
    sta PPUDATA
    lda #<str_pd_thk
    sta ZP_PD_PTR
    lda #>str_pd_thk
    sta ZP_PD_PTR+1
    jsr pd_puts
    lda ZP_LAYER
    cmp #5
    bcc :+
    lda #4
:
    clc
    adc #'1'
    sta PPUDATA
    lda #<str_pd_thk2
    sta ZP_PD_PTR
    lda #>str_pd_thk2
    sta ZP_PD_PTR+1
    jsr pd_puts
    lda ZP_LAYER
    clc
    adc #1
    sta ZP_NMI_TMP0
    ldx #0
@pb_lp:
    cpx ZP_NMI_TMP0
    bcs @pb_dot
    lda #'#'
    jmp @pb_w
@pb_dot:
    lda #'.'
@pb_w:
    sta PPUDATA
    inx
    cpx #5
    bne @pb_lp
    lda #']'
    sta PPUDATA
    jmp @done

    ; Drain up to 4 ASCII chars/frame from PD_RING -> Row 19 ($2262)
@drain:
    ldx #4
@dlp:
    lda ZP_PD_R_TAIL
    cmp ZP_PD_R_HEAD
    beq @done
    tay
    lda PD_RING,y
    pha
    iny
    tya
    and #$3F
    sta ZP_PD_R_TAIL
    pla
    cmp #$20
    bcc @dnx
    cmp #$7F
    bcs @dnx
    ldy ZP_PD_COL
    cpy #26
    bcs @dnx
    pha
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$62
    clc
    adc ZP_PD_COL
    sta PPUADDR
    pla
    sta PPUDATA
    inc ZP_PD_COL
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
; 60 Hz Per-Frame Software Envelopes & 808 Triangle Kick Pitch-Drop (~75 cyc!)
; -----------------------------------------------------------------------------
pd_tick_envelopes:
    lda ZP_PD_MUTED
    beq :+
    rts
:
    ; Pulse 1 smooth plucky decay
    lda PD_P1_VOL
    beq @te_p2
    sec
    sbc #1
    sta PD_P1_VOL
    ldx ZP_PD_GENRE
    ora pd_p1_duty,x
    ora #$30                        ; constant volume + halt length counter
    sta APU_SQ1_VOL

@te_p2:
    ; Pulse 2 lush harmony/arp decay
    lda PD_P2_VOL
    beq @te_noi
    sec
    sbc #1
    sta PD_P2_VOL
    ldx ZP_PD_GENRE
    ora pd_p2_duty,x
    ora #$30
    sta $4004

@te_noi:
    ; Crisp fast percussion decay (-3/frame)
    lda PD_NOI_VOL
    beq @te_kick
    sec
    sbc #3
    bpl :+
    lda #0
:
    sta PD_NOI_VOL
    ora #$30
    sta APU_NOI_VOL

@te_kick:
    ; Classic 2A03 808 Triangle downward pitch-drop kick across 3 frames!
    ldx PD_KICK_F
    beq @te_ret
    dex
    stx PD_KICK_F
    lda #$FF
    sta APU_TRI_CTRL
    lda pd_kick_lo,x
    sta APU_TRI_LO
    lda pd_kick_hi,x
    sta APU_TRI_HI
@te_ret:
    rts

; -----------------------------------------------------------------------------
; 4-Channel Stock 2A03 Electronica Synthesizer Step (called in NMI, ~180 cyc)
; -----------------------------------------------------------------------------
pd_step_2a03_synth:
    lda ZP_PD_MUTED
    beq :+
    rts
:
    ; Load current bar chord transpose into ZP_NMI_TMP1
    ldx ZP_PD_BAR
    lda PD_CHORD,x
    sta ZP_NMI_TMP1

    ; --- Channel 1: Pulse 1 Lead Synth ($4000-$4003) ---
    ldx ZP_PD_STEP
    lda PD_MEL,x
    cmp #$FF
    beq @p1_rest
    clc
    adc ZP_NMI_TMP1
    and #$0F
    tay
    lda #12                         ; bright punchy attack -> smooth 60 Hz decay!
    sta PD_P1_VOL
    ldx ZP_PD_GENRE
    ora pd_p1_duty,x
    ora #$30
    sta APU_SQ1_VOL
    lda #$00
    sta $4001                       ; sweep off
    lda pd_note_lo,y
    sta APU_SQ1_LO
    lda pd_note_hi,y
    ora #$08
    sta APU_SQ1_HI
    lda #3
    sta PD_VU+4
    lda #2
    sta PD_VU+5
    jmp @ch2
@p1_rest:
    lda #1
    sta PD_VU+4
    lda #0
    sta PD_VU+5

    ; --- Channel 2: Pulse 2 Detuned Chorus Harmony / Trance Arp ($4004-$4007) ---
@ch2:
    ldx ZP_PD_STEP
.ifdef SECOND_SHIFT
    lda PD_BARS
    cmp #5
    bcc @answer
    cmp #9
    bcs @answer
    txa
    and #7
    bne @p2_rest
@answer:
.endif
    lda PD_ARP,x
    cmp #$FF
    beq @p2_rest
    clc
    adc ZP_NMI_TMP1
    and #$0F
    tay
    lda #9
    sta PD_P2_VOL
    ldx ZP_PD_GENRE
    ora pd_p2_duty,x
    ora #$30
    sta $4004
    lda #$00
    sta $4005
    lda pd_note_lo,y
    clc
    adc #1                          ; +1 period micro-detune for fat synth chorus!
    sta $4006
    lda pd_note_hi,y
    adc #0
    ora #$08
    sta $4007
    lda #3
    sta PD_VU+2
    lda #2
    sta PD_VU+3
    jmp @ch3
@p2_rest:
    lda #0
    sta PD_VU+2
    lda #1
    sta PD_VU+3

    ; --- Channel 3: Triangle Sub-Bassline ($4008-$400B) ---
@ch3:
    ldx ZP_PD_STEP
    lda PD_BASS,x
    cmp #$FF
    beq @tri_rest
    clc
    adc ZP_NMI_TMP1
    and #$07
    tay
    lda #$FF                        ; full punchy sub-bass tone
    sta APU_TRI_CTRL
    lda pd_note_lo,y
    sta APU_TRI_LO
    lda pd_note_hi,y
    ora #$08
    sta APU_TRI_HI
    lda #3
    sta PD_VU+0
    lda #2
    sta PD_VU+1
    jmp @ch4
@tri_rest:
    lda #$80                        ; crisp silent linear counter reload
    sta APU_TRI_CTRL
    lda #1
    sta PD_VU+0
    lda #0
    sta PD_VU+1

    ; --- Channel 4: Noise Electronic Drums + 808 Triangle Kick ($400C-$400F) ---
@ch4:
    ldx ZP_PD_STEP
    lda PD_DRUM,x
.ifdef SECOND_SHIFT
    ldy PD_BARS
    cpy #13
    bcc :+
    and #3
:
.endif
    sta ZP_NMI_TMP0
    and #$02                        ; Bit 1: Snappy Electronic Clap/Snare
    beq @chk_kick
    lda #11
    sta PD_NOI_VOL
    ora #$30
    sta APU_NOI_VOL
    lda #$06
    sta APU_NOI_LO
    lda #$08
    sta APU_NOI_HI
    lda #3
    sta PD_VU+6
    sta PD_VU+7
    rts
@chk_kick:
    lda ZP_NMI_TMP0
    and #$01                        ; Bit 0: Booming 808 Triangle Pitch-Drop + Noise Kick!
    beq @chk_hat
    lda #3
    sta PD_KICK_F                   ; triggers 3-frame Triangle 808 pitch-drop!
    lda #10
    sta PD_NOI_VOL
    ora #$30
    sta APU_NOI_VOL
    lda #$0D
    sta APU_NOI_LO
    lda #$08
    sta APU_NOI_HI
    lda #3
    sta PD_VU+0
    lda #2
    sta PD_VU+6
    rts
@chk_hat:
    lda ZP_NMI_TMP0
    and #$04                        ; Bit 2: Crisp 909 16th Hi-Hat
    beq @drum_off
    lda #7
    sta PD_NOI_VOL
    ora #$30
    sta APU_NOI_VOL
    lda #$02
    sta APU_NOI_LO
    lda #$08
    sta APU_NOI_HI
    lda #2
    sta PD_VU+7
    lda #1
    sta PD_VU+6
    rts
@drum_off:
    lda #0
    sta PD_VU+6
    sta PD_VU+7
    rts

; -----------------------------------------------------------------------------
; Boot Static 2bpp Synth / DJ Groovebox Console Renderer (PPU off!)
; -----------------------------------------------------------------------------
pd_draw_deck:
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$42
    sta PPUADDR
    lda #<str_pd_title
    sta ZP_PD_PTR
    lda #>str_pd_title
    sta ZP_PD_PTR+1
    jsr pd_puts

    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$62
    sta PPUADDR
    lda #<pd_dk_r0
    sta ZP_PD_PTR
    lda #>pd_dk_r0
    sta ZP_PD_PTR+1
    jsr pd_puts

    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$82
    sta PPUADDR
    lda #<pd_dk_r1
    sta ZP_PD_PTR
    lda #>pd_dk_r1
    sta ZP_PD_PTR+1
    jsr pd_puts

    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    lda #<pd_dk_r2
    sta ZP_PD_PTR
    lda #>pd_dk_r2
    sta ZP_PD_PTR+1
    jsr pd_puts

    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$C2
    sta PPUADDR
    lda #<pd_dk_r3
    sta ZP_PD_PTR
    lda #>pd_dk_r3
    sta ZP_PD_PTR+1
    jsr pd_puts

    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$E2
    sta PPUADDR
    lda #<pd_dk_r4
    sta ZP_PD_PTR
    lda #>pd_dk_r4
    sta ZP_PD_PTR+1
    jsr pd_puts

    ; Row 11 ($2162): 16-Step Sequencer Label
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$62
    sta PPUADDR
    lda #<str_pd_seq
    sta ZP_PD_PTR
    lda #>str_pd_seq
    sta ZP_PD_PTR+1
    jsr pd_puts

    ; Row 24 & 26: Pad Controls
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$02
    sta PPUADDR
    lda #<str_pd_ctrl1
    sta ZP_PD_PTR
    lda #>str_pd_ctrl1
    sta ZP_PD_PTR+1
    jsr pd_puts

    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$42
    sta PPUADDR
    lda #<str_pd_ctrl2
    sta ZP_PD_PTR
    lda #>str_pd_ctrl2
    sta ZP_PD_PTR+1
    jmp pd_puts

pd_puts:
    ldy #0
@lp:
    lda (ZP_PD_PTR),y
    beq @dn
    sta PPUDATA
    iny
    bne @lp
@dn:
    rts

pd_hex:
    and #15
    tax
    lda pd_hex_digits,x
    sta PPUDATA
    rts
pd_hex_digits: .byte "0123456789ABCDEF"
.ifndef SECOND_SHIFT
.include "examples/pulse_deck/gallery.inc"
.endif
pd_rules_mode: .byte "  RULES ARRANGER   EDIT:",0
pd_answer: .byte "ARP STEP ",0
.ifdef SECOND_SHIFT
.include "examples/second_shift/producer.inc"
.include "examples/second_shift/producer_head.inc"
ss_hook_names: .byte 'R','D','='
ss_status_lo: .byte <ss_rules,<ss_auto,<ss_draft
ss_status_hi: .byte >ss_rules,>ss_auto,>ss_draft
ss_rules: .byte "  RULES TAKE       EDIT:",0
ss_auto:  .byte "  AUTO TAKE        EDIT:",0
ss_redraft: .byte "AUTO TAKE / NEW DRAFT   ",0
ss_covering: .byte "LIVE RULES / DRAFT      ",0
ss_draft: .byte "  PRODUCER DRAFT   EDIT:",0
ss_drafting: .byte "DRAFTING / B TO CANCEL  ",0
ss_sections_lo: .byte <ss_intro,<ss_break,<ss_return,<ss_outro
ss_sections_hi: .byte >ss_intro,>ss_break,>ss_return,>ss_outro
ss_intro: .byte "AUTO / 01 NIGHT GROOVE  ",0
ss_break: .byte "AUTO / 02 LIGHTS DOWN   ",0
ss_return: .byte "AUTO / 03 TWO-NOTE REPLY",0
ss_outro: .byte "AUTO / 04 LAST TRAIN    ",0
pd_sections_lo: .byte <pd_intro,<pd_break,<pd_return,<pd_outro,<pd_ending
pd_sections_hi: .byte >pd_intro,>pd_break,>pd_return,>pd_outro,>pd_ending
pd_intro:  .byte "RULES / 01 NIGHT GROOVE ",0
pd_break:  .byte "RULES / 02 LIGHTS DOWN  ",0
pd_return: .byte "RULES / 03 HOOK RETURNS ",0
pd_outro:  .byte "RULES / 04 LAST TRAIN   ",0
pd_ending: .byte "TAKE FINISHED / A REPLAY",0
.endif

pd_put_2d:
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
; NTSC 2A03 Musical Scale Tables, 4 Electronica Genre Presets & 2bpp Console
; =============================================================================
pd_pal_green:
.ifdef SECOND_SHIFT
    .byte $0F,$14,$26,$3C
.else
    .byte $0F,$12,$2C,$38
.endif
pd_pal_amber:   .byte $0F, $17, $27, $37
pd_vu_tiles:    .byte $20, $F5, $F6, $F7

; 16-note NTSC 2A03 A-minor / C-major harmonic scale (A3..E6 on Pulse; A2..C4 on Triangle)
pd_note_lo:
    .byte $FB, $AB, $7C, $52, $3F, $1C, $FD, $E1
    .byte $D5, $BD, $A9, $9F, $8E, $7E, $6A, $54
pd_note_hi:
    .byte $01, $01, $01, $01, $01, $01, $00, $00
    .byte $00, $00, $00, $00, $00, $00, $00, $00

; Genre duty-cycle timbre profiles (50%=$80, 25%=$40, 12.5%=$00) + 808 kick sweep
pd_genre_tempo: .byte 7, 6, 10, 7   ; HOUSE ~128, TRANCE ~150, CHILL ~90, TECHNO ~128
pd_p1_duty:     .byte $80, $40, $80, $00 ; 50% House, 25% Trance, 50% Chill, 12.5% Acid Techno!
pd_p2_duty:     .byte $40, $80, $80, $40
pd_kick_lo:     .byte $B0, $E0, $50 ; 808 Triangle pitch-drop (index 2 -> 1 -> 0: high -> deep thump!)
pd_kick_hi:     .byte $09, $08, $08

; 16-step Lead Melody presets (4 genres x 16 steps)
pd_mel_presets:
    ; 0: HOUSE (bouncy minor-7th chord stabs)
    .byte $06,$FF,$08,$FF, $0A,$FF,$06,$08, $0D,$FF,$0C,$FF, $0A,$FF,$08,$FF
    ; 1: TRANCE (relentless euphoric 16th arpeggio)
    .byte $06,$08,$0A,$0D, $0A,$08,$06,$0A, $08,$0A,$0C,$0E, $0D,$0C,$0A,$08
    ; 2: CHILL (spacious ambient pentatonic plucks)
    .byte $06,$FF,$FF,$08, $FF,$FF,$0A,$FF, $0C,$FF,$FF,$FF, $0A,$FF,$08,$FF
    ; 3: TECHNO (hypnotic 303-style acid riff)
    .byte $00,$00,$06,$FF, $03,$00,$0A,$FF, $00,$05,$06,$00, $08,$FF,$06,$03

; 16-step Harmony / Counter-Arp presets
pd_arp_presets:
    ; 0: HOUSE
    .byte $03,$FF,$FF,$06, $FF,$FF,$03,$FF, $08,$FF,$FF,$06, $FF,$FF,$05,$FF
    ; 1: TRANCE
    .byte $03,$06,$08,$0A, $06,$08,$0A,$0D, $05,$08,$0A,$0C, $08,$0A,$0C,$0E
    ; 2: CHILL
    .byte $FF,$FF,$03,$FF, $FF,$05,$FF,$FF, $FF,$FF,$06,$FF, $FF,$03,$FF,$FF
    ; 3: TECHNO
    .byte $03,$FF,$03,$FF, $06,$FF,$03,$FF, $05,$FF,$03,$FF, $06,$FF,$05,$FF

; 16-step Triangle Sub-Bassline presets
pd_bass_presets:
    ; 0: HOUSE (classic offbeat pumping bass)
    .byte $00,$FF,$00,$06, $FF,$FF,$00,$FF, $00,$FF,$03,$06, $FF,$FF,$05,$FF
    ; 1: TRANCE (rolling 16th offbeat sub-bass)
    .byte $FF,$00,$00,$06, $FF,$00,$00,$06, $FF,$00,$00,$06, $FF,$00,$05,$06
    ; 2: CHILL (deep half-time sub notes)
    .byte $00,$FF,$FF,$FF, $FF,$FF,$03,$FF, $00,$FF,$FF,$FF, $FF,$FF,$05,$FF
    ; 3: TECHNO (pounding 16th rolling sub)
    .byte $00,$00,$06,$00, $00,$00,$03,$00, $00,$00,$05,$00, $00,$03,$06,$00

; 16-step Electronic Drum presets (bit0=kick, bit1=clap, bit2=hat)
pd_drum_presets:
    ; 0: HOUSE (4-on-floor + offbeat hats + claps on 4 & 12)
    .byte $01,$00,$04,$00, $03,$00,$04,$00, $01,$00,$04,$00, $03,$00,$04,$04
    ; 1: TRANCE (driving 16th hats + 4-on-floor)
    .byte $01,$04,$04,$04, $03,$04,$04,$04, $01,$04,$04,$04, $03,$04,$04,$04
    ; 2: CHILL (laid-back half-time lo-fi groove)
    .byte $01,$00,$04,$00, $00,$00,$04,$00, $02,$00,$04,$00, $00,$01,$04,$00
    ; 3: TECHNO (relentless industrial 4-on-floor + syncopated hats)
    .byte $01,$04,$04,$00, $03,$00,$04,$04, $01,$04,$04,$00, $03,$04,$04,$01

; 4-bar chord root transpositions per genre
pd_chord_presets:
    .byte 0, 4, 2, 5                ; HOUSE:  Am - F - C - G
    .byte 0, 5, 4, 2                ; TRANCE: Am - G - F - C
    .byte 0, 2, 3, 5                ; CHILL:  Am - C - Dm - G
    .byte 0, 0, 3, 2                ; TECHNO: Am - Am - Dm - C

; 4 stories260K prompt seeds driving endless autonomous musical variation
pd_pr_lo:       .byte <pd_p0, <pd_p1, <pd_p2, <pd_p3
pd_pr_hi:       .byte >pd_p0, >pd_p1, >pd_p2, >pd_p3
pd_p0:          .word 1, 403        ; BOS + " Once"
pd_p1:          .word 1, 385        ; BOS + " One"
pd_p2:          .word 1, 338        ; BOS + " She"
pd_p3:          .word 1, 326        ; BOS + " Tim"

pd_gn_lo:       .byte <gn0, <gn1, <gn2, <gn3
pd_gn_hi:       .byte >gn0, >gn1, >gn2, >gn3
gn0:            .byte $1E," VIBE: HOUSE   ", 0
gn1:            .byte $1E," VIBE: TRANCE  ", 0
gn2:            .byte $1E," VIBE: CHILL   ", 0
gn3:            .byte $1E," VIBE: TECHNO  ", 0

pd_bpm_lo:      .byte <bp0, <bp1, <bp2, <bp3, <bp4, <bp5, <bp6, <bp7
pd_bpm_hi:      .byte >bp0, >bp1, >bp2, >bp3, >bp4, >bp5, >bp6, >bp7
bp0:            .byte "180 BPM   ", 0
bp1:            .byte "150 BPM   ", 0
bp2:            .byte "128 BPM   ", 0
bp3:            .byte "112 BPM   ", 0
bp4:            .byte "100 BPM   ", 0
bp5:            .byte " 90 BPM   ", 0
bp6:            .byte " 82 BPM   ", 0
bp7:            .byte " 75 BPM   ", 0

; 5-row 2bpp Synthesizer / DJ Groovebox Console ($2062..$20E2, exact 6+16+6=28 tiles/row)
.ifdef SECOND_SHIFT
pd_dk_r0: .byte $8D,$83,$83,$80,$83,$83,$83,$83,$80,$83,$83,$83,$83,$83,$83,$83,$83,$83,$80,$83,$83,$83,$83,$80,$83,$83,$8D,$20,0
pd_dk_r1: .byte $84,$20,$20,$81,$20,$20,$20,$82,$20,$20,$20,$20,$20,$86,$20,$20,$20,$20,$20,$81,$20,$20,$20,$82,$20,$20,$84,$20,0
pd_dk_r2: .byte $85,$20,$20,$88,$20,$20,$89,$20,$20,$20,$20,$20,$20,$20,$20,$20,$20,$20,$20,$20,$20,$20,$88,$20,$89,$20,$85,$20,0
pd_dk_r3: .byte $84,$20,$20,$20,$81,$20,$20,$88,$20,$20,$20,$20,$87,$8F,$87,$20,$20,$20,$20,$89,$20,$20,$20,$82,$20,$20,$84,$20,0
pd_dk_r4: .byte $85,$20,$20,$8A,$20,$8B,$20,$8A,$20,$8B,$20,$8E,$8E,$8E,$8E,$8E,$8E,$20,$8A,$20,$8B,$20,$8A,$20,$8B,$20,$85,$20,0
.else
pd_dk_r0:
    .byte $E0,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E2, 0
pd_dk_r1:
    .byte $E3,$FF,$E8,$E9,$EA,$FF,$FF,"  2A03 SYNTH  ",$FF,$FF,$E8,$E9,$EA,$FF,$E4, 0
pd_dk_r2:
    .byte $E3,$FF,$EB,$EC,$ED,$FF,$FF,$FF,$FF,$FF,$F5,$F6,$F7,$F6,$F5,$F6,$F7,$F5,$FF,$FF,$FF,$FF,$FF,$EB,$EC,$ED,$FF,$E4, 0
pd_dk_r3:
    .byte $E3,$FF,$EE,$EF,$F0,$FF,$FF,$F8,"FLT ",$F9,"BPM ",$FE,"AI",$FF,$FF,$FF,$EE,$EF,$F0,$FF,$E4, 0
pd_dk_r4:
    .byte $E5,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E7, 0

.endif
.ifdef SECOND_SHIFT
str_pd_title:   .byte $FC,$FA,$FD," SECOND SHIFT: NIGHT MIX ",0
.else
str_pd_title:   .byte $FC,$FA,$FD," PULSE DECK: 6502 EDM ",$FE,$20,$20, 0
.endif
str_pd_seq:     .byte "SEQ: [                ]     ", 0
str_pd_ai_pfx:  .byte "[AI JAM] ", 0
.ifdef SECOND_SHIFT
str_pd_thk:     .byte " DRAFT / LAYER ",0
.else
str_pd_thk:     .byte " NEXT MUTATION L", 0
.endif
str_pd_thk2:    .byte "/5 [", 0
.ifdef SECOND_SHIFT
str_pd_paused:  .byte "DRAFT CANCELED            ",0
.else
str_pd_paused:  .byte "[DRAFT DROPPED - BEAT ON] ", 0
.endif
str_pd_jon:     .byte $1B," AUTO-JAM: ON   EVOLVE:", 0
str_pd_joff:    .byte $1B," AUTO-JAM: OFF  EVOLVE:", 0
str_pd_mute:    .byte "  AUDIO MUTED    EVOLVE:", 0
.ifdef SECOND_SHIFT
str_pd_ctrl1: .byte "L/R:DRAFT +SEL:LIVE +B:RULES",0
str_pd_ctrl2: .byte "U/D:HOOK SEL+UP:PIN B:UNDO",0
.else
str_pd_ctrl1:   .byte "L/R:VIBE U/D:BPM A:DROP     ", 0
str_pd_ctrl2:   .byte "SEL+A:UNDO SEL+UP:PIN B:JAM ", 0
.endif

.include "src/runtime/tokens4nes_rt_bundle.inc"
