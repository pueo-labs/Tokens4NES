; =============================================================================
; The Bell Below - Pure 6502 Text-Input Mystery RPG (#140)
; =============================================================================
; Four rooms: 0=SQUARE, 1=HALL (Maren), 2=BELFRY (Rope/Seal), 3=STOVE (Orin).
; Controls:
;   Focus 0 (Shortcut & Room Bar):
;     LEFT/RIGHT: move between shortcut buttons (LOOK ASK SHOW BAG LOG)
;     UP/DOWN   : walk between the 4 town rooms (SQUARE/HALL/BELFRY/STOVE)
;     A         : insert shortcut word into editable command line
;     SELECT    : switch focus to on-screen keyboard
;     START     : submit current command line
;     B         : erase last character
;   Focus 1 (On-Screen Keyboard, 30 keys: A-Z + _ + <):
;     D-pad     : move cursor on 10x3 keyboard
;     A         : type character (or backspace on '<')
;     B         : erase last character
;     SELECT    : return focus to shortcut/room bar
;     START     : submit current command line
; =============================================================================

.include "src/native_screen.inc"

bb_room    = $10        ; 0=SQUARE, 1=HALL, 2=BELFRY, 3=STOVE
bb_clues   = $11        ; bit0=REGISTER, bit1=SEAL, bit2=MAREN, bit3=ORIN
bb_ending  = $12        ; 0=OPEN, 1=MAREN, 2=ORIN, 3=STRANGER
bb_focus   = $13        ; 0=SHORTCUTS, 1=KEYBOARD
bb_sc_cur  = $14        ; shortcut cursor 0..4
bb_kb_cur  = $15        ; keyboard cursor 0..27
bb_len     = $16        ; command line length 0..24
bb_msg_id  = $17        ; current response message ID
bb_dirty   = $18        ; 1 = redraw screen
bb_bell_t  = $19        ; 2A03 bell decay timer
bb_bell_p  = $1A        ; 2A03 bell timer low byte
bb_tmp0    = $1B
bb_tmp1    = $1C
bb_tmp2    = $1D
bb_match_p  = $1E       ; 2B pointer for substring scan
bb_q_cls    = $20       ; predicted class 0..2 from q_intent.inc
bb_q_ok     = $21       ; $01 CRC ok, $EE tampered
bb_model_on = $33       ; 1=learned int8 question model ON, 0=authored only
bb_sram_sum = $34
bb_sram_xor = $35

bb_cmd     = $0300      ; 26-byte editable command buffer (NUL-terminated)
BB_SRAM    = $6000      ; "BB01" + room, clues, ending, model_on + sum, xor (10B)

game_boot:
    ; Original mountain-dusk palette (slate, parchment, amber bell, pine).
    at $3F00
    ldx #0
@pal:
    lda bb_colors,x
    sta DATA
    inx
    cpx #32
    bne @pal

    ; Enable 2A03 Pulse 1 + Triangle (zero $4011 PCM).
    lda #$05
    sta $4015

    lda #0
    sta bb_room
    sta bb_clues
    sta bb_ending
    sta bb_focus
    sta bb_sc_cur
    sta bb_kb_cur
    sta bb_len
    sta bb_msg_id
    sta bb_bell_t
    lda #1
    sta bb_model_on
    sta bb_dirty
    jsr bb_sram_load
    jsr bb_room_enter_msg

    ; Ring opening dusk bell motif.
    lda #253                    ; A440 on 2A03
    jsr bb_ring_bell

@loop:
    jsr vblank
    jsr bb_audio_tick
    jsr read_pad
    lda bb_dirty
    beq @in
    lda #0
    sta bb_dirty
    jsr bb_draw_screen
@in:
    lda edge
    beq @render
    jsr bb_handle_pad
@render:
    jsr finish_frame
    jmp @loop

; =============================================================================
; Input handling (shared submitted command path for shortcuts + keyboard)
; =============================================================================
bb_handle_pad:
    ; SELECT ($20): toggle focus between Shortcut/Room bar (0) and Keyboard (1).
    lda edge
    and #$20
    beq @chk_start
    lda bb_focus
    eor #1
    sta bb_focus
    lda #1
    sta bb_dirty
    jsr bb_sfx_click
    rts

@chk_start:
    ; START ($10): submit current command line!
    lda edge
    and #$10
    beq @chk_b
    jsr bb_submit_cmd
    lda #1
    sta bb_dirty
    rts

@chk_b:
    ; B ($40): backspace one character.
    lda edge
    and #$40
    beq @by_focus
    lda bb_len
    beq @b_ret
    dec bb_len
    lda #1
    sta bb_dirty
    jsr bb_sfx_click
@b_ret:
    rts

@by_focus:
    lda bb_focus
    beq :+
    jmp @kb_in
:

    ; --- Focus 0: Shortcut & Room Bar ---
    lda edge
    and #$08                    ; UP: previous room
    beq @sc_dn
    lda bb_room
    bne :+
    lda #4
:
    sec
    sbc #1
    sta bb_room
    jsr bb_room_enter_msg
    lda #1
    sta bb_dirty
    jsr bb_sfx_click
    rts
@sc_dn:
    lda edge
    and #$04                    ; DOWN: next room
    beq @sc_r
    inc bb_room
    lda bb_room
    cmp #4
    bcc :+
    lda #0
    sta bb_room
:
    jsr bb_room_enter_msg
    lda #1
    sta bb_dirty
    jsr bb_sfx_click
    rts
@sc_r:
    lda edge
    and #$01                    ; RIGHT: next shortcut
    beq @sc_l
    inc bb_sc_cur
    lda bb_sc_cur
    cmp #5
    bcc :+
    lda #0
    sta bb_sc_cur
:
    lda #1
    sta bb_dirty
    jsr bb_sfx_click
    rts
@sc_l:
    lda edge
    and #$02                    ; LEFT: prev shortcut
    beq @sc_a
    lda bb_sc_cur
    bne :+
    lda #5
:
    sec
    sbc #1
    sta bb_sc_cur
    lda #1
    sta bb_dirty
    jsr bb_sfx_click
    rts
@sc_a:
    lda edge
    and #$80                    ; A: append shortcut verb into editable command line
    beq @sc_ret
    ldx bb_sc_cur
    lda sc_lo,x
    sta ptr
    lda sc_hi,x
    sta ptr+1
    ldy #0
@sc_cp:
    lda (ptr),y
    beq @sc_dn2
    ldx bb_len
    cpx #24
    bcs @sc_dn2
    sta bb_cmd,x
    inc bb_len
    iny
    bne @sc_cp
@sc_dn2:
    lda #1
    sta bb_dirty
    jsr bb_sfx_click
@sc_ret:
    rts

    ; --- Focus 1: 10x3 On-Screen Keyboard (28 keys: A-Z, _, <) ---
@kb_in:
    lda edge
    and #$01                    ; RIGHT
    beq @kb_l
    inc bb_kb_cur
    lda bb_kb_cur
    cmp #28
    bcc :+
    lda #0
    sta bb_kb_cur
:
    lda #1
    sta bb_dirty
    jsr bb_sfx_click
    rts
@kb_l:
    lda edge
    and #$02                    ; LEFT
    beq @kb_d
    lda bb_kb_cur
    bne :+
    lda #28
:
    sec
    sbc #1
    sta bb_kb_cur
    lda #1
    sta bb_dirty
    jsr bb_sfx_click
    rts
@kb_d:
    lda edge
    and #$04                    ; DOWN (+10 mod 28)
    beq @kb_u
    lda bb_kb_cur
    clc
    adc #10
    cmp #28
    bcc :+
    sbc #28
:
    sta bb_kb_cur
    lda #1
    sta bb_dirty
    jsr bb_sfx_click
    rts
@kb_u:
    lda edge
    and #$08                    ; UP (-10 mod 28)
    beq @kb_a
    lda bb_kb_cur
    sec
    sbc #10
    bpl :+
    clc
    adc #28
:
    sta bb_kb_cur
    lda #1
    sta bb_dirty
    jsr bb_sfx_click
    rts
@kb_a:
    lda edge
    and #$80                    ; A: type key
    beq @kb_ret
    ldx bb_kb_cur
    lda kb_keys,x
    cmp #'<'
    beq @kb_bs
    cmp #'_'
    bne :+
    lda #' '
:
    ldx bb_len
    cpx #24
    bcs @kb_ret
    sta bb_cmd,x
    inc bb_len
    lda #1
    sta bb_dirty
    jsr bb_sfx_click
    rts
@kb_bs:
    lda bb_len
    beq @kb_ret
    dec bb_len
    lda #1
    sta bb_dirty
    jsr bb_sfx_click
@kb_ret:
    rts

; Set default room arrival message (changes once an ending is recorded!).
bb_room_enter_msg:
    lda bb_ending
    beq @norm
    lda bb_room
    cmp #1
    bne @chk_st
    lda #21                     ; Maren post-ending greeting
    sta bb_msg_id
    rts
@chk_st:
    cmp #3
    bne @norm
    lda #22                     ; Orin post-ending greeting
    sta bb_msg_id
    rts
@norm:
    lda bb_room
    sta bb_msg_id               ; 0..3 = room intro lines
    rts

; =============================================================================
; Deterministic 6502 Command Parser & Bounded Two-Fact Question Interpreter
; =============================================================================
bb_submit_cmd:
    ; Trim trailing spaces, NUL-terminate bb_cmd.
@trim:
    ldx bb_len
    beq @empty
    lda bb_cmd-1,x
    cmp #' '
    bne @term
    dec bb_len
    jmp @trim
@empty:
    lda #4                      ; "TYPE A COMMAND OR USE BAR."
    sta bb_msg_id
    rts
@term:
    ldx bb_len
    lda #0
    sta bb_cmd,x

    ; Check BAG
    lda #<kw_bag
    ldy #>kw_bag
    jsr bb_starts_with
    bcs @chk_log
    jmp @do_bag

@chk_log:
    lda #<kw_log
    ldy #>kw_log
    jsr bb_starts_with
    bcs @chk_look
    jmp @do_log

@chk_look:
    lda #<kw_look
    ldy #>kw_look
    jsr bb_starts_with
    bcs @chk_show
    jmp @do_look

@chk_show:
    lda #<kw_show
    ldy #>kw_show
    jsr bb_starts_with
    bcs @chk_ask
    jmp @do_show

@chk_ask:
    lda #<kw_ask
    ldy #>kw_ask
    jsr bb_starts_with
    bcs @chk_rec
    jmp @do_ask

@chk_rec:
    lda #<kw_record
    ldy #>kw_record
    jsr bb_starts_with
    bcs @chk_mod
    jmp @do_record

@chk_mod:
    lda #<kw_model
    ldy #>kw_model
    jsr bb_starts_with
    bcs @unknown
    jmp @do_model

@unknown:
    ; Distinct failure mode 1: Unknown word (zero penalty).
    lda #5                      ; "UNKNOWN WORD. TRY LOOK/ASK."
    sta bb_msg_id
    lda #0
    sta bb_len
    rts

; --- BAG ---
@do_bag:
    lda bb_clues
    and #$02
    beq @bag_empty
    lda #8                      ; "BAG: TORN WAX SEAL."
    jmp @done_cmd
@bag_empty:
    lda #7                      ; "BAG IS EMPTY."
    jmp @done_cmd

; --- LOG ---
@do_log:
    lda bb_clues
    and #$03
    cmp #$03
    beq @log_both
    and #$02
    bne @log_seal
    lda bb_clues
    and #$01
    bne @log_reg
    lda #9                      ; "LOG: NO CLUES YET."
    jmp @done_cmd
@log_reg:
    lda #10                     ; "LOG: NAME SCRAPED IN HALL."
    jmp @done_cmd
@log_seal:
    lda #11                     ; "LOG: TORN SEAL ON BELL ROPE."
    jmp @done_cmd
@log_both:
    lda #12                     ; "LOG: SCRAPED NAME + SEAL."
    jmp @done_cmd

; --- LOOK ---
@do_look:
    ; Check "LOOK REGISTER" in Hall (room 1)
    lda #<kw_reg
    ldy #>kw_reg
    jsr bb_contains
    bcs @lk_rope
    lda bb_room
    cmp #1
    bne @fail_here
    lda bb_clues
    ora #$01
    sta bb_clues
    jsr bb_sram_save
    lda #13                     ; "PAGE 4: A NAME SCRAPED OUT."
    jmp @done_cmd
@lk_rope:
    ; Check "LOOK ROPE" or "LOOK BELL" in Belfry (room 2)
    lda #<kw_rope
    ldy #>kw_rope
    jsr bb_contains
    bcc @is_rope
    lda #<kw_bell
    ldy #>kw_bell
    jsr bb_contains
    bcs @lk_plain
@is_rope:
    lda bb_room
    cmp #2
    bne @fail_here
    lda bb_clues
    ora #$02
    sta bb_clues
    jsr bb_sram_save
    jsr bb_sfx_clue
    lda #14                     ; "FOUND TORN WAX SEAL ON ROPE!"
    jmp @done_cmd
@lk_plain:
    ; Plain "LOOK" describes current room.
    lda bb_room
    jmp @done_cmd
@fail_here:
    ; Distinct failure mode 3: Possible but failed action.
    lda #6                      ; "NOTHING HAPPENS HERE."
    jmp @done_cmd

; --- SHOW ---
@do_show:
    lda #<kw_seal
    ldy #>kw_seal
    jsr bb_contains
    bcc :+
    jmp @ambig
:
    ; Fact-withholding guard: cannot show seal before discovering it!
    lda bb_clues
    and #$02
    beq @no_seal
    lda bb_room
    cmp #1
    beq @show_maren
    cmp #3
    beq @show_orin
    lda #6                      ; "NOTHING HAPPENS HERE."
    jmp @done_cmd
@show_maren:
    lda bb_clues
    ora #$04
    sta bb_clues
    jsr bb_sram_save
    lda #15                     ; "MAREN: ORIN STOLE MY SEAL!"
    jmp @done_cmd
@show_orin:
    lda bb_clues
    ora #$08
    sta bb_clues
    jsr bb_sram_save
    lda #16                     ; "ORIN: MAREN SEALED THE ROPE!"
    jmp @done_cmd
@no_seal:
    lda #17                     ; "YOU HAVE NOT SEEN A SEAL."
    jmp @done_cmd

; --- ASK (Bounded Two-Fact Question Interpreter with Withholding Guard) ---
@do_ask:
    lda bb_len
    cmp #5
    bcc @ambig                  ; bare "ASK" -> ambiguous target!
    ; Check if player asks about SEAL
    lda #<kw_seal
    ldy #>kw_seal
    jsr bb_contains
    bcs @ask_other
    ; Withholding guard: refuse to leak seal before discovery!
    lda bb_clues
    and #$02
    beq @no_seal
    ; Two-fact combination: SEAL + (ROPE or BELL)
    lda #<kw_rope
    ldy #>kw_rope
    jsr bb_contains
    bcc @two_fact
    lda #<kw_bell
    ldy #>kw_bell
    jsr bb_contains
    bcs @ask_other
@two_fact:
    lda bb_room
    cmp #1
    beq @tf_maren
    cmp #3
    beq @tf_orin
    lda #6                      ; "NOTHING HAPPENS HERE."
    jmp @done_cmd
@tf_maren:
    lda #18                     ; "MAREN: MY WAX, NOT MY KNOT."
    jmp @done_cmd
@tf_orin:
    lda #19                     ; "ORIN: ROPE WAS CUT AT DUSK."
    jmp @done_cmd
@ask_other:
    ; If learned 198-byte int8 question model is ON, classify novel two-fact phrasing.
    lda bb_model_on
    beq @ask_fallback
    jsr bb_q_classify
    lda bb_q_cls
    cmp #1
    bne @chk_q2
    ; Class 1 (SEAL_ROPE): withhold if seal not yet discovered!
    lda bb_clues
    and #$02
    bne @q1_ok
    jmp @no_seal
@q1_ok:
    jmp @two_fact
@chk_q2:
    cmp #2
    bne @ask_fallback
    ; Class 2 (REGISTER_BELL): withhold if register not yet inspected!
    lda bb_clues
    and #$01
    beq @no_reg
    lda bb_room
    cmp #1
    beq @q2_maren
    cmp #3
    beq @q2_orin
    jmp @fail_here
@q2_maren:
    lda #29                     ; "MAREN: SCRAPED BEFORE DUSK."
    jmp @done_cmd
@q2_orin:
    lda #30                     ; "ORIN: BELL RANG FOR NO NAME."
    jmp @done_cmd
@no_reg:
    lda #28                     ; "CHECK THE HALL REGISTER."
    jmp @done_cmd
@ask_fallback:
    lda #20                     ; "ASK ABOUT SEAL AND ROPE."
    jmp @done_cmd
@ambig:
    ; Distinct failure mode 2: Ambiguous target.
    lda #23                     ; "WHICH ONE? NAME A CLUE."
    jmp @done_cmd

; --- RECORD <MAREN|ORIN|STRANGER> (at Square, once clues found) ---
@do_record:
    lda bb_room
    beq :+
    jmp @fail_here              ; must be at Square (room 0)
:
    lda bb_clues
    and #$03
    cmp #$03
    bne @need_clues
    lda #<kw_maren
    ldy #>kw_maren
    jsr bb_contains
    bcc @rec_maren
    lda #<kw_orin
    ldy #>kw_orin
    jsr bb_contains
    bcc @rec_orin
    lda #<kw_stranger
    ldy #>kw_stranger
    jsr bb_contains
    bcc :+
    jmp @ambig
:
    lda #3
    sta bb_ending
    jsr bb_sram_save
    lda #190                    ; distinct bell tone for STRANGER
    jsr bb_ring_bell
    lda #26                     ; "SIGN: A STRANGER RANG IT."
    jmp @done_cmd
@rec_maren:
    lda #1
    sta bb_ending
    jsr bb_sram_save
    lda #225                    ; distinct bell tone for MAREN
    jsr bb_ring_bell
    lda #24                     ; "SIGN: MAREN KEPT THE WAX."
    jmp @done_cmd
@rec_orin:
    lda #2
    sta bb_ending
    jsr bb_sram_save
    lda #168                    ; distinct bell tone for ORIN
    jsr bb_ring_bell
    lda #25                     ; "SIGN: ORIN RANG FOR NONE."
    jmp @done_cmd
@do_model:
    lda #<kw_off
    ldy #>kw_off
    jsr bb_contains
    bcs @mod_on
    lda #0
    sta bb_model_on
    jsr bb_sram_save
    lda #31                     ; "MODEL OFF: AUTHORED ONLY."
    jmp @done_cmd
@mod_on:
    lda #1
    sta bb_model_on
    jsr bb_sram_save
    lda #32                     ; "MODEL ON: INT8 198B READY."
    jmp @done_cmd
@need_clues:
    lda #27                     ; "FIND REGISTER + SEAL FIRST."
@done_cmd:
    sta bb_msg_id
    lda #0
    sta bb_len
    rts

; =============================================================================
; String match helpers (Carry clear = match, Carry set = no match)
; =============================================================================
bb_starts_with:
    sta bb_match_p
    sty bb_match_p+1
    ldy #0
@lp:
    lda (bb_match_p),y
    beq @ok
    cmp bb_cmd,y
    bne @no
    iny
    bne @lp
@ok:
    clc
    rts
@no:
    sec
    rts

bb_contains:
    sta bb_match_p
    sty bb_match_p+1
    ldx #0
@outer:
    lda bb_cmd,x
    beq @no
    stx bb_tmp0
    ldy #0
@inner:
    lda (bb_match_p),y
    beq @ok
    stx bb_tmp1
    pha
    txa
    clc
    adc bb_tmp0
    ; use bb_tmp2 = bb_tmp0 + y
    tya
    clc
    adc bb_tmp0
    tax
    pla
    cmp bb_cmd,x
    bne @next_pos
    iny
    bne @inner
@next_pos:
    ldx bb_tmp0
    inx
    bne @outer
@ok:
    clc
    rts
@no:
    sec
    rts

; =============================================================================
; PPU Screen Renderer (polled vblank, full panel clean redraw)
; =============================================================================
bb_draw_screen:
    jsr clear_screen

    ; Row 1: Title + Room name
    label_at $2022, str_title
    ldx bb_room
    lda room_lo,x
    sta ptr
    lda room_hi,x
    sta ptr+1
    at $2032
    jsr print

    ; Row 3: Public Sign / Ending banner (changes visibly with bb_ending!)
    ldx bb_ending
    lda sign_lo,x
    sta ptr
    lda sign_hi,x
    sta ptr+1
    at $2062
    jsr print

    ; Row 6: Response / Dialogue line
    ldx bb_msg_id
    lda msg_lo,x
    sta ptr
    lda msg_hi,x
    sta ptr+1
    at $20C2
    jsr print

    ; Row 9: Clues & Room hint
    label_at $2122, str_nav

    ; Row 12: Shortcut bar ("LOOK ASK SHOW BAG LOG")
    label_at $2183, str_sc_bar
    lda bb_focus
    bne @draw_cmd
    ; Highlight active shortcut with '>'
    ldx bb_sc_cur
    lda sc_col,x
    sta bb_tmp0
    lda #$21
    sta ADDR
    lda bb_tmp0
    sta ADDR
    lda #'>'
    sta DATA

@draw_cmd:
    ; Row 15: Editable command line ("> " + bb_cmd[0..bb_len] + '_')
    at $21E2
    lda #'>'
    sta DATA
    lda #' '
    sta DATA
    ldx #0
@cl:
    cpx bb_len
    beq @c_end
    lda bb_cmd,x
    sta DATA
    inx
    bne @cl
@c_end:
    lda #'_'
    sta DATA

    ; Rows 18, 20, 22: 10x3 On-Screen Keyboard
    ldx #0
    at $2243
@k1:
    jsr bb_put_key
    inx
    cpx #10
    bne @k1

    at $2283
@k2:
    jsr bb_put_key
    inx
    cpx #20
    bne @k2

    at $22C3
@k3:
    jsr bb_put_key
    inx
    cpx #28
    bne @k3

    ; Row 25: Controls footer
    label_at $2322, str_footer
    rts

bb_put_key:
    lda bb_focus
    beq @no_hi
    cpx bb_kb_cur
    bne @no_hi
    lda #'['
    sta DATA
    lda kb_keys,x
    sta DATA
    lda #']'
    sta DATA
    rts
@no_hi:
    lda #' '
    sta DATA
    lda kb_keys,x
    sta DATA
    lda #' '
    sta DATA
    rts

; =============================================================================
; 2A03 Audio (Bell motif + tactile click + clue chime, zero $4011 PCM)
; =============================================================================
bb_ring_bell:
    sta bb_bell_p
    lda #24
    sta bb_bell_t
    lda #$9C                    ; Pulse 1, 50% duty, constant vol 12
    sta $4000
    lda #$00
    sta $4001
    lda bb_bell_p
    sta $4002
    lda #$08
    sta $4003
    ; Triangle low harmonic
    lda #$81
    sta $4008
    lda bb_bell_p
    sta $400A
    lda #$08
    sta $400B
    rts

bb_sfx_click:
    lda #$94
    sta $4000
    lda #$00
    sta $4001
    lda #90
    sta $4002
    lda #$08
    sta $4003
    lda #2
    sta bb_bell_t
    rts

bb_sfx_clue:
    lda #180
    jmp bb_ring_bell

bb_audio_tick:
    lda bb_bell_t
    beq @ret
    dec bb_bell_t
    bne @ret
    lda #$30                    ; mute Pulse 1 + Triangle cleanly
    sta $4000
    lda #$00
    sta $4008
@ret:
    rts

; =============================================================================
; Tables & Strings
; =============================================================================
bb_colors:
    .byte $0F,$00,$10,$37, $0F,$01,$11,$27, $0F,$0A,$1A,$2A, $0F,$06,$16,$27
    .byte $0F,$00,$10,$37, $0F,$01,$11,$27, $0F,$0A,$1A,$2A, $0F,$06,$16,$27

kb_keys:    .byte "ABCDEFGHIJKLMNOPQRSTUVWXYZ_<"
sc_col:     .byte $82, $87, $8B, $90, $94

str_title:  .byte "THE BELL BELOW",0
str_nav:    .byte "U/D ROOM  SEL KEYS  ST SEND",0
str_sc_bar: .byte "LOOK ASK SHOW BAG LOG",0
str_footer: .byte "A PICK  B ERASE  ST SUBMIT",0

kw_bag:      .byte "BAG",0
kw_log:      .byte "LOG",0
kw_look:     .byte "LOOK",0
kw_show:     .byte "SHOW",0
kw_ask:      .byte "ASK",0
kw_record:   .byte "RECORD",0
kw_reg:      .byte "REGISTER",0
kw_rope:     .byte "ROPE",0
kw_bell:     .byte "BELL",0
kw_seal:     .byte "SEAL",0
kw_maren:    .byte "MAREN",0
kw_orin:     .byte "ORIN",0
kw_stranger: .byte "STRANGER",0
kw_model:    .byte "MODEL",0
kw_off:      .byte "OFF",0

sc0: .byte "LOOK ",0
sc1: .byte "ASK ",0
sc2: .byte "SHOW ",0
sc3: .byte "BAG",0
sc4: .byte "LOG",0
sc_lo: .lobytes sc0,sc1,sc2,sc3,sc4
sc_hi: .hibytes sc0,sc1,sc2,sc3,sc4

rm0: .byte "0:SQUARE",0
rm1: .byte "1:HALL",0
rm2: .byte "2:BELFRY",0
rm3: .byte "3:STOVE",0
room_lo: .lobytes rm0,rm1,rm2,rm3
room_hi: .hibytes rm0,rm1,rm2,rm3

sg0: .byte "SIGN: BELL RANG FOR ???????",0
sg1: .byte "SIGN: MAREN KEPT THE WAX.",0
sg2: .byte "SIGN: ORIN RANG FOR NONE.",0
sg3: .byte "SIGN: A STRANGER RANG IT.",0
sign_lo: .lobytes sg0,sg1,sg2,sg3
sign_hi: .hibytes sg0,sg1,sg2,sg3

m0:  .byte "SQUARE: BELL AND PUBLIC SIGN",0
m1:  .byte "HALL: MAREN AT THE REGISTER.",0
m2:  .byte "BELFRY: HEAVY BELL ROPE.",0
m3:  .byte "STOVE: ORIN WARMS HIS HANDS.",0
m4:  .byte "TYPE A COMMAND OR USE BAR.",0
m5:  .byte "UNKNOWN WORD. TRY LOOK/ASK.",0
m6:  .byte "NOTHING HAPPENS HERE.",0
m7:  .byte "BAG IS EMPTY.",0
m8:  .byte "BAG: TORN WAX SEAL.",0
m9:  .byte "LOG: NO CLUES YET.",0
m10: .byte "LOG: NAME SCRAPED IN HALL.",0
m11: .byte "LOG: TORN SEAL ON BELL ROPE.",0
m12: .byte "LOG: SCRAPED NAME + SEAL.",0
m13: .byte "PAGE 4: A NAME SCRAPED OUT.",0
m14: .byte "FOUND TORN WAX SEAL ON ROPE!",0
m15: .byte "MAREN: ORIN STOLE MY SEAL!",0
m16: .byte "ORIN: MAREN SEALED THE ROPE!",0
m17: .byte "YOU HAVE NOT SEEN A SEAL.",0
m18: .byte "MAREN: MY WAX, NOT MY KNOT.",0
m19: .byte "ORIN: ROPE WAS CUT AT DUSK.",0
m20: .byte "ASK ABOUT SEAL AND ROPE.",0
m21: .byte "MAREN: THE SIGN SPEAKS NOW.",0
m22: .byte "ORIN: THE BELL RESTS NOW.",0
m23: .byte "WHICH ONE? NAME A CLUE.",0
m24: .byte "RECORDED: MAREN KEPT WAX.",0
m25: .byte "RECORDED: ORIN RANG BELL.",0
m26: .byte "RECORDED: STRANGER KEPT.",0
m27: .byte "FIND REGISTER + SEAL FIRST.",0
m28: .byte "CHECK THE HALL REGISTER.",0
m29: .byte "MAREN: SCRAPED BEFORE DUSK.",0
m30: .byte "ORIN: BELL RANG FOR NO NAME.",0
m31: .byte "MODEL OFF: AUTHORED ONLY.",0
m32: .byte "MODEL ON: INT8 198B READY.",0

msg_lo:
    .lobytes m0,m1,m2,m3,m4,m5,m6,m7,m8,m9,m10,m11,m12,m13
    .lobytes m14,m15,m16,m17,m18,m19,m20,m21,m22,m23,m24,m25,m26,m27
    .lobytes m28,m29,m30,m31,m32
msg_hi:
    .hibytes m0,m1,m2,m3,m4,m5,m6,m7,m8,m9,m10,m11,m12,m13
    .hibytes m14,m15,m16,m17,m18,m19,m20,m21,m22,m23,m24,m25,m26,m27
    .hibytes m28,m29,m30,m31,m32

; =============================================================================
; Battery SRAM Persistence ("BB01" at $6000..$6009, 2-byte sum+xor checksum)
; =============================================================================
bb_sram_save:
    lda #'B'
    sta BB_SRAM+0
    sta BB_SRAM+1
    lda #'0'
    sta BB_SRAM+2
    lda #'1'
    sta BB_SRAM+3
    lda bb_room
    sta BB_SRAM+4
    lda bb_clues
    sta BB_SRAM+5
    lda bb_ending
    sta BB_SRAM+6
    lda bb_model_on
    sta BB_SRAM+7
    jsr bb_sram_chk
    lda bb_sram_sum
    sta BB_SRAM+8
    lda bb_sram_xor
    sta BB_SRAM+9
    rts

bb_sram_load:
    lda BB_SRAM+0
    cmp #'B'
    bne @bad
    lda BB_SRAM+1
    cmp #'B'
    bne @bad
    lda BB_SRAM+2
    cmp #'0'
    bne @bad
    lda BB_SRAM+3
    cmp #'1'
    bne @bad
    jsr bb_sram_chk
    lda bb_sram_sum
    cmp BB_SRAM+8
    bne @bad
    lda bb_sram_xor
    cmp BB_SRAM+9
    bne @bad
    lda BB_SRAM+4
    cmp #4
    bcs @bad
    lda BB_SRAM+6
    cmp #4
    bcs @bad
    lda BB_SRAM+7
    cmp #2
    bcs @bad
    lda BB_SRAM+4
    sta bb_room
    lda BB_SRAM+5
    sta bb_clues
    lda BB_SRAM+6
    sta bb_ending
    lda BB_SRAM+7
    sta bb_model_on
@bad:
    rts

bb_sram_chk:
    lda #0
    sta bb_sram_sum
    lda #$5A
    sta bb_sram_xor
    ldx #0
@lp:
    lda BB_SRAM,x
    clc
    adc bb_sram_sum
    sta bb_sram_sum
    lda BB_SRAM,x
    eor bb_sram_xor
    sta bb_sram_xor
    inx
    cpx #8
    bne @lp
    rts

.include "examples/bell_below/q_intent.inc"
