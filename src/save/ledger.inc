; =============================================================================
; Tokens4NES Typed Fact Ledger & State Card Compiler (6502, gallery kind 5)
; =============================================================================
; Built on src/save/gallery.inc (commit-last CRC-16/CCITT-FALSE gallery slots).
; Designed to live in a switchable PRG-ROM bank behind a small fixed-bank
; trampoline so fixed-bank overhead stays well under 128 bytes.
;
; Payload format inside each gallery slot (6..32 bytes, SV_KIND = 5):
;   +0  key         u8   (1..255; 0 is invalid/untyped)
;   +1  scope       u8   (0=global, 1..255=thread/contact scope)
;   +2  fact_type   u8   (1=U8, 2=U16_LE, 3=MASK8, 4=TEXT_ASCII)
;   +3  flags       u8   (bit0=CLEARED, bit1=SHARED_SNAPSHOT, bit2=WITHHELD,
;                         bit3=SESSION_ONLY; bits 4..7 must be 0)
;   +4  source      u8   (1=PLAYER_ACTION, 2=GAME_RULE, 3=SHARE_COPY)
;   +5  value_len   u8   (0 if CLEARED; 1 for U8/MASK8; 2 for U16_LE;
;                         1..26 printable ASCII $20..$7E for TEXT_ASCII)
;   +6  value       [value_len] bytes
;
; Compiled State Card (FL_CARD_V1, <= 128 bytes in FL_CARD_BUF):
;   +0..+1  "FC" magic
;   +2      version (1)
;   +3      scope
;   +4      ledger_seq (newest valid gallery sequence at compile time)
;   +5      revision   (monotonic 8-bit revision counter)
;   +6      entry_count (0..8)
;   +7      payload_len (0..118)
;   +8..+9  CRC-16/CCITT-FALSE (LE) over bytes 0..7 and bytes 10..10+payload_len
;   +10..   entries sorted by ascending key: [key, type, flags, source, len, val...]
;
; Consumer defines before including src/save/ledger.inc:
;   SV_ZP, SV_RAM, SV_SLOTS, SV_STRIDE, SV_KIND (=5), SV_CART, SV_MAXLEN (=32)
;   FL_ZP       8 zero-page bytes owned by ledger routines
;   FL_RAM      48 bytes of ordinary RAM
;   FL_CARD_BUF 128 bytes of ordinary RAM for FL_CARD_V1 output
;   FL_SESS_RAM 136 bytes of ordinary RAM (4 x 34B volatile session slots)
;   and fixed-bank routines: sv_map_read, sv_map_write, sv_unmap.
; =============================================================================

FL_KIND             = 5
FL_HDR_LEN          = 6
FL_MAX_VAL          = 26
FL_MAX_PAYLOAD      = FL_HDR_LEN + FL_MAX_VAL

FL_TYPE_U8          = 1
FL_TYPE_U16         = 2
FL_TYPE_MASK8       = 3
FL_TYPE_TEXT        = 4

FL_FLAG_CLEARED     = $01
FL_FLAG_SHARED      = $02
FL_FLAG_WITHHELD    = $04
FL_FLAG_SESSION     = $08

FL_SRC_PLAYER       = 1
FL_SRC_GAME         = 2
FL_SRC_SHARE        = 3

FL_CARD_VER         = 1
FL_CARD_HDR         = 10
FL_CARD_MAX_ENTRIES = 8
FL_CARD_MAX_BYTES   = 128
FL_CARD_MAX_PAYLOAD = FL_CARD_MAX_BYTES - FL_CARD_HDR

FL_SESS_SLOTS       = 4
FL_SESS_STRIDE      = 34            ; occupied(1) + seq(1) + fact(32)

; Error / status codes
FL_OK               = 0
FL_ERR_MALFORMED    = 1
FL_ERR_OVERFLOW     = 2
FL_ERR_WRITE_FAIL   = 3
FL_ERR_NOT_FOUND    = 4
FL_ERR_CARD_OVERFLOW = 5
FL_ERR_STALE_CARD   = 6
FL_ERR_SLOT_OVERFLOW = 7

