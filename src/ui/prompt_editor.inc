; Stock terminal editor. Main owns bank zero throughout editing. The normal
; inference NMI requests entry and the forward pass yields at a layer boundary.
PAD_PAIR        = $B1
PAD_RESULT_LO   = $B2
PAD_RESULT_HI   = $B3
PAD_RANK_LO     = $B4
PAD_RANK_HI     = $B5
PAD_LENGTH      = $B6
STOCK_OLD_KEY   = $B7
PAD_COUNT       = PRG_PROMPT+16
PAD_IDS         = PAD_COUNT+1
PAD_BYTES       = PRG_TOK_BUF
.include "src/kernels/pad_encoder.inc"

stock_open_editor:
    lda CARD_NAV
    beq stock_editor_screen
    jmp card_menu
stock_editor_screen:
    lda #0
    sta PPUCTRL
    sta PPUMASK
    sta ZP_RUNNING
    sta ZP_RT_CANCEL_REQ
    sta ZP_VIEW_MODE
    jsr mapper_set_ram_bank
    ; The editor owns NT0 until it returns to the regular terminal.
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
    ldx #64
    lda #0
@attr:
    sta PPUDATA
    dex
    bne @attr
    lda #<stock_editor_title
    sta ZP_PLO
    lda #>stock_editor_title
    sta ZP_PLO+1
    lda #$20
    ldx #$A2
    jsr ppu_write_str28
    lda #<stock_editor_help
    sta ZP_PLO
    lda #>stock_editor_help
    sta ZP_PLO+1
    lda #$22
    ldx #$E2
    jsr ppu_write_str28
    ldx #0
@keys:
    ldy stock_key_rows,x
    lda #$21
    sta PPUADDR
    sty PPUADDR
    ldy #8
@key:
    lda #' '
    sta PPUDATA
    lda stock_keys,x
    sta PPUDATA
    inx
    dey
    bne @key
    cpx #32
    bcc @keys
    lda #0
    sta ZP_KB_X
    sta ZP_KB_Y
    sta STOCK_OLD_KEY
@frame:
    jsr ppu_wait_vblank
    jsr nmi_read_controller
    lda ZP_PAD_NEW
    and #BTN_START
    beq :+
    jmp @send
:
    lda ZP_PAD_NEW
    and #BTN_B
    beq @move
    lda CARD_DRAFT
    beq :+
    jmp card_menu
:
    lda #0
    sta STOCK_CUSTOM
    jmp @return
@move:
    lda ZP_PAD_NEW
    and #BTN_RIGHT
    beq :+
    inc ZP_KB_X
:
    lda ZP_PAD_NEW
    and #BTN_LEFT
    beq :+
    dec ZP_KB_X
:
    lda ZP_KB_X
    and #7
    sta ZP_KB_X
    lda ZP_PAD_NEW
    and #BTN_DOWN
    beq :+
    inc ZP_KB_Y
:
    lda ZP_PAD_NEW
    and #BTN_UP
    beq :+
    dec ZP_KB_Y
:
    lda ZP_KB_Y
    and #3
    sta ZP_KB_Y
    asl a
    asl a
    asl a
    ora ZP_KB_X
    tax
    lda ZP_PAD_NEW
    and #BTN_A
    beq @draw
    lda stock_keys,x
    cmp #'<'
    bne @append
    ldy ZP_PROMPT_LEN
    beq @draw
    dec ZP_PROMPT_LEN
    jmp @draw
@append:
    ldy ZP_PROMPT_LEN
    cpy #15
    bcs @draw
    cmp #'_'
    bne :+
    lda #' '
:
    cpy #0
    beq @put
    cmp #'A'
    bcc @put
    cmp #'Z'+1
    bcs @put
    ora #$20
@put:
    sta PRG_PROMPT,y
    inc ZP_PROMPT_LEN
@draw:
    txa
    pha
    ldx STOCK_OLD_KEY
    jsr stock_key_addr
    lda #' '
    sta PPUDATA
    pla
    tax
    stx STOCK_OLD_KEY
    jsr stock_key_addr
    lda #'>'
    sta PPUDATA
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$E2
    sta PPUADDR
    ldx #0
@draft:
    lda #' '
    cpx ZP_PROMPT_LEN
    bcs :+
    lda PRG_PROMPT,x
:
    sta PPUDATA
    inx
    cpx #16
    bcc @draft
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$0A
    sta PPUMASK
    jmp @frame
@send:
    lda CARD_DRAFT
    beq :+
    lda ZP_SELFTEST
    cmp #1
    beq :+
    jsr card_read_written
    jmp card_menu
:
    lda #' '
    sta PAD_BYTES
    ldx #0
@copy:
    cpx ZP_PROMPT_LEN
    beq @encode
    lda PRG_PROMPT,x
    sta PAD_BYTES+1,x
    inx
    bne @copy
@encode:
    inx
    stx PAD_LENGTH
    jsr pad_encode
    lda #1
    sta STOCK_CUSTOM
    lda #0
    sta CARD_NAV
    sta CARD_LINE_LEN
    sta CARD_WRITTEN
@return:
    jsr ppu_init_console
    jmp start_story

stock_key_addr:
    bit PPUSTATUS
    lda #$21
    sta PPUADDR
    txa
    and #7
    asl a
    clc
    adc stock_key_rows,x
    sta PPUADDR
    rts

stock_keys: .byte "ABCDEFGHIJKLMNOPQRSTUVWXYZ_#?!.<"
stock_key_rows:
    .repeat 4, row
        .repeat 8
            .byte $22 + row*$40
        .endrepeat
    .endrepeat
stock_editor_title: .byte "PROMPT EDITOR               "
stock_editor_help:  .byte "A:TYPE  B:BACK  START:SEND  "
