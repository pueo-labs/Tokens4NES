; =============================================================================
; Reset, NMI, VRAM queue, picture loading and the raster water.
;
; The NMI owns the display. It sends OAM and queued bytes, runs the sound,
; reads the pad, then waits for sprite 0 and times the split below the picture.
; The main thread can never make the picture tear, however long a turn takes.
;
; Raster water: on every water line the NMI writes a full scroll position
; (2006, 2005, 2005, 2006), so the line can come from any line of either
; nametable. Reading lines upward gives a true mirror image of the town without
; one extra tile, a sine table bends it, and a ring that spreads from the bank
; switches lines to the second nametable, where the drowned street is.
; =============================================================================

reset:
    sei
    cld
    ldx #$FF
    txs
    lda #0
    sta PPUCTRL
    sta PPUMASK
    sta $4010
    lda #$40
    sta $4017
    ; MMC1 powers on in an unknown state: reset, then 8K CHR, last bank fixed,
    ; horizontal mirroring, CHR bank 0 (also PRG A18 = 0), PRG bank 0.
    lda #$80
    sta $8000
    lda #$0F
    ldx #5
@ctl:
    sta $8000
    lsr a
    dex
    bne @ctl
    lda #0
    ldx #5
@chr0:
    sta $A000
    dex
    bne @chr0
    ldx #5
@chr1:
    sta $C000
    dex
    bne @chr1
    jsr setbank
    bit PPUSTATUS
@v1:
    bit PPUSTATUS
    bpl @v1
@v2:
    bit PPUSTATUS
    bpl @v2
    lda #0
    tax
@ram:
    sta $00,x
    sta $0300,x
    sta $0400,x
    sta $0500,x
    sta $0600,x
    sta $0700,x
    inx
    bne @ram
    jsr hide_sprites
    lda #$FF
    sta pad_now             ; a button held through power-on is not a press
    lda #4
    sta fade
    jsr audio_reset
    lda #$88
    sta PPUCTRL
    jmp main

irq:
    rti

; A = PRG bank. Battery RAM stays write protected except while saving.
setbank:
    sta cur_bank
    ora #$10
setbank_raw:
    sta $E000
    lsr a
    sta $E000
    lsr a
    sta $E000
    lsr a
    sta $E000
    lsr a
    sta $E000
    rts

hide_sprites:
    lda #$F8
    ldx #0
@o:
    sta OAM,x
    inx
    bne @o
    rts

; Wait for the next frame. Counts a lag frame if we were late.
wait_frame:
    lda walk_any
    beq @now
    jsr walk_step
@now:
    lda frame
    cmp seen_frame
    beq @wait
    lda render_on
    beq @wait
    inc lag
@wait:
    lda frame
    cmp seen_frame
    beq @wait
    sta seen_frame
    rts

; Collect pad presses since the last call into A and pad_hold.
take_pad:
    lda pad_edge
    ldx #0
    stx pad_edge
    sta pad_hold
    lda pad_hold
    rts

; -----------------------------------------------------------------------------
nmi:
    pha
    txa
    pha
    tya
    pha
    lda render_on
    bne @video
    jmp @quiet
@video:
    lda #0
    sta OAMADDR
    lda #>OAM
    sta OAMDMA
    bit PPUSTATUS
    lda pal_dirty
    beq @queue
    lda #$3F
    sta ADDR
    ldx #0
    stx ADDR
@pal:
    lda pal_now,x
    sta DATA
    lda pal_now+1,x
    sta DATA
    inx
    inx
    cpx #32
    bne @pal
    lda #0
    sta pal_dirty
    beq @sent
@queue:
    ; A new pose of the bell goes up in one frame. Only rope.inc asks for one,
    ; and its bank is mapped while it waits for this.
    lda bell_now
    beq @text
    jsr bell_pose
    jmp @sent
@text:
    lda q_ready
    beq @sent
    ldx #0
@entry:
    lda queue,x
    beq @qdone
    sta ADDR
    lda queue+1,x
    sta ADDR
    ldy queue+2,x
    inx
    inx
    inx
    tya                     ; two bytes a turn, so an odd count sends one first
    lsr a
    tay
    bcc @pair
    lda queue,x
    sta DATA
    inx
    cpy #0
    beq @entry
@pair:
    lda queue,x
    sta DATA
    lda queue+1,x
    sta DATA
    inx
    inx
    dey
    bne @pair
    beq @entry
@qdone:
    lda #0
    sta q_ready
    sta q_len
@sent:
    lda #0
    sta ADDR
    sta ADDR
    sta SCROLL
    sta SCROLL
    lda #$88
    sta PPUCTRL
    lda mask_now
    sta PPUMASK
    inc frame
    jsr audio_tick
    jsr read_pad
    lda raster
    beq @out
    cmp #2
    beq @water
    jsr split_text
    jmp @out
