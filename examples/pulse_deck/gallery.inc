; Pulse Deck song gallery in battery-backed PRG-RAM bank 3 (docs/save-format.md).
;
; Hold SELECT and press LEFT to save the playing pattern, or B to load the
; newest saved song and then each older one. Both stop AUTO-JAM first, so the
; saved loop is the one that keeps playing. The NMI only records the request;
; the main thread writes between frames once the model job has stopped.
;
; Pulse Deck jobs use PD_PROMPT_LEN + PD_MAX_GEN KV positions, all in PRG-RAM
; bank 0. Bank 3 holds positions 60-83, which this cartridge never reaches,
; so the gallery costs no context. The runtime limit itself is unchanged.
;
; Payload (kind 2, 70 bytes): genre, frames per step, then the 16-step lead,
; harmony, bass and drum lanes and the four bar chord roots (PD_MEL..PD_CHORD).
SV_ZP     = $1A                 ; kernel math scratch, idle between model steps
SV_RAM    = $02E0
SV_SLOTS  = 64
SV_STRIDE = 128
SV_KIND   = 2
SV_CART   = 2
SV_MAXLEN = 70
PD_SONG_LANES = 68              ; PD_MEL through PD_CHORD+3

.assert PD_PROMPT_LEN + PD_MAX_GEN <= 60, error, "Pulse Deck jobs must stay out of PRG-RAM bank 3"
.assert PD_CHORD + 4 - PD_MEL = PD_SONG_LANES, error, "song lanes must be contiguous"

PD_SV_REQ  = $02E8              ; 1 save, 2 load (set by NMI, cleared by main)
PD_SV_LOCK = $02E9              ; 1 while PRG-RAM is disabled
PD_SV_NOTE = $02EA              ; note index + 1 for the NMI, 0 for none
PD_SV_NUM  = $02EB              ; slot number shown with the note (1-based)
PD_SV_CUR  = $02EC              ; slot + 1 of the song last saved or loaded, 0 for none
PD_SV_WALK = $02ED

.include "src/save/gallery.inc"

; MMC1B PRG-RAM enable (bit 4 of the PRG register). Main thread only; the
; NMI never writes the mapper.
pd_ram_lock:
    lda PD_SV_LOCK
    bne @done
    lda #1
    sta PD_SV_LOCK
    lda ZP_PRG_BANK
    and #$0F
    ora #$10
    jmp mmc1_write_prg
@done:
    rts
pd_ram_unlock:
    lda PD_SV_LOCK
    beq @done
    lda #0
    sta PD_SV_LOCK
    lda ZP_PRG_BANK
    and #$0F
    jmp mmc1_write_prg
@done:
    rts

sv_map:
    txa
    pha
    jsr pd_ram_unlock
    lda #3
    jsr mapper_set_ram_bank
    pla
    tax
    rts
sv_unmap:
    lda #0
    jmp mapper_set_ram_bank

; Return just after an NMI has finished, so the next ~27,000 cycles are ours.
pd_frame_sync:
    lda ZP_PD_TICK
@wait:
    cmp ZP_PD_TICK
    beq @wait
    rts

; A = note (1-based), X = slot (shown as X + 1).
pd_sv_note:
    sta PD_SV_NOTE
    inx
    stx PD_SV_NUM
    lda ZP_PD_DIRTY
    ora #$20
    sta ZP_PD_DIRTY
    rts

pd_gallery_service:
    lda PD_SV_REQ
    pha
    lda #0
    sta PD_SV_REQ
    jsr sv_map
    pla
    cmp #1
    beq pd_save_song
    jmp pd_load_song

pd_save_song:
    jsr sv_scan
    jsr sv_next_target
    stx PD_SV_WALK
    pha
    lda #SV_MAXLEN
    sta sv_len
    lda #0
    sta sv_len+1
    jsr pd_frame_sync
    pla
    ldx PD_SV_WALK
    jsr sv_begin_write
    lda ZP_PD_GENRE
    jsr sv_put
    lda ZP_PD_TEMPO
    jsr sv_put
    ldx #0
@lanes:
    lda PD_MEL,x
    jsr sv_put
    inx
    cpx #PD_SONG_LANES
    bne @lanes
    jsr sv_finish
    pha
    jsr sv_unmap
    pla
    ldx PD_SV_WALK
    cmp #SV_VALID
    bne @failed
    inx
    stx PD_SV_CUR
    dex
    lda #3
    jmp pd_sv_note
@failed:
    lda #0
    sta PD_SV_CUR
    lda #7
    jmp pd_sv_note

; Newest song first, then each older non-empty slot in turn.
pd_load_song:
    ldx PD_SV_CUR
    bne @older
    jsr sv_scan
    ldx sv_new
    bpl @found
    lda sv_bad                  ; no valid song: report the damaged ones
    beq @none
    ldx #1
