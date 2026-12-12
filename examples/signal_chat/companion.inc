; Midnight Desk's wait companion (docs/wait-companion.md). While Mara's reply
; generates, Nib stands under the controls and acts out the runtime's real
; step. Everything runs in the NMI on frames without a dirty redraw, reading
; only runtime state that the T1 and T2 receipts already record: prefill flag,
; position, layer, phase, generated count and final state. The NMI writes no
; runtime state, so tokens are identical with the companion on or off.
CP_RAM  = $68                   ; 24 bytes, $68-$7F
CP_OAM  = $0200                 ; OAM entries 0-7; entries 8-63 stay hidden
CP_TILE = $00                   ; sprite tiles $00-$23 of the $1000 table
CP_ATTR = 1                     ; sprite palette 1, desk-lamp orange
SC_CP_LIVE = $9C                ; reply generating on the previous update
SC_CP_GEN  = $9D                ; generated words seen on the previous update
SC_CP_STATUS = $2348            ; row 26, right of the character
ZP_ASSERT_FREE CP_RAM, CP_RAM_SIZE, "Nib (CP_RAM)"
ZP_ASSERT_FREE SC_CP_LIVE, 2, "Nib job tracking"
.include "src/ui/companion.inc"

sc_cp_boot:
    lda #$FF                        ; hide all 64 sprites; the page is OAM only
    ldx #0
@oam:
    sta $0200,x
    inx
    bne @oam
    bit PPUSTATUS
    lda #$3F                        ; sprite palette 1 ($3F15-$3F17)
    sta PPUADDR
    lda #$15
    sta PPUADDR
    ldx #0
@pal:
    lda sc_cp_pal,x
    sta PPUDATA
    inx
    cpx #3
    bne @pal
    lda #0                          ; load the hidden page into OAM once
    sta OAMADDR
    lda #>CP_OAM
    sta OAMDMA
    jsr cp_init
    lda #24
    sta cp_x
    lda #202
    sta cp_y
    rts
sc_cp_pal: .byte $07, $27, $37

sc_scroll:
    bit PPUSTATUS
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$88
    sta PPUCTRL
    rts

; Status line, on a frame of its own so it never shares vblank with the ring.
sc_cp_status:
    bit PPUSTATUS
    lda #>SC_CP_STATUS
    sta PPUADDR
    lda #<SC_CP_STATUS
    sta PPUADDR
    jmp cp_put_status

; Vblank part: OAM DMA when the pose changed, and sprite enable. With
; rendering on every frame OAM keeps its contents between transfers.
sc_cp_vblank:
    lda cp_vis
    beq @bg
    bpl @sprites
    and #$7F
    sta cp_vis
    lda #0
    sta OAMADDR
    lda #>CP_OAM
    sta OAMDMA
@sprites:
    lda #$1E                        ; background and sprites
    bne @mask
@bg:
    lda #$0A                        ; background only, as before the companion
@mask:
    sta PPUMASK
    rts

; RAM-only part, after the PPU work: follow the runtime, then animate.
sc_cp_update:
    lda ZP_SC_LIVE
    bne @live
    lda SC_CP_LIVE
    bne @ending
    jmp cp_frame
@ending:
    lda ZP_RT_GEN_DONE              ; the last word often commits as the job
    cmp SC_CP_GEN                   ; ends: jot it before the final step
    beq @settled
    sta SC_CP_GEN
    lda #CP_R_SKETCH
    ldx #48
    jsr cp_react
    jmp cp_frame
@settled:
    lda cp_rx_t                     ; let a jot, an erase or a poke finish
    beq @final
    jmp cp_frame
@final:
    lda #0
    sta SC_CP_LIVE
    ldx ZP_RT_GEN_DONE
    ldy ZP_RT_ACT_MGEN
    lda ZP_RT_STATE
    cmp #RT_DONE
    bne @stopped
    lda #CP_S_DONE
    jsr cp_set
    jmp cp_frame
@stopped:
    lda #CP_S_STOP
    jsr cp_set
    jmp cp_frame
@live:
    lda SC_CP_LIVE
    bne @steady
    lda #1
    sta SC_CP_LIVE
    lda ZP_RT_GEN_DONE
    sta SC_CP_GEN
    lda ZP_RT_REQ_ID                ; the job's own request epoch and motif
    asl a
    asl a
    asl a
    eor SC_MOTIF
    jsr cp_start
@steady:
    lda ZP_RT_GEN_DONE
    cmp SC_CP_GEN
    beq @step
    sta SC_CP_GEN
    lda #CP_R_SKETCH                ; a word was committed: jot it down
    ldx #48
    jsr cp_react
@step:
    lda ZP_SKIP_LOGITS
    beq @gen
    ldx ZP_POS                      ; prefill: reading prompt position n of m
    inx
    ldy ZP_RT_ACT_PLEN
    lda #CP_S_READ
    jsr cp_set
    jmp cp_frame
@gen:
    lda ZP_PHASE
    cmp #PHASE_FINAL
    bcs @check
    ldx ZP_LAYER                    ; a transformer layer: THINKING Ln/5
    inx
    ldy #5
    lda #CP_S_THINK
    jsr cp_set
    jmp cp_frame
@check:
    lda #CP_S_CHECK                 ; final norm, 512 logits and the sampler
    ldx #0
    ldy #0
    jsr cp_set
@frame:
    jmp cp_frame
