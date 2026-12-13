; =============================================================================
; Tokens4NES Fixed-Bank Core (Included in Bank 15 & Bank 31 on SXROM, Bank 31 on MMC5)
; =============================================================================
; 100% hand-written ca65 6502 assembly. Zero cc65 runtime library.
; =============================================================================

.include "src/zp_defs.inc"
.include "src/nes_hw.inc"
.include "tables/table_defs.inc"

.ifdef USE_MMC5
    .include "src/mapper_mmc5.inc"
.else
    .include "src/mapper_sxrom.inc"
.endif

.include "src/kernels/math_util.inc"
.include "src/kernels/crc16.inc"
.ifdef USE_MMC5
    .include "src/kernels/matvec_mmc5.inc"
.else
    .include "src/kernels/matvec_qsq.inc"
.endif
.include "src/kernels/rescale.inc"
.include "src/kernels/rmsnorm.inc"
.include "src/kernels/rope.inc"
.include "src/kernels/softmax.inc"
.include "src/kernels/silu.inc"
.include "src/kernels/sampler.inc"
.include "src/kernels/dry.inc"
.include "src/kernels/tokenizer.inc"
.include "src/apu_sram.inc"
.include "src/model/forward.inc"
.include "src/ui/story_cards.inc"
.include "src/ui/prompt_editor.inc"
.include "src/ui/console.inc"

; -----------------------------------------------------------------------------
; IRQ Handler (unused)
; -----------------------------------------------------------------------------
irq_handler:
    rti

; -----------------------------------------------------------------------------
; Cold-Boot ROM Self-Test: verifies CRC-16 of Bank 19 (LUTs) & Bank 20 (Tokenizer)
; Sets ZP_SELFTEST = 1 (PASS) or 2 (FAIL).
; -----------------------------------------------------------------------------
rom_selftest:
    lda #19
    jsr mapper_set_prg_bank
    jsr crc16_bank_8000
    lda ZP_CRC_LO
    cmp #<BANK19_LUT_CRC16
    bne @fail
    lda ZP_CRC_HI
    cmp #>BANK19_LUT_CRC16
    bne @fail

    lda #20
    jsr mapper_set_prg_bank
    jsr crc16_bank_8000
    lda ZP_CRC_LO
    cmp #<BANK20_TOK_CRC16
    bne @fail
    lda ZP_CRC_HI
    cmp #>BANK20_TOK_CRC16
    bne @fail

.ifdef PAD_CHECK_INDEX
    jsr pad_check_index
    bne @fail
.endif
    lda #1
    sta ZP_SELFTEST
    rts
@fail:
    lda #2
    sta ZP_SELFTEST
    rts

; Compute CRC-16/CCITT over entire 16 KiB PRG-ROM bank at $8000-$BFFF
crc16_bank_8000:
    jsr crc16_init
    lda #$00
    sta ZP_PLO
    lda #$80
    sta ZP_PLO+1
    ldx #64                         ; 64 pages = 16 KiB at $8000-$BFFF
    jmp crc16_pages

.ifndef USE_MMC5
; Upload 4 KiB phosphor font and postcard art from PRG-ROM Bank 21 ($8000-$87FF) to PPU CHR-RAM $0000
sxrom_upload_chr_ram:
    lda #21
    jsr mapper_set_prg_bank
    bit PPUSTATUS
    lda #$00
    sta PPUADDR
    sta PPUADDR
    sta ZP_PLO
    lda #$80
    sta ZP_PLO+1
    ldx #16                         ; 256 original 2bpp tiles
@pg:
    ldy #0
@bt:
    lda (ZP_PLO),y
    sta PPUDATA
    iny
    bne @bt
    inc ZP_PLO+1
    dex
    bne @pg
    rts
.endif

; -----------------------------------------------------------------------------
; Reset Entry Point
; -----------------------------------------------------------------------------
reset_handler:
    sei
    cld
    ldx #$40
    stx APU_FRAME                   ; disable APU frame IRQ
    ldx #$FF
    txs
    inx                             ; X = 0
    stx PPUCTRL                     ; disable NMI
    stx PPUMASK                     ; disable rendering
    stx $4010                       ; disable DMC IRQs

    ; Wait 2 VBlanks for PPU warmup (authentic real NES hardware requirement)
    jsr ppu_wait_vblank
    jsr ppu_wait_vblank

    ; Zero internal RAM ($0000-$00FF and $0300-$07FF)
    lda #0
    tax
@zram:
    sta $0000,x
    sta $0300,x
    sta $0400,x
    sta $0500,x
    sta $0600,x
    sta $0700,x
    inx
    bne @zram

    ; Initialize period mapper (SXROM or MMC5) and 2A03 APU
    jsr mapper_init
    jsr apu_init

    ; Upload phosphor font into CHR-RAM on SXROM (MMC5 uses 8 KiB CHR-ROM directly)
