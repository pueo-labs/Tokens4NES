; =============================================================================
; Tokens4NES Core Integer Math Utilities (100% 6502 Assembly)
; =============================================================================
; Exact bit-for-bit equivalents of tools/tokens4nes-cli/src/ref_model.rs primitives:
;   - mul8x8_u      : A * Y -> ZP_R0:ZP_R1 (unsigned 16-bit)
;   - mul24x8_u     : ZP_A0..A2 (24-bit unsigned) * A (8-bit unsigned) -> ZP_R0..R3 (32-bit)
;   - mul16x16_s    : ZP_A0:A1 (int16) * ZP_B0:B1 (int16) -> ZP_R0..R3 (int32)
;   - rshift32_round_s : exact sign-magnitude round-to-nearest-half-up shift
;                        of ZP_A0..A3 by signed shift count in ZP_SHIFT
;                        -> clamped int16 in ZP_R0:R1 (increments sat counter on clamp)
;   - div24_by_24_u8: (ZP_A0..A2 * 255 + (ZP_B0..B2 >> 1)) / ZP_B0..B2 -> A (uint8)
; =============================================================================

; -----------------------------------------------------------------------------
; mul8x8_u: unsigned 8x8 -> 16-bit product
; Input:  A = multiplicand, Y = multiplier
; Output: ZP_R0 (lo), ZP_R1 (hi)
; Preserves Y, ZP_T1..T3 and ZP_SHIFT.
; Clobbers: A, X, ZP_T0 (and ZP_B3 on SXROM)
; -----------------------------------------------------------------------------
mul8x8_u:
.ifdef USE_MMC5
    sta $5205
    sty $5206
    lda $5205
    sta ZP_R0
    lda $5206
    sta ZP_R1
    rts
.else
    sta ZP_T0
    tya
    pha
    jsr qsq_mul8_core
    sta ZP_R1
    lda ZP_B3
    sta ZP_R0
    pla
    tay
    rts

; -----------------------------------------------------------------------------
; qsq_mul8_core (SXROM): unsigned m * b from the fixed-bank quarter-square
; table QSQ_P[k] = floor((k - 256)^2 / 4), k = 0..511.
; With f(n) = floor(n^2 / 4):  m * b = f(m + b) - f(|m - b|)   (docs/math.md 3.1)
;   f(n)       = QSQ_P[256 + n]           for n = 0..255
;   f(256 + j) = QSQ_P[j] + 256 * j       for j = 0..254 (since f(256 + j) -
;                f(256 - j) = 256 j exactly; both arguments have equal parity)
;   f(|m - b|) = QSQ_P[256 + (m - b)]     a 9-bit index whose page is the
;                                         borrow of m - b
; Input:  A = b, ZP_T0 = m.  Output: A = product hi, ZP_B3 = product lo.
; Preserves ZP_T0. Clobbers X, Y.
; -----------------------------------------------------------------------------
qsq_mul8_core:
    tay
    clc
    adc ZP_T0
    tax                             ; X = (m + b) & $FF, C = m + b >= 256
    tya
    eor #$FF                        ; A = 255 - b (C unchanged)
    bcs @big
    sec
    adc ZP_T0                       ; A = (m - b) & $FF, C = m >= b
    tay
    bcc @small_neg
    lda QSQ_P_LO+256,x              ; C = 1
    sbc QSQ_P_LO+256,y
    sta ZP_B3
    lda QSQ_P_HI+256,x
    sbc QSQ_P_HI+256,y
    rts
@small_neg:
    lda QSQ_P_LO+256,x
    sec
    sbc QSQ_P_LO,y
    sta ZP_B3
    lda QSQ_P_HI+256,x
    sbc QSQ_P_HI,y
    rts
@big:
    adc ZP_T0                       ; C was 1: A = (m - b) & $FF, C = m >= b
    tay
    txa
    bcc @big_neg
    clc
    adc QSQ_P_HI,x                  ; high byte of f(256 + j) = hi(f(256 - j)) + j
    pha
    lda QSQ_P_LO,x
    sec
    sbc QSQ_P_LO+256,y
    sta ZP_B3
    pla
    sbc QSQ_P_HI+256,y
    rts
@big_neg:
    adc QSQ_P_HI,x                  ; C = 0
    pha
    lda QSQ_P_LO,x
    sec
    sbc QSQ_P_LO,y
    sta ZP_B3
    pla
    sbc QSQ_P_HI,y
    rts
.endif

