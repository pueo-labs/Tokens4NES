; Optional electronic voice for a game that has reserved the stock APU.
; Enter with X = validated model phone ID 1..39. The generated routine
; starts a pulse/noise sound, writes the remaining hold frames, then returns.
; The caller counts down once per frame and silences all channels with $4015=0
; at a separator, cancellation or end of line.
.macro speech_apu_player hold
    .local voiced
    lda speech_noise,x
    beq voiced
    sta $400E
    lda #8
    sta $4015
    lda #$34
    sta $400C
    lda #$08
    sta $400F
    lda #2
    sta hold
    rts
voiced:
    lda #3
    sta $4015
    lda #$B7
    sta $4000
    lda #$31
    sta $4004
    lda speech_pitch,x
    sta $4002
    lda speech_formant,x
    sta $4006
    lda #$09
    sta $4003
    lda #$08
    sta $4007
    lda #4
    sta hold
    rts
.endmacro

; Index order matches the host pronunciation inventory.
.macro speech_apu_tables
speech_noise:
.byte 0,0,0,0,0,0,0,14,3,8,7,0,0,0,5,10,8,0,0,4,9,0,0,0,0,0,0,12,0,2,4,7,5,0,0,6,0,0,3,6
speech_pitch:
.byte 0,73,69,86,90,79,66,0,0,0,0,78,100,77,0,0,0,88,93,0,0,115,140,127,145,111,92,0,110,0,0,0,0,119,129,0,130,106,0,0
speech_formant:
.byte 0,48,39,51,59,55,34,0,0,0,0,43,47,38,0,0,0,37,30,0,0,72,101,91,85,65,54,0,80,0,0,0,0,76,82,0,86,51,0,0
.endmacro
