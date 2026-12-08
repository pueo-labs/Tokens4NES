; =============================================================================
; Midnight Signal - English String Table (CRT Title-Safe: <= 28 chars/line)
; =============================================================================
; All lines padded to exact 28 bytes so ppu_write_str28 renders cleanly inside
; NTSC title-safe columns 2..29.

ms_title_0:     .byte "   M I D N I G H T          "
ms_title_1:     .byte "   S I G N A L   [STN 09]   "
ms_title_2:     .byte "HOST: MIRA-7 (NIGHT WATCH)  "
ms_title_3:     .byte "CAPE ORION TOWER IS DARK.   "
ms_title_4:     .byte "TONIGHT A CARRIER WOKE UP.  "
ms_title_m_on:  .byte "MODEL: LIVE (STOCK 260K)    "
ms_title_m_off: .byte "MODEL: OFF  (AUTH ONLY)     "
ms_title_seed:  .byte "WORLD: 412KHZ  CODE: K-04   "
ms_title_end:   .byte "ENDINGS LOGGED: 0 / 2       "
ms_title_hint1: .byte "A/ST:TUNE IN   U/D:MODEL    "
ms_title_hint2: .byte "L/R:SEED  B:PAL  SEL:INSP   "

ms_world_tbl:
    .byte "412KHZ  CODE: K-04"
    .byte "438KHZ  CODE: K-19"
    .byte "464KHZ  CODE: K-42"
    .byte "490KHZ  CODE: K-77"

ms_a1_hdr:      .byte "ACT 1: LOST SIGNAL          "
ms_a1_l1:       .byte "MIRA-7: FAINT CARRIER ON    "
ms_a1_l2:       .byte "CAPE ORION - DARK 12 YRS.   "
ms_a1_l3:       .byte "WHAT DO YOU DO FIRST?       "
ms_a1_opt0:     .byte "  ANSWER THE SIGNAL         "
ms_a1_opt1:     .byte "  TRACE THE BEARING         "
ms_a1_hint:     .byte "U/D:PICK  A:CONFIRM  B:BACK "

ms_ls_hdr:      .byte "ACT 1: STATION 09 RECEIVER  "
ms_ls_auth0:    .byte "AUTH: OPENED VOICE CHANNEL. "
ms_ls_auth1:    .byte "AUTH: LOCKED TOWER BEARING. "
ms_ls_div_live: .byte "--- [LIVE 6502 MODEL] ------"
ms_ls_div_off:  .byte "--- [AUTHORED ONLY] --------"
ms_ls_wait:     .byte "LISTENING...  B:SKIP/CANCEL "
ms_ls_done:     .byte "TRANSMISSION END. A:NEXT    "
ms_ls_skip:     .byte "[SIGNAL LOST - SKIPPED]     "
ms_ls_offmsg:   .byte "STATIC ONLY. MODEL IS OFF.  "

ms_a2_hdr:      .byte "ACT 2: THE TOWER DECISION   "
ms_a2_clue0:    .byte "CLUE: VOICE ECHOES HARBOR.  "
ms_a2_clue1:    .byte "CLUE: BEARING POINTS NORTH. "
ms_a2_q:        .byte "SHIPS ARE ENTERING THE FOG. "
ms_a2_opt0:     .byte "  BROADCAST HARBOR ALERT    "
ms_a2_opt1:     .byte "  SEAL THE DARK CARRIER     "
ms_a2_hint:     .byte "U/D:PICK  A:DECIDE  SEL:INSP"

ms_e0_hdr:      .byte "ENDING 1/2: HARBOR ANSWERED "
ms_e0_l1:       .byte "YOU RELAYED THE BEACON OUT. "
ms_e0_l2:       .byte "THREE TRAWLERS TURNED SAFE  "
ms_e0_l3:       .byte "BEFORE THE CAPE REEF LINE.  "
ms_e0_l4:       .byte "MIRA-7 LOGGED THE SIGNAL.   "

ms_e1_hdr:      .byte "ENDING 2/2: DARK TOWER KEPT "
ms_e1_l1:       .byte "YOU PULLED THE RELAY BREAKER"
ms_e1_l2:       .byte "AND ARCHIVED THE RAW TAPE.  "
ms_e1_l3:       .byte "THE CAPE STAYED SILENT,     "
ms_e1_l4:       .byte "WAITING FOR ANOTHER NIGHT.  "

ms_end_hint:    .byte "A:PLAY AGAIN  B:SAVE+TITLE  "
