; =============================================================================
; Midnight Signal - Japanese Kana-First UI & Authored Script (Issue #8)
; =============================================================================
; Every line is verified to be EXACTLY 28 tiles (CRT title-safe cols 2..29)
; via ca65 .assert checks below! Stock stories260K live bursts are honestly
; labeled [EN 6502 MODEL].

KA_A   = $80
KA_I   = $81
KA_U   = $82
KA_E   = $83
KA_O   = $84
KA_KA  = $85
KA_KI  = $86
KA_KU  = $87
KA_KE  = $88
KA_KO  = $89
KA_SA  = $8A
KA_SI  = $8B
KA_SU  = $8C
KA_SE  = $8D
KA_SO  = $8E
KA_TA  = $8F
KA_TI  = $90
KA_TU  = $91
KA_TE  = $92
KA_TO  = $93
KA_NA  = $94
KA_NI  = $95
KA_NU  = $96
KA_NE  = $97
KA_NO  = $98
KA_HA  = $99
KA_HI  = $9A
KA_FU  = $9B
KA_HE  = $9C
KA_HO  = $9D
KA_MA  = $9E
KA_MI  = $9F
KA_MU  = $A0
KA_ME  = $A1
KA_MO  = $A2
KA_YA  = $A3
KA_YU  = $A4
KA_YO  = $A5
KA_RA  = $A6
KA_RI  = $A7
KA_RU  = $A8
KA_RE  = $A9
KA_RO  = $AA
KA_WA  = $AB
KA_WO  = $AC
KA_N   = $AD
KA_BAR = $AE ; ー
KA_DAK = $AF ; ゛
KA_HAN = $B0 ; ゜
KA_DOT = $B1 ; ・
KA_LBR = $B2 ; 「
KA_RBR = $B3 ; 」
KA_MAR = $B4 ; 。
KA_STU = $B5 ; ッ

.ifndef ::PAD28_DEFINED
::PAD28_DEFINED = 1
.macro PAD28 start_lbl
    .assert (* - start_lbl) <= 28, error, "String exceeds 28 tiles"
    .res 28 - (* - start_lbl), $20
.endmacro
.endif

ms_title_0:
    .byte "   ", KA_MI, KA_STU, KA_TO, KA_DAK, KA_NA, KA_I, KA_TO, " "
    .byte KA_SI, KA_KU, KA_DAK, KA_NA, KA_RU
    PAD28 ms_title_0
ms_title_1:
    .byte "   ", KA_SU, KA_TE, KA_BAR, KA_SI, KA_YO, KA_N, " 09 [JA UI]"
    PAD28 ms_title_1
ms_title_2:
    .byte KA_HO, KA_SU, KA_TO, ": ", KA_MI, KA_RA, KA_BAR, "7 (", KA_YA, KA_KA, KA_N, ")"
    PAD28 ms_title_2
ms_title_3:
    .byte KA_O, KA_RI, KA_O, KA_N, " ", KA_TO, KA_U, KA_TA, KA_DAK, KA_I, " ", KA_HA, " ", KA_KU, KA_RA, KA_YA, KA_MI
    PAD28 ms_title_3
ms_title_4:
    .byte KA_KO, KA_N, KA_YA, " ", KA_NA, KA_SO, KA_DAK, " ", KA_NO, " ", KA_SI, KA_N, KA_KO, KA_DAK, KA_U
    PAD28 ms_title_4
ms_title_m_on:
    .byte KA_MO, KA_TE, KA_DAK, KA_RU, ": ON  (EN 260K)"
    PAD28 ms_title_m_on
ms_title_m_off:
    .byte KA_MO, KA_TE, KA_DAK, KA_RU, ": OFF (", KA_SI, KA_NA, KA_RI, KA_O, ")"
    PAD28 ms_title_m_off
ms_title_seed:
    .byte "WORLD: 412KHZ  CODE: K-04"
    PAD28 ms_title_seed
ms_title_end:
    .byte KA_E, KA_N, KA_TE, KA_DAK, KA_I, KA_N, KA_KU, KA_DAK, ":         0/2"  ; count digit at index 18
    PAD28 ms_title_end
ms_title_hint1:
    .byte "A:START  U/D:MODEL L/R:SEED"
    PAD28 ms_title_hint1
ms_title_hint2:
    .byte "B:PAL    SEL:INSP  [JA+EN]"
    PAD28 ms_title_hint2

ms_world_tbl:
    .byte "412KHZ  CODE: K-04"
    .byte "438KHZ  CODE: K-19"
    .byte "464KHZ  CODE: K-42"
    .byte "490KHZ  CODE: K-77"

ms_a1_hdr:
    .byte "ACT 1: ", KA_RO, KA_SU, KA_TO, " ", KA_SI, KA_KU, KA_DAK, KA_NA, KA_RU
    PAD28 ms_a1_hdr
ms_a1_l1:
    .byte KA_MI, KA_RA, KA_BAR, "7: ", KA_KA, KA_SU, KA_KA, KA_NA, " ", KA_SI, KA_N, KA_KO, KA_DAK, KA_U
    PAD28 ms_a1_l1
ms_a1_l2:
    .byte "12", KA_NE, KA_N, " ", KA_MA, KA_E, " ", KA_NI, " ", KA_KI, KA_E, KA_TA, " ", KA_TO, KA_U, KA_TA, KA_DAK, KA_I
    PAD28 ms_a1_l2
ms_a1_l3:
    .byte KA_TO, KA_DAK, KA_U, " ", KA_SU, KA_RU, "?"
    PAD28 ms_a1_l3
ms_a1_opt0:
    .byte "  ", KA_SI, KA_N, KA_KO, KA_DAK, KA_U, " ", KA_NI, " ", KA_O, KA_U, KA_TO, KA_U
    PAD28 ms_a1_opt0
ms_a1_opt1:
    .byte "  ", KA_HO, KA_U, KA_I, " ", KA_WO, " ", KA_SO, KA_KU, KA_TE, KA_I
    PAD28 ms_a1_opt1
ms_a1_hint:
    .byte "U/D:PICK A:OK B:BACK L/R:SFX"
    PAD28 ms_a1_hint

ms_ls_hdr:
    .byte "ACT 1: ", KA_SI, KA_YU, KA_SI, KA_N, " [STN 09]"
    PAD28 ms_ls_hdr
ms_prior_voice:
    .byte KA_MA,KA_E," 1984 ",KA_NO," ",KA_KO,KA_E
    PAD28 ms_prior_voice
ms_prior_pulse:
    .byte KA_MA,KA_E," 3 ",KA_KA,KA_I," ",KA_NO," ",KA_SI,KA_N,KA_KO,KA_DAK,KA_U
    PAD28 ms_prior_pulse
ms_ls_auth0:
    .byte "LOG: ", KA_O, KA_U, KA_TO, KA_U, " ", KA_KA, KA_I, KA_SI, KA_MAR
    PAD28 ms_ls_auth0
ms_ls_auth1:
    .byte "LOG: ", KA_HO, KA_U, KA_I, " ", KA_SO, KA_KU, KA_TE, KA_I, KA_MAR
    PAD28 ms_ls_auth1
ms_ls_div_live:
    .byte "--- [EN 6502 MODEL] --------"
    PAD28 ms_ls_div_live
ms_ls_div_off:
    .byte "--- [AUTHORED ONLY] --------"
    PAD28 ms_ls_div_off
ms_ls_wait:
    .byte KA_SI, KA_YU, KA_SI, KA_N, "...     B:SKIP/CANCEL"
    PAD28 ms_ls_wait
ms_ls_done:
    .byte KA_KA, KA_N, KA_RI, KA_YO, KA_U, KA_MAR, "  A:NEXT"
    PAD28 ms_ls_done
ms_ls_skip:
    .byte "[SKIP: ", KA_SI, KA_N, KA_KO, KA_DAK, KA_U, " ", KA_RO, KA_SU, KA_TO, "]"
    PAD28 ms_ls_skip
ms_ls_offmsg:
    .byte "MODEL OFF - ", KA_SI, KA_NA, KA_RI, KA_O, " ", KA_NO, KA_MI, KA_MAR
    PAD28 ms_ls_offmsg

ms_a2_hdr:
    .byte "ACT 2: ", KA_SA, KA_I, KA_SI, KA_YU, KA_U, " ", KA_HA, KA_N, KA_TA, KA_DAK, KA_N
    PAD28 ms_a2_hdr
ms_a2_clue0:
    .byte "CLUE: ", KA_MI, KA_NA, KA_TO, " ", KA_NO, " ", KA_KO, KA_E, KA_MAR
    PAD28 ms_a2_clue0
ms_a2_clue1:
    .byte "CLUE: ", KA_KI, KA_TA, " ", KA_NO, " ", KA_HO, KA_U, KA_I, KA_MAR
    PAD28 ms_a2_clue1
ms_a2_q:
    .byte KA_KI, KA_RI, " ", KA_NO, " ", KA_NA, KA_KA, " ", KA_FU, KA_NE, " ", KA_KA, KA_DAK, " ", KA_KU, KA_RU, KA_MAR
    PAD28 ms_a2_q
ms_a2_opt0:
    .byte "  ", KA_MI, KA_NA, KA_TO, " ", KA_HE, " ", KA_KE, KA_I, KA_HO, KA_U
    PAD28 ms_a2_opt0
ms_a2_opt1:
    .byte "  ", KA_SI, KA_N, KA_KO, KA_DAK, KA_U, " ", KA_WO, " ", KA_TO, KA_SI, KA_DAK, KA_RU
    PAD28 ms_a2_opt1
ms_witness:
    .byte KA_MI,KA_RA,": ",KA_KI,KA_TA," ",KA_NO," ",KA_KO,KA_E," ",KA_HA," ",KA_WA,KA_TA,KA_SI,KA_MAR
    PAD28 ms_witness
ms_a2_hint:
    .byte "U/D:PICK  A:OK     SEL:INSP"
    PAD28 ms_a2_hint

ms_e0_hdr:
    .byte "END 1/2: ", KA_MI, KA_NA, KA_TO, " ", KA_NO, " ", KA_O, KA_U, KA_TO, KA_U
    PAD28 ms_e0_hdr
ms_e0_l1:
    .byte KA_KE, KA_I, KA_HO, KA_U, " ", KA_WO, " ", KA_SO, KA_U, KA_SI, KA_N, KA_MAR
    PAD28 ms_e0_l1
ms_e0_l2:
    .byte "3", KA_SO, KA_KU, " ", KA_NO, " ", KA_FU, KA_NE, " ", KA_KA, KA_DAK, " ", KA_KA, KA_I, KA_HI, KA_MAR
    PAD28 ms_e0_l2
ms_e0_l3:
    .byte KA_MI, KA_RA, KA_BAR, "7 ", KA_HA, " ", KA_KI, KA_RO, KA_KU, " ", KA_SI, KA_TA, KA_MAR
    PAD28 ms_e0_l3
ms_e0_l4:
    .byte "STATION 09 LOG SAVED."
    PAD28 ms_e0_l4

ms_e1_hdr:
    .byte "END 2/2: ", KA_SI, KA_SU, KA_DAK, KA_KA, " ", KA_NA, " ", KA_TO, KA_U
    PAD28 ms_e1_hdr
ms_e1_l1:
    .byte KA_TE, KA_DAK, KA_N, KA_KE, KA_DAK, KA_N, " ", KA_WO, " ", KA_KI, KA_STU, KA_TA, KA_MAR
    PAD28 ms_e1_l1
ms_e1_l2:
    .byte KA_TE, KA_BAR, KA_FU, KA_HAN, " ", KA_WO, " ", KA_HO, KA_SO, KA_DAK, KA_N, KA_MAR
    PAD28 ms_e1_l2
ms_e1_l3:
    .byte KA_TO, KA_U, KA_TA, KA_DAK, KA_I, " ", KA_HA, " ", KA_SI, KA_SU, KA_DAK, KA_KA, KA_MAR
    PAD28 ms_e1_l3
ms_e1_l4:
    .byte "STATION 09 LOG SAVED."
    PAD28 ms_e1_l4

ms_ev0_note:
    .byte "EVIDENCE: 1984 VOICE STAMP"
    PAD28 ms_ev0_note
ms_ev1_note:
    .byte "EVIDENCE: OLD MAINT CH."
    PAD28 ms_ev1_note

ms_end_hint:
    .byte "A:AGAIN   B:SAVE+TITLE"
    PAD28 ms_end_hint
