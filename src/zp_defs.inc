; =============================================================================
; Tokens4NES Shared Zero-Page and RAM Layout
; =============================================================================
; Shared by both sim65 T0 kernel test harnesses and the SXROM / MMC5 NES ROMs.
; All addresses stay inside stock 2A03 internal RAM ($0000-$07FF).

; --- Zero Page ($00-$FF) ---
; Kernel pointers and scratch ($00-$3F)
ZP_PLO       = $00  ; 2B: quarter-square biased lo pointer
ZP_PHI       = $02  ; 2B: quarter-square biased hi pointer
ZP_MLO       = $04  ; 2B: quarter-square plain lo pointer
ZP_MHI       = $06  ; 2B: quarter-square plain hi pointer
ZP_WPTR      = $08  ; 2B: weight column / matrix pointer
ZP_XPTR      = $0A  ; 2B: input vector pointer
ZP_YPTR      = $0C  ; 2B: second input / output pointer
ZP_MPTR      = $0E  ; 2B: metadata / gain / table pointer

ZP_NOUT      = $10  ; 1B: output row count for current matvec chunk (<= 172)
ZP_NIN       = $11  ; 1B: input col count for current matvec pass (<= 172)
ZP_COL       = $12  ; 1B: current column index
ZP_NZCOLS    = $13  ; 1B: nonzero column count (for biased QSQ subtract)
ZP_XP        = $14  ; 1B: current x' = x + 128
ZP_T0        = $15  ; 1B: fast inner-loop temp
ZP_T1        = $16  ; 1B: temp
ZP_T2        = $17  ; 1B: temp
ZP_T3        = $18  ; 1B: temp

; 32-bit math registers ($1A-$29)
ZP_A0        = $1A  ; 4B: operand A / 32-bit accumulator
ZP_A1        = $1B
ZP_A2        = $1C
ZP_A3        = $1D
ZP_B0        = $1E  ; 4B: operand B / divisor
ZP_B1        = $1F
ZP_B2        = $20
ZP_B3        = $21  ; SXROM quarter-square multiply scratch (product low byte)
ZP_R0        = $22  ; 4B: result / quotient
ZP_R1        = $23
ZP_R2        = $24
ZP_R3        = $25
ZP_SIGN      = $26  ; 1B: sign flag
ZP_SHIFT     = $27  ; 1B: shift count
ZP_MX        = $28  ; 1B: activation block-float mantissa
ZP_EX        = $29  ; 1B: activation block-float exponent

