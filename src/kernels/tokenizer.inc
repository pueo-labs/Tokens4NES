; =============================================================================
; Tokens4NES On-ROM tok512 BPE Tokenizer & Decoder (100% 6502 Assembly)
; =============================================================================
; Reads packed tok512 vocabulary directly from PRG-ROM Bank 20 ($8000-$BFFF):
;   $8000-$81FF : offsets_lo[512]
;   $8200-$83FF : offsets_hi[512]
;   $8400-$85FF : lengths[512]
;   $8600-$89FF : scores_q4[512] (int16 little-endian, for BPE merge priority)
;   $8A00+      : concatenated UTF-8/ASCII token string pool (TOK_POOL_OFFSET = $0A00)
;
; Routines:
;   - tok_decode_to_ring: decode token ZP_CUR_TOK_L:H (with ZP_TOK_PREV_L:H)
;                         and push printable ASCII characters into RAM_UI_RING!
;   - tok_decode_to_buf : decode token A(lo):X(hi) into PRG_TOK_BUF (NUL-term)
;                         for Model Inspector top-4 token labels!
; =============================================================================

TOK_OFF_LO = $8000
TOK_OFF_HI = $8200
TOK_LEN_TB = $8400
TOK_POOL   = $8000 + TOK_POOL_OFFSET

; Push byte A into lock-free RAM_UI_RING (64 bytes, producer=main, consumer=NMI)
ui_ring_push:
    ldx ZP_RING_HEAD
    sta RAM_UI_RING,x
    inx
    txa
    and #$3F
    sta ZP_RING_HEAD
    rts

; Decode token ID (A=lo, X=hi) into PRG_TOK_BUF (NUL-terminated, max 16 chars)
; Caller must have PRG-RAM Bank 0 mapped; switches PRG-ROM to Bank 20!
tok_decode_to_buf:
    sta ZP_T0
    stx ZP_T1
    lda #20
    jsr mapper_set_prg_bank

    lda ZP_T0
    sta ZP_PLO
    lda ZP_T1
    clc
    adc #>TOK_OFF_LO
    sta ZP_PLO+1
    ldy #0
    lda (ZP_PLO),y
    sta ZP_WPTR                     ; pool offset lo

    lda ZP_T1
    clc
    adc #>TOK_OFF_HI
    sta ZP_PLO+1
    lda (ZP_PLO),y
    sta ZP_WPTR+1                   ; pool offset hi

    lda ZP_T1
    clc
    adc #>TOK_LEN_TB
    sta ZP_PLO+1
    lda (ZP_PLO),y                  ; token length
    cmp #16
    bcc :+
    lda #15
:
    sta ZP_CNT

    ; ZP_WPTR += TOK_POOL
    clc
    lda ZP_WPTR
    adc #<TOK_POOL
    sta ZP_WPTR
    lda ZP_WPTR+1
    adc #>TOK_POOL
    sta ZP_WPTR+1

    ldy #0
@cp:
    cpy ZP_CNT
    beq @term
    lda (ZP_WPTR),y
    ; Clamp non-printable bytes to space
    cmp #$20
    bcc @sp
    cmp #$7F
    bcc @ok
@sp:
    lda #' '
@ok:
    sta PRG_TOK_BUF,y
    iny
    jmp @cp
@term:
    lda #0
    sta PRG_TOK_BUF,y
    cpy #6
    bne @decoded
    lda PRG_TOK_BUF
    cmp #'<'
    bne @decoded
    lda PRG_TOK_BUF+1
    cmp #'0'
    bne @decoded
    lda PRG_TOK_BUF+2
    cmp #'x'
    bne @decoded
    lda PRG_TOK_BUF+5
    cmp #'>'
    bne @decoded
    lda PRG_TOK_BUF+3
    jsr tok_hex_nibble
    bcs @decoded
    asl a
    asl a
    asl a
    asl a
    sta ZP_T0
    lda PRG_TOK_BUF+4
    jsr tok_hex_nibble
    bcs @decoded
    ora ZP_T0
    cmp #$20
    bcc @blank
    cmp #$7F
    bcc @byte
@blank:
    lda #' '
@byte:
    sta PRG_TOK_BUF
    lda #0
    sta PRG_TOK_BUF+1
@decoded:
    lda #0
    rts

tok_hex_nibble:
    cmp #'0'
    bcc @invalid
    cmp #'9'+1
    bcc @digit
    and #$DF
    cmp #'A'
    bcc @invalid
    cmp #'F'+1
    bcs @invalid
    sec
    sbc #'A'-10
    clc
    rts
@digit:
    sec
    sbc #'0'
    clc
    rts
@invalid:
    sec
    rts

; Decode emitted token ZP_BEST_ID_L:H into RAM_UI_RING (with SentencePiece BOS space strip)
tok_emit_to_ring:
    ; Skip BOS (1) and EOS (2) display
    lda ZP_BEST_ID_H
    bne @do_dec
    lda ZP_BEST_ID_L
    cmp #1
    beq @done
    cmp #2
    beq @done
@do_dec:
    lda ZP_BEST_ID_L
    ldx ZP_BEST_ID_H
    jsr tok_decode_to_buf
    ; If prev token == 1 (BOS) and first char == ' ', strip leading space
    ldy #0
    lda ZP_TOK_PREV_H
    bne @push_lp
    lda ZP_TOK_PREV_L
    cmp #1
    bne @push_lp
    lda PRG_TOK_BUF
    cmp #' '
    bne @push_lp
    iny
@push_lp:
    lda PRG_TOK_BUF,y
    beq @done
    jsr ui_ring_push
    iny
    jmp @push_lp
@done:
    rts