@water:
    jsr ring_step
    jsr water
@out:
    pla
    tay
    pla
    tax
    pla
    rti
@quiet:
    inc frame
    jsr audio_tick
    jsr read_pad
    jmp @out

read_pad:
    lda pad_now
    sta pad_old
    ldx #1
    stx PAD1
    dex
    stx PAD1
    ldx #8
@bit:
    lda PAD1
    and #3                  ; standard pad or the expansion port pad
    cmp #1
    rol pad_now
    dex
    bne @bit
    lda pad_old
    eor #$FF
    and pad_now
    ora pad_edge
    sta pad_edge
    ; A held direction repeats, so the letter board is quick to cross.
    lda pad_now
    and #$0F
    bne @held
    sta pad_rep
    rts
@held:
    inc pad_rep
    ldx pad_rep
    cpx #20
    bne @r
    ora pad_edge
    sta pad_edge
    lda #14
    sta pad_rep
@r:
    rts

; Wait for sprite 0. Carry set if it never came, so nothing can hang here.
sprite0:
@clear:
    ldy #0
@c:
    bit PPUSTATUS
    bvc @armed
    dey
    bne @c
    inc n0
    lda n0
    cmp #2
    bcc @c
@armed:
    ldx #0
    ldy #3
@poll:
    bit PPUSTATUS
    bvs @hit
    bit PPUSTATUS
    bvs @hit
    bit PPUSTATUS
    bvs @hit
    dex
    bne @poll
    dey
    bne @poll
    inc sync_miss
    sec
    rts
@hit:
    clc
    rts

; Show the picture from pattern page 0, then the text area from page 1.
split_text:
    lda #0
    sta n0
    jsr sprite0
    ldx #19
@d:
    dex
    bne @d
    lda #$98
    sta PPUCTRL
    rts

; -----------------------------------------------------------------------------
; Raster water. Times are CPU cycles. One line is 113 2/3.
; -----------------------------------------------------------------------------
.align 128
water:
    inc wave_t
    lda #0
    sta n0
    sta line_frac
    sta sxp
    jsr sprite0
    bcc @go
    rts
@go:
    nop
    nop
    ldx mask_now
    txa
    ora #$80                ; the water dims red and green
    sta PPUMASK
    ldx #0
@line:
    lda amp_tab,x           ; 4
    sta sxp+1               ; 3
    lda phase_tab,x         ; 4
    clc                     ; 2
    adc wave_t              ; 3
    tay                     ; 2
    lda nt_tab,x            ; 4
    sta ADDR                ; 4
    lda src_tab,x           ; 4
    clc                     ; 2
    adc wave_y,y            ; 4
    sta SCROLL              ; 4
    and #$38                ; 2
    asl a                   ; 2
    asl a                   ; 2
    sta rtmp                ; 3
    lda (sxp),y             ; 5
    tay                     ; 2
    lsr a                   ; 6
    lsr a
    lsr a
    ora rtmp                ; 3
    pha                     ; 7
    pla
    pha                     ; 7
    pla
    nop                     ; 6
    nop
    nop
    sty SCROLL              ; 4
    sta ADDR                ; 4, lands in horizontal blank
    lda line_frac           ; 3
    clc                     ; 2
    adc #171                ; 2
    sta line_frac           ; 3
    bcs @third              ; 2 2/3 on average
@third:
    inx                     ; 2
    cpx water_n             ; 3
    bne @line               ; 3
    ; Back to an unbent picture below the water.
    lda #0
    sta ADDR
    lda exit_y
    sta SCROLL
    ldx #12
@d:
    dex
    bne @d
    nop
    ldy #0
    ldx exit_ctrl
    lda exit_lo
    sty SCROLL
    sta ADDR
    stx PPUCTRL
    lda mask_now
    sta PPUMASK
    rts
.assert >@line = >@third, error, "water loop crosses a page"

; Move the ring one line. Lines inside it read the drowned picture.
ring_step:
    lda ring_state
    bne @live
    rts
@live:
    cmp #2
    bne @move
    lda ring_keep
    bne @r
    dec ring_hold
    bne @r
    lda #3
    sta ring_state
    lda #0
    sta ring_i
@r:
    rts
@move:
    ldx ring_i
    cpx water_n
    bcs @swell
    ldy #8
    cmp #1
    beq @set
    ldy #0
@set:
    tya
    sta nt_tab,x
@swell:
    ; Crest a few lines ahead, calm water behind.
    txa
    clc
    adc #3
    tax
    cpx water_n
    bcs @calm
    lda amp_base,x
    clc
    adc #>wave_x+3
    sta amp_tab,x