.assert SV_KIND = FL_KIND, error, "ledger requires SV_KIND = 5"
.assert SV_MAXLEN >= FL_HDR_LEN, error, "SV_MAXLEN must fit fact header"
.assert SV_MAXLEN <= FL_MAX_PAYLOAD, error, "SV_MAXLEN exceeds ledger max payload"
.assert SV_SLOTS <= 120, error, "ledger slot count must keep serial order unambiguous"

; Zero-page assignments (8 bytes)
fl_ptr       = FL_ZP+0              ; 2B general pointer (session / card)
fl_best_slot = FL_ZP+2              ; winning gallery slot ($FF = none)
fl_best_seq  = FL_ZP+3              ; winning gallery sequence
fl_qkey      = FL_ZP+4              ; query key
fl_qscope    = FL_ZP+5              ; query scope
fl_tmp0      = FL_ZP+6              ; scratch 0
fl_tmp1      = FL_ZP+7              ; scratch 1

; Ordinary RAM assignments (48 bytes)
fl_io_key    = FL_RAM+0
fl_io_scope  = FL_RAM+1
fl_io_type   = FL_RAM+2
fl_io_flags  = FL_RAM+3
fl_io_source = FL_RAM+4
fl_io_len    = FL_RAM+5
fl_io_val    = FL_RAM+6             ; 26 bytes (+6..+31)

fl_err         = FL_RAM+32
fl_rev         = FL_RAM+33
fl_found_slot  = FL_RAM+34
fl_found_seq   = FL_RAM+35
fl_strict_cap  = FL_RAM+36
fl_last_seq    = FL_RAM+37
fl_damaged_cnt = FL_RAM+38
fl_card_len    = FL_RAM+39
fl_card_crc_lo = FL_RAM+40
fl_card_crc_hi = FL_RAM+41
fl_prev_key    = FL_RAM+42
fl_min_key     = FL_RAM+43
fl_found_any   = FL_RAM+44
fl_card_cnt    = FL_RAM+45
fl_card_pos    = FL_RAM+46
fl_share_dst   = FL_RAM+47

.include "src/save/gallery.inc"

; -----------------------------------------------------------------------------
; Helper: set fl_ptr to FL_SESS_RAM + X * FL_SESS_STRIDE (X = 0..3). Preserves X.
; -----------------------------------------------------------------------------
fl_sess_base:
    lda fl_sess_lo,x
    sta fl_ptr
    lda fl_sess_hi,x
    sta fl_ptr+1
    rts

; -----------------------------------------------------------------------------
; fl_validate_io: validate staged record in fl_io_key..fl_io_val.
; Returns A = fl_err (FL_OK on success, Z flag set iff FL_OK).
; -----------------------------------------------------------------------------
fl_validate_io:
    lda fl_io_key
    bne :+
    jmp @bad
:
    lda fl_io_type
    beq @bad
    cmp #FL_TYPE_TEXT+1
    bcs @bad
    lda fl_io_flags
    and #$F0
    bne @bad
    lda fl_io_source
    beq @bad
    cmp #FL_SRC_SHARE+1
    bcs @bad
    ; Check length against payload cap first so oversized payloads report OVERFLOW.
    lda fl_io_len
    cmp #FL_MAX_VAL+1
    bcs @overflow
    clc
    adc #FL_HDR_LEN
    cmp #SV_MAXLEN+1
    bcs @overflow

    ; Cleared tombstones must have len=0 and no SHARED/WITHHELD bits.
    lda fl_io_flags
    and #FL_FLAG_CLEARED
    beq @live_check
    lda fl_io_flags
    and #(FL_FLAG_SHARED | FL_FLAG_WITHHELD)
    bne @bad
    lda fl_io_len
    bne @bad
    jmp @ok

@live_check:
    lda fl_io_type
    cmp #FL_TYPE_U8
    beq @need_1
    cmp #FL_TYPE_MASK8
    beq @need_1
    cmp #FL_TYPE_U16
    beq @need_2
    ; FL_TYPE_TEXT: len 1..26, printable ASCII $20..$7E.
    lda fl_io_len
    beq @bad
    ldy #0
@ascii_lp:
    lda fl_io_val,y
    cmp #$20
    bcc @bad
    cmp #$7F
    bcs @bad
    iny
    cpy fl_io_len
    bne @ascii_lp
    jmp @ok

