; =============================================================================
; Idea Forge planner bank (PRG bank 22): retrieval, critics, revision, the
; title job set-up and the constrained title head. Mirrors the host reference
; in tools/tokens4nes-cli/src/idea_forge.rs step for step; docs/idea-forge.md
; describes the design. Runs on the main thread with bank 22 at $8000, always
; entered through the jump table below from the fixed bank.
; =============================================================================

if_b22_entry:
    jmp if_plan                     ; $8000 plan ten cards
    jmp if_hook                     ; $8003 choose the next title token
    jmp if_job_setup                ; $8006 A = 0 first draft, 1 revision
    jmp if_title_check              ; $8009 carry clear when the draft passes
    jmp if_finish_card              ; $800C commit card IF_DI after its title job
    jmp if_boot                     ; $800F rest of reset
    jmp if_browse                   ; $8012 card browser after a run
.assert if_b22_entry = B22_PLAN, error, "planner jump table must start the bank"

.include "tables/idea_forge_plan.inc"

; ---------------------------------------------------------------------------
; Generator: John Metcalf's 16-bit xorshift (7, 9, 8). Returns A = new high.
; ---------------------------------------------------------------------------
if_rnd:
    lda P_RNG+1
    lsr a
    lda P_RNG
    ror a
    eor P_RNG+1
    sta P_RNG+1
    ror a
    eor P_RNG
    sta P_RNG
    eor P_RNG+1
    sta P_RNG+1
    rts

; One set bit of P_MASK: the r-th with r = (draw * count) >> 8. Carry set and
; no draw when the mask is empty. Returns A = bit index.
if_pick:
    lda #0
    sta P_CNT
    ldx #15
@count:
    jsr if_bit_x
    beq :+
    inc P_CNT
:
    dex
    bpl @count
    lda P_CNT
    bne :+
    sec
    rts
:
    jsr if_rnd
    sta P_T0                        ; draw
    lda #0
    sta P_T1                        ; r (high byte of draw * count)
    sta P_T2                        ; low byte
    ldx P_CNT
@mul:
    lda P_T2
    clc
    adc P_T0
    sta P_T2
    bcc :+
    inc P_T1
:
    dex
    bne @mul
    ldx #0
@walk:
    jsr if_bit_x
    beq @next
    lda P_T1
    beq @found
    dec P_T1
@next:
    inx
    bne @walk                       ; never wraps: r < count
@found:
    txa
    clc
    rts

; Z clear when bit X of P_MASK is set. Preserves X.
if_bit_x:
    cpx #8
    bcs @hi
    lda P_MASK
    and if_bits,x
    rts
@hi:
    lda P_MASK+1
    and if_bits-8,x
    rts

if_bits: .byte $01, $02, $04, $08, $10, $20, $40, $80

; A = bit 0..15 -> P_T0 (low), P_T1 (high) one-hot. Preserves X, Y.
if_onehot:
    pha
    lda #0
    sta P_T0
    sta P_T1
    pla
    cmp #8
    bcs @hi
    sty P_T2
    tay
    lda if_bits,y
    sta P_T0
    ldy P_T2
    rts
@hi:
    sty P_T2
    and #7
    tay
    lda if_bits,y
    sta P_T1
    ldy P_T2
    rts

; Pick from P_MASK, then from P_ALT if the first mask was empty.
if_pick_or_alt:
    jsr if_pick
    bcc @ok
    lda P_ALT
    sta P_MASK
    lda P_ALT+1
    sta P_MASK+1
    jsr if_pick
@ok:
    rts

; ---------------------------------------------------------------------------
; Typed words: the first keyword matching the start of a word of three or
; more letters pins its field, unless that field is already pinned.
; ---------------------------------------------------------------------------
if_pins:
    lda #$FF
    sta P_PIN
    sta P_PIN+1
    sta P_PIN+2
    sta P_PIN+3
    ldx #0                          ; text cursor
@word:
    cpx IF_TLEN
    bcs @done
    lda IF_TEXT,x
    cmp #' '
    bne @start
    inx
    bne @word
@start:
    stx P_T3                        ; word start
@scan:
    inx
    cpx IF_TLEN
    bcs @end
    lda IF_TEXT,x
    cmp #' '
    bne @scan
