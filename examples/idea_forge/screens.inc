; =============================================================================
; Idea Forge screens (PRG bank 22): boot, title, keyboard, card browser and
; the battery gallery. None of this runs a model step, so it can live beside
; the planner and leave the fixed bank to the runtime, the NMI and the jobs.
; =============================================================================

; Second half of reset, with bank 22 mapped: palettes, screen, Nib, NMI on.
if_boot:
    bit PPUSTATUS
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #0
@pal:
    lda if_palette,x
    sta PPUDATA
    inx
    cpx #32
    bne @pal
    lda #$20
    sta PPUADDR
    lda #$00
    sta PPUADDR
    lda #' '
    ldx #0
    ldy #4
@nt:
    sta PPUDATA
    inx
    bne @nt
    dey
    bne @nt
    lda #$23
    sta PPUADDR
    lda #$C0
    sta PPUADDR
    ldx #0
@attr:
    lda if_attr,x
    sta PPUDATA
    inx
    cpx #64
    bne @attr
    lda #0
    sta OAMADDR
    lda #>CP_OAM
    sta OAMDMA
    jsr cp_init
    lda #16
    sta cp_x
    lda #199
    sta cp_y
    lda #$FF
    sta H_KV_SET
    lda #1
    sta IF_RAMOK
    lda #0
    sta ZP_TOP_K
@vw:
    bit PPUSTATUS
    bpl @vw
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$88                        ; NMI on, sprites from $1000
    sta PPUCTRL
    lda #$1E
    sta PPUMASK
    ; fall through

; =============================================================================
; Title screen: START random seed, SELECT type words, B saved cards.
; =============================================================================
if_title:
    lda #MODE_TITLE
    jsr if_set_mode
    lda #CP_S_HIDE
    jsr if_nib0
if_title_wait:
    jsr if_take_pad
    tax
    and #BTN_START
    beq :+
    lda ZP_FRAME_LO
    sta IF_SEED
    lda ZP_FRAME_HI
    sta IF_SEED+1
    lda #0
    sta IF_TLEN
    jmp if_run
:
    txa
    and #BTN_SELECT
    beq :+
    jmp if_keyboard
:
    txa
    and #BTN_B
    beq if_title_wait
    jmp if_gallery


; =============================================================================
; Keyboard: D-pad moves, A types, B deletes, START forges, SELECT leaves.
; =============================================================================
IF_KEY_COUNT = 28
if_keyboard:
    lda #MODE_KEYS
    jsr if_set_mode
    lda #0
    sta IF_KB
@loop:
    jsr if_take_pad
    beq @loop
    tax
    and #BTN_RIGHT
    beq @left
    ldy IF_KB
    lda if_kb_right,y
    jmp @move
@left:
    txa
    and #BTN_LEFT
    beq @down
    ldy IF_KB
    lda if_kb_left,y
    jmp @move
@down:
    txa
    and #BTN_DOWN
    beq @up
    lda IF_KB
    clc
    adc #7
    cmp #IF_KEY_COUNT
    bcc @move
    sbc #IF_KEY_COUNT
    jmp @move
@up:
    txa
    and #BTN_UP
    beq @a
    lda IF_KB
    clc
    adc #IF_KEY_COUNT-7
    cmp #IF_KEY_COUNT
    bcc @move
    sbc #IF_KEY_COUNT
@move:
    sta IF_KB
    jsr if_refresh
    jmp @loop
@a:
    txa
    and #BTN_A
    beq @b
    ldy IF_KB
    lda if_keys,y
    cmp #'<'
    beq @delete
    cmp #'_'
    bne :+
    lda #' '
:
    ldy IF_TLEN
    cpy #16
    bcs @loop
    sta IF_TEXT,y
    inc IF_TLEN
    jsr if_refresh
    jmp @loop
@b:
    txa
    and #BTN_B
    beq @start
@delete:
    lda IF_TLEN
    beq @loop
    dec IF_TLEN
    jsr if_refresh
    jmp @loop
@start:
    txa
    and #BTN_START
    beq @select
    jsr sv_crc_init                 ; seed = CRC-16/CCITT-FALSE of the text
    ldx #0
:
    cpx IF_TLEN
    beq :+
    lda IF_TEXT,x
    jsr sv_crc_byte
    inx
    bne :-
:
    lda sv_crc
    sta IF_SEED
    lda sv_crc+1
    sta IF_SEED+1
    jmp if_run
@select:
    txa
    and #BTN_SELECT
    bne :+
    jmp @loop
:
    jmp if_title

if_kb_right: .byte 1,2,3,4,5,6,0, 8,9,10,11,12,13,7, 15,16,17,18,19,20,14, 22,23,24,25,26,27,21
if_kb_left:  .byte 6,0,1,2,3,4,5, 13,7,8,9,10,11,12, 20,14,15,16,17,18,19, 27,21,22,23,24,25,26

; Cards on screen and every job finished: A opens the card, B leaves.
if_browse:
    jsr if_take_pad
    beq if_browse
    tax
    lda IF_MODE
    cmp #MODE_FULL
    beq @full
    txa
    and #BTN_A
    beq :+
    lda #MODE_FULL
    jsr if_set_mode
    jmp if_browse
