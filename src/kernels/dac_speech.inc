; =============================================================================
; Tokens4NES Pure-6502 2A03 $4011 7-Bit DAC Formant Speech Engine (SAM-Class)
; =============================================================================
; Synthesizes speech-like formants directly onto the stock Ricoh 2A03 7-bit DAC
; ($4011) with ZERO hardware DMC DMA (no controller glitches, no expansion chip).
;
; DSP features:
;   1. Click-free DC ramp: smoothly ramps $4011 from $00 -> $40 before utterance
;      and $40 -> $00 after utterance to avoid speaker pop.
;   2. Dual sine-wave formants (F1 + F2 from 64-entry sine LUT) for vowels with
;      linear coarticulation step interpolation between adjacent phonemes.
;   3. 8-bit Galois LFSR fricative noise generator for unvoiced consonants
;      ('S','F','T','H','K','P').
;   4. Punctuation-driven F0 prosody: downward drift on '.', upward lift on '?',
;      midpoint silence pause on ','.
;
; Inputs:
;   ZP_XPTR (lo/hi) = pointer to ASCII text buffer
;   A               = byte length (0..31)
; Clobbers: A, X, Y, ZP_T0..ZP_T3, ZP_A0..ZP_A3, ZP_B0..ZP_B1, ZP_CNT
; =============================================================================

APU_DAC = $4011

dac_speak_ascii:
    sta ZP_CNT
    bne :+
    rts
:

    ; 1. Click-free ramp-up: $00 -> $40
    ldx #$00
@ramp_up:
    stx APU_DAC
    ldy #6
@ru_d:
    dey
    bne @ru_d
    inx
    cpx #$41
    bne @ramp_up

    ; Initialize current formant phase increments (F1=ZP_A0, F2=ZP_A1) & phase accumulators
    lda #12
    sta ZP_A0
    lda #28
    sta ZP_A1
    lda #0
    sta ZP_A2                       ; F1 phase
    sta ZP_A3                       ; F2 phase
    lda #$A5
    sta ZP_B0                       ; 8-bit LFSR fricative state
    lda #0
    sta ZP_B1                       ; char index

@char_lp:
    ldy ZP_B1
    cpy ZP_CNT
    bcc :+
    jmp @ramp_down_start
:
    lda (ZP_XPTR),y

    ; Punctuation prosody & pauses
    cmp #','
    bne :+
    jmp @do_pause
:
    cmp #' '
    bne :+
    jmp @do_pause
:
    cmp #'.'
    bne :+
    jmp @prosody_fall
:
    cmp #'?'
    bne :+
    jmp @prosody_rise
:

    ; Uppercase ASCII
    and #$DF
    cmp #'A'
    beq @v_a
    cmp #'E'
    beq @v_e
    cmp #'I'
    beq @v_i
    cmp #'O'
    beq @v_o
    cmp #'U'
    beq @v_u
    cmp #'S'
    bne :+
    jmp @do_fric
:
    cmp #'F'
    bne :+
    jmp @do_fric
:
    cmp #'T'
    bne :+
    jmp @do_fric
:
    cmp #'H'
    bne :+
    jmp @do_fric
:
    cmp #'K'
    bne :+
    jmp @do_fric
:
    cmp #'P'
    bne :+
    jmp @do_fric
:
    ; Voiced consonant / nasal (low smooth formant)
    lda #8
    sta ZP_T0
    lda #18
    sta ZP_T1
    jmp @synth_voiced

@v_a:
    lda #16                         ; F1 ~730 Hz
    sta ZP_T0
    lda #26                         ; F2 ~1090 Hz
    sta ZP_T1
    jmp @synth_voiced
@v_e:
    lda #12                         ; F1 ~530 Hz
    sta ZP_T0
    lda #40                         ; F2 ~1840 Hz
    sta ZP_T1
    jmp @synth_voiced
@v_i:
    lda #7                          ; F1 ~270 Hz
    sta ZP_T0
    lda #48                         ; F2 ~2290 Hz
    sta ZP_T1
    jmp @synth_voiced