@end:
    stx P_T4                        ; word end
    txa
    sec
    sbc P_T3
    cmp #3
    bcc @word
    sta P_T5                        ; word length
    lda #<if_keywords
    sta IF_PP
    lda #>if_keywords
    sta IF_PP+1
    lda #IF_KEYWORDS
    sta P_CNT
@key:
    ldy #4
    lda (IF_PP),y                   ; key length
    cmp P_T5
    beq :+
    bcs @no
:
    sta P_T2
    ldx P_T3
    ldy #0
@cmp:
    lda (IF_PP),y
    cmp IF_TEXT,x
    bne @no
    inx
    iny
    cpy P_T2
    bne @cmp
    ldy #5
    lda (IF_PP),y                   ; kind
    tax
    iny
    lda P_PIN,x
    cmp #$FF
    bne @next_word
    lda (IF_PP),y
    sta P_PIN,x
    jmp @next_word
@no:
    lda IF_PP
    clc
    adc #7
    sta IF_PP
    bcc :+
    inc IF_PP+1
:
    dec P_CNT
    bne @key
@next_word:
    ldx P_T4
    jmp @word
@done:
    rts

; ---------------------------------------------------------------------------
; Plan ten cards.
; ---------------------------------------------------------------------------
if_plan:
    lda IF_SEED
    sta P_RNG
    lda IF_SEED+1
    sta P_RNG+1
    ora P_RNG
    bne :+
    lda #$2B
    sta P_RNG
    lda #$1D
    sta P_RNG+1
:
    jsr if_pins
    lda #0
    sta P_USED_G
    sta P_USED_G+1
    sta P_USED_V
    sta P_USED_V+1
    sta P_USED_AI
    sta IF_DI
@card:
    lda #ST_PLAN
    jsr if_status_card
    ldx #11
    lda #0
:
    sta W_CARD,x
    dex
    bpl :-
    ; setting
    lda P_PIN+0
    cmp #$FF
    bne @set
    jsr if_full_mask
    jsr if_pick
@set:
    sta W_SET
    ; genre and verb
    lda P_PIN+1
    cmp #$FF
    beq @free_verb
    sta W_VERB
    lda P_PIN+3
    cmp #$FF
    bne @genre_pinned_v
    ldx W_VERB
    lda if_verb_genres_lo,x
    sta P_ALT
    and P_USED_G
    eor P_ALT                       ; mask & ~used
    sta P_MASK
    lda if_verb_genres_hi,x
    sta P_ALT+1
    and P_USED_G+1
    eor P_ALT+1
    sta P_MASK+1
    jsr if_pick_or_alt
@genre_pinned_v:
    sta W_GENRE
    jmp @hero
@free_verb:
    lda P_PIN+3
    cmp #$FF
    bne @genre_pinned
    lda #$FF
    sta P_ALT
    lda #$0F
    sta P_ALT+1
    lda P_USED_G
    eor #$FF
    sta P_MASK
    lda P_USED_G+1
    eor #$FF
    and #$0F
    sta P_MASK+1
    jsr if_pick_or_alt
@genre_pinned:
    sta W_GENRE
    tax
    lda if_genre_verbs_lo,x
    sta P_ALT
    and P_USED_V
    eor P_ALT
    sta P_MASK
    lda if_genre_verbs_hi,x
    sta P_ALT+1
    and P_USED_V+1
    eor P_ALT+1
    sta P_MASK+1
    jsr if_pick_or_alt
    sta W_VERB
@hero:
    lda P_PIN+2
    cmp #$FF
    bne :+
    jsr if_full_mask
    jsr if_pick
:
    sta W_HERO
    lda #$FF
    sta P_MASK
    lda #0
    sta P_MASK+1
    jsr if_pick
    sta W_ADJ
    jsr if_full_mask
    jsr if_pick
    sta W_TWIST
    ldx W_GENRE
    lda if_genre_ais,x
    sta P_ALT
    and P_USED_AI
    eor P_ALT
    sta P_MASK
    lda #0
    sta P_ALT+1
    sta P_MASK+1
    jsr if_pick_or_alt
    sta W_AI
    ldx W_SET
    lda if_setting_tw,x
    sta W_W1
    ldx W_VERB
    lda if_verb_tw,x
    sta W_W2
    lda #0
    sta P_TRIED_V
    sta P_TRIED_V+1
    sta P_TRIED_G
    sta P_TRIED_G+1
    sta P_TRIED_AI
    sta P_TRIED_T
    sta P_TRIED_T+1
    sta P_TVAR
    sta W_REVS
