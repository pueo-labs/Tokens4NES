; Stock cart only. The two postcard buffers and the recalled prefix are private
; to bank zero. CPU lengths start at zero on every boot.
STOCK_CUSTOM  = $B0
CARD_WRITTEN  = $9D              ; current text was written into the cartridge
CARD_KEPT_SRC = $9E
CARD_VALID    = $9C              ; retained prefix belongs to this boot
CARD_NAV      = $B8
CARD_SCENE    = $B9
CARD_TWIST    = $BA
CARD_DRAFT    = $BB
CARD_LINE_LEN = $BC
CARD_KEPT_LEN = $BD
CARD_STATE    = $BE
CARD_LINE     = $6F90
CARD_KEPT     = $6FB0
CARD_RECALL   = $6FD0             ; length, BOS + up to 12 recent token IDs
CARD_STAGING  = $6EA8             ; separate from active prefix while collecting

card_opening:
    lda #$42                         ; rows 18 to 20 on the opening screen
    ldx #$22
    jsr card_landscapes
    lda #<cards_hint
    sta ZP_PLO
    lda #>cards_hint
    sta ZP_PLO+1
    lda #$22
    ldx #$C2
    jmp ppu_write_str28

card_collect_text:
    lda CARD_DRAFT
    beq @done
    lda ZP_BEST_ID_H
    bne @copy
    lda ZP_BEST_ID_L
    cmp #3
    bcc @done
@copy:
    ldx CARD_LINE_LEN
    ldy #0
@next:
    cpx #28
    bcs @done
    lda PRG_TOK_BUF,y
    beq @done
    cmp #$20
    bcc @done
    sta CARD_LINE,x
    inx
    stx CARD_LINE_LEN
    iny
    bne @next
@done:
    rts

card_menu:
    lda #0
    sta PPUCTRL
    sta PPUMASK
    sta ZP_RUNNING
    sta ZP_RT_CANCEL_REQ
    sta CARD_NAV
    sta ZP_VIEW_MODE
    jsr mapper_set_ram_bank
    ; Stop the old job before copying any of its accepted history.
    lda CARD_DRAFT
    beq @draw
    lda STOCK_CUSTOM
    beq @draw
    jsr card_snapshot
    lda #0
    sta STOCK_CUSTOM
@draw:
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #0
    sta PPUADDR
    ldy #4
    ldx #0
    lda #' '
@clear:
    sta PPUDATA
    inx
    bne @clear
    dey
    bne @clear
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$C0
    sta PPUADDR
    lda #0
    ldx #64
@attr:
    sta PPUDATA
    dex
    bne @attr
    sta CARD_STATE
    jsr card_render
@frame:
    jsr ppu_wait_vblank
    jsr nmi_read_controller
    lda ZP_PAD_NEW
    and #BTN_B
    beq @move
    ; Close cards and leave the saved line and retained prefix available.
    lda #0
    sta CARD_DRAFT
    sta STOCK_CUSTOM
    jsr ppu_init_console
    jmp start_story
@move:
    lda ZP_PAD_NEW
    and #(BTN_LEFT|BTN_RIGHT)
    beq @twist
    lda CARD_SCENE
    eor #1
    sta CARD_SCENE
    jsr card_click
@twist:
    lda ZP_PAD_NEW
    and #(BTN_UP|BTN_DOWN)
    beq @keep
    lda CARD_TWIST
    eor #1
    sta CARD_TWIST
    jsr card_click
@keep:
    lda ZP_PAD_CUR
    and #(BTN_SELECT|BTN_A)
    cmp #(BTN_SELECT|BTN_A)
    bne @keep_live
    lda ZP_PAD_NEW
    and #(BTN_SELECT|BTN_A)
    beq @keep_live
    jsr card_read_written
    jmp @redraw
@keep_live:
    lda ZP_PAD_NEW
    and #BTN_SELECT
    beq @resume
    ldx CARD_LINE_LEN
    beq @resume
    stx CARD_KEPT_LEN
    lda CARD_WRITTEN
    sta CARD_KEPT_SRC
@copy:
    lda CARD_LINE-1,x
    sta CARD_KEPT-1,x
    dex
    bne @copy
@resume:
    lda ZP_PAD_NEW
    and #BTN_START
    beq @choose
    lda CARD_VALID
    bne :+
    jsr card_read_written
    jmp @redraw
:
    sta CARD_DRAFT
    lda #2
    sta STOCK_CUSTOM
    lda #0
    sta CARD_LINE_LEN
    sta CARD_WRITTEN
    jsr ppu_init_console
    jmp start_story
