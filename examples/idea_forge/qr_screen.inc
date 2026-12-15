; =============================================================================
; Idea Forge Live On-Cartridge QR Version 2-L (25x25) Screen (PRG bank 22, #82)
; =============================================================================
; Triggered by pressing A on an opened card (MODE_FULL).
; Dynamically encodes the active forged card into the canonical 37-char
; alphanumeric payload "T4N1:" + 32 uppercase hex chars (2B seed + 12B card +
; 2B CRC-16/CCITT-FALSE), computes 10-byte GF(256) Reed-Solomon EC, builds the
; 25x25 Version 2-L matrix (mask 0, EC level L), and renders it live to PPU
; nametable $2000 (1 tile = 1 module, 2-tile quiet zone). Press B to return.
; =============================================================================

; Scratch ZP ($00..$11, idle during if_browse with NMI disabled)
QR_P       = $00        ; 2B pointer
QR_BW_IDX  = $02        ; bit-writer byte index (0..33)
QR_BW_BIT  = $03        ; bit-writer remaining bits in current byte (8..1)
QR_BW_CUR  = $04        ; bit-writer accumulator
QR_T0      = $05
QR_T1      = $06
QR_T2      = $07
QR_T3      = $08
QR_R       = $09
QR_C       = $0A
QR_COL     = $0B
QR_UP      = $0C
QR_STEP    = $0D
QR_BIT_I   = $0E        ; 0..7 bit inside current codeword
QR_CW_I    = $0F        ; 0..43 codeword index
QR_PAD_OLD = $10
QR_PAD_CUR = $11

; Scratch buffers in PRG-RAM bank 0 ($7800..$7B00, idle during if_browse)
QR_RAW     = $7800      ; 16B: seed_lo, seed_hi, card[0..11], crc_lo, crc_hi
QR_STR     = $7810      ; 37B: "T4N1:" + 32 hex ASCII chars
QR_CW      = $7840      ; 44B: 34 data codewords + 10 RS EC codewords
QR_MAT     = $7880      ; 625B: 25x25 matrix (bit 7 = free data cell, bit 0 = dark)

if_qr_screen:
    ; Disable NMI and rendering cleanly on VBlank.
    bit PPUSTATUS
@vw0:
    bit PPUSTATUS
    bpl @vw0
    lda #$08
    sta PPUCTRL
    lda #$00
    sta PPUMASK

    jsr qr_build_payload
    jsr qr_encode_alphanum
    jsr qr_rs_ec_10
    jsr qr_build_matrix
    jsr qr_render_ppu

    ; Wait for B rising edge (polled VBlank + $4016).
    lda #$FF
    sta QR_PAD_OLD
@wait_b:
    bit PPUSTATUS
@vw1:
    bit PPUSTATUS
    bpl @vw1
    lda #1
    sta $4016
    lda #0
    sta $4016
    sta QR_PAD_CUR
    ldx #8
@rd:
    lda $4016
    lsr a
    rol QR_PAD_CUR
    dex
    bne @rd
    lda QR_PAD_OLD
    eor #$FF
    and QR_PAD_CUR
    pha
    lda QR_PAD_CUR
    sta QR_PAD_OLD
    pla
    and #BTN_B
    beq @wait_b

    ; Restore Idea Forge attribute table, re-enable NMI, return to MODE_FULL.
    bit PPUSTATUS
@vw2:
    bit PPUSTATUS
    bpl @vw2
    lda #$00
    sta PPUMASK
    lda #$23
    sta PPUADDR
    lda #$C0
    sta PPUADDR
    ldx #0
@rat:
    lda if_attr,x
    sta PPUDATA
    inx
    cpx #64
    bne @rat
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$88
    sta PPUCTRL
    lda #$1E
    sta PPUMASK
    lda #MODE_FULL
    jsr if_set_mode
    jmp if_browse

; -----------------------------------------------------------------------------
; Build 37-char payload "T4N1:" + 32 uppercase hex chars in QR_STR.
; -----------------------------------------------------------------------------
qr_build_payload:
    lda IF_SEED
    sta QR_RAW
    lda IF_SEED+1
    sta QR_RAW+1
    lda IF_VIEW
    jsr if_card_field_set       ; sets IF_CP = IF_CARD_TABLE + 12*IF_VIEW
    ldy #0
@cp:
    lda (IF_CP),y
    sta QR_RAW+2,y
    iny
    cpy #IF_CARD_SIZE
    bne @cp

    jsr sv_crc_init
    ldx #0
@crc:
    lda QR_RAW,x
    jsr sv_crc_byte
    inx
    cpx #14
    bne @crc
    lda sv_crc
    sta QR_RAW+14
    lda sv_crc+1
    sta QR_RAW+15

    ; Prefix "T4N1:"
    ldx #0
@pre:
    lda qr_prefix,x
    sta QR_STR,x
    inx
    cpx #5
    bne @pre

    ; 16 bytes -> 32 uppercase hex chars
    ldx #0
    ldy #5
@hx:
    lda QR_RAW,x
    lsr a
    lsr a
    lsr a
    lsr a
    sta QR_T0
    stx QR_T1
    ldx QR_T0
    lda qr_hex_tbl,x
    sta QR_STR,y
    iny
    ldx QR_T1
    lda QR_RAW,x
    and #$0F
    tax
    lda qr_hex_tbl,x
    sta QR_STR,y
    iny
    ldx QR_T1
    inx
    cpx #16
    bne @hx
    rts

; -----------------------------------------------------------------------------
; Encode 37 alphanumeric chars in QR_STR into 34 data codewords in QR_CW[0..33].
; -----------------------------------------------------------------------------
qr_encode_alphanum:
    lda #0
    sta QR_BW_IDX
    sta QR_BW_CUR
    lda #8
    sta QR_BW_BIT

    ; 4-bit mode = 0010 (Alphanumeric)
    lda #$02
    ldx #4
    jsr qr_push_u8

    ; 9-bit length = 37 (0x025): top bit 0, then low 8 bits $25
    lda #0
    ldx #1
    jsr qr_push_u8
    lda #37
    ldx #8
    jsr qr_push_u8

    ; 18 pairs -> 11 bits each (a*45 + b)
    lda #0
    sta QR_T3
@pair:
    ldx QR_T3
    lda QR_STR,x
    jsr qr_an_val
    tax
    lda qr_mul45_lo,x
    sta QR_T0
    lda qr_mul45_hi,x
    sta QR_T1
    ldx QR_T3
    inx
    lda QR_STR,x
    jsr qr_an_val
    clc
    adc QR_T0
    sta QR_T0
    bcc :+
    inc QR_T1
:
    ; Push top 3 bits from QR_T1, then 8 bits from QR_T0
    lda QR_T1
    ldx #3
    jsr qr_push_u8
    lda QR_T0
    ldx #8
    jsr qr_push_u8
    inc QR_T3
    inc QR_T3
    lda QR_T3
    cmp #36
    bne @pair

    ; 37th char -> 6 bits
    lda QR_STR+36
    jsr qr_an_val
    ldx #6
    jsr qr_push_u8

    ; 4-bit terminator (0000)
    lda #0
    ldx #4
    jsr qr_push_u8

    ; Flush partial byte to byte boundary with 0 bits
    lda QR_BW_BIT
    cmp #8
    beq @pad
    tax
    lda #0
    jsr qr_push_u8

@pad:
    ; Fill remaining data codewords up to 34 with $EC, $11
    lda #0
    sta QR_T0
@plp:
    ldx QR_BW_IDX
    cpx #34
    bcs @pdone
    lda QR_T0
    and #1
    bne @p11
    lda #$EC
    jmp @pst
@p11:
    lda #$11
@pst:
    sta QR_CW,x
    inc QR_BW_IDX
    inc QR_T0
    jmp @plp
@pdone:
    rts

; Push low X bits (1..8) of A, MSB-first, into QR_CW.
qr_push_u8:
    sta QR_T2
    ; Shift left by (8 - X) so the MSB of the field is in bit 7.
    stx QR_C
    lda #8
    sec
    sbc QR_C
    beq @go
    tay
@sh:
    asl QR_T2
    dey
    bne @sh
@go:
    ldx QR_C
@blp:
    asl QR_T2
    rol QR_BW_CUR
    dec QR_BW_BIT
    bne @nx
    ldy QR_BW_IDX
    lda QR_BW_CUR
    sta QR_CW,y
    inc QR_BW_IDX
    lda #0
    sta QR_BW_CUR
    lda #8
    sta QR_BW_BIT
@nx:
    dex
    bne @blp
    rts

; Map ASCII byte A ('0'-'9', 'A'-'Z', ':') to QR Alphanumeric index (0..44).
qr_an_val:
    cmp #':'
    bne :+
    lda #44
    rts
:
    cmp #'A'
    bcs @let
    sec
    sbc #'0'
    rts
@let:
    sec
    sbc #('A' - 10)
    rts

; -----------------------------------------------------------------------------
; GF(256) (poly 0x11D) Reed-Solomon 10-byte EC -> QR_CW[34..43].
; -----------------------------------------------------------------------------
qr_rs_ec_10:
    lda #0
    ldx #9
@z:
    sta QR_CW+34,x
    dex
    bpl @z

    lda #0
    sta QR_T3                   ; data byte index 0..33
@dlp:
    ldx QR_T3
    lda QR_CW,x
    eor QR_CW+34
    sta QR_T2                   ; factor
    ldy #0                      ; k = 0..8
@klp:
    lda qr_rs_gen,y
    ldx QR_T2
    jsr qr_gf_mul
    eor QR_CW+35,y
    sta QR_CW+34,y
    iny
    cpy #9
    bne @klp
    lda qr_rs_gen+9
    ldx QR_T2
    jsr qr_gf_mul
    sta QR_CW+43
    inc QR_T3
    lda QR_T3
    cmp #34
    bne @dlp
    rts

; GF(256) multiply A * X (mod 0x11D) -> A. Preserves Y.
qr_gf_mul:
    sta QR_T0                   ; a
    stx QR_T1                   ; b
    lda #0                      ; out
    ldx #8
@lp:
    lsr QR_T1
    bcc @no
    eor QR_T0
@no:
    asl QR_T0
    bcc @nc
    pha
    lda QR_T0
    eor #$1D
    sta QR_T0
    pla
@nc:
    dex
    bne @lp
    rts

; -----------------------------------------------------------------------------
; Build 25x25 QR Version 2-L matrix in QR_MAT ($7880..$7AF0).
; -----------------------------------------------------------------------------
qr_build_matrix:
    ; Fill 625 bytes with $80 (free data cell).
    lda #<QR_MAT
    sta QR_P
    lda #>QR_MAT
    sta QR_P+1
    ldx #2                      ; 2*256 = 512 bytes
    ldy #0
    lda #$80
@f1:
    sta (QR_P),y
    iny
    bne @f1
    inc QR_P+1
    dex
    bne @f1
    ldy #0                      ; remaining 113 bytes (512+113 = 625)
@f2:
    sta (QR_P),y
    iny
    cpy #113
    bne @f2

    ; Clear 9x9 top-left, 9x8 top-right, 8x9 bottom-left to 0 (function area).
    lda #0
    sta QR_R
@f_tl_r:
    lda #0
    sta QR_C
@f_tl_c:
    lda #0
    jsr qr_mat_set
    inc QR_C
    lda QR_C
    cmp #9
    bne @f_tl_c
    inc QR_R
    lda QR_R
    cmp #9
    bne @f_tl_r

    lda #0
    sta QR_R
@f_tr_r:
    lda #17
    sta QR_C
@f_tr_c:
    lda #0
    jsr qr_mat_set
    inc QR_C
    lda QR_C
    cmp #25
    bne @f_tr_c
    inc QR_R
    lda QR_R
    cmp #9
    bne @f_tr_r

    lda #17
    sta QR_R
@f_bl_r:
    lda #0
    sta QR_C
@f_bl_c:
    lda #0
    jsr qr_mat_set
    inc QR_C
    lda QR_C
    cmp #9
    bne @f_bl_c
    inc QR_R
    lda QR_R
    cmp #25
    bne @f_bl_r

    ; Draw 3 finder patterns (7x7) at (0,0), (0,18), (18,0).
    lda #0
    ldx #0
    jsr qr_draw_finder
    lda #0
    ldx #18
    jsr qr_draw_finder
    lda #18
    ldx #0
    jsr qr_draw_finder

    ; Draw 5x5 alignment pattern at (16..20, 16..20).
    lda #0
    sta QR_T2                   ; dr 0..4
@al_r:
    lda #0
    sta QR_T3                   ; dc 0..4
@al_c:
    lda #16
    clc
    adc QR_T2
    sta QR_R
    lda #16
    clc
    adc QR_T3
    sta QR_C
    ; dark if dr==0 || dr==4 || dc==0 || dc==4 || (dr==2 && dc==2)
    lda QR_T2
    beq @al_d
    cmp #4
    beq @al_d
    lda QR_T3
    beq @al_d
    cmp #4
    beq @al_d
    cmp #2
    bne @al_l
    lda QR_T2
    cmp #2
    beq @al_d
@al_l:
    lda #0
    jmp @al_st
@al_d:
    lda #1
@al_st:
    jsr qr_mat_set
    inc QR_T3
    lda QR_T3
    cmp #5
    bne @al_c
    inc QR_T2
    lda QR_T2
    cmp #5
    bne @al_r

    ; Timing patterns at row 6 and col 6 (i = 8..16).
    lda #8
    sta QR_T2
@tm:
    lda QR_T2
    and #1
    eor #1
    sta QR_T3
    lda #6
    sta QR_R
    lda QR_T2
    sta QR_C
    lda QR_T3
    jsr qr_mat_set
    lda QR_T2
    sta QR_R
    lda #6
    sta QR_C
    lda QR_T3
    jsr qr_mat_set
    inc QR_T2
    lda QR_T2
    cmp #17
    bne @tm

    ; Dark module at (17, 8).
    lda #17
    sta QR_R
    lda #8
    sta QR_C
    lda #1
    jsr qr_mat_set

    ; Format bits for EC level L + Mask 0 (15 bits: 111011111000100).
    ldx #0
@fmt:
    stx QR_T2
    lda qr_fmt_val,x
    sta QR_T3
    lda qr_fmt1_r,x
    sta QR_R
    lda qr_fmt1_c,x
    sta QR_C
    lda QR_T3
    jsr qr_mat_set
    ldx QR_T2
    lda qr_fmt2_r,x
    sta QR_R
    lda qr_fmt2_c,x
    sta QR_C
    lda QR_T3
    jsr qr_mat_set
    ldx QR_T2
    inx
    cpx #15
    bne @fmt

    ; Zigzag data + EC placement with mask 0: (r + c) % 2 == 0.
    lda #0
    sta QR_CW_I
    sta QR_BIT_I
    lda #24
    sta QR_COL
    lda #1
    sta QR_UP
@zz_col:
    lda QR_COL
    cmp #6
    bne :+
    dec QR_COL
:
    lda #0
    sta QR_STEP
@zz_row:
    lda QR_UP
    beq @down
    lda #24
    sec
    sbc QR_STEP
    jmp @got_r
@down:
    lda QR_STEP
@got_r:
    sta QR_R
    ; Two columns: QR_COL, then QR_COL - 1.
    lda QR_COL
    sta QR_C
    jsr qr_place_bit
    lda QR_COL
    sec
    sbc #1
    sta QR_C
    jsr qr_place_bit

    inc QR_STEP
    lda QR_STEP
    cmp #25
    bne @zz_row

    lda QR_UP
    eor #1
    sta QR_UP
    lda QR_COL
    sec
    sbc #2
    sta QR_COL
    bpl @zz_col
    rts

; Draw 7x7 finder at (A=top_row, X=left_col).
qr_draw_finder:
    sta QR_T0                   ; fr
    stx QR_T1                   ; fc
    lda #0
    sta QR_T2                   ; dr
@fr:
    lda #0
    sta QR_T3                   ; dc
@fc:
    lda QR_T0
    clc
    adc QR_T2
    sta QR_R
    lda QR_T1
    clc
    adc QR_T3
    sta QR_C
    lda QR_T2
    beq @dk
    cmp #6
    beq @dk
    lda QR_T3
    beq @dk
    cmp #6
    beq @dk
    cmp #2
    bcc @lt
    cmp #5
    bcs @lt
    lda QR_T2
    cmp #2
    bcc @lt
    cmp #5
    bcs @lt
@dk:
    lda #1
    jmp @st
@lt:
    lda #0
@st:
    jsr qr_mat_set
    inc QR_T3
    lda QR_T3
    cmp #7
    bne @fc
    inc QR_T2
    lda QR_T2
    cmp #7
    bne @fr
    rts

; Place next data/EC bit at (QR_R, QR_C) if cell is free ($80).
qr_place_bit:
    jsr qr_mat_ptr
    ldy #0
    lda (QR_P),y
    bpl @skip                   ; bit 7 == 0 -> function module
    ; Read next bit from QR_CW[QR_CW_I], bit (7 - QR_BIT_I).
    lda QR_CW_I
    cmp #44
    bcs @zero_bit
    tax
    lda QR_CW,x
    ldx QR_BIT_I
    and qr_bit_tbl,x
    beq @b0
    lda #1
    jmp @adv
@zero_bit:
@b0:
    lda #0
@adv:
    pha
    inc QR_BIT_I
    lda QR_BIT_I
    cmp #8
    bne :+
    lda #0
    sta QR_BIT_I
    inc QR_CW_I
:
    ; Mask 0: invert if (QR_R + QR_C) % 2 == 0.
    lda QR_R
    clc
    adc QR_C
    and #1
    eor #1
    sta QR_T0
    pla
    eor QR_T0
    ldy #0
    sta (QR_P),y
@skip:
    rts

; Compute QR_P = QR_MAT + QR_R * 25 + QR_C.
qr_mat_ptr:
    ldx QR_R
    lda qr_row_lo,x
    clc
    adc QR_C
    sta QR_P
    lda qr_row_hi,x
    adc #0
    sta QR_P+1
    rts

; Store A at QR_MAT[QR_R * 25 + QR_C].
qr_mat_set:
    pha
    jsr qr_mat_ptr
    pla
    ldy #0
    sta (QR_P),y
    rts

; -----------------------------------------------------------------------------
; Render 25x25 QR_MAT to PPU nametable $2000 (cols 3..27, rows 2..26).
; Light quiet zone = tile $16 (solid cursor block in font_chr.inc, works on both
; SXROM CHR-RAM and MMC5 CHR-ROM); dark = ' ' ($0F black).
; -----------------------------------------------------------------------------
qr_render_ppu:
    ; Hide all sprites.
    lda #$FF
    ldx #0
@oam:
    sta CP_OAM,x
    inx
    bne @oam
    lda #0
    sta OAMADDR
    lda #>CP_OAM
    sta OAMDMA

    ; Clear nametable $2000..$23BF to ' ' ($20).
    lda #$20
    sta PPUADDR
    lda #$00
    sta PPUADDR
    lda #' '
    ldx #0
    ldy #4
@clr:
    sta PPUDATA
    inx
    bne @clr
    dey
    bne @clr

    ; Header on row 0 col 8: "CARD QR  B:BACK"
    lda #$20
    sta PPUADDR
    lda #$08
    sta PPUADDR
    ldx #0
@hdr:
    lda qr_header,x
    beq @qz
    sta PPUDATA
    inx
    bne @hdr

@qz:
    ; Draw 27 rows (nametable rows 1..27): row 1 and row 27 are pure quiet zone;
    ; rows 2..26 have 2 quiet cols (1..2), 25 QR cols (3..27), 2 quiet cols (28..29).
    lda #0
    sta QR_T2                   ; nt_row offset 0..26 (actual row = QR_T2 + 1)
@rlp:
    ldx QR_T2
    lda qr_nt_hi,x
    sta PPUADDR
    lda qr_nt_lo,x
    sta PPUADDR
    lda QR_T2
    beq @pure_q
    cmp #26
    beq @pure_q
    ; 2 left quiet tiles
    lda #$16
    sta PPUDATA
    sta PPUDATA
    ; 25 QR modules for r = QR_T2 - 1
    ldx QR_T2
    dex
    stx QR_R
    lda #0
    sta QR_C
    jsr qr_mat_ptr
    ldy #0
@clp:
    lda (QR_P),y
    and #1
    bne @is_dk
    lda #$16
    jmp @put
@is_dk:
    lda #' '
@put:
    sta PPUDATA
    iny
    cpy #25
    bne @clp
    ; 2 right quiet tiles
    lda #$16
    sta PPUDATA
    sta PPUDATA
    jmp @rnx
@pure_q:
    lda #$16
    ldx #29
@qlp:
    sta PPUDATA
    dex
    bne @qlp
@rnx:
    inc QR_T2
    lda QR_T2
    cmp #27
    bne @rlp

    ; Clear attributes $23C0..$23FF to $00 (BG palette 0).
    lda #$23
    sta PPUADDR
    lda #$C0
    sta PPUADDR
    lda #0
    ldx #64
@at:
    sta PPUDATA
    dex
    bne @at

    ; Turn BG rendering on cleanly on VBlank (NMI stays off until B).
    bit PPUSTATUS
@vw:
    bit PPUSTATUS
    bpl @vw
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$08
    sta PPUCTRL
    lda #$0E
    sta PPUMASK
    rts

; -----------------------------------------------------------------------------
; Compact lookup tables (all in BANK22)
; -----------------------------------------------------------------------------
qr_prefix:   .byte "T4N1:"
qr_hex_tbl:  .byte "0123456789ABCDEF"
qr_header:   .byte "CARD QR  B:BACK",0
qr_bit_tbl:  .byte $80,$40,$20,$10,$08,$04,$02,$01
qr_rs_gen:   .byte 216,194,159,111,199,94,95,113,157,193

qr_fmt_val:  .byte 1,1,1,0,1,1,1,1,1,0,0,0,1,0,0
qr_fmt1_r:   .byte 8,8,8,8,8,8,8,8,7,5,4,3,2,1,0
qr_fmt1_c:   .byte 0,1,2,3,4,5,7,8,8,8,8,8,8,8,8
qr_fmt2_r:   .byte 24,23,22,21,20,19,18,8,8,8,8,8,8,8,8
qr_fmt2_c:   .byte 8,8,8,8,8,8,8,17,18,19,20,21,22,23,24

qr_mul45_lo:
.repeat 45, I
    .byte <(I * 45)
.endrepeat
qr_mul45_hi:
.repeat 45, I
    .byte >(I * 45)
.endrepeat

qr_row_lo:
.repeat 25, R
    .byte <(QR_MAT + R * 25)
.endrepeat
qr_row_hi:
.repeat 25, R
    .byte >(QR_MAT + R * 25)
.endrepeat

qr_nt_lo:
.repeat 27, R
    .byte <($2000 + (R + 1) * 32 + 1)
.endrepeat
qr_nt_hi:
.repeat 27, R
    .byte >($2000 + (R + 1) * 32 + 1)
.endrepeat
