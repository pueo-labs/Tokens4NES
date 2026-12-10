; Choose the bounded token and retain its action index for validated delivery.
nb_select_action:
    lda #0
    sta NB_SELECTED
    ; Compare the three signed Q9 scores from the guide classifier. Ties
    ; favor abstention, then TIME. Signed order is preserved by high XOR $80.
    lda PRG_LOGITS+NB_ABSTAIN_ID*2
    sta NB_SCORE_LO
    lda PRG_LOGITS+NB_ABSTAIN_ID*2+1
    eor #$80
    sta NB_SCORE_HI
    ldx #1
@score:
    lda nb_row_lo-1,x
    sta ZP_XPTR
    lda nb_row_hi-1,x
    sta ZP_XPTR+1
    ldy #1
    lda (ZP_XPTR),y
    eor #$80
    cmp NB_SCORE_HI
    bcc @next
    bne @better
    dey
    lda (ZP_XPTR),y
    cmp NB_SCORE_LO
    beq @next
    bcc @next
@better:
    ldy #1
    lda (ZP_XPTR),y
    eor #$80
    sta NB_SCORE_HI
    dey
    lda (ZP_XPTR),y
    sta NB_SCORE_LO
    stx NB_SELECTED
@next:
    inx
    cpx #3
    bcc @score
    ldx NB_SELECTED
    lda nb_id_lo,x
    sta ZP_BEST_ID_L
    lda nb_id_hi,x
    sta ZP_BEST_ID_H
    rts
nb_id_lo: .byte <NB_ABSTAIN_ID, <NB_TIME_ID, <NB_PERSON_ID
nb_id_hi: .byte >NB_ABSTAIN_ID, >NB_TIME_ID, >NB_PERSON_ID
nb_row_lo: .byte <(PRG_LOGITS+NB_TIME_ID*2), <(PRG_LOGITS+NB_PERSON_ID*2)
nb_row_hi: .byte >(PRG_LOGITS+NB_TIME_ID*2), >(PRG_LOGITS+NB_PERSON_ID*2)