@choose:
    lda ZP_PAD_NEW
    and #BTN_A
    beq @redraw
    lda CARD_SCENE
    asl a
    ora CARD_TWIST
    tax
    lda card_prefix_lo,x
    sta ZP_PLO
    lda card_prefix_hi,x
    sta ZP_PLO+1
    ldy #0
@prefix:
    lda (ZP_PLO),y
    beq @picked
    sta PRG_PROMPT,y
    iny
    bne @prefix
@picked:
    sty ZP_PROMPT_LEN
    lda #0
    sta CARD_RECALL
    sta CARD_VALID
    sta CARD_WRITTEN
    sta STOCK_CUSTOM
    sta CARD_LINE_LEN
    lda #1
    sta CARD_DRAFT
    jsr card_click
    jmp stock_editor_screen
@redraw:
    lda ZP_PAD_NEW
    bne :+
    jmp @frame
:
    jsr card_render
    jmp @frame

card_read_written:
    lda CARD_SCENE
    asl a
    ora CARD_TWIST
    tax
    lda card_story_lo,x
    sta ZP_PLO
    lda card_story_hi,x
    sta ZP_PLO+1
    ldy #0
@copy:
    lda (ZP_PLO),y
    beq @done
    sta CARD_LINE,y
    iny
    cpy #28
    bcc @copy
@done:
    sty CARD_LINE_LEN
    lda #1
    sta CARD_WRITTEN
    rts

card_click:
    lda #1
    sta ZP_SFX_REQ
    jmp apu_service_nmi

; Keep BOS plus the last 12 IDs from the submitted prompt and the generated
; suffix. The active pointer may already be CARD_RECALL, so stage separately.
card_snapshot:
    lda #1
    sta CARD_STAGING
    sta CARD_STAGING+1
    lda #0
    sta CARD_STAGING+2
    ldy #0
    lda (ZP_DIAG_PTR),y
    sta CARD_STATE
    ldy #3
@prompt:
    lda CARD_STATE
    cmp #2
    bcc @generated
    dec CARD_STATE
    lda (ZP_DIAG_PTR),y
    tax
    iny
    lda (ZP_DIAG_PTR),y
    iny
    jsr card_append_id
    jmp @prompt
@generated:
    ldy #0
@tokens:
    cpy ZP_GEN_CNT
    bcs @publish
    ldx PRG_HIST_L,y
    lda PRG_HIST_H,y
    jsr card_append_id
    iny
    bne @tokens
@publish:
    lda #1
    sta CARD_VALID
    lda CARD_STAGING
    asl a
    tax
@byte:
    lda CARD_STAGING,x
    sta CARD_RECALL,x
    dex
    bpl @byte
    rts

card_append_id:
    ; A:X is a token, Y is the caller's iterator.
    pha
    txa
    pha
    tya
    pha
    lda CARD_STAGING
    cmp #13
    bcc @room
    ldx #3
@shift:
    lda CARD_STAGING+2,x
    sta CARD_STAGING,x
    inx
    cpx #25
    bcc @shift
    dec CARD_STAGING
@room:
    lda CARD_STAGING
    asl a
    tax
    pla
    tay
    pla
    sta CARD_STAGING+1,x
    pla
    sta CARD_STAGING+2,x
    inc CARD_STAGING
    rts

card_render:
    lda #0
    sta PPUMASK
    ldx #0
@rows:
    lda card_rows_lo,x
    sta ZP_PLO
    lda card_rows_hi,x
    sta ZP_PLO+1
    txa
    pha
    lda card_addr_hi,x
    pha
    lda card_addr_lo,x
    tax
    pla
    jsr ppu_write_str28
    pla
    tax
    inx
    cpx #6
    bcc @rows
    lda #$22                         ; rows 9 to 11 below the two names
    ldx #$21
    jsr card_landscapes
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    lda #$03
    sta PPUADDR
    lda CARD_SCENE
    bne @sea
    lda #$1E
    sta PPUDATA
    lda #$21
    sta PPUADDR
    lda #$11
    sta PPUADDR
    lda #' '
    bne @mark
@sea:
    lda #' '
    sta PPUDATA
    lda #$21
    sta PPUADDR
    lda #$11
    sta PPUADDR
    lda #$1E
@mark:
    sta PPUDATA
    lda CARD_SCENE
    asl a
    ora CARD_TWIST
    tax
    lda card_prefix_lo,x
    sta ZP_PLO
    lda card_prefix_hi,x
    sta ZP_PLO+1
    lda #$21
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    ldy #0
@draft:
    lda (ZP_PLO),y
    beq @pad
    sta PPUDATA
    iny
    bne @draft
@pad:
    lda #' '
