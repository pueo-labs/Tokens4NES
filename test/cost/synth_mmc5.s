; =============================================================================
; Synthetic-geometry cost harness image, EWROM (MMC5) build. Test glue only:
; linked with cfg/mmc5.cfg by `tokens4nes-cli profile-synth`, never part of a
; cartridge. Banks 0..18 stay empty here; the host writes weights into them.
; =============================================================================

.setcpu "6502"
USE_MMC5 = 1

.segment "NES2HDR"
    .byte "NES", $1A, 32, 1, $52, $08, $00, $00, $90, $00, $00, $00, $00, $00

.segment "BANK19"
    .incbin "tables/bank_19.bin"

.segment "FIXED_B"
.scope fixed_b
    .include "test/cost/synth_body.inc"
.endscope

; Same power-on Mode 3 boot stub as src/rom_mmc5.s.
.segment "BOOT_E000"
mmc5_boot_stub:
    sei
    cld
    lda #$FF
    sta $5117
    lda #$01
    sta $5100
    jmp fixed_b::reset_handler

.segment "VECTORS_B"
    .word fixed_b::nmi_handler
    .word mmc5_boot_stub
    .word fixed_b::irq_handler

.segment "CHRROM"
    .res $2000, $00
