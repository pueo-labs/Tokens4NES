; The current performance can finish while a new take is being drafted.
; Only the NMI owns the transport. Main owns the unpublished two-operation draft.
ss_request_pad:
    lda PD_FINISHED
    beq @brief
    lda ZP_NMI_TMP1
    and #$0C
    beq @brief
    ldx SS_HOOK
    and #8
    beq @forward
    dex
    bpl @select
    ldx #2
    bne @select
@forward:
    inx
    cpx #3
    bcc @select
    ldx #0
@select:
    stx SS_HOOK
    jsr ss_apply_hook
    jsr pd_revoke
    lda #0
    sta SS_REQUEST
    sta SS_ARMED
    sta SS_MODEL_TAKE
    sta SS_COVER
    sta SS_RULE_BRIEF
    sta ZP_NMI_TMP1
    lda ZP_PD_DIRTY
    ora #$10
    sta ZP_PD_DIRTY
    rts
@brief:
    lda SS_ACTIVE
    beq :+
    lda ZP_NMI_TMP1
    and #$7F                        ; replay belongs to a completed performance
    sta ZP_NMI_TMP1
:
    lda ZP_NMI_TMP1
    and #$03
    beq @cancel
    ldx PD_PIN
    beq @editable
    lda #0
    sta ZP_NMI_TMP1
    rts
@editable:
    pha
    jsr pd_revoke
    pla
    and #1                          ; Left requests space, right requests lift.
    clc
    adc #1
    sta SS_REQUEST
    sta SS_RULE_BRIEF
    lda ZP_NMI_TMP0
    and #$40
    beq @model_request
    lda #0
    sta SS_REQUEST
    sta SS_COVER
    sta SS_ARMED
    ldx SS_MODEL_TAKE
    beq :+
    stx SS_REVERT
:
    sta SS_MODEL_TAKE
    lda #$80                        ; replay this rules brief if the floor stopped
    sta ZP_NMI_TMP1
    rts
@model_request:
    lda ZP_NMI_TMP0
    and #$20
    beq @quiet_draft
    lda #13                         ; 12 four-bar extensions, then expire
    bne @mode_set
@quiet_draft:
    lda #0
    sta SS_RULE_BRIEF
@mode_set:
    sta SS_COVER
    lda #0
    sta SS_ARMED
    lda ZP_NMI_TMP1
    and #$FC
    sta ZP_NMI_TMP1
    rts
@cancel:
    lda ZP_NMI_TMP1
    and #$40
    beq @out
    jsr pd_revoke
    lda #0
    sta SS_REQUEST
    sta SS_ARMED
    sta SS_COVER
    sta SS_RULE_BRIEF
    ldx SS_MODEL_TAKE
    beq :+
    stx SS_REVERT
:
    sta SS_MODEL_TAKE
    lda #$10
    ora ZP_PD_DIRTY
    sta ZP_PD_DIRTY
@out:
    rts

ss_service:
    lda ZP_PD_LIVE
    beq :+
    rts
:
    lda PD_EPOCH
    cmp SS_CONSUMED
    bne :+
    rts
:
    sta SS_REV
    sta SS_CONSUMED                  ; acknowledge idle cancel and pin revisions too
    lda SS_REQUEST
    beq @skip
    cmp #3
    bcs @skip
    sta SS_BRIEF
    lda SS_REV
    cmp PD_EPOCH
    beq :+
@skip:
    rts
:
    lda PD_PIN
    bne @clear
    lda ZP_SELFTEST
    cmp #1
    bne @clear
    ; NMI owns the intent, main owns the consumed revision.
    lda #1
    sta SS_ACTIVE
    lda #0
    sta SS_COUNT
    lda #1
    sta SS_PROMPT
    sta SS_PROMPT+3
    sta SS_PROMPT+5
    lda #0
    sta SS_PROMPT+1
    lda PD_MEL+2                    ; read the actual hook's first interval
    cmp PD_MEL
    bcc @low
    lda #<399                       ; "very" for a rising/open motif
    bne @motif
@low:
    lda #<376                       ; "little" for a falling motif
@motif:
    sta SS_PROMPT+2
    lda #<353                       ; "on" asks for continuity
    ldx SS_BRIEF
    cpx #1
    beq :+
    lda #<350                       ; "up" asks for a lift
:
    sta SS_PROMPT+4
    lda #<SS_PROMPT
    sta ZP_RT_PROMPT_PTR
    lda #>SS_PROMPT
    sta ZP_RT_PROMPT_PTR+1
    lda #3
    sta ZP_RT_PROMPT_LEN
    lda #2
    sta ZP_RT_MAX_GEN
    jsr rt_begin_job
    bcs @clear
    sta ZP_PD_REQ_ID
    lda #1
    sta ZP_PD_LIVE
    lda SS_REV
    cmp PD_EPOCH
    beq @dirty
    lda #1
    sta ZP_RT_CANCEL_REQ
    rts
@clear:
    lda #0
    sta SS_ACTIVE
@dirty:
    lda ZP_PD_DIRTY
    ora #$10
    sta ZP_PD_DIRTY
@idle:
    rts

; NMI alone admits and restarts the transport. Carry set reserves this frame
; for restoring the preset, with no simultaneous synth or PPU work.
ss_transport:
    lda PD_FINISHED
    beq @done
    lda SS_ARMED
    bne @check_draft
    lda SS_COVER
    beq :+
    lda #0
    sta SS_MODEL_TAKE
    beq @start_written
