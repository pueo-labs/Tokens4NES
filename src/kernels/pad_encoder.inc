; Ranked tok512 merges for a pad-authored ASCII prompt.
; Caller supplies a leading space followed by up to 30 bytes in PAD_BYTES.
; PAD_IDS is both high-byte scratch and the final little-endian token array.
; Bank 22 contains the byte lookup and merge index. No NMI mapper access.
pad_encode:
    lda ZP_SELFTEST
    cmp #1
    beq :+
    lda #1
    sta PAD_COUNT
    jmp @bos
:
    ; Split low/high IDs across the input and output buffers while merging.
    ; The final backward expansion into the output buffer tolerates overlap.
    lda #22
    jsr mapper_set_prg_bank
    ldx #0
    lda PAD_LENGTH
    cmp #1
    bne @prefix
    stx PAD_LENGTH                  ; empty user and system prompt: BOS only
    jmp @emit
@prefix:
    lda $8601                       ; omit dummy prefix if custom vocabulary lacks space
    bne @bytes
    dec PAD_LENGTH
@drop_prefix:
    lda PAD_BYTES+1,x
    sta PAD_BYTES,x
    inx
    cpx PAD_LENGTH
    bcc @drop_prefix
    ldx #0
@bytes:
    ldy PAD_BYTES,x
    lda $8000,y
    sta PAD_BYTES,x
    lda $8100,y
    sta PAD_IDS,x
    inx
    cpx PAD_LENGTH
    bcc @bytes
@scan:
    lda #0
    sta PAD_RANK_LO
    sta PAD_RANK_HI
    ldx #0
@pair:
    inx
    cpx PAD_LENGTH
    bcs @select
    ldy PAD_BYTES-1,x
    lda PAD_IDS-1,x
    beq @low_page
    lda $8300,y
    sta ZP_XPTR
    lda $8500,y
    jmp @row
@low_page:
    lda $8200,y
    sta ZP_XPTR
    lda $8400,y
@row:
    sta ZP_XPTR+1
@candidate:
    ldy #0
    lda (ZP_XPTR),y
    cmp #$FF
    beq @pair
    cmp PAD_IDS,x
    bne @advance
    iny
    lda (ZP_XPTR),y
    cmp PAD_BYTES,x
    bne @advance
    ldy #5
    lda (ZP_XPTR),y
    cmp PAD_RANK_HI
    bcc @pair
    bne @take
    dey
    lda (ZP_XPTR),y
    cmp PAD_RANK_LO
    bcc @pair
    beq @pair                       ; keep leftmost pair when priorities tie
@take:
    ldy #2
    lda (ZP_XPTR),y
    sta PAD_RESULT_LO
    iny
    lda (ZP_XPTR),y
    sta PAD_RESULT_HI
    iny
    lda (ZP_XPTR),y
    sta PAD_RANK_LO
    iny
    lda (ZP_XPTR),y
    sta PAD_RANK_HI
    stx PAD_PAIR
    jmp @pair
@advance:
    lda ZP_XPTR
    clc
    adc #6
    sta ZP_XPTR
    bcc @candidate
    inc ZP_XPTR+1
    jmp @candidate
@select:
    lda PAD_RANK_LO
    ora PAD_RANK_HI
    beq @emit
    ldx PAD_PAIR
    lda PAD_RESULT_LO
    sta PAD_BYTES-1,x
    lda PAD_RESULT_HI
    sta PAD_IDS-1,x
    dec PAD_LENGTH
@shift:
    cpx PAD_LENGTH
    bcs @rescan
    lda PAD_BYTES+1,x
    sta PAD_BYTES,x
    lda PAD_IDS+1,x
    sta PAD_IDS,x
    inx
    jmp @shift
@rescan:
    jmp @scan
@emit:
    ldx PAD_LENGTH
    cpx #20
    bcc :+
    ldx #19                         ; reserve one position for BOS
:
    txa
    clc
    adc #1
    sta PAD_COUNT
    txa
    asl a
    tay
@expand:
    cpx #0
    beq @bos
    dex
    lda PAD_IDS,x
    sta PAD_IDS+1,y
    lda PAD_BYTES,x
    sta PAD_IDS,y
    dey
    dey
    jmp @expand
@bos:
    lda #1
    sta PAD_IDS
    lda #0
    sta PAD_IDS+1
    rts
