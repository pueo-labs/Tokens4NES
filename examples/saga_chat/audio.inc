; =============================================================================
; Saga Chat 2A03 / 2A07 Tactile SFX & Nib/Mara Formant Voice Motifs
; =============================================================================
; Zero $4011 PCM writes. Uses Pulse 1 (F1), Pulse 2 (F2), and Triangle (F0)
; with authentic NTSC 2A03 or PAL 2A07 (when PAL_REGION is defined) timers.
; =============================================================================

.ifdef PAL_REGION
T_KEY_LO    = $3D
T_DEL_LO    = $60
T_NIB_F1    = $D0
T_NIB_F2    = $4A
T_NIB_F0    = $70
T_MARA_F1   = $F4
T_MARA_F2   = $5C
T_MARA_F0   = $98
T_CALC_A    = $EB   ; A440 on 2A07 PAL (235)
T_CALC_E    = $9D   ; E659 on 2A07 PAL (157)
T_REF_LO    = $40
T_REF_HI    = $02
.else
T_KEY_LO    = $42
T_DEL_LO    = $68
T_NIB_F1    = $E0
T_NIB_F2    = $50
T_NIB_F0    = $78
T_MARA_F1   = $06
T_MARA_F2   = $64
T_MARA_F0   = $A4
T_CALC_A    = $FD   ; A440 on 2A03 NTSC (253)
T_CALC_E    = $A9   ; E659 on 2A03 NTSC (169)
T_REF_LO    = $60
T_REF_HI    = $02
.endif

audio_init:
    lda #$0F
    sta $4015
    lda #$00
    sta sfx_timer
    sta sfx_kind
    jmp audio_silence

audio_silence:
    lda #$30
    sta $4000
    sta $4004
    sta $400C
    lda #$00
    sta $4008
    rts

; Trigger sound effect A (1=key, 2=del, 3=swap, 4=nib, 5=mara, 6=calc, 7=refusal).
audio_trigger:
    sta sfx_kind
    cmp #3
    bcc @short
    cmp #4
    bcc @med
    lda #10
    sta sfx_timer
    rts
@med:
    lda #6
    sta sfx_timer
    rts
@short:
    lda #2
    sta sfx_timer
    rts

audio_tick:
    lda sfx_timer
    beq @at_idle
    dec sfx_timer
    beq audio_silence
    lda sfx_kind
    cmp #1
    beq @fx_key
    cmp #2
    beq @fx_del
    cmp #3
    beq @fx_swap
    cmp #4
    beq @fx_nib
    cmp #5
    beq @fx_mara
    cmp #6
    bne :+
    jmp @fx_calc
:
    jmp @fx_refusal
@at_idle:
    rts

@fx_key:
    lda #$95
    sta $4000
    lda #T_KEY_LO
    sta $4002
    lda #$00
    sta $4003
    rts

@fx_del:
    lda #$94
    sta $4000
    lda #T_DEL_LO
    sta $4002
    lda #$00
    sta $4003
    rts

@fx_swap:
    lda #$B6
    sta $4000
    lda sfx_timer
    cmp #3
    bcs @sw_lo
    lda #T_CALC_E
    jmp @sw_go
@sw_lo:
    lda #T_CALC_A
@sw_go:
    sta $4002
    lda #$00
    sta $4003
    rts

@fx_nib:
    ; Bright two-formant voice motif for Nib (Pulse 1 F1 + Pulse 2 F2 + Tri F0).
    lda #$B7
    sta $4000
    lda #T_NIB_F1
    clc
    adc sfx_timer
    sta $4002
    lda #$00
    sta $4003
    lda #$75
    sta $4004
    lda #T_NIB_F2
    sta $4006
    lda #$00
    sta $4007
    lda #$81
    sta $4008
    lda #T_NIB_F0
    sta $400A
    lda #$01
    sta $400B
    rts

@fx_mara:
    ; Warmer, lower-F0 two-formant voice motif for Mara (distinct from Nib).
    lda #$B7
    sta $4000
    lda #T_MARA_F1
    clc
    adc sfx_timer
    sta $4002
    lda #$01
    sta $4003
    lda #$75
    sta $4004
    lda #T_MARA_F2
    sta $4006
    lda #$00
    sta $4007
    lda #$81
    sta $4008
    lda #T_MARA_F0
    sta $400A
    lda #$01
    sta $400B
    rts

@fx_calc:
    ; Crisp fifth arpeggio (A440 -> E659) for confirmed 6502 arithmetic.
    lda #$B8
    sta $4000
    lda sfx_timer
    cmp #5
    bcs @ca_1
    lda #T_CALC_E
    jmp @ca_go
@ca_1:
    lda #T_CALC_A
@ca_go:
    sta $4002
    lda #$00
    sta $4003
    rts

@fx_refusal:
    lda #$B5
    sta $4000
    lda #T_REF_LO
    sta $4002
    lda #T_REF_HI
    sta $4003
    rts
