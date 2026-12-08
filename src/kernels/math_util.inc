; =============================================================================
; ricohlm Core Integer Math Utilities (100% 6502 Assembly)
; =============================================================================
; Exact bit-for-bit equivalents of tools/ricohlm-cli/src/ref_model.rs primitives:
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
; Clobbers: A, X, ZP_T0, ZP_T1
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
    sty ZP_T1
    lda #0
    sta ZP_R0
    sta ZP_R1
    ldx #8
@m8_loop:
    lsr ZP_T1
    bcc @m8_noadd
    clc
    adc ZP_T0
@m8_noadd:
    ror a
    ror ZP_R0
    dex
    bne @m8_loop
    sta ZP_R1
    rts
.endif

; -----------------------------------------------------------------------------
; mul24x8_u: unsigned 24-bit (ZP_A0..A2) * unsigned 8-bit (A) -> 32-bit ZP_R0..R3
; Clobbers: A, X, Y, ZP_T0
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
    sta ZP_T0                       ; multiplier
    lda #0
    sta ZP_R0
    sta ZP_R1
    sta ZP_R2
    sta ZP_R3
    ldx #8
@m24_loop:
    lsr ZP_T0
    bcc @m24_shift
    clc
    lda ZP_R1
    adc ZP_A0
    sta ZP_R1
    lda ZP_R2
    adc ZP_A1
    sta ZP_R2
    lda ZP_R3
    adc ZP_A2
    sta ZP_R3
@m24_shift:
    ror ZP_R3
    ror ZP_R2
    ror ZP_R1
    ror ZP_R0
    dex
    bne @m24_loop
    rts
.endif

; -----------------------------------------------------------------------------
; mul16x16_u: unsigned 16-bit (ZP_A0:A1) * unsigned 16-bit (ZP_B0:B1) -> ZP_R0..R3
; Clobbers: A, X, ZP_T0, ZP_T1
; -----------------------------------------------------------------------------
mul16x16_u:
    lda #0
    sta ZP_R0
    sta ZP_R1
    sta ZP_R2
    sta ZP_R3
    lda ZP_B0
    sta ZP_T0
    lda ZP_B1
    sta ZP_T1
    ldx #16
@m16_loop:
    lsr ZP_T1
    ror ZP_T0
    bcc @m16_shift
    clc
    lda ZP_R2
    adc ZP_A0
    sta ZP_R2
    lda ZP_R3
    adc ZP_A1
    sta ZP_R3
@m16_shift:
    ror ZP_R3
    ror ZP_R2
    ror ZP_R1
    ror ZP_R0
    dex
    bne @m16_loop
    rts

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
; <0 left shift, 0 no shift):
; Produces signed int16 clamped to [-32768, +32767] in ZP_R0:R1.
; On clamp, sets Carry=1 (caller may increment saturation counter); else Carry=0.
; -----------------------------------------------------------------------------
rshift32_round_u_to_i16:
    lda ZP_SHIFT
    beq @apply_sign
    bmi @do_lshift

    ; Right shift by ZP_SHIFT (1..31) with round-to-nearest half-up:
    ; Shift right (shift - 1) times, then add 1 if bit 0 is set, then shift right 1 more.
    ; Equivalently: shift right `shift` times and capture the last shifted-out bit in C,
    ; then add C to result!
    tax
    clc
@rs_loop:
    lsr ZP_R3
    ror ZP_R2
    ror ZP_R1
    ror ZP_R0
    dex
    bne @rs_loop
    bcc @apply_sign
    ; Round up (+1)
    inc ZP_R0
    bne @apply_sign
    inc ZP_R1
    bne @apply_sign
    inc ZP_R2
    bne @apply_sign
    inc ZP_R3
    jmp @apply_sign

@do_lshift:
    ; Left shift by (-ZP_SHIFT)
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

@apply_sign:
    ; Check magnitude against signed int16 bounds:
    ; If positive: max is 32767 ($00007FFF)
    ; If negative: max magnitude is 32768 ($00008000)
    lda ZP_SIGN
    bmi @chk_neg

    ; Positive bound check: R3==0, R2==0, R1 < $80
    lda ZP_R3
    ora ZP_R2
    bne @clamp_pos
    lda ZP_R1
    bmi @clamp_pos
    clc
    rts

@clamp_pos:
    lda #$FF
    sta ZP_R0
    lda #$7F
    sta ZP_R1
    sec
    rts

@chk_neg:
    ; Negative magnitude check: if > $00008000, clamp to -32768 ($8000)
    lda ZP_R3
    ora ZP_R2
    bne @clamp_neg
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

@clamp_neg:
    lda #$00
    sta ZP_R0
    lda #$80
    sta ZP_R1
    sec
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
; Input:  ZP_A0:A1 = uint16 w, ZP_B0..B2 = uint24 Z (Z > 0)
; Output: A = uint8 p in [0..255]
; Clobbers: X, Y, ZP_R0..R3, ZP_T0..T2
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

    ; Standard 9-bit restoring division (or check >= 255*Z first)
    ; Shift-subtract 8 iterations for bits 7..0 of quotient? Wait: quotient can be 255 or 256!
    ; Do 9 iterations starting with rem = num >> 8? Better: 24-bit / 24-bit into 9-bit quotient:
    ; Initialize remainder = 0 (ZP_T0..T2:high=0), shift 32-bit ZP_R0..R3 left through rem.
    ; Since quotient <= 256, only top 9 bits (or 24 bits) matter!
    ; Even simpler & rock-solid: 24-bit unsigned division of 32-bit ZP_R0..R3 by 24-bit ZP_B0..B2
    ; Only need 9 steps if we align ZP_B left by 8? No, 32-bit/24-bit general loop is 32 steps (~1400 cycles,
    ; executed only <= 84 times per head -> negligible vs 259K MACs!).
    ; Let's do clean exact 24-bit restoring division on ZP_R0..R3 / ZP_B0..B2:
    lda #0
    sta ZP_T0                       ; rem0
    sta ZP_T1                       ; rem1
    sta ZP_T2                       ; rem2
    sta ZP_T3                       ; rem3
    ldx #32
@div_loop:
    asl ZP_R0
    rol ZP_R1
    rol ZP_R2
    rol ZP_R3
    rol ZP_T0
    rol ZP_T1
    rol ZP_T2
    rol ZP_T3

    ; Compare rem (T0..T3) >= B (B0..B2, 0)
    lda ZP_T3
    bne @do_sub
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
    lda ZP_T3
    sbc #0
    sta ZP_T3
    inc ZP_R0                       ; set quotient LSB = 1
@no_sub:
    dex
    bne @div_loop

    ; Clamp quotient ZP_R0..R3 to 255
    lda ZP_R1
    ora ZP_R2
    ora ZP_R3
    beq @ret_ok
    lda #255
    rts
@ret_ok:
    lda ZP_R0
    rts
