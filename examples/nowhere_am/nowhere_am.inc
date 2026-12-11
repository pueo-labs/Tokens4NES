; =============================================================================
; Nowhere AM - Fresh Procedural & Spoken NES Radio Prototype (Issue #31)
; =============================================================================
; Independent SXROM reference cart on tokens4nes_rt_bundle.inc.
;   - Transactional dual-slot monotonic boot counter ("NA01" at $6F80 / $6FC0)
;     steps with coprime stride (+17 mod 64) across 64 distinct non-repeating
;     Versioned Edition Cards (4 Towns x 4 Callsigns x 4 Local Rules) on every
;     healthy SRAM cold boot! Never claims infinite randomness; fixed-seed repro
;     override (SELECT) replays Edition #0 deterministically.
;   - Immediate authored station ident + 2A03 tuning crackle/chime + opening
;     local quirk + caller beat + callback sign-off.
;   - Optional A: ON-AIR LIVE SEGMENT runs bounded 4-token 6502 stories260K
;     generation on-cart and voices the generated ASCII via pure-6502 2A03
;     Pulse/Triangle/Noise formant synth (honestly labeled EXP SYNTH + captions).
; =============================================================================

.include "tables/table_defs.inc"
.include "src/zp_defs.inc"
.include "src/nes_hw.inc"

ZP_NA_ED_ID     = $B0   ; active edition ID (0..63, stepped by +17 mod 64 each cold boot)
ZP_NA_TOWN      = $B1   ; 0..3
ZP_NA_STATION   = $B2   ; 0..3
ZP_NA_QUIRK     = $B3   ; 0..3
ZP_NA_LIVE      = $B4   ; 1=generating on-air live segment
ZP_NA_REQ_ID    = $B5
ZP_NA_DIRTY     = $B6   ; bit0=hdr+card, bit1=pal, bit2=clr_seg, bit3=status
ZP_NA_COL       = $B7
ZP_NA_R_HEAD    = $B8
ZP_NA_R_TAIL    = $B9
ZP_NA_PAD_NEW   = $BA
ZP_NA_PAD_OLD   = $BB
ZP_NA_PTR       = $BC   ; 2B ($BC-$BD)
ZP_NA_SLOT      = $BE   ; active transactional NA01 slot (0 or 1)
ZP_NA_MODEL_ON  = $BF   ; 1=LIVE+EXP SYNTH, 0=AUTH instant control

NA_RING         = $0280 ; 64-byte ASCII caption ring ($0280-$02BF)
NA_VOICE_BUF    = $02C0 ; 32-byte live spoken ASCII buffer ($02C0-$02DF)
NA_VOICE_LEN    = $02E0 ; length of spoken buffer
NA_BOOT_GEN_LO  = $02E1 ; monotonic boot counter lo
NA_BOOT_GEN_HI  = $02E2 ; monotonic boot counter hi
NA_MUTED        = $02E3 ; 0=SFX+$4011 DAC ON, 1=CAPTIONS ONLY (muted!)

NA_CODE_EDIT    = $02E4
NA_CODE_VALUE   = $02E5 ; two octal digits, six bits total
NA_SLOT_A       = PRG_SAVE_HDR
NA_SLOT_B       = PRG_SAVE_HDR + 64
NA_COMMIT       = $A5

NA_AIR_FRAMES = $02EF ; fixed slot duration, zero for an open microphone
NA_OVERTIME = $02F0 ; foreground selects the current edition's written closer

NA_START_HELD = $02F1

reset_handler:
    sei
    cld
    ldx #$40
    stx $4017
    ldx #$FF
    txs
    inx
    stx PPUCTRL
    stx PPUMASK
    stx $4010
    bit PPUSTATUS
@v1: bit PPUSTATUS
    bpl @v1
    lda #0
    tax
@zr:
    sta $0000,x
    sta $0200,x
    sta $0300,x
    sta $0400,x
    sta $0500,x
    sta $0600,x
    sta $0700,x
    inx
    bne @zr
@v2: bit PPUSTATUS
    bpl @v2

    jsr rt_init
    ; Load transactional boot counter & advance to a FRESH edition on every cold boot!
    jsr na_boot_advance_edition

    ; Upload full 4 KiB 2bpp font + vintage tabletop radio console atlas ($00-$FF)
    lda #21
    jsr mapper_set_prg_bank
    lda #$00
    sta ZP_XPTR
    lda #$80
    sta ZP_XPTR+1
    bit PPUSTATUS
    lda #$00
    sta PPUADDR
    sta PPUADDR
    ldx #16
    ldy #0
@chr:
    lda (ZP_XPTR),y
    sta PPUDATA
    iny
    bne @chr
    inc ZP_XPTR+1
    dex
    bne @chr

    ; Clear NT0 + attributes
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #4
    ldy #0
    lda #$20
@nt:
    sta PPUDATA
    iny
    bne @nt
    dex
    bne @nt
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$C0
    sta PPUADDR
    ldx #64
    lda #0
@at:
    sta PPUDATA
    dex
    bne @at

    ; Draw full-width 6-row 2bpp Vintage Tabletop AM Radio Console while PPU is off!
    jsr na_draw_radio_console

    ; Enable 2A03 Pulse 1 + Triangle + Noise & play brief original tuning crackle + ident chime
    lda #$0D
    sta APU_STATUS
    lda #$35
    sta APU_NOI_VOL
    lda #$03
    sta APU_NOI_LO
    lda #$10
    sta APU_NOI_HI
    lda #$88
    sta APU_SQ1_VOL
    lda #$78
    sta APU_SQ1_LO
    lda #$21
    sta APU_SQ1_HI

    lda #0
    sta ZP_NA_LIVE
    sta ZP_TOP_K
    sta NA_MUTED
    lda #$FF
    sta ZP_NA_PAD_OLD               ; release before treating a held boot key as a new press
    lda #1
    sta ZP_NA_MODEL_ON
    lda #$3F                        ; hdr($01) + pal($02) + clr($04) + status($08) + town($10) + caller/cb($20)
    sta ZP_NA_DIRTY

    bit PPUSTATUS
@vw: bit PPUSTATUS
    bpl @vw
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$80
    sta PPUCTRL
    lda #$0A
    sta PPUMASK

na_main:
    lda ZP_NA_LIVE
    beq :+
    jmp na_step_live
:
    lda ZP_NA_PAD_NEW
    beq na_main
    pha
    lda #0
    sta ZP_NA_PAD_NEW
    pla
    tax

    lda NA_CODE_EDIT
    beq @idle
    txa
    and #$C0
    beq @adjust
    txa
    and #$80
    beq @close
    lda NA_CODE_VALUE
    jsr na_set_edition
@close:
    lda #0
    sta NA_CODE_EDIT
    jmp @repaint
@adjust:
    ldy #0
    txa
    and #$08
    beq :+
    ldy #8
:
    txa
    and #$04
    beq :+
    ldy #56
:
    tya
    bne @high
    txa
    and #3
    beq @wait
    tax
    lda NA_CODE_VALUE
    and #$38
    sta ZP_T0
    lda NA_CODE_VALUE
    cpx #1
    beq :+
    sec
    sbc #2
:
    clc
    adc #1
    and #7
    ora ZP_T0
    jmp @set_code
@high:
    clc
    adc NA_CODE_VALUE
    and #$3F
@set_code:
    sta NA_CODE_VALUE
@repaint:
    lda ZP_NA_DIRTY
    ora #$3D
    sta ZP_NA_DIRTY
@wait:
    jmp na_main
@idle:
    cpx #$90
    bne :+
    lda #180
    sta NA_AIR_FRAMES
    jsr na_start_segment
    jmp na_main
:
    txa
    and #$40
    beq :+
    lda ZP_NA_ED_ID
    sta NA_CODE_VALUE
    lda #1
    sta NA_CODE_EDIT
    bne @repaint
:
    txa
    ; RIGHT ($01): tune forward to next fresh station edition (+17 mod 64) with AM static!
    and #$01
    beq @chk_l
    lda ZP_NA_ED_ID
    clc
    adc #17
    and #$3F
    jsr na_set_edition
    jsr na_sfx_tune
    lda ZP_NA_DIRTY
    ora #$3D
    sta ZP_NA_DIRTY
    jmp na_main

@chk_l:
    ; LEFT ($02): tune backward to previous station edition (-17 mod 64) with AM static!
    txa
    and #$02
    beq @chk_ud
    lda ZP_NA_ED_ID
    sec
    sbc #17
    and #$3F
    jsr na_set_edition
    jsr na_sfx_tune
    lda ZP_NA_DIRTY
    ora #$3D
    sta ZP_NA_DIRTY
    jmp na_main

@chk_ud:
    ; UP/DOWN ($0C): toggle Audio Mute / Captions-Only mode (#31)
    txa
    and #$0C
    beq @chk_sel
    lda NA_MUTED
    eor #1
    sta NA_MUTED
    lda ZP_NA_DIRTY
    ora #$08
    sta ZP_NA_DIRTY
    jmp na_main

@chk_sel:
    ; SELECT ($20): fixed-seed deterministic repro override -> Edition #0!
    txa
    and #$20
    beq @chk_start
    lda #0
    jsr na_set_edition
    lda ZP_NA_DIRTY
    ora #$3D
    sta ZP_NA_DIRTY
    jmp na_main

@chk_start:
    ; START ($10): toggle LIVE+SYNTH vs AUTH instant control
    txa
    and #$10
    beq @chk_a
    lda ZP_NA_MODEL_ON
    eor #1
    sta ZP_NA_MODEL_ON
    lda ZP_NA_DIRTY
    ora #$08
    sta ZP_NA_DIRTY
    jmp na_main

@chk_a:
    txa
    and #$80
    bne :+
    jmp na_main
:
    lda #0
    sta NA_AIR_FRAMES
    jsr na_start_segment
    jmp na_main

na_sfx_tune:
    lda NA_MUTED
    bne @st_ret
    lda #$36
    sta APU_NOI_VOL
    lda #$04
    sta APU_NOI_LO
    lda #$10
    sta APU_NOI_HI
    lda #$86
    sta APU_SQ1_VOL
    lda ZP_NA_ED_ID
    asl a
    ora #$50
    sta APU_SQ1_LO
    lda #$19
    sta APU_SQ1_HI
@st_ret:
    rts

na_start_segment:
    lda #0
    sta NA_OVERTIME
    sta ZP_NA_COL
    sta ZP_NA_R_HEAD
    sta ZP_NA_R_TAIL
    sta NA_VOICE_LEN
    lda ZP_NA_DIRTY
    ora #$04
    sta ZP_NA_DIRTY

    lda ZP_NA_MODEL_ON
    beq @auth_seg
    lda ZP_SELFTEST
    cmp #1
    bne @auth_seg

    ldx ZP_NA_TOWN
    lda na_px_lo,x
    sta ZP_XPTR
    lda na_px_hi,x
    sta ZP_XPTR+1
    jsr na_push_str
    ldx ZP_NA_TOWN
    lda na_pr_lo,x
    sta ZP_RT_PROMPT_PTR
    lda na_pr_hi,x
    sta ZP_RT_PROMPT_PTR+1
    lda #2
    sta ZP_RT_PROMPT_LEN
    lda #4
    sta ZP_RT_MAX_GEN
    jsr rt_begin_job
    bcs @auth_seg
    sta ZP_NA_REQ_ID
    lda #1
    sta ZP_NA_LIVE
    rts

@auth_seg:
    ldx ZP_NA_QUIRK
    lda na_au_lo,x
    sta ZP_XPTR
    lda na_au_hi,x
    sta ZP_XPTR+1
    jsr na_push_str
    rts

na_step_live:
    jsr rt_step
    cmp #RT_FRAG
    beq @frag
    cmp #RT_DONE
    beq @done
    cmp #RT_CANCEL
    beq @cancel
    cmp #RT_BUSY
    bne :+
    jmp na_main
:
    jmp @cancel

@frag:
    lda ZP_NA_REQ_ID
    jsr rt_get_fragment
    beq :+
    jsr na_emit_tok
:
    jmp na_main

@done:
    lda ZP_NA_REQ_ID
    jsr rt_get_fragment
    beq :+
    jsr na_emit_tok
:
    lda #0
    sta ZP_NA_LIVE
    ; Speak the generated ASCII caption via pure-6502 2A03 formant/phoneme synth!
    jsr na_speak_buffer
    lda ZP_NA_DIRTY
    ora #$08
    sta ZP_NA_DIRTY
    jmp na_main

@cancel:
    lda #0
    sta ZP_NA_LIVE
    sta NA_VOICE_LEN
    lda ZP_NA_R_HEAD
    sta ZP_NA_R_TAIL
    lda NA_OVERTIME
    beq @manual
    lda ZP_NA_DIRTY
    ora #$08
    sta ZP_NA_DIRTY
    jmp na_main
@manual:
    lda ZP_NA_DIRTY
    ora #$0C
    sta ZP_NA_DIRTY
    lda #<str_na_skip
    sta ZP_XPTR
    lda #>str_na_skip
    sta ZP_XPTR+1
    jsr na_push_str
    jmp na_main

; Pure-6502 2A03 $4011 7-Bit DAC Formant Speech Engine (respects NA_MUTED!)
na_speak_buffer:
    lda NA_MUTED
    bne @muted_out
    lda #<NA_VOICE_BUF
    sta ZP_XPTR
    lda #>NA_VOICE_BUF
    sta ZP_XPTR+1
    lda NA_VOICE_LEN
    jmp dac_speak_ascii
@muted_out:
    rts

na_emit_tok:
    sta ZP_CNT
    ldy #0
@lp:
    lda PRG_TOK_BUF,y
    jsr na_ring_push
    ldx NA_VOICE_LEN
    cpx #31
    bcs :+
    sta NA_VOICE_BUF,x
    inc NA_VOICE_LEN
:
    iny
    cpy ZP_CNT
    bne @lp
    rts

na_push_str:
    ldy #0
@lp:
    lda (ZP_XPTR),y
    beq @dn
    jsr na_ring_push
    iny
    bne @lp
@dn:
    rts

na_ring_push:
    ldx ZP_NA_R_HEAD
    sta NA_RING,x
    inx
    txa
    and #$3F
    cmp ZP_NA_R_TAIL
    beq @full
    sta ZP_NA_R_HEAD
@full:
    rts

; Map edition ID A (0..63) -> Town(0..3), Station(0..3), Quirk(0..3)
na_set_edition:
    and #$3F
    sta ZP_NA_ED_ID
    and #$03
    sta ZP_NA_TOWN
    lda ZP_NA_ED_ID
    lsr a
    lsr a
    and #$03
    sta ZP_NA_STATION
    lda ZP_NA_ED_ID
    lsr a
    lsr a
    lsr a
    lsr a
    and #$03
    sta ZP_NA_QUIRK
    rts

; -----------------------------------------------------------------------------
; Transactional Dual-Slot Monotonic Boot Counter ("NA01" at $6F80 / $6FC0)
; Guarantees fresh non-repeating edition across 64 consecutive healthy boots!
; -----------------------------------------------------------------------------
na_validate_slot:
    ldy #0
    lda (ZP_PLO),y
    cmp #'N'
    bne @bad
    iny
    lda (ZP_PLO),y
    cmp #'A'
    bne @bad
    iny
    lda (ZP_PLO),y
    cmp #'0'
    bne @bad
    iny
    lda (ZP_PLO),y
    cmp #'1'
    bne @bad
    ldy #6
    lda (ZP_PLO),y
    cmp #64
    bcs @bad
    iny
    lda (ZP_PLO),y
    cmp #TOKENS4NES_ABI_VER
    bne @bad
    ldy #10
    lda (ZP_PLO),y
    cmp #NA_COMMIT
    bne @bad
    jsr crc16_init
    ldy #0
@vl:
    lda (ZP_PLO),y
    jsr crc16_update_byte
    iny
    cpy #8
    bne @vl
    ldy #8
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

na_boot_advance_edition:
    lda #0
    jsr mapper_set_ram_bank
    lda #<NA_SLOT_A
    sta ZP_PLO
    lda #>NA_SLOT_A
    sta ZP_PLO+1
    jsr na_validate_slot
    lda #0
    rol a
    eor #1
    sta ZP_T0                       ; A valid
    lda #<NA_SLOT_B
    sta ZP_PLO
    lda #>NA_SLOT_B
    sta ZP_PLO+1
    jsr na_validate_slot
    lda #0
    rol a
    eor #1
    sta ZP_T1                       ; B valid

    lda ZP_T0
    beq @a_inv
    lda ZP_T1
    beq @use_a
    sec
    lda NA_SLOT_B+4
    sbc NA_SLOT_A+4
    lda NA_SLOT_B+5
    sbc NA_SLOT_A+5
    bpl @use_b
@use_a:
    lda #0
    sta ZP_NA_SLOT
    lda NA_SLOT_A+4
    sta NA_BOOT_GEN_LO
    lda NA_SLOT_A+5
    sta NA_BOOT_GEN_HI
    lda NA_SLOT_A+6
    jmp @step_next
@a_inv:
    lda ZP_T1
    beq @fresh_boot
@use_b:
    lda #1
    sta ZP_NA_SLOT
    lda NA_SLOT_B+4
    sta NA_BOOT_GEN_LO
    lda NA_SLOT_B+5
    sta NA_BOOT_GEN_HI
    lda NA_SLOT_B+6
@step_next:
    ; Coprime stride +17 mod 64 guarantees 64 consecutive healthy boots never repeat!
    clc
    adc #17
    and #$3F
    jsr na_set_edition
    jmp na_save_boot_counter

@fresh_boot:
    lda #0
    sta NA_BOOT_GEN_LO
    sta NA_BOOT_GEN_HI
    lda #1
    sta ZP_NA_SLOT
    lda #1                          ; first healthy boot -> Edition #1
    jsr na_set_edition

na_save_boot_counter:
    lda #0
    jsr mapper_set_ram_bank
    lda ZP_NA_SLOT
    eor #1
    beq @sa
    lda #<NA_SLOT_B
    sta ZP_PLO
    lda #>NA_SLOT_B
    sta ZP_PLO+1
    jmp @sok
@sa:
    lda #<NA_SLOT_A
    sta ZP_PLO
    lda #>NA_SLOT_A
    sta ZP_PLO+1
@sok:
    inc NA_BOOT_GEN_LO
    bne :+
    inc NA_BOOT_GEN_HI
:
    ldy #10
    lda #$00
    sta (ZP_PLO),y                  ; clear commit byte first
    ldy #0
    lda #'N'
    sta (ZP_PLO),y
    iny
    lda #'A'
    sta (ZP_PLO),y
    iny
    lda #'0'
    sta (ZP_PLO),y
    iny
    lda #'1'
    sta (ZP_PLO),y
    iny
    lda NA_BOOT_GEN_LO
    sta (ZP_PLO),y
    iny
    lda NA_BOOT_GEN_HI
    sta (ZP_PLO),y
    iny
    lda ZP_NA_ED_ID
    sta (ZP_PLO),y
    iny
    lda #TOKENS4NES_ABI_VER
    sta (ZP_PLO),y
    jsr crc16_init
    ldy #0
@sl:
    lda (ZP_PLO),y
    jsr crc16_update_byte
    iny
    cpy #8
    bne @sl
    ldy #8
    lda ZP_CRC_LO
    sta (ZP_PLO),y
    iny
    lda ZP_CRC_HI
    sta (ZP_PLO),y
    ldy #10
    lda #NA_COMMIT                  ; write-last commit byte!
    sta (ZP_PLO),y
    lda ZP_NA_SLOT
    eor #1
    sta ZP_NA_SLOT
    rts

; =============================================================================
; Bounded 60 Hz NMI Handler (Zero Mapper Writes)
; =============================================================================
nmi_handler:
    pha
    txa
    pha
    tya
    pha

    lda #$01
    sta JOY1
    lda #$00
    sta JOY1
    ldx #8
    lda #0
    sta ZP_NMI_TMP0
@pad:
    lda JOY1
    lsr a
    rol ZP_NMI_TMP0
    dex
    bne @pad
    lda ZP_NA_PAD_OLD
    eor #$FF
    and ZP_NMI_TMP0
    sta ZP_NMI_TMP1
    lda ZP_NMI_TMP0
    sta ZP_NA_PAD_OLD

    lda ZP_NA_LIVE
    beq @nl
    lda NA_OVERTIME
    bne @cut
    lda ZP_NMI_TMP1
    and #$40
    beq @air_clock
    lda #0
    sta NA_OVERTIME
    sta NA_AIR_FRAMES
    beq @cut
@air_clock:
    lda NA_AIR_FRAMES
    beq @np
    dec NA_AIR_FRAMES
    bne @np
    lda #1
    sta NA_OVERTIME
    sta ZP_RT_CANCEL_REQ
    lda ZP_NA_R_HEAD
    sta ZP_NA_R_TAIL
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$42
    sta PPUADDR
    ldx ZP_NA_QUIRK
    lda na_au_lo,x
    sta ZP_NA_PTR
    lda na_au_hi,x
    sta ZP_NA_PTR+1
    jsr na_puts
    jmp @done
@cut:
    lda #1
    sta ZP_RT_CANCEL_REQ
    jmp @np
@nl:
    ; Delay this single-button command until release so holding it for a
    ; short slot cannot change the show or model mode before admission.
    lda ZP_NMI_TMP0
    and #$10
    beq @release_modifier
    lda ZP_NMI_TMP1
    and #$80
    beq @arm_modifier
    lda #0
    sta NA_START_HELD
    lda #$90
    sta ZP_NMI_TMP1
    bne @post_edges
@arm_modifier:
    lda ZP_NMI_TMP1
    and #$10
    beq @post_edges
    lda #1
    sta NA_START_HELD
    lda ZP_NMI_TMP1
    and #$EF
    sta ZP_NMI_TMP1
    jmp @post_edges
@release_modifier:
    lda NA_START_HELD
    beq @post_edges
    lda #0
    sta NA_START_HELD
    lda ZP_NMI_TMP1
    ora #$10
    sta ZP_NMI_TMP1
@post_edges:
    lda ZP_NMI_TMP1
    ora ZP_NA_PAD_NEW
    sta ZP_NA_PAD_NEW
@np:

    ; P1: Palette (warm amber radio dial!)
    lda ZP_NA_DIRTY
    and #$02
    beq @p2
    lda ZP_NA_DIRTY
    and #$FD
    sta ZP_NA_DIRTY
    bit PPUSTATUS
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #0
@pl:
    lda na_pal_amber,x
    sta PPUDATA
    inx
    cpx #4
    bne @pl
    jmp @done

    ; P2: Clear live segment row ($2242)
@p2:
    lda ZP_NA_DIRTY
    and #$04
    beq @p3
    lda ZP_NA_DIRTY
    and #$FB
    sta ZP_NA_DIRTY
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$42
    sta PPUADDR
    ldx #26
    lda #$20
@cl:
    sta PPUDATA
    dex
    bne @cl
    stx ZP_NA_COL                   ; X reached zero at the end of the clear
    jmp @done

    ; P3: Station Edition Number + Moving Analog Dial Needle + Callsign (< 1,350 cyc/NMI!)
@p3:
    lda ZP_NA_DIRTY
    and #$01
    bne :+
    jmp @p3b
:
    lda ZP_NA_DIRTY
    and #$FE
    sta ZP_NA_DIRTY
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$42
    sta PPUADDR
    lda #<str_na_title
    sta ZP_NA_PTR
    lda #>str_na_title
    sta ZP_NA_PTR+1
    jsr na_puts
    ; Print 2-digit edition number (00..63)
    lda #'0'
    ldx ZP_NA_ED_ID
@t10:
    cpx #10
    bcc @t10d
    clc
    adc #1
    pha
    txa
    sec
    sbc #10
    tax
    pla
    jmp @t10
@t10d:
    sta PPUDATA
    txa
    clc
    adc #'0'
    sta PPUDATA

    lda #' '
    sta PPUDATA
    lda #'R'
    sta PPUDATA
    lda NA_CODE_EDIT
    beq :+
    lda NA_CODE_VALUE
    jmp @digits
:
    lda ZP_NA_ED_ID
@digits:
    pha
    lsr a
    lsr a
    lsr a
    ora #'0'
    sta PPUDATA
    pla
    and #7
    ora #'0'
    sta PPUDATA

    ; Update glowing Analog Dial Tuning Needle ($F3) across 14 dial slots ($208A..$2097)!
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$8A
    sta PPUADDR
    lda ZP_NA_ED_ID
    and #$07
    asl a                           ; needle position 0,2,4,6,8,10,12,14 (clamped 0..13)
    cmp #14
    bcc :+
    lda #13
:
    sta ZP_NMI_TMP0
    ldx #0
@dial_lp:
    lda #$F2                        ; dial scale tick
    cpx ZP_NMI_TMP0
    bne :+
    lda #$F3                        ; glowing tuning needle!
:
    sta PPUDATA
    inx
    cpx #14
    bne @dial_lp

    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$22
    sta PPUADDR
    ldx ZP_NA_STATION
    lda na_st_lo,x
    sta ZP_NA_PTR
    lda na_st_hi,x
    sta ZP_NA_PTR+1
    jsr na_puts
    jmp @done

    ; P3b: Town & Local Quirk (rows 11 & 13 -> < 1,250 cyc/NMI!)
@p3b:
    lda ZP_NA_DIRTY
    and #$10
    bne :+
    jmp @p3c
:
    lda ZP_NA_DIRTY
    and #$EF
    sta ZP_NA_DIRTY
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$62
    sta PPUADDR
    ldx ZP_NA_TOWN
    lda na_tw_lo,x
    sta ZP_NA_PTR
    lda na_tw_hi,x
    sta ZP_NA_PTR+1
    jsr na_puts

    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    ldx ZP_NA_QUIRK
    lda na_qk_lo,x
    sta ZP_NA_PTR
    lda na_qk_hi,x
    sta ZP_NA_PTR+1
    jsr na_puts
    jmp @done

    ; P3c: Beat 2 Caller Twist (row 15) + Beat 3 Callback Sign-off (row 20)
@p3c:
    lda ZP_NA_DIRTY
    and #$20
    bne :+
    jmp @p4
:
    lda ZP_NA_DIRTY
    and #$DF
    sta ZP_NA_DIRTY
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$E2
    sta PPUADDR
    ldx ZP_NA_QUIRK
    lda na_cal_lo,x
    sta ZP_NA_PTR
    lda na_cal_hi,x
    sta ZP_NA_PTR+1
    jsr na_puts

    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$82
    sta PPUADDR
    ldx ZP_NA_TOWN
    lda na_cb_lo,x
    sta ZP_NA_PTR
    lda na_cb_hi,x
    sta ZP_NA_PTR+1
    jsr na_puts
    jmp @done

    ; P4: Mode status & controls
@p4:
    lda ZP_NA_DIRTY
    and #$08
    beq @drain
    lda ZP_NA_DIRTY
    and #$F7
    sta ZP_NA_DIRTY
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$02
    sta PPUADDR
    lda NA_MUTED
    bne @m_mut
    lda ZP_NA_MODEL_ON
    bne @mo
    lda #<str_na_moff
    sta ZP_NA_PTR
    lda #>str_na_moff
    sta ZP_NA_PTR+1
    jmp @mp
@m_mut:
    lda #<str_na_mute
    sta ZP_NA_PTR
    lda #>str_na_mute
    sta ZP_NA_PTR+1
    jmp @mp
@mo:
    lda #<str_na_mon
    sta ZP_NA_PTR
    lda #>str_na_mon
    sta ZP_NA_PTR+1
@mp:
    jsr na_puts
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$42
    sta PPUADDR
    lda NA_CODE_EDIT
    beq @normal_keys
    lda #<na_code_keys
    sta ZP_NA_PTR
    lda #>na_code_keys
    jmp @keys
@normal_keys:
    lda #<str_na_ctrl
    sta ZP_NA_PTR
    lda #>str_na_ctrl
@keys:
    sta ZP_NA_PTR+1
    jsr na_puts
    jmp @done

    ; P5: Live 60 Hz On-Air Progress Bar on Row 24 ($2302) while ZP_NA_LIVE != 0!
@drain:
    lda ZP_NA_LIVE
    beq @drain_ring
    lda ZP_NA_COL
    bne @drain_ring
    ; Waiting text in the ring starts the caption; the bar only fills silence.
    lda ZP_NA_R_TAIL
    cmp ZP_NA_R_HEAD
    bne @drain_ring
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$02
    sta PPUADDR
    lda #$FE
    sta PPUDATA
    lda #<str_na_thk
    sta ZP_NA_PTR
    lda #>str_na_thk
    sta ZP_NA_PTR+1
    jsr na_puts
    lda ZP_LAYER
    cmp #5
    bcc :+
    lda #4
:
    clc
    adc #'1'
    sta PPUDATA
    lda #<str_na_thk2
    sta ZP_NA_PTR
    lda #>str_na_thk2
    sta ZP_NA_PTR+1
    jsr na_puts
    lda ZP_LAYER
    clc
    adc #1
    sta ZP_NMI_TMP0
    ldx #0
@nb_lp:
    cpx ZP_NMI_TMP0
    bcs @nb_dot
    lda #'#'
    jmp @nb_w
@nb_dot:
    lda #'.'
@nb_w:
    sta PPUDATA
    inx
    cpx #5
    bne @nb_lp
    lda #<str_na_thk3
    sta ZP_NA_PTR
    lda #>str_na_thk3
    sta ZP_NA_PTR+1
    jsr na_puts
    jmp @done

@drain_ring:
    ldx #4
@dlp:
    lda ZP_NA_R_TAIL
    cmp ZP_NA_R_HEAD
    beq @done
    tay
    lda NA_RING,y
    pha
    iny
    tya
    and #$3F
    sta ZP_NA_R_TAIL
    pla
    cmp #$20
    bcc @dnx
    cmp #$7F
    bcs @dnx
    ldy ZP_NA_COL
    cpy #26
    bcs @dnx
    pha
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$42
    clc
    adc ZP_NA_COL
    sta PPUADDR
    pla
    sta PPUDATA
    inc ZP_NA_COL
@dnx:
    dex
    bne @dlp

@done:
    bit PPUSTATUS
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$80
    sta PPUCTRL
    pla
    tay
    pla
    tax
    pla
    rti

irq_handler:
    rti

na_draw_radio_console:
    ; Row 3 ($2062): Radio Top Bezel
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$62
    sta PPUADDR
    lda #<na_rad_r0
    sta ZP_NA_PTR
    lda #>na_rad_r0
    sta ZP_NA_PTR+1
    jsr na_puts
    ; Row 4 ($2082): Speaker Top + Analog Dial Window
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$82
    sta PPUADDR
    lda #<na_rad_r1
    sta ZP_NA_PTR
    lda #>na_rad_r1
    sta ZP_NA_PTR+1
    jsr na_puts
    ; Row 5 ($20A2): Speaker Mid + VU Signal Meter + Band Label
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    lda #<na_rad_r2
    sta ZP_NA_PTR
    lda #>na_rad_r2
    sta ZP_NA_PTR+1
    jsr na_puts
    ; Row 6 ($20C2): Speaker Bot + Rotary Knobs + ON AIR Pilot Lamp
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$C2
    sta PPUADDR
    lda #<na_rad_r3
    sta ZP_NA_PTR
    lda #>na_rad_r3
    sta ZP_NA_PTR+1
    jsr na_puts
    ; Row 7 ($20E2): Radio Bottom Bezel
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$E2
    sta PPUADDR
    lda #<na_rad_r4
    sta ZP_NA_PTR
    lda #>na_rad_r4
    sta ZP_NA_PTR+1
    jmp na_puts

na_puts:
    ldy #0
@lp:
    lda (ZP_NA_PTR),y
    beq @dn
    sta PPUDATA
    iny
    bne @lp
@dn:
    rts

; =============================================================================
; Edition Card Tables (4 Stations x 4 Towns x 4 Quirks = 64 Non-Repeating Cards)
; =============================================================================
na_pal_amber:
    .byte $0F,$06,$27,$38

na_pr_lo:       .byte <na_p0, <na_p1, <na_p2, <na_p3
na_pr_hi:       .byte >na_p0, >na_p1, >na_p2, >na_p3
na_p0:          .word 1, 403        ; "Once"
na_p1:          .word 1, 385        ; "One"
na_p2:          .word 1, 338        ; "She"
na_p3:          .word 1, 326        ; "Tim"

na_st_lo:       .byte <st0, <st1, <st2, <st3
na_st_hi:       .byte >st0, >st1, >st2, >st3
st0:            .byte "W-BRG 1180AM  HOST: DANA    ", 0
st1:            .byte "K-FOG 1340AM  HOST: OMAR    ", 0
st2:            .byte "W-TIN 1490AM  HOST: VERA    ", 0
st3:            .byte "K-DRY 1610AM  HOST: HUGO    ", 0

na_tw_lo:       .byte <tw0, <tw1, <tw2, <tw3
na_tw_hi:       .byte >tw0, >tw1, >tw2, >tw3
tw0:            .byte "TOWN: STUCK DRAWBRIDGE COVE ", 0
tw1:            .byte "TOWN: THREE-CLOCK VALLEY    ", 0
tw2:            .byte "TOWN: QUIET QUARRY RIDGE    ", 0
tw3:            .byte "TOWN: SOUTH FERRY LANDING   ", 0

na_qk_lo:       .byte <qk0, <qk1, <qk2, <qk3
na_qk_hi:       .byte >qk0, >qk1, >qk2, >qk3
qk0:            .byte "TOPIC: FERRY DELIVER MAIL?  ", 0
qk1:            .byte "TOPIC: BELL RINGS AT NOON!  ", 0
qk2:            .byte "TOPIC: NEW BRIDGE PAINT?    ", 0
qk3:            .byte "TOPIC: NIGHT BUS ROUTE 4?   ", 0

na_au_lo:       .byte <au0, <au1, <au2, <au3
na_au_hi:       .byte >au0, >au1, >au2, >au3
au0:            .byte "[AUTH] MAIL GOES BY FERRY.", 0
au1:            .byte "[AUTH] BELL FIXED BY NOON.", 0
au2:            .byte "[AUTH] BRIDGE STAYS GREEN.", 0
au3:            .byte "[AUTH] ROUTE 4 RUNS LATE. ", 0

na_cal_lo:      .byte <nc0, <nc1, <nc2, <nc3
na_cal_hi:      .byte >nc0, >nc1, >nc2, >nc3
nc0:            .byte "CALLER: MAIL BOAT IS LATE!  ", 0
nc1:            .byte "CALLER: MY ROOF GROWS MOSS! ", 0
nc2:            .byte "CALLER: 4AM BELLS WAKE ME!  ", 0
nc3:            .byte "CALLER: FOG STOLE MY HAT!   ", 0

na_cb_lo:       .byte <nb0, <nb1, <nb2, <nb3
na_cb_hi:       .byte >nb0, >nb1, >nb2, >nb3
nb0:            .byte "SIGN-OFF: MIND THE BRIDGE!  ", 0
nb1:            .byte "SIGN-OFF: KEEP YOUR BOOTS!  ", 0
nb2:            .byte "SIGN-OFF: WIND YOUR CLOCKS! ", 0
nb3:            .byte "SIGN-OFF: BRING A LANTERN!  ", 0

; 5-row Vintage 2bpp Tabletop AM Radio Console ($2062..$20E2, exact 28 tiles/row)
na_rad_r0:
    .byte $E0,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E2, 0
na_rad_r1:
    .byte $E3,$FF,$E8,$E9,$EA,$FF,$FF,$F1,$F2,$F2,$F2,$F2,$F2,$F2,$F2,$F2,$F2,$F2,$F2,$F2,$F2,$F2,$F4,$FF,$FC,$FA,$FD,$E4, 0
na_rad_r2:
    .byte $E3,$FF,$EB,$EC,$ED,$FF,$FF,$F5,$F6,$F7,$F6,$F5,$20,"AM 540-1700",$FF,$FB,$FF,$E4, 0
na_rad_r3:
    .byte $E3,$FF,$EE,$EF,$F0,$FF,$FF,$F8," VOL ",$F9," TUNE ",$FE,"AIR ",$FF,$FF,$E4, 0
na_rad_r4:
    .byte $E5,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E7, 0

str_na_title:   .byte $FA," NOWHERE AM EDITION #", 0
na_px_lo:       .byte <na_px0, <na_px1, <na_px2, <na_px3
na_px_hi:       .byte >na_px0, >na_px1, >na_px2, >na_px3
na_px0:         .byte $1B,"ON AIR: Once", 0
na_px1:         .byte $1B,"ON AIR: One", 0
na_px2:         .byte $1B,"ON AIR: She", 0
na_px3:         .byte $1B,"ON AIR: Tim", 0
str_na_skip:    .byte "ON AIR: [SIGN-OFF SKIPPED]", 0
str_na_mon:     .byte $1B," RADIO: LIVE EXP SYNTH [ST] ", 0
str_na_moff:    .byte $1B," RADIO: TAPE DECK      [ST] ", 0
str_na_mute:    .byte "  RADIO: MUTED (U/D:SOUND)  ", 0
str_na_thk:     .byte " TUNING AIR L", 0
str_na_thk2:    .byte "/5 [", 0
str_na_thk3:    .byte "] B ", 0
na_code_keys:   .byte "U/D HI L/R LO A:SET B:EXIT  ",0
str_na_ctrl:    .byte "A:AIR L/R:TUNE B:CODE U:MUTE", 0

.include "src/kernels/dac_speech.inc"
.include "src/runtime/tokens4nes_rt_bundle.inc"
