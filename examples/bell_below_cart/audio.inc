; =============================================================================
; 2A03 music and effects. Runs once a frame from the NMI, never maps a bank and
; never writes $4011. Four tracks (two pulses, triangle, noise) with software
; envelopes. Effects borrow a channel and hand it back.
;
; Track bytes: $00 rest, $01-$3F note, $80-$BF length in frames 1-64 for what
; follows, $C0-$CF instrument, $F0 hold (longer notes), $FF back to the start.
; =============================================================================
au_ptr  = au0           ; 4 x 2
au_wait = au0+8
au_len  = au0+12
au_note = au0+16
au_vol  = au0+20
au_ins  = au0+24
au_age  = au0+28
au_own  = $0700         ; frames an effect still holds each channel
au_home = $0704         ; 4 x 2, loop points
au_hi   = $070C         ; last high period byte written, to avoid clicks
fx_ptr  = $0710         ; 2, in RAM: copied to n0 when used
fx_wait = $0712
song_id = $0714
au_x    = $0715
fx_y    = $0716
au_mute = $0717
toll_kind = $0718        ; 0 the bell below, 4 the bell above
toll_far  = $07B0        ; 1 when it comes from over the roofs
toll_again = $07B1       ; 1 when the upper tone has to be set up again

audio_reset:
    lda #$0F
    sta $4015
    lda #$08
    sta $4001               ; sweep off, keeps low notes sounding
    sta $4005
    lda #$30
    sta $4000
    sta $4004
    sta $400C
    lda #$80
    sta $4008
    lda #0
    sta $400F
    lda #$FF
    sta song_id
    rts

; A = song. Keeps playing if it is already on.
song_title:
    lda #0
song_play:
    cmp song_id
    bne @new
    rts
@new:
    sta song_id
    asl a
    asl a
    asl a
    tax
    lda #1
    sta au_mute             ; the NMI leaves the tracks alone meanwhile
    ldy #0
@c:
    lda songs,x
    sta au_ptr,y
    sta au_home,y
    inx
    iny
    cpy #8
    bne @c
    ldx #3
@z:
    lda #1
    sta au_wait,x
    sta au_len,x
    lda #0
    sta au_note,x
    sta au_vol,x
    sta au_ins,x
    lda #$FF
    sta au_hi,x
    dex
    bpl @z
    lda #0
    sta au_mute
    rts

stop_song:
    lda #$FF
    sta song_id
    ldx #7
    lda #0
@c:
    sta au_ptr,x
    dex
    bpl @c
    ldx #3
@v:
    sta au_note,x
    sta au_vol,x
    dex
    bpl @v
    rts

audio_tick:
    lda au_mute
    beq @go
    rts
@go:
    ldx #0
@track:
    stx au_x
    jsr track_step
    ldx au_x
    jsr track_out
    ldx au_x
    inx
    cpx #4
    bne @track
    jsr fx_step
    jmp toll_step

; Read a track until something sounds or rests. X = channel.
track_step:
    txa
    asl a
    tay
    lda au_ptr+1,y
    bne @on
    rts
@on:
    inc au_age,x
    dec au_wait,x
    beq @fetch
    rts
@fetch:
    lda au_ptr,y
    sta n1
    lda au_ptr+1,y
    sta n2
    sty n3
    ldy #0
@next:
    lda (n1),y
    iny
    cmp #$40
    bcc @note
    cmp #$C0
    bcc @len
    cmp #$F0
    beq @hold
    bcs @loop
    and #$0F
    sta au_ins,x
    bpl @next
@len:
    and #$3F
    clc
    adc #1
    sta au_len,x
    bne @next
@loop:
    ldy n3
    lda au_home,y
    sta n1
    lda au_home+1,y
    sta n2
    ldy #0
    beq @next
@note:
    sta au_note,x
    lda #0
    sta au_age,x
    lda #$FF
    sta au_hi,x
    stx n0
    lda au_ins,x
    tax
    lda ins_vol,x
    ldx n0
    sta au_vol,x
