; =============================================================================
; Midnight Signal - Complete Playable 2-Path NES Adventure (100% 6502 Assembly)
; =============================================================================
; Implements Issues #1, #4, #8, #9, and #12:
;   - Zero-wait controller-first title screen, Act 1 choice ("Lost Signal"),
;     bounded 4-token live 6502 transformer burst via src/runtime/tokens4nes_rt.inc,
;     layer-boundary B-cancel with explicit no-result label, Act 2 decision,
;     and 2 materially distinct earned endings.
;   - Separate World Seed (0..3 -> authored frequency + beacon code) and
;     Narration Seed (LFSR-16), unaffected by Inspector/audio/render timing.
;   - Works with Live Model ON (stock stories260K) OR OFF (authored control).
;   - Battery-backed "MS01" checkpoint save in PRG-RAM Bank 0 $6F80-$6FFF
;     (strictly disjoint from the 32 KiB KV cache!).
;   - Zero-flicker NT0 ($2000 Game) <-> NT2 ($2800 Model Inspector) on SELECT.
;   - All essential UI stays within NTSC CRT title-safe bounds (cols 2..29, rows 3..26).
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
.include "src/kernels/tokenizer.inc"
.include "src/apu_sram.inc"
.include "src/model/forward.inc"
.include "src/runtime/tokens4nes_rt.inc"

.ifdef LANG_JA
    .include "src/i18n/ja.inc"
.else
    .include "src/i18n/en.inc"
.endif

; Game states
GS_TITLE       = 0
GS_ACT1_CHOICE = 1
GS_ACT1_LISTEN = 2
GS_ACT2_CHOICE = 3
GS_ENDING      = 4

; Compact stock stories260K prompts; the float and integer models give the same continuations.
; Twist 0 (Answer the Signal): BOS + " She was" -> " a little gir" (3 tokens)
ms_prompt_twist0:
    .word 1, 338, 286
; Twist 1 (Trace the Bearing): BOS + " He" -> " lived in a" (2 tokens)
ms_prompt_twist1:
    .word 1, 346

; In a return call the earlier observation precedes the present one.
ms_prompt_pair_time: .word 1,346,338
ms_prompt_pair_taps: .word 1,338,346

; Bank 0 is the inspector phosphor. The game uses three coastal palettes.
pal_green:
    .byte $0F,$1A,$2A,$3A
    .byte $0F,$11,$21,$30
    .byte $0F,$0C,$2C,$3C
    .byte $0F,$17,$28,$38
    .byte $0F,$1A,$2A,$3A

pal_amber:
    .byte $0F, $17, $27, $37
    .byte $0F, $07, $17, $27
    .byte $0F, $17, $27, $37
    .byte $0F, $17, $27, $37
    .byte $0F, $17, $27, $37

hex_digits:
    .byte "0123456789ABCDEF"

str_insp_hdr:     .byte "MODEL INSPECTOR [SEL:GAME]  "
str_insp_sec1:    .byte "TOP-4 CANDIDATE LOGITS (Q9) "
str_insp_row_tpl: .byte "#- ID:----  LOG:----        "
str_insp_kv:      .byte "KV POS:00/54  ABI:01  ST:00 "
str_insp_sat:     .byte "RES SAT:0000  OTH SAT:0000  "
str_insp_cfg:     .byte "MODE:GRD REP:0 SFX:0 WSD:0  "
str_insp_seed:    .byte "LFSR SEED:0000  CRC:FFFF    "
str_insp_self_ok: .byte "ROM CRC SELF-TEST: PASS     "
str_insp_self_bd: .byte "ROM CRC SELF-TEST: FAIL     "
str_insp_hint:    .byte "SEL:BACK TO GAME  B:PALETTE "

insp_row_hi: .byte $28, $29, $29, $29
insp_row_lo: .byte $C2, $02, $42, $82

