; =============================================================================
; The Bell Below: On-Cartridge 198-Byte Int8 Two-Fact Question Classifier (#140)
; =============================================================================
; 3 classes x 64 rotl8-XOR features (i8) + 3 i16 biases = 198 bytes, CRC-16
; verified. Classifies bb_cmd+4..NUL (text after "ASK "):
;   0 = OTHER / abstain (margin < BB_Q_MARGIN)
;   1 = SEAL_ROPE     (novel phrasing combining wax/seal + bell/rope/knot)
;   2 = REGISTER_BELL (novel phrasing combining scraped/erased name + register/bell)
; Deterministic 6502 code in bell.inc enforces fact-withholding BEFORE accepting
; class 1 (requires bb_clues bit 1) or class 2 (requires bb_clues bit 0).
; =============================================================================

qi_str     = $22        ; 2B pointer
qi_wptr    = $24        ; 2B pointer
qi_crc_lo  = $26
qi_crc_hi  = $27
qi_h       = $28
qi_inw     = $29
qi_c       = $2A
qi_acc_lo  = $2B
qi_acc_hi  = $2C
qi_best_l  = $2D
qi_best_h  = $2E
qi_sec_l   = $2F
qi_sec_h   = $30
qi_t0      = $31
qi_t1      = $32

qi_feat    = $0340      ; 8 bytes (64-bit feature mask)
qi_sc_lo   = $0348      ; 3 bytes
qi_sc_hi   = $034B      ; 3 bytes

bb_q_classify:
    lda #<(bb_cmd+4)
    sta qi_str
    lda #>(bb_cmd+4)
    sta qi_str+1

    jsr qi_verify_crc
    sta bb_q_ok
    cmp #$01
    beq @ok
    lda #0
    sta bb_q_cls
    rts
@ok:
    jsr qi_extract
    jsr qi_score
    jsr qi_select
    rts

qi_verify_crc:
    lda #$FF
    sta qi_crc_lo
    sta qi_crc_hi
    lda #<bb_q_weights
    sta qi_wptr
    lda #>bb_q_weights
    sta qi_wptr+1
    ldy #0
@lp:
    lda (qi_wptr),y
    eor qi_crc_hi
    sta qi_crc_hi
    ldx #8
@bit:
    asl qi_crc_lo
    rol qi_crc_hi
    bcc @nx
    lda qi_crc_hi
    eor #$10
    sta qi_crc_hi
    lda qi_crc_lo
    eor #$21
    sta qi_crc_lo
@nx:
    dex
    bne @bit
    iny
    cpy #198
    bne @lp
    lda qi_crc_lo
    cmp #BB_Q_CRC_LO
    bne @bad
    lda qi_crc_hi
    cmp #BB_Q_CRC_HI
    bne @bad
    lda #$01
    rts
@bad:
    lda #$EE
    rts

qi_extract:
    lda #0
    ldx #7
@clr:
    sta qi_feat,x
    dex
    bpl @clr
    ldy #0
    lda (qi_str),y
    beq @done_bg
@bg:
    sta qi_t0
    iny
    lda (qi_str),y
    beq @done_bg
    sta qi_t1
    lda #$5A
    asl a
    adc #0
    eor qi_t0
    asl a
    adc #0
    eor qi_t1
    jsr qi_set_bit
    lda qi_t1
    jmp @bg
@done_bg:
    ldy #0
    lda #0
    sta qi_inw
    lda #$5A
    sta qi_h
@wd:
    lda (qi_str),y
    beq @wd_end
    cmp #' '
    beq @wd_sp
    sta qi_t0
    lda qi_h
    asl a
    adc #0
    eor qi_t0
    sta qi_h
    lda #1
    sta qi_inw
    iny
    bne @wd
@wd_sp:
    lda qi_inw
    beq @wd_nx
    lda qi_h
    jsr qi_set_bit
    lda #0
    sta qi_inw
    lda #$5A
    sta qi_h
@wd_nx:
    iny
    bne @wd
@wd_end:
    lda qi_inw
    beq @ret
    lda qi_h
    jsr qi_set_bit
@ret:
    rts

qi_set_bit:
    and #$3F
    tax
    lsr a
    lsr a
    lsr a
    sta qi_t0
    txa
    and #$07
    tax
    lda qi_masks,x
    ldx qi_t0
    ora qi_feat,x
    sta qi_feat,x
    rts

qi_masks:
    .byte $01,$02,$04,$08,$10,$20,$40,$80

qi_score:
    lda #<bb_q_weights
    sta qi_wptr
    lda #>bb_q_weights
    sta qi_wptr+1
    lda #0
    sta qi_c
@clp:
    ldx qi_c
    txa
    asl a
    tay
    lda bb_q_bias,y
    sta qi_acc_lo
    lda bb_q_bias+1,y
    sta qi_acc_hi
    ldy #0
@flp:
    tya
    lsr a
    lsr a
    lsr a
    tax
    lda qi_feat,x
    sta qi_t0
    tya
    and #$07
    tax
    lda qi_masks,x
    and qi_t0
    beq @fnx
    lda (qi_wptr),y
    ldx #$00
    cmp #$80
    bcc @pos
    ldx #$FF
@pos:
    clc
    adc qi_acc_lo
    sta qi_acc_lo
    txa
    adc qi_acc_hi
    sta qi_acc_hi
@fnx:
    iny
    cpy #64
    bne @flp
    ldx qi_c
    lda qi_acc_lo
    sta qi_sc_lo,x
    lda qi_acc_hi
    sta qi_sc_hi,x
    lda qi_wptr
    clc
    adc #64
    sta qi_wptr
    bcc :+
    inc qi_wptr+1
:
    inc qi_c
    lda qi_c
    cmp #3
    bne @clp
    rts

qi_select:
    lda #0
    sta bb_q_cls
    lda qi_sc_lo
    sta qi_best_l
    lda qi_sc_hi
    sta qi_best_h
    lda #$00
    sta qi_sec_l
    lda #$80
    sta qi_sec_h
    ldx #1
@lp:
    lda qi_best_l
    sec
    sbc qi_sc_lo,x
    lda qi_best_h
    sbc qi_sc_hi,x
    bvc :+
    eor #$80
:
    bpl @chk_sec
    lda qi_best_l
    sta qi_sec_l
    lda qi_best_h
    sta qi_sec_h
    lda qi_sc_lo,x
    sta qi_best_l
    lda qi_sc_hi,x
    sta qi_best_h
    stx bb_q_cls
    jmp @nx
@chk_sec:
    lda qi_sec_l
    sec
    sbc qi_sc_lo,x
    lda qi_sec_h
    sbc qi_sc_hi,x
    bvc :+
    eor #$80
:
    bpl @nx
    lda qi_sc_lo,x
    sta qi_sec_l
    lda qi_sc_hi,x
    sta qi_sec_h
@nx:
    inx
    cpx #3
    bne @lp
    lda bb_q_cls
    beq @done
    lda qi_best_l
    sec
    sbc qi_sec_l
    sta qi_t0
    lda qi_best_h
    sbc qi_sec_h
    sta qi_t1
    lda qi_t0
    sec
    sbc #BB_Q_MARGIN
    lda qi_t1
    sbc #0
    bvc :+
    eor #$80
:
    bpl @done
    lda #0
    sta bb_q_cls
@done:
    rts

.include "tables/bell_q_weights.inc"
