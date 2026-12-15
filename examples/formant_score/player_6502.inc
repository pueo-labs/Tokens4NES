; =============================================================================
; Pure 6502 2A03 Formant Score Player Kernel (#85)
; =============================================================================
; Plays an 8-byte-per-frame formant score at 60 Hz during NMI without using
; $4011 PCM writes. Each frame drives:
;   Byte 0: $4000 Pulse 1 duty + constant volume (F1 amplitude)
;   Byte 1: $4002 Pulse 1 timer low (F1 resonance period)
;   Byte 2: [2:0] $4003 Pulse 1 timer high (bit 7 = skip write, no phase reset)
;           [5:4] Triangle timer high bits [1:0]
;   Byte 3: $4004 Pulse 2 duty + constant volume (F2 amplitude)
;   Byte 4: $4006 Pulse 2 timer low (F2 resonance period)
;   Byte 5: [2:0] $4007 Pulse 2 timer high (bit 7 = skip write, no phase reset)
;   Byte 6: $400A Triangle timer low (F0 voicing; 0 with hi=0 silences $4008)
;   Byte 7: [7:4] Noise volume (0 = silence $400C), [3:0] $400E noise period
; =============================================================================

PPUCTRL   = $2000
PPUMASK   = $2001
PPUSTATUS = $2002

ZP_PTR    = $10         ; 2B pointer to current 8-byte formant frame
ZP_LEFT   = $12         ; frames remaining to play
ZP_ACTIVE = $13         ; 1 while playing, 0 when finished
ZP_PLAYED = $14         ; frames played count
ZP_TMP    = $15         ; scratch
ZP_TRI_LO = $16         ; scratch for triangle timer low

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
@v1:
    bit PPUSTATUS
    bpl @v1
    lda #$00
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
@v2:
    bit PPUSTATUS
    bpl @v2

    ; Initialize MMC1 (SXROM): PRG bank 0 at $8000, PRG-RAM enabled at $6000.
    lda #$80
    sta $8000
    lda #$0E
    jsr mmc1_ctrl
    lda #$00
    jsr mmc1_chr0
    lda #$00
    jsr mmc1_prg

    ; Enable Pulse 1, Pulse 2, Triangle, Noise (no DMC).
    lda #$0F
    sta $4015
    lda #$30
    sta $4000
    sta $4004
    sta $400C
    lda #$00
    sta $4008

    ; Point to formant_score_data in BANK00.
    lda #<formant_score_data
    sta ZP_PTR
    lda #>formant_score_data
    sta ZP_PTR+1
    lda #FORMANT_FRAME_COUNT
    sta ZP_LEFT
    lda #$01
    sta ZP_ACTIVE
    lda #$00
    sta ZP_PLAYED

    ; Enable NMI for 60 Hz frame-rate formant score playback.
    lda #$80
    sta PPUCTRL

@idle:
    jmp @idle

nmi_handler:
    pha
    txa
    pha
    tya
    pha

    lda ZP_ACTIVE
    bne @nmi_active
    jmp @nmi_done
@nmi_active:

    lda ZP_LEFT
    bne @play_frame

    ; Silence all 4 APU channels cleanly on completion.
    lda #$30
    sta $4000
    sta $4004
    sta $400C
    lda #$00
    sta $4008
    sta ZP_ACTIVE

    ; Write completion receipt "FS01" + played frame count to PRG-RAM $6000.
    lda #'F'
    sta $6000
    lda #'S'
    sta $6001
    lda #'0'
    sta $6002
    lda #'1'
    sta $6003
    lda ZP_PLAYED
    sta $6004
    jmp @nmi_done

@play_frame:
    ; Byte 0: Pulse 1 duty + constant volume
    ldy #$00
    lda (ZP_PTR),y
    sta $4000

    ; Byte 1: Pulse 1 timer low
    iny
    lda (ZP_PTR),y
    sta $4002

    ; Byte 2: Pulse 1 timer high [2:0] (skip $4003 if bit 7 set), tri hi [5:4]
    iny
    lda (ZP_PTR),y
    sta ZP_TMP
    bmi @skip_p1_hi
    and #$07
    sta $4003
@skip_p1_hi:

    ; Byte 3: Pulse 2 duty + constant volume
    iny
    lda (ZP_PTR),y
    sta $4004

    ; Byte 4: Pulse 2 timer low
    iny
    lda (ZP_PTR),y
    sta $4006

    ; Byte 5: Pulse 2 timer high [2:0] (skip $4007 if bit 7 set)
    iny
    lda (ZP_PTR),y
    bmi @skip_p2_hi
    and #$07
    sta $4007
@skip_p2_hi:

    ; Byte 6: Triangle timer low (F0 voicing)
    iny
    lda (ZP_PTR),y
    sta ZP_TRI_LO
    bne @tri_on
    lda ZP_TMP
    and #$30
    bne @tri_on
    lda #$00
    sta $4008
    beq @tri_done
@tri_on:
    lda #$81
    sta $4008
    lda ZP_TRI_LO
    sta $400A
    lda ZP_TMP
    lsr a
    lsr a
    lsr a
    lsr a
    and #$03
    sta $400B
@tri_done:

    ; Byte 7: Noise volume [7:4] and period [3:0]
    iny
    lda (ZP_PTR),y
    sta ZP_TMP
    lsr a
    lsr a
    lsr a
    lsr a
    beq @noise_off
    ora #$30
    sta $400C
    lda ZP_TMP
    and #$0F
    sta $400E
    lda #$08
    sta $400F
    bne @noise_done
@noise_off:
    lda #$30
    sta $400C
@noise_done:

    ; Advance pointer by 8 bytes.
    clc
    lda ZP_PTR
    adc #$08
    sta ZP_PTR
    bcc @no_carry
    inc ZP_PTR+1
@no_carry:
    dec ZP_LEFT
    inc ZP_PLAYED

@nmi_done:
    pla
    tay
    pla
    tax
    pla
    rti

irq_handler:
    rti

mmc1_ctrl:
    jsr mmc1_write
    sta $9FFF
    rts

mmc1_chr0:
    jsr mmc1_write
    sta $BFFF
    rts

mmc1_prg:
    jsr mmc1_write
    sta $FFFF
    rts

mmc1_write:
    sta $8000
    lsr a
    sta $8000
    lsr a
    sta $8000
    lsr a
    sta $8000
    lsr a
    rts
