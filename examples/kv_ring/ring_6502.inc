; =============================================================================
; Pure 6502 Attention-Sink (4) + KV-Ring (80) = 84-Slot Cache Kernel (#108)
; =============================================================================
; Advances 220 token positions (2 full cache wraps + 56 positions) across the
; 84-slot KV cache in PRG-RAM ($6000..$6053 keys, $6080..$60D3 values).
; - Slots 0..3: pinned attention sinks (written once at pos 0..3, never evicted).
; - Slots 4..83: 80-slot circular ring (wraps 83 -> 4, incrementing RING_WRAPS).
; - Computes deterministic 16-bit attention-weighted checksums across all active
;   slots at pos = 3, 83, 84, 163, 164, 219 and writes "KR01" receipt at $6200.
; =============================================================================

PPUCTRL   = $2000
PPUMASK   = $2001
PPUSTATUS = $2002

SINK_SLOTS  = 4
TOTAL_SLOTS = 84
NUM_STEPS   = 220

KV_KEYS     = $6000     ; 84 bytes ($6000..$6053)
KV_VALS     = $6080     ; 84 bytes ($6080..$60D3)
MILESTONES  = $6100     ; 6 x 2B checksums ($6100..$610B)
RECEIPT     = $6200     ; "KR01", wraps, ring_head, active_len, total_steps

ZP_POS      = $10
ZP_HEAD     = $11       ; next write slot in ring (starts at 0, then 4..83)
ZP_ACTIVE   = $12       ; number of occupied slots (1..84)
ZP_WRAPS    = $13       ; completed ring wraps (0..2)
ZP_SLOT     = $14
ZP_ACC_LO   = $15
ZP_ACC_HI   = $16
ZP_M_IDX    = $17       ; milestone byte offset (0, 2, 4, 6, 8, 10)
ZP_KEY      = $18
ZP_VAL      = $19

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
    ; Initialize MMC5 (EWROM): Mode 1 (two 16 KiB PRG banks), PRG-RAM unlocked.
    lda #$01
    sta $5100
    lda #$02
    sta $5102
    lda #$01
    sta $5103
    lda #$00
    sta $5113
    lda #$80
    sta $5115
    lda #$FF
    sta $5117
.else
    ; Initialize MMC1 (SXROM): PRG bank 0 at $8000, PRG-RAM enabled at $6000.
    lda #$80
    sta $8000
    lda #$0E
    jsr mmc1_ctrl
    lda #$00
    jsr mmc1_chr0
    lda #$00
    jsr mmc1_prg
.endif

    ; Clear KV cache & milestones in PRG-RAM.
    lda #$00
    tax
@clr_kv:
    sta KV_KEYS,x
    sta KV_VALS,x
    inx
    cpx #TOTAL_SLOTS
    bne @clr_kv

    lda #$00
    sta ZP_POS
    sta ZP_HEAD
    sta ZP_ACTIVE
    sta ZP_WRAPS
    sta ZP_M_IDX

@step_loop:
    lda ZP_POS
    cmp #NUM_STEPS
    bcc @do_step
    jmp @finish

@do_step:
    ; Generate deterministic key and value bytes for position ZP_POS:
    ;   key = (pos * 3 + 7) & $FF
    ;   val = (pos ^ $5A) & $FF
    lda ZP_POS
    asl a
    clc
    adc ZP_POS
    clc
    adc #$07
    sta ZP_KEY

    lda ZP_POS
    eor #$5A
    sta ZP_VAL

    ; Write (key, val) into current slot ZP_HEAD.
    ldx ZP_HEAD
    lda ZP_KEY
    sta KV_KEYS,x
    lda ZP_VAL
    sta KV_VALS,x

    ; Update active count (saturates at TOTAL_SLOTS = 84).
    lda ZP_ACTIVE
    cmp #TOTAL_SLOTS
    bcs @active_full
    inc ZP_ACTIVE
@active_full:

    ; Advance ZP_HEAD with wrap from 83 -> SINK_SLOTS (or 0 if planted bug!).
    inc ZP_HEAD
    lda ZP_HEAD
    cmp #TOTAL_SLOTS
    bcc @no_wrap
.if ::BUG_OVERWRITE_SINK
    lda #$00                    ; planted negative control: overwrites sinks!
.else
    lda #SINK_SLOTS             ; preserves pinned attention sinks 0..3
.endif
    sta ZP_HEAD
    inc ZP_WRAPS
@no_wrap:

    ; Check if ZP_POS is one of the 6 milestone positions (3, 83, 84, 163, 164, 219).
    lda ZP_POS
    cmp #3
    beq @record_ms
    cmp #83
    beq @record_ms
    cmp #84
    beq @record_ms
    cmp #163
    beq @record_ms
    cmp #164
    beq @record_ms
    cmp #219
    bne @next_pos

@record_ms:
    ; Compute 16-bit attention checksum over all active slots 0..ZP_ACTIVE-1:
    ;   acc += (KV_KEYS[i] ^ KV_VALS[i]) + i
    lda #$00
    sta ZP_ACC_LO
    sta ZP_ACC_HI
    ldx #$00
@ms_loop:
    cpx ZP_ACTIVE
    bcs @ms_store
    lda KV_KEYS,x
    eor KV_VALS,x
    clc
    adc ZP_ACC_LO
    sta ZP_ACC_LO
    bcc @ms_c1
    inc ZP_ACC_HI
@ms_c1:
    txa
    clc
    adc ZP_ACC_LO
    sta ZP_ACC_LO
    bcc @ms_c2
    inc ZP_ACC_HI
@ms_c2:
    inx
    bne @ms_loop

@ms_store:
    ldy ZP_M_IDX
    lda ZP_ACC_LO
    sta MILESTONES,y
    iny
    lda ZP_ACC_HI
    sta MILESTONES,y
    iny
    sty ZP_M_IDX

@next_pos:
    inc ZP_POS
    jmp @step_loop

@finish:
    ; Write completion receipt "KR01", wraps, head, active, total_steps.
    lda #'K'
    sta RECEIPT
    lda #'R'
    sta RECEIPT+1
    lda #'0'
    sta RECEIPT+2
    lda #'1'
    sta RECEIPT+3
    lda ZP_WRAPS
    sta RECEIPT+4
    lda ZP_HEAD
    sta RECEIPT+5
    lda ZP_ACTIVE
    sta RECEIPT+6
    lda ZP_POS
    sta RECEIPT+7

@idle:
    jmp @idle

nmi_handler:
    rti

irq_handler:
    rti

.ifndef USE_MMC5
mmc1_ctrl:
    jsr mmc1_write
    sta $9FFF
    rts

mmc1_chr0:
    jsr mmc1_write
    sta $BFFF
    rts

mmc1_prg:
    jsr mmc1_write
    sta $FFFF
    rts

mmc1_write:
    sta $8000
    lsr a
    sta $8000
    lsr a
    sta $8000
    lsr a
    sta $8000
    lsr a
    rts
.endif