@check:
    lda #ST_CHECK
    jsr if_status_card
    lda #0
    sta P_ALL
    jsr if_check
    lda P_FIX
    bne :+
    jmp @settled
:
    lda W_REVS
    cmp #IF_MAX_PLAN_REV
    bne @revise
    ; Authored fallback for every field that can still fail.
    ldx W_GENRE
    lda if_genre_safe_verb,x
    sta W_VERB
    lda if_genre_safe_ai,x
    sta W_AI
    ldx W_VERB
    lda if_verb_tw,x
    sta W_W2
    lda #0
    sta W_TWIST
    lda W_FLAGS
    ora #F_FALLBACK
    sta W_FLAGS
    jmp @settled
@revise:
    inc W_REVS
    lda W_REVS
    ldx #ST_REVISE
    ldy #IF_MAX_PLAN_REV
    jsr if_status
    lda P_FIX
    cmp #FIX_VERB
    bne :+
    jmp @fix_verb
:
    cmp #FIX_AI
    bne :+
    jmp @fix_ai
:
    cmp #FIX_TWIST
    bne :+
    jmp @fix_twist
:
    ; FIX_TITLE: the hero's word first, then step through the modifiers.
    inc P_TVAR
    lda P_TVAR
    cmp #1
    bne @step_w1
    ldx W_HERO
    lda if_hero_tw,x
    sta W_W1
    jmp @check
@step_w1:
    lda W_W1
    clc
    adc #7
    cmp #IF_W1_COUNT
    bcc :+
    sbc #IF_W1_COUNT
:
    sta W_W1
    jmp @check
@fix_verb:
    lda W_VERB
    jsr if_onehot
    lda P_TRIED_V
    ora P_T0
    sta P_TRIED_V
    lda P_TRIED_V+1
    ora P_T1
    sta P_TRIED_V+1
    lda P_PIN+1
    cmp #$FF
    beq @other_verb
    ; Pinned verb: try another genre for it instead.
    lda W_GENRE
    jsr if_onehot
    lda P_TRIED_G
    ora P_T0
    sta P_TRIED_G
    lda P_TRIED_G+1
    ora P_T1
    sta P_TRIED_G+1
    ldx W_VERB
    lda P_TRIED_G
    eor #$FF
    and if_verb_genres_lo,x
    sta P_MASK
    lda P_TRIED_G+1
    eor #$FF
    and if_verb_genres_hi,x
    sta P_MASK+1
    jsr if_pick
    bcs @other_verb                 ; every genre tried: free the pin for this card
    sta W_GENRE
    jmp @check
@other_verb:
    ldx W_GENRE
    lda P_TRIED_V
    eor #$FF
    and if_genre_verbs_lo,x
    sta P_MASK
    lda P_TRIED_V+1
    eor #$FF
    and if_genre_verbs_hi,x
    sta P_MASK+1
    jsr if_pick
    bcs :+
    sta W_VERB
    tax
    lda if_verb_tw,x
    sta W_W2
:
    jmp @check
@fix_ai:
    lda W_AI
    jsr if_onehot
    lda P_TRIED_AI
    ora P_T0
    sta P_TRIED_AI
    ldx W_GENRE
    eor #$FF
    and if_genre_ais,x
    sta P_MASK
    lda #0
    sta P_MASK+1
    jsr if_pick
    bcs :+
    sta W_AI
:
    jmp @check
@fix_twist:
    lda W_TWIST
    jsr if_onehot
    lda P_TRIED_T
    ora P_T0
    sta P_TRIED_T
    eor #$FF
    sta P_MASK
    lda P_TRIED_T+1
    ora P_T1
    sta P_TRIED_T+1
    eor #$FF
    sta P_MASK+1
    jsr if_pick
    bcs :+
    sta W_TWIST
:
    jmp @check
@settled:
    lda #0
    sta P_ALL
    jsr if_check
    lda P_MASKOUT
    sta W_CRIT
    ; Mark the genre, verb and AI used, resetting each set once it is full.
    lda W_GENRE
    jsr if_onehot
    lda P_USED_G
    ora P_T0
    sta P_USED_G
    lda P_USED_G+1
    ora P_T1
    sta P_USED_G+1
    cmp #$0F
    bne :+
    lda P_USED_G
    cmp #$FF
    bne :+
    lda #0
    sta P_USED_G
    sta P_USED_G+1