@hold:
    lda au_len,x
    sta au_wait,x
    tya
    ldy n3
    clc
    adc n1
    sta au_ptr,y
    lda n2
    adc #0
    sta au_ptr+1,y
    rts

; Envelope and registers for channel X, unless an effect holds it.
track_out:
    lda au_ins,x
    tay
    lda au_age,x
    and ins_rate,y
    bne @level
    lda au_vol,x
    cmp ins_floor,y
    beq @level
    bcc @level
    dec au_vol,x
@level:
    lda au_own,x
    beq @mine
    dec au_own,x
    bne @held
    lda #$FF
    sta au_hi,x
@held:
    rts
@mine:
    lda au_note,x
    bne @sound
    cpx #2
    beq @tri_off
    lda #$30
    cpx #3
    bne *+5
    jmp @noise_v
    bne @pulse_v
@tri_off:
    lda #$80
    sta $4008
    rts
@sound:
    cpx #2
    beq @tri
    cpx #3
    beq @noise
    lda ins_duty,y
    ora #$30
    ora au_vol,x
@pulse_v:
    pha
    txa
    asl a
    asl a
    tay
    pla
    sta $4000,y
    lda au_note,x
    beq @r
    sty n3
    tay
    lda note_lo-1,y
    sta n1
    lda note_hi-1,y
    sta n2
    ; A slow shiver once a note has settled.
    lda au_age,x
    cmp #18
    bcc @flat
    and #8
    beq @flat
    inc n1
    bne @flat
    dec n1
@flat:
    ldy n3
    lda n1
    sta $4002,y
    lda n2
    cmp au_hi,x
    beq @r
    sta au_hi,x
    ora #$08
    sta $4003,y
@r:
    rts
@tri:
    tay
    lda au_vol,x
    beq @tri_off            ; triangle has no volume: its envelope is a gate
    lda #$FF
    sta $4008
    lda note_lo-1,y
    sta $400A
    lda note_hi-1,y
    cmp au_hi,x
    beq @r
    sta au_hi,x
    ora #$08
    sta $400B
    rts
@noise:
    and #$0F
    sta $400E
    lda #$30
    ora au_vol,x
@noise_v:
    sta $400C
    rts

; -----------------------------------------------------------------------------
; Small effects on pulse 2. Rows of control, low, high, frames. 0 ends.
; -----------------------------------------------------------------------------
sfx_click:
    lda #fx_click-fx_base
    bne fx_start
sfx_move:
    lda #fx_move-fx_base
    bne fx_start
sfx_no:
    lda #fx_no-fx_base
    bne fx_start
sfx_clue:
    lda #fx_clue-fx_base
    bne fx_start
sfx_voice:
    ; Every speaker has a pitch. Small steps keep it from droning.
    lda fx_wait
    bne fx_busy
    lda speaker
    asl a
    asl a
    asl a
    adc #fx_voice-fx_base-8
fx_start:
    sta fx_ptr
    lda #1
    sta fx_wait
fx_busy:
    rts

fx_step:
    lda fx_wait
    beq @r
    dec fx_wait
    bne @hold
    ldy fx_ptr
    lda fx_base,y
    beq @r
    sta $4004
    lda fx_base+1,y
    sta $4006
    lda fx_base+2,y
    ora #$08
    sta $4007
    lda fx_base+3,y
    sta fx_wait
    tya
    clc
    adc #4
    sta fx_ptr
@hold:
    lda #2
    sta au_own+1
@r:
    rts

; Two bells. The one below: strike tone, a minor third above its octave, and a
; hum an octave down, each dying at its own pace until nothing is left. The one
; above is the same bell cast smaller, a fourth higher. From far away there is
; no blow and no hum: the tone swells, at half the level, and dies sooner.
sfx_ring:
    lda #4
    bne toll_near
sfx_toll:
    lda st_place
    cmp #PL_SHORE
    beq sfx_toll_near
    lda #1
    sta toll_far
    lda #0
    sta toll_kind
    beq toll_start
sfx_toll_near:
    lda #0
