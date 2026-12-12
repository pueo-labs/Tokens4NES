; =============================================================================
; Tokens4NES save gallery slots (battery-backed PRG-RAM, 6502)
; =============================================================================
; Format: docs/save-format.md. Each slot is an 11-byte header and a payload:
;   +0  commit byte, SV_COMMIT once every other byte is in place
;   +1  'T'  +2 '4'  magic
;   +3  format version (SV_VERSION)
;   +4  kind (1 picture, 2 song, 3 story)
;   +5  cartridge identifier
;   +6  save sequence number (wraps; newer = (a - b) mod 256 in 1..127)
;   +7  payload length, little-endian
;   +9  CRC-16/CCITT-FALSE over bytes 1..8 and the payload, little-endian
;   +11 payload
; A writer clears the commit byte first and writes it last, so a power loss
; leaves a slot that is reported as damaged, never one that reads as valid.
;
; The cartridge defines before including this file:
;   SV_ZP     8 zero-page bytes owned by the gallery while a call runs
;   SV_RAM    8 bytes of ordinary RAM
;   SV_SLOTS  slot count, SV_STRIDE bytes per slot, SV_MAXLEN largest payload
;   SV_KIND   kind written and accepted, SV_CART cartridge identifier
; and the routines sv_map (gallery bank at $6000-$7FFF, writes enabled) and
; sv_unmap. Every routine here runs on the main thread with the gallery
; mapped by the caller.
; =============================================================================

SV_COMMIT  = $A5
SV_VERSION = 1
SV_HDR     = 11
SV_EMPTY   = 0
SV_VALID   = 1
SV_DAMAGED = 2

sv_ptr   = SV_ZP          ; 2B slot or payload pointer
sv_crc   = SV_ZP+2        ; 2B running CRC
sv_len   = SV_ZP+4        ; 2B payload length
sv_t     = SV_ZP+6        ; CRC scratch
sv_u     = SV_ZP+7

sv_slot  = SV_RAM         ; slot being written or checked
sv_rseq  = SV_RAM+1       ; sequence number of the last valid check
sv_new   = SV_RAM+2       ; newest valid slot after sv_scan, $FF when none
sv_nseq  = SV_RAM+3       ; its sequence number
sv_bad   = SV_RAM+4       ; damaged slots seen by sv_scan
sv_cnt   = SV_RAM+5       ; 2B byte counter
sv_ysave = SV_RAM+7

.assert SV_SLOTS * SV_STRIDE <= $2000, error, "gallery must fit one 8 KiB PRG-RAM bank"
.assert SV_HDR + SV_MAXLEN <= SV_STRIDE, error, "largest payload must fit its slot"
.assert SV_SLOTS <= 128, error, "slot numbers are one byte"

; X = slot. sv_ptr = slot base. Preserves X and Y.
sv_base:
    lda sv_base_lo,x
    sta sv_ptr
    lda sv_base_hi,x
    sta sv_ptr+1
    rts

; sv_ptr += SV_HDR
sv_skip_header:
    lda sv_ptr
    clc
    adc #SV_HDR
    sta sv_ptr
    bcc :+
    inc sv_ptr+1
:
    rts

sv_crc_init:
    lda #$FF
    sta sv_crc
    sta sv_crc+1
    rts

; Fold byte A into the CRC. x = hi ^ A, x ^= x >> 4,
; crc = (crc << 8) ^ (x << 12) ^ (x << 5) ^ x. Preserves X and Y.
sv_crc_byte:
    eor sv_crc+1
    sta sv_t
    lsr a
    lsr a
    lsr a
    lsr a
    eor sv_t
    sta sv_t
    asl a
    asl a
    asl a
    asl a
    eor sv_crc
    sta sv_u
    lda sv_t
    lsr a
    lsr a
    lsr a
    eor sv_u
    sta sv_crc+1
    lda sv_t
    asl a
    asl a
    asl a
    asl a
    asl a
    eor sv_t
    sta sv_crc
    rts

; X = slot. Returns A = SV_EMPTY, SV_VALID or SV_DAMAGED. A valid slot also
; leaves sv_len (payload length) and sv_rseq. Preserves X.
sv_check:
    jsr sv_base
    ldy #0
    lda (sv_ptr),y
    cmp #SV_COMMIT
    beq @committed
    ; Uncommitted: an interrupted write leaves the magic behind.
    iny
    lda (sv_ptr),y
    cmp #'T'
    bne @empty
    iny
    lda (sv_ptr),y
    cmp #'4'
    bne @empty
@damaged:
    lda #SV_DAMAGED
    rts
@empty:
    lda #SV_EMPTY
    rts
@committed:
    jsr sv_crc_init
    ldy #1
