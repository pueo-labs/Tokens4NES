; The caller has admitted a fresh job and latched the request ID. Restore
; only the immutable leading tokens. The final prompt token produces logits.
.include "tables/prefix.inc"
.assert PREFIX_ROWS > 0 .and PREFIX_ROWS <= 12, error, "prefix must fit RAM bank zero"
.assert PREFIX_MODEL = TABLE_MASTER_CRC16, error, "prefix table identity mismatch"
prefix_restore:
    lda ZP_RT_ACT_PLEN
    cmp #PREFIX_ROWS+1
    bcc @skip
    ldy #0
@match:
    lda (ZP_RT_ACT_PTR),y
    cmp prefix_words,y
    bne @skip
    iny
    cpy #PREFIX_ROWS*2
    bne @match

    lda ZP_PRG_BANK
    pha
    lda #23
    jsr mapper_set_prg_bank
    lda #0
    jsr mapper_set_ram_bank
    jsr crc16_init
    ldy #0
    .repeat (PREFIX_ROWS*340)/256, page
:
        lda $8000+page*256,y
        sta $7000+page*256,y
        jsr crc16_update_byte
        iny
        bne :-
    .endrepeat
    .if (PREFIX_ROWS*340) .mod 256
@tail:
        lda $8000+((PREFIX_ROWS*340) & $FF00),y
        sta $7000+((PREFIX_ROWS*340) & $FF00),y
        jsr crc16_update_byte
        iny
        cpy #<(PREFIX_ROWS*340)
        bne @tail
    .endif
    pla
    jsr mapper_set_prg_bank
    ; Position zero is the fail-safe. Normal prefill overwrites all scratch
    ; rows before reading them. Never publish a partial or cancelled copy.
    lda ZP_RT_CANCEL_REQ
    bne @finish
    lda ZP_CRC_LO
    cmp #<PREFIX_CHECK
    bne @finish
    lda ZP_CRC_HI
    cmp #>PREFIX_CHECK
    bne @finish
    lda #PREFIX_ROWS
    sta ZP_POS
@finish:
    jmp crc16_init
@skip:
    rts
