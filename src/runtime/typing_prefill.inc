; =============================================================================
; Tokens4NES Typing-Time Incremental Prompt Prefill, Pause Speculation, and
; Progressive Letter Reveal Runtime Module (Issue #146, 100% 6502 Assembly)
; =============================================================================
; Reusable on both period boards: SXROM (MMC1B) and EWROM (MMC5).
; Zero NMI mapper writes. Zero extra KV RAM (reuses existing 28,560 B KV cache).
;
; Guarantees:
;   1. Identity binding: cached KV slots and speculative output are bound to
;      (TABLE_MASTER_CRC16, TP_SCENE_ID, ZP_MAPPER_ID, ZP_LFSR_LO:HI).
;      Any mismatch invalidates cleanly.
;   2. Exact BPE rollback: every draft change runs Bank 22 pad_encode and
;      computes the Longest Common Token Prefix (LCP) against TP_CACHE_IDS.
;      Stale tail tokens (including tok512 packed-token boundary merges) are
;      rolled back before any forward pass or Send commit.
;   3. Zero pre-submit leak: speculative first-reply token and decoded text
;      live strictly in hidden PRG-RAM scratch (TP_SPEC_FRAG) and are NEVER
;      pushed to RAM_UI_RING or NT0 until explicit Send (TP_SUBMIT_REQ = 1).
;   4. Atomic cancel/scene-switch isolation: NMI increments TP_REVEAL_EPOCH
;      on B (cancel) or SELECT (scene change), atomically gating off
;      RAM_UI_RING (TP_MAIN_RING_EPOCH != TP_REVEAL_EPOCH) on that exact frame.
; =============================================================================

; --- Mode Flags (TP_MODE) ---
TP_MODE_INCR_PREFILL = $01  ; bit 0: incremental prefill committed prefix while typing
TP_MODE_PAUSE_SPEC   = $02  ; bit 1: optional idle-pause speculation of reply token 0
TP_MODE_WARM_PREFIX  = $04  ; bit 2: #106 Bank 23 warm fixed-scene prefix restore
TP_MODE_STAGGER_REV  = $08  ; bit 3: 1=cadenced 1-glyph reveal, 0=immediate burst (up to 3/fr)

; --- Runtime States (TP_STATE) ---
TP_ST_EDITING        = 0
TP_ST_PREFILLING     = 1
TP_ST_SPECULATING    = 2
TP_ST_GENERATING     = 3
TP_ST_DONE           = 4
TP_ST_CANCELLED      = 5

TP_MAX_DRAFT         = 29
TP_MAX_TOKENS        = 20

; --- Zero-Page Control Block ($60-$7F, 32 bytes) ---
TP_MODE              = $60
TP_SCENE_ID          = $61
TP_CACHE_LEN         = $62
TP_CACHE_SCENE       = $63
TP_CACHE_MODEL_LO    = $64
TP_CACHE_MODEL_HI    = $65
TP_CACHE_MAPPER      = $66
TP_DRAFT_LEN         = $67
TP_DRAFT_REV_SYNC    = $68
TP_IDLE_LO           = $69
TP_IDLE_HI           = $6A
TP_SPEC_VALID        = $6B
TP_SPEC_PLEN         = $6C
TP_SPEC_TOK_L        = $6D
TP_SPEC_TOK_H        = $6E
TP_SPEC_FRAG_LEN     = $6F
TP_SPEC_BASE_SEED_L  = $70
TP_SPEC_BASE_SEED_H  = $71
TP_SPEC_NEXT_SEED_L  = $72
TP_SPEC_NEXT_SEED_H  = $73
TP_SPEC_MODEL_LO     = $74
TP_SPEC_MODEL_HI     = $75
TP_SPEC_SCENE        = $76
TP_REVEAL_HEAD       = $77
TP_REVEAL_TAIL       = $78
TP_REVEAL_CADENCE    = $79
TP_REVEAL_TIMER      = $7A
TP_REVEAL_EPOCH      = $7B
TP_MAIN_RING_EPOCH   = $7C
TP_DISCARDED_PASSES  = $7D
TP_PREFILL_HITS      = $7E
TP_STATE             = $7F

; --- Zero-Page Flags ($9C-$9F, 4 bytes) ---
TP_SPEC_HIT          = $9C
TP_IDLE_THRESH       = $9D
TP_SUBMIT_REQ        = $9E
TP_CANCEL_FLAG       = $9F

; --- Zero-Page NMI-Owned Live Draft Shadow ($C0-$DF, 32 bytes, lock-free seqlock) ---
TP_LIVE_DRAFT        = $C0  ; 30 bytes ($C0-$DD)
TP_LIVE_LEN          = $DE  ; 1 byte (0..29)
TP_LIVE_REV          = $DF  ; 1 byte monotonic revision (written ONLY by NMI)

; --- Zero-Page Reveal & Telemetry State ($E0-$EF, 16 bytes) ---
TP_REVEAL_COL        = $E0
TP_REVEAL_ROW        = $E1
TP_IN_EDITOR         = $E2
TP_KB_OLD            = $E3
TP_SPEC_REV          = $E4
TP_SUBMIT_REV        = $E5
TP_SCENE_CHANGED     = $E6
TP_BAD_PREFIX        = $E7
TP_ACTIVE_EPOCH      = $E8
TP_REVEAL_TOTAL      = $E9
TP_CANCEL_START_LO   = $EA
TP_CANCEL_LAT        = $EB
TP_DRAFT_DRAWN_REV   = $EC
TP_EDIT_MAX_LAT      = $ED
TP_LCP_TMP           = $EE
TP_LCP_LIM           = $EF

ZP_ASSERT_FREE TP_MODE, 32, "typing_prefill control $60-$7F"
ZP_ASSERT_FREE TP_SPEC_HIT, 4, "typing_prefill flags $9C-$9F"
ZP_ASSERT_FREE TP_LIVE_DRAFT, 32, "typing_prefill live draft $C0-$DF"
ZP_ASSERT_FREE TP_REVEAL_COL, 16, "typing_prefill reveal/telemetry $E0-$EF"

; --- PRG-RAM Bank 0 Buffers (127 bytes total; zero KV RAM overhead) ---
; PAD_COUNT / PAD_IDS live in PRG_PROMPT ($67C0-$67E8, 41 bytes)
; Cache IDs, hidden speculative fragment, and draft snapshot live in $6EA8-$6EFD (86 bytes)
TP_CACHE_IDS         = $6EA8  ; 40 B: 20 x uint16 LE cached KV token IDs
TP_SPEC_FRAG         = $6ED0  ; 16 B: hidden speculative decoded token (NEVER rendered before Send)
TP_DRAFT_SNAP        = $6EE0  ; 30 B: seqlock snapshot of normalized draft

.assert (TP_DRAFT_SNAP + 30) <= PRG_DIAG_DUMP, error, "typing_prefill Bank 0 scratch overlapped PRG_DIAG_DUMP"

; -----------------------------------------------------------------------------
; tp_init: Initialize typing prefill, speculation, and reveal state.
; -----------------------------------------------------------------------------
tp_init:
    lda #0
    sta TP_CACHE_LEN
    sta TP_CACHE_SCENE
    sta TP_DRAFT_LEN
    sta TP_DRAFT_REV_SYNC
    sta TP_IDLE_LO
    sta TP_IDLE_HI
    sta TP_SPEC_VALID
    sta TP_SPEC_PLEN
    sta TP_SPEC_TOK_L
    sta TP_SPEC_TOK_H
    sta TP_SPEC_FRAG_LEN
    sta TP_REVEAL_HEAD
    sta TP_REVEAL_TAIL
    sta TP_REVEAL_TIMER
    sta TP_REVEAL_EPOCH
    sta TP_MAIN_RING_EPOCH
    sta TP_DISCARDED_PASSES
    sta TP_PREFILL_HITS
    sta TP_SPEC_HIT
    sta TP_SUBMIT_REQ
    sta TP_CANCEL_FLAG
    sta TP_REVEAL_COL
    sta TP_REVEAL_ROW
    sta TP_SCENE_CHANGED
    sta TP_BAD_PREFIX
    sta TP_ACTIVE_EPOCH
    sta TP_REVEAL_TOTAL
    sta TP_CANCEL_LAT
    sta TP_DRAFT_DRAWN_REV
    sta TP_EDIT_MAX_LAT
    sta TP_LIVE_LEN
    sta TP_LIVE_REV
    sta TP_SCENE_ID
    sta TP_STATE

    lda #<TABLE_MASTER_CRC16
    sta TP_CACHE_MODEL_LO
    lda #>TABLE_MASTER_CRC16
    sta TP_CACHE_MODEL_HI
    lda ZP_MAPPER_ID
    sta TP_CACHE_MAPPER

    lda #(TP_MODE_INCR_PREFILL | TP_MODE_WARM_PREFIX | TP_MODE_STAGGER_REV)
    sta TP_MODE
    lda #2
    sta TP_REVEAL_CADENCE
    lda #12
    sta TP_IDLE_THRESH
    lda #1
    sta TP_IN_EDITOR
    rts

; -----------------------------------------------------------------------------
; tp_invalidate_spec: Discard hidden speculative branch & restore LFSR seed.
; -----------------------------------------------------------------------------
tp_invalidate_spec:
    lda TP_SPEC_VALID
    beq @done
    lda #0
    sta TP_SPEC_VALID
    sta TP_SPEC_PLEN
    sta TP_SPEC_FRAG_LEN
    ; Restore exact pre-speculation PRNG seed (critical for Top-K rollback!)
    lda TP_SPEC_BASE_SEED_L
    sta ZP_LFSR_LO
    lda TP_SPEC_BASE_SEED_H
    sta ZP_LFSR_HI
@done:
    rts

; -----------------------------------------------------------------------------
; tp_invalidate_all: Clear KV cache cursor and speculative branch cleanly.
; -----------------------------------------------------------------------------
tp_invalidate_all:
    lda #0
    sta TP_CACHE_LEN
    lda TP_SCENE_ID
    sta TP_CACHE_SCENE
    lda #<TABLE_MASTER_CRC16
    sta TP_CACHE_MODEL_LO
    lda #>TABLE_MASTER_CRC16
    sta TP_CACHE_MODEL_HI
    lda ZP_MAPPER_ID
    sta TP_CACHE_MAPPER
    jmp tp_invalidate_spec

; -----------------------------------------------------------------------------
; tp_snapshot_and_encode:
; Atomically snapshot TP_LIVE_DRAFT via seqlock on TP_LIVE_REV, then run
; real Bank 22 tok512 BPE pad_encode into PAD_COUNT / PAD_IDS.
; Caller must be in main thread. Maps PRG-RAM Bank 0.
; -----------------------------------------------------------------------------
tp_snapshot_and_encode:
    lda #0
    jsr mapper_set_ram_bank
@retry:
    lda TP_LIVE_REV
    sta TP_DRAFT_REV_SYNC
    lda TP_LIVE_LEN
    cmp #(TP_MAX_DRAFT + 1)
    bcc :+
    lda #TP_MAX_DRAFT
:
    sta TP_DRAFT_LEN
    ldx #0
@cp:
    cpx TP_DRAFT_LEN
    beq @chk_rev
    lda TP_LIVE_DRAFT,x
    sta TP_DRAFT_SNAP,x
    inx
    bne @cp
@chk_rev:
    lda TP_LIVE_REV
    cmp TP_DRAFT_REV_SYNC
    bne @retry

    ; Prepare PAD_BYTES = ' ' + TP_DRAFT_SNAP[0..TP_DRAFT_LEN-1]
    lda #' '
    sta PAD_BYTES
    ldx #0
@cp_pad:
    cpx TP_DRAFT_LEN
    beq @run_enc
    lda TP_DRAFT_SNAP,x
    sta PAD_BYTES+1,x
    inx
    bne @cp_pad
@run_enc:
    inx
    stx PAD_LENGTH
    jmp pad_encode

; -----------------------------------------------------------------------------
; tp_compute_lcp:
; Verify identity binding (model CRC, scene ID, mapper ID) and compute Longest
; Common Token Prefix between TP_CACHE_IDS[0..TP_CACHE_LEN) and
; PAD_IDS[0..PAD_COUNT). Rolls back TP_CACHE_LEN on any mismatch and
; invalidates any non-matching speculative branch.
; Output: A = new TP_CACHE_LEN (reusable KV positions).
; -----------------------------------------------------------------------------
tp_compute_lcp:
    lda #0
    jsr mapper_set_ram_bank

    ; 1. Identity binding check (model CRC, scene ID, mapper ID)
    lda TP_CACHE_MODEL_LO
    cmp #<TABLE_MASTER_CRC16
    bne @inv_all
    lda TP_CACHE_MODEL_HI
    cmp #>TABLE_MASTER_CRC16
    bne @inv_all
    lda TP_CACHE_SCENE
    cmp TP_SCENE_ID
    bne @inv_all
    lda TP_CACHE_MAPPER
    cmp ZP_MAPPER_ID
    bne @inv_all
    jmp @scan_lcp
@inv_all:
    lda TP_SPEC_VALID
    beq :+
    inc TP_DISCARDED_PASSES
:
    jsr tp_invalidate_all
    lda #0
    rts

@scan_lcp:
    ; lim = min(TP_CACHE_LEN, PAD_COUNT)
    lda TP_CACHE_LEN
    cmp PAD_COUNT
    bcc :+
    lda PAD_COUNT
:
    sta TP_LCP_LIM
    lda #0
    sta TP_LCP_TMP
@lp:
    lda TP_LCP_TMP
    cmp TP_LCP_LIM
    bcs @done_lcp
    asl a
    tax
    lda TP_CACHE_IDS,x
    cmp PAD_IDS,x
    bne @done_lcp
    lda TP_CACHE_IDS+1,x
    cmp PAD_IDS+1,x
    bne @done_lcp
    inc TP_LCP_TMP
    jmp @lp

@done_lcp:
    lda TP_LCP_TMP
    sta TP_CACHE_LEN

    ; Validate any standing speculative branch against exact prefix + seed + identity
    lda TP_SPEC_VALID
    beq @ret
    lda TP_SPEC_PLEN
    cmp PAD_COUNT
    bne @drop_spec
    cmp TP_CACHE_LEN
    bne @drop_spec
    lda TP_SPEC_SCENE
    cmp TP_SCENE_ID
    bne @drop_spec
    lda TP_SPEC_MODEL_LO
    cmp #<TABLE_MASTER_CRC16
    bne @drop_spec
    lda TP_SPEC_MODEL_HI
    cmp #>TABLE_MASTER_CRC16
    bne @drop_spec
    lda TP_SPEC_BASE_SEED_L
    cmp ZP_LFSR_LO
    bne @drop_spec
    lda TP_SPEC_BASE_SEED_H
    cmp ZP_LFSR_HI
    beq @ret
@drop_spec:
    inc TP_DISCARDED_PASSES
    jsr tp_invalidate_spec
@ret:
    lda TP_CACHE_LEN
    rts

; -----------------------------------------------------------------------------
; tp_try_warm_prefix:
; Restore optional #106 Bank 23 warm fixed-scene KV prefix when enabled,
; TP_CACHE_LEN == 0, PAD_COUNT >= PREFIX_ROWS, and leading token IDs match.
; Verifies exact CRC-16/CCITT byte-by-byte; fails closed on any corruption.
; -----------------------------------------------------------------------------
.ifdef BAKED_PREFIX
.include "tables/prefix.inc"
.assert PREFIX_ROWS > 0 .and PREFIX_ROWS <= 12, error, "prefix must fit RAM bank zero"
.assert PREFIX_MODEL = TABLE_MASTER_CRC16, error, "prefix table identity mismatch"
.endif

tp_try_warm_prefix:
.ifdef BAKED_PREFIX
    lda TP_MODE
    and #TP_MODE_WARM_PREFIX
    beq @skip_early
    lda TP_SCENE_ID
    bne @skip_early                 ; Bank 23 warm prefix belongs strictly to Scene 0!
    lda TP_CACHE_LEN
    bne @skip_early
    lda PAD_COUNT
    cmp #PREFIX_ROWS
    bcc @skip_early
    lda #0
    jsr mapper_set_ram_bank
    ldy #0
@match:
    lda PAD_IDS,y
    cmp prefix_words,y
    bne @skip_early
    iny
    cpy #(PREFIX_ROWS * 2)
    bne @match
    jmp @do_copy
@skip_early:
    sec
    rts
@do_copy:

    lda ZP_PRG_BANK
    pha
    lda #23
    jsr mapper_set_prg_bank
    lda #0
    jsr mapper_set_ram_bank
    jsr crc16_init
    ldy #0
    .repeat (PREFIX_ROWS*340)/256, page
:
        lda $8000+page*256,y
        sta $7000+page*256,y
        jsr crc16_update_byte
        iny
        bne :-
    .endrepeat
    .if (PREFIX_ROWS*340) .mod 256
@tail:
        lda $8000+((PREFIX_ROWS*340) & $FF00),y
        sta $7000+((PREFIX_ROWS*340) & $FF00),y
        jsr crc16_update_byte
        iny
        cpy #<(PREFIX_ROWS*340)
        bne @tail
    .endif
    pla
    jsr mapper_set_prg_bank
    lda ZP_RT_CANCEL_REQ
    bne @crc_bad
    lda ZP_CRC_LO
    cmp #<PREFIX_CHECK
    bne @crc_bad
    lda ZP_CRC_HI
    cmp #>PREFIX_CHECK
    bne @crc_bad

    ; CRC exact: record prefix_words in TP_CACHE_IDS and advance TP_CACHE_LEN
    lda #0
    jsr mapper_set_ram_bank
    ldy #0
@rec:
    lda prefix_words,y
    sta TP_CACHE_IDS,y
    iny
    cpy #(PREFIX_ROWS * 2)
    bne @rec
    lda #PREFIX_ROWS
    sta TP_CACHE_LEN
    lda TP_SCENE_ID
    sta TP_CACHE_SCENE
    lda #<TABLE_MASTER_CRC16
    sta TP_CACHE_MODEL_LO
    lda #>TABLE_MASTER_CRC16
    sta TP_CACHE_MODEL_HI
    lda ZP_MAPPER_ID
    sta TP_CACHE_MAPPER
    jsr crc16_init
    clc
    rts
@crc_bad:
    lda #1
    sta TP_BAD_PREFIX
    jsr crc16_init
    sec
    rts
@skip:
.endif
    sec
    rts

; -----------------------------------------------------------------------------
; tp_record_cache_slot:
; Record PAD_IDS[A] into TP_CACHE_IDS[A] and set TP_CACHE_LEN = A + 1.
; -----------------------------------------------------------------------------
tp_record_cache_slot:
    pha
    lda #0
    jsr mapper_set_ram_bank
    pla
    pha
    asl a
    tax
    lda PAD_IDS,x
    sta TP_CACHE_IDS,x
    lda PAD_IDS+1,x
    sta TP_CACHE_IDS+1,x
    pla
    clc
    adc #1
    sta TP_CACHE_LEN
    lda TP_SCENE_ID
    sta TP_CACHE_SCENE
    lda #<TABLE_MASTER_CRC16
    sta TP_CACHE_MODEL_LO
    lda #>TABLE_MASTER_CRC16
    sta TP_CACHE_MODEL_HI
    lda ZP_MAPPER_ID
    sta TP_CACHE_MAPPER
    rts

; -----------------------------------------------------------------------------
; tp_bg_prefill_step:
; Called from main loop while editing (TP_IN_EDITOR == 1).
;   - Syncs draft changes & LCP rollback via seqlock + Bank 22 pad_encode.
;   - Restores optional #106 warm prefix if applicable.
;   - Prefills one committed prefix token (pos < PAD_COUNT - 1) with
;     ZP_SKIP_LOGITS = 1 when TP_MODE_INCR_PREFILL is enabled.
;   - When idle >= TP_IDLE_THRESH and TP_MODE_PAUSE_SPEC is enabled, runs
;     the final prompt token with ZP_SKIP_LOGITS = 0 and caches the first
;     reply token strictly in hidden scratch (TP_SPEC_FRAG).
; -----------------------------------------------------------------------------
tp_bg_prefill_step:
    lda ZP_SELFTEST
    cmp #1
    beq :+
    rts
:
    ; Handle any pending scene switch or cancel while in editor
    lda TP_SCENE_CHANGED
    beq @chk_cancel_ed
    lda #0
    sta TP_SCENE_CHANGED
    sta ZP_RT_CANCEL_REQ
    sta TP_CANCEL_FLAG
    lda TP_SPEC_VALID
    beq :+
    inc TP_DISCARDED_PASSES
:
    jsr tp_invalidate_all
    jmp @sync_draft

@chk_cancel_ed:
    lda TP_CANCEL_FLAG
    beq @sync_draft
    lda #0
    sta TP_CANCEL_FLAG
    sta ZP_RT_CANCEL_REQ
    lda TP_SPEC_VALID
    beq :+
    inc TP_DISCARDED_PASSES
:
    jsr tp_invalidate_spec

@sync_draft:
    ; Re-encode whenever draft changed or cache never synced
    lda TP_LIVE_REV
    cmp TP_DRAFT_REV_SYNC
    bne @do_sync
    lda PAD_COUNT
    bne @check_warm
@do_sync:
    jsr tp_snapshot_and_encode
    jsr tp_compute_lcp

@check_warm:
    lda TP_MODE
    and #TP_MODE_INCR_PREFILL
    beq @ret_early
    ; Only restore warm prefix during typing if incremental prefill is on
    lda TP_CACHE_LEN
    bne @check_prefill
    jsr tp_try_warm_prefix

@check_prefill:
    ; If Send arrived, yield immediately to tp_commit_submit!
    lda TP_SUBMIT_REQ
    bne @ret_early

    ; Safe typing commit horizon: PAD_COUNT - 1 (leave open tail token unprefilled!)
    lda PAD_COUNT
    cmp #2
    bcc @ret_early
    sec
    sbc #1
    cmp TP_CACHE_LEN
    beq @maybe_spec
    bcc @maybe_spec
    jmp @do_bg_prefill
@ret_early:
    rts

@do_bg_prefill:

    ; Prefill one committed token at pos = TP_CACHE_LEN with ZP_SKIP_LOGITS = 1
    lda #0
    sta ZP_RT_CANCEL_REQ
    jsr mapper_set_ram_bank
    lda TP_CACHE_LEN
    sta ZP_POS
    asl a
    tax
    lda PAD_IDS,x
    sta ZP_CUR_TOK_L
    lda PAD_IDS+1,x
    sta ZP_CUR_TOK_H
    lda #1
    sta ZP_SKIP_LOGITS
    lda #TP_ST_PREFILLING
    sta TP_STATE

    jsr forward_pass
    bcs @bg_aborted

    ; Completed cleanly! Record slot ONLY if identity still matches
    lda TP_SCENE_CHANGED
    bne @bg_aborted
    lda ZP_POS
    jsr tp_record_cache_slot
    lda #TP_ST_EDITING
    sta TP_STATE
    rts

@bg_aborted:
    inc TP_DISCARDED_PASSES
    lda #0
    sta ZP_RT_CANCEL_REQ
    lda #TP_ST_EDITING
    sta TP_STATE
    rts

@maybe_spec:
    lda TP_MODE
    and #TP_MODE_PAUSE_SPEC
    beq @spec_ret_early
    lda TP_SPEC_VALID
    bne @spec_ret_early
    lda TP_SUBMIT_REQ
    bne @spec_ret_early
    ; Need TP_CACHE_LEN == PAD_COUNT - 1 and idle >= TP_IDLE_THRESH
    lda PAD_COUNT
    sec
    sbc #1
    cmp TP_CACHE_LEN
    bne @spec_ret_early
    lda TP_IDLE_HI
    bne @start_spec
    lda TP_IDLE_LO
    cmp TP_IDLE_THRESH
    bcs @start_spec
@spec_ret_early:
    rts

@start_spec:
    ; Bind speculation strictly to current draft rev, model, scene, and LFSR seed
    lda TP_DRAFT_REV_SYNC
    sta TP_SPEC_REV
    lda ZP_LFSR_LO
    sta TP_SPEC_BASE_SEED_L
    lda ZP_LFSR_HI
    sta TP_SPEC_BASE_SEED_H

    lda #0
    sta ZP_RT_CANCEL_REQ
    sta ZP_GEN_CNT
    jsr mapper_set_ram_bank

    lda PAD_COUNT
    sec
    sbc #1
    sta ZP_POS
    asl a
    tax
    lda PAD_IDS,x
    sta ZP_CUR_TOK_L
    sta ZP_TOK_PREV_L
    lda PAD_IDS+1,x
    sta ZP_CUR_TOK_H
    sta ZP_TOK_PREV_H
    lda #0
    sta ZP_SKIP_LOGITS
    lda #TP_ST_SPECULATING
    sta TP_STATE

    jsr forward_pass
    bcc :+
    jmp @spec_aborted
:
    ; Did draft edit, cancel, or scene change happen while speculating?
    lda TP_SCENE_CHANGED
    beq :+
    jmp @spec_aborted
:
    lda TP_CANCEL_FLAG
    beq :+
    jmp @spec_aborted
:
    lda TP_LIVE_REV
    cmp TP_SPEC_REV
    beq :+
    jmp @spec_aborted
:

    ; Commit final prompt token KV slot
    lda ZP_POS
    jsr tp_record_cache_slot

    ; Select speculative reply token 0 using exact sampler (with base seed)
    lda #0
    jsr mapper_set_ram_bank
    jsr apply_rep_penalty
    lda #<PRG_LOGITS
    sta ZP_XPTR
    lda #>PRG_LOGITS
    sta ZP_XPTR+1
    jsr argmax_512
    lda ZP_TOP_K
    cmp #2
    bcc @spec_chosen
    lda #19
    jsr mapper_set_prg_bank
    jsr sample_top4_temp

@spec_chosen:
    ; Save post-sample LFSR seed, then IMMEDIATELY restore pre-speculation seed!
    lda ZP_LFSR_LO
    sta TP_SPEC_NEXT_SEED_L
    lda ZP_LFSR_HI
    sta TP_SPEC_NEXT_SEED_H
    lda TP_SPEC_BASE_SEED_L
    sta ZP_LFSR_LO
    lda TP_SPEC_BASE_SEED_H
    sta ZP_LFSR_HI

    ; Re-check draft rev & cancel before saving hidden speculative fragment
    lda TP_LIVE_REV
    cmp TP_SPEC_REV
    bne @spec_aborted
    lda TP_CANCEL_FLAG
    bne @spec_aborted

    lda ZP_BEST_ID_L
    sta TP_SPEC_TOK_L
    lda ZP_BEST_ID_H
    sta TP_SPEC_TOK_H

    ; Decode into hidden TP_SPEC_FRAG (NEVER RAM_UI_RING, NEVER NT0!)
    lda #0
    jsr mapper_set_ram_bank
    lda TP_SPEC_TOK_L
    ldx TP_SPEC_TOK_H
    jsr tok_decode_to_buf

    ; Apply SentencePiece BOS leading-space strip if prev token == 1
    ldy #0
    lda ZP_TOK_PREV_H
    bne @cp_sfrag
    lda ZP_TOK_PREV_L
    cmp #1
    bne @cp_sfrag
    lda PRG_TOK_BUF
    cmp #' '
    bne @cp_sfrag
    iny
@cp_sfrag:
    ldx #0
@sf_lp:
    lda PRG_TOK_BUF,y
    beq @sf_end
    sta TP_SPEC_FRAG,x
    inx
    iny
    cpx #15
    bne @sf_lp
@sf_end:
    lda #0
    sta TP_SPEC_FRAG,x
    stx TP_SPEC_FRAG_LEN

    lda PAD_COUNT
    sta TP_SPEC_PLEN
    lda #<TABLE_MASTER_CRC16
    sta TP_SPEC_MODEL_LO
    lda #>TABLE_MASTER_CRC16
    sta TP_SPEC_MODEL_HI
    lda TP_SCENE_ID
    sta TP_SPEC_SCENE
    lda #1
    sta TP_SPEC_VALID
    lda #TP_ST_EDITING
    sta TP_STATE
@idle_ret:
    rts

@spec_aborted:
    inc TP_DISCARDED_PASSES
    lda TP_SPEC_BASE_SEED_L
    sta ZP_LFSR_LO
    lda TP_SPEC_BASE_SEED_H
    sta ZP_LFSR_HI
    lda #0
    sta TP_SPEC_VALID
    sta ZP_RT_CANCEL_REQ
    lda #TP_ST_EDITING
    sta TP_STATE
    rts

; -----------------------------------------------------------------------------
; tp_enqueue_byte:
; Push byte A into RAM_UI_RING ONLY IF not cancelled and epoch matches.
; -----------------------------------------------------------------------------
tp_enqueue_byte:
    pha
    lda ZP_RT_CANCEL_REQ
    bne @drop
    lda TP_ACTIVE_EPOCH
    cmp TP_REVEAL_EPOCH
    bne @drop
    ldx TP_REVEAL_HEAD
    pla
    sta RAM_UI_RING,x
    inx
    txa
    and #$3F
    cmp TP_REVEAL_TAIL
    beq @full
    sta TP_REVEAL_HEAD
@full:
    rts
@drop:
    pla
    rts

; -----------------------------------------------------------------------------
; tp_commit_submit:
; Called when player explicitly pressed START (TP_SUBMIT_REQ == 1).
; Runs remaining prefill (or hits hidden speculative token 0) and generates
; TP_MAX_GEN_CFG tokens with exact T1 KV + T2 token parity.
; -----------------------------------------------------------------------------
tp_commit_submit:
    lda #0
    sta TP_SUBMIT_REQ
    sta TP_SPEC_HIT
    sta TP_CANCEL_FLAG
    sta ZP_RT_CANCEL_REQ
    sta TP_REVEAL_TOTAL
    sta TP_REVEAL_COL
    sta TP_REVEAL_ROW
    sta TP_REVEAL_TIMER
    sta TP_REVEAL_HEAD
    sta TP_REVEAL_TAIL

    ; Latch current reveal epoch for atomic cancel/scene-switch isolation
    lda TP_REVEAL_EPOCH
    sta TP_ACTIVE_EPOCH
    sta TP_MAIN_RING_EPOCH

    ; Sync final draft and compute exact LCP
    jsr tp_snapshot_and_encode

    ; If cold mode (neither incremental nor warm prefix), force TP_CACHE_LEN = 0
    lda TP_MODE
    and #(TP_MODE_INCR_PREFILL | TP_MODE_WARM_PREFIX)
    bne @do_lcp
    jsr tp_invalidate_all
    jmp @init_turn
@do_lcp:
    jsr tp_compute_lcp
    lda TP_CACHE_LEN
    bne @init_turn
    jsr tp_try_warm_prefix

@init_turn:
    jsr crc16_init
    lda #0
    sta ZP_GEN_CNT
    sta ZP_RT_GEN_DONE
    sta ZP_SAT_LO
    sta ZP_SAT_HI
    sta ZP_OSAT_LO
    sta ZP_OSAT_HI
    sta TP_PREFILL_HITS
    lda #1
    sta ZP_RUNNING
    lda #TP_ST_GENERATING
    sta TP_STATE

    ; Check for exact speculative hit!
    lda TP_MODE
    and #TP_MODE_PAUSE_SPEC
    beq @miss_spec
    lda TP_SPEC_VALID
    beq @miss_spec
    lda TP_CACHE_LEN
    cmp PAD_COUNT
    bne @miss_spec
    lda TP_SPEC_PLEN
    cmp PAD_COUNT
    bne @miss_spec
    lda TP_SPEC_SCENE
    cmp TP_SCENE_ID
    bne @miss_spec
    lda TP_SPEC_MODEL_LO
    cmp #<TABLE_MASTER_CRC16
    bne @miss_spec
    lda TP_SPEC_MODEL_HI
    cmp #>TABLE_MASTER_CRC16
    bne @miss_spec
    lda TP_SPEC_BASE_SEED_L
    cmp ZP_LFSR_LO
    bne @miss_spec
    lda TP_SPEC_BASE_SEED_H
    cmp ZP_LFSR_HI
    beq @do_spec_hit
@miss_spec:
    jmp @no_spec_hit
@do_spec_hit:

    ; --- SPECULATIVE HIT! Commit hidden token 0 immediately! ---
    lda #1
    sta TP_SPEC_HIT
    lda PAD_COUNT
    sta TP_PREFILL_HITS
    lda #0
    sta TP_SPEC_VALID
    ; Advance PRNG seed to post-speculation state
    lda TP_SPEC_NEXT_SEED_L
    sta ZP_LFSR_LO
    lda TP_SPEC_NEXT_SEED_H
    sta ZP_LFSR_HI

    lda TP_SPEC_TOK_L
    sta ZP_BEST_ID_L
    lda TP_SPEC_TOK_H
    sta ZP_BEST_ID_H

    ; Check cancel before committing
    lda ZP_RT_CANCEL_REQ
    beq :+
    jmp @gen_cancelled
:
    lda TP_ACTIVE_EPOCH
    cmp TP_REVEAL_EPOCH
    beq :+
    jmp @gen_cancelled
:
    ; Update CRC-16, history, T2 diagnostic handshake, and position
    lda ZP_BEST_ID_L
    ldy ZP_BEST_ID_H
    jsr crc16_update_token

    lda #0
    jsr mapper_set_ram_bank
    lda ZP_BEST_ID_L
    sta PRG_HIST_L
    sta ZP_CUR_TOK_L
    sta ZP_TOK_PREV_L
    sta ZP_EMIT_TOK
    lda ZP_BEST_ID_H
    sta PRG_HIST_H
    sta ZP_CUR_TOK_H
    sta ZP_TOK_PREV_H
    sta ZP_EMIT_HI
    lda #1
    sta ZP_GEN_CNT
    sta ZP_RT_GEN_DONE
    lda PAD_COUNT
    sec
    sbc #1
    sta ZP_POS
    lda #$80
    sta ZP_DIAG_SIG
    inc ZP_POS

    ; Enqueue hidden TP_SPEC_FRAG into progressive reveal ring!
    ldy #0
@enq_spec:
    cpy TP_SPEC_FRAG_LEN
    beq @gen_loop
    lda TP_SPEC_FRAG,y
    jsr tp_enqueue_byte
    iny
    jmp @enq_spec

@no_spec_hit:
    jsr tp_invalidate_spec
    ; Clamp starting position to min(TP_CACHE_LEN, PAD_COUNT - 1) so final
    ; prompt token always runs with ZP_SKIP_LOGITS = 0 to produce logits!
    lda PAD_COUNT
    sec
    sbc #1
    cmp TP_CACHE_LEN
    bcs @use_cache
    sta ZP_POS
    jmp @rec_hits
@use_cache:
    lda TP_CACHE_LEN
    sta ZP_POS
@rec_hits:
    lda ZP_POS
    sta TP_PREFILL_HITS

    ; --- Main prefill + generation loop ---
@gen_loop:
    lda ZP_RT_CANCEL_REQ
    beq :+
    jmp @gen_cancelled
:
    lda TP_ACTIVE_EPOCH
    cmp TP_REVEAL_EPOCH
    beq :+
    jmp @gen_cancelled
:
    lda ZP_RT_GEN_DONE
    cmp TP_MAX_GEN_CFG
    bcc :+
    jmp @gen_done
:
    lda ZP_POS
    cmp #RT_MAX_CONTEXT
    bcc :+
    jmp @gen_done
:
    ; If ZP_POS < PAD_COUNT, feed prompt token from PAD_IDS
    lda #0
    jsr mapper_set_ram_bank
    lda ZP_POS
    cmp PAD_COUNT
    bcs @do_fwd
    asl a
    tax
    lda PAD_IDS,x
    sta ZP_CUR_TOK_L
    sta ZP_TOK_PREV_L
    lda PAD_IDS+1,x
    sta ZP_CUR_TOK_H
    sta ZP_TOK_PREV_H

@do_fwd:
    ; Skip logits while ZP_POS + 1 < PAD_COUNT
    lda ZP_POS
    clc
    adc #1
    cmp PAD_COUNT
    bcc @skip_l
    lda #0
    beq @set_sl
@skip_l:
    lda #1
@set_sl:
    sta ZP_SKIP_LOGITS

    jsr forward_pass
    bcc :+
    jmp @gen_cancelled
:
    ; Record prompt KV slot if ZP_POS < PAD_COUNT
    lda ZP_POS
    cmp PAD_COUNT
    bcs @sample_tok
    jsr tp_record_cache_slot

    ; Still prefilling (ZP_POS + 1 < PAD_COUNT)?
    lda ZP_POS
    clc
    adc #1
    cmp PAD_COUNT
    bcs @sample_tok
    inc ZP_POS
    jmp @gen_loop

@sample_tok:
    lda #0
    jsr mapper_set_ram_bank
    jsr apply_rep_penalty
    lda #<PRG_LOGITS
    sta ZP_XPTR
    lda #>PRG_LOGITS
    sta ZP_XPTR+1
    jsr argmax_512
    lda ZP_TOP_K
    cmp #2
    bcc @tok_ok
    lda #19
    jsr mapper_set_prg_bank
    jsr sample_top4_temp

@tok_ok:
    ; Final cancel + epoch check before committing token
    lda ZP_RT_CANCEL_REQ
    beq :+
    jmp @gen_cancelled
:
    lda TP_ACTIVE_EPOCH
    cmp TP_REVEAL_EPOCH
    beq :+
    jmp @gen_cancelled
:
    lda ZP_BEST_ID_L
    ldy ZP_BEST_ID_H
    jsr crc16_update_token

    lda #0
    jsr mapper_set_ram_bank
    ldx ZP_GEN_CNT
    cpx #RT_MAX_CONTEXT
    bcs :+
    lda ZP_BEST_ID_L
    sta PRG_HIST_L,x
    lda ZP_BEST_ID_H
    sta PRG_HIST_H,x
    inc ZP_GEN_CNT
:
    ; Decode emitted token into PRG_TOK_BUF and enqueue into RAM_UI_RING
    lda ZP_BEST_ID_L
    ldx ZP_BEST_ID_H
    jsr tok_decode_to_buf

    ; Skip BOS (1) and EOS (2) display, apply BOS space strip
    lda ZP_BEST_ID_H
    bne @dec_push
    lda ZP_BEST_ID_L
    cmp #1
    beq @after_push
    cmp #2
    beq @after_push
@dec_push:
    ldy #0
    lda ZP_TOK_PREV_H
    bne @push_lp
    lda ZP_TOK_PREV_L
    cmp #1
    bne @push_lp
    lda PRG_TOK_BUF
    cmp #' '
    bne @push_lp
    iny
@push_lp:
    lda PRG_TOK_BUF,y
    beq @after_push
    jsr tp_enqueue_byte
    iny
    jmp @push_lp

@after_push:
    lda ZP_BEST_ID_L
    sta ZP_TOK_PREV_L
    sta ZP_CUR_TOK_L
    sta ZP_EMIT_TOK
    lda ZP_BEST_ID_H
    sta ZP_TOK_PREV_H
    sta ZP_CUR_TOK_H
    sta ZP_EMIT_HI
    lda #$80
    sta ZP_DIAG_SIG

    inc ZP_POS
    inc ZP_RT_GEN_DONE
    jmp @gen_loop

@gen_done:
    lda #0
    sta ZP_RUNNING
    sta ZP_PHASE
    lda #TP_ST_DONE
    sta TP_STATE
    rts

@gen_cancelled:
    ; Measure exact cancel acknowledgement latency (frames since B/SELECT in NMI)
    sec
    lda ZP_FRAME_LO
    sbc TP_CANCEL_START_LO
    sta TP_CANCEL_LAT
    inc TP_DISCARDED_PASSES
    lda #0
    sta ZP_RUNNING
    sta ZP_PHASE
    sta ZP_RT_CANCEL_REQ
    sta TP_CANCEL_FLAG
    sta TP_REVEAL_HEAD
    sta TP_REVEAL_TAIL
    ; If scene changed during cancel, invalidate KV cache too!
    lda TP_SCENE_CHANGED
    beq :+
    lda #0
    sta TP_SCENE_CHANGED
    jsr tp_invalidate_all
:
    lda #TP_ST_CANCELLED
    sta TP_STATE
    lda #1
    sta TP_IN_EDITOR
    rts
