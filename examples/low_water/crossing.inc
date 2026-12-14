; A short night run. Only the finished delivery reaches the LW01 record.
; 1,2 offer / 3..5 garden / 6..8 dock. Down leaves at any point.
lw_cross_input:
    lda ZP_LW_ARM
    beq :+
    lda #0
    sta ZP_LW_ARM
:
    txa
    cmp #4
    beq @leave
    ldy LW_RUN
    bne @active
    lda ZP_LW_DECISION
    beq @ignored
    sta LW_RUN
    jmp @show
@ignored:
    jmp lw_main
@active:
    cpy #3
    bcs @hazard
    cmp #$80
    beq @lend
    cmp #$40
    bne @ignored
    lda lw_lamp_flags-1,y
    sta LW_CARGO
    lda lw_first-1,y
    bne @set
@lend:
    lda lw_lamp_flags-1,y
    eor #$80
    sta LW_CARGO
    lda lw_first-1,y
    clc
    adc #1
@set:
    sta LW_RUN
    jmp @show
@hazard:
    cmp lw_answers-3,y
    beq @pass
    lda #1
    sta LW_MISS
    jsr lw_sfx_step
    jmp @paint
@pass:
    cpy #5
    beq @deliver
    cpy #8
    beq @deliver
    inc LW_RUN
    jmp @show
@deliver:
    lda ZP_LW_SPOKE
    and #3
    ora #4
    ora LW_CARGO
    sta ZP_LW_SPOKE
    lda ZP_LW_DECISION
    and #1
    sta ZP_LW_LOC
    jsr lw_sram_save
    lda #16
    sta LW_CHIME
@leave:
    lda #0
    sta LW_RUN
@show:
    lda #0
    sta LW_MISS
    jsr lw_sfx_talk
@paint:
    lda ZP_LW_DIRTY
    ora #$3D
    sta ZP_LW_DIRTY
    jmp lw_main

lw_first: .byte 3,6
lw_answers: .byte $40,$80,1, $80,1,$40

; Return carry set with the two story lines selected. Completed histories
; share the inn's gate/lamp index, 3..6. Witness bits remain independent.
lw_cross_story:
    ldx LW_RUN
    bne @line
    lda ZP_LW_SPOKE
    and #4
    bne :+
    clc
    rts
:
    jsr lw_history_index
    txa
    clc
    adc #6
    tax
@line:
    lda lw_cross_lo-1,x
    sta ZP_LW_PTR
    lda lw_cross_hi-1,x
    sta ZP_LW_PTR+1
    sec
    rts

.macro water_line text
    .assert .strlen(text) <= 28, error, "Low Water line exceeds 28 tiles"
    .byte text
    .repeat 28-.strlen(text)
        .byte $20
    .endrepeat
    .byte 0
.endmacro
lw_cross_lo:
    .repeat 12,i
    .byte <(lw_lines+58*i)
    .endrepeat
lw_cross_hi:
    .repeat 12,i
    .byte >(lw_lines+58*i)
    .endrepeat
lw_lines:
    water_line "SALT RISES. SAVE A SEED JAR."
    water_line "LEND NELL THE FERRY LAMP?"
    water_line "NO BOAT. FETCH THE CHILDREN."
    water_line "LEND KIT THE GARDEN LAMP?"
    water_line "1/3  A SKIFF DRIFTS AWAY."
    water_line "KIT: TIE IT TO THE POST!"
    water_line "2/3  A WAVE HITS THE GATE."
    water_line "IVO: HOLD THE BOARDS STILL!"
    water_line "3/3  NELL REACHES FROM SHORE"
    water_line "PASS HER THE LAST DRY JAR."
    water_line "1/3  THE PLANK IS BUCKLING."
    water_line "NELL: HOLD IT WHILE I CROSS!"
    water_line "2/3  KIT CANNOT REACH US."
    water_line "IVO: PASS HIM THE ROPE!"
    water_line "3/3  SMALL FEET ON THE LINE."
    water_line "TIE THE ROPE TO THE PIER."
    water_line "KIT: A LIGHT FOR EVERY TRIP."
    water_line "NELL: HALF A JAR BY DAWN."
    water_line "KIT: I COUNT SIX WET SOCKS."
    water_line "NELL: I SOWED HALF A ROW."
    water_line "NELL: A DRY JAR BY LAMPLIGHT"
    water_line "KIT: I ROWED HOME BY EAR."
    water_line "NELL: EVERY ROW IS PLANTED."
    water_line "KIT: WE WALKED UNTIL DAWN."
lw_offer: water_line "IVO: LIGHT SKIPS ONE STEP."
lw_retry: water_line "IVO: EASY. TRY THAT AGAIN."
lw_team:  water_line "IVO: STEADY. READ THE WATER."
lw_cost:  water_line "A:LEND  B:KEEP AND GO SLOW"
lw_tools: water_line "A:BRACE RIGHT:RELAY B:ANCHOR"
lw_exit:  water_line "DOWN:RETURN WITHOUT SAVING"
lw_home:  water_line "L/R:WALK B:LAMP UP:NIGHT RUN"
lw_jar:   water_line "IVO: KEEP THAT SEED DRY."
lw_socks: water_line "IVO: THREE KIDS HOME SAFE."
.delmacro water_line
lw_notes: .byte $A9,$A9,$A9,$7D,$BE,$52,$E1