:
    lda W_VERB
    jsr if_onehot
    lda P_USED_V
    ora P_T0
    sta P_USED_V
    lda P_USED_V+1
    ora P_T1
    sta P_USED_V+1
    and P_USED_V
    cmp #$FF
    bne :+
    lda #0
    sta P_USED_V
    sta P_USED_V+1
:
    lda W_AI
    jsr if_onehot
    lda P_USED_AI
    ora P_T0
    sta P_USED_AI
    cmp #$3F
    bne :+
    lda #0
    sta P_USED_AI
:
    jsr if_store_w
    inc IF_DI
    lda IF_DI
    cmp #IF_CARDS
    beq :+
    jmp @card
:
    rts

if_full_mask:
    lda #$FF
    sta P_MASK
    sta P_MASK+1
    rts

; Status A for card IF_DI + 1 of ten, then wait for a frame so the step shows.
if_status_card:
    tax
    lda IF_DI
    clc
    adc #1
    ldy #IF_CARDS
; X = status, A = number, Y = denominator.
if_status:
    jsr if_post_status
    jmp if_sync

; ---------------------------------------------------------------------------
; Card table access: X = card -> IF_CP = $6F80 + 12 * X.
; ---------------------------------------------------------------------------
if_card_ptr:
    lda if_card_lo,x
    sta IF_CP
    lda #>IF_CARD_TABLE
    sta IF_CP+1
    rts
if_card_lo:
.repeat IF_CARDS, I
    .byte <(IF_CARD_TABLE + I * IF_CARD_SIZE)
.endrepeat
.assert >(IF_CARD_TABLE + IF_CARDS * IF_CARD_SIZE - 1) = >IF_CARD_TABLE, error, "card table stays in one page"

if_store_w:
    ldx IF_DI
    jsr if_card_ptr
    ldy #IF_CARD_SIZE-1
:
    lda W_CARD,y
    sta (IF_CP),y
    dey
    bpl :-
    rts

if_load_w:
    ldx IF_DI
    jsr if_card_ptr
    ldy #IF_CARD_SIZE-1
:
    lda (IF_CP),y
    sta W_CARD,y
    dey
    bpl :-
    rts

; ---------------------------------------------------------------------------
; Critics on W_CARD against earlier cards (P_ALL = 0) or every other card
; (P_ALL = 1). P_MASKOUT gets one bit per passing critic; P_FIX names the
; field to revise for the first failure (0 when all pass).
; ---------------------------------------------------------------------------
if_check:
    lda #0
    sta P_MASKOUT
    sta P_FIX
    ; FIT
    jsr if_fit
    bcc :+
    lda #FIX_TITLE
    jsr if_fail
    jmp @buttons
:
    lda #K_FIT
    jsr if_pass
@buttons:
    ldx W_GENRE
    lda if_genre_hasb,x
    sta P_T0
    ldx W_VERB
    lda if_verb_hasb,x
    sta P_T1
    and P_T0
    beq :+
    lda #FIX_VERB
    jsr if_fail
    jmp @ai
:
    ldx W_AI
    lda if_ai_button,x
    cmp #BTN_USE_B
    bne :+
    inc P_T1
:
    lda P_T0
    clc
    adc P_T1
    cmp #2
    bcc :+
    lda #FIX_AI
    jsr if_fail
    jmp @ai
:
    lda #K_BUTTONS
    jsr if_pass
@ai:
    ldx W_AI
    ldy if_ai_pref,x
    lda if_ai_boards,x
    and if_bits,y
    beq @ai_bad
    lda if_ai_total,x
    cmp #33
    bcs @ai_bad
    lda W_GENRE
    cmp #8
    bcs :+
    tay
    lda if_ai_genres_lo,x
    and if_bits,y
    jmp @ai_bit
:
    and #7
    tay
    lda if_ai_genres_hi,x
    and if_bits,y
@ai_bit:
    beq @ai_bad
    lda #K_AI
    jsr if_pass
    jmp @consistent
@ai_bad:
    lda #FIX_AI
    jsr if_fail
@consistent:
    ldx W_SET
    lda if_setting_tags,x
    sta P_T0
    ldx W_VERB
    lda if_verb_need,x
    beq @twist
    and P_T0
    bne @twist
    lda #FIX_VERB
    jsr if_fail
    jmp @original