@need_1:
    lda fl_io_len
    cmp #1
    bne @bad
    jmp @ok

@need_2:
    lda fl_io_len
    cmp #2
    bne @bad

@ok:
    lda #FL_OK
    sta fl_err
    rts
@overflow:
    lda #FL_ERR_OVERFLOW
    sta fl_err
    rts
@bad:
    lda #FL_ERR_MALFORMED
    sta fl_err
    rts

; -----------------------------------------------------------------------------
; Internal: validate a battery-slot fact payload already loaded into fl_io_*.
; Rejects FL_FLAG_SESSION smuggled into battery RAM and verifies sv_len == 6+len.
; Returns A = FL_OK (0) or error code.
; -----------------------------------------------------------------------------
fl_validate_battery_loaded:
    lda fl_io_flags
    and #FL_FLAG_SESSION
    bne @vb_bad
    lda sv_len+1
    bne @vb_bad
    lda fl_io_len
    clc
    adc #FL_HDR_LEN
    cmp sv_len
    bne @vb_bad
    jmp fl_validate_io
@vb_bad:
    lda #FL_ERR_MALFORMED
    sta fl_err
    rts

; -----------------------------------------------------------------------------
; Internal: remove any volatile session entry matching (fl_io_key, fl_io_scope).
; -----------------------------------------------------------------------------
fl_sess_remove_io:
    ldx #0
@sr_lp:
    jsr fl_sess_base
    ldy #0
    lda (fl_ptr),y
    beq @sr_next
    ldy #2
    lda (fl_ptr),y
    cmp fl_io_key
    bne @sr_next
    iny
    lda (fl_ptr),y
    cmp fl_io_scope
    bne @sr_next
    ldy #0
    lda #0
    sta (fl_ptr),y
@sr_next:
    inx
    cpx #FL_SESS_SLOTS
    bne @sr_lp
    rts

; -----------------------------------------------------------------------------
; fl_write: store or supersede the staged typed fact in fl_io_*.
; Session-only facts go to volatile FL_SESS_RAM; persistent facts go to battery
; gallery slots with commit-last CRC-16 and write-unlock strictly scoped.
; Returns A = fl_err (FL_OK on success).
; -----------------------------------------------------------------------------
fl_write:
    jsr fl_validate_io
    beq @valid
    rts
@valid:
    lda fl_io_flags
    and #FL_FLAG_SESSION
    bne @write_session
    jmp @write_battery

@write_session:
    ; Find existing entry for (key, scope) or first free slot.
    lda #$FF
    sta fl_tmp0                     ; first free slot
    ldx #0
@ws_find:
    jsr fl_sess_base
    ldy #0
    lda (fl_ptr),y
    bne @ws_occ
    lda fl_tmp0
    bpl @ws_next
    stx fl_tmp0
    jmp @ws_next
@ws_occ:
    ldy #2
    lda (fl_ptr),y
    cmp fl_io_key
    bne @ws_next
    iny
    lda (fl_ptr),y
    cmp fl_io_scope
    bne @ws_next
    stx fl_tmp0
    jmp @ws_store
@ws_next:
    inx
    cpx #FL_SESS_SLOTS
    bne @ws_find
    ldx fl_tmp0
    bpl @ws_store
    lda #FL_ERR_SLOT_OVERFLOW
    sta fl_err
    rts
@ws_store:
    jsr fl_sess_base
    inc fl_rev
    bne :+
    inc fl_rev
:
    ldy #0
    lda #1
    sta (fl_ptr),y                  ; occupied
    iny
    lda fl_rev
    sta (fl_ptr),y                  ; session seq = fl_rev
    ldx #0
    ldy #2
@ws_cp:
    lda fl_io_key,x
    sta (fl_ptr),y
    inx
    iny
    cpx #FL_MAX_PAYLOAD
    bne @ws_cp
    lda #FL_OK
    sta fl_err
    rts

@write_battery:
    jsr sv_map_write
    jsr sv_scan
    lda sv_bad
    sta fl_damaged_cnt
    ; Strict-cap guard: if enabled, fail closed when no slot is empty/damaged.
    lda fl_strict_cap
    beq @wb_target
    ldx #0