; -----------------------------------------------------------------------------
; mul24x8_u: unsigned 24-bit (ZP_A0..A2) * unsigned 8-bit (A) -> 32-bit ZP_R0..R3
; Preserves ZP_A0..A2 and ZP_T1..T3.
; Clobbers: A, X, Y, ZP_T0 (and ZP_B3 on SXROM)
; -----------------------------------------------------------------------------
mul24x8_u:
.ifdef USE_MMC5
    ; Three 8x8 hardware multiplies: A0*m + (A1*m)<<8 + (A2*m)<<16
    sta $5205
    ldy ZP_A0
    sty $5206
    lda $5205
    sta ZP_R0
    lda $5206
    sta ZP_R1

    ldy ZP_A1
    sty $5206
    lda $5205
    clc
    adc ZP_R1
    sta ZP_R1
    lda $5206
    adc #0
    sta ZP_R2

    ldy ZP_A2
    sty $5206
    lda $5205
    clc
    adc ZP_R2
    sta ZP_R2
    lda $5206
    adc #0
    sta ZP_R3
    rts
.else
    ; Three quarter-square products: A0*m + (A1*m)<<8 + (A2*m)<<16
    sta ZP_T0                       ; m
    lda ZP_A2
    beq @hi_zero
    jsr qsq_mul8_core
    sta ZP_R3
    lda ZP_B3
    sta ZP_R2
    jmp @low
@hi_zero:
    sta ZP_R2
    sta ZP_R3
@low:
    lda ZP_A0
    jsr qsq_mul8_core
    sta ZP_R1
    lda ZP_B3
    sta ZP_R0
    lda ZP_A1
    jsr qsq_mul8_core
    tax
    lda ZP_B3
    clc
    adc ZP_R1
    sta ZP_R1
    txa
    adc ZP_R2
    sta ZP_R2
    bcc :+
    inc ZP_R3
:
    rts
.endif

; -----------------------------------------------------------------------------
; mul16x16_u: unsigned 16-bit (ZP_A0:A1) * unsigned 16-bit (ZP_B0:B1) -> ZP_R0..R3
; Preserves Y, ZP_A0..A1, ZP_B0..B1 and ZP_T1..T3.
; Clobbers: A, X, ZP_T0 (and ZP_B3 on SXROM)
; -----------------------------------------------------------------------------
mul16x16_u:
.ifdef USE_MMC5
    ; Four 8x8 hardware multiplies
    lda ZP_A0
    sta $5205
    lda ZP_B0
    sta $5206                       ; A0 * B0
    lda $5205
    sta ZP_R0
    ldx $5206
    lda ZP_B1
    sta $5206                       ; A0 * B1
    txa
    clc
    adc $5205
    sta ZP_R1
    lda $5206
    adc #0
    sta ZP_R2
    lda ZP_A1
    sta $5205                       ; A1 * B1
    lda $5205
    clc
    adc ZP_R2
    sta ZP_R2
    lda $5206
    adc #0
    sta ZP_R3
    lda ZP_B0
    sta $5206                       ; A1 * B0
    lda $5205
    clc
    adc ZP_R1
    sta ZP_R1
    lda $5206
    adc ZP_R2
    sta ZP_R2
    bcc :+
    inc ZP_R3
:
    rts
.else
    ; Four quarter-square products
    tya
    pha
    lda ZP_B0
    sta ZP_T0
    lda ZP_A0
    jsr qsq_mul8_core               ; A0 * B0
    sta ZP_R1
    lda ZP_B3
    sta ZP_R0
    lda ZP_A1
    jsr qsq_mul8_core               ; A1 * B0 at byte 1
    tax
    lda ZP_B3
    clc
    adc ZP_R1
    sta ZP_R1
    txa
    adc #0
    sta ZP_R2
    lda ZP_B1
    sta ZP_T0
    lda ZP_A1
    jsr qsq_mul8_core               ; A1 * B1 at byte 2
    tax
    lda ZP_B3
    clc
    adc ZP_R2
    sta ZP_R2
    txa
    adc #0
    sta ZP_R3
    lda ZP_A0
    jsr qsq_mul8_core               ; A0 * B1 at byte 1
    tax
    lda ZP_B3
    clc
    adc ZP_R1
    sta ZP_R1
    txa
    adc ZP_R2
    sta ZP_R2
    bcc :+
    inc ZP_R3
:
    pla
    tay
    rts
.endif

; -----------------------------------------------------------------------------
; mul16x16_s: signed 16-bit (ZP_A0:A1) * signed 16-bit (ZP_B0:B1) -> signed 32-bit ZP_R0..R3
; Preserves nothing in A/X; sets ZP_SIGN.
; -----------------------------------------------------------------------------
mul16x16_s:
    lda ZP_A1
    eor ZP_B1
    sta ZP_SIGN
    ; abs(A)
    lda ZP_A1
    bpl @a_pos
    sec
    lda #0
    sbc ZP_A0
    sta ZP_A0
    lda #0
    sbc ZP_A1
    sta ZP_A1
