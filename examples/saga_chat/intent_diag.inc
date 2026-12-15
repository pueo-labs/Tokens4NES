; =============================================================================
; On-Cartridge Int8 Tool-Intent Classifier Diagnostic for Saga Chat (#138)
; =============================================================================
; Runs the 330-byte quantized int8 linear classifier (CRC-16 verified, rotl8-XOR
; 64-bit feature mask, signed 16-bit dot product, margin-thresholded argmax) on
; draft+5..draft+len when the user sends "DIAG <text>".
; =============================================================================

di_str     = $2E
di_wptr    = $30
di_crc_lo  = $32
di_crc_hi  = $33
di_h       = $34
di_inword  = $35
di_cls     = $36
di_acc_lo  = $37
di_acc_hi  = $38
di_best_l  = $39
di_best_h  = $3A
di_sec_l   = $3B
di_sec_h   = $3C
di_tmp0    = $3D
di_tmp1    = $3E

di_feat     = $0460
di_score_lo = $0468
di_score_hi = $046D

saga_intent_classify:
    ; Null-terminate draft at draft[len] so feature extractor reads draft+5..0.
    ldx len
    lda #0
    sta draft,x
    lda #<(draft+5)
    sta di_str
    lda #>(draft+5)
    sta di_str+1

    jsr di_verify_weights
    sta diag_ok
    cmp #$01
    beq @run_cls
    lda #0
    sta diag_class
    rts
@run_cls:
    jsr di_extract_features
    jsr di_score_classes
    jsr di_select_class
    rts

di_verify_weights:
    lda #$FF
    sta di_crc_lo
    sta di_crc_hi
    lda #<intent_weights
    sta di_wptr
    lda #>intent_weights
    sta di_wptr+1
    ldy #0
@c1:
    lda (di_wptr),y
    jsr di_crc16_byte
    iny
    bne @c1
    inc di_wptr+1
    ldy #0
@c2:
    lda (di_wptr),y
    jsr di_crc16_byte
    iny
    cpy #74
    bne @c2
    lda di_crc_lo
    cmp #INTENT_CRC_LO
    bne @bad
    lda di_crc_hi
    cmp #INTENT_CRC_HI
    bne @bad
    lda #$01
    rts
@bad:
    lda #$EE
    rts

di_crc16_byte:
    eor di_crc_hi
    sta di_crc_hi
    ldx #8
@bit:
    asl di_crc_lo
    rol di_crc_hi
    bcc @nx
    lda di_crc_hi
    eor #$10
    sta di_crc_hi
    lda di_crc_lo
    eor #$21
    sta di_crc_lo
@nx:
    dex
    bne @bit
    rts

di_extract_features:
    lda #0
    ldx #7
@clr:
    sta di_feat,x
    dex
    bpl @clr
    ldy #0
    lda (di_str),y
    beq @done_bg
@bg_lp:
    sta di_tmp0
    iny
    lda (di_str),y
    beq @done_bg
    sta di_tmp1
    lda #$5A
    asl a
    adc #0
    eor di_tmp0
    asl a
    adc #0
    eor di_tmp1
    jsr di_set_bit
    lda di_tmp1
    jmp @bg_lp
@done_bg:
    ldy #0
    lda #0
    sta di_inword
    lda #$5A
    sta di_h
@wd_lp:
    lda (di_str),y
    beq @wd_end
    cmp #' '
    beq @wd_sp
    sta di_tmp0
    lda di_h
    asl a
    adc #0
    eor di_tmp0
    sta di_h
    lda #1
    sta di_inword
    iny
    bne @wd_lp
@wd_sp:
    lda di_inword
    beq @wd_nx
    lda di_h
    jsr di_set_bit
    lda #0
    sta di_inword
    lda #$5A
    sta di_h
@wd_nx:
    iny
    bne @wd_lp
@wd_end:
    lda di_inword
    beq @ret
    lda di_h
    jsr di_set_bit
@ret:
    rts

di_set_bit:
    and #$3F
    tax
    lsr a
    lsr a
    lsr a
    sta di_tmp0
    txa
    and #$07
    tax
    lda di_bit_mask,x
    ldx di_tmp0
    ora di_feat,x
    sta di_feat,x
    rts

di_bit_mask:
    .byte $01, $02, $04, $08, $10, $20, $40, $80

di_score_classes:
    lda #<intent_weights
    sta di_wptr
    lda #>intent_weights
    sta di_wptr+1
    lda #0
    sta di_cls
@cls_lp:
    ldx di_cls
    txa
    asl a
    tay
    lda intent_bias,y
    sta di_acc_lo
    lda intent_bias+1,y
    sta di_acc_hi
    ldy #0
@f_lp:
    tya
    lsr a
    lsr a
    lsr a
    tax
    lda di_feat,x
    sta di_tmp0
    tya
    and #$07
    tax
    lda di_bit_mask,x
    and di_tmp0
    beq @f_nx
    lda (di_wptr),y
    ldx #$00
    cmp #$80
    bcc @pos
    ldx #$FF
@pos:
    clc
    adc di_acc_lo
    sta di_acc_lo
    txa
    adc di_acc_hi
    sta di_acc_hi
@f_nx:
    iny
    cpy #64
    bne @f_lp
    ldx di_cls
    lda di_acc_lo
    sta di_score_lo,x
    lda di_acc_hi
    sta di_score_hi,x
    lda di_wptr
    clc
    adc #64
    sta di_wptr
    bcc :+
    inc di_wptr+1
:
    inc di_cls
    lda di_cls
    cmp #5
    bne @cls_lp
    rts

di_select_class:
    lda #0
    sta diag_class
    lda di_score_lo
    sta di_best_l
    lda di_score_hi
    sta di_best_h
    lda #$00
    sta di_sec_l
    lda #$80
    sta di_sec_h
    ldx #1
@lp:
    lda di_best_l
    sec
    sbc di_score_lo,x
    lda di_best_h
    sbc di_score_hi,x
    bvc :+
    eor #$80
:
    bpl @chk_sec
    lda di_best_l
    sta di_sec_l
    lda di_best_h
    sta di_sec_h
    lda di_score_lo,x
    sta di_best_l
    lda di_score_hi,x
    sta di_best_h
    stx diag_class
    jmp @nx
@chk_sec:
    lda di_sec_l
    sec
    sbc di_score_lo,x
    lda di_sec_h
    sbc di_score_hi,x
    bvc :+
    eor #$80
:
    bpl @nx
    lda di_score_lo,x
    sta di_sec_l
    lda di_score_hi,x
    sta di_sec_h
@nx:
    inx
    cpx #5
    bne @lp
    lda diag_class
    beq @done
    lda di_best_l
    sec
    sbc di_sec_l
    sta di_tmp0
    lda di_best_h
    sbc di_sec_h
    sta di_tmp1
    lda di_tmp0
    sec
    sbc #INTENT_MARGIN
    lda di_tmp1
    sbc #0
    bvc :+
    eor #$80
:
    bpl @done
    lda #0
    sta diag_class
@done:
    rts

.include "tables/intent_weights.inc"
