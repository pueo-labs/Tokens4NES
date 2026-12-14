; Imagine's wait companion (docs/wait-companion.md). Nib stands beside the
; keyboard while the decoder works and celebrates beside the finished picture.
; The observer reads only decoder state that the picture receipts already
; record: mode, the feature index and count, the quantization page and the
; clause counter. It never writes decoder state, so pictures are identical
; with the companion on or off (cp_on = 0).
CP_RAM  = $0300                 ; 24 bytes, $0300-$0317
CP_OAM  = $02A0                 ; OAM entries 40-47, after 38 caption glyphs
CP_TILE = $80                   ; sprite tiles $80-$A3 in CHR-RAM $0800
CP_ATTR = 3                     ; sprite palette 3, the painter's smock
im_cp_mode = $0318              ; mode seen on the previous frame
im_cp_part = $0319              ; clause seen on the previous frame
IM_CP_STATUS = $22E3            ; row 23, under the style line
.include "src/ui/companion.inc"

; Upload the character art while rendering is off.
im_cp_boot:
    at $0800
    ldx #0
@a:
    lda companion_chr,x
    sta DATA
    inx
    bne @a
@b:
    lda companion_chr+256,x
    sta DATA
    inx
    bne @b
@c:
    lda companion_chr+512,x
    sta DATA
    inx
    cpx #CP_CHR_BYTES-512
    bne @c
    jsr cp_init
    lda #$FF
    sta im_cp_mode
    rts

; Vblank: refresh the status line on the editor screen when it changed.
im_cp_vblank:
    lda cp_on
    beq @done
    lda cp_dirty
    beq @done
    lda mode
    cmp #2
    beq @done                   ; the picture view background is the atlas
    at IM_CP_STATUS
    jmp cp_put_status
@done:
    rts

; Once per frame after the decoder step: follow the real step, then animate.
im_companion:
    lda mode
    cmp #1
    beq @busy
    ldx im_cp_mode
    sta im_cp_mode
    cpx #1
    bne @idle
    cmp #0
    beq @stopped
    lda #24                     ; picture landed: beside it, left of the frame
    sta cp_x
    lda #160
    sta cp_y
    lda #CP_S_DONE
    ldx #0
    ldy #0
    jsr cp_set
    jmp cp_frame
@stopped:
    lda #CP_S_STOP              ; B cancelled the job
    ldx #0
    ldy #0
    jsr cp_set
    jmp cp_frame
@idle:
    cmp #0
    bne @frame
    cpx #2                      ; leaving a picture for the editor
    bne @frame
    lda #CP_S_HIDE
    ldx #0
    ldy #0
    jsr cp_set
@frame:
    jmp cp_frame
@busy:
    lda im_cp_mode
    cmp #1
    beq @steady
    lda #1
    sta im_cp_mode
    lda #216                    ; under the help rows, below the style digit
    sta cp_x
    lda #206
    sta cp_y
    lda seed                    ; the job's own style seed and caption length
    asl a
    asl a
    asl a
    eor length
    jsr cp_start
    lda #0
    sta im_cp_part
    lda #CP_R_READ              ; begin parsed the description before frame 1
    ldx #24
    jsr cp_react
@steady:
    lda part
    cmp im_cp_part
    beq @step
    sta im_cp_part
    lda #CP_R_RUMMAGE           ; first subject placed, second clause fetched
    ldx #36
    jsr cp_react
@step:
    ldx index
    cpx count
    bcs @check
    inx
    ldy count
    lda #CP_S_SKETCH
    jsr cp_set
    jmp cp_frame
@check:
    ldx page
.ifdef INK_LAYERS
    cpx #4
    bcc @quant
    txa
    sec
    sbc #4
    pha
    lsr
    lsr
    lsr
    tay
    pla
    and #7
    tax
    inx
    lda @stages,y
    ldy #8
    jsr cp_set
    jmp cp_frame
@stages:
    .byte CP_S_PLAN,CP_S_SKETCH,CP_S_WRITE
@quant:
.endif
    inx
    ldy #4
    lda #CP_S_CHECK
    jsr cp_set
    jmp cp_frame