.ifndef USE_MMC5
    jsr sxrom_upload_chr_ram
    jsr matvec_qsq_init_stub
.else
    jsr matvec_mmc5_init_stub
.endif

    ; Restore battery-backed PRG-RAM settings (or defaults on first boot)
    jsr sram_load_or_defaults

    ; Run cold-boot ROM table CRC-16 self-test (skip only if harness pre-set $51=$01)
    jsr rom_selftest

    ; Bring up 60 Hz phosphor CRT console
    lda #$FF                        ; suppress edges on the first pad sample
    sta ZP_PAD_CUR
    jsr ppu_init_console

    ; Default max context length = 84 (32 KiB PRG-RAM commercial limit)
    lda #84
    sta ZP_MAX_GEN

; -----------------------------------------------------------------------------
; Story Generation Loop (runs preset prompt -> generates up to ZP_MAX_GEN tokens)
; -----------------------------------------------------------------------------
start_story:
    jsr crc16_init
    lda #0
    sta ZP_POS
    sta ZP_GEN_CNT
    sta ZP_SAT_LO
    sta ZP_SAT_HI
    sta ZP_OSAT_LO
    sta ZP_OSAT_HI
    sta ZP_TOK_FRM_L
    sta ZP_TOK_FRM_H
    sta ZP_TOK_PREV_H
    lda #1
    sta ZP_TOK_PREV_L
    sta ZP_RUNNING

    ; Load active preset prompt pointer into ZP_DIAG_PTR (length byte + 16-bit IDs)
    lda STOCK_CUSTOM
    beq @preset
    cmp #2
    bne :+
    lda #<CARD_RECALL
    sta ZP_DIAG_PTR
    lda #>CARD_RECALL
    sta ZP_DIAG_PTR+1
    jmp @token_loop
:
    lda #<PAD_COUNT
    sta ZP_DIAG_PTR
    lda #>PAD_COUNT
    sta ZP_DIAG_PTR+1
    jmp @token_loop
@preset:
    ldx ZP_PRESET_ID
    cpx #preset_count
    bcc :+
    ldx #0
    stx ZP_PRESET_ID
:
    lda preset_ptrs_lo,x
    sta ZP_DIAG_PTR
    lda preset_ptrs_hi,x
    sta ZP_DIAG_PTR+1

@token_loop:
    ; Load prompt length from (ZP_DIAG_PTR)[0]
    ldy #0
    lda (ZP_DIAG_PTR),y
    sta ZP_T3                       ; preset_len

    lda ZP_POS
    cmp ZP_T3
    bcs @use_generated

    ; Feed prompt token ID at offset 1 + pos * 2
    asl a
    clc
    adc #1
    tay
    lda (ZP_DIAG_PTR),y
    sta ZP_CUR_TOK_L
    iny
    lda (ZP_DIAG_PTR),y
    sta ZP_CUR_TOK_H

    ; Display prompt tokens on screen (except BOS)
    lda ZP_CUR_TOK_L
    sta ZP_BEST_ID_L
    lda ZP_CUR_TOK_H
    sta ZP_BEST_ID_H
    lda #0
    jsr mapper_set_ram_bank
    jsr tok_emit_to_ring
    lda ZP_CUR_TOK_L
    sta ZP_TOK_PREV_L
    lda ZP_CUR_TOK_H
    sta ZP_TOK_PREV_H

@use_generated:
    ; Skip Final RMSNorm + 512x64 LM head on prompt prefill tokens (pos + 1 < preset_len)
    ldy #0
    lda (ZP_DIAG_PTR),y
    sta ZP_T3
    lda ZP_POS
    clc
    adc #1
    cmp ZP_T3
    bcc @set_skip
    lda #0
    beq @store_skip
@set_skip:
    lda #1
@store_skip:
    sta ZP_SKIP_LOGITS

    ; Run complete 5-layer integer forward pass
    jsr forward_pass
    lda ZP_RT_CANCEL_REQ
    beq :+
    jmp stock_open_editor
:

    ; Check if we are still consuming prompt tokens (pos + 1 < preset_len)
    ldy #0
    lda (ZP_DIAG_PTR),y
    sta ZP_T3
    lda ZP_POS
    clc
    adc #1
    cmp ZP_T3
    bcs :+
    jmp @next_pos
:

    ; Decode next token from PRG_LOGITS (Bank 0)
    lda #0
    jsr mapper_set_ram_bank
    lda ZP_REP_PEN
    cmp #2
    bne :+
    jsr stock_apply_dry
    jmp @penalty_done
:
    jsr apply_rep_penalty
