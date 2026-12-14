; Imagine picture gallery in battery-backed PRG-RAM bank 1 (docs/save-format.md).
; The decoder only uses PRG-RAM bank 0, so banks 1-3 are free on this cartridge.
;
; Picture view: SELECT saves, LEFT/RIGHT browse saved pictures.
; Editor: START with an empty description opens the newest saved picture.
;
; Payload (kind 1, 293 + caption bytes): width 32, height 32, scale 4, the 16
; background palette bytes, the 16 attribute bytes covering the 128x128 picture,
; the style seed, the caption length, 256 bytes of two-bit pixels (row-major,
; first pixel in bits 7-6), then the caption.
SV_ZP     = $40
SV_RAM    = $03C0
SV_SLOTS  = 24
SV_STRIDE = 336
SV_KIND   = 1
SV_CART   = 1
SV_MAXLEN = 293 + 24

im_restored = $03D0             ; 1: next gallery call draws the staged palette and attributes
im_req      = $03D1             ; deferred gallery work: 1 save, 2 open, 3 next, 4 previous
im_note     = $03D2             ; pending note, 0 for none
im_note_num = $03D3
im_cur      = $03D4             ; slot on screen, $FF for an unsaved picture
im_locked   = $03D5             ; 1 while PRG-RAM is disabled
im_dir      = $03D6
im_walk     = $03D7

SVB       = $0600               ; 317-byte staging copy of one payload ($0600-$073C)
SVB_PAL   = SVB+3
SVB_ATTR  = SVB+19
SVB_SEED  = SVB+35
SVB_LEN   = SVB+36
SVB_PIX   = SVB+37
SVB_TEXT  = SVB+293

.include "src/save/gallery.inc"

; MMC1 serial writes. Y is the counter so X survives for slot numbers.
im_chr0:
    ldy #5
@w:
    sta $A000
    lsr a
    dey
    bne @w
    rts
im_prg:
    ldy #5
@w:
    sta $E000
    lsr a
    dey
    bne @w
    rts

; Gallery bank 1 at $6000-$7FFF with A18 kept low.
sv_map:
    lda #$04
    jmp im_chr0
sv_unmap:
    lda #$00
    jmp im_chr0

; While the editor or a picture waits for vblank, PRG-RAM is switched off
; with the MMC1B enable bit, so a stray write during power loss cannot land.
im_ram_idle:
    lda mode
    beq @off
    cmp #2
    bne @keep
@off:
    lda #$10
    jsr im_prg
    lda #1
    sta im_locked
@keep:
    rts
im_ram_on:
    lda im_locked
    beq @on
    lda #0
    sta im_locked
    jsr im_prg
@on:
    rts

; Picture view keys, called in vblank. Returns carry set if a key was used.
im_view_keys:
    lda edge
    and #$20
    beq @browse
    jsr im_capture
    lda #1
    sta im_req
    sec
    rts
@browse:
    lda edge
    and #$03
    beq @none
    ldx #3                      ; RIGHT: next slot
    and #$01
    bne :+
    ldx #4                      ; LEFT: previous slot
:
    stx im_req
    sec
    rts
@none:
    clc
    rts

; Read back the visible palette and picture attributes during vblank.
im_capture:
    at $3F00
    ldx #0
@pal:
    lda DATA
    and #$3F                    ; palette reads leave bits 7-6 open
    sta SVB_PAL,x
    inx
    cpx #16
    bne @pal
    ldx #0
    ldy #0
@row:
    lda #$23
    sta ADDR
    lda attr_lo,x
    sta ADDR
    lda DATA                    ; buffered read
.repeat 4
    lda DATA
    sta SVB_ATTR,y
    iny
.endrepeat
    inx
    cpx #4
    bne @row
    rts

; Deferred work after the frame is set up. Rendering stays on for a save;
; showing a picture redraws with rendering off, like every picture does.
im_service:
    lda im_req
    bne :+
    rts
:
    ldx #0
    stx im_req
    cmp #1
    bne :+
    jmp im_save
