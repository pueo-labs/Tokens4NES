; =============================================================================
; Typed Fact Ledger Verification Cartridge (EWROM MMC5, #150)
; =============================================================================
; First EWROM gallery in Tokens4NES: selects PRG-RAM bank 3 via $5113 and
; unlocks $5102=$02 / $5103=$01 only around gallery writes, immediately
; re-locking $5102=$00 / $5103=$00 in sv_unmap.
; =============================================================================
.setcpu "6502"
USE_MMC5 = 1

.segment "NES2HDR"
    ; Mapper 5 (MMC5 EWROM), 512 KiB PRG (32x16K), 8 KiB CHR-ROM (1x8K), 32 KiB battery PRG-RAM
    .byte "NES", $1A, 32, 1, $52, $08, $00, $00, $90, $00, $00, $00, $00, $00

.segment "BANK00"
    .byte "FACTLEDGER01", 0

.segment "BANK01"
SV_MAP_READ  = fixed_m::sv_map_read
SV_MAP_WRITE = fixed_m::sv_map_write
SV_UNMAP     = fixed_m::sv_unmap
.scope bank1
    .include "examples/fact_ledger/ledger_bank.inc"
.endscope

.segment "FIXED_B"
.scope fixed_m
    .include "examples/fact_ledger/ledger_harness.inc"
.endscope

.segment "BOOT_E000"
mmc5_boot:
    sei
    lda #$01                ; Switch MMC5 to PRG Mode 1 (two 16 KiB banks)
    sta $5100
    lda #$FF                ; Map last 16 KiB bank ($C000-$FFFF)
    sta $5117
    jmp fixed_m::reset_handler

.segment "VECTORS_B"
    .word fixed_m::nmi_handler
    .word mmc5_boot
    .word fixed_m::irq_handler

.segment "CHRROM"
    .byte 0

.assert (fixed_m::fl_trampoline_end - fixed_m::fl_trampoline_start) <= 128, error, "EWROM fixed-bank ledger trampoline exceeded 128B budget"