@v_o:
    lda #13                         ; F1 ~570 Hz
    sta ZP_T0
    lda #20                         ; F2 ~840 Hz
    sta ZP_T1
    jmp @synth_voiced
@v_u:
    lda #8                          ; F1 ~300 Hz
    sta ZP_T0
    lda #21                         ; F2 ~870 Hz
    sta ZP_T1
    jmp @synth_voiced

@prosody_fall:
    ; Gentle downward pitch drift on period '.'
    lda ZP_A0
    sec
    sbc #2
    bcs :+
    lda #6
:
    sta ZP_T0
    lda ZP_A1
    sta ZP_T1
    jmp @synth_voiced

@prosody_rise:
    ; Upward pitch lift on question '?'
    lda ZP_A0
    clc
    adc #4
    sta ZP_T0
    lda ZP_A1
    clc
    adc #6
    sta ZP_T1
    jmp @synth_voiced

@do_pause:
    lda #$40
    sta APU_DAC
    ldx #24
    ldy #0
@p_lp:
    dey
    bne @p_lp
    dex
    bne @p_lp
    jmp @next_ch

@do_fric:
    ; Unvoiced fricative: fast 8-bit Galois LFSR centered at $40 (+/- 14)
    ldx #48
@fr_lp:
    lda ZP_B0
    lsr a
    bcc :+
    eor #$B8
:
    sta ZP_B0
    and #$1F
    clc
    adc #$30
    sta APU_DAC
    ldy #8
@fr_d:
    dey
    bne @fr_d
    dex
    bne @fr_lp
    jmp @next_ch

@synth_voiced:
    ; Linear coarticulation: step current F1/F2 halfway toward target ZP_T0/T1
    lda ZP_A0
    clc
    adc ZP_T0
    ror a
    sta ZP_A0
    lda ZP_A1
    clc
    adc ZP_T1
    ror a
    sta ZP_A1

    ; Render 64 7-bit DAC samples summing sin(F1) + sin(F2) centered at $40
    ldx #64
@sv_lp:
    clc
    lda ZP_A2
    adc ZP_A0
    sta ZP_A2
    lsr a
    lsr a
    and #$3F
    tay
    lda dac_sin64,y
    sta ZP_T2

    clc
    lda ZP_A3
    adc ZP_A1
    sta ZP_A3
    lsr a
    lsr a
    and #$3F
    tay
    lda dac_sin64,y
    lsr a                           ; F2 at 0.5x amplitude
    clc
    adc ZP_T2
    clc
    adc #$22                        ; center exactly at $40 (34..94) matching DC ramp midpoint
    and #$7F
    sta APU_DAC

    ldy #6
@sv_d:
    dey
    bne @sv_d
    dex
    bne @sv_lp

    ; Snap F1/F2 to target for second half of phoneme
    lda ZP_T0
    sta ZP_A0
    lda ZP_T1
    sta ZP_A1

@next_ch:
    inc ZP_B1
    jmp @char_lp

@ramp_down_start:
    ; 2. Click-free ramp-down: $40 -> $00
    ldx #$40
@ramp_dn:
    stx APU_DAC
    ldy #6
@rd_d:
    dey
    bne @rd_d
    dex
    bpl @ramp_dn
@exit_now:
    rts

; 64-entry unsigned sine LUT in [0..40] for 7-bit $4011 formant summation
dac_sin64:
    .byte 20, 22, 24, 26, 28, 30, 31, 33, 34, 36, 37, 38, 39, 39, 40, 40
    .byte 40, 40, 40, 39, 39, 38, 37, 36, 34, 33, 31, 30, 28, 26, 24, 22
    .byte 20, 18, 16, 14, 12, 10,  9,  7,  6,  4,  3,  2,  1,  1,  0,  0
    .byte  0,  0,  0,  1,  1,  2,  3,  4,  6,  7,  9, 10, 12, 14, 16, 18
