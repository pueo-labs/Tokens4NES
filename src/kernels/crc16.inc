; =============================================================================
; Tokens4NES CRC-16/CCITT Kernel (100% 6502 Assembly, byte-wise, no tables)
; =============================================================================
; Polynomial $1021, initial value $FFFF, MSB-first.
; Byte-wise identity: with t = CRC_HI ^ byte and x = t ^ (t >> 4),
;   CRC' = (CRC << 8) ^ (x << 12) ^ (x << 5) ^ x   (16-bit), which gives
;   HI'  = CRC_LO ^ ((x << 4) & $FF) ^ (x >> 3)
;   LO'  = ((x << 5) & $FF) ^ x
; crc16_update_byte costs 73 cycles including JSR/RTS. crc16_pages inlines the
; same steps at 71 cycles per byte, so the cold-boot check of two 16 KiB banks
; takes about 2.3 M cycles. T0 checks both entries against
; tools/tokens4nes-cli/src/convert.rs::crc16_ccitt.
; =============================================================================

crc16_init:
    lda #$FF
    sta ZP_CRC_LO
    sta ZP_CRC_HI
    rts

; Update ZP_CRC_LO:HI with byte in A. Clobbers A, X, ZP_T1. Preserves Y, ZP_T0.
crc16_update_byte:
    eor ZP_CRC_HI
    sta ZP_T1
    lsr a
    lsr a
    lsr a
    lsr a
    eor ZP_T1
    sta ZP_T1                       ; x
    lsr a
    lsr a
    lsr a                           ; x >> 3
    eor ZP_CRC_LO
    sta ZP_CRC_HI
    lda ZP_T1
    asl a
    asl a
    asl a
    asl a                           ; (x << 4) & $FF
    tax
    eor ZP_CRC_HI
    sta ZP_CRC_HI
    txa
    asl a                           ; (x << 5) & $FF
    eor ZP_T1
    sta ZP_CRC_LO
    rts

; Update the CRC over X whole pages starting at the page-aligned ZP_PLO pointer.
; X = 0 means 256 pages. Leaves ZP_PLO+1 one past the last page.
; Clobbers A, X, Y, ZP_T1, ZP_CNT.
crc16_pages:
    stx ZP_CNT
    ldy #0
@byte:
    lda (ZP_PLO),y
    eor ZP_CRC_HI
    sta ZP_T1
    lsr a
    lsr a
    lsr a
    lsr a
    eor ZP_T1
    sta ZP_T1
    lsr a
    lsr a
    lsr a
    eor ZP_CRC_LO
    sta ZP_CRC_HI
    lda ZP_T1
    asl a
    asl a
    asl a
    asl a
    tax
    eor ZP_CRC_HI
    sta ZP_CRC_HI
    txa
    asl a
    eor ZP_T1
    sta ZP_CRC_LO
    iny
    bne @byte
    inc ZP_PLO+1
    dec ZP_CNT
    bne @byte
    rts

; Update CRC-16 with 16-bit token ID (lo in A, hi in Y)
crc16_update_token:
    sty ZP_T0
    jsr crc16_update_byte
    lda ZP_T0
    jmp crc16_update_byte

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
