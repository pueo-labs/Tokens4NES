; =============================================================================
; Signal Voice - On-Cart 6502 Phoneme/Formant Synth Prototype (Issue #7)
; =============================================================================
; Standalone SXROM ROM built on src/runtime/tokens4nes_rt_bundle.inc.
;   - Stage A (START): Original authored 3-note character radio chime cue.
;   - Stage B (A): Generates a live 4-token stories260K line, displays the
;     authoritative ASCII caption, then serializes our pure-6502 2A03 formant/
;     phoneme synthesizer over the EXACT generated text (Pulse 1 + Triangle +
;     Noise; zero DMC controller conflict, zero extra chip, < 350 B fixed ROM).
;   - Reject control: Two contrasting prompts ([1,338,286] vs [1,346]) produce
;     distinct generated ASCII strings and distinct 2A03 APU phoneme streams.
;   - SELECT toggles AUDIO ON/OFF (captions stay authoritative with audio off).
;   - B cancels live inference or stops active speech immediately.
; =============================================================================

.include "tables/table_defs.inc"
.include "src/zp_defs.inc"
.include "src/nes_hw.inc"

; Consumer-owned ZP ($B0-$BF)
ZP_SV_CUR       = $B0   ; 0=Line A [1,338,286], 1=Line B [1,346]
ZP_SV_AUDIO     = $B1   ; 1=AUDIO ON, 0=MUTED (captions always authoritative)
ZP_SV_LIVE      = $B2   ; 1=live stories260K job active
ZP_SV_REQ_ID    = $B3
ZP_SV_SPEAK_LEN = $B4   ; length of captured generated ASCII line (0..40)
ZP_SV_SPEAK_IDX = $B5   ; current phoneme index being spoken (0..len)
ZP_SV_SPEAK_TMR = $B6   ; frames remaining on current phoneme (0=idle)
ZP_SV_SPEAKING  = $B7   ; 1=Stage B speaking live text, 2=Stage A cue
ZP_SV_DIRTY     = $B8   ; bit0=hdr+opts, bit1=pal, bit2=clr_cap, bit3=status+ctrl
ZP_SV_COL       = $B9
ZP_SV_R_HEAD    = $BA
ZP_SV_R_TAIL    = $BB
ZP_SV_PAD_NEW   = $BC
ZP_SV_PAD_OLD   = $BD
ZP_SV_PTR       = $BE   ; 2-byte NMI scratch pointer ($BE-$BF)

SV_COMPLETE     = $02B0 ; exact complete utterance is eligible for replay
SV_RING         = $0200 ; 64-byte PPU caption ring ($0200-$023F)
SV_SPEECH_BUF   = $0280 ; 48-byte exact generated ASCII speech buffer ($0280-$02AF)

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
    sta ZP_SV_PAD_OLD
@v2: bit PPUSTATUS
    bpl @v2

    jsr rt_init

    ; Enable 2A03 Pulse 1 + Triangle + Noise channels (no DMC -> zero controller glitches!)
    lda #$0D
    sta $4015
    jsr sv_apu_silence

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

    ; Draw crisp 2bpp amber radio-voice bezel around the transcript console while PPU is off!
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$82
    sta PPUADDR
    ldx #0
@sv_ft:
    lda sv_box_top,x
    beq @sv_fb_s
    sta PPUDATA
    inx
    jmp @sv_ft
@sv_fb_s:
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$82
    sta PPUADDR
    ldx #0
@sv_fb:
    lda sv_box_bot,x
    beq @sv_fd
    sta PPUDATA
    inx
    jmp @sv_fb
@sv_fd:
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$44
    sta PPUADDR
    ldx #0
@third:
    lda str_l2,x
    beq :+
    sta PPUDATA
    inx
    bne @third
:

    lda #0
    sta ZP_SV_CUR
    sta ZP_SV_LIVE
    sta ZP_SV_SPEAKING
    sta ZP_SV_SPEAK_LEN
    sta ZP_SV_SPEAK_IDX
    sta ZP_SV_SPEAK_TMR
    sta ZP_TOP_K
    lda #1
    sta ZP_SV_AUDIO
    lda #$0B                        ; pal + hdr/opts + status/ctrl
    sta ZP_SV_DIRTY

    bit PPUSTATUS
    lda #$80
    sta PPUCTRL
    lda #$0A
    sta PPUMASK

sv_main:
    lda ZP_SV_LIVE
    beq :+
    jmp sv_step_live
:
    lda ZP_SV_PAD_NEW
    beq sv_main
    pha
    lda #0
    sta ZP_SV_PAD_NEW
    pla
    tax

    ; RIGHT repeats the exact finished line from the speech buffer.
    and #1
    beq @nav
    lda SV_COMPLETE
    beq @no_repeat
    lda ZP_SV_AUDIO
    beq @no_repeat
    lda #0
    sta ZP_SV_SPEAK_IDX
    lda #1
    sta ZP_SV_SPEAK_TMR
    sta ZP_SV_SPEAKING
    lda ZP_SV_DIRTY
    ora #8
    sta ZP_SV_DIRTY
@no_repeat:
    jmp sv_main
@nav:
    txa
    ; UP/DOWN: toggle line 0 vs 1
    and #$0C
    beq @chk_sel
    txa
    and #$04
    beq @previous
    ldx ZP_SV_CUR
    inx
    cpx #3
    bcc @select_line
    ldx #0
    beq @select_line
@previous:
    ldx ZP_SV_CUR
    bne :+
    ldx #3
:
    dex
@select_line:
    stx ZP_SV_CUR
    lda ZP_SV_DIRTY
    ora #$01
    sta ZP_SV_DIRTY
    jmp sv_main

@chk_sel:
    txa
    and #$20
    beq @chk_start
    lda ZP_SV_AUDIO
    eor #1
    sta ZP_SV_AUDIO
    bne :+
    jsr sv_apu_silence
:
    lda ZP_SV_DIRTY
    ora #$08
    sta ZP_SV_DIRTY
    jmp sv_main

@chk_start:
    ; START ($10): Stage A authored 3-note radio character cue
    txa
    and #$10
    beq @chk_b
    lda #2
    sta ZP_SV_SPEAKING
    lda #0
    sta ZP_SV_SPEAK_IDX
    lda #1
    sta ZP_SV_SPEAK_TMR
    lda ZP_SV_DIRTY
    ora #$08
    sta ZP_SV_DIRTY
    jmp sv_main

@chk_b:
    txa
    and #$40
    beq @chk_a
    lda #0
    sta ZP_SV_SPEAKING
    jsr sv_apu_silence
    lda ZP_SV_DIRTY
    ora #$08
    sta ZP_SV_DIRTY
    jmp sv_main

@chk_a:
    txa
    and #$80
    bne :+
    jmp sv_main
:
    jsr sv_begin_live_line
    jmp sv_main

sv_step_live:
    jsr rt_step
    cmp #RT_FRAG
    beq @frag
    cmp #RT_DONE
    beq @done
    cmp #RT_CANCEL
    beq @cancel
    cmp #RT_BUSY
    bne :+
    jmp sv_main
:
    jmp @cancel

@frag:
    lda ZP_SV_REQ_ID
    jsr rt_get_fragment
    beq :+
    jsr sv_capture_tok
:
    jmp sv_main

@done:
    lda ZP_SV_REQ_ID
    jsr rt_get_fragment
    beq :+
    jsr sv_capture_tok
:
    lda #0
    sta ZP_SV_LIVE
    lda #1
    sta SV_COMPLETE
    ; Trigger Stage B serialized 6502 phoneme synth over SV_SPEECH_BUF!
    lda #0
    sta ZP_SV_SPEAK_IDX
    lda #1
    sta ZP_SV_SPEAK_TMR
    lda #1
    sta ZP_SV_SPEAKING
    lda ZP_SV_DIRTY
    ora #$08
    sta ZP_SV_DIRTY
    jmp sv_main

@cancel:
    lda #0
    sta SV_COMPLETE
    sta ZP_SV_LIVE
    sta ZP_SV_SPEAKING
    sta ZP_SV_R_HEAD
    sta ZP_SV_R_TAIL
    jsr sv_apu_silence
    lda ZP_SV_DIRTY
    ora #$0C
    sta ZP_SV_DIRTY
    jmp sv_main

sv_begin_live_line:
    lda #0
    sta SV_COMPLETE
    sta ZP_SV_SPEAKING
    sta ZP_SV_SPEAK_LEN
    sta ZP_SV_SPEAK_IDX
    sta ZP_SV_COL
    sta ZP_SV_R_HEAD
    sta ZP_SV_R_TAIL
    jsr sv_apu_silence
    lda ZP_SV_DIRTY
    ora #$0C
    sta ZP_SV_DIRTY

    ; Push prefix word into BOTH caption ring AND speech buffer
    ldx ZP_SV_CUR
    lda sv_pfx_lo,x
    sta ZP_XPTR
    lda sv_pfx_hi,x
    sta ZP_XPTR+1
    ldy #0
@pl:
    lda (ZP_XPTR),y
    beq @pd
    jsr sv_push_char
    iny
    bne @pl
@pd:
    ldx ZP_SV_CUR
    lda sv_pr_lo,x
    sta ZP_RT_PROMPT_PTR
    lda sv_pr_hi,x
    sta ZP_RT_PROMPT_PTR+1
    lda sv_plen,x
    sta ZP_RT_PROMPT_LEN
    lda #4
    sta ZP_RT_MAX_GEN
    jsr rt_begin_job
    bcs @fail
    sta ZP_SV_REQ_ID
    lda #1
    sta ZP_SV_LIVE
@fail:
    rts

sv_capture_tok:
    sta ZP_T0
    ldy #0
@lp:
    lda PRG_TOK_BUF,y
    jsr sv_push_char
    iny
    cpy ZP_T0
    bne @lp
    rts

sv_push_char:
    ; Append to SV_SPEECH_BUF (if < 40 bytes) AND PPU SV_RING
    ldx ZP_SV_SPEAK_LEN
    cpx #40
    bcs @only_ring
    sta SV_SPEECH_BUF,x
    inc ZP_SV_SPEAK_LEN
@only_ring:
    ldx ZP_SV_R_HEAD
    sta SV_RING,x
    inx
    txa
    and #$3F
    cmp ZP_SV_R_TAIL
    beq @full
    sta ZP_SV_R_HEAD
@full:
    rts

; =============================================================================
; Pure-6502 2A03 Letter-to-Phoneme / Formant Synthesizer (NMI-driven 60 Hz)
; =============================================================================
sv_apu_silence:
    lda #$30                        ; Pulse 1 vol=0
    sta $4000
    lda #$00                        ; Triangle linear=0
    sta $4008
    lda #$30                        ; Noise vol=0
    sta $400C
    rts

sv_nmi_tick_speech:
    lda ZP_SV_SPEAKING
    beq @ret
    lda ZP_SV_AUDIO
    bne :+
    ; Muted: advance silently so state finishes cleanly
    lda #0
    sta ZP_SV_SPEAKING
    rts
:
    dec ZP_SV_SPEAK_TMR
    bne @ret

    lda ZP_SV_SPEAKING
    cmp #2
    bne :+
    jmp @tick_stage_a
:

    ; --- Stage B: Synthesize next ASCII character in SV_SPEECH_BUF ---
    ldx ZP_SV_SPEAK_IDX
    cpx ZP_SV_SPEAK_LEN
    bcc @next_char
    ; Done speaking full generated line
    lda #0
    sta ZP_SV_SPEAKING
    jsr sv_apu_silence
    lda ZP_SV_DIRTY
    ora #$08
    sta ZP_SV_DIRTY
@ret:
    rts

@next_char:
    lda SV_SPEECH_BUF,x
    inc ZP_SV_SPEAK_IDX
    ; Normalize lowercase a-z -> A-Z
    cmp #'a'
    bcc @chk_upper
    cmp #('z' + 1)
    bcs @chk_upper
    sec
    sbc #$20
@chk_upper:
    cmp #'A'
    bcc @pause_or_abstain
    cmp #('Z' + 1)
    bcs @pause_or_abstain
    sec
    sbc #'A'                        ; A = 0..25 letter index
    tax

    ; Check class: sv_noise_p[x] != $FF -> unvoiced fricative/plosive noise burst
    lda sv_noise_p,x
    cmp #$FF
    beq @voiced
    ; Unvoiced consonant: noise period + optional short pulse transient
    lda #$36                        ; Noise constant vol=6
    sta $400C
    lda sv_noise_p,x
    sta $400E
    lda #$08
    sta $400F
    lda #$30                        ; Quiet pulse/tri during pure fricative
    sta $4000
    lda #$00
    sta $4008
    lda #4                          ; 66 ms crisp consonant
    sta ZP_SV_SPEAK_TMR
    rts

@voiced:
    ; Voiced vowel or sonorant: Pulse 1 = upper formant F2, Triangle = fundamental F1
    lda #$30                        ; Silence noise
    sta $400C
    lda #$B7                        ; Pulse 1: 50% duty, constant vol=7
    sta $4000
    lda #$00
    sta $4001
    lda sv_p1_lo,x
    sta $4002
    lda sv_p1_hi,x
    ora #$08
    sta $4003
    lda #$FF                        ; Triangle on
    sta $4008
    lda sv_tri_lo,x
    sta $400A
    lda #$09                        ; Triangle hi = 1 + length load
    sta $400B
    lda #6                          ; 100 ms voiced phoneme
    sta ZP_SV_SPEAK_TMR
    rts

@pause_or_abstain:
    ; Space or unsupported symbol: clean silence gap (abstain safely!)
    jsr sv_apu_silence
    lda #4
    sta ZP_SV_SPEAK_TMR
    rts

    ; --- Stage A: 3-note authored original radio chime ---
@tick_stage_a:
    ldx ZP_SV_SPEAK_IDX
    cpx #3
    bcc @play_cue
    lda #0
    sta ZP_SV_SPEAKING
    jsr sv_apu_silence
    lda ZP_SV_DIRTY
    ora #$08
    sta ZP_SV_DIRTY
    rts
@play_cue:
    lda #$B8
    sta $4000
    lda #$00
    sta $4001
    lda sv_cue_lo,x
    sta $4002
    lda #$09
    sta $4003
    inc ZP_SV_SPEAK_IDX
    lda #8
    sta ZP_SV_SPEAK_TMR
    rts

; =============================================================================
; NMI Handler (strict <= 1,500 cyc budget, zero mapper writes)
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
    ; Tick 60 Hz 6502 speech engine (<= 110 cycles!)
    jsr sv_nmi_tick_speech

    ; Controller 1 (clean, zero DMC interference!)
    lda #1
    sta JOY1
    lda #0
    sta JOY1
    ldx #8
    lda #0
@plp:
    asl a
    pha
    lda JOY1
    and #$03
    cmp #1
    pla
    adc #0
    dex
    bne @plp
    tax
    txa
    eor #$FF
    ora ZP_SV_PAD_OLD
    eor #$FF
    stx ZP_SV_PAD_OLD
    pha
    and #$40
    beq @nc
    lda ZP_SV_LIVE
    beq @nc
    lda #1
    sta ZP_RT_CANCEL_REQ
@nc:
    pla
    ; While a reply is generating, keep only the setting toggles (SELECT) and
    ; B. Action presses would otherwise all fire when the reply finishes.
    ldy ZP_SV_LIVE
    beq @nc_merge
    and #$60
@nc_merge:
    ora ZP_SV_PAD_NEW
    sta ZP_SV_PAD_NEW

    ; P1: Palette
    lda ZP_SV_DIRTY
    and #$02
    beq @p2
    lda ZP_SV_DIRTY
    and #$FD
    sta ZP_SV_DIRTY
    bit PPUSTATUS
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #0
@pal:
    lda sv_pal,x
    sta PPUDATA
    inx
    cpx #4
    bne @pal
    jmp @done

    ; P2: Clear caption line (row 15, cols 3..28)
@p2:
    lda ZP_SV_DIRTY
    and #$04
    beq @p3
    lda ZP_SV_DIRTY
    and #$FB
    sta ZP_SV_DIRTY
    lda #0
    sta ZP_SV_COL
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$E3
    sta PPUADDR
    lda #$20
    ldx #26
@cl:
    sta PPUDATA
    dex
    bne @cl
    jmp @done

    ; P3: Header + 2 contrasting prompt lines
@p3:
    lda ZP_SV_DIRTY
    and #$01
    beq @p4
    lda ZP_SV_DIRTY
    and #$FE
    sta ZP_SV_DIRTY
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$62
    sta PPUADDR
    lda #<str_sv_title
    sta ZP_SV_PTR
    lda #>str_sv_title
    sta ZP_SV_PTR+1
    jsr sv_puts

    ldx #0
@opt_lp:
    bit PPUSTATUS
    lda sv_opt_hi,x
    sta PPUADDR
    lda sv_opt_lo,x
    sta PPUADDR
    lda #$20
    cpx ZP_SV_CUR
    bne :+
    lda #'>'
:
    sta PPUDATA
    lda #' '
    sta PPUDATA
    lda sv_opt_s_lo,x
    sta ZP_SV_PTR
    lda sv_opt_s_hi,x
    sta ZP_SV_PTR+1
    txa
    pha
    jsr sv_puts
    pla
    tax
    inx
    cpx #2
    bne @opt_lp
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$42
    sta PPUADDR
    lda #' '
    cpx ZP_SV_CUR
    bne :+
    lda #'>'
:
    sta PPUDATA
    jmp @done

    ; P4: Status + Controls
@p4:
    lda ZP_SV_DIRTY
    and #$08
    beq @drain
    lda ZP_SV_DIRTY
    and #$F7
    sta ZP_SV_DIRTY
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    lda ZP_SV_LIVE
    bne @s_think
    lda ZP_SV_SPEAKING
    cmp #1
    beq @s_spk
    cmp #2
    beq @s_cue
    lda ZP_SV_AUDIO
    beq @s_mute
    lda #<str_sv_rdy
    sta ZP_SV_PTR
    lda #>str_sv_rdy
    sta ZP_SV_PTR+1
    jmp @s_out
@s_think:
    lda #<str_sv_thk
    sta ZP_SV_PTR
    lda #>str_sv_thk
    sta ZP_SV_PTR+1
    jmp @s_out
@s_spk:
    lda #<str_sv_spk
    sta ZP_SV_PTR
    lda #>str_sv_spk
    sta ZP_SV_PTR+1
    jmp @s_out
@s_cue:
    lda #<str_sv_cue
    sta ZP_SV_PTR
    lda #>str_sv_cue
    sta ZP_SV_PTR+1
    jmp @s_out
@s_mute:
    lda #<str_sv_mut
    sta ZP_SV_PTR
    lda #>str_sv_mut
    sta ZP_SV_PTR+1
@s_out:
    jsr sv_puts
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$C2
    sta PPUADDR
    lda #<str_sv_ctrl
    sta ZP_SV_PTR
    lda #>str_sv_ctrl
    sta ZP_SV_PTR+1
    jsr sv_puts
    jmp @done

    ; P5: Drain authoritative caption line (row 15)
@drain:
    ldx #4
@dl:
    lda ZP_SV_R_TAIL
    cmp ZP_SV_R_HEAD
    beq @done
    tay
    lda SV_RING,y
    pha
    iny
    tya
    and #$3F
    sta ZP_SV_R_TAIL
    pla
    cmp #$20
    bcc @dn
    cmp #$7F
    bcs @dn
    ldy ZP_SV_COL
    cpy #26
    bcs @dn
    pha
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    tya
    clc
    adc #$E3
    sta PPUADDR
    pla
    sta PPUDATA
    inc ZP_SV_COL
@dn:
    dex
    bne @dl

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

sv_puts:
    ldy #0
@lp:
    lda (ZP_SV_PTR),y
    beq @dn
    sta PPUDATA
    iny
    bne @lp
@dn:
    rts

; =============================================================================
; 26-Letter Formant/Phoneme Tables (A..Z, 104 bytes total!)
; =============================================================================
; sv_noise_p: $FF = voiced (Pulse1+Triangle); $00..$0F = 2A03 Noise period
;             A    B    C    D    E    F    G    H    I    J    K    L    M
    .byte "SVP1"
sv_noise_p:
    .byte   $FF, $0C, $04, $0B, $FF, $05, $0D, $07, $FF, $09, $0A, $FF, $FF
;             N    O    P    Q    R    S    T    U    V    W    X    Y    Z
    .byte   $FF, $FF, $08, $0A, $FF, $02, $06, $FF, $FF, $FF, $03, $FF, $04

; Pulse 1 timer low/hi for voiced phonemes (distinct F2 formant pitch per vowel/sonorant)
sv_p1_lo:
    .byte   $90, $00, $00, $00, $54, $00, $00, $00, $3C, $00, $00, $B8, $D4
    .byte   $C8, $E0, $00, $00, $A8, $00, $00, $F8, $C0, $EC, $00, $48, $00
sv_p1_hi:
    .byte   $00, $00, $00, $00, $00, $00, $00, $00, $00, $00, $00, $00, $00
    .byte   $00, $00, $00, $00, $00, $00, $00, $00, $00, $00, $00, $00, $00

; Triangle timer low for fundamental / F1 vocal tract resonance
sv_tri_lo:
    .byte   $A0, $00, $00, $00, $82, $00, $00, $00, $70, $00, $00, $B0, $C4
    .byte   $BE, $D0, $00, $00, $A8, $00, $00, $E2, $B8, $DC, $00, $78, $00

sv_cue_lo:      .byte $90, $70, $54
sv_pal:
    .byte $0F,$13,$27,$30
sv_opt_hi:      .byte $20, $21
sv_opt_lo:      .byte $C2, $02
sv_opt_s_lo:    .byte <str_l0, <str_l1
sv_opt_s_hi:    .byte >str_l0, >str_l1

sv_pr_lo:       .byte <sv_p0, <sv_p1, <sv_p2
sv_pr_hi:       .byte >sv_p0, >sv_p1, >sv_p2
sv_plen:        .byte 3, 2, 2       ; prompt tokens per line
sv_p2:          .word 1,403
sv_p0:          .word 1, 338, 286   ; BOS + " She was"
sv_p1:          .word 1, 346        ; BOS + " He"

sv_pfx_lo:      .byte <str_px0, <str_px1, <str_px2
sv_pfx_hi:      .byte >str_px0, >str_px1, >str_px2
str_px2:        .byte "Once",0
str_px0:        .byte "She was", 0
str_px1:        .byte "He", 0

sv_box_top:     .byte $E0,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E2, 0
sv_box_bot:     .byte $E5,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E7, 0

str_sv_title:   .byte $FC,$FA,$FD," SIGNAL VOICE - PHONEME ", 0
str_l2:         .byte "VOICE C: TIDE TALE (ONCE)",0
str_l0:         .byte "VOICE A: HARBOR LOG (SHE)", 0
str_l1:         .byte "VOICE B: KEEPER LOG (HE) ", 0
str_sv_rdy:     .byte $1B," READY  A:SAY  ST:CHIME   ", 0
str_sv_thk:     .byte $FE," TUNING VOICE...  (B:STOP)", 0
str_sv_spk:     .byte $1B," ON AIR: SPEAKING (B:STOP)", 0
str_sv_cue:     .byte $1B," RADIO CHIME CUE PLAYING  ", 0
str_sv_mut:     .byte "  VOICE: MUTED (CAPTIONS)   ", 0
str_sv_ctrl:    .byte "U/D:LINE R:REPLAY SEL:MUTE ", 0

.include "src/runtime/tokens4nes_rt_bundle.inc"
