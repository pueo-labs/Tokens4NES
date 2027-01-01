; =============================================================================
; Battery save. Two slots, written in turn. A slot is "BB1", a sequence number,
; a CRC-16 and 128 bytes of state. The marker is wiped first and written last,
; so pulling the power mid-save leaves the older slot whole.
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
    lda #'1'
    sta (p0),y
    dey
    lda #'B'
    sta (p0),y
    dey
    sta (p0),y
    lda cur_bank
    jmp setbank

; Load the newest good slot, or start fresh.
load_game:
    lda #0
    sta save_ok
    sta save_seq
    sta cur_bank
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
    cmp #1
    bne @sb
    ldx #>SLOT_A
    bne try_slot
@sb:
    ldx #>SLOT_B
    bne try_slot
@fresh:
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
    ldy #0
    lda (p0),y
    cmp #'B'
    bne @bad
    iny
    lda (p0),y
    cmp #'B'
    bne @bad
    iny
    lda (p0),y
    cmp #'1'
    bne @bad
    ldy #4
    lda (p0),y
    cmp crc
    bne @bad
    iny
    lda (p0),y
    cmp crc+1
    bne @bad
    ldy #3
    lda (p0),y
    sta crc
    lda #0
    jsr setbank
    clc
    rts
@bad:
    lda #0
    jsr setbank
    jsr wipe_state
    sec
    rts

wipe_state:
    ldx #ST_SIZE-1
    lda #0
@z:
    sta st,x
    dex
    bpl @z
    rts

; CRC-16 (CCITT, start $FFFF) of the state.
state_crc:
    lda #$FF
    sta crc
    sta crc+1
    ldx #0
@b:
    lda st,x
    eor crc+1
    sta crc+1
    ldy #8
@i:
    asl crc
    rol crc+1
    bcc @n
    lda crc
    eor #$21
    sta crc
    lda crc+1
    eor #$10
    sta crc+1
@n:
    dey
    bne @i
    inx
    cpx #ST_SIZE
    bne @b
    rts
