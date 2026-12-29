; =============================================================================
; Switchable BANK01 Module: Typed Fact Ledger + Gallery (#150)
; =============================================================================
; Lives at $8000 in BANK01 behind the fixed-bank trampoline `fl_call_bank`.
; Dispatch table at $8000 accepts A = op index:
;   0 = fl_write
;   1 = fl_resolve
;   2 = fl_clear
;   3 = fl_share
;   4 = fl_compile_card
;   5 = fl_verify_card_fresh
; =============================================================================

fl_bank_start:
fl_bank_dispatch:
    cmp #0
    bne :+
    jmp fl_write
:
    cmp #1
    bne :+
    jmp fl_resolve
:
    cmp #2
    bne :+
    jmp fl_clear
:
    cmp #3
    bne :+
    jmp fl_share
:
    cmp #4
    bne :+
    jmp fl_compile_card
:
    cmp #5
    bne :+
    jmp fl_verify_card_fresh
:
    lda #FL_ERR_MALFORMED
    sta fl_err
    rts

SV_ZP       = $20
SV_RAM      = $0280
SV_SLOTS    = 64
SV_STRIDE   = 64
SV_KIND     = 5
SV_CART     = 4
SV_MAXLEN   = 32

FL_ZP       = $28
FL_RAM      = $0300
FL_CARD_BUF = $0400
FL_SESS_RAM = $0480

sv_map_read  = SV_MAP_READ
sv_map_write = SV_MAP_WRITE
sv_unmap     = SV_UNMAP

.include "src/save/ledger.inc"

fl_bank_end:
