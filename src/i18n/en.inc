; =============================================================================
; Midnight Signal - English String Table (CRT Title-Safe: <= 28 chars/line)
; =============================================================================
; All lines padded to exact 28 bytes so ppu_write_str28 renders cleanly inside
; NTSC title-safe columns 2..29.
; Narrative: "Correction for the Record" (#20) - solvable 2x2 discrepancy.

ms_title_0:     .byte $01,$05,$05,$07,$09,$09,$05,$05," MIDNIGHT SIGNAL ",$05,$05,$02
ms_title_1:     .byte $0A,$0B,$0A,$08,$0A,$0B,$0A,$0B,$0A,$0B,$0C,$0D,$0D,$0D,$0C,$0A,$0B,$0A,$0B,$0A,$0B,$0A,$0B,$0A,$0B,$0A,$0B,$0A
ms_title_2:     .byte " ",$1E," TUNE IN  (PRESS A/START) "
ms_title_3:     .byte "CAPE ORION CLOSED 12 YRS AGO"
ms_title_4:     .byte "TONIGHT IT LOGGED A SIGNAL. "
ms_title_m_on:  .byte $0C," RADIO AI: ON  (STOCK 260K)"
ms_title_m_off: .byte $0C," RADIO AI: OFF (AUTH ONLY) "
ms_title_seed:  .byte "LOG CH:412KHZ  CODE: K-04   "
ms_title_end:   .byte $1F," LOGGED ENDINGS: 0/2 [MS02]"
ms_title_hint1: .byte "A/ST:PLAY   U/D:AI  L/R:CH  "
ms_title_hint2: .byte "B:NIGHT/AMBER   SEL:INSPECT "

ms_world_tbl:
    .byte "412KHZ  CODE: K-04"
    .byte "438KHZ  CODE: K-19"
    .byte "464KHZ  CODE: K-42"
    .byte "490KHZ  CODE: K-77"

ms_a1_hdr:      .byte "ACT 1: THE LAST FERRY       "
ms_a1_l1:       .byte "MIRA: THE FERRY HEARD THIS. "
ms_a1_l2:       .byte "TAP TAP TAP. NORTH IS CLEAR."
ms_a1_l3:       .byte "BUT A WRECK BLOCKS THE PASS!"
ms_a1_opt0:     .byte "  DATE THE VOICE ON THE AIR "
ms_a1_opt1:     .byte "  TRACE THE THREE TAPS      "
ms_a1_hint:     .byte "U/D:PICK A:OK B:BACK L/R:SFX"

ms_ls_hdr:      .byte "ACT 1: STATION 09 RECEIVER  "
ms_prior_voice: .byte "LAST CALL: A VOICE FROM 1984"
ms_prior_pulse: .byte "LAST CALL: THREE OLD PULSES "
ms_ls_auth0:    .byte "AUTH: VOICE STAMP SAYS 1984."
ms_ls_auth1:    .byte "LOG: 3 TAPS. OLD TEST CODE. "
ms_ls_div_live: .byte "--- RADIO STATIC (LIVE AI) -"
ms_ls_div_off:  .byte "--- RADIO STATIC (AI OFF) --"
ms_ls_wait:     .byte "TUNING...  B:STOP LISTENING "
ms_ls_done:     .byte "LOG READY.  A:CONTINUE      "
ms_ls_skip:     .byte "[STATIC SKIPPED. LOG KEPT.] "
ms_ls_offmsg:   .byte "MIRA: I KNOW THAT VOICE.    "

ms_a2_hdr:      .byte "ACT 2: FOG ON THE REEF      "
ms_a2_clue0:    .byte "1984. BEFORE THE WRECK.     "
ms_a2_clue1:    .byte "3 TAPS START A TAPE LOOP.   "
ms_a2_q:        .byte "FERRY: TURN BACK OR WAIT?   "
ms_a2_opt0:     .byte "  CORRECT THE CALL. TURN!   "
ms_a2_opt1:     .byte "  KEEP TAPE. SEND A GUIDE.  "
ms_witness:     .byte "MIRA: 3 TAPS CUED MY TAPE.  "
ms_a2_hint:     .byte "U/D:PICK A:ACT B:CHECK BOTH "

ms_e0_hdr:      .byte "END 1/2: CORRECTION FILED   "
ms_e0_l1:       .byte "YOU CUT IN ON THE OLD CALL. "
ms_e0_l2:       .byte "'NORTH PASS CLOSED. TURN!'  "
ms_e0_l3:       .byte "TWO LOW NOTES IN THE FOG.   "
ms_e0_l4:       .byte "MIRA: THAT MEANS THANK YOU. "

ms_e1_hdr:      .byte "END 2/2: RAW ENTRY KEPT     "
ms_e1_l1:       .byte "MIRA TAKES A SKIFF OUT.     "
ms_e1_l2:       .byte "HER LAMP LEADS THEM SOUTH.  "
ms_e1_l3:       .byte "AT DAWN SHE PLAYS THE TAPE. "
ms_e1_l4:       .byte "'MY FIRST DAY ON WATCH.'    "

ms_ev0_note:    .byte "EVIDENCE: 1984 VOICE STAMP. "
ms_ev1_note:    .byte "EVIDENCE: OLD MAINT CADENCE."

ms_end_hint:    .byte "A:TRY OTHER PATH  B:TITLE   "

; 10-row 2bpp Cape Orion Lighthouse Diorama for EN Title Screen (exact 28 B/row)
ms_diorama_r0:  .byte $20,$80,$20,$20,$20,$20,$20,$86,$87,$88,$20,$20,$81,$20,$20,$20,$20,$20,$80,$20,$20,$20,$20,$82,$83,$20,$81,$20
ms_diorama_r1:  .byte $20,$20,$20,$89,$20,$20,$20,$20,$20,$20,$20,$20,$20,$20,$20,$86,$87,$88,$20,$20,$20,$20,$20,$84,$85,$20,$20,$20
ms_diorama_r2:  .byte $20,$20,$8A,$8B,$8C,$99,$9A,$9C,$20,$20,$20,"MIDNIGHT SIGNAL",$20,$20
ms_diorama_r3:  .byte $20,$20,$8D,$8E,$8F,$9B,$9C,$20,$20,$20,$20,$05,$05,$05,$05,$05,$05,$05,$05,$05,$05,$05,$05,$05,$05,$05,$20,$20
ms_diorama_r4:  .byte $20,$20,$90,$91,$92,$20,$20,$20,$20,$20,$20,"CAPE ORION  1984",$20
ms_diorama_r5:  .byte $20,$20,$93,$94,$95,$20,$20,$20,$20,$20,$20,"STATION 09  DARK",$20
ms_diorama_r6:  .byte $20,$20,$96,$97,$98,$20,$20,$80,$20,$20,$20,$20,$20,$20,$20,$20,$20,$20,$20,$20,$81,$20,$20,$20,$20,$20,$20,$20
ms_diorama_r7:  .byte $9D,$9E,$9F,$9E,$9F,$9E,$A0,$A1,$A2,$A1,$A2,$A1,$A2,$A1,$A2,$A1,$A2,$A1,$A2,$A1,$A2,$A1,$A2,$A1,$A2,$A1,$A2,$A1
ms_diorama_r8:  .byte $9E,$9F,$9E,$9F,$9E,$9F,$9E,$A3,$A3,$A3,$A3,$A3,$A3,$A3,$A3,$A3,$A3,$A3,$A3,$A3,$A3,$A3,$A3,$A3,$A3,$A3,$A3,$A3
ms_diorama_r9:  .byte $C0,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C1,$C2
