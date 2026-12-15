; =============================================================================
; Low Water Village: On-Cartridge LW_CARD_V1 State Card Formatter (BANK22, #128)
; =============================================================================
; Entry at $8000 (mapped via mapper_set_prg_bank #22 from lw_main on DOWN).
; Reads canonical 6502 world flags ZP_LW_DECISION ($B1) and ZP_LW_SPOKE ($BD),
; writes two NUL-terminated lines into RAM $0340 (row 13) and $0360 (row 15).
; =============================================================================

LW_C_DEC  = $B1
LW_C_SPK  = $BD
LW_C_L1   = $0340
LW_C_L2   = $0360

lw_build_card_v1:
    ldy #0                      ; write cursor in LW_C_L1
    ldx #0
@hdr:
    lda lw_c_hdr,x
    beq @gate
    sta LW_C_L1,y
    iny
    inx
    bne @hdr
@gate:
    lda LW_C_DEC
    asl a
    clc
    adc LW_C_DEC
    asl a                       ; * 6
    tax
    lda #6
    jsr lw_cp_l1
    ldx #0
@lmp_lbl:
    lda lw_c_lmp,x
    beq @lmp_val
    sta LW_C_L1,y
    iny
    inx
    bne @lmp_lbl
@lmp_val:
    lda LW_C_SPK
    rol a
    rol a
    rol a
    and #3
    cmp #3
    bne :+
    lda #2
:
    asl a
    asl a                       ; * 4
    tax
    lda #4
    jsr lw_cp_w_l1
    lda #0
    sta LW_C_L1,y

    ; Line 2: "WIT:<NONE|DOCK|BEDS|BOTH>  6502 FLAGS ONLY"
    ldy #0
    ldx #0
@w_lbl:
    lda lw_c_wit,x
    beq @w_val
    sta LW_C_L2,y
    iny
    inx
    bne @w_lbl
@w_val:
    lda LW_C_SPK
    and #3
    asl a
    asl a
    tax
    lda #4
    jsr lw_cp_w_l2
    ldx #0
@own:
    lda lw_c_own,x
    sta LW_C_L2,y
    beq @ret
    iny
    inx
    bne @own
@ret:
    rts

lw_cp_l1:
    sta $BB
@lp:
    lda lw_c_gates,x
    sta LW_C_L1,y
    inx
    iny
    dec $BB
    bne @lp
    rts

lw_cp_w_l1:
    sta $BB
@lp:
    lda lw_c_words,x
    sta LW_C_L1,y
    inx
    iny
    dec $BB
    bne @lp
    rts

lw_cp_w_l2:
    sta $BB
@lp:
    lda lw_c_words,x
    sta LW_C_L2,y
    inx
    iny
    dec $BB
    bne @lp
    rts

lw_c_hdr:   .byte "CARD V1 ",0
lw_c_lmp:   .byte " LAMP:",0
lw_c_wit:   .byte "WIT:",0
lw_c_own:   .byte "  6502 FLAGS ONLY",0
lw_c_gates: .byte "JAMMEDFERRY BEDS  "
lw_c_words: .byte "NONEDOCKBEDSBOTH"