@wb_cap_lp:
    jsr sv_check
    cmp #SV_VALID
    bne @wb_target
    inx
    cpx #SV_SLOTS
    bne @wb_cap_lp
    jsr sv_unmap
    lda #FL_ERR_SLOT_OVERFLOW
    sta fl_err
    rts

@wb_target:
    jsr sv_next_target              ; X = target slot, A = next seq
    pha
    lda fl_io_len
    clc
    adc #FL_HDR_LEN
    sta sv_len
    lda #0
    sta sv_len+1
    pla
    jsr sv_begin_write
    lda fl_io_key
    jsr sv_put
    lda fl_io_scope
    jsr sv_put
    lda fl_io_type
    jsr sv_put
    lda fl_io_flags
    jsr sv_put
    lda fl_io_source
    jsr sv_put
    lda fl_io_len
    jsr sv_put
    ldx #0
@wb_val:
    cpx fl_io_len
    beq @wb_fin
    lda fl_io_val,x
    jsr sv_put
    inx
    bne @wb_val
@wb_fin:
    jsr sv_finish                   ; writes CRC, then $A5 commit last, then verifies
    pha
    jsr sv_unmap
    pla
    cmp #SV_VALID
    beq @wb_ok
    lda #FL_ERR_WRITE_FAIL
    sta fl_err
    rts
@wb_ok:
    lda sv_rseq
    sta fl_last_seq
    inc fl_rev
    bne :+
    inc fl_rev
:
    jsr fl_sess_remove_io
    lda #FL_OK
    sta fl_err
    rts

; -----------------------------------------------------------------------------
; Internal: read gallery slot X payload (already verified SV_VALID) into fl_io_*.
; Preserves X.
; -----------------------------------------------------------------------------
fl_read_slot_into_io:
    jsr sv_begin_read
    jsr sv_get
    sta fl_io_key
    jsr sv_get
    sta fl_io_scope
    jsr sv_get
    sta fl_io_type
    jsr sv_get
    sta fl_io_flags
    jsr sv_get
    sta fl_io_source
    jsr sv_get
    sta fl_io_len
    cmp #FL_MAX_VAL+1
    bcs @rs_done
    ldy #0
@rs_val:
    cpy fl_io_len
    beq @rs_done
    jsr sv_get
    sta fl_io_val,y
    iny
    bne @rs_val
@rs_done:
    rts

; -----------------------------------------------------------------------------
; fl_resolve: resolve newest valid fact for (fl_qkey, fl_qscope) into fl_io_*.
; Checks volatile session overlay first, then scans all battery gallery slots
; using serial-number order. Respects FL_FLAG_CLEARED tombstones.
; Returns A = fl_err (FL_OK or FL_ERR_NOT_FOUND).
; -----------------------------------------------------------------------------
fl_resolve:
    lda fl_qkey
    bne @key_ok
    lda #FL_ERR_MALFORMED
    sta fl_err
    rts
@key_ok:
    ; 1. Check volatile session overlay first.
    ldx #0
@rs_sess:
    jsr fl_sess_base
    ldy #0
    lda (fl_ptr),y
    beq @rs_snext
    ldy #2
    lda (fl_ptr),y
    cmp fl_qkey
    bne @rs_snext
    iny
    lda (fl_ptr),y
    cmp fl_qscope
    bne @rs_snext
    ; Found in session RAM: copy to fl_io_*.
    ldy #1
    lda (fl_ptr),y
    sta fl_found_seq
    ldx #0
    ldy #2
@rs_scp:
    lda (fl_ptr),y
    sta fl_io_key,x
    inx
    iny
    cpx #FL_MAX_PAYLOAD
    bne @rs_scp
    lda #$FE
    sta fl_found_slot
    lda fl_io_flags
    and #FL_FLAG_CLEARED
    bne @not_found_sess
    lda #FL_OK
    sta fl_err
    rts
@not_found_sess:
    lda #FL_ERR_NOT_FOUND
    sta fl_err
    rts
@rs_snext:
    inx
    cpx #FL_SESS_SLOTS
    bne @rs_sess

    ; 2. Scan battery gallery slots with read-only mapping.
    lda #$FF
    sta fl_best_slot
    lda #0
    sta fl_best_seq
    sta fl_damaged_cnt
    jsr sv_map_read
    ldx #0