:
    lda ZP_NMI_TMP1
    and #$80
    beq @done
@start_written:
    lda #0
    sta PD_PIN
    jmp @start
@check_draft:
    lda SS_ARMED_REV
    cmp PD_EPOCH
    bne @discard
    lda PD_PIN
    bne @discard
    jsr ss_admit_take
@start:
    jsr ss_restart
    sec
    rts
@discard:
    lda #0
    sta SS_ARMED
@done:
    clc
    rts

ss_admit_take:
    lda SS_OPS
    sta SS_TAKE_OPS
    lda SS_OPS+1
    sta SS_TAKE_OPS+1
    lda #1
    sta SS_MODEL_TAKE
    lda #0
    sta SS_ARMED
    sta SS_COVER
    sta SS_RULE_BRIEF
    rts

; Called on the scheduled final downbeat. Carry set keeps this frame playing.
ss_extend_song:
    lda SS_COVER
    beq @stop
    lda SS_MODEL_TAKE
    beq :+
    sta SS_REVERT
    jsr ss_undo_return
    lda #0
    sta SS_MODEL_TAKE
:
    lda SS_ARMED
    beq @written
    lda SS_ARMED_REV
    cmp PD_EPOCH
    bne @expire
    lda PD_PIN
    bne @expire
    jsr ss_admit_take
    lda #9
    bne @bar
@written:
    dec SS_COVER
    beq @expire
    lda #13
@bar:
    sta PD_BARS
    sec
    rts
@expire:
    lda #0
    sta SS_REQUEST
    sta SS_ARMED
    sta SS_COVER
    sta SS_RULE_BRIEF
    jsr pd_revoke
@stop:
    clc
    rts

ss_capture_action:
    ldx SS_COUNT
    cpx #2
    bcs @done
    lda SS_CHOICE
    lsr a
    sta SS_OPS,x
    inc SS_COUNT
@done:
    rts

ss_finish_draft:
    lda #0
    sta SS_ACTIVE
    lda SS_REV
    cmp PD_EPOCH
    bne @done
    lda PD_PIN
    bne @done
    lda SS_COUNT
    cmp #2
    bne @done
    lda SS_REV
    sta SS_ARMED_REV
    lda #1
    sta SS_ARMED
@done:
    rts

; On the return downbeat, turn both operations into notes relative to the
; currently locked motif. Pickup changes onset as well as pitch. The entire
; change fits in one interrupt. No candidate writes an APU register.
ss_commit_return:
    lda SS_MODEL_TAKE
    beq @done
    lda PD_PIN
    bne @done
    ldx #3
@save:
    ldy ss_offbeats,x
    lda PD_ARP,y
    sta SS_SAVED_LANE,x
    dex
    bpl @save
    ldx #0
@next:
    lda ss_steps,x
    tay
    lda #$FF
    sta PD_ARP,y
    lda SS_TAKE_OPS,x
    beq @advance
    cmp #3
    bne @note
    dey
    dey
@note:
    lda PD_MEL+2
    clc
    adc SS_TAKE_OPS,x
    adc ss_degrees,x
    and #$0F
    sta PD_ARP,y
@advance:
    inx
    cpx #2
    bcc @next
    inc SS_ACCEPTED
@done:
    rts
ss_steps: .byte 11,15
ss_degrees: .byte 0,2

ss_undo_return:
    lda SS_REVERT
    beq @end
    lda #0
    sta SS_REVERT
    lda SS_ACCEPTED
    beq @end
    ldx #3
@restore:
    ldy ss_offbeats,x
    lda SS_SAVED_LANE,x
    sta PD_ARP,y
    dex
    bpl @restore
    lda #0
    sta SS_ACCEPTED
@end:
    rts
ss_offbeats: .byte 9,11,13,15


ss_apply_hook:
    ldx SS_HOOK
    lda ss_first,x
    sta PD_MEL
    lda ss_answer,x
    sta PD_MEL+2
    rts
ss_first:  .byte 0,10,6
ss_answer: .byte 6,4,6

; The same accepted answer shapes the final four bars. A rest stays silent.
; Returning to the written take restores these offbeats at the next boundary.
ss_rules_return:
    lda SS_MODEL_TAKE
    bne @done
    lda SS_RULE_BRIEF
    beq @done
    cmp #2
    beq @lift
    lda #$ff
    sta PD_ARP+11
    lda PD_MEL
    jmp @last
@lift:
    lda PD_MEL
    clc
    adc #3
    and #$0f
    sta PD_ARP+11
    lda PD_MEL+2
@last:
    sta PD_ARP+15
@done:
    rts

ss_coda:
    lda SS_MODEL_TAKE
    bne @model
    lda SS_RULE_BRIEF
    beq @model
    cmp #2
    beq @rule_lift
    lda #$FF
    bne @rule_put
@rule_lift:
    lda PD_MEL+2
@rule_put:
    sta PD_ARP+15
    rts
@model:
    lda SS_MODEL_TAKE
    beq @end
    lda SS_ACCEPTED
    beq @end
    lda PD_PIN
    bne @end
    lda SS_TAKE_OPS+1
    beq @end
    cmp #3
    beq @pickup
    ldx #15
    bne @land
@pickup:
    ldx #13
@land:
    lda PD_MEL
    sta PD_ARP,x
@end:
    rts
