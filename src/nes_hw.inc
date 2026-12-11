; =============================================================================
; Tokens4NES NES Hardware Registers & 32 KiB PRG-RAM Layout Definitions
; =============================================================================

; --- PPU Registers ($2000-$2007) ---
PPUCTRL   = $2000
PPUMASK   = $2001
PPUSTATUS = $2002
OAMADDR   = $2003
OAMDATA   = $2004
PPUSCROLL = $2005
PPUADDR   = $2006
PPUDATA   = $2007
OAMDMA    = $4014

; --- APU & Controller Registers ($4000-$4017) ---
APU_SQ1_VOL = $4000
APU_SQ1_SWP = $4001
APU_SQ1_LO  = $4002
APU_SQ1_HI  = $4003
APU_NOI_VOL = $400C
APU_NOI_LO  = $400E
APU_NOI_HI  = $400F
APU_STATUS  = $4015
JOY1        = $4016
APU_FRAME   = $4017

; Controller bitmasks (standard NES pad read order: A B Sel Start Up Down Left Right)
BTN_A      = $80
BTN_B      = $40
BTN_SELECT = $20
BTN_START  = $10
BTN_UP     = $08
BTN_DOWN   = $04
BTN_LEFT   = $02
BTN_RIGHT  = $01

; --- PRG-RAM Bank 0 Work Area ($6000-$6FFF, 4 KiB) ---
PRG_XB        = $6000 ; 128 B: RMSNorm scratch y_q11[0..63]
PRG_Q         = $6080 ; 128 B: Q[0..63] (Q6.9 int16)
PRG_K         = $6100 ; 64 B:  K[0..31] (Q6.9 int16)
PRG_V         = $6140 ; 64 B:  V[0..31] (Q4.11 int16)
PRG_ATT_SC    = $6180 ; 168 B: attention scores Q6[0..83] (84 x int16)
PRG_ATT_P     = $6228 ; 84 B:  attention probs u8[0..83]
PRG_ATT_OUT   = $6280 ; 128 B: attention output[0..63] (Q4.11 int16)
PRG_QQ        = $6300 ; 64 B:  quantized Q int8[0..63]
PRG_GAIN      = $6340 ; 128 B: active RMSNorm gain copy (64 x int16)
PRG_HB        = $63C0 ; 344 B: FFN w1*x / gated[0..171] (Q4.11 int16) -> ends $6518
PRG_HB2       = $6520 ; 344 B: FFN w3*x[0..171] (Q4.11 int16) -> ends $6678
PRG_WO_OUT    = $6680 ; 128 B: wo/w2 output[0..63] (Q4.11 int16) -> ends $6700
PRG_HIST_L    = $6700 ; 96 B:  generated token ID low bytes (for rep penalty & replay)
PRG_HIST_H    = $6760 ; 96 B:  generated token ID high bytes
PRG_PROMPT    = $67C0 ; 64 B:  custom prompt ASCII text buffer
PRG_LOGITS    = $6800 ; 1024 B: 512 x int16 Q6.9 classifier logits ($6800-$6BFF)
PRG_TOK_BUF   = $6C00 ; 128 B:  decoded token text / BPE encode work buffer
PRG_META_SM   = $6C80 ; 172 B:  local copy of scales_m (when rescaling across banks)
PRG_META_SE   = $6D30 ; 172 B:  local copy of scales_e
PRG_META_RS   = $6DE0 ; 128 B:  spare / row sum scratch ($6DE0-$6E5F)
PRG_KV_TMP_K  = $6E60 ; 34 B:   temp quantized K (32 B) + mk + ek
PRG_KV_TMP_V  = $6E84 ; 34 B:   temp quantized V (32 B) + mv + ev
PRG_DIAG_DUMP = $6F00 ; 128 B:  T1 layer residual activation dump (64 x int16 Q4.11)
PRG_SAVE_HDR  = $6F80 ; 128 B:  battery-backed persistent settings + receipt CRC

; --- PRG-RAM KV Cache Layout (84 positions x 340 B/pos = 28,560 B) ---
; Position 0..11  -> PRG-RAM Bank 0 at $7000 + pos * 340
; Position 12..35 -> PRG-RAM Bank 1 at $6000 + (pos - 12) * 340
; Position 36..59 -> PRG-RAM Bank 2 at $6000 + (pos - 36) * 340
; Position 60..83 -> PRG-RAM Bank 3 at $6000 + (pos - 60) * 340
; Within each 340-byte position slot:
;   Layer l (0..4) is at offset l * 68:
;     +0..31 : k_q[0..31] (int8)
;     +32    : k_m (uint8)
;     +33    : k_e (uint8)
;     +34..65: v_q[0..31] (int8)
;     +66    : v_m (uint8)
;     +67    : v_e (uint8)

; Inference phases (for 60 Hz NMI live progress bar, 0..22)
PHASE_IDLE    = 0
PHASE_EMB     = 1
; Layer l uses phases (2 + l*4) .. (5 + l*4): ATT_NORM, ATT_QKV, FFN_GATE, FFN_DOWN
PHASE_FINAL   = 22
PHASE_LOGITS  = 23
PHASE_SAMPLE  = 24
