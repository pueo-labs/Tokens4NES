; =============================================================================
; ricohlm CRC-16/CCITT Kernel (100% 6502 Assembly)
; =============================================================================
; Polynomial $1021, initial value $FFFF, MSB-first.
; Matches tools/convert/convert.py::crc16_ccitt and int_ref.py bit for bit.
; =============================================================================

crc16_init:
    lda #$FF
    sta ZP_CRC_LO
    sta ZP_CRC_HI
    rts

; Update ZP_CRC_LO:HI with byte in A. Clobbers A, X.
crc16_update_byte:
    eor ZP_CRC_HI
    sta ZP_CRC_HI
    ldx #8
@bit_loop:
    asl ZP_CRC_LO
    rol ZP_CRC_HI
    bcc @no_xor
    lda ZP_CRC_HI
    eor #$10
    sta ZP_CRC_HI
    lda ZP_CRC_LO
    eor #$21
    sta ZP_CRC_LO
@no_xor:
    dex
    bne @bit_loop
    rts

; Update CRC-16 with 16-bit token ID (lo in A, hi in Y)
crc16_update_token:
    sty ZP_T0
    jsr crc16_update_byte
    lda ZP_T0
    jmp crc16_update_byte
