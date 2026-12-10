; Four exact rows of the stock tied embedding. Fixed-bank packing removes a
; 512-row head and switchable bank reads from each of the two draft decisions.
model_try_action_head:
    lda SS_ACTIVE
    bne :+
    clc
    rts
:
    lda #<ss_weights
    sta ZP_WPTR
    lda #>ss_weights
    sta ZP_WPTR+1
    lda #<ss_scales
    sta ZP_MPTR
    lda #>ss_scales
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
    sec
    rts

model_try_select_action:
    lda SS_ACTIVE
    bne :+
    clc
    rts
:
    ; Strict signed comparison. Equal scores retain the earlier operation.
    lda #0
    sta SS_CHOICE
    ldx #2
@score:
    ldy SS_CHOICE
    lda PRG_HB+1,y
    eor #$80
    sta SS_BEST_HI
    lda PRG_HB+1,x
    eor #$80
    cmp SS_BEST_HI
    bcc @next
    bne @better
    lda PRG_HB,x
    cmp PRG_HB,y
    bcc @next
    beq @next
@better:
    stx SS_CHOICE
@next:
    inx
    inx
    cpx #8
    bne @score
    ldx SS_CHOICE
    lda ss_actions,x
    sta ZP_BEST_ID_L
    lda ss_actions+1,x
    sta ZP_BEST_ID_H
    sec
    rts

ss_actions: .word 426,350,353,269    ; stop, rise, hold, pickup
ss_weights:
    .repeat 32, col
        .incbin "tables/bank_00.bin", col*512+426, 1
        .incbin "tables/bank_00.bin", col*512+350, 1
        .incbin "tables/bank_00.bin", col*512+353, 1
        .incbin "tables/bank_00.bin", col*512+269, 1
    .endrepeat
    .repeat 32, col
        .incbin "tables/bank_01.bin", col*512+426, 1
        .incbin "tables/bank_01.bin", col*512+350, 1
        .incbin "tables/bank_01.bin", col*512+353, 1
        .incbin "tables/bank_01.bin", col*512+269, 1
    .endrepeat
ss_scales:
    .repeat 2, col
        .incbin "tables/bank_02.bin", col*512+426, 1
        .incbin "tables/bank_02.bin", col*512+350, 1
        .incbin "tables/bank_02.bin", col*512+353, 1
        .incbin "tables/bank_02.bin", col*512+269, 1
    .endrepeat
