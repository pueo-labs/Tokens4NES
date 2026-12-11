; =============================================================================
; Stroke rasterizer line-loop macros (test/raster/stroke_raster.inc). Included
; once per image, before the fixed-bank scopes, because ca65 macros are global.
; =============================================================================

; -----------------------------------------------------------------------------
; Axis steps used by the line loops. Each preserves X; Y is the tile row.
; -----------------------------------------------------------------------------
.macro RS_RIGHT
    lsr RS_MASK
    bcc :+
    ror RS_MASK                     ; carry in: mask = $80
    inc RS_CELL
    jsr rs_tile
:
.endmacro

.macro RS_LEFT
    asl RS_MASK
    bcc :+
    rol RS_MASK                     ; carry in: mask = $01
    dec RS_CELL
    jsr rs_tile
:
.endmacro

.macro RS_DOWN
    iny
    cpy #8
    bcc :+
    ldy #0
    lda RS_CELL
    adc #15                         ; carry is set: +16
    sta RS_CELL
    jsr rs_tile
:
.endmacro

.macro RS_UP
    dey
    bpl :+
    ldy #7
    lda RS_CELL
    sec
    sbc #16
    sta RS_CELL
    jsr rs_tile
:
.endmacro

; One direction-specialized loop. X = v, RS_CNT = M (nonzero).
.macro RS_LOOP name, major, minor
.proc name
step:
    cpx RS_T1
    bcs nominor
    txa
    adc RS_MMM                      ; carry clear
    tax
    minor
    jmp major_step
nominor:
    txa
    sbc RS_MIN                      ; carry set
    tax
major_step:
    major
    lda (RS_PTR),y
    ora RS_MASK
    sta (RS_PTR),y
    dec RS_CNT
    bne step
    rts
.endproc
.endmacro
