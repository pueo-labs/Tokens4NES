; =============================================================================
; Typed Fact Ledger Fixed-Bank Trampoline & Dual-Mapper Harness (#150)
; =============================================================================
; Fixed-bank overhead is bounded to the small trampoline + mapper helpers
; between fl_trampoline_start and fl_trampoline_end (< 128 bytes).
; All gallery + ledger + card compiler code lives in switchable BANK01.
; =============================================================================

PPUCTRL   = $2000
PPUMASK   = $2001
PPUSTATUS = $2002

FL_PRG_BANK   = 1
FL_RAM_BANK   = 3

; Fixed-bank zero page (disjoint from SV_ZP $20-$27 and FL_ZP $28-$2F)
ZP_PRG_BANK   = $10
ZP_KV_BANK    = $11
ZP_TMP_BANK   = $12
ZP_OP_SAVE    = $13
ZP_PASS0      = $14
ZP_PASS1      = $15
ZP_LOOP_I     = $16
ZP_PTR_LO     = $17
ZP_PTR_HI     = $18

; Mirror of ledger RAM addresses for the caller
H_IO_KEY      = $0300
H_IO_SCOPE    = $0301
H_IO_TYPE     = $0302
H_IO_FLAGS    = $0303
H_IO_SOURCE   = $0304
H_IO_LEN      = $0305
H_IO_VAL      = $0306
H_ERR         = $0320
H_REV         = $0321
H_FOUND_SLOT  = $0322
H_FOUND_SEQ   = $0323
H_STRICT_CAP  = $0324
H_LAST_SEQ    = $0325
H_DAMAGED_CNT = $0326
H_CARD_LEN    = $0327
H_SHARE_DST   = $032F

H_QKEY        = $2C
H_QSCOPE      = $2D

H_CARD_BUF    = $0400
H_CYCLE_MARK  = $05F0               ; watched by host emulator for exact cycle timing

; Receipt in PRG-RAM Bank 0 (disjoint from Bank 3 gallery)
H_MODE_ADDR   = $6F00               ; input mode byte pre-seeded in bank 0
H_RECEIPT     = $6000
H_CARD1_OUT   = $6100
H_CARD2_OUT   = $6180
H_CARD3_OUT   = $6200

; =============================================================================
; FIXED-BANK TRAMPOLINE & MAPPER HELPERS (measured directly in ld65 .map)
; =============================================================================
fl_trampoline_start:

; Call BANK01 ledger op in A (0=write, 1=resolve, 2=clear, 3=share, 4=compile, 5=verify).
fl_call_bank:
    sta ZP_OP_SAVE
    lda ZP_PRG_BANK
    pha
    lda #FL_PRG_BANK
    jsr h_set_prg_bank
    lda ZP_OP_SAVE
    jsr $8000                       ; fl_bank_dispatch in BANK01
    sta ZP_OP_SAVE
    pla
    jsr h_set_prg_bank
    lda ZP_OP_SAVE
    rts

.ifdef USE_MMC5
sv_map_read:
    lda #FL_RAM_BANK
    sta $5113                       ; select PRG-RAM bank 3; writes stay locked
    rts

sv_map_write:
    lda #FL_RAM_BANK
    sta $5113                       ; select PRG-RAM bank 3
    lda #$02
    sta $5102                       ; unlock EWROM PRG-RAM writes only around save
    lda #$01
    sta $5103
    rts

sv_unmap:
    lda #$00
    sta $5102                       ; immediately lock PRG-RAM writes
    sta $5103
    sta $5113                       ; return to bank 0
    rts

h_set_prg_bank:
    sta ZP_PRG_BANK
    asl a
    ora #$80
    sta $5115
    rts
.else
sv_map_read:
sv_map_write:
    txa
    pha
    lda #FL_RAM_BANK
    sta ZP_KV_BANK
    jsr h_mmc1_chr0
    lda ZP_PRG_BANK
    and #$0F                        ; bit 4 = 0 -> enable PRG-RAM
    jsr h_mmc1_prg
    pla
    tax
    rts

sv_unmap:
    txa
    pha
    lda #0
    sta ZP_KV_BANK
    jsr h_mmc1_chr0
    lda ZP_PRG_BANK
    and #$0F
    ora #$10                        ; bit 4 = 1 -> MMC1B PRG-RAM disable
    jsr h_mmc1_prg
    pla
    tax
    rts

h_set_prg_bank:
    sta ZP_PRG_BANK
    and #$0F
    ora #$10                        ; keep PRG-RAM disabled across bank switch
    jmp h_mmc1_prg

h_mmc1_chr0:
    lda ZP_KV_BANK
    asl a
    asl a
    sta $A000
    lsr a
    sta $A000
    lsr a
    sta $A000
    lsr a
    sta $A000
    lsr a
    sta $A000
    rts

h_mmc1_prg:
    sta $E000
    lsr a
    sta $E000
    lsr a
    sta $E000
    lsr a
    sta $E000
    lsr a
    sta $E000
    rts
.endif

fl_trampoline_end:

; =============================================================================
; HARNESS BOOT & MODE DISPATCH (not part of the reusable fixed-bank cost)
; =============================================================================
h_map_bank0_rw:
.ifdef USE_MMC5
    lda #$00
    sta $5113
    lda #$02
    sta $5102
    lda #$01
    sta $5103
    rts
.else
    lda #0
    sta ZP_KV_BANK
    jsr h_mmc1_chr0
    lda ZP_PRG_BANK
    and #$0F
    jmp h_mmc1_prg
.endif

reset_handler:
    sei
    cld
    ldx #$40
    stx $4017
    ldx #$FF
    txs
    inx
    stx PPUCTRL
    stx PPUMASK
    stx $4010
    bit PPUSTATUS
@v1:
    bit PPUSTATUS
    bpl @v1
    lda #$00
    tax
@zr:
    sta $0000,x
    sta $0200,x
    sta $0300,x
    sta $0400,x
    sta $0500,x
    sta $0600,x
    sta $0700,x
    inx
    bne @zr
@v2:
    bit PPUSTATUS
    bpl @v2

.ifdef USE_MMC5
    lda #$01
    sta $5100
    lda #$00
    sta $5102
    sta $5103
    sta $5113
    lda #$80
    sta $5115
    lda #$FF
    sta $5117
.else
    lda #$80
    sta $8000
    lda #$0F
    sta $8000
    lsr a
    sta $8000
    lsr a
    sta $8000
    lsr a
    sta $8000
    lsr a
    sta $8000
    lda #$00
    sta ZP_PRG_BANK
    sta ZP_KV_BANK
    jsr sv_unmap
.endif

    ; Read test mode from PRG-RAM Bank 0 ($6F00), then re-lock PRG-RAM.
    jsr h_map_bank0_rw
    lda H_MODE_ADDR
    pha
    jsr sv_unmap
    pla
    cmp #1
    bne :+
    jmp run_mode_1
:
    cmp #2
    bne :+
    jmp run_mode_2
:
    cmp #3
    bne :+
    jmp run_mode_3
:
    jmp run_mode_0

; Helper: copy NUL-terminated ASCII at (ZP_PTR_LO/HI) into H_IO_VAL and set H_IO_LEN.
h_load_str:
    ldy #0
@lp:
    lda (ZP_PTR_LO),y
    beq @dn
    sta H_IO_VAL,y
    iny
    bne @lp
@dn:
    sty H_IO_LEN
    rts

; Helper: compare H_IO_VAL[0..H_IO_LEN] against NUL-terminated string at ZP_PTR.
; Returns Z=1 if exact match.
h_cmp_str:
    ldy #0
@lp:
    lda (ZP_PTR_LO),y
    beq @end
    cpy H_IO_LEN
    beq @ne
    cmp H_IO_VAL,y
    bne @ne
    iny
    bne @lp
@end:
    cpy H_IO_LEN
    rts
@ne:
    lda #1
    rts

; Helper: copy 128-byte H_CARD_BUF to bank 0 destination (ZP_PTR_LO/HI).
h_export_card:
    jsr h_map_bank0_rw
    ldy #0
@lp:
    lda H_CARD_BUF,y
    sta (ZP_PTR_LO),y
    iny
    cpy #128
    bne @lp
    jmp sv_unmap

; =============================================================================
; MODE 0: Full 10-case scenario matrix + negative controls + cycle markers
; =============================================================================
run_mode_0:
    lda #0
    sta ZP_PASS0
    sta ZP_PASS1

    ; --- Check 0: Save CAT="MISO" in scope 1 (timed fl_write) ---
    lda #1
    sta H_IO_KEY
    sta H_IO_SCOPE
    lda #4                          ; TEXT_ASCII
    sta H_IO_TYPE
    lda #0
    sta H_IO_FLAGS
    lda #1                          ; PLAYER_ACTION
    sta H_IO_SOURCE
    lda #<str_miso
    sta ZP_PTR_LO
    lda #>str_miso
    sta ZP_PTR_HI
    jsr h_load_str
    lda #1
    sta H_CYCLE_MARK                ; start write timing
    lda #0                          ; fl_write
    jsr fl_call_bank
    pha
    lda #2
    sta H_CYCLE_MARK                ; end write timing
    pla
    bne @c0_done
    lda ZP_PASS0
    ora #$01
    sta ZP_PASS0
@c0_done:

    ; --- Check 1: Depth-1 correction CAT="MILO" + timed fl_resolve ---
    lda #1
    sta H_IO_KEY
    sta H_IO_SCOPE
    lda #4
    sta H_IO_TYPE
    lda #0
    sta H_IO_FLAGS
    lda #1
    sta H_IO_SOURCE
    lda #<str_milo
    sta ZP_PTR_LO
    lda #>str_milo
    sta ZP_PTR_HI
    jsr h_load_str
    lda #0
    jsr fl_call_bank
    bne @c1_done
    lda #1
    sta H_QKEY
    sta H_QSCOPE
    lda #3
    sta H_CYCLE_MARK                ; start resolve timing
    lda #1                          ; fl_resolve
    jsr fl_call_bank
    pha
    lda #4
    sta H_CYCLE_MARK                ; end resolve timing
    pla
    bne @c1_done
    lda #<str_milo
    sta ZP_PTR_LO
    lda #>str_milo
    sta ZP_PTR_HI
    jsr h_cmp_str
    bne @c1_done
    lda ZP_PASS0
    ora #$02
    sta ZP_PASS0
@c1_done:

    ; --- Check 2: Depth-2 correction CAT="PIPER" ---
    lda #1
    sta H_IO_KEY
    sta H_IO_SCOPE
    lda #4
    sta H_IO_TYPE
    lda #0
    sta H_IO_FLAGS
    lda #1
    sta H_IO_SOURCE
    lda #<str_piper
    sta ZP_PTR_LO
    lda #>str_piper
    sta ZP_PTR_HI
    jsr h_load_str
    lda #0
    jsr fl_call_bank
    bne @c2_done
    lda #1
    sta H_QKEY
    sta H_QSCOPE
    lda #1
    jsr fl_call_bank
    bne @c2_done
    lda #<str_piper
    sta ZP_PTR_LO
    lda #>str_piper
    sta ZP_PTR_HI
    jsr h_cmp_str
    bne @c2_done
    lda ZP_PASS0
    ora #$04
    sta ZP_PASS0
@c2_done:

    ; --- Check 3: Thread isolation (scope 2 absent, then scope 2="MOSS") ---
    lda #1
    sta H_QKEY
    lda #2
    sta H_QSCOPE
    lda #1
    jsr fl_call_bank
    cmp #4                          ; FL_ERR_NOT_FOUND
    bne @c3_done
    lda #1
    sta H_IO_KEY
    lda #2
    sta H_IO_SCOPE
    lda #4
    sta H_IO_TYPE
    lda #0
    sta H_IO_FLAGS
    lda #1
    sta H_IO_SOURCE
    lda #<str_moss
    sta ZP_PTR_LO
    lda #>str_moss
    sta ZP_PTR_HI
    jsr h_load_str
    lda #0
    jsr fl_call_bank
    bne @c3_done
    ; Confirm scope 1 is still PIPER.
    lda #1
    sta H_QKEY
    sta H_QSCOPE
    lda #1
    jsr fl_call_bank
    bne @c3_done
    lda #<str_piper
    sta ZP_PTR_LO
    lda #>str_piper
    sta ZP_PTR_HI
    jsr h_cmp_str
    bne @c3_done
    lda ZP_PASS0
    ora #$08
    sta ZP_PASS0
@c3_done:

    ; --- Check 4: Share snapshot (1 -> 2), private edit 1="OTTO", 2 keeps "PIPER" ---
    lda #1
    sta H_QKEY
    sta H_QSCOPE
    lda #2
    sta H_SHARE_DST
    lda #3                          ; fl_share
    jsr fl_call_bank
    bne @c4_done
    ; Private edit in scope 1 -> "OTTO"
    lda #1
    sta H_IO_KEY
    sta H_IO_SCOPE
    lda #4
    sta H_IO_TYPE
    lda #0
    sta H_IO_FLAGS
    lda #1
    sta H_IO_SOURCE
    lda #<str_otto
    sta ZP_PTR_LO
    lda #>str_otto
    sta ZP_PTR_HI
    jsr h_load_str
    lda #0
    jsr fl_call_bank
    bne @c4_done
    ; Verify scope 2 still holds "PIPER" with SHARED flag and SHARE_COPY source.
    lda #1
    sta H_QKEY
    lda #2
    sta H_QSCOPE
    lda #1
    jsr fl_call_bank
    bne @c4_done
    lda H_IO_FLAGS
    cmp #$02                        ; FL_FLAG_SHARED
    bne @c4_done
    lda H_IO_SOURCE
    cmp #3                          ; FL_SRC_SHARE
    bne @c4_done
    lda #<str_piper
    sta ZP_PTR_LO
    lda #>str_piper
    sta ZP_PTR_HI
    jsr h_cmp_str
    bne @c4_done
    lda ZP_PASS0
    ora #$10
    sta ZP_PASS0
@c4_done:

    ; --- Check 5: Independent clear (clear 1 -> absent, 2 still PIPER, clear 2 -> absent) ---
    lda #1
    sta H_QKEY
    sta H_QSCOPE
    lda #2                          ; fl_clear
    jsr fl_call_bank
    bne @c5_done
    lda #1
    sta H_QKEY
    sta H_QSCOPE
    lda #1
    jsr fl_call_bank
    cmp #4                          ; FL_ERR_NOT_FOUND
    bne @c5_done
    lda #1
    sta H_QKEY
    lda #2
    sta H_QSCOPE
    lda #1
    jsr fl_call_bank
    bne @c5_done
    lda #1
    sta H_QKEY
    lda #2
    sta H_QSCOPE
    lda #2                          ; fl_clear scope 2
    jsr fl_call_bank
    bne @c5_done
    lda #1
    sta H_QKEY
    lda #2
    sta H_QSCOPE
    lda #1
    jsr fl_call_bank
    cmp #4
    bne @c5_done
    lda ZP_PASS0
    ora #$20
    sta ZP_PASS0
@c5_done:

    ; --- Check 6: Persistent + Session-only + Withheld + Card compile #1 (timed) ---
    ; Persistent CAT="MILO" in scope 1
    lda #1
    sta H_IO_KEY
    sta H_IO_SCOPE
    lda #4
    sta H_IO_TYPE
    lda #0
    sta H_IO_FLAGS
    lda #1
    sta H_IO_SOURCE
    lda #<str_milo
    sta ZP_PTR_LO
    lda #>str_milo
    sta ZP_PTR_HI
    jsr h_load_str
    lda #0
    jsr fl_call_bank
    beq :+
    jmp @c6_done
:
    ; Persistent LAST_CALC=54 in scope 1
    lda #2
    sta H_IO_KEY
    lda #1
    sta H_IO_SCOPE
    lda #1                          ; U8
    sta H_IO_TYPE
    lda #0
    sta H_IO_FLAGS
    lda #2                          ; GAME_RULE
    sta H_IO_SOURCE
    lda #1
    sta H_IO_LEN
    lda #54
    sta H_IO_VAL
    lda #0
    jsr fl_call_bank
    beq :+
    jmp @c6_done
:
    ; Session-only TOPIC=1 in scope 1
    lda #3
    sta H_IO_KEY
    lda #1
    sta H_IO_SCOPE
    lda #1                          ; U8
    sta H_IO_TYPE
    lda #$08                        ; FL_FLAG_SESSION
    sta H_IO_FLAGS
    lda #2                          ; GAME_RULE
    sta H_IO_SOURCE
    lda #1
    sta H_IO_LEN
    lda #1
    sta H_IO_VAL
    lda #0
    jsr fl_call_bank
    bne @c6_done
    ; Withheld CLUE=$03 in scope 1 (must NOT appear in card #1)
    lda #$20
    sta H_IO_KEY
    lda #1
    sta H_IO_SCOPE
    lda #3                          ; MASK8
    sta H_IO_TYPE
    lda #$04                        ; FL_FLAG_WITHHELD
    sta H_IO_FLAGS
    lda #2                          ; GAME_RULE
    sta H_IO_SOURCE
    lda #1
    sta H_IO_LEN
    lda #$03
    sta H_IO_VAL
    lda #0
    jsr fl_call_bank
    bne @c6_done

    ; Compile card #1 for scope 1 (timed)
    lda #1
    sta H_QSCOPE
    lda #5
    sta H_CYCLE_MARK                ; start compile timing
    lda #4                          ; fl_compile_card
    jsr fl_call_bank
    pha
    lda #6
    sta H_CYCLE_MARK                ; end compile timing
    pla
    bne @c6_done
    ; Verify fresh card passes fl_verify_card_fresh
    lda #1
    sta H_QSCOPE
    lda #5                          ; fl_verify_card_fresh
    jsr fl_call_bank
    bne @c6_done
    ; Verify wrong-scope check rejects card #1 as stale!
    lda #2
    sta H_QSCOPE
    lda #5
    jsr fl_call_bank
    cmp #6                          ; FL_ERR_STALE_CARD
    bne @c6_done
    ; Save card #1 to H_CARD1_OUT
    lda #<H_CARD1_OUT
    sta ZP_PTR_LO
    lda #>H_CARD1_OUT
    sta ZP_PTR_HI
    jsr h_export_card
    lda H_CARD_LEN
    pha                             ; save card1_len on stack
    lda ZP_PASS0
    ora #$40
    sta ZP_PASS0
    jmp @c7_start
@c6_done:
    lda #0
    pha

@c7_start:
    ; --- Check 7: Reveal CLUE -> old card fails STALE_CARD, recompile card #2 ---
    lda #$20
    sta H_IO_KEY
    lda #1
    sta H_IO_SCOPE
    lda #3                          ; MASK8
    sta H_IO_TYPE
    lda #0                          ; no longer withheld!
    sta H_IO_FLAGS
    lda #2
    sta H_IO_SOURCE
    lda #1
    sta H_IO_LEN
    lda #$03
    sta H_IO_VAL
    lda #0
    jsr fl_call_bank
    bne @c7_fail
    ; Old card still in H_CARD_BUF MUST now fail fl_verify_card_fresh with STALE_CARD!
    lda #1
    sta H_QSCOPE
    lda #5
    jsr fl_call_bank
    cmp #6                          ; FL_ERR_STALE_CARD
    bne @c7_fail
    ; Recompile card #2 (now includes CLUE=$03)
    lda #1
    sta H_QSCOPE
    lda #4
    jsr fl_call_bank
    bne @c7_fail
    lda #1
    sta H_QSCOPE
    lda #5
    jsr fl_call_bank
    bne @c7_fail
    lda #<H_CARD2_OUT
    sta ZP_PTR_LO
    lda #>H_CARD2_OUT
    sta ZP_PTR_HI
    jsr h_export_card
    lda H_CARD_LEN
    pha                             ; save card2_len
    lda ZP_PASS0
    ora #$80
    sta ZP_PASS0
    jmp @c8_start
@c7_fail:
    lda #0
    pha

@c8_start:
    ; --- Check 8: Low Water multi-consumer facts in scope 0 -> card #3 ---
    ; GATE=1, LAMP=1, WITNESS=$07, PROMISE=1
    lda #$10
    sta H_IO_KEY
    lda #0
    sta H_IO_SCOPE
    lda #1
    sta H_IO_TYPE
    lda #0
    sta H_IO_FLAGS
    lda #1
    sta H_IO_SOURCE
    lda #1
    sta H_IO_LEN
    lda #1
    sta H_IO_VAL
    lda #0
    jsr fl_call_bank
    bne @c8_fail

    lda #$11
    sta H_IO_KEY
    lda #0
    jsr fl_call_bank
    bne @c8_fail

    lda #$12
    sta H_IO_KEY
    lda #3                          ; MASK8
    sta H_IO_TYPE
    lda #2                          ; GAME_RULE
    sta H_IO_SOURCE
    lda #$07
    sta H_IO_VAL
    lda #0
    jsr fl_call_bank
    bne @c8_fail

    lda #$13
    sta H_IO_KEY
    lda #1                          ; U8
    sta H_IO_TYPE
    lda #1                          ; PLAYER_ACTION
    sta H_IO_SOURCE
    lda #1
    sta H_IO_VAL
    lda #0
    jsr fl_call_bank
    bne @c8_fail

    lda #0
    sta H_QSCOPE
    lda #4                          ; compile scope 0 card
    jsr fl_call_bank
    bne @c8_fail
    lda #<H_CARD3_OUT
    sta ZP_PTR_LO
    lda #>H_CARD3_OUT
    sta ZP_PTR_HI
    jsr h_export_card
    lda H_CARD_LEN
    pha                             ; save card3_len
    lda ZP_PASS1
    ora #$01
    sta ZP_PASS1
    jmp @c9_start
@c8_fail:
    lda #0
    pha

@c9_start:
    ; --- Check 9..14: Negative controls on 6502 ---
    ; Check 9 (bit 1): key = 0 -> MALFORMED
    lda #0
    sta H_IO_KEY
    lda #1
    sta H_IO_SCOPE
    sta H_IO_TYPE
    sta H_IO_SOURCE
    sta H_IO_LEN
    lda #0
    sta H_IO_FLAGS
    lda #0
    jsr fl_call_bank
    cmp #1                          ; FL_ERR_MALFORMED
    bne @c10
    lda ZP_PASS1
    ora #$02
    sta ZP_PASS1

@c10:
    ; Check 10 (bit 2): invalid fact_type = 5 -> MALFORMED
    lda #5
    sta H_IO_KEY
    sta H_IO_TYPE
    lda #0
    jsr fl_call_bank
    cmp #1
    bne @c11
    lda ZP_PASS1
    ora #$04
    sta ZP_PASS1

@c11:
    ; Check 11 (bit 3): forbidden model source = 4 -> MALFORMED
    lda #1
    sta H_IO_TYPE
    lda #4
    sta H_IO_SOURCE
    lda #0
    jsr fl_call_bank
    cmp #1
    bne @c12
    lda ZP_PASS1
    ora #$08
    sta ZP_PASS1

@c12:
    ; Check 12 (bit 4): reserved flag bit $80 -> MALFORMED
    lda #1
    sta H_IO_SOURCE
    lda #$80
    sta H_IO_FLAGS
    lda #0
    jsr fl_call_bank
    cmp #1
    bne @c13
    lda ZP_PASS1
    ora #$10
    sta ZP_PASS1

@c13:
    ; Check 13 (bit 5): non-ASCII $FF in TEXT_ASCII + payload overflow len=27
    lda #4                          ; TEXT_ASCII
    sta H_IO_TYPE
    lda #0
    sta H_IO_FLAGS
    lda #1
    sta H_IO_LEN
    lda #$FF
    sta H_IO_VAL
    lda #0
    jsr fl_call_bank
    cmp #1                          ; MALFORMED
    bne @c14
    lda #27                         ; > 26 max val
    sta H_IO_LEN
    lda #'A'
    sta H_IO_VAL
    lda #0
    jsr fl_call_bank
    cmp #2                          ; FL_ERR_OVERFLOW
    bne @c14
    lda ZP_PASS1
    ora #$20
    sta ZP_PASS1

@c14:
    ; Check 14 (bit 6): Card entry overflow (> 8 visible facts in scope 3)
    lda #1
    sta ZP_LOOP_I
@ovf_lp:
    lda ZP_LOOP_I
    sta H_IO_KEY
    lda #3
    sta H_IO_SCOPE
    lda #1                          ; U8
    sta H_IO_TYPE
    lda #0
    sta H_IO_FLAGS
    lda #2                          ; GAME_RULE
    sta H_IO_SOURCE
    lda #1
    sta H_IO_LEN
    lda ZP_LOOP_I
    sta H_IO_VAL
    lda #0
    jsr fl_call_bank
    bne @c15
    inc ZP_LOOP_I
    lda ZP_LOOP_I
    cmp #10                         ; write keys 1..9 (9 > 8 max card entries)
    bne @ovf_lp
    lda #3
    sta H_QSCOPE
    lda #4                          ; fl_compile_card -> must fail CARD_OVERFLOW (5)
    jsr fl_call_bank
    cmp #5
    bne @c15
    lda ZP_PASS1
    ora #$40
    sta ZP_PASS1

@c15:
    ; Check 15 (bit 7): Corrupt card CRC rejected by fl_verify_card_fresh!
    lda #0
    sta H_QSCOPE
    lda #4                          ; compile valid scope 0 card
    jsr fl_call_bank
    bne @write_r0
    lda H_CARD_BUF+10               ; flip one bit in card payload
    eor #$01
    sta H_CARD_BUF+10
    lda #0
    sta H_QSCOPE
    lda #5                          ; fl_verify_card_fresh -> MALFORMED (1)
    jsr fl_call_bank
    cmp #1
    bne @write_r0
    lda ZP_PASS1
    ora #$80
    sta ZP_PASS1

@write_r0:
    pla                             ; card3_len
    sta ZP_TMP_BANK
    pla                             ; card2_len
    sta ZP_LOOP_I
    pla                             ; card1_len
    pha
    jsr h_map_bank0_rw
    lda #0
    sta H_RECEIPT+4                 ; mode = 0
    pla
    sta H_RECEIPT+11                ; card1_len
    lda ZP_LOOP_I
    sta H_RECEIPT+12                ; card2_len
    lda ZP_TMP_BANK
    sta H_RECEIPT+13                ; card3_len
    jmp finish_receipt

; =============================================================================
; MODE 1: Cold-reset / power-cut read-only recovery check
; =============================================================================
run_mode_1:
    lda #0
    sta ZP_PASS0
    sta ZP_PASS1

    ; Resolve persistent CAT (key=1, scope=1)
    lda #1
    sta H_QKEY
    sta H_QSCOPE
    lda #1                          ; fl_resolve
    jsr fl_call_bank
    sta ZP_PASS0                    ; cat resolve status
    lda H_IO_LEN
    pha
    ; Copy resolved CAT value into Bank 0 receipt $6012..$602B
    jsr h_map_bank0_rw
    ldx #0
@cp_cat:
    cpx #26
    beq @cp_cat_dn
    lda H_IO_VAL,x
    sta H_RECEIPT+$12,x
    inx
    bne @cp_cat
@cp_cat_dn:
    jsr sv_unmap

    ; Resolve persistent LAST_CALC (key=2, scope=1)
    lda #2
    sta H_QKEY
    lda #1
    sta H_QSCOPE
    lda #1
    jsr fl_call_bank
    bne @no_calc
    lda H_IO_VAL
    jmp @got_calc
@no_calc:
    lda #$FF
@got_calc:
    pha

    ; Resolve session-only TOPIC (key=3, scope=1) -> must be NOT_FOUND after reset!
    lda #3
    sta H_QKEY
    lda #1
    sta H_QSCOPE
    lda #1
    jsr fl_call_bank
    pha

    ; Compile scope 1 card after cold boot (session-only must be absent)
    lda #1
    sta H_QSCOPE
    lda #4
    jsr fl_call_bank
    lda #<H_CARD1_OUT
    sta ZP_PTR_LO
    lda #>H_CARD1_OUT
    sta ZP_PTR_HI
    jsr h_export_card

    jsr h_map_bank0_rw
    lda #1
    sta H_RECEIPT+4                 ; mode = 1
    lda H_CARD_LEN
    sta H_RECEIPT+11
    pla                             ; topic status
    sta H_RECEIPT+16
    pla                             ; last_calc value
    sta H_RECEIPT+15
    pla                             ; cat len
    sta H_RECEIPT+14
    lda ZP_PASS0
    sta H_RECEIPT+17                ; cat status
    jmp finish_receipt

; =============================================================================
; MODE 2: Single persistent update CAT="MILO" (for every-store power-cut sweep)
; =============================================================================
run_mode_2:
    lda #0
    sta ZP_PASS0
    sta ZP_PASS1
    lda #1
    sta H_IO_KEY
    sta H_IO_SCOPE
    lda #4                          ; TEXT_ASCII
    sta H_IO_TYPE
    lda #0
    sta H_IO_FLAGS
    lda #1                          ; PLAYER_ACTION
    sta H_IO_SOURCE
    lda #<str_milo
    sta ZP_PTR_LO
    lda #>str_milo
    sta ZP_PTR_HI
    jsr h_load_str
    lda #0                          ; fl_write
    jsr fl_call_bank
    bne @m2_done
    lda #$01
    sta ZP_PASS0
@m2_done:
    jsr h_map_bank0_rw
    lda #2
    sta H_RECEIPT+4
    jmp finish_receipt

; =============================================================================
; MODE 3: Strict-cap 64-slot overflow refusal + ring-mode wrap verification
; =============================================================================
run_mode_3:
    lda #0
    sta ZP_PASS0
    sta ZP_PASS1
    lda #1
    sta H_STRICT_CAP

    ; Write 64 distinct keys (1..64) into scope 5 to fill every slot.
    lda #1
    sta ZP_LOOP_I
@fill64:
    lda ZP_LOOP_I
    sta H_IO_KEY
    lda #5
    sta H_IO_SCOPE
    lda #1                          ; U8
    sta H_IO_TYPE
    lda #0
    sta H_IO_FLAGS
    lda #2                          ; GAME_RULE
    sta H_IO_SOURCE
    lda #1
    sta H_IO_LEN
    lda ZP_LOOP_I
    sta H_IO_VAL
    lda #0
    jsr fl_call_bank
    bne @m3_done
    inc ZP_LOOP_I
    lda ZP_LOOP_I
    cmp #65
    bne @fill64
    lda ZP_PASS0
    ora #$01
    sta ZP_PASS0

    ; 65th write under strict cap MUST fail closed with FL_ERR_SLOT_OVERFLOW (7)!
    lda #65
    sta H_IO_KEY
    sta H_IO_VAL
    lda #0
    jsr fl_call_bank
    cmp #7
    bne @m3_done
    lda ZP_PASS0
    ora #$02
    sta ZP_PASS0

    ; Disable strict cap -> ring mode wraps cleanly over slot 0 for keys 65..70!
    lda #0
    sta H_STRICT_CAP
    lda #65
    sta ZP_LOOP_I
@ring6:
    lda ZP_LOOP_I
    sta H_IO_KEY
    sta H_IO_VAL
    lda #0
    jsr fl_call_bank
    bne @m3_done
    inc ZP_LOOP_I
    lda ZP_LOOP_I
    cmp #71
    bne @ring6
    ; Resolve key 70 -> value 70; resolve evicted key 1 -> NOT_FOUND!
    lda #70
    sta H_QKEY
    lda #5
    sta H_QSCOPE
    lda #1
    jsr fl_call_bank
    bne @m3_done
    lda H_IO_VAL
    cmp #70
    bne @m3_done
    lda #1
    sta H_QKEY
    lda #5
    sta H_QSCOPE
    lda #1
    jsr fl_call_bank
    cmp #4                          ; evicted cleanly by ring wrap
    bne @m3_done
    lda ZP_PASS0
    ora #$04
    sta ZP_PASS0

@m3_done:
    jsr h_map_bank0_rw
    lda #3
    sta H_RECEIPT+4
    jmp finish_receipt

; Write common receipt metadata in Bank 0, publish "FL01" last, then lock PRG-RAM!
finish_receipt:
    lda ZP_PASS0
    sta H_RECEIPT+5
    lda ZP_PASS1
    sta H_RECEIPT+6
    lda H_ERR
    sta H_RECEIPT+7
    lda H_REV
    sta H_RECEIPT+8
    lda H_LAST_SEQ
    sta H_RECEIPT+9
    lda H_DAMAGED_CNT
    sta H_RECEIPT+10
    lda #<(fl_trampoline_end - fl_trampoline_start)
    sta H_RECEIPT+$30
    lda #>(fl_trampoline_end - fl_trampoline_start)
    sta H_RECEIPT+$31
    lda #64
    sta H_RECEIPT+$34               ; slots
    lda #64
    sta H_RECEIPT+$35               ; stride
    lda #32
    sta H_RECEIPT+$36               ; max_len
.ifdef USE_MMC5
    lda #5
.else
    lda #1
.endif
    sta H_RECEIPT+$37
    lda #'F'
    sta H_RECEIPT+0
    lda #'L'
    sta H_RECEIPT+1
    lda #'0'
    sta H_RECEIPT+2
    lda #'1'
    sta H_RECEIPT+3
    jsr sv_unmap                    ; lock PRG-RAM while idle!

@idle:
    jmp @idle

nmi_handler:
    rti

irq_handler:
    rti

str_miso:  .byte "MISO", 0
str_milo:  .byte "MILO", 0
str_piper: .byte "PIPER", 0
str_moss:  .byte "MOSS", 0
str_otto:  .byte "OTTO", 0
