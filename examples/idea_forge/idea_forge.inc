; =============================================================================
; Idea Forge: an on-console game idea generator (issue #82, 100% 6502)
; =============================================================================
; START forges ten idea cards from a random seed; SELECT types a few words
; first, whose keywords pin the place, verb, hero or genre. Each card is built
; from authored design blocks picked by a seeded generator, checked by six
; deterministic critics (fits, buttons, AI, consistent, original, distinct)
; and revised field by field. Then a small custom model trained in this
; repository drafts each card's title under a lexicon constraint while Nib
; acts out the real step. B stops drafting at any time: every card already
; has an authored title, so the agent is anytime. LEFT/RIGHT flip cards, UP
; marks a favorite, A opens the chosen card, SELECT saves it to the battery
; gallery (card kind 4). The host reference is tools/tokens4nes-cli/src/
; idea_forge.rs; docs/idea-forge.md has the design and the measurements.
; =============================================================================

.include "tables/table_defs.inc"
.include "src/zp_defs.inc"
.include "src/nes_hw.inc"

MODEL_HAS_ACTION_HEAD = 1

.if .not .definedmacro(IF_STR)
.macro IF_STR label, text
label: .byte .strlen(text), text
.endmacro
.endif

; Card record (docs/save-format.md, kind 4): the planner, the NMI and the
; gallery share this layout with the host reference.
C_GENRE = 0
C_VERB  = 1
C_SET   = 2
C_HERO  = 3
C_ADJ   = 4
C_TWIST = 5
C_AI    = 6
C_CRIT  = 7
C_W1    = 8
C_W2    = 9
C_FLAGS = 10
C_REVS  = 11
F_MODEL    = 1                  ; title drafted by the model
F_FALLBACK = 2                  ; authored fallback after seven revisions
F_TRIED    = 4                  ; a title job ran for this card
K_FIT        = 1                ; critic bits in C_CRIT
K_BUTTONS    = 2
K_AI         = 4
K_CONSISTENT = 8
K_ORIGINAL   = 16
K_DISTINCT   = 32
BTN_USE_B      = 1              ; AI button users (content.rs BTN_*)
BTN_USE_SELECT = 2

; --- Zero page -------------------------------------------------------------
IF_MODE    = $60                ; screen: MODE_*
IF_VIEW    = $61                ; card on screen, 0..9
IF_REDRAW  = $62                ; 0 idle, 1 every row, 2 rows with content
IF_ROW     = $63                ; next row the NMI draws
IF_PAD_OLD = $64
IF_PAD_NEW = $65                ; new presses for the main thread
IF_WORK    = $66                ; 1 while titles are drafted (B stops, A pokes)
IF_SDIRTY  = $67                ; 1 = status row changed
ZP_ASSERT_FREE IF_MODE, 8, "Idea Forge state $60-$67"
IF_SEED    = $9C                ; 2B seed of the current cards
IF_TLEN    = $9E                ; typed length
IF_KB      = $9F                ; keyboard cursor 0..27
ZP_ASSERT_FREE IF_SEED, 4, "Idea Forge seed $9C-$9F"
IF_TEXT    = $C0                ; 16 typed characters
IF_ST      = $D0                ; status line: ST_*, number, denominator
IF_SNUM    = $D1
IF_SDEN    = $D2
IF_STOP    = $D3                ; 1 once the player stopped drafting
IF_DONE    = $D4                ; 1 once every title job has finished
IF_FAV     = $D5                ; 2B favorite cards, one bit each
IF_COL     = $D7                ; NMI: columns written on this row
IF_SP      = $D8                ; NMI: string pointer
IF_NP      = $DA                ; NMI: card pointer
IF_NT      = $DC                ; NMI scratch
IF_NT2     = $DD
IF_RROW    = $DE                ; NMI: row being drawn
IF_TICK    = $DF                ; NMI count, for frame sync
IF_RAMOK   = $E0                ; 1 when PRG-RAM bank 0 (the cards) is mapped
IF_GSLOT   = $E1                ; gallery slot on screen
IF_TITLES  = $E2                ; titles the model drafted this run
IF_DI      = $E3                ; card being planned or drafted
IF_CP      = $E4                ; main: card pointer
IF_PP      = $E6                ; main: table pointer
IF_NODE    = $E8                ; title head: trie node
IF_LP      = $EA                ; title head: logit pointer
IF_NSER    = $EC                ; Nib mailbox, main -> NMI
IF_NSEEN   = $ED
IF_NIB     = $EE
IF_NNUM    = $EF
IF_NDEN    = $F0
IF_NEV     = $F1                ; routine + 1 for a one-shot reaction
IF_NSTART  = $F2                ; 1 = seed Nib's schedule
IF_T0      = $F3
IF_T1      = $F4
IF_NLAST   = $F5                ; last Nib step posted by the job loop
H_ON       = $F6                ; 1 while the title head owns token choice
IF_RADDR   = $F7                ; NMI: nametable address of the row
IF_PPUW    = $F9                ; NMI: a row was drawn this frame (Nib waits)
ZP_ASSERT_FREE IF_TEXT, $3A, "Idea Forge state $C0-$F6"

; --- Stack page, below the 128 bytes the stack itself may use --------------
P_RNG      = $0100
P_USED_G   = $0102
P_USED_V   = $0104
P_USED_AI  = $0106
P_TRIED_V  = $0107
P_TRIED_G  = $0109
P_TRIED_AI = $010B
P_TRIED_T  = $010C
P_TVAR     = $010E
W_CARD     = $0110              ; working card, IF_CARD_SIZE bytes
P_PIN      = $011C              ; setting, verb, hero, genre ($FF = free)
P_MASK     = $0120
P_ALT      = $0122
P_VEC      = $0124
P_CNT      = $0126
P_T0       = $0127
P_T1       = $0128
P_T2       = $0129
P_T3       = $012A
P_T4       = $012B
P_T5       = $012C
P_ALL      = $012D
P_FIX      = $012E
P_MASKOUT  = $012F
H_ROLE     = $0130
H_BAN      = $0131
H_W1       = $0132
H_W2       = $0133
H_DONE     = $0134
H_KV_SET   = $0135
H_TREVS    = $0136
H_PLEN     = $0137
H_START    = $0138
H_LEFT     = $0139
H_BEST     = $013A
H_OFF      = $013B
H_LOGIT    = $013C
H_BLOG     = $013E
H_NEXT     = $0140
H_LO       = $0142
H_HI       = $0143
H_OK       = $0144
H_EMIT     = $0145
IF_FRAMES  = $0148              ; 24-bit frame counter
M_CARDS    = $014B              ; frame the ten cards were on screen
M_TITLE1   = $014E              ; frame the first model title was committed
M_DONE     = $0151              ; frame the last title job ended
M_START    = $0154              ; frame the run started (START or typed words)
SV_RAM     = $0158
IF_BUF     = $0160              ; save and load transfer, up to SV_MAXLEN
IF_SBUF    = $0180              ; NMI: one string read back from CHR
.assert IF_SBUF + 32 <= $01A0, error, "Idea Forge leaves $01A0-$01FF to the stack"

W_GENRE = W_CARD + C_GENRE
W_VERB  = W_CARD + C_VERB
W_SET   = W_CARD + C_SET
W_HERO  = W_CARD + C_HERO
W_ADJ   = W_CARD + C_ADJ
W_TWIST = W_CARD + C_TWIST
W_AI    = W_CARD + C_AI
W_CRIT  = W_CARD + C_CRIT
W_W1    = W_CARD + C_W1
W_W2    = W_CARD + C_W2
W_FLAGS = W_CARD + C_FLAGS
W_REVS  = W_CARD + C_REVS

IF_CARD_TABLE = $6F80           ; PRG-RAM bank 0, beside the KV positions 0-11
IF_CARD_SIZE  = 12
IF_CARDS      = 10

MODE_TITLE   = 0
MODE_KEYS    = 1
MODE_CARDS   = 2
MODE_FULL    = 3
MODE_GALLERY = 4

FIX_TITLE = 1
FIX_VERB  = 2
FIX_AI    = 3
FIX_TWIST = 4

; Planner bank entry points (jump table at the start of bank 22).
B22_PLAN   = $8000
B22_HOOK   = $8003
B22_SETUP  = $8006
B22_TCHECK = $8009
B22_FINISH = $800C
B22_BOOT   = $800F
B22_BROWSE = $8012
IF_BANK    = 22

; --- Save gallery: kind 4 card, cartridge 3 -------------------------------
SV_ZP     = $1A                 ; kernel math scratch, idle between model steps
SV_SLOTS  = 64
SV_STRIDE = 64
SV_KIND   = 4
SV_CART   = 3
SV_MAXLEN = 31                  ; seed, card, text length, up to 16 characters

; =============================================================================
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
@v1:
    bit PPUSTATUS
    bpl @v1
    lda #0
    tax
@clr:
    sta $0000,x
    sta $0100,x
    sta $0300,x
    sta $0400,x
    sta $0500,x
    sta $0600,x
    sta $0700,x
    inx
    bne @clr
    lda #$FF                        ; hidden sprites
@oam:
    sta $0200,x
    inx
    bne @oam
    lda #$FF                        ; first poll records levels without firing boot presses
    sta IF_PAD_OLD
@v2:
    bit PPUSTATUS
    bpl @v2

    jsr rt_init
    lda #0
    jsr mapper_set_ram_bank
.ifndef USE_MMC5
    lda #21                         ; font, then Nib at $1000, into CHR-RAM
    jsr mapper_set_prg_bank
    lda #$00
    sta ZP_XPTR
    lda #$80
    sta ZP_XPTR+1
    bit PPUSTATUS
    lda #$00
    sta PPUADDR
    sta PPUADDR
    ldx #32                         ; font, Nib and the display text
    ldy #0
@chr:
    lda (ZP_XPTR),y
    sta PPUDATA
    iny
    bne @chr
    inc ZP_XPTR+1
    dex
    bne @chr
.endif
    lda #IF_BANK                    ; the rest of the boot lives with the screens
    jsr mapper_set_prg_bank
    jmp B22_BOOT

; A = mode: switch screens and redraw every row.
if_set_mode:
    sta IF_MODE
    ldx #ST_NONE
    lda #0
    tay
    jsr if_post_status
    lda #1
    sta IF_ROW
    sta IF_REDRAW
    rts

; Redraw only the rows that show content.
if_refresh:
    lda #1
    sta IF_ROW
    lda IF_REDRAW
    bne :+
    lda #2
    sta IF_REDRAW
:
    rts

; New presses since the last call (the NMI collects them).
if_take_pad:
    lda IF_PAD_NEW
    beq :+
    pha
    lda #0
    sta IF_PAD_NEW
    pla                             ; Z clear: a press is waiting
:
    rts

; Wait for the next NMI.
if_sync:
    lda IF_TICK
:
    cmp IF_TICK
    beq :-
    rts

; X = status, A = number, Y = denominator (0 = none).
if_post_status:
    stx IF_ST
    sta IF_SNUM
    sty IF_SDEN
    lda #1
    sta IF_SDIRTY
    rts

; Nib: A = step, X = number, Y = denominator. if_nib0 has no numbers.
if_nib0:
    ldx #0
    ldy #0
if_nib:
    sta IF_NIB
    stx IF_NNUM
    sty IF_NDEN
    inc IF_NSER
    rts

; Copy the 24-bit frame counter to the milestone at X (offset from M_CARDS).
if_mark:
    lda IF_FRAMES
    sta M_CARDS,x
    lda IF_FRAMES+1
    sta M_CARDS+1,x
    lda IF_FRAMES+2
    sta M_CARDS+2,x
    rts

if_keys:     .byte "ABCDEFGHIJKLMNOPQRSTUVWXYZ_<"

; =============================================================================
; One run: plan ten cards, then draft each title with the model.
; =============================================================================
if_run:
    lda #0
    sta IF_STOP
    ldx #M_START-M_CARDS
    jsr if_mark
    lda #0
    sta IF_DONE
    sta IF_TITLES
    sta IF_FAV
    sta IF_FAV+1
    sta IF_VIEW
    ldx #M_DONE+3-M_CARDS-1
:
    sta M_CARDS,x
    dex
    bpl :-
    lda #$FF
    sta H_KV_SET
    lda #1
    sta IF_NSTART
    lda #CP_S_PLAN
    jsr if_nib0
    lda #IF_BANK
    jsr mapper_set_prg_bank
    jsr B22_PLAN
    ldx #M_CARDS-M_CARDS
    jsr if_mark
    lda #MODE_CARDS
    jsr if_set_mode
    lda #1
    sta IF_WORK
    lda #0
    sta IF_DI
@card:
    lda IF_STOP
    bne @ended
    jsr if_draft_card
    inc IF_DI
    lda IF_DI
    cmp #IF_CARDS
    bne @card
@ended:
    lda #0
    sta IF_WORK
    ldx #M_DONE-M_CARDS
    jsr if_mark
    lda IF_STOP
    bne @stopped
    lda #CP_S_DONE
    ldx #ST_DONE
    bne @final
@stopped:
    lda #CP_S_STOP
    ldx #ST_STOPPED
@final:
    stx IF_T0
    ldx IF_TITLES
    ldy #IF_CARDS
    jsr if_nib
    ldx IF_T0
    lda IF_TITLES
    ldy #IF_CARDS
    jsr if_post_status
    lda #1
    sta IF_DONE
    jsr if_refresh
    lda #0
    sta IF_PAD_NEW
; Back to the card browser in bank 22 once every job has finished.
if_browse_far:
    lda #IF_BANK
    jsr mapper_set_prg_bank
    jmp B22_BROWSE

if_draft_card:
    ldx #ST_DRAFT
    lda IF_DI
    clc
    adc #1
    ldy #IF_CARDS
    jsr if_post_status
    lda #0
    sta H_TREVS
    sta H_OK
    jsr if_job
    cmp #2
    bne :+
    rts
:
    pha
    lda H_EMIT                      ; the setting's KV positions are now valid
    beq :+
    lda IF_DI
    jsr if_card_field_set
    sta H_KV_SET
:
    pla
@judge:
    cmp #0
    bne @finish                     ; no words: keep the authored title
    ldx #ST_TCHECK
    lda IF_DI
    clc
    adc #1
    ldy #IF_CARDS
    jsr if_post_status
    lda #CP_S_CHECK
    jsr if_nib0
    jsr if_sync
    lda #IF_BANK
    jsr mapper_set_prg_bank
    jsr B22_TCHECK
    bcs @rejected
    lda #1
    sta H_OK
    bne @finish
@rejected:
    lda H_TREVS
    cmp #IF_MAX_TITLE_REV
    beq @finish
    inc H_TREVS
    ldx #ST_TREVISE
    lda H_TREVS
    ldy #IF_MAX_TITLE_REV
    jsr if_post_status
    lda #CP_S_FIX
    ldx H_TREVS
    ldy #IF_MAX_TITLE_REV
    jsr if_nib
    jsr if_sync
    lda #1
    jsr if_job
    cmp #2
    bne @judge
    rts
@finish:
    lda #IF_BANK
    jsr mapper_set_prg_bank
    jsr B22_FINISH
    lda H_OK
    beq :+
    inc IF_TITLES
    lda M_TITLE1
    ora M_TITLE1+1
    ora M_TITLE1+2
    bne :+
    ldx #M_TITLE1-M_CARDS
    jsr if_mark
:
    lda IF_VIEW
    cmp IF_DI
    bne :+
    jsr if_refresh
:
    rts

; A = card -> A = its setting (PRG-RAM bank 0 is mapped).
if_card_field_set:
    tax
    lda if_card_lo_f,x
    sta IF_CP
    lda #>IF_CARD_TABLE
    sta IF_CP+1
    ldy #C_SET
    lda (IF_CP),y
    rts
if_card_lo_f:
.repeat IF_CARDS, I
    .byte <(IF_CARD_TABLE + I * IF_CARD_SIZE)
.endrepeat

; One title job. A = 0 first draft, 1 revision. Returns A = 0 when the head
; decided both words, 1 when it could not (context guard or refusal), 2 when
; the player stopped. Prefill passes show Nib reading, the rest writing.
if_job:
    pha
    lda #IF_BANK
    jsr mapper_set_prg_bank
    pla
    jsr B22_SETUP
    sta IF_T1
    jsr rt_begin_job
    bcc :+
    lda #1
    rts
:
    lda IF_T1
    sta ZP_POS
    lda #0
    sta H_EMIT
    lda #$FF
    sta IF_NLAST
    lda #1
    sta H_ON
@step:
    lda IF_STOP
    bne @stop
    lda ZP_POS
    clc
    adc #1
    cmp H_PLEN
    lda #CP_S_READ
    bcc :+
    lda #CP_S_WRITE
:
    cmp IF_NLAST
    beq :+
    sta IF_NLAST
    ldx IF_DI
    inx
    ldy #IF_CARDS
    jsr if_nib
:
    jsr rt_step
    cmp #RT_FRAG
    beq @token
    cmp #RT_BUSY
    beq @step
    cmp #RT_CANCEL
    beq @stop
    jsr rt_cancel
    lda #1
    bne @end
@token:
    inc H_EMIT
    lda #CP_R_SKETCH+1
    sta IF_NEV
    lda H_DONE
    bne @decided
    lda ZP_POS
    cmp #IF_MAX_PASS_POS+1
    bcc @step
    jsr rt_cancel                   ; the next pass would leave PRG-RAM bank 0
    lda #1
    bne @end
@decided:
    jsr rt_cancel
    lda #0
    beq @end
@stop:
    jsr rt_cancel
    lda #1
    sta IF_STOP
    lda #2
@end:
    ldx #0
    stx H_ON
    rts

; Runtime hooks: the title head replaces argmax while H_ON is set.
model_try_select_action:
    lda H_ON
    bne :+
    clc
    rts
:
    lda #IF_BANK
    jsr mapper_set_prg_bank
    jsr B22_HOOK
    sec
    rts
model_try_action_head:
    clc
    rts


; =============================================================================
; NMI: one PPU job per frame (status row or the next screen row), OAM, pad,
; live controls (flip, favorite, stop, poke) and Nib.
; =============================================================================
nmi_handler:
    pha
    txa
    pha
    tya
    pha
    inc ZP_FRAME_LO
    bne :+
    inc ZP_FRAME_HI
:
    inc IF_FRAMES
    bne :+
    inc IF_FRAMES+1
    bne :+
    inc IF_FRAMES+2
:
    inc IF_TICK
    lda #0
    sta IF_PPUW
    bit PPUSTATUS
    lda IF_SDIRTY
    beq @rows
    lda #0
    sta IF_SDIRTY
    lda #26
    jsr if_draw_row
    jmp @ppu_done
@rows:
    lda IF_REDRAW
    beq @ppu_done
    jsr if_draw_next
@ppu_done:
    lda cp_vis
    bpl :+
    and #$7F
    sta cp_vis
    lda #0
    sta OAMADDR
    lda #>CP_OAM
    sta OAMDMA
:
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$88
    sta PPUCTRL

    ; Pad: new presses go to the main thread; some act here at once.
    lda #1
    sta JOY1
    lda #0
    sta JOY1
    ldx #8
@bit:
    lda JOY1
    lsr a
    rol IF_NT
    dex
    bne @bit
    lda IF_PAD_OLD
    eor #$FF
    and IF_NT
    sta IF_NT2                      ; new presses
    lda IF_NT
    sta IF_PAD_OLD
    lda IF_NT2
    beq @nib
    ora IF_PAD_NEW
    sta IF_PAD_NEW
    lda IF_WORK
    beq @flip
    lda IF_NT2
    and #BTN_B
    beq :+
    lda #1
    sta ZP_RT_CANCEL_REQ
    sta IF_STOP
:
    lda IF_NT2
    and #BTN_A
    beq @flip
    jsr cp_poke
@flip:
    lda IF_MODE
    cmp #MODE_CARDS
    beq :+
    cmp #MODE_FULL
    bne @nib
:
    lda IF_NT2
    and #BTN_RIGHT
    beq :+
    ldx IF_VIEW
    inx
    cpx #IF_CARDS
    bcc @view
    ldx #0
    beq @view
:
    lda IF_NT2
    and #BTN_LEFT
    beq :+
    ldx IF_VIEW
    dex
    bpl @view
    ldx #IF_CARDS-1
    bne @view
:
    lda IF_NT2
    and #BTN_UP
    beq @nib
    ldx IF_VIEW
    cpx #8
    bcs :+
    lda if_bit_tab,x
    eor IF_FAV
    sta IF_FAV
    jmp @fav
:
    lda if_bit_tab-8,x
    eor IF_FAV+1
    sta IF_FAV+1
@fav:
    ldx IF_VIEW
@view:
    stx IF_VIEW
    lda #2
    sta IF_REDRAW
    lda #1
    sta IF_ROW

@nib:
    lda IF_PPUW                     ; keep a drawing frame inside vblank
    bne @exit
    lda IF_NSTART
    beq :+
    lda #0
    sta IF_NSTART
    lda IF_SEED
    eor IF_SEED+1
    jsr cp_start
:
    lda IF_NSER
    cmp IF_NSEEN
    beq :+
    sta IF_NSEEN
    lda IF_NIB
    ldx IF_NNUM
    ldy IF_NDEN
    jsr cp_set
:
    lda IF_NEV
    beq :+
    sec
    sbc #1
    ldx #18
    jsr cp_react
    lda #0
    sta IF_NEV
:
    jsr cp_frame
@exit:
    pla
    tay
    pla
    tax
    pla
    rti

irq_handler:
    rti

if_bit_tab: .byte $01, $02, $04, $08, $10, $20, $40, $80

; Draw the next row the redraw still needs, skipping rows without content
; when only content changed.
if_draw_next:
    lda IF_MODE
    cmp #MODE_CARDS
    bcc @any
    lda IF_RAMOK                    ; card rows read PRG-RAM bank 0
    bne @any
    rts
@any:
    ldx IF_ROW
@find:
    cpx #29
    bcs @end
    lda IF_REDRAW
    cmp #2
    bne @draw
    lda IF_MODE
    asl a
    asl a
    sta IF_NT
    txa
    lsr a
    lsr a
    lsr a
    ora IF_NT
    tay
    txa
    and #7
    sta IF_NT
    lda if_content,y
    ldy IF_NT
    and if_bit_tab,y
    bne @draw
    inx
    bne @find
@draw:
    inx
    stx IF_ROW
    dex
    txa
    jmp if_draw_row
@end:
    lda #0
    sta IF_REDRAW
    rts

; Rows with content per mode, one bit per row (rows 0-31, four bytes).
if_content:
    .byte $00, $00, $00, $00     ; title: static rows
    .byte $40, $54, $01, $14     ; keys: 6, 10, 12, 14, 16, 26, 28
    .byte $EC, $BD, $FB, $15     ; cards: 2-3, 5-8, 10-13, 15-17, 19-24, 26, 28
    .byte $EC, $BD, $FB, $15     ; full
    .byte $EC, $BD, $FB, $15     ; gallery

; A = row: address it at column 2, draw it and pad it to 28 columns.
if_draw_row:
    sta IF_RROW
    inc IF_PPUW
    lda IF_RROW
    lsr a
    lsr a
    lsr a
    ora #$20
    sta IF_RADDR+1
    sta PPUADDR
    lda IF_RROW
    asl a
    asl a
    asl a
    asl a
    asl a
    ora #2
    sta IF_RADDR
    sta PPUADDR
    lda #0
    sta IF_COL
    lda IF_RROW
    cmp #26
    bne :+
    jsr if_row_status
    jmp if_pad28
:
    cmp #28
    bne :+
    jsr if_row_hint
    jmp if_pad28
:
    lda IF_MODE
    cmp #MODE_CARDS
    bcs @card
    cmp #MODE_KEYS
    beq @keys
@static:
    ldx IF_RROW
    lda if_title_rows_lo,x
    sta IF_SP
    lda if_title_rows_hi,x
    sta IF_SP+1
    jsr if_put
    jmp if_pad28
@keys:
    lda IF_RROW
    cmp #6
    bne :+
    jsr if_row_words
    jmp if_pad28
:
    cmp #10
    bcc @kstatic
    cmp #17
    bcs @kstatic
    and #1
    bne @kstatic
    jsr if_row_keys
    jmp if_pad28
@kstatic:
    ldx IF_RROW
    lda if_keys_rows_lo,x
    sta IF_SP
    lda if_keys_rows_hi,x
    sta IF_SP+1
    jsr if_put
    jmp if_pad28
@card:
    lda IF_VIEW
    tax
    lda if_card_lo_f,x
    sta IF_NP
    lda #>IF_CARD_TABLE
    sta IF_NP+1
    ldx IF_RROW
    lda if_row_kind,x
    beq @blank
    tax
    lda if_kind_label_lo,x          ; label, padded to seven columns
    sta IF_SP
    lda if_kind_label_hi,x
    beq :+
    sta IF_SP+1
    jsr if_put
    lda #7
    jsr if_pad_to
:
    ldx IF_RROW
    lda if_row_kind,x
    asl a
    tax
    lda if_kind_draw,x
    sta IF_SP
    lda if_kind_draw+1,x
    sta IF_SP+1
    jsr @call
@blank:
    jmp if_pad28
@call:
    jmp (IF_SP)

; --- Emitters (NMI only) ---------------------------------------------------
; Length-prefixed string in CHR at PPU address IF_SP: read it back, then
; return to the row at column IF_COL and write it.
if_putc:
    lda IF_SP+1
    sta PPUADDR
    lda IF_SP
    sta PPUADDR
    lda PPUDATA                     ; read buffer primes
    ldy #0
    ldx PPUDATA
    stx IF_NT
    beq @back
@read:
    lda PPUDATA
    sta IF_SBUF,y
    iny
    dex
    bne @read
@back:
    lda IF_RADDR+1                  ; back to the row, empty strings too
    sta PPUADDR
    lda IF_RADDR
    clc
    adc IF_COL
    sta PPUADDR
    lda IF_NT
    beq @done
@write:
    lda IF_SBUF,x
    sta PPUDATA
    inx
    cpx IF_NT
    bne @write
    txa
    clc
    adc IF_COL
    sta IF_COL
@done:
    rts

; Length-prefixed string at IF_SP.
if_put:
    ldy #0
    lda (IF_SP),y
    beq @done
    sta IF_NT
    clc
    adc IF_COL
    sta IF_COL
@ch:
    iny
    lda (IF_SP),y
    sta PPUDATA
    cpy IF_NT
    bne @ch
@done:
    rts

; X = index into the pointer tables at IF_PP-style pairs: see if_put_tab.
.if .not .definedmacro(IF_PUT_PRG)
.macro IF_PUT_PRG tab
    lda .ident(.concat(.string(tab), "_lo")),x
    sta IF_SP
    lda .ident(.concat(.string(tab), "_hi")),x
    sta IF_SP+1
    jsr if_put
.endmacro
.endif
.if .not .definedmacro(IF_PUT_TAB)
.macro IF_PUT_TAB tab
    lda .ident(.concat(.string(tab), "_lo")),x
    sta IF_SP
    lda .ident(.concat(.string(tab), "_hi")),x
    sta IF_SP+1
    jsr if_putc
.endmacro
.endif

if_ch:
    sta PPUDATA
    inc IF_COL
    rts

if_space:
    lda #' '
    bne if_ch

; A = 0..99 without leading zero.
if_dec:
    cmp #10
    bcc if_digit
    ldx #0
:
    sbc #10
    inx
    cmp #10
    bcs :-
    pha
    txa
    jsr if_digit
    pla
if_digit:
    ora #'0'
    bne if_ch

; A = 0..99 with two digits.
if_dec2:
    cmp #10
    bcs if_dec
    pha
    lda #'0'
    jsr if_ch
    pla
    jmp if_digit

; A as two hex digits.
if_hex:
    pha
    lsr a
    lsr a
    lsr a
    lsr a
    jsr if_nibble
    pla
    and #$0F
if_nibble:
    tax
    lda if_hex_digits,x
    jmp if_ch
if_hex_digits: .byte "0123456789ABCDEF"

if_pad28:
    lda #28
; Spaces up to column A.
if_pad_to:
    sta IF_NT
@sp:
    lda IF_COL
    cmp IF_NT
    bcs @done
    lda #' '
    sta PPUDATA
    inc IF_COL
    bne @sp
@done:
    rts

; Card field Y of the card on screen.
.if .not .definedmacro(IF_FIELD)
.macro IF_FIELD f
    ldy #f
    lda (IF_NP),y
    tax
.endmacro
.endif

; --- Card rows -------------------------------------------------------------
if_row_kind:
    .byte 0,0,1,2,0,3,4,5,6,0,7,8,9,10,0,11,12,13,0,14,15,16,17,18,19,0,0,0,0,0
if_kind_label_lo:
    .byte 0,0,0,<if_l_title,<if_l_pitch,<if_l_none,<if_l_none,<if_l_genre,<if_l_loop
    .byte <if_l_pads,<if_l_none,<if_l_ai,<if_l_none,<if_l_none,<if_l_twist,<if_l_none
    .byte <if_l_win,<if_l_board,<if_l_kit,<if_l_check
if_kind_label_hi:
    .byte 0,0,0,>if_l_title,>if_l_pitch,>if_l_none,>if_l_none,>if_l_genre,>if_l_loop
    .byte >if_l_pads,>if_l_none,>if_l_ai,>if_l_none,>if_l_none,>if_l_twist,>if_l_none
    .byte >if_l_win,>if_l_board,>if_l_kit,>if_l_check
if_kind_draw:
    .word 0, if_k_header, if_k_seed, if_k_title, if_k_pitch, if_k_vphrase
    .word if_k_sphrase, if_k_genre, if_k_loop, if_k_pads1, if_k_pads2, if_k_ainame
    .word if_k_aia, if_k_aib, if_k_twa, if_k_twb, if_k_win, if_k_board, if_k_kit
    .word if_k_check
if_l_none:  .byte 0
IF_STR if_l_title, "TITLE"
IF_STR if_l_pitch, "PITCH"
IF_STR if_l_genre, "GENRE"
IF_STR if_l_loop, "LOOP"
IF_STR if_l_pads, "PADS"
IF_STR if_l_ai, "AI"
IF_STR if_l_twist, "TWIST"
IF_STR if_l_win, "WIN"
IF_STR if_l_board, "BOARD"
IF_STR if_l_kit, "KIT"
IF_STR if_l_check, "CHECK"

if_k_header:
    lda IF_MODE
    cmp #MODE_FULL
    beq @full
    cmp #MODE_GALLERY
    beq @saved
    lda #<if_s_cards
    sta IF_SP
    lda #>if_s_cards
    sta IF_SP+1
    jsr if_put
    lda IF_VIEW
    clc
    adc #1
    jsr if_dec2
    lda #<if_s_of10
    sta IF_SP
    lda #>if_s_of10
    sta IF_SP+1
    jsr if_put
    ldx IF_VIEW
    cpx #8
    bcs :+
    lda if_bit_tab,x
    and IF_FAV
    jmp @star
:
    lda if_bit_tab-8,x
    and IF_FAV+1
@star:
    beq :+
    lda #'*'
    jmp if_ch
:
    rts
@full:
    lda #<if_s_chosen
    sta IF_SP
    lda #>if_s_chosen
    sta IF_SP+1
    jsr if_put
    lda IF_VIEW
    clc
    adc #1
    jmp if_dec2
@saved:
    lda #<if_s_saved
    sta IF_SP
    lda #>if_s_saved
    sta IF_SP+1
    jsr if_put
    lda IF_GSLOT
    clc
    adc #1
    jmp if_dec2

if_k_seed:
    lda #<if_s_seed
    sta IF_SP
    lda #>if_s_seed
    sta IF_SP+1
    jsr if_put
    lda IF_SEED+1
    jsr if_hex
    lda IF_SEED
    jsr if_hex
    jsr if_space
    jsr if_space
    lda IF_TLEN
    bne :+
    lda #<if_s_random
    sta IF_SP
    lda #>if_s_random
    sta IF_SP+1
    jmp if_put
:
    ldx #0
:
    lda IF_TEXT,x
    jsr if_ch_x
    inx
    cpx IF_TLEN
    bne :-
    rts
if_ch_x:
    sta PPUDATA
    inc IF_COL
    rts

if_k_title:
    IF_FIELD C_W1
    IF_PUT_TAB if_w1
    jsr if_space
    IF_FIELD C_W2
    IF_PUT_TAB if_w2
    rts
if_k_pitch:
    lda #'A'
    jsr if_ch
    jsr if_space
    IF_FIELD C_ADJ
    IF_PUT_TAB if_adj
    jsr if_space
    IF_FIELD C_HERO
    IF_PUT_TAB if_hero_name
    rts
if_k_vphrase:
    IF_FIELD C_VERB
    IF_PUT_TAB if_verb_phrase
    rts
if_k_sphrase:
    IF_FIELD C_SET
    IF_PUT_TAB if_setting_phrase
    rts
if_k_genre:
    IF_FIELD C_GENRE
    IF_PUT_TAB if_genre_name
    rts
if_k_loop:
    IF_FIELD C_VERB
    IF_PUT_TAB if_verb_loop
    rts
if_k_pads1:
    lda #<if_s_dpad
    sta IF_SP
    lda #>if_s_dpad
    sta IF_SP+1
    jsr if_put
    IF_FIELD C_GENRE
    IF_PUT_TAB if_genre_pad
    jsr if_space
    jsr if_space
    lda #'A'
    jsr if_ch
    jsr if_space
    IF_FIELD C_VERB
    IF_PUT_TAB if_verb_a
    rts
if_k_pads2:
    lda #'B'
    jsr if_ch
    jsr if_space
    lda IF_COL
    sta IF_NT2
    IF_FIELD C_GENRE                ; the genre's B, else the verb's, else the AI's
    IF_PUT_TAB if_genre_b
    lda IF_COL
    cmp IF_NT2
    bne @sel
    IF_FIELD C_VERB
    IF_PUT_TAB if_verb_b
    lda IF_COL
    cmp IF_NT2
    bne @sel
    IF_FIELD C_AI
    lda if_ai_button,x
    cmp #BTN_USE_B
    bne @none
    IF_PUT_TAB if_ai_action
    jmp @sel
@none:
    jsr if_dashes
@sel:
    lda #<if_s_select
    sta IF_SP
    lda #>if_s_select
    sta IF_SP+1
    jsr if_put
    IF_FIELD C_AI
    lda if_ai_button,x
    cmp #BTN_USE_SELECT
    bne if_dashes
    IF_PUT_TAB if_ai_action
    rts
if_dashes:
    lda #'-'
    jsr if_ch
    lda #'-'
    jmp if_ch
if_k_ainame:
    IF_FIELD C_AI
    IF_PUT_TAB if_ai_name
    rts
if_k_aia:
    IF_FIELD C_AI
    IF_PUT_TAB if_ai_a
    rts
if_k_aib:
    IF_FIELD C_AI
    IF_PUT_TAB if_ai_b
    rts
if_k_twa:
    IF_FIELD C_TWIST
    IF_PUT_TAB if_twist_a
    rts
if_k_twb:
    IF_FIELD C_TWIST
    IF_PUT_TAB if_twist_b
    rts
if_k_win:
    IF_FIELD C_VERB
    IF_PUT_TAB if_verb_win
    rts
if_k_board:
    IF_FIELD C_AI
    lda if_ai_pref,x
    tax
    IF_PUT_TAB if_board
    jsr if_space
    IF_FIELD C_AI
    lda if_ai_total,x
    jsr if_dec
    lda #<if_s_of32
    sta IF_SP
    lda #>if_s_of32
    sta IF_SP+1
    jmp if_put
if_k_kit:
    IF_FIELD C_AI
    IF_PUT_TAB if_ai_kit
    rts
if_k_check:
    ldy #C_CRIT
    lda (IF_NP),y
    sta IF_NT2
    ldx #0
    ldy #6
@pc:
    lsr IF_NT2
    bcc :+
    inx
:
    dey
    bne @pc
    txa
    jsr if_digit
    lda #<if_s_of6
    sta IF_SP
    lda #>if_s_of6
    sta IF_SP+1
    jsr if_put
    ldy #C_FLAGS
    lda (IF_NP),y
    ldx #<if_s_model
    ldy #>if_s_model
    lsr a                           ; F_MODEL
    bcs @by
    ldx #<if_s_fallback
    ldy #>if_s_fallback
    lsr a                           ; F_FALLBACK
    bcs @by
    ldx #<if_s_template
    ldy #>if_s_template
@by:
    stx IF_SP
    sty IF_SP+1
    jmp if_put

; --- Status, hints and the keyboard rows ------------------------------------
if_row_status:
    jsr if_space                    ; columns 2-4 belong to Nib
    jsr if_space
    jsr if_space
    ldx IF_ST
    IF_PUT_PRG if_status
    lda IF_SDEN
    bne @fraction
    lda IF_SNUM
    beq @done
    jsr if_space
    lda IF_SNUM
    jmp if_dec
@fraction:
    jsr if_space
    lda IF_SNUM
    jsr if_dec
    lda #'/'
    jsr if_ch
    lda IF_SDEN
    jmp if_dec
@done:
    rts

if_row_hint:
    ldx IF_MODE
    cpx #MODE_CARDS
    bne :+
    lda IF_DONE
    bne :+
    ldx #5                          ; cards while titles are drafted
:
    IF_PUT_PRG if_hint
    rts

if_row_words:
    lda #<if_s_words
    sta IF_SP
    lda #>if_s_words
    sta IF_SP+1
    jsr if_put
    ldx #0
@ch:
    cpx IF_TLEN
    beq @cursor
    lda IF_TEXT,x
    jsr if_ch_x
    inx
    bne @ch
@cursor:
    cpx #16
    bcs :+
    lda #'_'
    jmp if_ch
:
    rts

; Key rows 10, 12, 14, 16: seven keys each, the cursor in brackets.
if_row_keys:
    lda IF_RROW
    cmp #10
    bne :+
    lda #<if_s_keys
    sta IF_SP
    lda #>if_s_keys
    sta IF_SP+1
    jsr if_put
:
    lda #7
    jsr if_pad_to
    lda IF_RROW
    sec
    sbc #10
    lsr a
    sta IF_NT2
    asl a
    asl a
    asl a
    sec
    sbc IF_NT2                      ; first key = row * 7
    tax
    lda #7
    sta IF_NT2
@key:
    lda #' '
    cpx IF_KB
    bne :+
    lda #'['
:
    jsr if_ch
    lda if_keys,x
    jsr if_ch
    lda #' '
    cpx IF_KB
    bne :+
    lda #']'
:
    jsr if_ch
    inx
    dec IF_NT2
    bne @key
    rts

; --- Strings ---------------------------------------------------------------
IF_STR if_s_cards, "IDEA FORGE    CARD "
IF_STR if_s_of10, "/10 "
IF_STR if_s_chosen, "CHOSEN CARD "
IF_STR if_s_saved, "SAVED CARD    SLOT "
IF_STR if_s_seed, "SEED "
IF_STR if_s_random, "RANDOM"
IF_STR if_s_dpad, "D-PAD "
IF_STR if_s_select, "  SELECT "
IF_STR if_s_of32, "/32"
IF_STR if_s_of6, "/6 "
IF_STR if_s_model, "MODEL TITLE"
IF_STR if_s_fallback, "FALLBACK"
IF_STR if_s_template, "TEMPLATE TITLE"
IF_STR if_s_words, "WORDS  "
IF_STR if_s_keys, "KEYS"
if_s_empty:    .byte 0

ST_NONE     = 0
ST_PLAN     = 1
ST_CHECK    = 2
ST_REVISE   = 3
ST_DRAFT    = 4
ST_TCHECK   = 5
ST_TREVISE  = 6
ST_DONE     = 7
ST_STOPPED  = 8
ST_SAVED    = 9
ST_SAVEFAIL = 10
ST_EMPTY    = 11
if_status_0:  .byte 0
IF_STR if_status_1, "PLANNING CARD"
IF_STR if_status_2, "CHECKING CARD"
IF_STR if_status_3, "REVISING"
IF_STR if_status_4, "DRAFTING TITLE"
IF_STR if_status_5, "CHECKING TITLE"
IF_STR if_status_6, "REVISING TITLE"
IF_STR if_status_7, "DONE, MODEL TITLES"
IF_STR if_status_8, "STOPPED, TITLES"
IF_STR if_status_9, "SAVED TO SLOT"
IF_STR if_status_10, "SAVE FAILED"
IF_STR if_status_11, "NO SAVED CARDS"
if_status_lo: .byte <if_status_0,<if_status_1,<if_status_2,<if_status_3,<if_status_4,<if_status_5
              .byte <if_status_6,<if_status_7,<if_status_8,<if_status_9,<if_status_10,<if_status_11
if_status_hi: .byte >if_status_0,>if_status_1,>if_status_2,>if_status_3,>if_status_4,>if_status_5
              .byte >if_status_6,>if_status_7,>if_status_8,>if_status_9,>if_status_10,>if_status_11

IF_STR if_hint_0, "START FORGE  SELECT WORDS"
IF_STR if_hint_1, "A TYPE  B DEL  START FORGE"
IF_STR if_hint_2, "< > FLIP  UP FAV  A CHOOSE"
IF_STR if_hint_3, "SELECT SAVE  B BACK"
IF_STR if_hint_4, "< > MORE CARDS  B BACK"
IF_STR if_hint_5, "< > FLIP  B STOP  A POKE"
if_hint_lo: .byte <if_hint_0,<if_hint_1,<if_hint_2,<if_hint_3,<if_hint_4,<if_hint_5
if_hint_hi: .byte >if_hint_0,>if_hint_1,>if_hint_2,>if_hint_3,>if_hint_4,>if_hint_5

; Title and keyboard screens: one string per row (0 = blank).
IF_STR if_t2, "IDEA FORGE"
IF_STR if_t3, "GAME IDEAS FROM A TINY MODEL"
IF_STR if_t6, "START  RANDOM SEED"
IF_STR if_t8, "SELECT TYPE SOME WORDS"
IF_STR if_t10, "B      SAVED CARDS"
IF_STR if_t13, "       TEN CARDS PER SEED"
IF_STR if_t14, "       AUTHORED BLOCKS ARE"
IF_STR if_t15, "       PICKED, SIX CRITICS"
IF_STR if_t16, "       CHECK THEM, AND A NEW"
IF_STR if_t17, "       MODEL ON THIS CART"
IF_STR if_t18, "       DRAFTS TITLES."
IF_STR if_t21, "       NIB SHOWS THE STEP"
IF_STR if_k3, "TYPE A FEW WORDS FIRST"
IF_STR if_k19, "       PLACES, VERBS, HEROES"
IF_STR if_k20, "       AND GENRES PIN CARDS."
.define IF_TROWS if_s_empty,if_s_empty,if_t2,if_t3,if_s_empty,if_s_empty,if_t6,if_s_empty,if_t8,if_s_empty,if_t10,if_s_empty,if_s_empty,if_t13,if_t14,if_t15,if_t16,if_t17,if_t18,if_s_empty,if_s_empty,if_t21,if_s_empty,if_s_empty,if_s_empty,if_s_empty,if_s_empty,if_s_empty,if_s_empty,if_s_empty
.define IF_KROWS if_s_empty,if_s_empty,if_t2,if_k3,if_s_empty,if_s_empty,if_s_empty,if_s_empty,if_s_empty,if_s_empty,if_s_empty,if_s_empty,if_s_empty,if_s_empty,if_s_empty,if_s_empty,if_s_empty,if_s_empty,if_s_empty,if_k19,if_k20,if_s_empty,if_s_empty,if_s_empty,if_s_empty,if_s_empty,if_s_empty,if_s_empty,if_s_empty,if_s_empty
if_title_rows_lo: .lobytes IF_TROWS
if_title_rows_hi: .hibytes IF_TROWS
if_keys_rows_lo:  .lobytes IF_KROWS
if_keys_rows_hi:  .hibytes IF_KROWS
.undefine IF_TROWS
.undefine IF_KROWS

.include "tables/idea_forge_text.inc"

; --- Nib, the wait companion ------------------------------------------------
CP_RAM  = $68                   ; 24 bytes, $68-$7F
CP_OAM  = $0200                 ; OAM entries 0-7
CP_TILE = $00
CP_ATTR = 1
ZP_ASSERT_FREE CP_RAM, CP_RAM_SIZE, "Nib (CP_RAM)"
.include "src/ui/companion.inc"

.include "src/runtime/tokens4nes_rt_bundle.inc"

.ifdef IF_PLANNER_HERE
.segment "BANK22"
.include "examples/idea_forge/planner.inc"
.segment "FIXED_B"
.endif