:
    cmp #2
    bne :+
    jmp im_open
:
    ldx #1
    cmp #3
    beq :+
    ldx #$FF
:
    stx im_dir
    jmp im_browse

; A = note, X = slot (printed as X + 1).
im_set_note:
    sta im_note
    inx
    stx im_note_num
    rts

im_save:
    lda #32
    sta SVB
    sta SVB+1
    lda #4
    sta SVB+2
    lda seed
    sta SVB_SEED
    lda length
    sta SVB_LEN
    ldx #0
@text:
    cpx length
    beq @pack
    lda txt,x
    sta SVB_TEXT,x
    inx
    bne @text
@pack:
    lda #<final_pixels
    sta sv_ptr
    lda #>final_pixels
    sta sv_ptr+1
    ldx #0
@byte:
    ldy #0
    lda (sv_ptr),y
.repeat 3
    asl a
    asl a
    iny
    ora (sv_ptr),y
.endrepeat
    sta SVB_PIX,x
    lda sv_ptr
    clc
    adc #4
    sta sv_ptr
    bcc :+
    inc sv_ptr+1
:
    inx
    bne @byte
    lda length
    clc
    adc #<293
    sta sv_len
    lda #>293
    adc #0
    sta sv_len+1
    jsr sv_map
    jsr sv_scan
    jsr sv_next_target
    stx im_cur
    jsr sv_begin_write
    ldx #0
@first:
    lda SVB,x
    jsr sv_put
    inx
    bne @first
    lda length
    clc
    adc #293-256
    sta sv_cnt
@rest:
    lda SVB+256,x
    jsr sv_put
    inx
    cpx sv_cnt
    bne @rest
    jsr sv_finish
    pha
    jsr sv_unmap
    pla
    ldx im_cur
    cmp #SV_VALID
    bne @failed
    lda #1
    jmp im_set_note
@failed:
    lda #$FF
    sta im_cur
    lda #5
    jmp im_set_note

; A freshly drawn picture has no slot yet: browsing starts from the newest.
im_begin:
    lda #$FF
    sta im_cur
    jmp begin

; Open the newest picture, from the editor.
im_open:
    jsr sv_map
    jsr sv_scan
    jsr sv_unmap
    ldx sv_new
    bmi :+
    jmp im_show
:
    ldx sv_bad
    dex
    lda #4
    cpx #$FF
    beq :+
    lda #6
:
    jmp im_set_note

; Step to the next non-empty slot in direction im_dir.
im_browse:
    jsr sv_map
    ldx im_cur
    bpl @walk
    jsr sv_scan
    ldx sv_new
    bpl @found
    jsr sv_unmap
    lda #7
    jmp im_set_note
@walk:
    lda #SV_SLOTS
    sta im_walk
@step:
    txa
    clc
    adc im_dir
    bpl :+
    lda #SV_SLOTS-1
:
    cmp #SV_SLOTS
    bcc :+
    lda #0
:
    tax
    jsr sv_check
    cmp #SV_EMPTY
    bne @found
    dec im_walk
    bne @step
    jsr sv_unmap
    lda #7
    jmp im_set_note
@found:
    jsr sv_unmap
; X = slot: verify, stage and draw it, or report it damaged.
im_show:
    stx im_cur
    jsr sv_map
    ldx im_cur
    jsr sv_check
    cmp #SV_VALID
    bne @bad_near
    lda sv_len+1                ; payload must be 293..317 bytes
    bne @length_ok
@bad_near:
    jmp @bad
@length_ok:
    jsr sv_begin_read
    ldx #0
@first:
    jsr sv_get
    sta SVB,x
    inx
    bne @first
    lda sv_len
    sta sv_cnt
@rest:
    cpx sv_cnt
    beq @staged
    jsr sv_get
    sta SVB+256,x
    inx
    bne @rest