@twist:
    ldx W_TWIST
    lda if_twist_need,x
    beq :+
    and P_T0
    beq @twist_bad
:
    lda if_twist_forbid,x
    and P_T0
    bne @twist_bad
    lda #K_CONSISTENT
    jsr if_pass
    jmp @original
@twist_bad:
    lda #FIX_TWIST
    jsr if_fail
@original:
    jsr if_original
    bcc :+
    lda #FIX_TITLE
    jsr if_fail
    jmp @distinct
:
    lda #K_ORIGINAL
    jsr if_pass
@distinct:
    jsr if_pair_dup
    bcc :+
    lda #FIX_VERB
    jsr if_fail
    rts
:
    jsr if_same_word
    bcs @title_bad
    jsr if_title_dup
    bcs @title_bad
    lda #K_DISTINCT
    jmp if_pass
@title_bad:
    lda #FIX_TITLE
    ; fall through
if_fail:
    ldx P_FIX
    bne :+
    sta P_FIX
:
    rts
if_pass:
    ora P_MASKOUT
    sta P_MASKOUT
    rts

; Carry set when the title is longer than IF_TITLE_MAX.
if_fit:
    ldx W_W1
    lda if_w1_len,x
    sec                             ; + 1 for the space
    ldx W_W2
    adc if_w2_len,x
    cmp #IF_TITLE_MAX+1
    rts

; Carry set when the title touches the commercial list: a flagged word or
; hero, or the CRC-16 of the joined title words.
if_original:
    ldx W_W1
    lda if_w1_flag,x
    ldx W_W2
    ora if_w2_flag,x
    ldx W_HERO
    ora if_hero_flag,x
    bne @hit
    jsr sv_crc_init
    ldx W_W1
    lda if_w1p_lo,x
    ldy if_w1p_hi,x
    jsr if_crc_str
    ldx W_W2
    lda if_w2p_lo,x
    ldy if_w2p_hi,x
    jsr if_crc_str
    ldx #IF_HASHES-1
@scan:
    lda if_hash_lo,x
    cmp sv_crc
    bne :+
    lda if_hash_hi,x
    cmp sv_crc+1
    beq @hit
:
    dex
    bpl @scan
    clc
    rts
@hit:
    sec
    rts

; Fold the length-prefixed string at A (lo), Y (hi) into sv_crc.
if_crc_str:
    sta IF_PP
    sty IF_PP+1
    ldy #0
    lda (IF_PP),y
    sta P_T5
    beq @done
@byte:
    iny
    lda (IF_PP),y
    jsr sv_crc_byte
    cpy P_T5
    bne @byte
@done:
    rts

if_same_word:
    ldx W_W1
    lda if_w1_same,x
    cmp W_W2
    beq :+
    clc
    rts
:
    sec
    rts

; Walk the cards compared with W_CARD: card X is compared when X < IF_DI, or
; when P_ALL is set and X != IF_DI. Carry set when the routine at P_VEC says
; the card at IF_CP matches.
if_any_other:
    ldx #0
@loop:
    cpx IF_DI
    beq @next
    bcc @take
    lda P_ALL
    beq @none
@take:
    stx P_T3
    jsr if_card_ptr
    jsr @call
    bcs @hit
    ldx P_T3
@next:
    inx
    cpx #IF_CARDS
    bne @loop
@none:
    clc
    rts
@hit:
    rts
@call:
    jmp (P_VEC)

if_pair_dup:
    lda #<@same
    sta P_VEC
    lda #>@same
    sta P_VEC+1
    jmp if_any_other
@same:
    ldy #C_GENRE
    lda (IF_CP),y
    cmp W_GENRE
    bne @no
    ldy #C_VERB
    lda (IF_CP),y
    cmp W_VERB
    bne @no
    ldy #C_AI
    lda (IF_CP),y
    cmp W_AI
    bne @no
    sec
    rts
@no:
    clc
    rts

if_title_dup:
    lda #<@same
    sta P_VEC
    lda #>@same
    sta P_VEC+1
    jmp if_any_other
@same:
    ldy #C_W1
    lda (IF_CP),y
    cmp W_W1
    bne @no
    ldy #C_W2
    lda (IF_CP),y
    cmp W_W2
    bne @no
    sec
    rts
@no:
    clc
    rts

