; =============================================================================
; Typed Fact Ledger Verification Cartridge (SXROM MMC1B, #150)
; =============================================================================
; Places src/save/ledger.inc + src/save/gallery.inc in switchable BANK01 behind
; the fixed-bank trampoline (< 128 B in FIXED_A / FIXED_B).
; =============================================================================
.setcpu "6502"

.segment "NES2HDR"
    ; Mapper 1 (SXROM), 512 KiB PRG (32x16K), 8 KiB CHR-RAM, 32 KiB battery PRG-RAM
    .byte "NES", $1A, 32, 0, $12, $08, $00, $00, $90, $07, $00, $00, $00, $00

.segment "BANK00"
    .byte "FACTLEDGER01", 0

.segment "BANK01"
SV_MAP_READ  = fixed_a::sv_map_read
SV_MAP_WRITE = fixed_a::sv_map_write
SV_UNMAP     = fixed_a::sv_unmap
.scope bank1
    .include "examples/fact_ledger/ledger_bank.inc"
.endscope

.segment "FIXED_A"
.scope fixed_a
    .include "examples/fact_ledger/ledger_harness.inc"
.endscope
.segment "VECTORS_A"
    .word fixed_a::nmi_handler
    .word fixed_a::reset_handler
    .word fixed_a::irq_handler

.segment "FIXED_B"
.scope fixed_b
    .include "examples/fact_ledger/ledger_harness.inc"
.endscope
.segment "VECTORS_B"
    .word fixed_b::nmi_handler
    .word fixed_b::reset_handler
    .word fixed_b::irq_handler

.assert fixed_a::sv_map_read = fixed_b::sv_map_read, error, "SXROM fixed mirror sv_map_read mismatch"
.assert fixed_a::sv_map_write = fixed_b::sv_map_write, error, "SXROM fixed mirror sv_map_write mismatch"
.assert fixed_a::sv_unmap = fixed_b::sv_unmap, error, "SXROM fixed mirror sv_unmap mismatch"
.assert (fixed_a::fl_trampoline_end - fixed_a::fl_trampoline_start) <= 128, error, "fixed-bank ledger trampoline exceeded 128B budget"
