; =============================================================================
; Synthetic-geometry cost harness image, SXROM (MMC1) build. Test glue only:
; linked with cfg/sxrom.cfg by `tokens4nes-cli profile-synth`, never part of a
; cartridge. Banks 0..14 stay empty here; the host writes weights into them.
; =============================================================================

.setcpu "6502"

.segment "NES2HDR"
    .byte "NES", $1A, 32, 0, $12, $08, $00, $00, $90, $07, $00, $00, $00, $00

.segment "FIXED_A"
.scope fixed_a
    .include "test/cost/synth_body.inc"
.endscope

.segment "VECTORS_A"
    .word fixed_a::nmi_handler
    .word fixed_a::reset_handler
    .word fixed_a::irq_handler

.segment "BANK19"
    .incbin "tables/bank_19.bin"

.segment "FIXED_B"
.scope fixed_b
    .include "test/cost/synth_body.inc"
.endscope

.segment "VECTORS_B"
    .word fixed_b::nmi_handler
    .word fixed_b::reset_handler
    .word fixed_b::irq_handler