@scan_lp:
    jsr sv_check
    cmp #SV_DAMAGED
    bne @not_dmg
    inc fl_damaged_cnt
    jmp @scan_next
@not_dmg:
    cmp #SV_VALID
    bne @scan_next
    ; Quick length guard before reading payload.
    lda sv_len+1
    bne @scan_next
    lda sv_len
    cmp #FL_HDR_LEN
    bcc @scan_next
    cmp #SV_MAXLEN+1
    bcs @scan_next
    jsr fl_read_slot_into_io
    ; Check key/scope match before full payload validation.
    lda fl_io_key
    cmp fl_qkey
    bne @scan_next
    lda fl_io_scope
    cmp fl_qscope
    bne @scan_next
    jsr fl_validate_battery_loaded
    bne @scan_next
    ; Serial-number ordering: newer iff (sv_rseq - fl_best_seq) in 1..127.
    lda fl_best_slot
    bmi @take
    lda sv_rseq
    sec
    sbc fl_best_seq
    beq @scan_next
    bmi @scan_next
@take:
    stx fl_best_slot
    lda sv_rseq
    sta fl_best_seq
@scan_next:
    inx
    cpx #SV_SLOTS
    bne @scan_lp

    ldx fl_best_slot
    bmi @none
    jsr sv_check                    ; refresh sv_len/sv_rseq
    jsr fl_read_slot_into_io
    jsr sv_unmap
    lda fl_best_slot
    sta fl_found_slot
    lda fl_best_seq
    sta fl_found_seq
    lda fl_io_flags
    and #FL_FLAG_CLEARED
    bne @cleared
    lda #FL_OK
    sta fl_err
    rts
@cleared:
    lda #FL_ERR_NOT_FOUND
    sta fl_err
    rts
@none:
    jsr sv_unmap
    lda #$FF
    sta fl_found_slot
    lda #FL_ERR_NOT_FOUND
    sta fl_err
    rts

; -----------------------------------------------------------------------------
; fl_clear: explicitly forget (fl_qkey, fl_qscope) by appending a cleared
; tombstone slot and clearing any volatile session entry.
; Input: fl_qkey, fl_qscope. Returns A = fl_err.
; -----------------------------------------------------------------------------
fl_clear:
    lda fl_qkey
    sta fl_io_key
    lda fl_qscope
    sta fl_io_scope
    lda #FL_TYPE_U8
    sta fl_io_type
    lda #FL_FLAG_CLEARED
    sta fl_io_flags
    lda #FL_SRC_PLAYER
    sta fl_io_source
    lda #0
    sta fl_io_len
    jmp fl_write

; -----------------------------------------------------------------------------
; fl_share: copy an explicit snapshot of (fl_qkey, fl_qscope) into scope
; fl_share_dst with FL_FLAG_SHARED and FL_SRC_SHARE.
; Later edits in fl_qscope never alter fl_share_dst.
; Returns A = fl_err.
; -----------------------------------------------------------------------------
fl_share:
    jsr fl_resolve
    beq @have_src
    rts
@have_src:
    lda fl_share_dst
    sta fl_io_scope
    lda fl_io_flags
    and #($FF ^ FL_FLAG_SESSION)    ; shared snapshots are persistent
    ora #FL_FLAG_SHARED
    sta fl_io_flags
    lda #FL_SRC_SHARE
    sta fl_io_source
    jmp fl_write

; -----------------------------------------------------------------------------
; Internal: scan gallery to refresh fl_last_seq (newest valid slot sequence,
; or 0 if gallery has no valid slots).
; -----------------------------------------------------------------------------
fl_refresh_head_seq:
    jsr sv_map_read
    jsr sv_scan
    jsr sv_unmap
    lda sv_new
    bmi @empty_head
    lda sv_nseq
    sta fl_last_seq
    rts
@empty_head:
    lda #0
    sta fl_last_seq
    rts