@fixed:
    lda (sv_ptr),y
    cmp sv_header-1,y
    bne @damaged
    jsr sv_crc_byte
    iny
    cpy #6
    bne @fixed
    lda (sv_ptr),y                  ; sequence number
    sta sv_rseq
    jsr sv_crc_byte
    iny
    lda (sv_ptr),y
    sta sv_len
    jsr sv_crc_byte
    iny
    lda (sv_ptr),y
    sta sv_len+1
    jsr sv_crc_byte
    lda sv_len+1
    cmp #>SV_MAXLEN
    bcc @length_ok
    bne @damaged
    lda sv_len
    cmp #<SV_MAXLEN+1
    bcs @damaged
@length_ok:
    lda sv_len
    sta sv_cnt
    lda sv_len+1
    sta sv_cnt+1
    jsr sv_skip_header
    ldy #0
@payload:
    lda sv_cnt
    ora sv_cnt+1
    beq @compare
    lda (sv_ptr),y
    jsr sv_crc_byte
    iny
    bne :+
    inc sv_ptr+1
:
    lda sv_cnt
    bne :+
    dec sv_cnt+1
:
    dec sv_cnt
    jmp @payload
@compare:
    jsr sv_base
    ldy #9
    lda (sv_ptr),y
    cmp sv_crc
    bne @damaged
    iny
    lda (sv_ptr),y
    cmp sv_crc+1
    bne @crc_bad
    lda #SV_VALID
    rts
@crc_bad:
    lda #SV_DAMAGED
    rts

; Check every slot. Leaves sv_new/sv_nseq (newest valid) and sv_bad.
sv_scan:
    lda #$FF
    sta sv_new
    lda #0
    sta sv_bad
    ldx #0
@slot:
    jsr sv_check
    cmp #SV_DAMAGED
    bne :+
    inc sv_bad
:
    cmp #SV_VALID
    bne @next
    lda sv_new
    bmi @take
    lda sv_rseq
    sec
    sbc sv_nseq
    beq @next
    bmi @next
@take:
    stx sv_new
    lda sv_rseq
    sta sv_nseq
@next:
    inx
    cpx #SV_SLOTS
    bne @slot
    rts

; Slot and sequence number for the next save: the slot after the newest valid
; one, so a full gallery overwrites its oldest or a damaged slot. Run sv_scan
; first. Returns X = slot, A = sequence number.
sv_next_target:
    ldx sv_new
    bmi @first
    inx
    cpx #SV_SLOTS
    bcc :+
    ldx #0
:
    lda sv_nseq
    clc
    adc #1
    rts
@first:
    ldx #0
    lda #1
    rts

; Begin a write: X = slot, A = sequence number, sv_len = payload length.
; Clears the commit byte first, writes the header and leaves sv_ptr at the
; payload. Follow with exactly sv_len calls to sv_put, then sv_finish.
sv_begin_write:
    stx sv_slot
    sta sv_rseq
    jsr sv_base
    ldy #0
    tya
    sta (sv_ptr),y                  ; uncommitted from here on
    jsr sv_crc_init
    ldy #1
@fixed:
    lda sv_header-1,y
    sta (sv_ptr),y
    jsr sv_crc_byte
    iny
    cpy #6
    bne @fixed
    lda sv_rseq
    sta (sv_ptr),y
    jsr sv_crc_byte
    iny
    lda sv_len
    sta (sv_ptr),y
    jsr sv_crc_byte
    iny
    lda sv_len+1
    sta (sv_ptr),y
    jsr sv_crc_byte
    jmp sv_skip_header

; Store payload byte A and fold it into the CRC. Preserves X and Y.
sv_put:
    sty sv_ysave
    ldy #0
    sta (sv_ptr),y
    jsr sv_crc_byte
    inc sv_ptr
    bne :+
    inc sv_ptr+1
:
    ldy sv_ysave
    rts

; Write the CRC, then the commit byte last, then read the slot back.
; Returns A = sv_check status of the written slot (SV_VALID on success).
sv_finish:
    ldx sv_slot
    jsr sv_base
    ldy #9
    lda sv_crc
    sta (sv_ptr),y
    iny
    lda sv_crc+1
    sta (sv_ptr),y
    ldy #0
    lda #SV_COMMIT
    sta (sv_ptr),y
    jmp sv_check

; X = slot: point sv_ptr at its payload for sv_get.
sv_begin_read:
    jsr sv_base
    jmp sv_skip_header

; A = next payload byte. Preserves X and Y.
sv_get:
    sty sv_ysave
    ldy #0
    lda (sv_ptr),y
    inc sv_ptr
    bne :+
    inc sv_ptr+1
:
    ldy sv_ysave
    rts

sv_header: .byte 'T', '4', SV_VERSION, SV_KIND, SV_CART
sv_base_lo:
.repeat SV_SLOTS, I
    .byte <($6000 + I * SV_STRIDE)
.endrepeat
sv_base_hi:
.repeat SV_SLOTS, I
    .byte >($6000 + I * SV_STRIDE)
.endrepeat
