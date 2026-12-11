; =============================================================================
; Tokens4NES 2A03 APU Subtle Telemetry Audio & Battery-Backed SRAM Persistence
; =============================================================================
; Audio cues (muted unless ZP_AUDIO_EN != 0):
;   1 = soft key-click on token emit (Pulse 1 high brief blip)
;   2 = subtle layer tick (Noise very low volume)
;   3 = gentle story completion chime (Pulse 1 warm tone)
;
; Battery-backed PRG-RAM persistence at PRG_SAVE_HDR ($6F80 in PRG-RAM Bank 0):
;   +0..3 : Magic "RLM1"
;   +4    : ZP_PAL_MODE (0=green, 1=amber)
;   +5    : ZP_TOP_K    (1=greedy, 4=top4)
;   +6    : ZP_INV_TEMP (16=1.0)
;   +7    : ZP_REP_PEN  (0=off, 1=repetition, 2=DRY)
;   +8    : ZP_AUDIO_EN (0/1)
;   +9    : ZP_PRESET_ID (0..4)
;   +10..11: Last LFSR seed
;   +12..13: Last verified receipt CRC-16
;   +14..15: Header CRC-16/CCITT over bytes 0..13
; =============================================================================

apu_init:
    lda #$00
    sta APU_STATUS                  ; silence all channels
    lda #$40
    sta APU_FRAME                   ; disable frame IRQ
    lda #$09                        ; enable Pulse 1 + Noise
    sta APU_STATUS
    lda #$30                        ; volume 0
    sta APU_SQ1_VOL
    sta APU_NOI_VOL
    rts

; Called from NMI if ZP_SFX_REQ != 0 (fast, < 40 cycles, zero mapper access)
apu_service_nmi:
    lda ZP_SFX_REQ
    beq @done
    ldx #0
    stx ZP_SFX_REQ
    ldx ZP_AUDIO_EN
    beq @done                       ; muted
    cmp #1
    beq @sfx_click
    cmp #2
    beq @sfx_tick
    ; sfx 3: warm completion chime
    lda #$84                        ; duty 50%, env decay speed 4
    sta APU_SQ1_VOL
    lda #$00
    sta APU_SQ1_SWP
    lda #$D5                        ; ~A4 phosphor terminal beep
    sta APU_SQ1_LO
    lda #$18                        ; short length
    sta APU_SQ1_HI
    rts
@sfx_click:
    lda #$02                        ; duty 12.5%, fast decay
    sta APU_SQ1_VOL
    lda #$00
    sta APU_SQ1_SWP
    lda #$45                        ; brief crisp key click
    sta APU_SQ1_LO
    lda #$08
    sta APU_SQ1_HI
    rts
@sfx_tick:
    lda #$01                        ; very quiet short noise tick
    sta APU_NOI_VOL
    lda #$04
    sta APU_NOI_LO
    lda #$08
    sta APU_NOI_HI
@done:
    rts

; -----------------------------------------------------------------------------
; Battery-backed SRAM load/save (caller must have PRG-RAM Bank 0 mapped!)
; -----------------------------------------------------------------------------
sram_load_or_defaults:
    lda #0
    jsr mapper_set_ram_bank
    ; Check magic "RLM1"
    lda PRG_SAVE_HDR+0
    cmp #'R'
    bne @defaults
    lda PRG_SAVE_HDR+1
    cmp #'L'
    bne @defaults
    lda PRG_SAVE_HDR+2
    cmp #'M'
    bne @defaults
    lda PRG_SAVE_HDR+3
    cmp #'1'
    bne @defaults

    ; Verify CRC-16 over bytes 0..13
    jsr crc16_init
    ldy #0
@crc_lp:
    lda PRG_SAVE_HDR,y
    jsr crc16_update_byte
    iny
    cpy #14
    bne @crc_lp
    lda ZP_CRC_LO
    cmp PRG_SAVE_HDR+14
    bne @defaults
    lda ZP_CRC_HI
    cmp PRG_SAVE_HDR+15
    bne @defaults

    ; Valid battery-backed settings! Restore with bounds sanitization:
    lda PRG_SAVE_HDR+4
    and #1
    sta ZP_PAL_MODE
    lda PRG_SAVE_HDR+5
    cmp #4
    beq :+
    lda #1
:
    sta ZP_TOP_K
    lda PRG_SAVE_HDR+6
    bne :+
    lda #16
:
    sta ZP_INV_TEMP
    lda PRG_SAVE_HDR+7
    cmp #3
    bcc :+
    lda #0
:
    sta ZP_REP_PEN
    lda PRG_SAVE_HDR+8
    and #1
    sta ZP_AUDIO_EN
    lda PRG_SAVE_HDR+9
    cmp #5
    bcc :+
    lda #0
:
    sta ZP_PRESET_ID
    lda PRG_SAVE_HDR+10
    sta ZP_LFSR_LO
    lda PRG_SAVE_HDR+11
    sta ZP_LFSR_HI
    rts

@defaults:
    lda #0
    sta ZP_PAL_MODE                 ; Phosphor Green default
    sta ZP_REP_PEN                  ; Off for exact T2 greedy
    sta ZP_AUDIO_EN                 ; Muted by default
    sta ZP_PRESET_ID                ; Preset 0 (BOS)
    lda #1
    sta ZP_TOP_K                    ; Greedy argmax default
    lda #16
    sta ZP_INV_TEMP                 ; 1.0x
    lda #$34
    sta ZP_LFSR_LO
    lda #$12
    sta ZP_LFSR_HI
    ; fall through to save defaults

sram_save_settings:
    lda #0
    jsr mapper_set_ram_bank
    lda #'R'
    sta PRG_SAVE_HDR+0
    lda #'L'
    sta PRG_SAVE_HDR+1
    lda #'M'
    sta PRG_SAVE_HDR+2
    lda #'1'
    sta PRG_SAVE_HDR+3
    lda ZP_PAL_MODE
    sta PRG_SAVE_HDR+4
    lda ZP_TOP_K
    sta PRG_SAVE_HDR+5
    lda ZP_INV_TEMP
    sta PRG_SAVE_HDR+6
    lda ZP_REP_PEN
    sta PRG_SAVE_HDR+7
    lda ZP_AUDIO_EN
    sta PRG_SAVE_HDR+8
    lda ZP_PRESET_ID
    sta PRG_SAVE_HDR+9
    lda ZP_LFSR_LO
    sta PRG_SAVE_HDR+10
    lda ZP_LFSR_HI
    sta PRG_SAVE_HDR+11
    lda ZP_CRC_LO
    sta PRG_SAVE_HDR+12
    lda ZP_CRC_HI
    sta PRG_SAVE_HDR+13

    ; Compute CRC-16 over bytes 0..13 (preserve active ZP_CRC!)
    lda ZP_CRC_LO
    pha
    lda ZP_CRC_HI
    pha
    jsr crc16_init
    ldy #0
@scrc_lp:
    lda PRG_SAVE_HDR,y
    jsr crc16_update_byte
    iny
    cpy #14
    bne @scrc_lp
    lda ZP_CRC_LO
    sta PRG_SAVE_HDR+14
    lda ZP_CRC_HI
    sta PRG_SAVE_HDR+15
    pla
    sta ZP_CRC_HI
    pla
    sta ZP_CRC_LO
    rts