; -----------------------------------------------------------------------------
; fl_compile_card: compile all live, non-withheld facts in fl_qscope into
; FL_CARD_BUF as FL_CARD_V1 sorted by ascending key, sealed with CRC-16.
; Enforces <= FL_CARD_MAX_ENTRIES (8) and <= FL_CARD_MAX_BYTES (128).
; Input: fl_qscope. Returns A = fl_err.
; -----------------------------------------------------------------------------
fl_compile_card:
    jsr fl_refresh_head_seq
    lda #0
    sta fl_prev_key
    sta fl_card_cnt
    lda #FL_CARD_HDR
    sta fl_card_pos

@key_loop:
    lda #$FF
    sta fl_min_key
    lda #0
    sta fl_found_any

    ; 1. Find smallest key > fl_prev_key in volatile session RAM for fl_qscope.
    ldx #0
@cc_sess:
    jsr fl_sess_base
    ldy #0
    lda (fl_ptr),y
    beq @cc_snext
    ldy #3
    lda (fl_ptr),y
    cmp fl_qscope
    bne @cc_snext
    ldy #2
    lda (fl_ptr),y
    beq @cc_snext
    cmp fl_prev_key
    bcc @cc_snext
    beq @cc_snext
    ldy fl_found_any
    beq @cc_stake
    cmp fl_min_key
    bcs @cc_snext
@cc_stake:
    sta fl_min_key
    lda #1
    sta fl_found_any
@cc_snext:
    inx
    cpx #FL_SESS_SLOTS
    bne @cc_sess

    ; 2. Find smallest key > fl_prev_key in battery gallery slots for fl_qscope.
    jsr sv_map_read
    ldx #0
@cc_bat:
    jsr sv_check
    cmp #SV_VALID
    bne @cc_bnext
    lda sv_len+1
    bne @cc_bnext
    lda sv_len
    cmp #FL_HDR_LEN
    bcc @cc_bnext
    jsr sv_begin_read
    jsr sv_get                      ; key
    sta fl_tmp0
    jsr sv_get                      ; scope
    cmp fl_qscope
    bne @cc_bnext
    lda fl_tmp0
    beq @cc_bnext
    cmp fl_prev_key
    bcc @cc_bnext
    beq @cc_bnext
    ldy fl_found_any
    beq @cc_btake
    cmp fl_min_key
    bcs @cc_bnext
@cc_btake:
    sta fl_min_key
    lda #1
    sta fl_found_any
@cc_bnext:
    inx
    cpx #SV_SLOTS
    bne @cc_bat
    jsr sv_unmap

    lda fl_found_any
    bne :+
    jmp @finish_card
:

    ; Resolve fl_min_key in fl_qscope.
    lda fl_min_key
    sta fl_qkey
    jsr fl_resolve
    bne @advance_key                ; cleared or invalid -> skip

    ; Withheld facts are strictly excluded from the model's compiled card.
    lda fl_io_flags
    and #FL_FLAG_WITHHELD
    bne @advance_key

    ; Enforce entry count cap (<= 8).
    lda fl_card_cnt
    cmp #FL_CARD_MAX_ENTRIES
    bcc @entry_cnt_ok
    lda #FL_ERR_CARD_OVERFLOW
    sta fl_err
    rts
@entry_cnt_ok:
    ; Enforce byte budget cap: fl_card_pos + 5 + fl_io_len <= 128.
    lda fl_card_pos
    clc
    adc #5
    bcs @card_ovf
    clc
    adc fl_io_len
    bcs @card_ovf
    cmp #FL_CARD_MAX_BYTES+1
    bcs @card_ovf

    ; Append entry [key, type, flags, source, len, val...].
    ldy fl_card_pos
    lda fl_io_key
    sta FL_CARD_BUF,y
    iny
    lda fl_io_type
    sta FL_CARD_BUF,y
    iny
    lda fl_io_flags
    sta FL_CARD_BUF,y
    iny
    lda fl_io_source
    sta FL_CARD_BUF,y
    iny
    lda fl_io_len
    sta FL_CARD_BUF,y
    iny
    ldx #0
@cc_val:
    cpx fl_io_len
    beq @cc_vdone
    lda fl_io_val,x
    sta FL_CARD_BUF,y
    inx
    iny
    bne @cc_val
@cc_vdone:
    sty fl_card_pos
    inc fl_card_cnt