@older:
    dex                         ; slot of the current song
    lda #SV_SLOTS
    sta PD_SV_WALK
@step:
    dex
    bpl :+
    ldx #SV_SLOTS-1
:
    jsr sv_check
    cmp #SV_EMPTY
    bne @found
    dec PD_SV_WALK
    bne @step
@none:
    jsr sv_unmap
    lda #6
    jmp pd_sv_note
@found:
    inx
    stx PD_SV_CUR
    dex
    jsr sv_check
    cmp #SV_VALID
    bne @damaged
    lda sv_len
    cmp #SV_MAXLEN
    bne @damaged
    jsr sv_begin_read
    jsr sv_get
    cmp #4                      ; genre 0..3
    bcs @damaged
    jsr sv_get
    cmp #5                      ; frames per step 5..12
    bcc @damaged
    cmp #13
    bcs @damaged
    ; Copy and restart from the downbeat inside one frame.
    jsr sv_begin_read
    jsr pd_frame_sync
    jsr sv_get
    sta ZP_PD_GENRE
    jsr sv_get
    sta ZP_PD_TEMPO
    ldx #0
@lanes:
    jsr sv_get
    sta PD_MEL,x
    inx
    cpx #PD_SONG_LANES
    bne @lanes
    lda #0
    sta ZP_PD_STEP
    sta ZP_PD_BAR
    sta ZP_PD_MUTED
    sta PD_P1_VOL
    sta PD_P2_VOL
    sta PD_NOI_VOL
    sta PD_KICK_F
    sta PD_DROP_CNT
    sta PD_PENDING
    sta PD_UNDO_REQ
    sta PD_UNDO_READY
    sta PD_RULES
    sta PD_AUTO_JAM
    sta PD_BARS
    lda #1
    sta ZP_PD_TICK
    lda #$0F
    sta APU_STATUS
    lda ZP_PD_DIRTY
    ora #$19                    ; genre and BPM, playhead, status
    sta ZP_PD_DIRTY
    jsr sv_unmap
    ldx PD_SV_CUR
    dex
    lda #4
    jmp pd_sv_note
@damaged:
    jsr sv_unmap
    ldx PD_SV_CUR
    dex
    lda #5
    jmp pd_sv_note

; NMI: SELECT+LEFT saves, SELECT+B loads. X = chord buttons. Carry set if used.
pd_gallery_chord:
    lda PD_SV_REQ
    bne @no
    txa
    and #$42
    beq @no
    ldy #1                      ; save
    and #$02
    bne :+
    ldy #2                      ; load
:
    sty PD_SV_REQ
    lda pd_req_note-1,y
    sta PD_SV_NOTE
    lda #0
    sta PD_AUTO_JAM
    lda ZP_PD_DIRTY
    ora #$20
    sta ZP_PD_DIRTY
    jsr pd_revoke
    sec
    rts
@no:
    clc
    rts

; NMI item: print the gallery note on row 21, padded to 26 columns.
pd_print_note:
    ldx PD_SV_NOTE
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    lda pd_sv_note_lo-1,x
    sta ZP_PD_PTR
    lda pd_sv_note_hi-1,x
    sta ZP_PD_PTR+1
    jsr pd_puts
    ldx PD_SV_NOTE
    lda pd_note_num-1,x
    beq @pad
    lda PD_SV_NUM
    jsr pd_put_2d
    iny
    iny
@pad:
    lda #' '
@space:
    cpy #26
    bcs @done
    sta PPUDATA
    iny
    bne @space
@done:
    rts

pd_sv_note_lo: .byte <pd_n_hint,<pd_n_saving,<pd_n_saved,<pd_n_loaded,<pd_n_damaged,<pd_n_none,<pd_n_failed,<pd_n_loading
pd_sv_note_hi: .byte >pd_n_hint,>pd_n_saving,>pd_n_saved,>pd_n_loaded,>pd_n_damaged,>pd_n_none,>pd_n_failed,>pd_n_loading
pd_req_note: .byte 2,8
pd_note_num: .byte 0,0,1,1,1,0,0,0
pd_n_hint:    .byte "SEL+L:SAVE  SEL+B:LOAD",0
pd_n_saving:  .byte "SAVING SONG...",0
pd_n_saved:   .byte "SAVED SONG ",0
pd_n_loaded:  .byte "LOADED SONG ",0
pd_n_damaged: .byte "DAMAGED SONG ",0
pd_n_none:    .byte "NO SAVED SONGS",0
pd_n_failed:  .byte "SAVE FAILED",0
pd_n_loading: .byte "LOADING SONG...",0