; Additional kernel scratch ($2A-$3F)
ZP_SUMXP_LO  = $2A  ; 2B: sum_j(x'_j) for MMC5 offset-binary correction
ZP_SUMXP_HI  = $2B
ZP_OUTQ      = $2C  ; 1B: target Q-format fractional bits (11 or 9)
ZP_LEN       = $2D  ; 1B: vector length
ZP_CNT       = $2E  ; 1B: loop counter
ZP_CNT2      = $2F  ; 1B: secondary loop counter
ZP_IDX       = $30  ; 1B: misc index
ZP_BEST_LO   = $31  ; 2B: best value lo/hi
ZP_BEST_HI   = $32
ZP_BEST_ID_L = $33  ; 2B: best token ID lo/hi
ZP_BEST_ID_H = $34
ZP_CRC_LO    = $35  ; 2B: CRC-16/CCITT state
ZP_CRC_HI    = $36
ZP_LFSR_LO   = $37  ; 2B: 16-bit Galois LFSR PRNG state
ZP_LFSR_HI   = $38
ZP_SAT_LO    = $39  ; 2B: residual saturation counter
ZP_SAT_HI    = $3A
ZP_OSAT_LO   = $3B  ; 2B: other saturation counter
ZP_OSAT_HI   = $3C
ZP_BIAS1     = $3D  ; 1B: (nz_cols & 3) << 6
ZP_BIAS2     = $3E  ; 1B: nz_cols >> 2
ZP_TMP_BANK  = $3F  ; 1B: scratch bank index

; Forward-pass state ($40-$5F)
ZP_CUR_TOK_L = $40  ; 2B: current input token ID
ZP_CUR_TOK_H = $41
ZP_POS       = $42  ; 1B: current sequence position (0..83)
ZP_LAYER     = $43  ; 1B: active layer (0..4)
ZP_PHASE     = $44  ; 1B: active inference phase (for 60Hz progress bar)
ZP_HEAD      = $45  ; 1B: active attention head (0..7)
ZP_KV_BANK   = $46  ; 1B: active PRG-RAM bank (0..3)
ZP_PRG_BANK  = $47  ; 1B: active PRG-ROM bank (0..30)
ZP_TOP_K     = $48  ; 1B: sampling top-K (1=greedy, 4/8/16)
ZP_INV_TEMP  = $49  ; 1B: inverse temperature Q4 (16 = 1.0)
ZP_REP_PEN   = $4A  ; 1B: repetition penalty toggle (0/1)
ZP_RUNNING   = $4B  ; 1B: 0=idle/editor, 1=generating, 2=paused, 3=done
ZP_GEN_CNT   = $4C  ; 1B: total tokens generated in current story
ZP_MAX_GEN   = $4D  ; 1B: max sequence position (<= 84)
ZP_EMIT_TOK  = $4E  ; 1B: emulator T2 handshake (low byte; high bit in $4F bit 7)
ZP_DIAG_SIG  = $4F  ; 1B: emulator T1/T2 handshake trigger register
ZP_EMIT_HI   = $50  ; 1B: emitted token ID high byte (0 or 1)
ZP_SELFTEST  = $51  ; 1B: 0=pending, 1=PASS, 2=FAIL
ZP_MIN_EV    = $52  ; 1B: min value exponent across t=0..pos
ZP_KV_M      = $53  ; 1B: temp KV mantissa
ZP_KV_E      = $54  ; 1B: temp KV exponent
ZP_Q_M       = $55  ; 1B: query mantissa
ZP_Q_E       = $56  ; 1B: query exponent
ZP_DIAG_PTR  = $57  ; 2B: diagnostic pointer
ZP_TOK_PREV_L = $59 ; 2B: previous token ID (for SentencePiece leading-space rule)
ZP_TOK_PREV_H = $5A
ZP_CUR_K_L   = $5B  ; 1B: misc
ZP_CUR_K_H   = $5C  ; 1B: misc
ZP_NMI_GUARD = $5D  ; 1B: non-zero when main is updating shared UI ring
ZP_MAPPER_ID = $5E  ; 1B: 1=SXROM, 5=MMC5
ZP_AUDIO_EN  = $5F  ; 1B: 0=muted, 1=subtle 2A03 telemetry audio

; NMI / PPU / UI state ($80-$AF)
ZP_FRAME_LO  = $80  ; 3B: 24-bit 60Hz frame counter
ZP_FRAME_MID = $81
ZP_FRAME_HI  = $82
ZP_TOK_FRM_L = $83  ; 2B: frames elapsed for current token
ZP_TOK_FRM_H = $84
ZP_LAST_FRM_L = $85 ; 2B: frames taken by last completed token
ZP_LAST_FRM_H = $86
ZP_PAL_MODE  = $87  ; 1B: 0=Phosphor Green, 1=Warm Amber
ZP_VIEW_MODE = $88  ; 1B: 0=Story Terminal, 1=Model Inspector, 2=Prompt Studio
ZP_PAD_CUR   = $89  ; 1B: current controller 1 state
ZP_PAD_PREV  = $8A  ; 1B: previous frame controller 1 state
ZP_PAD_NEW   = $8B  ; 1B: newly pressed buttons this frame
ZP_UI_DIRTY  = $8C  ; 1B: bitmask of UI regions needing NMI redraw
ZP_CURSOR_X  = $8D  ; 1B: terminal cursor column (1..30)
ZP_CURSOR_Y  = $8E  ; 1B: terminal cursor row (4..23)
ZP_RING_HEAD = $8F  ; 1B: PPU char ring buffer write index (0..63)
ZP_RING_TAIL = $90  ; 1B: PPU char ring buffer read index (0..63)
ZP_PRESET_ID = $91  ; 1B: selected preset prompt (0..4)
ZP_KB_X      = $92  ; 1B: on-screen keyboard cursor X
ZP_KB_Y      = $93  ; 1B: on-screen keyboard cursor Y
ZP_PROMPT_LEN = $94 ; 1B: custom prompt byte length (0..48)
ZP_NMI_TMP0  = $95  ; 1B: NMI-only scratch (never touched by main)
ZP_NMI_TMP1  = $96  ; 1B: NMI-only scratch
ZP_NMI_PTR   = $97  ; 2B: NMI-only pointer
ZP_SFX_REQ   = $99  ; 1B: requested APU cue (0=none, 1=tok click, 2=layer tick, 3=done)
ZP_SCROLL_Y  = $9A  ; 1B: nametable scroll state
ZP_BLINK     = $9B  ; 1B: cursor blink counter

; Reusable 6502 Runtime ABI & Game State ($A0-$BF, strictly disjoint from kernels)
ZP_RT_STATE      = $A0 ; 1B: RT_NOT_INIT..RT_ERROR (0..7)
ZP_RT_REQ_ID     = $A1 ; 1B: monotonically increasing job request ID
ZP_RT_CANCEL_REQ = $A2 ; 1B: set to 1 by NMI/caller to abort at next layer boundary ($80/$81 while stock commits a token)
ZP_RT_PROMPT_LEN = $A3 ; 1B: active job prompt length (1..64)
ZP_RT_MAX_GEN    = $A4 ; 1B: active job max generated tokens (1..64)
ZP_RT_GEN_DONE   = $A5 ; 1B: generated tokens emitted in current job
ZP_RT_PROMPT_PTR = $A6 ; 2B: pointer to active job prompt token IDs (16-bit array)
ZP_RT_FRAG_LEN   = $A8 ; 1B: byte length of current fragment in PRG_TOK_BUF (0..15)
ZP_RT_MODEL_EN   = $A9 ; 1B: 1=Live stock model ON, 0=Authored-only control OFF
ZP_SKIP_LOGITS   = $AA ; 1B: 1=prefill-only (skip final RMSNorm & 512x64 LM head)
ZP_RT_ACT_PTR    = $AB ; 2B: active immutable prompt pointer owned by runtime (#22)
ZP_RT_ACT_PLEN   = $AD ; 1B: active immutable prompt length owned by runtime (#22)
ZP_RT_ACT_MGEN   = $AE ; 1B: active immutable max_gen owned by runtime (#22)
ZP_RT_LAST_ERR   = $AF ; 1B: last refusal code RT_ERR_* (#22)

; Zero page ranges claimed by the kernels, the stock UI and the runtime ABI.
; Every symbol above lies inside one of them (asserted at the end of this file
; and by a host unit test). A consumer may claim bytes outside them and should
; assert that it does, as Midnight Desk does with ZP_ASSERT_FREE.
ZP_KERNEL_END  = $60  ; kernels, model and tokenizer state: $00-$5F
ZP_UI_BASE     = $80  ; stock NMI, PPU and UI state: $80-$9B
ZP_UI_END      = $9C
ZP_RT_ABI_BASE = $A0  ; runtime ABI: $A0-$AF
ZP_RT_ABI_END  = $B0
ZP_GAME_END    = $C0  ; consumer game state: $B0-$BF

; Game state machine ($B0-$BF, owned by consumer game, never touched by runtime)
ZP_GAME_STATE    = $B0 ; 1B: 0=TITLE, 1=ACT1_CHOICE, 2=ACT1_LISTEN, 3=ACT2_CHOICE, 4=ENDING
ZP_GAME_CURSOR   = $B1 ; 1B: active menu choice (0 or 1)
ZP_GAME_TWIST    = $B2 ; 1B: Act 1 choice (0=Answer, 1=Trace)
ZP_GAME_ENDING   = $B3 ; 1B: Act 2 ending (0=File Correction, 1=Keep Raw Entry)
ZP_WORLD_SEED    = $B4 ; 1B: deterministic authored world seed (0..3, separate from LFSR!)
ZP_ENDINGS_MASK  = $B5 ; 1B: bitmask of reached endings persisted in SRAM
ZP_GAME_JOB_ID   = $B6 ; 1B: request ID owned by current scene (rejects stale output!)
ZP_GAME_REDRAW   = $B7 ; 1B: 1=redraw active game screen
ZP_GAME_CLUE     = $B8 ; 1B: discovered clue flags
ZP_GAME_CANCELLED = $B9 ; 1B: 1 if current burst was cancelled by player (explicit no-result)
ZP_SAVE_SLOT     = $BA ; 1B: active MS02 transactional save slot (0=A/$6F80, 1=B/$6FC0)
ZP_SAVE_GEN_LO   = $BB ; 1B: MS02 monotonic save generation low byte
ZP_SAVE_GEN_HI   = $BC ; 1B: MS02 monotonic save generation high byte
ZP_PAD_HEAD      = $BD ; 1B: lock-free pad queue head (written ONLY by NMI, #24)
ZP_PAD_TAIL      = $BE ; 1B: lock-free pad queue tail (written ONLY by Main, #24)
ZP_LAST_PHASE    = $BF ; 1B: last rendered progress bar phase (dirty tracking, #24)

; --- Page-Aligned Internal RAM Buffers ($0300-$07FF) ---
; Accumulators MUST be 256-byte page aligned for 4-cycle indexed access
RAM_ACC0     = $0300 ; 172 B: 24-bit accumulator byte 0 (and up to 256)
RAM_ACC1     = $0400 ; 172 B: 24-bit accumulator byte 1
RAM_ACC2     = $0500 ; 172 B: 24-bit accumulator byte 2
RAM_MMC5_SUB_STUB = $05B0 ; 80 B: RAM-resident MMC5 negative-column stub (above $05AC)

RAM_XQ       = $0600 ; 172 B: active int8 input activation vector
RAM_UI_RING  = $06B0 ; 64 B:  lock-free ASCII ring buffer (main -> NMI)
RAM_PAD_Q    = $06F0 ; 8 B:   lock-free SPSC pad edge queue (NMI -> main, #24)

RAM_RES_X    = $0700 ; 128 B: residual hidden state x[0..63] (64 x int16 Q4.11)
RAM_TOP4_ID  = $0780 ; 8 B:   top-4 candidate token IDs (4 x uint16) for Inspector
RAM_TOP4_VAL = $0788 ; 8 B:   top-4 candidate logits (4 x int16 Q6.9) for Inspector
RAM_MATVEC_STUB = $0790 ; 112 B: RAM-resident fast matvec inner loop (self-mod col addr)

; --- Zero page range guards ---
.assert ZP_AUDIO_EN < ZP_KERNEL_END, error, "kernel zero page grew past ZP_KERNEL_END"
.assert ZP_FRAME_LO >= ZP_UI_BASE && ZP_BLINK < ZP_UI_END, error, "stock UI zero page left ZP_UI_BASE..ZP_UI_END"
.assert ZP_RT_STATE >= ZP_RT_ABI_BASE && ZP_RT_LAST_ERR < ZP_RT_ABI_END, error, "runtime ABI left ZP_RT_ABI_BASE..ZP_RT_ABI_END"

; Fail the build unless addr..addr+len-1 lies in zero page that no kernel,
; stock UI or runtime ABI symbol claims, and outside the consumer block $B0-$BF:
; $60-$7F, $9C-$9F or $C0-$FF.
.if .not .definedmacro(ZP_ASSERT_FREE)
.macro ZP_ASSERT_FREE addr, len, name
    .assert ((addr) >= ZP_KERNEL_END && (addr) + (len) <= ZP_UI_BASE) || ((addr) >= ZP_UI_END && (addr) + (len) <= ZP_RT_ABI_BASE) || ((addr) >= ZP_GAME_END && (addr) + (len) <= $100), error, .concat(name, " overlaps zero page the runtime claims")
.endmacro
.endif