@advance_key:
    lda fl_min_key
    sta fl_prev_key
    cmp #$FF
    beq @finish_card
    jmp @key_loop

@card_ovf:
    lda #FL_ERR_CARD_OVERFLOW
    sta fl_err
    rts

@finish_card:
    lda #'F'
    sta FL_CARD_BUF+0
    lda #'C'
    sta FL_CARD_BUF+1
    lda #FL_CARD_VER
    sta FL_CARD_BUF+2
    lda fl_qscope
    sta FL_CARD_BUF+3
    lda fl_last_seq
    sta FL_CARD_BUF+4
    lda fl_rev
    sta FL_CARD_BUF+5
    lda fl_card_cnt
    sta FL_CARD_BUF+6
    lda fl_card_pos
    sec
    sbc #FL_CARD_HDR
    sta FL_CARD_BUF+7
    lda fl_card_pos
    sta fl_card_len

    jsr fl_compute_card_crc
    lda sv_crc
    sta FL_CARD_BUF+8
    sta fl_card_crc_lo
    lda sv_crc+1
    sta FL_CARD_BUF+9
    sta fl_card_crc_hi
    lda #FL_OK
    sta fl_err
    rts

; -----------------------------------------------------------------------------
; Internal: compute CRC-16/CCITT-FALSE over FL_CARD_BUF[0..7] and
; FL_CARD_BUF[10..10+payload_len]. Result left in sv_crc / sv_crc+1.
; -----------------------------------------------------------------------------
fl_compute_card_crc:
    jsr sv_crc_init
    ldx #0
@hdr_crc:
    lda FL_CARD_BUF,x
    jsr sv_crc_byte
    inx
    cpx #8
    bne @hdr_crc
    lda FL_CARD_BUF+7
    beq @done_crc
    clc
    adc #FL_CARD_HDR
    sta fl_tmp0
    ldx #FL_CARD_HDR
@pay_crc:
    lda FL_CARD_BUF,x
    jsr sv_crc_byte
    inx
    cpx fl_tmp0
    bne @pay_crc
@done_crc:
    rts

; -----------------------------------------------------------------------------
; fl_verify_card_fresh: fail-closed check that FL_CARD_BUF is intact, matches
; active scope fl_qscope, matches current ledger_seq and fl_rev, and passes CRC.
; Returns A = fl_err (FL_OK, FL_ERR_MALFORMED, or FL_ERR_STALE_CARD).
; -----------------------------------------------------------------------------
fl_verify_card_fresh:
    lda FL_CARD_BUF+0
    cmp #'F'
    bne @vc_bad
    lda FL_CARD_BUF+1
    cmp #'C'
    bne @vc_bad
    lda FL_CARD_BUF+2
    cmp #FL_CARD_VER
    bne @vc_bad
    lda FL_CARD_BUF+6
    cmp #FL_CARD_MAX_ENTRIES+1
    bcs @vc_bad
    lda FL_CARD_BUF+7
    cmp #FL_CARD_MAX_PAYLOAD+1
    bcs @vc_bad
    jsr fl_compute_card_crc
    lda FL_CARD_BUF+8
    cmp sv_crc
    bne @vc_bad
    lda FL_CARD_BUF+9
    cmp sv_crc+1
    bne @vc_bad
    ; Check scope and staleness against current ledger head & revision.
    lda FL_CARD_BUF+3
    cmp fl_qscope
    bne @vc_stale
    jsr fl_refresh_head_seq
    lda FL_CARD_BUF+4
    cmp fl_last_seq
    bne @vc_stale
    lda FL_CARD_BUF+5
    cmp fl_rev
    bne @vc_stale
    lda #FL_OK
    sta fl_err
    rts
@vc_stale:
    lda #FL_ERR_STALE_CARD
    sta fl_err
    rts
@vc_bad:
    lda #FL_ERR_MALFORMED
    sta fl_err
    rts

fl_sess_lo:
.repeat FL_SESS_SLOTS, I
    .byte <(FL_SESS_RAM + I * FL_SESS_STRIDE)
.endrepeat
fl_sess_hi:
.repeat FL_SESS_SLOTS, I
    .byte >(FL_SESS_RAM + I * FL_SESS_STRIDE)
.endrepeat
