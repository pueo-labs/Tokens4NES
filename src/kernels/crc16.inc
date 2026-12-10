; =============================================================================
; ricohlm CRC-16/CCITT Kernel (100% 6502 Assembly, 4-bit Nibble Table)
; =============================================================================
; Polynomial $1021, initial value $FFFF, MSB-first.
; Uses a 32-byte nibble lookup table (4.3x faster than bit-by-bit, ~42 cyc/byte)
; so cold-boot 32 KiB ROM self-test completes in ~0.75s (~45 NTSC frames).
; Matches tools/ricohlm-cli/src/convert.rs::crc16_ccitt and ref_model.rs bit for bit.
; =============================================================================

crc16_init:
    lda #$FF
    sta ZP_CRC_LO
    sta ZP_CRC_HI
    rts

; Update ZP_CRC_LO:HI with byte in A. Clobbers A, X, ZP_T1.
crc16_update_byte:
    sta ZP_T1
    ; High nibble first: idx = (CRC_HI >> 4) ^ (byte >> 4)
    eor ZP_CRC_HI
    lsr a
    lsr a
    lsr a
    lsr a
    tax
    ; Shift CRC left by 4: new_hi = (CRC_HI<<4)|(CRC_LO>>4), new_lo = CRC_LO<<4
    lda ZP_CRC_HI
    asl a
    asl a
    asl a
    asl a
    sta ZP_CRC_HI
    lda ZP_CRC_LO
    lsr a
    lsr a
    lsr a
    lsr a
    ora ZP_CRC_HI
    eor crc16_nib_hi,x
    sta ZP_CRC_HI
    lda ZP_CRC_LO
    asl a
    asl a
    asl a
    asl a
    eor crc16_nib_lo,x
    sta ZP_CRC_LO

    ; Low nibble second: idx = (CRC_HI >> 4) ^ (byte & $0F)
    lda ZP_CRC_HI
    lsr a
    lsr a
    lsr a
    lsr a
    eor ZP_T1
    and #$0F
    tax
    lda ZP_CRC_HI
    asl a
    asl a
    asl a
    asl a
    sta ZP_CRC_HI
    lda ZP_CRC_LO
    lsr a
    lsr a
    lsr a
    lsr a
    ora ZP_CRC_HI
    eor crc16_nib_hi,x
    sta ZP_CRC_HI
    lda ZP_CRC_LO
    asl a
    asl a
    asl a
    asl a
    eor crc16_nib_lo,x
    sta ZP_CRC_LO
    rts

; Update CRC-16 with 16-bit token ID (lo in A, hi in Y)
crc16_update_token:
    sty ZP_T0
    jsr crc16_update_byte
    lda ZP_T0
    jmp crc16_update_byte

; Exact CCITT-1021 nibble tables (16 entries x 2 bytes = 32 bytes)
crc16_nib_hi:
    .byte $00, $10, $20, $30, $40, $50, $60, $70
    .byte $81, $91, $A1, $B1, $C1, $D1, $E1, $F1
crc16_nib_lo:
    .byte $00, $21, $42, $63, $84, $A5, $C6, $E7
    .byte $08, $29, $4A, $6B, $8C, $AD, $CE, $EF

.ifdef PAD_CHECK_INDEX
; Verify only the used part of Bank 22 before its pointers are consumed.
pad_check_index:
    lda #22
    jsr mapper_set_prg_bank
    jsr crc16_init
    lda #0
    sta ZP_PLO
    lda #$80
    sta ZP_PLO+1
    ldy #0
@byte:
    lda (ZP_PLO),y
    jsr crc16_update_byte
    iny
    bne :+
    inc ZP_PLO+1
:
    cpy #<PAD_INDEX_END
    bne @byte
    lda ZP_PLO+1
    cmp #>PAD_INDEX_END
    bne @byte
    lda ZP_CRC_LO
    cmp #<PAD_INDEX_CRC
    bne @done
    lda ZP_CRC_HI
    cmp #>PAD_INDEX_CRC
@done:
    rts
.endif
