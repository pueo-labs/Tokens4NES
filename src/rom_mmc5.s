; =============================================================================
; Tokens4NES EWROM (Mapper 5, MMC5) NES 2.0 ROM Image Assembly
; =============================================================================
; 512 KiB PRG-ROM (32 x 16 KiB in PRG mode 1), 32 KiB battery-backed PRG-RAM,
; 8 KiB CHR-ROM (commercial EWROM hardware), $5205/$5206 hardware 8x8 multiplier.
; =============================================================================

.setcpu "6502"
PAD_CHECK_INDEX = 1
USE_MMC5 = 1

; --- 16-byte NES 2.0 Header ---
.segment "NES2HDR"
    .byte "NES", $1A                ; magic
    .byte 32                        ; 32 x 16 KiB PRG-ROM = 512 KiB
    .byte 1                         ; 1 x 8 KiB CHR-ROM = 8 KiB (authentic EWROM)
    .byte $52                       ; Mapper 5 lo nibble ($50) | Battery ($02)
    .byte $08                       ; NES 2.0 identifier ($08) | Mapper hi nibble ($00)
    .byte $00                       ; Submapper 0
    .byte $00                       ; PRG/CHR ROM MSB
    .byte $90                       ; PRG-NVRAM = 64 << 9 = 32,768 bytes (32 KiB EWROM RAM)
    .byte $00                       ; 0 CHR-RAM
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

; --- Fixed Bank (Bank 31, $C000-$FFFF via MMC5 $5117 = $FF) ---
.segment "FIXED_B"
.scope fixed_b
    .include "src/fixed_body.inc"
.endscope

; --- Power-On Mode 3 Boot Stub in $FFE0-$FFF9 (inside guaranteed $E000-$FFFF bank) ---
; Real MMC5 hardware and MesenCE 2.2.1 power up in 8 KiB PRG Mode 3 ($5100=$03,
; $5117=$FF), where ONLY $E000-$FFFF is mapped to Bank 31 and $C000-$DFFF maps
; to uninitialized PRG-RAM ($5116=$00). This stub switches cleanly to PRG Mode 1
; before jumping into reset_handler at $C000-$DFDF.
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

; --- 8 KiB CHR-ROM: Phosphor 8x8 Bitmap Font & UI Glyphs ---
.segment "CHRROM"
    .include "src/font_chr.inc"
