; =============================================================================
; Pure 6502 Int8 Tool-Intent Classifier Kernel (#138)
; =============================================================================
; - Verifies CRC-16 over the 330-byte quantized int8 weight + bias table.
; - Extracts a 64-bit feature mask (8 bytes) using rotl8-XOR over character
;   bigrams and whitespace-delimited words (bit-identical to Rust).
; - Computes all 5 signed 16-bit class scores via exact signed int8 dot product.
; - Applies frozen margin-thresholded argmax (abstains to 0=NO_CALL if margin
;   is below INTENT_MARGIN).
; - Writes each case's 20-byte receipt into PRG-RAM ($6000 + case*20) and
;   marks completion with "TI01" + count at $6100.
; =============================================================================

PPUCTRL   = $2000
PPUMASK   = $2001
PPUSTATUS = $2002
PPUSCROLL = $2005

ZP_STR    = $10         ; 2B pointer to current input string
ZP_OUT    = $12         ; 2B pointer to PRG-RAM output record
ZP_WPTR   = $14         ; 2B pointer into intent_weights
ZP_CRC_LO = $16
ZP_CRC_HI = $17
ZP_CASE   = $18
ZP_H      = $19
ZP_INWORD = $1A
ZP_CLS    = $1B
ZP_FIDX   = $1C
ZP_ACC_LO = $1D
ZP_ACC_HI = $1E
ZP_BEST_C = $1F
ZP_BEST_L = $20
ZP_BEST_H = $21
ZP_SEC_L  = $22
ZP_SEC_H  = $23
ZP_TMP0   = $24
ZP_TMP1   = $25
ZP_W_OK   = $26

FEAT_BUF  = $0300       ; 8 bytes (64-bit feature mask, little-endian)
SCORE_LO  = $0310       ; 5 bytes
SCORE_HI  = $0318       ; 5 bytes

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

.ifdef USE_MMC5
    ; Initialize MMC5 (EWROM): Mode 1 (two 16 KiB PRG banks), PRG-RAM unlocked.
    lda #$01
    sta $5100
    lda #$02
    sta $5102
    lda #$01
    sta $5103
    lda #$00
    sta $5113
    lda #$80
    sta $5115
    lda #$FF
    sta $5117
.else
    ; Initialize MMC1 (SXROM): PRG bank 0 at $8000, PRG-RAM enabled at $6000.
    lda #$80
    sta $8000
    lda #$0E
    jsr mmc1_ctrl
    lda #$00
    jsr mmc1_chr0
    lda #$00
    jsr mmc1_prg
.endif

    ; 1. Verify CRC-16 over the 330-byte weight+bias table (intent_weights..+329).
    jsr intent_verify_weights
    sta ZP_W_OK

    ; 2. Evaluate every case in intent_case_lo/hi and write 20-byte receipts.
    lda #$00
    sta ZP_OUT
    lda #$60
    sta ZP_OUT+1
    lda #0
    sta ZP_CASE
@case_loop:
    ldx ZP_CASE
    cpx #INTENT_CASE_COUNT
    bcc :+
    jmp @all_done
:
    lda intent_case_lo,x
    sta ZP_STR
    lda intent_case_hi,x
    sta ZP_STR+1

    jsr intent_extract_features
    jsr intent_score_classes
    jsr intent_select_class

    ; If weight CRC failed, refuse dispatch (pred = 0, status = $EE).
    lda ZP_W_OK
    cmp #$01
    beq @write_rec
    lda #0
    sta ZP_BEST_C

@write_rec:
    ; +0..+7: 8-byte feature mask
    ldy #0
@wr_f:
    lda FEAT_BUF,y
    sta (ZP_OUT),y
    iny
    cpy #8
    bne @wr_f

    ; +8..+17: 5 little-endian i16 scores
    ldx #0
    ldy #8
@wr_s:
    lda SCORE_LO,x
    sta (ZP_OUT),y
    iny
    lda SCORE_HI,x
    sta (ZP_OUT),y
    iny
    inx
    cpx #5
    bne @wr_s

    ; +18: predicted class (0..4), +19: weight status ($01 ok, $EE tampered)
    lda ZP_BEST_C
    sta (ZP_OUT),y
    iny
    lda ZP_W_OK
    sta (ZP_OUT),y

    ; Advance ZP_OUT += 20
    lda ZP_OUT
    clc
    adc #20
    sta ZP_OUT
    bcc :+
    inc ZP_OUT+1
:
    inc ZP_CASE
    jmp @case_loop

@all_done:
    lda #'T'
    sta $6100
    lda #'I'
    sta $6101
    lda #'0'
    sta $6102
    lda #'1'
    sta $6103
    lda #INTENT_CASE_COUNT
    sta $6104

    ; Enable NMI cleanly for frame pacing.
    bit PPUSTATUS
@vw: bit PPUSTATUS
    bpl @vw
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$80
    sta PPUCTRL

@idle:
    jmp @idle

nmi_handler:
    pha
    bit PPUSTATUS
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$80
    sta PPUCTRL
    pla
    rti

irq_handler:
    rti

; -----------------------------------------------------------------------------
; Verify CRC-16-CCITT (init $FFFF, poly $1021) over 330 bytes at intent_weights.
; Returns A = $01 if exact match, $EE if tampered.
; -----------------------------------------------------------------------------
intent_verify_weights:
    lda #$FF
    sta ZP_CRC_LO
    sta ZP_CRC_HI
    lda #<intent_weights
    sta ZP_WPTR
    lda #>intent_weights
    sta ZP_WPTR+1

    ; First 256 bytes
    ldy #0
@c1:
    lda (ZP_WPTR),y
    jsr crc16_byte
    iny
    bne @c1
    inc ZP_WPTR+1

    ; Remaining 74 bytes (256 + 74 = 330)
    ldy #0
@c2:
    lda (ZP_WPTR),y
    jsr crc16_byte
    iny
    cpy #74
    bne @c2

    lda ZP_CRC_LO
    cmp #INTENT_CRC_LO
    bne @bad
    lda ZP_CRC_HI
    cmp #INTENT_CRC_HI
    bne @bad
    lda #$01
    rts
@bad:
    lda #$EE
    rts

crc16_byte:
    eor ZP_CRC_HI
    sta ZP_CRC_HI
    ldx #8
@bit:
    asl ZP_CRC_LO
    rol ZP_CRC_HI
    bcc @nx
    lda ZP_CRC_HI
    eor #$10
    sta ZP_CRC_HI
    lda ZP_CRC_LO
    eor #$21
    sta ZP_CRC_LO
@nx:
    dex
    bne @bit
    rts

; -----------------------------------------------------------------------------
; Extract 64-bit feature mask into FEAT_BUF[0..7] from (ZP_STR).
; Hash: h = rotl8(h, 1) ^ byte, seed $5A, bit = h & $3F.
; -----------------------------------------------------------------------------
intent_extract_features:
    lda #0
    ldx #7
@clr:
    sta FEAT_BUF,x
    dex
    bpl @clr

    ; Pass 1: character bigrams (bytes[i], bytes[i+1])
    ldy #0
    lda (ZP_STR),y
    beq @done_bg
@bg_lp:
    sta ZP_TMP0                     ; bytes[i]
    iny
    lda (ZP_STR),y
    beq @done_bg
    sta ZP_TMP1                     ; bytes[i+1]
    lda #$5A
    asl a
    adc #0
    eor ZP_TMP0
    asl a
    adc #0
    eor ZP_TMP1
    jsr set_feat_bit
    lda ZP_TMP1
    jmp @bg_lp
@done_bg:

    ; Pass 2: whitespace-delimited words
    ldy #0
    lda #0
    sta ZP_INWORD
    lda #$5A
    sta ZP_H
@wd_lp:
    lda (ZP_STR),y
    beq @wd_end
    cmp #' '
    beq @wd_sp
    sta ZP_TMP0
    lda ZP_H
    asl a
    adc #0
    eor ZP_TMP0
    sta ZP_H
    lda #1
    sta ZP_INWORD
    iny
    bne @wd_lp
@wd_sp:
    lda ZP_INWORD
    beq @wd_nx
    lda ZP_H
    jsr set_feat_bit
    lda #0
    sta ZP_INWORD
    lda #$5A
    sta ZP_H
@wd_nx:
    iny
    bne @wd_lp
@wd_end:
    lda ZP_INWORD
    beq @ret
    lda ZP_H
    jsr set_feat_bit
@ret:
    rts

set_feat_bit:
    and #$3F
    tax
    lsr a
    lsr a
    lsr a                           ; byte index = bit >> 3 (0..7)
    sta ZP_TMP0
    txa
    and #$07
    tax
    lda bit_mask_tbl,x
    ldx ZP_TMP0
    ora FEAT_BUF,x
    sta FEAT_BUF,x
    rts

bit_mask_tbl:
    .byte $01, $02, $04, $08, $10, $20, $40, $80

; -----------------------------------------------------------------------------
; Signed 16-bit dot product for all 5 classes: SCORE[c] = bias[c] + sum(W[c,f])
; -----------------------------------------------------------------------------
intent_score_classes:
    lda #<intent_weights
    sta ZP_WPTR
    lda #>intent_weights
    sta ZP_WPTR+1
    lda #0
    sta ZP_CLS
@cls_lp:
    ldx ZP_CLS
    txa
    asl a                           ; bias offset = cls * 2
    tay
    lda intent_bias,y
    sta ZP_ACC_LO
    lda intent_bias+1,y
    sta ZP_ACC_HI

    ldy #0                          ; feature index 0..63
@f_lp:
    tya
    lsr a
    lsr a
    lsr a
    tax
    lda FEAT_BUF,x
    sta ZP_TMP0
    tya
    and #$07
    tax
    lda bit_mask_tbl,x
    and ZP_TMP0
    beq @f_nx

    ; Active feature: sign-extend W[cls][y] to 16-bit and add to ACC.
    lda (ZP_WPTR),y
    ldx #$00
    cmp #$80
    bcc @pos
    ldx #$FF
@pos:
    clc
    adc ZP_ACC_LO
    sta ZP_ACC_LO
    txa
    adc ZP_ACC_HI
    sta ZP_ACC_HI
@f_nx:
    iny
    cpy #64
    bne @f_lp

    ldx ZP_CLS
    lda ZP_ACC_LO
    sta SCORE_LO,x
    lda ZP_ACC_HI
    sta SCORE_HI,x

    ; Advance ZP_WPTR += 64
    lda ZP_WPTR
    clc
    adc #64
    sta ZP_WPTR
    bcc :+
    inc ZP_WPTR+1
:
    inc ZP_CLS
    lda ZP_CLS
    cmp #5
    bne @cls_lp
    rts

; -----------------------------------------------------------------------------
; Signed 16-bit margin-thresholded argmax -> ZP_BEST_C (0..4).
; -----------------------------------------------------------------------------
intent_select_class:
    lda #0
    sta ZP_BEST_C
    lda SCORE_LO
    sta ZP_BEST_L
    lda SCORE_HI
    sta ZP_BEST_H
    lda #$00
    sta ZP_SEC_L
    lda #$80                        ; i16::MIN (-32768)
    sta ZP_SEC_H

    ldx #1
@lp:
    ; Compare SCORE[x] > BEST? (signed 16-bit: BEST - SCORE[x] < 0)
    lda ZP_BEST_L
    sec
    sbc SCORE_LO,x
    lda ZP_BEST_H
    sbc SCORE_HI,x
    bvc :+
    eor #$80
:
    bpl @chk_sec                    ; if BEST >= SCORE[x], check against SEC
    ; New best: old best becomes second
    lda ZP_BEST_L
    sta ZP_SEC_L
    lda ZP_BEST_H
    sta ZP_SEC_H
    lda SCORE_LO,x
    sta ZP_BEST_L
    lda SCORE_HI,x
    sta ZP_BEST_H
    stx ZP_BEST_C
    jmp @nx
@chk_sec:
    ; Compare SCORE[x] > SEC? (signed 16-bit: SEC - SCORE[x] < 0)
    lda ZP_SEC_L
    sec
    sbc SCORE_LO,x
    lda ZP_SEC_H
    sbc SCORE_HI,x
    bvc :+
    eor #$80
:
    bpl @nx
    lda SCORE_LO,x
    sta ZP_SEC_L
    lda SCORE_HI,x
    sta ZP_SEC_H
@nx:
    inx
    cpx #5
    bne @lp

    ; If BEST_C != 0 and (BEST - SEC) < INTENT_MARGIN, abstain to 0 (NO_CALL).
    lda ZP_BEST_C
    beq @done
    lda ZP_BEST_L
    sec
    sbc ZP_SEC_L
    sta ZP_TMP0
    lda ZP_BEST_H
    sbc ZP_SEC_H
    sta ZP_TMP1
    ; Compare diff (ZP_TMP1:ZP_TMP0) < INTENT_MARGIN (signed)
    lda ZP_TMP0
    sec
    sbc #INTENT_MARGIN
    lda ZP_TMP1
    sbc #0
    bvc :+
    eor #$80
:
    bpl @done
    lda #0
    sta ZP_BEST_C
@done:
    rts

.ifndef USE_MMC5
mmc1_ctrl:
    ldx #5
@lp: sta $8000
    lsr a
    dex
    bne @lp
    rts
mmc1_chr0:
    ldx #5
@lp: sta $A000
    lsr a
    dex
    bne @lp
    rts
mmc1_prg:
    ldx #5
@lp: sta $E000
    lsr a
    dex
    bne @lp
    rts
.endif
