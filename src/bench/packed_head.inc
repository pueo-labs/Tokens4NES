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
.if MEASURE_PHASES
    lda #1
    sta ZP_PHASE
.endif
    jsr build_lookup
.if MEASURE_PHASES
    lda #2
    sta ZP_PHASE
.endif
.endif
.if GROUP_MAJOR
    .if BANK_COUNT = 1
        lda #0
        jsr mapper_set_prg_bank
        .repeat CHUNK_COUNT, chunk
            dot_chunk_gm $8000 + chunk * CHUNK_BYTES, CHUNK_ROWS
        .endrepeat
    .else
        .repeat BANK_COUNT, bank
            lda #bank
            jsr mapper_set_prg_bank
            jsr dot_chunk_gm_bank
        .endrepeat
    .endif
.else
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
.endif
.if MEASURE_PHASES
    lda #3
    sta ZP_PHASE
.endif
    lda #$ff
    sta $4f
halt: jmp halt
.if GROUP_MAJOR .and (BANK_COUNT > 1)
dot_chunk_gm_bank:
    dot_chunk_gm $8000, CHUNK_ROWS
    rts
.endif
irq: rti
