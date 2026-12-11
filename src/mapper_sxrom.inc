; =============================================================================
; Tokens4NES SXROM (Mapper 1, MMC1) Period Hardware Driver (100% 6502 Assembly)
; =============================================================================
; Hardware-honest SXROM register programming:
;   - Control ($8000): $0F (8 KiB CHR mode, PRG mode 3 fixed $C000-$FFFF, H-mirror)
;   - CHR0 ($A000):    bit 4 = PRG-ROM A18 (outer 256K), bits 2..3 = PRG-RAM bank (0..3)
;   - PRG  ($E000):    bits 0..3 = inner 16 KiB PRG-ROM bank (0..14), bit 4 = 0 (RAM on)
;
; NMI Safety: NMI NEVER writes to MMC1 registers. All mapper calls run in main thread.
; Fixed bank mirroring: Bank 15 (A18=0) and Bank 31 (A18=1) are byte-identical.
; =============================================================================

MMC1_CTRL = $8000
MMC1_CHR0 = $A000
MMC1_CHR1 = $C000
MMC1_PRG  = $E000

; Initialize MMC1 into SXROM 512K PRG / 32K PRG-RAM / 8K CHR-RAM mode
mapper_init:
    lda #$80
    sta MMC1_CTRL                   ; reset serial shift register
    lda #$0F                        ; 8K CHR, PRG mode 3, horizontal mirroring
    jsr mmc1_write_ctrl
    lda #0
    sta ZP_KV_BANK
    sta ZP_PRG_BANK
    jsr mmc1_apply_chr0
    lda #0
    jsr mmc1_write_prg
    lda #1
    sta ZP_MAPPER_ID
    rts

; Switch 16 KiB PRG-ROM bank at $8000-$BFFF (A = bank 0..30, skipping 15)
; Preserves X, Y.
mapper_set_prg_bank:
    cmp ZP_PRG_BANK
    beq @same
    sta ZP_PRG_BANK
    ; Check if outer bit (bit 4) needs CHR0 update
    jsr mmc1_apply_chr0
    lda ZP_PRG_BANK
    and #$0F
    jmp mmc1_write_prg
@same:
    rts

; Switch 8 KiB PRG-RAM bank at $6000-$7FFF (A = ram_bank 0..3)
; Preserves X, Y.
mapper_set_ram_bank:
    and #$03
    cmp ZP_KV_BANK
    beq @same
    sta ZP_KV_BANK
    jmp mmc1_apply_chr0
@same:
    rts

; Internal: Write CHR0 = ((ZP_PRG_BANK & $10)) | (ZP_KV_BANK << 2)
mmc1_apply_chr0:
    lda ZP_KV_BANK
    asl a
    asl a
    sta ZP_TMP_BANK
    lda ZP_PRG_BANK
    and #$10
    ora ZP_TMP_BANK
    ; 5-write serial load to $A000
    sta MMC1_CHR0
    lsr a
    sta MMC1_CHR0
    lsr a
    sta MMC1_CHR0
    lsr a
    sta MMC1_CHR0
    lsr a
    sta MMC1_CHR0
    rts

mmc1_write_ctrl:
    sta MMC1_CTRL
    lsr a
    sta MMC1_CTRL
    lsr a
    sta MMC1_CTRL
    lsr a
    sta MMC1_CTRL
    lsr a
    sta MMC1_CTRL
    rts

mmc1_write_prg:
    sta MMC1_PRG
    lsr a
    sta MMC1_PRG
    lsr a
    sta MMC1_PRG
    lsr a
    sta MMC1_PRG
    lsr a
    sta MMC1_PRG
    rts
