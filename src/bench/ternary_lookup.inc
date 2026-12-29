; Three or four trits address one of 27 or 81 signed partial sums. Build all
; stages from the current activation before evaluating any output row.
;
; Layouts selected at assembly time:
;   GROUP_MAJOR = 0 (default): row-major `dot_row_lookup` (4 trits, 81 entries).
;   GROUP_MAJOR = 1: unrolled group-major `dot_chunk_gm` (3 or 4 trits, 27 or 81
;   entries). Each weight group for a chunk of up to 256 rows sits contiguously
;   in PRG-ROM (`$8000 + g * chunk_rows + row`), and each group's split-byte
;   LUT sits at fixed PRG-RAM `$6400 + g * LUT_STRIDE`.
;   Inner loop per group (after group 0): `ldx abs,y` + `clc` + 2x (`lda zp`,
;   `adc abs,x`, `sta zp`) = 26 base cycles per group (~6.5 cycles/weight at
;   4 trits, ~8.7 cycles/weight at 3 trits, plus LUT build and store overhead).
;   Accumulator range: |sum| <= 172 * 128 = 22,016 <= 32,767 (signed 16-bit).
LUT_LO = $11
LUT_HI = $13
COL = $15
SPAN = $16
BASE = $17
VALUE = $18
SIGN = $19
TERM = $1A
ROW_SAV = $1C

.if GROUP = 3
    LUT_N = 27
    GROUPS = (WIDTH + 2) / 3
.else
    LUT_N = 81
    GROUPS = (WIDTH + 3) / 4
.endif
LUT_STRIDE = LUT_N * 2
ACT_LEN = GROUPS * GROUP

lut_reset:
    lda #0
    sta LUT_LO
    lda #LUT_N
    sta LUT_HI
    lda #$64
    sta LUT_LO+1
    sta LUT_HI+1
    rts

lut_advance:
    clc
    lda LUT_LO
    adc #LUT_STRIDE
    sta LUT_LO
    bcc :+
    inc LUT_LO+1
:
    clc
    lda LUT_HI
    adc #LUT_STRIDE
    sta LUT_HI
    bcc :+
    inc LUT_HI+1
:
    rts

build_lookup:
    jsr lut_reset
    lda #0
    sta COL
@block:
    ldy #0
    tya
    sta (LUT_LO),y
    sta (LUT_HI),y
    lda #1
    sta SPAN
@stage:
    ldx COL
    lda activation,x
    sta VALUE
    lda extension,x
    sta SIGN
    inc COL
    lda #0
    sta BASE
@entry:
    ldy BASE
    lda (LUT_LO),y
    sta TERM
    lda (LUT_HI),y
    sta TERM+1
    tya
    clc
    adc SPAN
    tay
    clc
    lda TERM
    adc VALUE
    sta (LUT_LO),y
    lda TERM+1
    adc SIGN
    sta (LUT_HI),y
    tya
    clc
    adc SPAN
    tay
    sec
    lda TERM
    sbc VALUE
    sta (LUT_LO),y
    lda TERM+1
    sbc SIGN
    sta (LUT_HI),y
    inc BASE
    lda BASE
    cmp SPAN
    bne @entry
    asl a
    clc
    adc SPAN
    sta SPAN
    cmp #LUT_N
    bne @stage
    jsr lut_advance
    lda COL
    cmp #ACT_LEN
    bne @block
    rts

.if !GROUP_MAJOR
dot_row_lookup:
    jsr lut_reset
    lda #0
    sta INDEX
    sta SUM
    sta SUM+1
@group:
    ldy INDEX
    lda (PTR),y
    tay
    clc
    lda SUM
    adc (LUT_LO),y
    sta SUM
    lda SUM+1
    adc (LUT_HI),y
    sta SUM+1
    jsr lut_advance
    inc INDEX
    lda INDEX
    cmp #GROUPS
    bne @group
    tay
    jmp store_row
.else
.if !.definedmacro(dot_chunk_gm)
; Evaluate `chunk_rows` (1..=256) rows stored group-major starting at `base_addr`.
; Writes signed 16-bit little-endian sums sequentially through `DEST`.
.macro dot_chunk_gm base_addr, chunk_rows
    .local @row, @no_carry, @done
    ldy #0
@row:
    ldx base_addr, y
    lda $6400, x
    sta SUM
    lda $6400 + LUT_N, x
    sta SUM+1
    .repeat GROUPS - 1, g
        ldx base_addr + (g + 1) * chunk_rows, y
        clc
        lda SUM
        adc $6400 + (g + 1) * LUT_STRIDE, x
        sta SUM
        lda SUM+1
        adc $6400 + (g + 1) * LUT_STRIDE + LUT_N, x
        sta SUM+1
    .endrepeat
    sty ROW_SAV
    ldy #0
    lda SUM
    sta (DEST),y
    iny
    lda SUM+1
    sta (DEST),y
    clc
    lda DEST
    adc #2
    sta DEST
    bcc @no_carry
    inc DEST+1
@no_carry:
    ldy ROW_SAV
    iny
    .if chunk_rows < 256
        cpy #chunk_rows
    .endif
    beq @done
    jmp @row
@done:
.endmacro
.endif
.endif
