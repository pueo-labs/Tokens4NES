; =============================================================================
; Battery save. Two slots, written in turn. A slot is "BB2", a sequence number,
; a CRC-16 and the state. The marker is wiped first and written last, so pulling
; the power mid-save leaves the older slot whole.
;
; A slot with its marker in place and a wrong CRC was damaged after it was
; written. "BELL" at KEPT says that something was saved once. Between them the
; cartridge can tell a lost save from a new cartridge, and say so.
; =============================================================================
save_game:
    lda save_ok             ; 1 = slot A is the newest, 2 = slot B
    cmp #1
    beq @b
    lda #1
    ldx #>SLOT_A
    bne @go
@b:
    lda #2
    ldx #>SLOT_B
@go:
    sta save_ok
    stx p0+1
    lda cur_bank
    sta bank_save
    lda #0
    sta p0
    jsr state_crc
    inc save_seq
    lda #0
    jsr setbank_raw         ; battery RAM on, PRG bank 0
    ldy #0
    tya
    sta (p0),y
    iny
    sta (p0),y
    ldy #3
    lda save_seq
    sta (p0),y
    iny
    lda crc
    sta (p0),y
    iny
    lda crc+1
    sta (p0),y
    ldy #SLOT_DATA
    ldx #0
@d:
    lda st,x
    sta (p0),y
    iny
    inx
    cpx #ST_SIZE
    bne @d
    ldy #2
    lda #'2'
    sta (p0),y
    dey
    lda #'B'
    sta (p0),y
    dey
    sta (p0),y
    ldx #3
@k:
    lda kept_mark,x
    sta KEPT,x
    dex
    bpl @k
    lda bank_save
    jmp setbank
kept_mark: .byte "BELL"

; Load the newest good slot, or start fresh. lost says what to tell the player.
load_game:
    lda #0
    sta save_ok
    sta save_seq
    sta lost
    ldx #>SLOT_A
    jsr try_slot
    bcs @b
    lda #1
    sta save_ok
    lda crc
    sta save_seq
@b:
    ldx #>SLOT_B
    jsr try_slot
    bcs @pick
    lda save_ok
    beq @useb
    ; Newer by one wins, allowing for wrap.
    lda crc
    sec
    sbc save_seq
    cmp #$80
    bcs @pick
@useb:
    lda #2
    sta save_ok
    lda crc
    sta save_seq
@pick:
    lda save_ok
    beq @fresh
    ldx #>SLOT_A
    cmp #1
    beq try_slot
    ldx #>SLOT_B
    bne try_slot
@fresh:
    lda #0
    jsr setbank_raw
    ldx #3
@k:
    lda KEPT,x
    cmp kept_mark,x
    bne @new
    dex
    bpl @k
    lda #2
    sta lost
@new:
    lda lost
    beq @none
    lda #1
    sta lost
@none:
    lda #0
    jsr setbank
    jmp wipe_state

; Copy slot page X into st and check it. Carry clear and crc = sequence if good.
try_slot:
    stx p0+1
    lda #0
    sta p0
    jsr setbank_raw
    ldy #SLOT_DATA
    ldx #0
@d:
    lda (p0),y
    sta st,x
    iny
    inx
    cpx #ST_SIZE
    bne @d
    jsr state_crc
    lda #0
    jsr setbank_raw
    ldy #2
@m:
    lda (p0),y
    cmp slot_mark,y
    bne @bad
    dey
    bpl @m
    ldy #4
    lda (p0),y
    cmp crc
    bne @torn
    iny
    lda (p0),y
    cmp crc+1
    bne @torn
    ldy #3
    lda (p0),y
    sta crc
    lda #0
    jsr setbank
    clc
    rts
@torn:
    lda #2
    sta lost
@bad:
    lda #0
    jsr setbank
    jsr wipe_state
    sec
    rts
slot_mark: .byte "BB2"

wipe_state:
    ldx #ST_SIZE
    lda #0
@z:
    sta st-1,x
    dex
    bne @z
    rts

; CRC-16 (CCITT, start $FFFF) of the state, a byte at a time from a table.
; Leaves the rules bank mapped and battery RAM off.
state_crc:
    lda #rules_bank
    jsr setbank
    lda #$FF
    sta crc
    sta crc+1
    ldx #0
@b:
    lda st,x
    eor crc+1
    tay
    lda crc
    eor crc_hi,y
    sta crc+1
    lda crc_lo,y
    sta crc
    inx
    cpx #ST_SIZE
    bne @b
    rts
