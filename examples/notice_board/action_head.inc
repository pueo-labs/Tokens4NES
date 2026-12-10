model_try_select_action:
    lda ZP_NB_LIVE
    cmp #2
    beq :+
    clc
    rts
:
    jsr nb_select_action
    sec
    rts

; Three scored rows; a duplicated abstain row keeps the packed stride even.
model_try_action_head:
    lda ZP_NB_LIVE
    cmp #2
    beq :+
    clc
    rts
:
    lda #<nb_candidate_weights
    sta ZP_WPTR
    lda #>nb_candidate_weights
    sta ZP_WPTR+1
    lda #<nb_candidate_scales
    sta ZP_MPTR
    lda #>nb_candidate_scales
    sta ZP_MPTR+1
    lda #<RAM_XQ
    sta ZP_XPTR
    lda #>RAM_XQ
    sta ZP_XPTR+1
    lda #<PRG_HB
    sta ZP_YPTR
    lda #>PRG_HB
    sta ZP_YPTR+1
    lda #64
    sta ZP_NIN
    lda #4
    sta ZP_NOUT
    lda #9
    sta ZP_OUTQ
    jsr run_matvec_single
    ldx #0
@mask:
    lda #0
    sta PRG_LOGITS,x
    sta PRG_LOGITS+256,x
    sta PRG_LOGITS+512,x
    sta PRG_LOGITS+768,x
    inx
    lda #$80
    sta PRG_LOGITS,x
    sta PRG_LOGITS+256,x
    sta PRG_LOGITS+512,x
    sta PRG_LOGITS+768,x
    inx
    bne @mask
    lda PRG_HB+0
    sta PRG_LOGITS+NB_ABSTAIN_ID*2+0
    lda PRG_HB+1
    sta PRG_LOGITS+NB_ABSTAIN_ID*2+1
    lda PRG_HB+2
    sta PRG_LOGITS+NB_TIME_ID*2+0
    lda PRG_HB+3
    sta PRG_LOGITS+NB_TIME_ID*2+1
    lda PRG_HB+4
    sta PRG_LOGITS+NB_PERSON_ID*2+0
    lda PRG_HB+5
    sta PRG_LOGITS+NB_PERSON_ID*2+1
    sec
    rts
nb_candidate_weights:
    .repeat 32, col
        .incbin "tables/bank_00.bin", col*512+NB_ABSTAIN_ID, 1
        .incbin "tables/bank_00.bin", col*512+NB_TIME_ID, 1
        .incbin "tables/bank_00.bin", col*512+NB_PERSON_ID, 1
        .incbin "tables/bank_00.bin", col*512+NB_ABSTAIN_ID, 1
    .endrepeat
    .repeat 32, col
        .incbin "tables/bank_01.bin", col*512+NB_ABSTAIN_ID, 1
        .incbin "tables/bank_01.bin", col*512+NB_TIME_ID, 1
        .incbin "tables/bank_01.bin", col*512+NB_PERSON_ID, 1
        .incbin "tables/bank_01.bin", col*512+NB_ABSTAIN_ID, 1
    .endrepeat
nb_candidate_scales:
    .repeat 2, plane
        .incbin "tables/bank_02.bin", plane*512+NB_ABSTAIN_ID, 1
        .incbin "tables/bank_02.bin", plane*512+NB_TIME_ID, 1
        .incbin "tables/bank_02.bin", plane*512+NB_PERSON_ID, 1
        .incbin "tables/bank_02.bin", plane*512+NB_ABSTAIN_ID, 1
    .endrepeat