; -----------------------------------------------------------------------------
; Midnight Signal Interruption-Safe Dual-Slot Save ("MS02", #21)
; Slot A: $6F80-$6FBF (64 B) | Slot B: $6FC0-$6FFF (64 B)
; Strictly disjoint from 32 KiB KV region ($7000-$7FFF Bank 0, $6000-$7FFF B1..3).
; Layout per slot (17 bytes used):
;   +0..+3  : "MS02"
;   +4..+5  : uint16 LE monotonic generation (modular wrap diff < $8000)
;   +6      : pal_mode (0/1)
;   +7      : world in low 2 bits, prior station + 1 in high nibble (0 unknown)
;   +8      : endings_mask in bits 0..1, last completed transmission in bits 2..3
;   +9      : model_en (0/1)
;   +10     : audio_en (0/1)
;   +11..+12: lfsr_lo, lfsr_hi
;   +13     : TOKENS4NES_ABI_VER
;   +14..+15: CRC-16/CCITT over bytes +0..+13
;   +16     : write-last commit byte ($A5 = committed; cleared to $00 before write)
; Migrates legacy "MS01" at $6F80 into Slot B first without overwriting $6F80.
; -----------------------------------------------------------------------------
MS_CUE = $9E ; Countdown in foreground frames, never delays input.
MS_COMPARE = $9F ; Act 2 only. Never count a second look as a completed call.
MS_CALL_CHANNEL = $9D ; 0 unknown, otherwise 1..4
MS_LAST_CALL = $9C ; Completed transmission: 0 unknown, 1 timestamp, 2 cadence
ms_sound_on:  .byte "RECEIVER: SOUND ON          "
ms_sound_off: .byte "RECEIVER: MUTED             "
ms_prior_lo: .byte <ms_prior_voice,<ms_prior_pulse
ms_prior_hi: .byte >ms_prior_voice,>ms_prior_pulse
MS_SLOT_A = PRG_SAVE_HDR
MS_SLOT_B = PRG_SAVE_HDR + 64
MS_COMMIT_BYTE = $A5

; Validate MS02 slot pointed to by ZP_PLO:HI. Carry=0 valid, Carry=1 invalid.
ms_validate_ms02:
    ldy #0
    lda (ZP_PLO),y
    cmp #'M'
    bne @bad
    iny
    lda (ZP_PLO),y
    cmp #'S'
    bne @bad
    iny
    lda (ZP_PLO),y
    cmp #'0'
    bne @bad
    iny
    lda (ZP_PLO),y
    cmp #'2'
    bne @bad
    ldy #16
    lda (ZP_PLO),y
    cmp #MS_COMMIT_BYTE
    bne @bad

    jsr crc16_init
    ldy #0
@vl:
    lda (ZP_PLO),y
    jsr crc16_update_byte
    iny
    cpy #14
    bne @vl
    ldy #14
    lda ZP_CRC_LO
    cmp (ZP_PLO),y
    bne @bad
    iny
    lda ZP_CRC_HI
    cmp (ZP_PLO),y
    bne @bad
    clc
    rts
@bad:
    sec
    rts

ms_apply_ms02_slot:
    ldy #4
    lda (ZP_PLO),y
    sta ZP_SAVE_GEN_LO
    iny
    lda (ZP_PLO),y
    sta ZP_SAVE_GEN_HI
    iny
    lda (ZP_PLO),y
    and #1
    sta ZP_PAL_MODE
    iny
    lda (ZP_PLO),y
    and #3
    sta ZP_WORLD_SEED
    lda (ZP_PLO),y
    lsr a
    lsr a
    lsr a
    lsr a
    cmp #5
    bcc :+
    lda #0
:
    sta MS_CALL_CHANNEL
    iny
    lda (ZP_PLO),y
    and #3
    sta ZP_ENDINGS_MASK
    beq @set_prior
    lda (ZP_PLO),y
    lsr a
    lsr a
    cmp #3
    bcc :+
    lda #0
:
@set_prior:
    sta MS_LAST_CALL
    iny
    lda (ZP_PLO),y
    and #1
    sta ZP_RT_MODEL_EN
    iny
    lda (ZP_PLO),y
    and #1
    sta ZP_AUDIO_EN
    iny
    lda (ZP_PLO),y
    sta ZP_LFSR_LO
    iny
    lda (ZP_PLO),y
    sta ZP_LFSR_HI
    lda #1
    sta ZP_TOP_K
    lda #16
    sta ZP_INV_TEMP
    rts

ms_sram_load:
    lda #0
    jsr mapper_set_ram_bank

    ; Check Slot A ($6F80)
    lda #<MS_SLOT_A
    sta ZP_PLO
    lda #>MS_SLOT_A
    sta ZP_PLO+1
    jsr ms_validate_ms02
    lda #0
    rol a                           ; 0=valid, 1=invalid
    eor #1
    sta ZP_T0                       ; ZP_T0 = 1 if Slot A valid

    ; Check Slot B ($6FC0)
    lda #<MS_SLOT_B
    sta ZP_PLO
    lda #>MS_SLOT_B
    sta ZP_PLO+1
    jsr ms_validate_ms02
    lda #0
    rol a
    eor #1
    sta ZP_T1                       ; ZP_T1 = 1 if Slot B valid

    lda ZP_T0
    beq @a_inv
    lda ZP_T1
    beq @pick_a                     ; only A valid

    ; Both valid: modular compare (genB - genA); if high bit 0 (diff < $8000), B is newer
    sec
    lda MS_SLOT_B+4
    sbc MS_SLOT_A+4
    lda MS_SLOT_B+5
    sbc MS_SLOT_A+5
    bpl @pick_b
@pick_a:
    lda #<MS_SLOT_A
    sta ZP_PLO
    lda #>MS_SLOT_A
    sta ZP_PLO+1
    lda #0
    sta ZP_SAVE_SLOT
    jmp ms_apply_ms02_slot
@a_inv:
    lda ZP_T1
    beq @try_ms01
@pick_b:
    lda #<MS_SLOT_B
    sta ZP_PLO
    lda #>MS_SLOT_B
    sta ZP_PLO+1
    lda #1
    sta ZP_SAVE_SLOT
    jmp ms_apply_ms02_slot

@try_ms01:
    ; Legacy MS01 migration (reads $6F80, commits into Slot B $6FC0 first!)
    lda PRG_SAVE_HDR+0
    cmp #'M'
    bne @defaults
    lda PRG_SAVE_HDR+1
    cmp #'S'
    bne @defaults
    lda PRG_SAVE_HDR+2
    cmp #'0'
    bne @defaults
    lda PRG_SAVE_HDR+3
    cmp #'1'
    bne @defaults
    jsr crc16_init
    ldy #0
@cl:
    lda PRG_SAVE_HDR,y
    jsr crc16_update_byte
    iny
    cpy #14
    bne @cl
    lda ZP_CRC_LO
    cmp PRG_SAVE_HDR+14
    bne @defaults
    lda ZP_CRC_HI
    cmp PRG_SAVE_HDR+15
    bne @defaults

    lda PRG_SAVE_HDR+4
    and #1
    sta ZP_PAL_MODE
    lda PRG_SAVE_HDR+5
    and #3
    sta ZP_WORLD_SEED
    lda PRG_SAVE_HDR+6
    and #3
    sta ZP_ENDINGS_MASK
    lda PRG_SAVE_HDR+7
    and #1
    sta ZP_RT_MODEL_EN
    lda PRG_SAVE_HDR+8
    and #1
    sta ZP_AUDIO_EN
    lda PRG_SAVE_HDR+9
    sta ZP_LFSR_LO
    lda PRG_SAVE_HDR+10
    sta ZP_LFSR_HI
    lda #1
    sta ZP_TOP_K
    lda #16
    sta ZP_INV_TEMP
    lda #0
    sta MS_CALL_CHANNEL
    sta MS_LAST_CALL
    sta ZP_SAVE_GEN_LO
    sta ZP_SAVE_GEN_HI
    sta ZP_SAVE_SLOT                ; active=0 -> ms_sram_save writes Slot B ($6FC0) first!
    jmp ms_sram_save

@defaults:
    lda #0
    sta MS_CALL_CHANNEL
    sta MS_LAST_CALL
    sta ZP_PAL_MODE
    sta ZP_WORLD_SEED
    sta ZP_ENDINGS_MASK
    sta ZP_REP_PEN
    sta ZP_SAVE_GEN_LO
    sta ZP_SAVE_GEN_HI
    lda #1
    sta ZP_RT_MODEL_EN
    sta ZP_AUDIO_EN
    sta ZP_TOP_K
    sta ZP_SAVE_SLOT                ; active=1 -> first save writes Slot A ($6F80)
    lda #16
    sta ZP_INV_TEMP
    lda #$34
    sta ZP_LFSR_LO
    lda #$12
    sta ZP_LFSR_HI
    ; fall through to save

ms_sram_save:
    lda #0
    jsr mapper_set_ram_bank
    ; Preserve active model CRC across SRAM CRC calculation
    lda ZP_CRC_LO
    pha
    lda ZP_CRC_HI
    pha

    ; Choose INACTIVE slot = ZP_SAVE_SLOT ^ 1
    lda ZP_SAVE_SLOT
    eor #1
    beq @dst_a
    lda #<MS_SLOT_B
    sta ZP_PLO
    lda #>MS_SLOT_B
    sta ZP_PLO+1
    jmp @dst_ok
@dst_a:
    lda #<MS_SLOT_A
    sta ZP_PLO
    lda #>MS_SLOT_A
    sta ZP_PLO+1
@dst_ok:
    ; Increment 16-bit monotonic generation
    inc ZP_SAVE_GEN_LO
    bne :+
    inc ZP_SAVE_GEN_HI
:
    ; 1. Clear target commit marker FIRST (prevents half-written slot looking valid!)
    ldy #16
    lda #$00
    sta (ZP_PLO),y

    ; 2. Write header, generation, payload
    ldy #0
    lda #'M'
    sta (ZP_PLO),y
    iny
    lda #'S'
    sta (ZP_PLO),y
    iny
    lda #'0'
    sta (ZP_PLO),y
    iny
    lda #'2'
    sta (ZP_PLO),y
    iny
    lda ZP_SAVE_GEN_LO
    sta (ZP_PLO),y
    iny
    lda ZP_SAVE_GEN_HI
    sta (ZP_PLO),y
    iny
    lda ZP_PAL_MODE
    sta (ZP_PLO),y
    iny
    lda MS_CALL_CHANNEL
    asl a
    asl a
    asl a
    asl a
    ora ZP_WORLD_SEED
    sta (ZP_PLO),y
    iny
    lda MS_LAST_CALL
    asl a
    asl a
    ora ZP_ENDINGS_MASK
    sta (ZP_PLO),y
    iny
    lda ZP_RT_MODEL_EN
    sta (ZP_PLO),y
    iny
    lda ZP_AUDIO_EN
    sta (ZP_PLO),y
    iny
    lda ZP_LFSR_LO
    sta (ZP_PLO),y
    iny
    lda ZP_LFSR_HI
    sta (ZP_PLO),y
    iny
    lda #TOKENS4NES_ABI_VER
    sta (ZP_PLO),y

    ; 3. Compute CRC-16 over bytes +0..+13 and store at +14..+15
    jsr crc16_init
    ldy #0
@sl:
    lda (ZP_PLO),y
    jsr crc16_update_byte
    iny
    cpy #14
    bne @sl
    ldy #14
    lda ZP_CRC_LO
    sta (ZP_PLO),y
    iny
    lda ZP_CRC_HI
    sta (ZP_PLO),y

    ; 4. Write commit byte $A5 LAST!
    ldy #16
    lda #MS_COMMIT_BYTE
    sta (ZP_PLO),y

    ; Flip active slot index
    lda ZP_SAVE_SLOT
    eor #1
    sta ZP_SAVE_SLOT

    pla
    sta ZP_CRC_HI
    pla
    sta ZP_CRC_LO
    rts

; -----------------------------------------------------------------------------
; PPU Helpers (title-safe rendering, bounded VBlank NMI)
; -----------------------------------------------------------------------------
ppu_wait_vblank:
    bit PPUSTATUS
@lp:
    bit PPUSTATUS
    bpl @lp
    rts

ppu_load_palette:
    bit PPUSTATUS
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #0
    lda ZP_PAL_MODE
    bne @am
@gr:
    lda pal_green,x
    sta PPUDATA
    inx
    cpx #20
    bne @gr
    rts
@am:
    lda pal_amber,x
    sta PPUDATA
    inx
    cpx #20
    bne @am
    rts

ppu_write_str28:
    bit PPUSTATUS
    sta PPUADDR
    stx PPUADDR
    ldy #0
@lp:
    lda (ZP_PLO),y
    sta PPUDATA
    iny
    cpy #28
    bne @lp
    rts

ppu_clear_nt0:
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldy #4
    ldx #0
    lda #$20
@lp:
    sta PPUDATA
    inx
    bne @lp
    dey
    bne @lp
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$C0
    sta PPUADDR
    ldx #0
@colors:
    lda ms_scene_attributes,x
    sta PPUDATA
    inx
    cpx #64
    bne @colors
    rts

ms_scene_attributes:
    .byte $55,$55,$55,$55,$55,$55,$55,$55
    .byte $AA,$FF,$FF,$55,$55,$55,$55,$55
    .byte $AA,$AA,$AA,$AA,$AA,$AA,$AA,$AA
    .byte $55,$55,$55,$55,$55,$55,$55,$55
    .byte $55,$55,$55,$55,$55,$55,$55,$55
    .byte $55,$55,$55,$55,$55,$55,$55,$55
    .byte $55,$55,$55,$55,$55,$55,$55,$55
    .byte $55,$55,$55,$55,$55,$55,$55,$55

ppu_init_inspector_nt2:
    bit PPUSTATUS
    lda #$28
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldy #4
    ldx #0
    lda #$20
@clr:
    sta PPUDATA
    inx
    bne @clr
    dey
    bne @clr

    bit PPUSTATUS
    lda #$2B
    sta PPUADDR
    lda #$C0
    sta PPUADDR
    ldx #64
    lda #0
@attrs:
    sta PPUDATA
    dex
    bne @attrs

    lda #<str_insp_hdr
    sta ZP_PLO
    lda #>str_insp_hdr
    sta ZP_PLO+1
    lda #$28
    ldx #$42
    jsr ppu_write_str28

    lda #<str_insp_sec1
    sta ZP_PLO
    lda #>str_insp_sec1
    sta ZP_PLO+1
    lda #$28
    ldx #$82
    jsr ppu_write_str28

    lda #<str_insp_row_tpl
    sta ZP_PLO
    lda #>str_insp_row_tpl
    sta ZP_PLO+1
    lda #$28
    ldx #$C2
    jsr ppu_write_str28
    lda #$29
    ldx #$02
    jsr ppu_write_str28
    lda #$29
    ldx #$42
    jsr ppu_write_str28
    lda #$29
    ldx #$82
    jsr ppu_write_str28

    lda #<str_insp_kv
    sta ZP_PLO
    lda #>str_insp_kv
    sta ZP_PLO+1
    lda #$2A
    ldx #$02
    jsr ppu_write_str28

    lda #<str_insp_sat
    sta ZP_PLO
    lda #>str_insp_sat
    sta ZP_PLO+1
    lda #$2A
    ldx #$42
    jsr ppu_write_str28

    lda #<str_insp_cfg
    sta ZP_PLO
    lda #>str_insp_cfg
    sta ZP_PLO+1
    lda #$2A
    ldx #$82
    jsr ppu_write_str28

    bit PPUSTATUS
    lda #$2A
    sta PPUADDR
    lda #$95
    sta PPUADDR
    lda ZP_AUDIO_EN
    ora #'0'
    sta PPUDATA

    lda #<str_insp_seed
    sta ZP_PLO
    lda #>str_insp_seed
    sta ZP_PLO+1
    lda #$2A
    ldx #$C2
    jsr ppu_write_str28

    lda ZP_SELFTEST
    cmp #1
    bne @stf
    lda #<str_insp_self_ok
    sta ZP_PLO
    lda #>str_insp_self_ok
    sta ZP_PLO+1
    jmp @dst
@stf:
    lda #<str_insp_self_bd
    sta ZP_PLO
    lda #>str_insp_self_bd
    sta ZP_PLO+1
@dst:
    lda #$2B
    ldx #$02
    jsr ppu_write_str28

    lda #<str_insp_hint
    sta ZP_PLO
    lda #>str_insp_hint
    sta ZP_PLO+1
    lda #$2B
    ldx #$42
    jsr ppu_write_str28
    rts

.ifndef USE_MMC5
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
    ldx #16                         ; 16 pages = 4,096 bytes (ASCII $00-$7F + Kana $80-$FF!)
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

; Helper: write world seed 18-char string (412KHZ CODE: K-04) at PPUADDR (A:X)
ppu_write_world_info:
    bit PPUSTATUS
    sta PPUADDR
    stx PPUADDR
    ; offset = ZP_WORLD_SEED * 18
    lda ZP_WORLD_SEED
    asl a                           ; *2
    sta ZP_T0
    asl a                           ; *4
    asl a                           ; *8
    asl a                           ; *16
    clc
    adc ZP_T0                       ; *18
    tax
    lda #18
    sta ZP_CNT
@lp:
    lda ms_world_tbl,x
    sta PPUDATA
    inx
    dec ZP_CNT
    bne @lp
    rts

; Count bits in ZP_ENDINGS_MASK (0, 1, or 2) -> ASCII '0'..'2'
count_endings_ascii:
    lda #0
    ldx ZP_ENDINGS_MASK
    txa
    and #1
    sta ZP_T0
    txa
    lsr a
    and #1
    clc
    adc ZP_T0
    clc
    adc #'0'
    rts

; -----------------------------------------------------------------------------
; Screen Renderers (called with rendering off during state transitions)
; -----------------------------------------------------------------------------
render_current_screen:
    lda #$00
    sta PPUCTRL
    sta PPUMASK
    jsr ppu_clear_nt0
    ; The title art colors attribute row 1 for the beam. Story screens put a
    ; header there, so keep its color boundary at column 8, after "ACT n:".
    lda ZP_GAME_STATE
    beq @title_attrs
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$C9
    sta PPUADDR
    lda #$AA
    sta PPUDATA
    lda #$55
    sta PPUDATA
@title_attrs:

    lda ZP_GAME_STATE
    beq @r_title
    cmp #GS_ACT1_CHOICE
    bne :+
    jmp @r_a1
:
    cmp #GS_ACT1_LISTEN
    bne :+
    jmp @r_ls
:
    cmp #GS_ACT2_CHOICE
    bne :+
    jmp @r_a2
:
    jmp @r_end

@r_title:
.ifndef LANG_JA
    ; Draw full 10-row 2bpp Cape Orion Lighthouse Diorama (rows 2..11, PPU off!)
    lda #<ms_diorama_r0
    sta ZP_PLO
    lda #>ms_diorama_r0
    sta ZP_PLO+1
    lda #$20
    ldx #$42                        ; row 2: stars + clouds + moon top
    jsr ppu_write_str28

    lda #<ms_diorama_r1
    sta ZP_PLO
    lda #>ms_diorama_r1
    sta ZP_PLO+1
    lda #$20
    ldx #$62                        ; row 3: lighthouse spire + moon bottom
    jsr ppu_write_str28

    lda #<ms_diorama_r2
    sta ZP_PLO
    lda #>ms_diorama_r2
    sta ZP_PLO+1
    lda #$20
    ldx #$82                        ; row 4: lantern dome + beam + MIDNIGHT SIGNAL
    jsr ppu_write_str28

    lda #<ms_diorama_r3
    sta ZP_PLO
    lda #>ms_diorama_r3
    sta ZP_PLO+1
    lda #$20
    ldx #$A2                        ; row 5: gallery balcony + beam fade
    jsr ppu_write_str28

    lda #<ms_diorama_r4
    sta ZP_PLO
    lda #>ms_diorama_r4
    sta ZP_PLO+1
    lda #$20
    ldx #$C2                        ; row 6: striped tower upper + CAPE ORION
    jsr ppu_write_str28

    lda #<ms_diorama_r5
    sta ZP_PLO
    lda #>ms_diorama_r5
    sta ZP_PLO+1
    lda #$20
    ldx #$E2                        ; row 7: striped tower mid + subtitle
    jsr ppu_write_str28

    lda #<ms_diorama_r6
    sta ZP_PLO
    lda #>ms_diorama_r6
    sta ZP_PLO+1
    lda #$21
    ldx #$02                        ; row 8: lighthouse base & arched door
    jsr ppu_write_str28

    lda #<ms_diorama_r7
    sta ZP_PLO
    lda #>ms_diorama_r7
    sta ZP_PLO+1
    lda #$21
    ldx #$22                        ; row 9: rocky cliff + shaded ocean swells
    jsr ppu_write_str28

    lda #<ms_diorama_r8
    sta ZP_PLO
    lda #>ms_diorama_r8
    sta ZP_PLO+1
    lda #$21
    ldx #$42                        ; row 10: cliff base + moonlit sea shimmer
    jsr ppu_write_str28

    lda #<ms_diorama_r9
    sta ZP_PLO
    lda #>ms_diorama_r9
    sta ZP_PLO+1
    lda #$21
    ldx #$82                        ; row 12: CRT receiver top bezel
    jsr ppu_write_str28

    lda #<ms_title_2
    sta ZP_PLO
    lda #>ms_title_2
    sta ZP_PLO+1
    lda #$21
    ldx #$C2                        ; row 14: > TUNE IN (PRESS A/START)
    jsr ppu_write_str28
.else
    lda #<ms_title_0
    sta ZP_PLO
    lda #>ms_title_0
    sta ZP_PLO+1
    lda #$20
    ldx #$82                        ; row 4
    jsr ppu_write_str28

    lda #<ms_title_1
    sta ZP_PLO
    lda #>ms_title_1
    sta ZP_PLO+1
    lda #$20
    ldx #$C2                        ; row 6
    jsr ppu_write_str28

    lda #<ms_title_2
    sta ZP_PLO
    lda #>ms_title_2
    sta ZP_PLO+1
    lda #$21
    ldx #$22                        ; row 9
    jsr ppu_write_str28

    lda #<ms_title_3
    sta ZP_PLO
    lda #>ms_title_3
    sta ZP_PLO+1
    lda #$21
    ldx #$62                        ; row 11
    jsr ppu_write_str28

    lda #<ms_title_4
    sta ZP_PLO
    lda #>ms_title_4
    sta ZP_PLO+1
    lda #$21
    ldx #$A2                        ; row 13
    jsr ppu_write_str28
    ; The kana font occupies the upper tile page. Build a compact coast from
    ; the common low-page pictograms to the right of the localized title.
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$76
    sta PPUADDR
    lda #$07
    sta PPUDATA
    lda #$09
    sta PPUDATA
    sta PPUDATA
    lda #$20
    sta PPUDATA
    lda #$13
    sta PPUDATA
    lda #$20
    sta PPUADDR
    lda #$96
    sta PPUADDR
    lda #$08
    sta PPUDATA
    lda #$20
    sta PPUADDR
    lda #$B4
    sta PPUADDR
    ldx #4
@surf:
    lda #$0A
    sta PPUDATA
    lda #$0B
    sta PPUDATA
    dex
    bne @surf
.endif

    lda ZP_RT_MODEL_EN
    beq @tm_off
    lda #<ms_title_m_on
    sta ZP_PLO
    lda #>ms_title_m_on
    sta ZP_PLO+1
    jmp @tm_dr
@tm_off:
    lda #<ms_title_m_off
    sta ZP_PLO
    lda #>ms_title_m_off
    sta ZP_PLO+1
@tm_dr:
    lda #$22
    ldx #$02                        ; row 16
    jsr ppu_write_str28

    lda #<ms_title_seed
    sta ZP_PLO
    lda #>ms_title_seed
    sta ZP_PLO+1
    lda #$22
    ldx #$42                        ; row 18
    jsr ppu_write_str28
    lda #$22
    ldx #$49
    jsr ppu_write_world_info

    lda #<ms_title_end
    sta ZP_PLO
    lda #>ms_title_end
    sta ZP_PLO+1
    lda #$22
    ldx #$82                        ; row 20
    jsr ppu_write_str28
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$94
    sta PPUADDR
    jsr count_endings_ascii
    sta PPUDATA

    lda #<ms_title_hint1
    sta ZP_PLO
    lda #>ms_title_hint1
    sta ZP_PLO+1
    lda #$22
    ldx #$E2                        ; row 23
    jsr ppu_write_str28

    lda #<ms_title_hint2
    sta ZP_PLO
    lda #>ms_title_hint2
    sta ZP_PLO+1
    lda #$23
    ldx #$22                        ; row 25
    jsr ppu_write_str28
    jmp @enable_ppu

@r_a1:
    lda #<ms_a1_hdr
    sta ZP_PLO
    lda #>ms_a1_hdr
    sta ZP_PLO+1
    lda #$20
    ldx #$82
    jsr ppu_write_str28

    lda #<ms_a1_l1
    sta ZP_PLO
    lda #>ms_a1_l1
    sta ZP_PLO+1
    lda #$21
    ldx #$02
    jsr ppu_write_str28

    lda #$21
    ldx #$42
    jsr ppu_write_world_info

    lda #<ms_a1_l2
    sta ZP_PLO
    lda #>ms_a1_l2
    sta ZP_PLO+1
    lda #$21
    ldx #$82
    jsr ppu_write_str28

    lda #<ms_a1_l3
    sta ZP_PLO
    lda #>ms_a1_l3
    sta ZP_PLO+1
    lda #$21
    ldx #$E2
    jsr ppu_write_str28

    lda #<ms_a1_opt0
    sta ZP_PLO
    lda #>ms_a1_opt0
    sta ZP_PLO+1
    lda #$22
    ldx #$42
    jsr ppu_write_str28

    lda #<ms_a1_opt1
    sta ZP_PLO
    lda #>ms_a1_opt1
    sta ZP_PLO+1
    lda #$22
    ldx #$82
    jsr ppu_write_str28

    ; Draw '>' cursor on chosen option
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda ZP_GAME_CURSOR
    beq @c1_0
    lda #$82
    jmp @c1_p
@c1_0:
    lda #$42
@c1_p:
    sta PPUADDR
    lda #$1E                        ; crisp 2bpp phosphor arrow pointer
    sta PPUDATA

    ldx #<ms_sound_on
    ldy #>ms_sound_on
    lda ZP_AUDIO_EN
    bne :+
    ldx #<ms_sound_off
    ldy #>ms_sound_off
:
    stx ZP_PLO
    sty ZP_PLO+1
    lda #$22
    ldx #$E2                        ; row 23: a clear row below both options
    jsr ppu_write_str28
    lda #<ms_a1_hint
    sta ZP_PLO
    lda #>ms_a1_hint
    sta ZP_PLO+1
    lda #$23
    ldx #$22
    jsr ppu_write_str28
    jmp @enable_ppu

@r_ls:
    ldx MS_LAST_CALL
    beq @no_history
    lda ms_prior_lo-1,x
    sta ZP_PLO
    lda ms_prior_hi-1,x
    sta ZP_PLO+1
    lda #$21
    ldx #$22
    jsr ppu_write_str28
@no_history:
    lda #<ms_ls_hdr
    sta ZP_PLO
    lda #>ms_ls_hdr
    sta ZP_PLO+1
    lda #$20
    ldx #$82
    jsr ppu_write_str28

    lda ZP_GAME_TWIST
    bne @ls_t1
    lda #<ms_ls_auth0
    sta ZP_PLO
    lda #>ms_ls_auth0
    sta ZP_PLO+1
    jmp @ls_at
@ls_t1:
    lda #<ms_ls_auth1
    sta ZP_PLO
    lda #>ms_ls_auth1
    sta ZP_PLO+1
@ls_at:
    lda #$20
    ldx #$E2
    jsr ppu_write_str28

    lda ZP_RT_MODEL_EN
    beq @ls_doff
    lda #<ms_ls_div_live
    sta ZP_PLO
    lda #>ms_ls_div_live
    sta ZP_PLO+1
    jmp @ls_dv
@ls_doff:
    lda #<ms_ls_div_off
    sta ZP_PLO
    lda #>ms_ls_div_off
    sta ZP_PLO+1
@ls_dv:
    lda #$21
    ldx #$42
    jsr ppu_write_str28

    ; Set terminal ring cursor for live generated burst (row 12, col 2)
    lda #2
    sta ZP_CURSOR_X
    lda #12
    sta ZP_CURSOR_Y
    lda #0
    sta ZP_RING_HEAD
    sta ZP_RING_TAIL

    lda ZP_RT_MODEL_EN
    bne @ls_wmsg
    lda #<ms_ls_offmsg
    sta ZP_PLO
    lda #>ms_ls_offmsg
    sta ZP_PLO+1
    lda #$21
    ldx #$A2
    jsr ppu_write_str28
    lda #<ms_ls_done
    sta ZP_PLO
    lda #>ms_ls_done
    sta ZP_PLO+1
    jmp @ls_st
@ls_wmsg:
    lda #<ms_ls_wait
    sta ZP_PLO
    lda #>ms_ls_wait
    sta ZP_PLO+1
@ls_st:
    lda #$23
    ldx #$02
    jsr ppu_write_str28
    jmp @enable_ppu

@r_a2:
    lda #<ms_a2_hdr
    sta ZP_PLO
    lda #>ms_a2_hdr
    sta ZP_PLO+1
    lda #$20
    ldx #$82
    jsr ppu_write_str28

    lda ZP_GAME_TWIST
    bne @c2_t1
    lda #<ms_a2_clue0
    sta ZP_PLO
    lda #>ms_a2_clue0
    sta ZP_PLO+1
    jmp @c2_dr
@c2_t1:
    lda #<ms_a2_clue1
    sta ZP_PLO
    lda #>ms_a2_clue1
    sta ZP_PLO+1
@c2_dr:
    lda #$21
    ldx #$02
    jsr ppu_write_str28

    lda MS_COMPARE
    beq @single
    ldx ZP_GAME_TWIST
    lda @other_lo,x
    sta ZP_PLO
    lda @other_hi,x
    sta ZP_PLO+1
    lda #$20
    ldx #$C2
    jsr ppu_write_str28
    jmp @single
@other_lo: .byte <ms_a2_clue1,<ms_a2_clue0
@other_hi: .byte >ms_a2_clue1,>ms_a2_clue0
@single:

    lda #$21
    ldx #$42
    jsr ppu_write_world_info

    lda #<ms_a2_q
    sta ZP_PLO
    lda #>ms_a2_q
    sta ZP_PLO+1
    lda #$21
    ldx #$A2
    jsr ppu_write_str28

    lda #<ms_a2_opt0
    sta ZP_PLO
    lda #>ms_a2_opt0
    sta ZP_PLO+1
    lda #$22
    ldx #$22
    jsr ppu_write_str28

    lda #<ms_a2_opt1
    sta ZP_PLO
    lda #>ms_a2_opt1
    sta ZP_PLO+1
    lda #$22
    ldx #$62
    jsr ppu_write_str28

    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda ZP_GAME_CURSOR
    beq @c2_0
    lda #$62
    jmp @c2_p
@c2_0:
    lda #$22
@c2_p:
    sta PPUADDR
    lda #$1E                        ; crisp 2bpp phosphor arrow pointer
    sta PPUDATA

    jsr ms_pair_known
    bcc @no_witness
    lda #<ms_witness
    sta ZP_PLO
    lda #>ms_witness
    sta ZP_PLO+1
    lda #$22
    ldx #$C2
    jsr ppu_write_str28
@no_witness:
    lda #<ms_a2_hint
    sta ZP_PLO
    lda #>ms_a2_hint
    sta ZP_PLO+1
    lda #$23
    ldx #$22
    jsr ppu_write_str28
    jmp @enable_ppu

@r_end:
    lda ZP_GAME_ENDING
    bne @end1
    lda #<ms_e0_hdr
    sta ZP_PLO
    lda #>ms_e0_hdr
    sta ZP_PLO+1
    lda #$20
    ldx #$82
    jsr ppu_write_str28
    lda #<ms_e0_l1
    sta ZP_PLO
    lda #>ms_e0_l1
    sta ZP_PLO+1
    lda #$21
    ldx #$02
    jsr ppu_write_str28
    lda #<ms_e0_l2
    sta ZP_PLO
    lda #>ms_e0_l2
    sta ZP_PLO+1
    lda #$21
    ldx #$42
    jsr ppu_write_str28
    lda #<ms_e0_l3
    sta ZP_PLO
    lda #>ms_e0_l3
    sta ZP_PLO+1
    lda #$21
    ldx #$82
    jsr ppu_write_str28
    lda #<ms_e0_l4
    sta ZP_PLO
    lda #>ms_e0_l4
    sta ZP_PLO+1
    lda #$21
    ldx #$C2
    jsr ppu_write_str28
    jmp @end_ft
@end1:
    lda #<ms_e1_hdr
    sta ZP_PLO
    lda #>ms_e1_hdr
    sta ZP_PLO+1
    lda #$20
    ldx #$82
    jsr ppu_write_str28
    lda #<ms_e1_l1
    sta ZP_PLO
    lda #>ms_e1_l1
    sta ZP_PLO+1
    lda #$21
    ldx #$02
    jsr ppu_write_str28
    lda #<ms_e1_l2
    sta ZP_PLO
    lda #>ms_e1_l2
    sta ZP_PLO+1
    lda #$21
    ldx #$42
    jsr ppu_write_str28
    lda #<ms_e1_l3
    sta ZP_PLO
    lda #>ms_e1_l3
    sta ZP_PLO+1
    lda #$21
    ldx #$82
    jsr ppu_write_str28
    lda #<ms_e1_l4
    sta ZP_PLO
    lda #>ms_e1_l4
    sta ZP_PLO+1
    lda #$21
    ldx #$C2
    jsr ppu_write_str28
@end_ft:
    ; Display Act 1 evidence note (proves 2x2 matrix: Act 1 choice visibly shapes ending!)
    lda ZP_GAME_TWIST
    bne @ev_t1
    lda #<ms_ev0_note
    sta ZP_PLO
    lda #>ms_ev0_note
    sta ZP_PLO+1
    jmp @ev_dr
@ev_t1:
    lda #<ms_ev1_note
    sta ZP_PLO
    lda #>ms_ev1_note
    sta ZP_PLO+1
@ev_dr:
    lda #$22
    ldx #$22
    jsr ppu_write_str28

    lda #$22
    ldx #$62
    jsr ppu_write_world_info

    lda #<ms_end_hint
    sta ZP_PLO
    lda #>ms_end_hint
    sta ZP_PLO+1
    lda #$23
    ldx #$22
    jsr ppu_write_str28

@enable_ppu:
    ; Wait for VBlank before re-enabling rendering so 2C02 never shows a 1-frame mid-scanline scroll tear (#19/#24)
    jsr ppu_wait_vblank
    bit PPUSTATUS
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$FF
    sta ZP_LAST_PHASE               ; force initial progress draw when burst starts
    lda ZP_VIEW_MODE
    beq @en_nt0
    lda #$82
    jmp @en_set
@en_nt0:
    lda #$80
@en_set:
    sta PPUCTRL
    lda #$0E                        ; BG enabled, sprites disabled (zero wasted OAM DMA, #24)
    sta PPUMASK
    rts

; -----------------------------------------------------------------------------
; NMI Handler (60 Hz VBlank, strictly fixed bank, zero mapper writes, < 1,900 cyc!)
; -----------------------------------------------------------------------------
nmi_handler:
    pha
    txa
    pha
    tya
    pha

    inc ZP_FRAME_LO
    bne :+
    inc ZP_FRAME_MID
    bne :+
    inc ZP_FRAME_HI
:
    inc ZP_BLINK

    ; NOTE (#24): Sprites are disabled (PPUMASK=$0E); skipping unused OAMDMA
    ; saves 513/514 VBlank cycles every frame!

    ; Live palette reload uses this VBlank slot
    lda ZP_UI_DIRTY
    and #$01
    beq @no_pal
    lda ZP_UI_DIRTY
    and #$FE
    sta ZP_UI_DIRTY
    jsr ppu_load_palette
    jmp @finish_ppu
@no_pal:

    ; Zero-blank cursor move update (bit 1 of ZP_UI_DIRTY, #24)
    lda ZP_UI_DIRTY
    and #$02
    beq @no_cur_upd
    lda ZP_UI_DIRTY
    and #$FD
    sta ZP_UI_DIRTY
    lda ZP_GAME_STATE
    cmp #GS_ACT1_CHOICE
    beq @cur_a1
    cmp #GS_ACT2_CHOICE
    bne @no_cur_upd
    ; Act 2 choice cursor rows: $2222 (opt 0) / $2262 (opt 1)
    ldx #$22
    ldy #$62
    jmp @cur_write
@cur_a1:
    ; Act 1 choice cursor rows: $2242 (opt 0) / $2282 (opt 1)
    ldx #$42
    ldy #$82
@cur_write:
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    stx PPUADDR
    lda ZP_GAME_CURSOR
    bne @cw_sp0
    lda #$1E
    jmp @cw_p0
@cw_sp0:
    lda #' '
@cw_p0:
    sta PPUDATA
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    sty PPUADDR
    lda ZP_GAME_CURSOR
    beq @cw_sp1
    lda #$1E
    jmp @cw_p1
@cw_sp1:
    lda #' '
@cw_p1:
    sta PPUDATA
@no_cur_upd:

    ; Drain up to 3 chars/frame from RAM_UI_RING to NT0 ($2000)
    lda #3
    sta ZP_NMI_TMP0
@ring_lp:
    lda ZP_RING_TAIL
    cmp ZP_RING_HEAD
    beq @ring_done
    tax
    lda RAM_UI_RING,x
    sta ZP_NMI_TMP1
    inx
    txa
    and #$3F
    sta ZP_RING_TAIL

    lda ZP_CURSOR_X
    cmp #30
    bcc @wr_ch
    lda #2
    sta ZP_CURSOR_X
    inc ZP_CURSOR_Y
    lda ZP_CURSOR_Y
    cmp #21
    bcc @wr_ch
    lda #12
    sta ZP_CURSOR_Y
@wr_ch:
    lda ZP_CURSOR_Y
    lsr a
    lsr a
    lsr a
    ora #$20
    sta ZP_NMI_PTR+1
    lda ZP_CURSOR_Y
    asl a
    asl a
    asl a
    asl a
    asl a
    ora ZP_CURSOR_X
    sta ZP_NMI_PTR
    bit PPUSTATUS
    lda ZP_NMI_PTR+1
    sta PPUADDR
    lda ZP_NMI_PTR
    sta PPUADDR
    lda ZP_NMI_TMP1
    sta PPUDATA
    inc ZP_CURSOR_X
    dec ZP_NMI_TMP0
    bne @ring_lp
@ring_done:

    lda ZP_VIEW_MODE
    beq @hud_game
    jmp @hud_inspector

@hud_game:
    ; Dirty-tracked live progress bar on Row 22 ($22C2) ONLY when ZP_PHASE changed (#24)
    lda ZP_RUNNING
    bne :+
    jmp @finish_ppu
:
    lda ZP_PHASE
    cmp ZP_LAST_PHASE
    bne :+
    jmp @finish_ppu
:
    sta ZP_LAST_PHASE
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$C2
    sta PPUADDR
    lda #'['
    sta PPUDATA
    ldx #1
@blp:
    cpx ZP_PHASE
    bcc @bfull
    beq @bfull
    lda #$1D                        ; dim 2bpp recessed LED slot
    jmp @bput
@bfull:
    lda #$1C                        ; glowing 2bpp LED pip
@bput:
    sta PPUDATA
    inx
    cpx #25
    bne @blp
    lda #']'
    sta PPUDATA
    jmp @finish_ppu

@hud_inspector:
    lda ZP_BLINK
    and #$01
    bne @insp_stats
    lda ZP_BLINK
    lsr a
    and #$03
    sta ZP_NMI_TMP0
    tax
    lda insp_row_hi,x
    bit PPUSTATUS
    sta PPUADDR
    lda insp_row_lo,x
    sta PPUADDR
    lda #'#'
    sta PPUDATA
    lda ZP_NMI_TMP0
    clc
    adc #'1'
    sta PPUDATA
    lda #' '
    sta PPUDATA
    lda #'I'
    sta PPUDATA
    lda #'D'
    sta PPUDATA
    lda #':'
    sta PPUDATA
    lda ZP_NMI_TMP0
    asl a
    sta ZP_NMI_PTR                  ; preserve slot*2 across nmi_put_hex_byte (clobbers X!)
    tax
    lda RAM_TOP4_ID+1,x
    jsr nmi_put_hex_byte
    ldx ZP_NMI_PTR
    lda RAM_TOP4_ID+0,x
    jsr nmi_put_hex_byte
    lda #' '
    sta PPUDATA
    sta PPUDATA
    lda #'L'
    sta PPUDATA
    lda #'O'
    sta PPUDATA
    lda #'G'
    sta PPUDATA
    lda #':'
    sta PPUDATA
    ldx ZP_NMI_PTR
    lda RAM_TOP4_VAL+1,x
    jsr nmi_put_hex_byte
    ldx ZP_NMI_PTR
    lda RAM_TOP4_VAL+0,x
    jsr nmi_put_hex_byte
    jmp @finish_ppu

@insp_stats:
    bit PPUSTATUS
    lda #$2A
    sta PPUADDR
    lda #$09
    sta PPUADDR
    lda ZP_POS
    jsr nmi_put_hex_byte
    bit PPUSTATUS
    lda #$2A
    sta PPUADDR
    lda #$1B
    sta PPUADDR
    lda ZP_RT_STATE
    jsr nmi_put_hex_byte
    bit PPUSTATUS
    lda #$2A
    sta PPUADDR
    lda #$4A
    sta PPUADDR
    lda ZP_SAT_HI
    jsr nmi_put_hex_byte
    lda ZP_SAT_LO
    jsr nmi_put_hex_byte
    bit PPUSTATUS
    lda #$2A
    sta PPUADDR
    lda #$CC
    sta PPUADDR
    lda ZP_LFSR_HI
    jsr nmi_put_hex_byte
    lda ZP_LFSR_LO
    jsr nmi_put_hex_byte

    bit PPUSTATUS
    lda #$2A
    sta PPUADDR
    lda #$D6
    sta PPUADDR
    lda ZP_CRC_HI
    jsr nmi_put_hex_byte
    lda ZP_CRC_LO
    jsr nmi_put_hex_byte

@finish_ppu:
    bit PPUSTATUS
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda ZP_VIEW_MODE
    beq @c_nt0
    lda #$82
    jmp @c_set
@c_nt0:
    lda #$80
@c_set:
    sta PPUCTRL

    jsr apu_service_nmi
    jsr nmi_read_controller

    ; Global SELECT toggles Model Inspector ($2800) anytime!
    lda ZP_PAD_NEW
    and #BTN_SELECT
    beq @no_sel
    lda ZP_VIEW_MODE
    eor #1
    sta ZP_VIEW_MODE
@no_sel:
    ; If currently generating in Act 1 Listen, pressing B requests safe layer-boundary cancel!
    lda ZP_RUNNING
    beq @not_run
    lda ZP_VIEW_MODE                ; in the inspector B is the palette key
    bne @not_run
    lda ZP_PAD_NEW
    and #BTN_B
    beq @not_run
    lda #1
    sta ZP_RT_CANCEL_REQ
@not_run:
    ; Push non-zero rising edges into lock-free SPSC pad queue RAM_PAD_Q (#24)
    ; NMI exclusively writes ZP_PAD_HEAD; Main exclusively writes ZP_PAD_TAIL!
    lda ZP_PAD_NEW
    beq @pad_q_done
    ldx ZP_PAD_HEAD
    txa
    clc
    adc #1
    and #$07
    cmp ZP_PAD_TAIL
    beq @pad_q_done                 ; queue full: never overwrite unread tail
    pha
    lda ZP_PAD_NEW
    sta RAM_PAD_Q,x
    pla
    sta ZP_PAD_HEAD
@pad_q_done:

    pla
    tay
    pla
    tax
    pla
    rti

nmi_put_hex_byte:
    sta ZP_NMI_TMP1
    lsr a
    lsr a
    lsr a
    lsr a
    tax
    lda hex_digits,x
    sta PPUDATA
    lda ZP_NMI_TMP1
    and #$0F
    tax
    lda hex_digits,x
    sta PPUDATA
    rts

nmi_read_controller:
    lda ZP_PAD_CUR
    sta ZP_PAD_PREV
    lda #1
    sta JOY1
    lda #0
    sta JOY1
    ldx #8
@lp:
    lda JOY1
    lsr a
    rol ZP_PAD_CUR
    dex
    bne @lp
    lda ZP_PAD_PREV
    eor #$FF
    and ZP_PAD_CUR
    sta ZP_PAD_NEW
    rts

irq_handler:
    rti

; Consume next rising-edge pad event from lock-free SPSC queue RAM_PAD_Q (#24)
; Zero race with NMI: Main reads ZP_PAD_HEAD and exclusively writes ZP_PAD_TAIL.
poll_latched_pad:
    ldx ZP_PAD_TAIL
    cpx ZP_PAD_HEAD
    beq @pq_empty
    lda RAM_PAD_Q,x
    pha
    inx
    txa
    and #$07
    sta ZP_PAD_TAIL
    pla
    rts
@pq_empty:
    lda #0
    rts

; Wait for next NMI frame (16.6 ms)
wait_frame:
    lda ZP_FRAME_LO
@wf:
    cmp ZP_FRAME_LO
    beq @wf
    rts

; -----------------------------------------------------------------------------
; Reset & Main Game Loop
; -----------------------------------------------------------------------------
reset_handler:
    sei
    cld
    ldx #$40
    stx APU_FRAME
    ldx #$FF
    txs
    inx
    stx PPUCTRL
    stx PPUMASK
    stx $4010

    jsr ppu_wait_vblank
    jsr ppu_wait_vblank

    lda #0
    tax
@zr:
    sta $0000,x
    sta $0300,x
    sta $0400,x
    sta $0500,x
    sta $0600,x
    sta $0700,x
    inx
    bne @zr

    ; Hide all OAM sprites off-screen
    lda #$FE
    tax
@zo:
    sta $0200,x
    inx
    bne @zo

    ; Initialize reusable 6502 transformer runtime (#12 ABI!)
    jsr rt_init
    jsr apu_init

.ifndef USE_MMC5
    jsr sxrom_upload_chr_ram
.endif

    ; Restore battery-backed Midnight Signal checkpoint
    jsr ms_sram_load
    jsr ppu_load_palette
    jsr ppu_init_inspector_nt2

    ; Pre-seed live controller state BEFORE enabling NMI so holding START across
    ; reset/title boundary never triggers a spurious edge or double-start (#19/#24)!
    jsr nmi_read_controller
    lda ZP_PAD_CUR
    sta ZP_PAD_PREV
    lda #0
    sta ZP_PAD_NEW
    sta ZP_PAD_HEAD
    sta ZP_PAD_TAIL

    lda #GS_TITLE
    sta ZP_GAME_STATE
    lda #0
    sta ZP_GAME_CURSOR
    sta ZP_VIEW_MODE
    lda #1
    sta ZP_GAME_REDRAW

main_loop:
    lda ZP_GAME_REDRAW
    beq @no_redraw
    lda #0
    sta ZP_GAME_REDRAW
    jsr render_current_screen
@no_redraw:
    jsr wait_frame
    jsr ms_story_sound
    jsr poll_latched_pad
    sta ZP_T2
    beq main_loop

    ; When Inspector view is active, ignore game navigation buttons except B palette
    lda ZP_VIEW_MODE
    beq @dispatch
    lda ZP_T2
    and #BTN_B
    beq main_loop
    lda ZP_PAL_MODE
    eor #1
    sta ZP_PAL_MODE
    lda ZP_UI_DIRTY
    ora #$01
    sta ZP_UI_DIRTY
    jmp main_loop

@dispatch:
    lda ZP_GAME_STATE
    beq @on_title
    cmp #GS_ACT1_CHOICE
    beq @on_a1
    cmp #GS_ACT1_LISTEN
    bne :+
    jmp ms_on_ls
:
    cmp #GS_ACT2_CHOICE
    bne :+
    jmp ms_on_a2
:
    jmp ms_on_end

; --- STATE 0: TITLE ---
@on_title:
    lda ZP_T2
    and #BTN_B
    beq @t_no_b
    lda ZP_PAL_MODE
    eor #1
    sta ZP_PAL_MODE
    lda ZP_UI_DIRTY
    ora #$01
    sta ZP_UI_DIRTY
    jsr ms_sram_save
    jmp main_loop
@t_no_b:
    lda ZP_T2
    and #(BTN_UP | BTN_DOWN)
    beq @t_no_ud
    lda ZP_RT_MODEL_EN
    eor #1
    sta ZP_RT_MODEL_EN
    jsr ms_sram_save                ; persist title preference immediately (#21)
    lda #1
    sta ZP_GAME_REDRAW
    jmp main_loop
@t_no_ud:
    lda ZP_T2
    and #(BTN_LEFT | BTN_RIGHT)
    beq @t_no_lr
    inc ZP_WORLD_SEED
    lda ZP_WORLD_SEED
    and #$03
    sta ZP_WORLD_SEED
    jsr ms_sram_save                ; persist title preference immediately (#21)
    lda #1
    sta ZP_GAME_REDRAW
    jmp main_loop
@t_no_lr:
    lda ZP_T2
    and #(BTN_A | BTN_START)
    beq @t_done
    lda #GS_ACT1_CHOICE
    sta ZP_GAME_STATE
    lda #0
    sta ZP_GAME_CURSOR
    lda #1
    sta ZP_GAME_REDRAW
@t_done:
    jmp main_loop

; --- STATE 1: ACT 1 CHOICE ("CORRECTION FOR RECORD") ---
@on_a1:
    lda ZP_T2
    and #(BTN_UP | BTN_DOWN)
    beq @a1_no_ud
    lda ZP_GAME_CURSOR
    eor #1
    sta ZP_GAME_CURSOR
    ; Zero-blank cursor update via NMI VBlank (no screen blank / no flicker, #24)
    lda ZP_UI_DIRTY
    ora #$02
    sta ZP_UI_DIRTY
    jmp main_loop
@a1_no_ud:
    lda ZP_T2
    and #(BTN_LEFT | BTN_RIGHT)
    beq @keep_sound
    lda ZP_AUDIO_EN
    eor #1
    sta ZP_AUDIO_EN
    lda #1
    sta ZP_GAME_REDRAW
    sta ZP_SFX_REQ
    jsr ms_sram_save
    jmp main_loop
@keep_sound:
    lda ZP_T2
    and #BTN_B
    beq @a1_no_b
    ; Pre-seed live controller state BEFORE enabling NMI so holding START across
    ; reset/title boundary never triggers a spurious edge or double-start (#19/#24)!
    jsr nmi_read_controller
    lda ZP_PAD_CUR
    sta ZP_PAD_PREV
    lda #0
    sta ZP_PAD_NEW
    sta ZP_PAD_HEAD
    sta ZP_PAD_TAIL

    lda #GS_TITLE
    sta ZP_GAME_STATE
    lda #1
    sta ZP_GAME_REDRAW
    jmp main_loop
@a1_no_b:
    lda ZP_T2
    and #(BTN_A | BTN_START)
    beq @a1_done
    lda ZP_GAME_CURSOR
    sta ZP_GAME_TWIST
    asl a
    ora #1
    sta ZP_SFX_REQ
    lda #GS_ACT1_LISTEN
    sta ZP_GAME_STATE
    lda #0
    sta ZP_GAME_CANCELLED
    jsr render_current_screen
    jsr run_act1_burst
@a1_done:
    jmp main_loop

ms_pair_known:
    ldx ZP_WORLD_SEED
    inx
    cpx MS_CALL_CHANNEL
    bne @missing
    lda ZP_GAME_TWIST
    eor #1
    clc
    adc #1
    cmp MS_LAST_CALL
    beq @found
@missing:
    clc
    rts
@found:
    sec
    rts

; --- Execute bounded 4-token live 6502 burst via rt_begin_job / rt_step ---
run_act1_burst:
    lda ZP_RT_MODEL_EN
    bne :+
    rts                             ; authored-only mode: zero wait!
:

    jsr ms_pair_known
    bcc @single
    ldx #<ms_prompt_pair_time
    ldy #>ms_prompt_pair_time
    lda ZP_GAME_TWIST
    beq @pair
    ldx #<ms_prompt_pair_taps
    ldy #>ms_prompt_pair_taps
@pair:
    stx ZP_RT_PROMPT_PTR
    sty ZP_RT_PROMPT_PTR+1
    lda #3
    bne @length
@single:
    ; Select prompt pointer based on player's Act 1 twist (0 vs 1)
    lda ZP_GAME_TWIST
    bne @p_t1
    lda #<ms_prompt_twist0
    sta ZP_RT_PROMPT_PTR
    lda #>ms_prompt_twist0
    sta ZP_RT_PROMPT_PTR+1
    lda #3                          ; BOS + " She was"
    bne @length
@p_t1:
    lda #<ms_prompt_twist1
    sta ZP_RT_PROMPT_PTR
    lda #>ms_prompt_twist1
    sta ZP_RT_PROMPT_PTR+1
    lda #2                          ; BOS + " He"
@length:
    sta ZP_RT_PROMPT_LEN
    lda #4                          ; bounded 4-token live burst
    sta ZP_RT_MAX_GEN
    jsr rt_begin_job
    bcc :+
    jmp @burst_err                  ; refused (self-test error / bounds) -> safe fallback!
:
    sta ZP_GAME_JOB_ID

@step_lp:
    jsr rt_step
    cmp #RT_CANCEL
    beq @burst_cancelled
    cmp #RT_BUSY
    beq @step_lp
    cmp #RT_FRAG
    beq @emit_frag
    cmp #RT_DONE
    beq @emit_last
    jmp @burst_err

@emit_frag:
    jsr push_checked_frag
    jmp @step_lp

@emit_last:
    jsr push_checked_frag
    ; Draw completion prompt on Row 24 ($2302) cleanly after ring drains
    jsr wait_frame
    jsr wait_frame
    lda #$00
    sta PPUCTRL
    sta PPUMASK
    lda #<ms_ls_done
    sta ZP_PLO
    lda #>ms_ls_done
    sta ZP_PLO+1
    lda #$23
    ldx #$02
    jsr ppu_write_str28
    bit PPUSTATUS
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$80
    sta PPUCTRL
    lda #$0E
    sta PPUMASK
    lda #3
    sta ZP_SFX_REQ
    jmp ms_flush_pad

@burst_cancelled:
    lda #1
    sta ZP_GAME_CANCELLED
@burst_err:
    jsr wait_frame
    lda #$00
    sta PPUCTRL
    sta PPUMASK
    lda #<ms_ls_skip
    sta ZP_PLO
    lda #>ms_ls_skip
    sta ZP_PLO+1
    lda #$21
    ldx #$E2
    jsr ppu_write_str28
    lda #<ms_ls_done
    sta ZP_PLO
    lda #>ms_ls_done
    sta ZP_PLO+1
    lda #$23
    ldx #$02
    jsr ppu_write_str28
    bit PPUSTATUS
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$80
    sta PPUCTRL
    lda #$0E
    sta PPUMASK
@burst_done:
    ; Presses queued while the burst ran would otherwise skip the listen
    ; screen as soon as main_loop resumes. Main owns the tail, so this is safe.
ms_flush_pad:
    lda ZP_PAD_HEAD
    sta ZP_PAD_TAIL
    rts

; Checked fragment copy using rt_get_fragment(ZP_GAME_JOB_ID) (rejects stale IDs!)
push_checked_frag:
    lda ZP_GAME_JOB_ID
    jsr rt_get_fragment
    beq @pf_done
    sta ZP_CNT
    ldy #0
@pf_lp:
    lda PRG_TOK_BUF,y
    jsr ui_ring_push
    iny
    cpy ZP_CNT
    bne @pf_lp
@pf_done:
    rts

; --- STATE 2: ACT 1 LISTEN (after burst finishes or is cancelled) ---
ms_on_ls:
    lda ZP_T2
    and #(BTN_A | BTN_START)
    beq @ls_done
    lda #GS_ACT2_CHOICE
    sta ZP_GAME_STATE
    lda #0
    sta MS_COMPARE
    sta ZP_GAME_CURSOR
    lda #1
    sta ZP_GAME_REDRAW
@ls_done:
    jmp main_loop

; --- STATE 3: ACT 2 DECISION ---
; Let players hear the replay code and the ferry's reply. All clues are
; readable when muted. Leaving either screen cuts off pending notes.
ms_story_sound:
    lda MS_CUE
    beq @return
    dec MS_CUE
    ldx ZP_AUDIO_EN
    beq @return
    ldx ZP_GAME_STATE
    cpx #GS_ACT2_CHOICE
    bne @reply
    cmp #21
    beq @tap
    cmp #11
    beq @tap
    cmp #1
    bne @return
@tap:
    lda #1
    sta ZP_SFX_REQ
    rts
@reply:
    cpx #GS_ENDING
    bne @return
    cmp #25
    beq @horn
    cmp #1
    bne @return
@horn:
    lda #$86
    sta APU_SQ1_VOL
    lda #0
    sta APU_SQ1_SWP
    lda #$C0
    sta APU_SQ1_LO
    lda #$1A
    sta APU_SQ1_HI
@return:
    rts

ms_on_a2:
    lda ZP_T2
    and #BTN_B
    beq @pick
    lda MS_COMPARE
    eor #1
    sta MS_COMPARE
    beq :+
    lda #21
:
    sta MS_CUE
    lda #1
    sta ZP_GAME_REDRAW
    jmp main_loop
@pick:
    lda ZP_T2
    and #(BTN_UP | BTN_DOWN)
    beq @a2_no_ud
    lda ZP_GAME_CURSOR
    eor #1
    sta ZP_GAME_CURSOR
    ; Zero-blank cursor update via NMI VBlank (no screen blank / no flicker, #24)
    lda ZP_UI_DIRTY
    ora #$02
    sta ZP_UI_DIRTY
    jmp main_loop
@a2_no_ud:
    lda ZP_T2
    and #(BTN_A | BTN_START)
    beq @a2_done
    lda ZP_GAME_CURSOR
    sta ZP_GAME_ENDING
    ; Record reached ending in persistent bitmask (bit 0 or bit 1)
    beq @set_e0
    lda ZP_ENDINGS_MASK
    ora #$02
    jmp @st_em
@set_e0:
    lda ZP_ENDINGS_MASK
    ora #$01
@st_em:
    sta ZP_ENDINGS_MASK
    ldx ZP_GAME_TWIST
    inx
    stx MS_LAST_CALL
    ldx ZP_WORLD_SEED
    inx
    stx MS_CALL_CHANNEL
    jsr ms_sram_save
    lda #GS_ENDING
    sta ZP_GAME_STATE
    lda ZP_GAME_ENDING
    bne :+
    lda #25
    bne @set_cue
:
    lda #0
@set_cue:
    sta MS_CUE
    lda #1
    sta ZP_GAME_REDRAW
    ; Emit game-ending milestone marker ($FE -> $004F) for replay verification
    lda #$FE
    sta ZP_DIAG_SIG
@a2_done:
    jmp main_loop

; --- STATE 4: ENDING ---
ms_on_end:
    lda ZP_T2
    and #(BTN_A | BTN_B | BTN_START)
    beq @e_done
    lda #0
    sta MS_CUE
    lda ZP_T2
    and #BTN_A
    beq @e_no_a
    lda #GS_ACT1_CHOICE
    sta ZP_GAME_STATE
    lda #0
    sta ZP_GAME_CURSOR
    lda #1
    sta ZP_GAME_REDRAW
    jmp main_loop
@e_no_a:
    lda ZP_T2
    and #(BTN_B | BTN_START)
    beq @e_done
    jsr ms_sram_save
    ; Pre-seed live controller state BEFORE enabling NMI so holding START across
    ; reset/title boundary never triggers a spurious edge or double-start (#19/#24)!
    jsr nmi_read_controller
    lda ZP_PAD_CUR
    sta ZP_PAD_PREV
    lda #0
    sta ZP_PAD_NEW
    sta ZP_PAD_HEAD
    sta ZP_PAD_TAIL

    lda #GS_TITLE
    sta ZP_GAME_STATE
    lda #1
    sta ZP_GAME_REDRAW
@e_done:
    jmp main_loop

; SXROM Fixed-Bank Page-Aligned Quarter-Square Tables (2 KiB)
.ifndef USE_MMC5
.align 256
QSQ_B_LO: .incbin "tables/lut_qsq_biased_lo.bin"
QSQ_B_HI: .incbin "tables/lut_qsq_biased_hi.bin"
QSQ_P_LO: .incbin "tables/lut_qsq_plain_lo.bin"
QSQ_P_HI: .incbin "tables/lut_qsq_plain_hi.bin"
.endif