@a_pos:
    ; abs(B)
    lda ZP_B1
    bpl @b_pos
    sec
    lda #0
    sbc ZP_B0
    sta ZP_B0
    lda #0
    sbc ZP_B1
    sta ZP_B1
@b_pos:
    jsr mul16x16_u
    lda ZP_SIGN
    bpl @done
    ; negate 32-bit R0..R3
    sec
    lda #0
    sbc ZP_R0
    sta ZP_R0
    lda #0
    sbc ZP_R1
    sta ZP_R1
    lda #0
    sbc ZP_R2
    sta ZP_R2
    lda #0
    sbc ZP_R3
    sta ZP_R3
@done:
    rts

; -----------------------------------------------------------------------------
; rshift32_round_u_to_i16:
; Given unsigned magnitude in ZP_R0..R3, sign in bit 7 of ZP_SIGN,
; and signed shift amount in ZP_SHIFT (>0 right shift with half-up rounding,
; <0 left shift wrapping modulo 2^32, 0 no shift):
; Produces signed int16 clamped to [-32768, +32767] in ZP_R0:R1.
; On clamp, sets Carry=1 (caller may increment saturation counter); else Carry=0.
; Preserves Y, ZP_SHIFT and all zero page outside ZP_R0..R3. ZP_R2..R3 are
; left undefined.
;
; A right shift by s = 1..32 drops whole bytes first, leaving s' = s - 8k in
; 1..8 and a 24-bit value y = A:R1:R0. A nonzero byte above y (possible only
; for k = 0) means the result is at least 2^16 and clamps. Otherwise the
; result is floor(y / 2^s') plus bit s'-1 of y: s' = 1..7 shifts right and
; adds the last bit shifted out, s' = 8 takes y >> 8 plus bit 7 of the low
; byte without shifting. s >= 33 gives zero. Cycle costs: docs/math.md 2.5.
; -----------------------------------------------------------------------------
rshift32_round_u_to_i16:
    lda ZP_SHIFT
    beq @whole
    bmi @do_lshift
    cmp #9
    bcc @bits_r3                    ; s = 1..8
    cmp #17
    bcs @ge17
    sbc #7                          ; C = 0: s' = s - 8, y = R3:R2:R1
    tax
    lda ZP_R1
    sta ZP_R0
    lda ZP_R2
    sta ZP_R1
    lda ZP_R3
    jmp @bits
@ge17:
    cmp #25
    bcs @ge25
    sbc #15                         ; C = 0: s' = s - 16, y = 0:R3:R2
    tax
    lda ZP_R2
    sta ZP_R0
    lda ZP_R3
    sta ZP_R1
    lda #0
    beq @bits
@ge25:
    cmp #33
    bcs @to_zero
    sbc #23                         ; C = 0: s' = s - 24, y = 0:0:R3
    tax
    lda ZP_R3
    sta ZP_R0
    lda #0
    sta ZP_R1
    beq @bits
@to_zero:
    lda #0
    sta ZP_R0
    sta ZP_R1
    clc
    rts

@do_lshift:
    ; Left shift by (-ZP_SHIFT), bits above bit 31 are lost
    eor #$FF
    clc
    adc #1
    tax
@ls_loop:
    asl ZP_R0
    rol ZP_R1
    rol ZP_R2
    rol ZP_R3
    dex
    bne @ls_loop
@whole:
    lda ZP_R3
    bne @sat
    lda ZP_R2
    jmp @check

@sat:
    bit ZP_SIGN
    bmi @clamp_neg
@clamp_pos:
    lda #$FF
    sta ZP_R0
    lda #$7F
    sta ZP_R1
    sec
    rts
@clamp_neg:
    lda #$00
    sta ZP_R0
    lda #$80
    sta ZP_R1
    sec
    rts

@bits_r3:
    tax
    lda ZP_R3
    bne @sat
    lda ZP_R2
@bits:
    ; X = s' in 1..8, A:R1:R0 = y
    cpx #8
    beq @whole_byte
    dex
    beq @last
@rloop:
    lsr a
    ror ZP_R1
    ror ZP_R0
    dex
    bne @rloop
@last:
    lsr a
    ror ZP_R1
    ror ZP_R0
    bcc @check
    inc ZP_R0
    bne @check
    inc ZP_R1
    bne @check
    adc #0                          ; C = 1: carry into the high byte
    jmp @check

@whole_byte:
    ; s' = 8: the result is y >> 8 plus bit 7 of the low byte
    tax
    asl ZP_R0                       ; C = round bit
    lda ZP_R1
    adc #0
    sta ZP_R0
    txa
    adc #0
    sta ZP_R1
    lda #0
    adc #0

@check:
    ; A = bits 16..23 of the rounded magnitude, R1:R0 = bits 0..15
    tax
    bne @sat
    bit ZP_SIGN
    bmi @chk_neg
    lda ZP_R1
    bmi @clamp_pos
    clc
    rts
@chk_neg:
    ; Magnitude 32768 is the one value above 32767 that still fits
    lda ZP_R1
    cmp #$80
    bcc @negate_ok
    bne @clamp_neg
    lda ZP_R0
    bne @clamp_neg
@negate_ok:
    sec
    lda #0
    sbc ZP_R0
    sta ZP_R0
    lda #0
    sbc ZP_R1
    sta ZP_R1
    clc
    rts

; -----------------------------------------------------------------------------
; rshift32_round_s_to_i16:
; Same as rshift32_round_u_to_i16, but input ZP_R0..R3 is already signed 32-bit.
; -----------------------------------------------------------------------------
rshift32_round_s_to_i16:
    lda ZP_R3
    sta ZP_SIGN
    bpl @pos
    sec
    lda #0
    sbc ZP_R0
    sta ZP_R0
    lda #0
    sbc ZP_R1
    sta ZP_R1
    lda #0
    sbc ZP_R2
    sta ZP_R2
    lda #0
    sbc ZP_R3
    sta ZP_R3
@pos:
    jmp rshift32_round_u_to_i16

; -----------------------------------------------------------------------------
; div24_prob_u8:
; Compute p = min(255, (w * 255 + (Z >> 1)) // Z) for softmax normalization.
; Input:  ZP_A0:A1 = uint16 w, ZP_B0..B2 = uint24 Z (0 < Z <= 84*65535, w <= Z)
; Output: A = uint8 p in [0..255]
; Clobbers: A, X, ZP_R0..R3, ZP_T0..T2
; -----------------------------------------------------------------------------
div24_prob_u8:
    ; Compute num = w * 255 = (w << 8) - w  (24-bit unsigned in ZP_R0..R2)
    sec
    lda #0
    sbc ZP_A0
    sta ZP_R0
    lda ZP_A0
    sbc ZP_A1
    sta ZP_R1
    lda ZP_A1
    sbc #0
    sta ZP_R2

    ; Add (Z >> 1) to num (32-bit to avoid carry loss)
    lda ZP_B2
    lsr a
    sta ZP_T2
    lda ZP_B1
    ror a
    sta ZP_T1
    lda ZP_B0
    ror a
    sta ZP_T0

    clc
    lda ZP_R0
    adc ZP_T0
    sta ZP_R0
    lda ZP_R1
    adc ZP_T1
    sta ZP_R1
    lda ZP_R2
    adc ZP_T2
    sta ZP_R2
    lda #0
    adc #0
    sta ZP_R3

    ; The exact quotient is zero iff numerator < denominator.
    lda ZP_R3
    bne @nonzero
    lda ZP_R2
    cmp ZP_B2
    bne @decide
    lda ZP_R1
    cmp ZP_B1
    bne @decide
    lda ZP_R0
    cmp ZP_B0
@decide:
    bcs @nonzero
    lda #0
    rts
@nonzero:
    ; N < 256*Z. The high part N >> 8 is already less than Z.
    lda ZP_R1
    sta ZP_T0
    lda ZP_R2
    sta ZP_T1
    lda ZP_R3
    sta ZP_T2
    ldx #8
@div_loop:
    asl ZP_R0
    rol ZP_T0
    rol ZP_T1
    rol ZP_T2
    ; 2*Z <= 11,009,880, so the shifted remainder fits in 24 bits.
    lda ZP_T2
    cmp ZP_B2
    bcc @no_sub
    bne @do_sub
    lda ZP_T1
    cmp ZP_B1
    bcc @no_sub
    bne @do_sub
    lda ZP_T0
    cmp ZP_B0
    bcc @no_sub
@do_sub:
    sec
    lda ZP_T0
    sbc ZP_B0
    sta ZP_T0
    lda ZP_T1
    sbc ZP_B1
    sta ZP_T1
    lda ZP_T2
    sbc ZP_B2
    sta ZP_T2
    inc ZP_R0                       ; set quotient LSB = 1
@no_sub:
    dex
    bne @div_loop

    lda ZP_R0
    rts