@staged:
    jsr sv_unmap
    lda SVB
    cmp #32
    bne @bad_unmapped
    lda SVB+1
    cmp #32
    bne @bad_unmapped
    lda SVB+2
    cmp #4
    bne @bad_unmapped
    lda SVB_SEED
    cmp #4
    bcs @bad_unmapped
    lda SVB_LEN
    cmp #25
    bcs @bad_unmapped
    clc
    adc #293-256
    cmp sv_len
    bne @bad_unmapped
    ; Unpack the pixels and caption, then draw them with the saved colors.
    lda #<final_pixels
    sta sv_ptr
    lda #>final_pixels
    sta sv_ptr+1
    ldx #0
@byte:
    lda SVB_PIX,x
    ldy #3
@pixel:
    pha
    and #3
    sta (sv_ptr),y
    pla
    lsr a
    lsr a
    dey
    bpl @pixel
    lda sv_ptr
    clc
    adc #4
    sta sv_ptr
    bcc :+
    inc sv_ptr+1
:
    inx
    bne @byte
    lda SVB_SEED
    sta seed
    lda SVB_LEN
    sta length
    ldx #0
@text:
    cpx length
    beq @draw
    lda SVB_TEXT,x
    sta txt,x
    inx
    bne @text
@draw:
    lda #0
    sta book_page
    sta magic
    lda #1
    sta im_restored
    jsr gallery
    lda #2
    ldx im_cur
    jmp im_set_note
@bad:
    jsr sv_unmap
@bad_unmapped:
    lda #3
    ldx im_cur
    jmp im_set_note

; Show a pending note. The editor prints it on row 26. The picture view reads
; its background from the pixel atlas, so the note there is one line of eight
; sprites under the picture (OAM entries 52-59, eight per scanline at most).
IM_NOTE_BUF = $03E0
IM_NOTE_OAM = $02D0
im_note_flush:
    ldx im_note
    bne :+
    rts
:
    lda #0
    sta im_note
    lda note_lo-1,x
    sta ptr
    lda note_hi-1,x
    sta ptr+1
    ldy #0
@copy:
    lda (ptr),y
    beq @number
    sta IM_NOTE_BUF,y
    iny
    bne @copy
@number:
    lda note_number-1,x
    beq @pad
    lda im_note_num
    ldx #'0'
@tens:
    cmp #10
    bcc @ones
    sbc #10
    inx
    bne @tens
@ones:
    ora #'0'
    sta IM_NOTE_BUF+1,y
    txa
    sta IM_NOTE_BUF,y
    iny
    iny
@pad:
    lda #' '
@space:
    cpy #11
    bcs @show
    sta IM_NOTE_BUF,y
    iny
    bne @space
@show:
    lda mode
    beq @editor
    ldx #0
    ldy #0
@sprite:
    lda #193
    sta IM_NOTE_OAM,y
    lda IM_NOTE_BUF,x
    sta IM_NOTE_OAM+1,y
    lda #0
    sta IM_NOTE_OAM+2,y
    txa
    asl a
    asl a
    asl a
    adc #96
    sta IM_NOTE_OAM+3,y
    iny
    iny
    iny
    iny
    inx
    cpx #8
    bne @sprite
    rts
@editor:
    at $2343
    ldx #0
@text:
    lda IM_NOTE_BUF,x
    sta DATA
    inx
    cpx #11
    bne @text
    rts
; Notes 1-3 and 6 end in a two-digit number. Picture-view notes fit 8 columns.
note_lo: .byte <note_saved,<note_slot,<note_bad,<note_none,<note_failed,<note_damaged,<note_empty
note_hi: .byte >note_saved,>note_slot,>note_bad,>note_none,>note_failed,>note_damaged,>note_empty
note_number: .byte 1,1,1,0,0,1,0
note_saved:   .asciiz "SAVED "
note_slot:    .asciiz "SLOT "
note_bad:     .asciiz "BAD "
note_none:    .asciiz "NO PICTURES"
note_failed:  .asciiz "FAILED"
note_damaged: .asciiz "DAMAGED "
note_empty:   .asciiz "EMPTY"
