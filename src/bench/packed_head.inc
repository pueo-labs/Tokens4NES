.include "src/zp_defs.inc"
.if MMC5_PROFILE
    .include "src/mapper_mmc5.inc"
.else
    .include "src/mapper_sxrom.inc"
.endif
.include "src/bench/ternary_row.inc"
.if USE_LOOKUP
    .include "src/bench/ternary_lookup.inc"
.endif
activation: .incbin "tables/activation.bin"
extension: .incbin "tables/sign.bin"
reset:
    sei
    cld
    ldx #$ff
    txs
    lda #0
    sta $4f
    jsr mapper_init
    lda #0
    sta DEST
    lda #$60
    sta DEST+1
.if USE_LOOKUP
    jsr build_lookup
.endif
.repeat BANK_COUNT, bank
    lda #bank
    jsr mapper_set_prg_bank
    lda #0
    sta PTR
    lda #$80
    sta PTR+1
    .if bank = BANK_COUNT-1
        .repeat LAST_ROWS
            .if USE_LOOKUP
                jsr dot_row_lookup
            .else
                jsr dot_row
            .endif
        .endrepeat
    .else
        .repeat BANK_ROWS
            .if USE_LOOKUP
                jsr dot_row_lookup
            .else
                jsr dot_row
            .endif
        .endrepeat
    .endif
.endrepeat
    lda #$ff
    sta $4f
halt: jmp halt
irq: rti