; ---------------------------------------------------------------------------
; Title job set-up for card IF_DI. A = 0: first draft from the setting and
; verb words. A = 1: revision that keeps the drafted first word and bans the
; rejected second word. Writes the prompt, the runtime descriptor and the
; head state; returns A = first position to compute.
; ---------------------------------------------------------------------------
if_job_setup:
    sta P_T4
    jsr if_load_w
    lda #1                          ; BOS
    sta PRG_PROMPT
    lda #0
    sta PRG_PROMPT+1
    ldy #2
    ldx W_SET
    lda if_sp_len,x
    sta P_T5
    beq @verb
    lda if_sp_lo0,x
    sta PRG_PROMPT,y
    lda if_sp_hi0,x
    sta PRG_PROMPT+1,y
    iny
    iny
    dec P_T5
    beq @verb
    lda if_sp_lo1,x
    sta PRG_PROMPT,y
    lda if_sp_hi1,x
    sta PRG_PROMPT+1,y
    iny
    iny
    dec P_T5
    beq @verb
    lda if_sp_lo2,x
    sta PRG_PROMPT,y
    lda if_sp_hi2,x
    sta PRG_PROMPT+1,y
    iny
    iny
@verb:
    ldx W_VERB
    lda if_vp_len,x
    sta P_T5
    lda if_vp_lo0,x
    sta PRG_PROMPT,y
    lda if_vp_hi0,x
    sta PRG_PROMPT+1,y
    iny
    iny
    dec P_T5
    beq @prompt_done
    lda if_vp_lo1,x
    sta PRG_PROMPT,y
    lda if_vp_hi1,x
    sta PRG_PROMPT+1,y
    iny
    iny
    dec P_T5
    beq @prompt_done
    lda if_vp_lo2,x
    sta PRG_PROMPT,y
    lda if_vp_hi2,x
    sta PRG_PROMPT+1,y
    iny
    iny
    dec P_T5
    beq @prompt_done
    lda if_vp_lo3,x
    sta PRG_PROMPT,y
    lda if_vp_hi3,x
    sta PRG_PROMPT+1,y
    iny
    iny
@prompt_done:
    lda P_T4
    bne @revision
    lda #$FF
    sta H_BAN
    lda #1
    sta H_ROLE
    lda #<if_t1_n0
    sta IF_NODE
    lda #>if_t1_n0
    sta IF_NODE+1
    ; Reuse the setting's KV positions when the last job computed them.
    ldx W_SET
    lda #0
    cpx H_KV_SET
    bne :+
    lda if_sp_len,x
    clc
    adc #1
:
    sta H_START
    jmp @descriptor
@revision:
    ldx H_W1
    lda if_w1t_len,x
    sta P_T5
    lda if_w1t_lo0,x
    sta PRG_PROMPT,y
    lda if_w1t_hi0,x
    sta PRG_PROMPT+1,y
    iny
    iny
    dec P_T5
    beq @w1_done
    lda if_w1t_lo1,x
    sta PRG_PROMPT,y
    lda if_w1t_hi1,x
    sta PRG_PROMPT+1,y
    iny
    iny
    dec P_T5
    beq @w1_done
    lda if_w1t_lo2,x
    sta PRG_PROMPT,y
    lda if_w1t_hi2,x
    sta PRG_PROMPT+1,y
    iny
    iny
@w1_done:
    lda H_W2
    sta H_BAN
    lda #2
    sta H_ROLE
    lda #<if_t2_n0
    sta IF_NODE
    lda #>if_t2_n0
    sta IF_NODE+1
    tya
    lsr a
    sec
    sbc #1
    sta H_START                     ; recompute only the last W1 position
@descriptor:
    tya
    lsr a
    sta H_PLEN
    sta ZP_RT_PROMPT_LEN
    lda #<PRG_PROMPT
    sta ZP_RT_PROMPT_PTR
    lda #>PRG_PROMPT
    sta ZP_RT_PROMPT_PTR+1
    lda #8
    sta ZP_RT_MAX_GEN
    lda #0
    sta H_DONE
    lda H_START
    rts

; ---------------------------------------------------------------------------
; Constrained head, called by the runtime after the LM head with PRG-RAM
; bank 0 mapped. Chooses among the current trie node's children by the
; largest logit (first, lowest token id, on ties), skipping a banned leaf,
; writes ZP_BEST_ID_L/H and advances the word state.
; ---------------------------------------------------------------------------
if_hook:
    ldy #0
    lda (IF_NODE),y
    sta H_LEFT
    lda #$FF
    sta H_BEST
    iny                             ; Y = first entry
