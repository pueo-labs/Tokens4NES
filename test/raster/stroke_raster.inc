; =============================================================================
; Stroke-program rasterizer (experiment E2 for #77). Test harness code for now:
; included by test/raster/raster_body.inc, never linked into a cartridge yet.
; =============================================================================
; Input (RS_PROG): the E1 strokes-5bit-cap64 byte format.
;   byte 0      point count N (1..64)
;   bytes 1..   MSB-first bit stream, 11 bits per point:
;               pen (1 = point starts a new stroke), x (5 bits), y (5 bits)
;   Size: 1 + ceil(11 N / 8) bytes, as in docs/graphics-ceiling.md.
;
; Geometry, exactly as the host reference (graphics_ceiling.rs `rasterize` on a
; quantized program): a 5-bit coordinate q stands for the bin center 8q+4 on the
; 0..255 grid and lands on pixel s = (8q+4)*104/256 (RS_SCALE5). The drawing is
; centered on the 128x128 canvas by its maximum: offset = (127 - max s) / 2.
; A stroke's first point is plotted alone; each later point draws a line from
; the previous one.
;
; Lines: the host draws with the all-octant integer error form
;     e2 = 2 err; if e2 >= dy {err += dy; x += sx}; if e2 <= dx {err += dx; y += sy}
; with err = dx + dy, dy = -|dy|. For a line with major length M and minor
; length m this reduces to: the major axis steps every iteration, and the minor
; axis steps when err <= floor(M / 2). Shifting err by m gives an unsigned byte
; v = err + m with v0 = M, step test v < T1 = floor(M/2) + m + 1, and update
; v += M - m (minor step) or v -= m (no minor step). v stays in 0..154 for
; M <= 103, so the whole decision is one CPX and one ADC or SBC per pixel. The
; host model raster_bench::line_model mirrors this and is checked exhaustively
; against the reference for every (dx, dy) in -127..127.
;
; Pixels: the canvas is 16x16 cells of 8x8 pixels. RS_MAP holds, per cell, 0
; (blank) or the index of a drawing tile in RS_DRAW (8 bytes, one bit plane).
; A tile is allocated and cleared the first time a pixel lands in its cell. The
; plot is LDA (ptr),Y / ORA mask / STA (ptr),Y with Y = pixel row in the tile;
; the tile pointer changes only when a step crosses a cell edge. Eight
; direction-specialized loops avoid sign tests in the inner loop.
;
; Finish: drawing tiles are deduplicated exactly (a one-byte hash selects a
; chain of earlier final tiles, each checked with an 8-byte compare) into
; RS_CHR as 2 bpp CHR tiles 1..n, both planes equal (color 3, the reference
; ink). RS_MAP is rewritten to final tile numbers; tile 0 is blank. A cell can
; be allocated without a pixel when one diagonal step crosses two cell edges;
; such a tile maps back to blank here.
; =============================================================================

RS_PROG   = $6000                   ; input program (<= 89 bytes)
RS_RESULT = $6080                   ; results block (see raster_body.inc)
RS_MAP    = $6100                   ; 256 B: cell -> tile (0 = blank)
RS_PX     = $6200                   ; 64 B: scaled x per point
RS_PY     = $6240                   ; 64 B: scaled y per point
RS_PEN    = $6280                   ; 64 B: $80 if the point starts a stroke
RS_REMAP  = $6300                   ; 256 B: drawing tile -> final tile
RS_DRAW   = $6400                   ; 256 x 8 B drawing tiles ($6400-$6BFF)
RS_CHR    = $6C00                   ; 256 x 16 B final CHR ($6C00-$7BFF)
RS_HEAD   = $7C00                   ; 256 B: hash -> newest final tile (0 = none)
RS_CHAIN  = $7D00                   ; 256 B: final tile -> older tile, same hash

; Zero page ($C0-$DF is unused by src/zp_defs.inc)
RS_BITBUF = $C0
RS_BITCNT = $C1
RS_IN     = $C2
RS_N      = $C3
RS_I      = $C4
RS_MAXX   = $C5
RS_MAXY   = $C6
RS_OX     = $C7
RS_OY     = $C8
RS_X0     = $C9
RS_Y0     = $CA
RS_X1     = $CB
RS_Y1     = $CC
RS_MIN    = $CD                     ; minor length m
RS_T1     = $CE                     ; floor(M/2) + m + 1
RS_MMM    = $CF                     ; M - m
RS_CNT    = $D0                     ; remaining major steps
RS_MASK   = $D1                     ; current pixel bit
RS_PTR    = $D2                     ; 2 B: current drawing tile
RS_CELL   = $D4                     ; current cell (cy * 16 + cx)
RS_NEXT   = $D5                     ; next free drawing tile (0 = full)
RS_OVF    = $D6                     ; nonzero if more than 255 tiles were needed
RS_SAVEX  = $D7
RS_SAVEY  = $D8
RS_TMP    = $D9
RS_OUTN   = $DA                     ; final tile count
RS_PTR2   = $DB                     ; 2 B: second tile pointer (finish)
RS_H      = $DD                     ; hash of the tile being finished
RS_J      = $DE

RS_SCALE5:
.repeat 32, Q
    .byte ((Q * 8 + 4) * 104) / 256
.endrepeat

RS_BIT:
    .byte $80, $40, $20, $10, $08, $04, $02, $01

; -----------------------------------------------------------------------------
; rs_draw: decode RS_PROG and rasterize it into RS_MAP / RS_DRAW.
; -----------------------------------------------------------------------------
rs_draw:
    lda #0
    tax
@clr:
    sta RS_MAP,x
    inx
    bne @clr
    sta RS_BITCNT
    sta RS_IN
    sta RS_MAXX
    sta RS_MAXY
    sta RS_OVF
    sta RS_I
    lda #1
    sta RS_NEXT
    lda RS_PROG
    sta RS_N
    beq @done
    ; Pass 1: decode every point, scale it, track the maxima.
@decode:
    jsr rs_bit
    lda #0
    ror a                           ; pen bit -> bit 7
    ldx RS_I
    sta RS_PEN,x
    jsr rs_bits5
    tax
    lda RS_SCALE5,x
    ldx RS_I
    sta RS_PX,x
    cmp RS_MAXX
    bcc :+
    sta RS_MAXX
:   jsr rs_bits5
    tax
    lda RS_SCALE5,x
    ldx RS_I
    sta RS_PY,x
    cmp RS_MAXY
    bcc :+
    sta RS_MAXY
:   inc RS_I
    lda RS_I
    cmp RS_N
    bne @decode
    ; Offsets: (128 - (max + 1)) / 2
    lda #127
    sec
    sbc RS_MAXX
    lsr a
    sta RS_OX
    lda #127
    sec
    sbc RS_MAXY
    lsr a
    sta RS_OY
    ; Pass 2: draw.
    lda #0
    sta RS_I
@draw:
    ldx RS_I
    lda RS_PX,x
    clc
    adc RS_OX
    sta RS_X1
    lda RS_PY,x
    clc
    adc RS_OY
    sta RS_Y1
    lda RS_PEN,x
    bpl @join
    lda RS_X1                       ; new stroke: a zero-length line
    sta RS_X0
    lda RS_Y1
    sta RS_Y0
@join:
    jsr rs_line
    lda RS_X1
    sta RS_X0
    lda RS_Y1
    sta RS_Y0
    inc RS_I
    lda RS_I
    cmp RS_N
    bne @draw
@done:
    rts

; C = next program bit. Clobbers A, X.
rs_bit:
    dec RS_BITCNT
    bpl @have
    ldx RS_IN
    lda RS_PROG+1,x
    sta RS_BITBUF
    inc RS_IN
    lda #7
    sta RS_BITCNT
@have:
    asl RS_BITBUF
    rts

; A = next 5 program bits, MSB first. Clobbers X, Y.
rs_bits5:
    lda #0
    sta RS_TMP
    ldy #5
@l:
    jsr rs_bit
    rol RS_TMP
    dey
    bne @l
    lda RS_TMP
    rts

; -----------------------------------------------------------------------------
; rs_tile: point RS_PTR at the drawing tile of RS_CELL, allocating and clearing
; one if the cell is blank. Preserves X and Y.
; -----------------------------------------------------------------------------
rs_tile:
    stx RS_SAVEX
    ldx RS_CELL
    lda RS_MAP,x
    bne @have
    lda RS_NEXT
    beq @full
    sta RS_MAP,x
    inc RS_NEXT
    jsr rs_tile_ptr
    sty RS_SAVEY
    lda #0
    ldy #7
@z:
    sta (RS_PTR),y
    dey
    bpl @z
    ldy RS_SAVEY
    ldx RS_SAVEX
    rts
@full:
    sta RS_PTR                      ; A = 0: scratch tile 0, never output
    lda #>RS_DRAW
    sta RS_PTR+1
    inc RS_OVF
    ldx RS_SAVEX
    rts
@have:
    jsr rs_tile_ptr
    ldx RS_SAVEX
    rts

; RS_PTR = RS_DRAW + 8 * A. Clobbers A.
rs_tile_ptr:
    pha
    asl a
    asl a
    asl a
    sta RS_PTR
    pla
    lsr a
    lsr a
    lsr a
    lsr a
    lsr a
    clc
    adc #>RS_DRAW
    sta RS_PTR+1
    rts


; -----------------------------------------------------------------------------
; rs_line: draw (RS_X0, RS_Y0) -> (RS_X1, RS_Y1) inclusive. Coordinates are
; inside 0..127 by construction.
; -----------------------------------------------------------------------------
rs_line:
    ; Seek the start pixel.
    lda RS_Y0
    and #$F8
    asl a
    sta RS_CELL
    lda RS_X0
    lsr a
    lsr a
    lsr a
    ora RS_CELL
    sta RS_CELL
    lda RS_X0
    and #7
    tax
    lda RS_BIT,x
    sta RS_MASK
    jsr rs_tile
    lda RS_Y0
    and #7
    tay
    lda (RS_PTR),y
    ora RS_MASK
    sta (RS_PTR),y
    ; Direction index: bit 0 = x negative, bit 1 = y negative, bit 2 = y-major.
    lda #0
    sta RS_TMP
    lda RS_X1
    sec
    sbc RS_X0
    bcs :+
    eor #$FF
    adc #1                          ; carry clear here: |dx|
    inc RS_TMP
:   sta RS_SAVEX                    ; |dx|
    lda RS_Y1
    sec
    sbc RS_Y0
    bcs :+
    eor #$FF
    adc #1
    inc RS_TMP
    inc RS_TMP
:   sta RS_SAVEY                    ; |dy|
    cmp RS_SAVEX
    bcc @xmajor
    beq @xmajor
    ; y-major: M = |dy|, m = |dx|
    sta RS_CNT
    lda RS_SAVEX
    sta RS_MIN
    lda RS_TMP
    ora #4
    sta RS_TMP
    jmp @setup
@xmajor:
    lda RS_SAVEX
    beq @none                       ; |dx| = |dy| = 0: a single point
    sta RS_CNT
    lda RS_SAVEY
    sta RS_MIN
@setup:
    lda RS_CNT
    sec
    sbc RS_MIN
    sta RS_MMM
    lda RS_CNT
    lsr a
    sec                             ; + m + 1
    adc RS_MIN
    sta RS_T1
    ldx RS_TMP
    lda rs_loops_hi,x
    pha
    lda rs_loops_lo,x
    pha
    ldx RS_CNT                      ; v0 = M
    rts                             ; dispatch (RTS trick), loop returns to caller
@none:
    rts

rs_loops_lo:
    .byte <(rs_xr_d-1), <(rs_xl_d-1), <(rs_xr_u-1), <(rs_xl_u-1)
    .byte <(rs_yd_r-1), <(rs_yd_l-1), <(rs_yu_r-1), <(rs_yu_l-1)
rs_loops_hi:
    .byte >(rs_xr_d-1), >(rs_xl_d-1), >(rs_xr_u-1), >(rs_xl_u-1)
    .byte >(rs_yd_r-1), >(rs_yd_l-1), >(rs_yu_r-1), >(rs_yu_l-1)

; x-major loops: name, major step, minor step
RS_LOOP rs_xr_d, RS_RIGHT, RS_DOWN
RS_LOOP rs_xl_d, RS_LEFT,  RS_DOWN
RS_LOOP rs_xr_u, RS_RIGHT, RS_UP
RS_LOOP rs_xl_u, RS_LEFT,  RS_UP
; y-major loops
RS_LOOP rs_yd_r, RS_DOWN, RS_RIGHT
RS_LOOP rs_yd_l, RS_DOWN, RS_LEFT
RS_LOOP rs_yu_r, RS_UP,   RS_RIGHT
RS_LOOP rs_yu_l, RS_UP,   RS_LEFT

; -----------------------------------------------------------------------------
; rs_finish: deduplicate drawing tiles into RS_CHR (tiles 1..n, both planes),
; rewrite RS_MAP to final tile numbers. RS_OUTN = n.
; -----------------------------------------------------------------------------
rs_finish:
    lda #0
    sta RS_OUTN
    tax
@clr:
    sta RS_HEAD,x
    inx
    bne @clr
    lda #1
    sta RS_I                        ; drawing tile index, 1..RS_NEXT-1
@tile:
    lda RS_I
    cmp RS_NEXT
    bne @work
    jmp @remap                     ; (RS_NEXT = 0 after overflow: stops at wrap)
@work:
    jsr rs_tile_ptr
    ; hash = fold of (h << 1) + row over the 8 rows
    ldy #0
    lda #0
@hash:
    asl a
    adc (RS_PTR),y
    iny
    cpy #8
    bne @hash
    sta RS_H
    bne @look
    ; A diagonal step can cross two cell edges at once (minor, then major), so a
    ; cell may be allocated without a pixel. Such tiles map back to blank.
    ldy #7
@blank:
    ora (RS_PTR),y
    dey
    bpl @blank
    tax
    bne @look
    ldx RS_I
    sta RS_REMAP,x                  ; A = 0
    jmp @adv
@look:
    ; walk the chain of final tiles with the same hash
    ldx RS_H
    lda RS_HEAD,x
@probe:
    beq @new
    sta RS_J
    jsr rs_chr_ptr
    ldy #7
@cmp:
    lda (RS_PTR),y
    cmp (RS_PTR2),y
    bne @differ
    dey
    bpl @cmp
    ldx RS_I                        ; exact duplicate of final tile RS_J
    lda RS_J
    sta RS_REMAP,x
    jmp @adv
@differ:
    ldx RS_J
    lda RS_CHAIN,x
    jmp @probe
@new:
    inc RS_OUTN
    ldx RS_H
    lda RS_HEAD,x
    ldy RS_OUTN
    sta RS_CHAIN,y
    tya
    sta RS_HEAD,x
    ldx RS_I
    sta RS_REMAP,x
    jsr rs_chr_ptr
    ldy #7
@plane0:
    lda (RS_PTR),y
    sta (RS_PTR2),y
    dey
    bpl @plane0
    lda RS_PTR2
    ora #8                          ; final tiles are 16-byte aligned
    sta RS_PTR2
    ldy #7
@plane1:
    lda (RS_PTR),y
    sta (RS_PTR2),y
    dey
    bpl @plane1
@adv:
    inc RS_I
    beq @remap
    jmp @tile
@remap:
    ldx #0
@cell:
    ldy RS_MAP,x
    beq :+
    lda RS_REMAP,y
    sta RS_MAP,x
:   inx
    bne @cell
    rts

; RS_PTR2 = RS_CHR + 16 * A. Clobbers A.
rs_chr_ptr:
    pha
    asl a
    asl a
    asl a
    asl a
    sta RS_PTR2
    pla
    lsr a
    lsr a
    lsr a
    lsr a
    clc
    adc #>RS_CHR
    sta RS_PTR2+1
    rts
