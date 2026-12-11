; =============================================================================
; Tokens4NES SXROM (Mapper 1, MMC1) NES 2.0 ROM Image Assembly
; =============================================================================
; 512 KiB PRG-ROM (32 x 16 KiB), 32 KiB battery-backed PRG-RAM, 8 KiB CHR-RAM.
; Real SXROM hardware mirrors Bank 15 (A18=0) and Bank 31 (A18=1) byte for byte.
; =============================================================================

.setcpu "6502"
PAD_CHECK_INDEX = 1

; --- 16-byte NES 2.0 Header ---
.segment "NES2HDR"
    .byte "NES", $1A                ; magic
    .byte 32                        ; 32 x 16 KiB PRG-ROM = 512 KiB
    .byte 0                         ; 0 CHR-ROM (uses 8 KiB CHR-RAM)
    .byte $12                       ; Mapper 1 lo nibble ($10) | Battery ($02) | H-mirror ($00)
    .byte $08                       ; NES 2.0 identifier ($08) | Mapper hi nibble ($00)
    .byte $00                       ; Mapper ext / Submapper 0
    .byte $00                       ; PRG/CHR ROM MSB
    .byte $90                       ; PRG-NVRAM = 64 << 9 = 32,768 bytes (32 KiB battery RAM)
    .byte $07                       ; CHR-RAM   = 64 << 7 =  8,192 bytes (8 KiB CHR-RAM)
    .byte $00                       ; NTSC timing
    .byte $00, $00, $00             ; reserved

; --- Switchable Converter-Generated Model & Table Banks ---
.segment "BANK00"
    .incbin "tables/bank_00.bin"
.segment "BANK01"
    .incbin "tables/bank_01.bin"
.segment "BANK02"
    .incbin "tables/bank_02.bin"
.segment "BANK03"
    .incbin "tables/bank_03.bin"
.segment "BANK04"
    .incbin "tables/bank_04.bin"
.segment "BANK05"
    .incbin "tables/bank_05.bin"
.segment "BANK06"
    .incbin "tables/bank_06.bin"
.segment "BANK07"
    .incbin "tables/bank_07.bin"
.segment "BANK08"
    .incbin "tables/bank_08.bin"
.segment "BANK09"
    .incbin "tables/bank_09.bin"
.segment "BANK10"
    .incbin "tables/bank_10.bin"
.segment "BANK11"
    .incbin "tables/bank_11.bin"
.segment "BANK12"
    .incbin "tables/bank_12.bin"
.segment "BANK13"
    .incbin "tables/bank_13.bin"
.segment "BANK14"
    .incbin "tables/bank_14.bin"

; --- Fixed Bank Copy A (Bank 15, $C000-$FFFF when SXROM PRG A18 = 0) ---
.segment "FIXED_A"
.scope fixed_a
    .include "src/fixed_body.inc"
.endscope

.segment "VECTORS_A"
    .word fixed_a::nmi_handler
    .word fixed_a::reset_handler
    .word fixed_a::irq_handler

; --- Upper 256 KiB Switchable Banks ---
.segment "BANK16"
    .incbin "tables/bank_16.bin"
.segment "BANK17"
    .incbin "tables/bank_17.bin"
.segment "BANK18"
    .incbin "tables/bank_18.bin"
.segment "BANK19"
    .incbin "tables/bank_19.bin"
.segment "BANK22"
    .incbin "tables/pad_encoder.bin"
.segment "BANK20"
    .incbin "tables/bank_20.bin"

; --- Bank 21: Phosphor 8x8 Bitmap Font Source (uploaded to CHR-RAM on boot) ---
.segment "BANK21"
    .include "src/font_chr.inc"

; --- Fixed Bank Copy B (Bank 31, $C000-$FFFF when SXROM PRG A18 = 1) ---
.segment "FIXED_B"
.scope fixed_b
    .include "src/fixed_body.inc"
.endscope

.segment "VECTORS_B"
    .word fixed_b::nmi_handler
    .word fixed_b::reset_handler
    .word fixed_b::irq_handler