:
    txa
    and #BTN_B
    beq if_browse
    jmp if_title
@full:
    txa
    and #BTN_A
    beq :+
    jmp if_qr_screen
:
    txa
    and #BTN_SELECT
    beq :+
    jsr if_save
    jmp if_browse
:
    txa
    and #BTN_B
    beq if_browse
    lda #MODE_CARDS
    jsr if_set_mode
    jmp if_browse

; Draft card IF_DI's title: one job, then up to two revisions that keep the
; first word and ban a rejected second word. A stop leaves the card as it was.
; =============================================================================
; Battery gallery: save the card on screen, browse saved cards.
; =============================================================================
sv_map:
    lda #0
    sta IF_RAMOK                    ; the NMI stops reading the card table
    txa
    pha
    lda #3
    jsr mapper_set_ram_bank
    pla
    tax
    rts
sv_unmap:
    lda #0
    jsr mapper_set_ram_bank
    lda #1
    sta IF_RAMOK
    rts

if_save:
    lda IF_SEED
    sta IF_BUF
    lda IF_SEED+1
    sta IF_BUF+1
    lda IF_VIEW
    jsr if_card_field_set           ; IF_CP = card on screen
    ldy #0
:
    lda (IF_CP),y
    sta IF_BUF+2,y
    iny
    cpy #IF_CARD_SIZE
    bne :-
    lda IF_TLEN
    sta IF_BUF+14
    ldx #0
:
    cpx IF_TLEN
    beq :+
    lda IF_TEXT,x
    sta IF_BUF+15,x
    inx
    bne :-
:
    jsr sv_map
    jsr sv_scan
    jsr sv_next_target
    stx IF_GSLOT
    pha
    lda IF_TLEN
    clc
    adc #15
    sta sv_len
    lda #0
    sta sv_len+1
    pla
    ldx IF_GSLOT
    jsr sv_begin_write
    ldx #0
@put:
    lda IF_BUF,x
    jsr sv_put
    inx
    cpx sv_len
    bne @put
    jsr sv_finish
    pha
    jsr sv_unmap
    pla
    cmp #SV_VALID
    bne @failed
    ldx #ST_SAVED
    lda IF_GSLOT
    clc
    adc #1
    ldy #0
    jmp if_post_status
@failed:
    ldx #ST_SAVEFAIL
    lda #0
    tay
    jmp if_post_status

if_gallery:
    jsr sv_map
    jsr sv_scan
    jsr sv_unmap
    ldx sv_new
    bpl :+
    ldx #ST_EMPTY
    lda #0
    tay
    jsr if_post_status
    jmp if_title_wait
:
    jsr if_gload
    lda #MODE_GALLERY
    jsr if_set_mode
@loop:
    jsr if_take_pad
    beq @loop
    tax
    and #BTN_B
    beq :+
    jmp if_title
:
    txa
    and #BTN_LEFT
    beq :+
    lda #SV_SLOTS-1                 ; older: step back
    bne @walk
:
    txa
    and #BTN_RIGHT
    beq @loop
    lda #1
@walk:
    sta IF_T0
    jsr sv_map
    lda #SV_SLOTS
    sta IF_T1
    ldx IF_GSLOT
@next:
    txa
    clc
    adc IF_T0
    and #SV_SLOTS-1
    tax
    jsr sv_check
    cmp #SV_VALID
    beq @found
    dec IF_T1
    bne @next
    ldx IF_GSLOT
@found:
    jsr sv_unmap
    jsr if_gload
    jsr if_refresh
    jmp @loop

; X = slot: read it and show it as card 0 with its seed and words.
if_gload:
    stx IF_GSLOT
    jsr sv_map
    ldx IF_GSLOT
    jsr sv_check
    cmp #SV_VALID
    bne @bad
    ldx IF_GSLOT
    jsr sv_begin_read
    ldx #0
:
    jsr sv_get
    sta IF_BUF,x
    inx
    cpx sv_len
    bne :-
@bad:
    jsr sv_unmap
    lda IF_BUF
    sta IF_SEED
    lda IF_BUF+1
    sta IF_SEED+1
    lda #0
    jsr if_card_field_set
    ldy #0
:
    lda IF_BUF+2,y
    sta (IF_CP),y
    iny
    cpy #IF_CARD_SIZE
    bne :-
    lda IF_BUF+14
    cmp #17
    bcc :+
    lda #16
:
    sta IF_TLEN
    ldx #0
:
    cpx IF_TLEN
    beq :+
    lda IF_BUF+15,x
    sta IF_TEXT,x
    inx
    bne :-
:
    lda #0
    sta IF_VIEW
    rts

; Background: values cream, labels ember, header yellow, agent status green.
; Sprites: Nib in palette 1, kiln red.
if_palette:
    .byte $0F,$00,$10,$37, $0F,$07,$17,$27, $0F,$08,$18,$38, $0F,$0B,$1B,$2B
    .byte $0F,$06,$16,$26, $0F,$06,$26,$36, $0F,$00,$10,$30, $0F,$00,$10,$30

.include "src/save/gallery.inc"
.include "examples/idea_forge/qr_screen.inc"