@spaces:
    sta PPUDATA
    iny
    cpy #16
    bcc @spaces
    lda CARD_WRITTEN
    asl a
    tax
    lda card_origin,x
    sta ZP_PLO
    lda card_origin+1,x
    sta ZP_PLO+1
    lda #$22
    ldx #$22
    jsr ppu_write_str28
    lda #$22
    sta PPUADDR
    lda #$42
    sta PPUADDR
    ldx #0
@line:
    cpx CARD_LINE_LEN
    lda #' '
    bcs :+
    lda CARD_LINE,x
:
    sta PPUDATA
    inx
    cpx #28
    bcc @line
    lda CARD_KEPT_SRC
    asl a
    tax
    lda card_kept_origin,x
    sta ZP_PLO
    lda card_kept_origin+1,x
    sta ZP_PLO+1
    lda #$22
    ldx #$62
    jsr ppu_write_str28
    lda #$22
    sta PPUADDR
    lda #$82
    sta PPUADDR
    ldx #0
@kept:
    cpx CARD_KEPT_LEN
    lda #' '
    bcs :+
    lda CARD_KEPT,x
:
    sta PPUDATA
    inx
    cpx #28
    bcc @kept
@end:
    jsr ppu_wait_vblank
    bit PPUSTATUS
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$0A
    sta PPUMASK
    rts

card_landscapes:
    sta ZP_T0
    stx ZP_T1
    ldx #0
@row:
    lda card_art_lo,x
    sta ZP_PLO
    lda card_art_hi,x
    sta ZP_PLO+1
    txa
    pha
    lda ZP_T1
    ldx ZP_T0
    jsr ppu_write_str28
    lda ZP_T0
    clc
    adc #32
    sta ZP_T0
    pla
    tax
    inx
    cpx #3
    bcc @row
    rts

card_art_lo: .byte <card_art1,<card_art2,<card_art3
card_art_hi: .byte >card_art1,>card_art2,>card_art3
card_art1: .byte $01,$05,$82,$83,$80,$81,$80,$86,$87,$88,$81,$05,$02,"  ",$01,$05,$81,$80,$86,$87,$88,$80,$81,$80,$81,$05,$02
card_art2: .byte $06,$80,$84,$85,$81,$80,$86,$87,$88,$80,$81,$80,$06,"  ",$06,$81,$80,$81,$20,$20,$20,$17,$20,$20,$20,$81,$06
card_art3: .byte $03,$9D,$9E,$A0,$86,$87,$88,$20,$9D,$9E,$9F,$A0,$04,"  ",$03,$A1,$A2,$A1,$A2,$A1,$A2,$A1,$A2,$A1,$A2,$A1,$04
card_opening_notice: .byte "OPENING CARDS               "
cards_hint: .byte " SKY           SEA   L:CARDS"
card_rows_lo: .byte <card_title,<card_scene_names,<card_twist,<card_left,<card_read_hint,<card_resume
card_rows_hi: .byte >card_title,>card_scene_names,>card_twist,>card_left,>card_read_hint,>card_resume
card_addr_hi: .byte $20,$21,$21,$22,$22,$22
card_addr_lo: .byte $82,$02,$82,$02,$C2,$E2
card_title:       .byte "TINY POSTCARDS              "
card_scene_names: .byte "    SKY           SEA       "
card_twist:       .byte "UP/DOWN: CHANGE THE TWIST   "
card_left:        .byte "L/R:SCENE  A:EDIT  B:BACK   "
card_origin: .word card_live,card_written
card_live: .byte "MODEL LINE / SELECT:KEEP    "
card_written: .byte "WRITTEN LINE / SELECT:KEEP  "
card_kept_origin: .word card_kept_live,card_kept_written
card_kept_live: .byte "KEPT THIS BOOT / MODEL      "
card_kept_written: .byte "KEPT THIS BOOT / WRITTEN    "
card_read_hint: .byte "SEL+A:READ WRITTEN POSTCARD "
card_story_lo: .byte <card_st1,<card_st2,<card_st3,<card_st4
card_story_hi: .byte >card_st1,>card_st2,>card_st3,>card_st4
card_st1: .asciiz "A wing brushed the moon."
card_st2: .asciiz "A low branch caught her."
card_st3: .asciiz "Silver fins cut the tide."
card_st4: .asciiz "A rock pool caught him."
card_resume:      .byte "START:RESUME LAST 12 TOKENS "
card_prefix_lo: .byte <card_flew,<card_bird_fell,<card_swam,<card_fish_fell
card_prefix_hi: .byte >card_flew,>card_bird_fell,>card_swam,>card_fish_fell
card_flew: .asciiz "The bird flew"
card_bird_fell: .asciiz "The bird fell"
card_swam: .asciiz "The fish swam"
card_fish_fell: .asciiz "The fish fell"