toll_near:
    sta toll_kind
    lda #0
    sta toll_far
    lda #$3F                ; the blow itself
    sta $400C
    lda #$0A
    sta $400E
    lda #0
    sta $400F
    lda #2
    sta au_own+3
toll_start:
    lda #TOLL
    sta toll_t
    rts

toll_step:
    lda toll_t
    bne @on
    rts
@on:
    cmp #TOLL
    bne @ring
    ldx toll_kind
    lda bells,x             ; the strike, and the hum on the triangle
    sta $4002
    sta $400A
    lda bells+1,x
    ora #$08
    sta $4003
    sta $400B
    lda #1
    sta toll_again
@ring:
    lda toll_t
    lsr a
    lsr a
    lsr a
    lsr a
    tay                     ; 15 at the blow, 0 at the end
    lda toll_far
    beq @near
    ; Far: rise for eight frames, then the same fall at half the level.
    lda #TOLL
    sec
    sbc toll_t
    lsr a
    cmp #4
    bcc @far
    lda toll_low,y
    lsr a
@far:
    ora #$70
    bne @strike
@near:
    lda toll_low,y
    ora #$B0
@strike:
    sta $4000
    lda #2
    sta au_own
    ; The hum has no level of its own, so it goes while the strike still covers it.
    lda toll_far
    bne @upper
    cpy #12
    bcc @upper
    lda #$FF
    sta $4008
    lda #2
    sta au_own+2
@upper:
    lda toll_high,y
    beq @next
    ldx toll_far
    beq @loud
    lsr a
@loud:
    ldx fx_wait             ; a voice or a click has the channel
    beq @mine
    lda #1
    sta toll_again
    bne @next
@mine:
    ora #$70
    sta $4004
    ; Two frames in four the upper tone is a hair flat, so the two beat.
    lda toll_t
    and #2
    lsr a
    ldx toll_kind
    clc
    adc bells+2,x
    sta $4006
    lda toll_again
    beq @held
    lda bells+3,x
    ora #$08
    sta $4007
    lda #0
    sta toll_again
@held:
    lda #2
    sta au_own+1
@next:
    ; Quick at first, then at half the pace: about seven seconds in all.
    lda toll_t
    cmp #TOLL_SLOW
    bcs @dec
    lda frame
    lsr a
    bcc @r
@dec:
    dec toll_t
@r:
    rts
TOLL      = 250
TOLL_SLOW = 176
toll_low:  .byte 0, 1, 1, 2, 2, 3, 3, 4, 5, 5, 6, 7, 8, 10, 11, 12
toll_high: .byte 0, 0, 0, 0, 1, 1, 1, 2, 2, 3, 3, 4, 5, 7, 9, 10

bells: .word 427, 179, 320, 134
fx_base:
fx_click: .byte $B6, $7E, 0, 2, $B3, $5E, 0, 2, 0
fx_move:  .byte $72, $A9, 0, 2, 0
fx_no:    .byte $B6, $F8, 2, 4, $B4, $57, 3, 6, 0
fx_clue:  .byte $B7, $BD, 0, 5, $B7, $96, 0, 5, $B8, $7E, 0, 5, $B8, $5E, 0, 10, $B4, $5E, 0, 8, $B2, $5E, 0, 8, 0
fx_voice:
    .byte $73, $0C, 1, 2, 0, 0, 0, 0    ; Maren
    .byte $B3, $F9, 1, 2, 0, 0, 0, 0    ; Orin
    .byte $33, $7B, 1, 2, 0, 0, 0, 0    ; Sable
    .byte $73, $52, 1, 2, 0, 0, 0, 0    ; Edda
    .byte $B3, $A9, 0, 3, 0, 0, 0, 0    ; the bell below

; Instruments: 0 bell, 1 soft pluck, 2 bass, 3 reed, 4 echo, 5 brush
ins_duty:  .byte $80, $40, $00, $40, $80, $00
ins_vol:   .byte 9, 5, 15, 6, 4, 3
ins_floor: .byte 1, 1, 15, 4, 0, 0
ins_rate:  .byte 7, 3, 0, 7, 7, 1
.include "tables/music.inc"