@calm:
    txa
    sec
    sbc #10
    bcc @next
    tax
    cpx water_n
    bcs @next
    lda amp_base,x
    clc
    adc #>wave_x
    sta amp_tab,x
@next:
    inc ring_i
    lda ring_i
    sec
    sbc #8
    cmp water_n
    bcc @same
    lda ring_i
    cmp #8
    bcc @same
    lda ring_state
    cmp #1
    bne @done
    lda #2
    sta ring_state
    lda #210
    sta ring_hold
@same:
    rts
@done:
    lda #0
    sta ring_state
    rts

; Start the ring from the bank. Safe to call while one is open.
ring_open:
    lda raster
    cmp #2
    bne @no
    lda ring_state
    bne @no
    sta ring_i
    lda #1
    sta ring_state
@no:
    rts

; -----------------------------------------------------------------------------
; Load picture X with rendering off. Leaves the screen dark; call fade_in.
load_scene:
    stx t7
    lda #0
    sta render_on
    sta PPUMASK
    sta ring_state
    sta q_len
    sta q_ready
    sta raster
    sta walk_any
    jsr hide_sprites
    ldx t7
    lda scene_bank,x
    jsr setbank
    ldx t7
    lda scene_lo,x
    sta p0
    lda scene_hi,x
    sta p0+1
    at $0000
    ldx #16
    jsr copy_pages
    at $2000
    ldx #4
    jsr copy_pages
    ldx t7
    lda scene_water,x
    beq @dry
    at $2800
    ldx #4
    jsr copy_pages
@dry:
    ; Palette: 16 background bytes per picture, shared sprite colors.
    lda t7
    asl a
    asl a
    asl a
    asl a
    tax
    ldy #0
@pal:
    lda scene_pal,x
    sta pal_want,y
    lda sprite_pal,y
    sta pal_want+16,y
    inx
    iny
    cpy #16
    bne @pal
    ldx t7
    lda scene_water,x
    beq @flat
    jsr water_setup
@flat:
    lda #4
    sta fade
    jmp apply_fade

; Load the text, interface and sprite page. Rendering must be off.
load_ui:
    lda #ui_bank
    jsr setbank
    ptr16 p0, ui_addr
    at $1000
    ldx #16
copy_pages:
    ldy #0
@b:
    lda (p0),y
    sta DATA
    iny
    bne @b
    inc p0+1
    dex
    bne @b
    rts

; A = first water line, X = picture.
water_setup:
    sta t0
    lda scene_lines,x
    sta water_n
    clc
    adc t0
    sta exit_y
    and #$38
    asl a
    asl a
    sta exit_lo
    ldx #0
@l:
    dec t0
    lda t0
    sta src_tab,x
    lda #0
    sta nt_tab,x
    lda amp_base,x
    clc
    adc #>wave_x
    sta amp_tab,x
    inx
    cpx water_n
    bne @l
    rts

; Turn the display on with raster mode A and sprite 0 at line Y.
show:
    sta raster
    dey                     ; OAM holds the line above the sprite
    sty OAM
    lda #S_DOT
    sta OAM+1
    lda #$20
    sta OAM+2
    lda #240
    sta OAM+3
    lda #$1E
    sta mask_now
    lda #0
    sta pad_edge
    jsr sync_nmi
    sta seen_frame          ; the dark while a picture loads is not a late frame
    lda #1
    sta render_on
    rts

sync_nmi:
    lda frame
@w:
    cmp frame
    beq @w
    lda frame
    rts

; Derive pal_now from pal_want and fade.
apply_fade:
    lda fade
    asl a
    asl a
    asl a
    asl a
    sta t0
    ldx #31
@c:
    lda pal_want,x
    cmp #$0F
    beq @put
    sec
    sbc t0
    bcs @put
    lda #$0F
@put:
    sta pal_now,x
    dex
    bpl @c
    lda #1
    sta pal_dirty
    rts

fade_in:
@step:
    lda fade
    beq @r
    dec fade
    jsr apply_fade
    lda #5
    jsr wait_frames
    jmp @step
@r:
    rts

fade_out:
@step:
    lda fade
    cmp #4
    bcs @r
    inc fade
    jsr apply_fade
    lda #4
    jsr wait_frames
    jmp @step
@r:
    rts

; A = frames to wait.
wait_frames:
    sta t6
@w:
    jsr wait_frame
    dec t6
    bne @w
    rts

.align 256
wave_x:
    .incbin "tables/wave_x.bin"
wave_y:
    .incbin "tables/wave_y.bin"
phase_tab:
    .incbin "tables/phase.bin"
amp_base:
    .incbin "tables/amp.bin"
.include "tables/scenes.inc"
