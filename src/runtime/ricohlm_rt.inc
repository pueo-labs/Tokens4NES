; =============================================================================
; ricohlm Reusable 6502 Transformer Runtime ABI (Version 1 - Issue #12)
; =============================================================================
; Clean separation between stock 6502 transformer inference and any consumer NES
; game (Midnight Signal, Village Notice Board, or third-party homebrew).
;
; ABI Contract (RICOHLM_ABI_VER = $01):
;   - Non-reentrant; one model instance, one in-flight job, bounded buffers.
;   - Ownership:
;       * Runtime owns ZP $00-$5F, $A0-$A9, RAM $0300-$07FF, PRG-RAM $6000-$6EFF
;         and KV banks 0..3 ($7000-$7FFF bank 0, $6000-$7FFF banks 1..3).
;       * Consumer game owns ZP $B0-$BF, PRG-RAM $6F80-$6FFF (128 B save slot),
;         PPU presentation, controller menu navigation, and all game state.
;       * NMI NEVER writes mapper registers; NMI may set ZP_RT_CANCEL_REQ = 1
;         to request safe cancellation at the next transformer layer boundary
;         (<= 1/5th token latency, zero stale output).
;
; Public States (ZP_RT_STATE):
;   RT_NOT_INIT = 0   RT_READY  = 1   RT_BUSY     = 2   RT_FRAG  = 3
;   RT_DONE     = 4   RT_CANCEL = 5   RT_CTX_FULL = 6   RT_ERROR = 7
;
; Public Entry Points:
;   rt_init           -> initializes mapper, matvec stub, runs ROM CRC self-test
;   rt_begin_job      -> validates prompt & budget, starts job, returns req_id in A
;   rt_step           -> advances 1 token step; returns state in A
;   rt_cancel         -> marks job cancelled & invalidates any pending fragment
;   rt_get_fragment   -> if state==RT_FRAG and req_id matches A, returns len in A
;                        (ASCII text at PRG_TOK_BUF); else returns 0
; =============================================================================

RICOHLM_ABI_VER = $01

RT_NOT_INIT = 0
RT_READY    = 1
RT_BUSY     = 2
RT_FRAG     = 3
RT_DONE     = 4
RT_CANCEL   = 5
RT_CTX_FULL = 6
RT_ERROR    = 7

RT_MAX_CONTEXT = 84

; -----------------------------------------------------------------------------
; rt_init: Initialize mapper, matvec RAM stub, and verify Bank 19/20 ROM CRCs.
; Output: ZP_RT_STATE = RT_READY (if self-test PASS) or RT_ERROR (if FAIL).
;         A = ZP_RT_STATE. Caller game can still run authored-only on RT_ERROR.
; -----------------------------------------------------------------------------
rt_init:
    lda #RT_NOT_INIT
    sta ZP_RT_STATE
    lda #0
    sta ZP_RT_REQ_ID
    sta ZP_RT_CANCEL_REQ
    sta ZP_RT_FRAG_LEN
    jsr mapper_init
.ifndef USE_MMC5
    jsr matvec_qsq_init_stub
.else
    jsr matvec_mmc5_init_stub
.endif
    jsr rom_selftest
    lda ZP_SELFTEST
    cmp #1
    bne @init_err
    lda #RT_READY
    sta ZP_RT_STATE
    rts
@init_err:
    lda #RT_ERROR
    sta ZP_RT_STATE
    rts

; -----------------------------------------------------------------------------
; rt_begin_job: Admit a bounded inference job (rejects invalid/overflow inputs!)
; Inputs:
;   ZP_RT_PROMPT_PTR (lo/hi) = pointer to prompt token IDs (16-bit LE array)
;   ZP_RT_PROMPT_LEN         = number of prompt tokens (must be >= 1)
;   ZP_RT_MAX_GEN            = max generated tokens (must be >= 1)
; Output:
;   Carry=0: admitted; A = new ZP_RT_REQ_ID; ZP_RT_STATE = RT_BUSY
;   Carry=1: refused (not init / self-test error / prompt_len==0 / len+gen > 84);
;            ZP_RT_STATE = RT_CTX_FULL or RT_ERROR; existing state untouched.
; -----------------------------------------------------------------------------
rt_begin_job:
    ; Require healthy ROM self-test
    lda ZP_SELFTEST
    cmp #1
    bne @refuse_err

    ; Validate prompt_len >= 1 and max_gen >= 1
    lda ZP_RT_PROMPT_LEN
    beq @refuse_err
    lda ZP_RT_MAX_GEN
    beq @refuse_err

    ; Validate prompt_len + max_gen <= RT_MAX_CONTEXT (84) with overflow check
    clc
    adc ZP_RT_PROMPT_LEN
    bcs @refuse_full
    cmp #(RT_MAX_CONTEXT + 1)
    bcs @refuse_full

    ; Admit job: bump request ID (skip 0 so 0 is always invalid)
    inc ZP_RT_REQ_ID
    bne :+
    inc ZP_RT_REQ_ID
:
    jsr crc16_init
    lda #0
    sta ZP_POS
    sta ZP_GEN_CNT
    sta ZP_RT_GEN_DONE
    sta ZP_RT_CANCEL_REQ
    sta ZP_RT_FRAG_LEN
    sta ZP_SAT_LO
    sta ZP_SAT_HI
    sta ZP_OSAT_LO
    sta ZP_OSAT_HI
    sta ZP_TOK_PREV_H
    lda #1
    sta ZP_TOK_PREV_L
    sta ZP_RUNNING
    lda #RT_BUSY
    sta ZP_RT_STATE
    lda ZP_RT_REQ_ID
    clc
    rts

@refuse_full:
    lda #RT_CTX_FULL
    sta ZP_RT_STATE
    sec
    rts
@refuse_err:
    lda #RT_ERROR
    sta ZP_RT_STATE
    sec
    rts

; -----------------------------------------------------------------------------
; rt_cancel: Cancel in-flight job cleanly and invalidate any pending fragment.
; -----------------------------------------------------------------------------
rt_cancel:
    lda #1
    sta ZP_RT_CANCEL_REQ
    lda #0
    sta ZP_RT_FRAG_LEN
    sta ZP_RUNNING
    sta ZP_PHASE
    lda #RT_CANCEL
    sta ZP_RT_STATE
    rts

; -----------------------------------------------------------------------------
; rt_step: Advance active job by one token position (prefill or generate).
; Safe cancel check runs at every transformer layer boundary inside forward_pass.
; Output: A = new ZP_RT_STATE (RT_BUSY during prefill, RT_FRAG when new token
;             ready at PRG_TOK_BUF, RT_DONE when max_gen reached, RT_CANCEL on
;             cancel, RT_CTX_FULL if pos >= 84).
; -----------------------------------------------------------------------------
rt_step:
    lda ZP_RT_CANCEL_REQ
    beq :+
    jmp @cancelled
:

    lda ZP_RT_STATE
    cmp #RT_BUSY
    beq @do_step
    cmp #RT_FRAG
    beq @do_step
    rts                             ; not active; return current state

@do_step:
    lda ZP_POS
    cmp #RT_MAX_CONTEXT
    bcc @pos_ok
    lda #0
    sta ZP_RUNNING
    lda #RT_CTX_FULL
    sta ZP_RT_STATE
    rts

@pos_ok:
    lda #0
    sta ZP_RT_FRAG_LEN
    lda #RT_BUSY
    sta ZP_RT_STATE

    ; Feed prompt token if ZP_POS < ZP_RT_PROMPT_LEN
    lda ZP_POS
    cmp ZP_RT_PROMPT_LEN
    bcs @run_fwd
    asl a
    tay
    lda (ZP_RT_PROMPT_PTR),y
    sta ZP_CUR_TOK_L
    iny
    lda (ZP_RT_PROMPT_PTR),y
    sta ZP_CUR_TOK_H
    lda ZP_CUR_TOK_L
    sta ZP_TOK_PREV_L
    lda ZP_CUR_TOK_H
    sta ZP_TOK_PREV_H

@run_fwd:
    ; Skip Final RMSNorm + 512x64 LM head while prefilling (ZP_POS + 1 < ZP_RT_PROMPT_LEN)
    lda ZP_POS
    clc
    adc #1
    cmp ZP_RT_PROMPT_LEN
    bcc @rt_set_skip
    lda #0
    beq @rt_store_skip
@rt_set_skip:
    lda #1
@rt_store_skip:
    sta ZP_SKIP_LOGITS

    jsr forward_pass
    bcc :+
    jmp @cancelled                  ; Carry=1 means cancelled at layer boundary!
:
    ; If still in prefill (ZP_POS + 1 < ZP_RT_PROMPT_LEN), advance pos & return RT_BUSY
    lda ZP_POS
    clc
    adc #1
    cmp ZP_RT_PROMPT_LEN
    bcs :+
    jmp @prefill_only
:

    ; Decode next token from PRG_LOGITS (Bank 0)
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
    bcc @tok_chosen
    lda #19
    jsr mapper_set_prg_bank
    jsr sample_top4_temp

@tok_chosen:
    ; Check cancel one final time BEFORE committing token (no stale post-cancel output!)
    lda ZP_RT_CANCEL_REQ
    bne @cancelled

    ; Update running CRC-16
    lda ZP_BEST_ID_L
    ldy ZP_BEST_ID_H
    jsr crc16_update_token

    ; Save in history & decode token into PRG_TOK_BUF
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
    lda ZP_BEST_ID_L
    ldx ZP_BEST_ID_H
    jsr tok_decode_to_buf

    ; Measure decoded fragment length (PRG_TOK_BUF NUL-terminated)
    ldy #0
@flen:
    lda PRG_TOK_BUF,y
    beq @got_flen
    iny
    cpy #16
    bne @flen
@got_flen:
    sty ZP_RT_FRAG_LEN

    ; Advance token cursor & emit T2 diagnostic handshake
    lda ZP_BEST_ID_L
    sta ZP_TOK_PREV_L
    sta ZP_CUR_TOK_L
    sta ZP_EMIT_TOK
    lda ZP_BEST_ID_H
    sta ZP_TOK_PREV_H
    sta ZP_CUR_TOK_H
    sta ZP_EMIT_HI
    lda #1
    sta ZP_SFX_REQ
    lda #$80
    sta ZP_DIAG_SIG

    inc ZP_POS
    inc ZP_RT_GEN_DONE
    lda ZP_RT_GEN_DONE
    cmp ZP_RT_MAX_GEN
    bcs @all_done

    lda #RT_FRAG
    sta ZP_RT_STATE
    rts

@all_done:
    lda #0
    sta ZP_RUNNING
    sta ZP_PHASE
    lda #RT_DONE
    sta ZP_RT_STATE
    rts

@prefill_only:
    inc ZP_POS
    lda #RT_BUSY
    sta ZP_RT_STATE
    rts

@cancelled:
    jsr rt_cancel
    lda #RT_CANCEL
    rts

; -----------------------------------------------------------------------------
; rt_get_fragment: Return checked fragment byte length ONLY if req_id matches A
; and runtime state is RT_FRAG or RT_DONE (and not cancelled).
; Input:  A = caller's expected request ID
; Output: A = byte length in PRG_TOK_BUF (0 if stale / cancelled / no fragment)
; -----------------------------------------------------------------------------
rt_get_fragment:
    cmp ZP_RT_REQ_ID
    bne @stale
    lda ZP_RT_CANCEL_REQ
    bne @stale
    lda ZP_RT_STATE
    cmp #RT_FRAG
    beq @ok
    cmp #RT_DONE
    beq @ok
@stale:
    lda #0
    rts
@ok:
    lda ZP_RT_FRAG_LEN
    rts

; -----------------------------------------------------------------------------
; rom_selftest: Cold-boot CRC-16/CCITT verification of Bank 19 (LUTs) & Bank 20
; (Tokenizer). Called by rt_init. Sets ZP_SELFTEST = 1 (PASS) or 2 (FAIL).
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

    lda #1
    sta ZP_SELFTEST
    rts
@fail:
    lda #2
    sta ZP_SELFTEST
    rts

crc16_bank_8000:
    jsr crc16_init
    lda #$00
    sta ZP_PLO
    lda #$80
    sta ZP_PLO+1
@pg:
    ldy #0
@bt:
    lda (ZP_PLO),y
    jsr crc16_update_byte
    iny
    bne @bt
    inc ZP_PLO+1
    lda ZP_PLO+1
    cmp #$C0
    bne @pg
    rts