@penalty_done:

    lda #<PRG_LOGITS
    sta ZP_XPTR
    lda #>PRG_LOGITS
    sta ZP_XPTR+1
    jsr argmax_512

    lda ZP_TOP_K
    cmp #2
    bcc @picked_ok
    lda #19
    jsr mapper_set_prg_bank
    jsr sample_top4_temp

@picked_ok:
    ; Claim the commit and test for a pending cancel in one read-modify-write, so
    ; an NMI cannot land between the test and the claim: 0 -> $80 (C = 0, commit),
    ; 1 -> $80 (C = 1, cancel). While bit 7 is set the NMI defers a B or RIGHT press
    ; by writing $81 instead of 1, so no cancel is ever followed by this token.
    sec
    ror ZP_RT_CANCEL_REQ
    bcc :+
    lda #1
    sta ZP_RT_CANCEL_REQ
    jmp stock_open_editor
:
    ; Update running CRC-16/CCITT receipt with emitted token ID
    lda ZP_BEST_ID_L
    ldy ZP_BEST_ID_H
    jsr crc16_update_token

    ; Save to recent history (PRG-RAM Bank 0)
    lda #0
    jsr mapper_set_ram_bank
    ldx ZP_GEN_CNT
    cpx #84
    bcs :+
    lda ZP_BEST_ID_L
    sta PRG_HIST_L,x
    lda ZP_BEST_ID_H
    sta PRG_HIST_H,x
    inc ZP_GEN_CNT
:
    ; Decode & emit ASCII text to 60 Hz NMI terminal ring buffer
    jsr tok_emit_to_ring

    jsr card_collect_text

    ; Advance previous & next token IDs
    lda ZP_BEST_ID_L
    sta ZP_TOK_PREV_L
    sta ZP_CUR_TOK_L
    sta ZP_EMIT_TOK
    lda ZP_BEST_ID_H
    sta ZP_TOK_PREV_H
    sta ZP_CUR_TOK_H
    sta ZP_EMIT_HI

    ; Trigger subtle key-click audio cue (if enabled)
    lda #1
    sta ZP_SFX_REQ

    ; T2 Emulator Token-Ready Handshake ($80 -> $004F)
    lda #$80
    sta ZP_DIAG_SIG

    ; Release the commit: $80 -> 0, or a deferred $81 -> 2, raised to 1 so the next
    ; cancel boundary opens the editor. An NMI after the shift sees bit 7 clear.
    asl ZP_RT_CANCEL_REQ
    lda ZP_RT_CANCEL_REQ
    beq :+
    lda #1
    sta ZP_RT_CANCEL_REQ
:

    ; Save per-token frame duration
    lda ZP_TOK_FRM_L
    sta ZP_LAST_FRM_L
    lda ZP_TOK_FRM_H
    sta ZP_LAST_FRM_H
    lda #0
    sta ZP_TOK_FRM_L
    sta ZP_TOK_FRM_H

@next_pos:
    inc ZP_POS
    lda ZP_POS
    cmp ZP_MAX_GEN
    bcs @story_done
    jmp @token_loop

@story_done:
    lda #3
    sta ZP_RUNNING
    lda #PHASE_IDLE
    sta ZP_PHASE
    lda #3
    sta ZP_SFX_REQ                  ; completion chime
    jsr sram_save_settings

    ; Signal story complete ($FF -> $004F)
    lda #$FF
    sta ZP_DIAG_SIG

    ; Interactive idle loop: START cycles preset and runs next story!
@idle_loop:
    lda ZP_RT_CANCEL_REQ
    beq :+
    jmp stock_open_editor
:
    lda ZP_PAD_NEW
    and #BTN_START
    beq @idle_loop
    lda #0
    sta ZP_PAD_NEW
    sta STOCK_CUSTOM
    sta CARD_DRAFT
    inc ZP_PRESET_ID
    lda ZP_PRESET_ID
    cmp #preset_count
    bcc :+
    lda #0
    sta ZP_PRESET_ID
:
    jsr ppu_init_console
    jmp start_story

; -----------------------------------------------------------------------------
; SXROM Fixed-Bank Page-Aligned Quarter-Square Tables (2 KiB)
; Placed in fixed bank so matvec_qsq reads weights ($8000) & tables simultaneously!
; -----------------------------------------------------------------------------
.ifndef USE_MMC5
.align 256
QSQ_B_LO: .incbin "tables/lut_qsq_biased_lo.bin"
QSQ_B_HI: .incbin "tables/lut_qsq_biased_hi.bin"
QSQ_P_LO: .incbin "tables/lut_qsq_plain_lo.bin"
QSQ_P_HI: .incbin "tables/lut_qsq_plain_hi.bin"
.endif