@entry:
    sty H_OFF
    lda H_ROLE
    cmp #2
    bne @take
    iny
    iny
    iny
    iny
    lda (IF_NODE),y                 ; lo
    iny
    cmp (IF_NODE),y                 ; hi
    bne @take
    cmp H_BAN
    beq @skip
@take:
    ldy H_OFF
    lda (IF_NODE),y                 ; token lo
    asl a
    sta IF_LP
    iny
    lda (IF_NODE),y                 ; token hi
    rol a
    clc
    adc #>PRG_LOGITS
    sta IF_LP+1
    ldy #0
    lda (IF_LP),y
    sta H_LOGIT
    iny
    lda (IF_LP),y
    sta H_LOGIT+1
    lda H_BEST
    cmp #$FF
    beq @better
    ; best - this < 0 means this is strictly larger
    lda H_BLOG
    cmp H_LOGIT
    lda H_BLOG+1
    sbc H_LOGIT+1
    bvc :+
    eor #$80
:
    bpl @skip
@better:
    lda H_OFF
    sta H_BEST
    lda H_LOGIT
    sta H_BLOG
    lda H_LOGIT+1
    sta H_BLOG+1
@skip:
    lda H_OFF
    clc
    adc #6
    tay
    dec H_LEFT
    bne @entry
    ; Commit the chosen child.
    ldy H_BEST
    lda (IF_NODE),y
    sta ZP_BEST_ID_L
    iny
    lda (IF_NODE),y
    sta ZP_BEST_ID_H
    iny
    lda (IF_NODE),y
    sta H_NEXT
    iny
    lda (IF_NODE),y
    sta H_NEXT+1
    iny
    lda (IF_NODE),y
    sta H_LO
    iny
    lda (IF_NODE),y
    sta H_HI
    lda H_ROLE
    cmp #1
    bne @second
    lda H_NEXT+1
    bne @descend
    lda H_LO                        ; first word complete
    sta H_W1
    lda #2
    sta H_ROLE
    lda #<if_t2_n0
    sta IF_NODE
    lda #>if_t2_n0
    sta IF_NODE+1
    rts
@second:
    ; Unbanned words left in [lo, hi]: one means the word is decided.
    lda H_HI
    sec
    sbc H_LO
    sta P_T0                        ; count - 1
    lda H_BAN
    cmp H_LO
    bcc @counted
    lda H_HI
    cmp H_BAN
    bcc @counted
    dec P_T0
@counted:
    lda P_T0
    beq @decided
    lda H_NEXT+1
    beq @decided
@descend:
    lda H_NEXT
    sta IF_NODE
    lda H_NEXT+1
    sta IF_NODE+1
    rts
@decided:
    lda H_LO
    cmp H_BAN
    bne :+
    lda H_HI
:
    sta H_W2
    lda #1
    sta H_DONE
    rts

; ---------------------------------------------------------------------------
; Title critics for card IF_DI with the drafted words H_W1, H_W2: fits,
; original, two different words, and no other card has the same title.
; Carry clear when the draft passes.
; ---------------------------------------------------------------------------
if_title_check:
    jsr if_load_w
    lda H_W1
    sta W_W1
    lda H_W2
    sta W_W2
    jsr if_fit
    bcs @fail
    jsr if_original
    bcs @fail
    jsr if_same_word
    bcs @fail
    lda #1
    sta P_ALL
    jsr if_title_dup
@fail:
    rts

; Commit card IF_DI after its title job: H_OK = 1 takes the drafted words.
if_finish_card:
    jsr if_load_w
    lda H_OK
    beq :+
    lda H_W1
    sta W_W1
    lda H_W2
    sta W_W2
    lda W_FLAGS
    ora #F_MODEL
    sta W_FLAGS
:
    lda W_FLAGS
    ora #F_TRIED
    sta W_FLAGS
    lda H_TREVS
    asl a
    asl a
    asl a
    asl a
    ora W_REVS
    sta W_REVS
    lda #0
    sta P_ALL
    jsr if_check
    lda P_MASKOUT
    sta W_CRIT
    jmp if_store_w

.include "examples/idea_forge/screens.inc"
