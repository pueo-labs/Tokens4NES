; =============================================================================
; Tokens4NES EWROM (Mapper 5, MMC5) Period Hardware Driver (100% 6502 Assembly)
; =============================================================================
; Hardware-honest EWROM register programming:
;   - $5100 = $01 : PRG mode 1 ($6000 8K RAM, $8000 16K ROM, $C000 16K fixed ROM)
;   - $5101 = $00 : CHR mode 0 (8 KiB CHR-ROM bank)
;   - $5102 = $02, $5103 = $01 : Unlock 32 KiB PRG-RAM writes
;   - $5104 = $02 : ExRAM ($5C00-$5FFF) as ordinary CPU RAM
;   - $5105 = $50 : Horizontal mirroring (NT0=0, NT1=0, NT2=1, NT3=1)
;   - $5113       : 8 KiB PRG-RAM bank select (0..3)
;   - $5115       : 16 KiB PRG-ROM bank at $8000-$BFFF ($80 | (bank << 1))
;   - $5117 = $FF : Fixed 16 KiB PRG-ROM bank 31 at $C000-$FFFF
; =============================================================================

MMC5_PRG_MODE = $5100
MMC5_CHR_MODE = $5101
MMC5_RAM_PRO1 = $5102
MMC5_RAM_PRO2 = $5103
MMC5_EXRAM_MD = $5104
MMC5_NT_MAP   = $5105
MMC5_RAM_BANK = $5113
MMC5_PRG_8000 = $5115
MMC5_PRG_C000 = $5117
MMC5_CHR_A7   = $5127
MMC5_CHR_B3   = $512B

mapper_init:
    lda #$01
    sta MMC5_PRG_MODE               ; PRG mode 1 (16K + 16K)
    lda #$00
    sta $5200                       ; disable split screen
    sta $5204                       ; disable scanline IRQ
    sta $5106                       ; clear fill tile and attribute
    sta $5107
    sta $5010                       ; PCM write mode, no IRQ
    sta $5015                       ; silence both expansion pulses
    sta $5130                       ; latch zero upper bits before selecting CHR
    sta MMC5_CHR_MODE               ; 8K CHR-ROM mode
    sta MMC5_CHR_A7
    sta MMC5_CHR_B3
    lda #$02
    sta MMC5_RAM_PRO1               ; unlock PRG-RAM writes
    lda #$01
    sta MMC5_RAM_PRO2
    lda #$02
    sta MMC5_EXRAM_MD               ; ExRAM mode 2 (ordinary CPU RAM)
    lda #$50
    sta MMC5_NT_MAP                 ; horizontal mirroring
    lda #$FF
    sta MMC5_PRG_C000               ; fix Bank 31 at $C000-$FFFF
    lda #0
    sta ZP_KV_BANK
    sta MMC5_RAM_BANK
    sta ZP_PRG_BANK
    lda #$80
    sta MMC5_PRG_8000               ; Bank 0 at $8000-$BFFF
    lda #5
    sta ZP_MAPPER_ID
    rts

; Switch 16 KiB PRG-ROM bank at $8000-$BFFF (A = bank 0..30)
mapper_set_prg_bank:
    cmp ZP_PRG_BANK
    beq @same
    sta ZP_PRG_BANK
    asl a
    ora #$80
    sta MMC5_PRG_8000
@same:
    rts

; Switch 8 KiB PRG-RAM bank at $6000-$7FFF (A = ram_bank 0..3)
mapper_set_ram_bank:
    and #$03
    cmp ZP_KV_BANK
    beq @same
    sta ZP_KV_BANK
    sta MMC5_RAM_BANK
@same:
    rts
