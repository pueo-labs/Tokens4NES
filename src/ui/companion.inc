; =============================================================================
; Wait companion kit component (issue #81): Nib performs while a model works
; =============================================================================
; A 16x24 sprite character (six tiles) with one prop and one effect sprite.
; The consumer reports the step that is actually running with cp_set and one-
; shot model events with cp_react, calls cp_frame once per frame before its
; OAM DMA, and copies the one-line status with cp_put_status during vblank
; whenever cp_dirty is set. Nothing here touches the model, a mapper register
; or the PPU except through cp_put_status, so companion on and off produce the
; same tokens, pictures and audio decisions.
;
; Define before including:
;   CP_RAM   24 bytes of RAM (zero page or absolute) owned by the companion
;   CP_OAM   8 OAM entries (32 bytes) inside the page the consumer DMAs
;   CP_TILE  first sprite tile of src/ui/companion_chr.inc in the sprite table
;   CP_ATTR  sprite palette (0-3) for the character
;
; Call every routine from one thread (all from the NMI, or all from the main
; loop). Each routine clobbers A, X and Y.
;
;   cp_init         enable, write hidden OAM entries and clear the schedule
;   cp_start  A     seed the schedule for a new job (any byte the job derives)
;   cp_set    A,X,Y step (CP_S_*), numerator and denominator for the status;
;                   denominator 0 prints no numbers. Final steps (DONE, STOP)
;                   linger CP_LINGER frames, then the companion hides itself.
;   cp_react  A,X   one-shot pose (CP_R_*) for X frames, for a model event
;   cp_poke         acknowledge the player; shows on the next cp_frame
;   cp_frame        advance one frame; rewrite the eight OAM entries only when
;                   the pose or facing changes, and then set bit 7 of cp_vis.
;                   A consumer that DMAs only on change clears that bit when
;                   it copies the page (Midnight Desk); one that DMAs every
;                   frame can ignore it (Imagine).
;   cp_put_status   write CP_STATUS_LEN characters at the current PPU address
;
; Schedule: a slot lasts 32 beats of 9 frames (288 frames, 4.8 s). Slot k plays
; performance p = perm[(k + seed) & 7] from one of four seeded permutations of
; 0..7. Performances 0-5 are the current step's lead routine in three tempos
; and two facings; 6 and 7 are a humming interlude in two facings. A
; performance therefore recurs only 8 slots later: at least 7 whole slots
; (2,016 frames, 33.6 s) pass between the end of one showing and the start of
; the next, while a step continues. Step changes and model events switch the
; routine at once; they come from the model, not the schedule.
; =============================================================================

cp_on      = CP_RAM+0     ; 1 = companion enabled, 0 = no sprites and no status
cp_step    = CP_RAM+1     ; real step (CP_S_*), 0 = hidden
cp_num     = CP_RAM+2
cp_den     = CP_RAM+3
cp_seed    = CP_RAM+4
cp_fc      = CP_RAM+5     ; frame within beat, 0..8
cp_beat    = CP_RAM+6     ; beat within slot, 0..31
cp_slot    = CP_RAM+7     ; slot counter (wraps)
cp_routine = CP_RAM+8     ; routine on screen this frame (CP_R_*)
cp_rx      = CP_RAM+9
cp_rx_t    = CP_RAM+10
cp_linger  = CP_RAM+11
cp_dirty   = CP_RAM+12    ; 1 = status line changed since cp_put_status
cp_x       = CP_RAM+13    ; top-left of the 16x24 character on screen
cp_y       = CP_RAM+14
cp_vis     = CP_RAM+15    ; bit 0: OAM holds a visible character; bit 7: OAM changed
cp_t0      = CP_RAM+16    ; scratch: OAM Y of the next body row
cp_t1      = CP_RAM+17    ; scratch: left column X
cp_t2      = CP_RAM+18    ; scratch: right column X
cp_t3      = CP_RAM+19    ; scratch: sprite attribute
cp_pose    = CP_RAM+20    ; pose record offset on screen
cp_flip    = CP_RAM+21    ; 1 = facing left
cp_k       = CP_RAM+22    ; scratch
cp_base    = CP_RAM+23    ; scratch: OAM Y of the cap row

; Steps, named on the status line.
CP_S_HIDE   = 0
CP_S_READ   = 1
CP_S_THINK  = 2
CP_S_PLAN   = 3
CP_S_FETCH  = 4
CP_S_SKETCH = 5
CP_S_CHECK  = 6
CP_S_FIX    = 7
CP_S_SPEAK  = 8
CP_S_WRITE  = 9
CP_S_DONE   = 10          ; final steps from here on
CP_S_STOP   = 11

; Routines.
CP_R_THINK   = 0
CP_R_READ    = 1
CP_R_SKETCH  = 2
CP_R_RUMMAGE = 3
CP_R_MAGNIFY = 4
CP_R_ERASE   = 5
CP_R_HUM     = 6
CP_R_CHEER   = 7
CP_R_POKE    = 8

CP_BEAT       = 9
CP_LINGER     = 150
CP_POKE_TIME  = 40
CP_STATUS_LEN = 18

CP_RAM_SIZE = 24

cp_begin:

cp_init:
    lda #0
    ldx #CP_RAM_SIZE-1
@clr:
    sta CP_RAM,x
    dex
    bpl @clr
    lda #1
    sta cp_on
    sta cp_dirty
    lda #$FF
    sta cp_pose             ; nothing drawn yet
    ldx #28
@hide:
    sta CP_OAM,x            ; Y = $FF hides each of the eight entries
    dex
    dex
    dex
    dex
    bpl @hide
    rts

cp_start:
    sta cp_seed
    lda #0
    sta cp_slot
    sta cp_beat
    sta cp_fc
    sta cp_rx_t
    lda #$FF
    sta cp_pose
    rts

cp_set:
    cmp cp_step
    bne @change
    cpx cp_num
    bne @change
    cpy cp_den
    beq @same
@change:
    sta cp_step
    stx cp_num
    sty cp_den
    ldx #1
    stx cp_dirty
    ldx #$FF               ; redraw: the consumer may have moved the character
    stx cp_pose
    cmp #CP_S_DONE
    bcc @same
    lda #CP_LINGER
    sta cp_linger
    lda #0                  ; a final step ends any reaction at once
    sta cp_rx_t
@same:
    rts

cp_poke:
    lda cp_vis
    beq cp_ret
    lda #CP_R_POKE
    ldx #CP_POKE_TIME
cp_react:
    sta cp_rx
    stx cp_rx_t
cp_ret:
    rts

cp_frame:
    lda cp_on
    beq @hide
    lda cp_step
    beq @hide
    cmp #CP_S_DONE
    bcc @clock
    dec cp_linger
    bne @clock
    lda #0
    sta cp_step
    lda #1
    sta cp_dirty
@hide:
    lda cp_vis
    beq @done
    lda #0
    sta cp_vis
    lda #$FF
    sta cp_pose
    lda #$FF
    ldx #28
@off:
    sta CP_OAM,x
    dex
    dex
    dex
    dex
    bpl @off
@done:
    rts
@clock:
    inc cp_fc
    lda cp_fc
    cmp #CP_BEAT
    bcc @pick
    lda #0
    sta cp_fc
    inc cp_beat
    lda cp_beat
    cmp #32
    bcc @pick
    lda #0
    sta cp_beat
    inc cp_slot
@pick:
    lda cp_slot
    clc
    adc cp_seed
    and #7
    sta cp_k
    lda cp_seed
    and #$18
    ora cp_k
    tax
    lda cp_perm,x
    sta cp_k                ; performance 0..7
    and #1
    sta cp_t1               ; facing for this slot
    ldx cp_step
    lda cp_k
    cmp #6
    bcs @inter
    lsr
    tay                     ; tempo 0..2
    lda cp_lead,x
    jmp @have
@inter:
    and #1
    tay
    lda cp_inter,x
@have:
    sta cp_routine
    lda cp_beat
    cpy #2
    beq @key                ; tempo 2: a keyframe every beat
    lsr                     ; tempo 0: every two beats
    cpy #1
    bne @key
    lsr                     ; tempo 1: every four beats
@key:
    and #3
    sta cp_k
    lda cp_rx_t
    beq @route
    dec cp_rx_t
    lsr
    lsr
    lsr
    and #3
    sta cp_k
    ldy #2
    lda cp_rx
    sta cp_routine
@route:
    lda cp_routine          ; keyframe index = routine*12 + tempo*4 + k
    asl
    asl
    sta cp_t0
    asl
    adc cp_t0
    sta cp_t0
    tya
    asl
    asl
    adc cp_t0
    adc cp_k
    tax
    lda cp_keys,x
    cmp cp_pose
    bne @pose
    lda cp_t1
    cmp cp_flip
    bne @turn
    rts                     ; same pose and facing: OAM already holds it
@pose:
    sta cp_pose
@turn:
    lda cp_t1
    sta cp_flip
    ; fall through to draw

cp_draw:
    ldx cp_pose
    lda cp_poses+3,x        ; signed lift of the whole body
    clc
    adc cp_y
    sec
    sbc #1                  ; OAM Y is one line above the first drawn line
    sta cp_t0
    sta cp_base
    lda cp_flip
    beq @right
    lda #CP_ATTR | $40
    sta cp_t3
    lda cp_x
    sta cp_t2
    clc
    adc #8
    sta cp_t1
    jmp @rows
@right:
    lda #CP_ATTR
    sta cp_t3
    lda cp_x
    sta cp_t1
    clc
    adc #8
    sta cp_t2
@rows:
    ldy #8
    lda cp_poses+0,x
    jsr cp_row
    lda cp_poses+1,x
    jsr cp_row
    lda cp_poses+2,x
    jsr cp_row
    ldy #4
    lda cp_poses+4,x
    jsr cp_bit
    inx
    inx
    inx
    ldy #0
    lda cp_poses+4,x
    jsr cp_bit
    lda #$81               ; visible, and the consumer should DMA once
    sta cp_vis
    rts

; One 16x8 strip: A = left tile offset, Y = OAM offset (advanced by 8).
cp_row:
    clc
    adc #CP_TILE
    sta CP_OAM+1,y
    adc #1
    sta CP_OAM+5,y
    lda cp_t0
    sta CP_OAM,y
    sta CP_OAM+4,y
    adc #8
    sta cp_t0
    lda cp_t3
    sta CP_OAM+2,y
    sta CP_OAM+6,y
    lda cp_t1
    sta CP_OAM+3,y
    lda cp_t2
    sta CP_OAM+7,y
    tya
    adc #8
    tay
    rts

; A prop or effect tile ($FF hides it) at the record's dx, dy (X+5, X+6).
cp_bit:
    cmp #$FF
    bne @show
    sta CP_OAM,y
    rts
@show:
    clc
    adc #CP_TILE
    sta CP_OAM+1,y
    lda cp_t3
    sta CP_OAM+2,y
    lda cp_base
    clc
    adc cp_poses+6,x
    sta CP_OAM,y
    lda cp_flip
    beq @east
    lda cp_x                ; mirror about the body: x + 8 - dx
    clc
    adc #8
    sec
    sbc cp_poses+5,x
    sta CP_OAM+3,y
    rts
@east:
    lda cp_x
    clc
    adc cp_poses+5,x
    sta CP_OAM+3,y
    rts

; Status: a 10-character step word, then an optional prefix letter and n/m.
cp_put_status:
    lda #0
    sta cp_dirty
    lda #CP_STATUS_LEN
    sta cp_k
    lda cp_on
    beq @pad
    ldx cp_step
    beq @pad
    lda cp_word_at,x
    tax
    ldy #10
@word:
    lda cp_words,x
    sta $2007
    inx
    dey
    bne @word
    lda #CP_STATUS_LEN-10
    sta cp_k
    lda cp_den
    beq @pad
    ldx cp_step
    lda cp_prefix,x
    beq @num
    sta $2007
    dec cp_k
@num:
    lda cp_num
    jsr cp_digits
    lda #'/'
    sta $2007
    dec cp_k
    lda cp_den
    jsr cp_digits
@pad:
    lda #' '
@space:
    sta $2007
    dec cp_k
    bne @space
    rts

cp_digits:
    ldy #'0'
@tens:
    cmp #10
    bcc @ones
    sbc #10
    iny
    bne @tens
@ones:
    cpy #'0'
    beq @unit
    pha
    tya
    sta $2007
    dec cp_k
    pla
@unit:
    ora #'0'
    sta $2007
    dec cp_k
    rts

cp_end:

; ---- tables ------------------------------------------------------------------

cp_perm:
    .byte 0,6,3,1,7,4,2,5
    .byte 2,7,0,5,3,6,1,4
    .byte 4,1,6,2,5,0,7,3
    .byte 5,3,7,0,4,1,6,2

;          hide read  think plan  fetch sketch check fix  speak write done  stop
cp_lead:
    .byte 0,   1,    0,    2,    3,    2,     4,    5,   6,    2,    7,    5
cp_inter:
    .byte 0,   6,    6,    6,    6,    6,     6,    6,   0,    6,    7,    5
cp_prefix:
    .byte 0,   0,    'L',  0,    0,    0,     0,    0,   0,    0,    0,    0
cp_word_at:
    .repeat 12, I
    .byte I * 10
    .endrepeat
cp_words:
    .byte "          ", "READING   ", "THINKING  ", "PLANNING  "
    .byte "FETCHING  ", "SKETCHING ", "CHECKING  ", "FIXING    "
    .byte "SPEAKING  ", "WRITING   ", "DONE!     ", "STOPPED   "

; Pose records, 10 bytes: helm, face and body strip tiles, signed lift, then
; prop tile, dx, dy and effect tile, dx, dy relative to the cap row ($FF = none).
.if .not .definedmacro(cp_pose_rec)
.macro cp_pose_rec cap, face, body, lift, pt, px, py, ft, fx, fy
    .byte cap, face, body, <(lift), pt, <(px), <(py), ft, <(fx), <(fy)
.endmacro
.endif
CP_NONE = $FF
cp_poses:
P_STAND = * - cp_poses
    cp_pose_rec $00,$04,$0E, 0, CP_NONE,0,0, CP_NONE,0,0
P_BLINK = * - cp_poses
    cp_pose_rec $00,$06,$0E, 0, CP_NONE,0,0, CP_NONE,0,0
P_UP = * - cp_poses
    cp_pose_rec $00,$08,$0E, 0, CP_NONE,0,0, $22,13,-9
P_UP2 = * - cp_poses
    cp_pose_rec $02,$08,$0E, 0, CP_NONE,0,0, $22,14,-11
P_READ = * - cp_poses
    cp_pose_rec $00,$0A,$14, 0, $1C,4,17, CP_NONE,0,0
P_TURN = * - cp_poses
    cp_pose_rec $00,$06,$14, 0, $1C,4,16, CP_NONE,0,0
P_SKA = * - cp_poses
    cp_pose_rec $00,$0A,$10, 0, $1A,14,11, $1D,20,15
P_SKB = * - cp_poses
    cp_pose_rec $00,$0A,$10, 0, $1A,16,13, $1D,20,15
P_RUA = * - cp_poses
    cp_pose_rec $02,$0A,$18, 2, $21,14,14, CP_NONE,0,0
P_RUB = * - cp_poses
    cp_pose_rec $00,$08,$18, 2, $21,14,14, $1D,10,-10
P_MGA = * - cp_poses
    cp_pose_rec $00,$04,$10, 0, $1B,14,10, CP_NONE,0,0
P_MGB = * - cp_poses
    cp_pose_rec $00,$08,$10, 0, $1B,15,7, CP_NONE,0,0
P_ERA = * - cp_poses
    cp_pose_rec $00,$0A,$10, 0, $1E,14,13, $1D,20,15
P_ERB = * - cp_poses
    cp_pose_rec $00,$0A,$16, 0, $1E,16,14, $1D,20,15
P_HMA = * - cp_poses
    cp_pose_rec $00,$0C,$0E, 0, CP_NONE,0,0, $1F,14,-6
P_HMB = * - cp_poses
    cp_pose_rec $02,$0C,$16, 0, CP_NONE,0,0, $1F,16,-10
P_CHA = * - cp_poses
    cp_pose_rec $00,$06,$12, 0, CP_NONE,0,0, $20,-8,-4
P_CHB = * - cp_poses
    cp_pose_rec $02,$06,$12, -3, CP_NONE,0,0, $20,18,-6
P_POKE = * - cp_poses
    cp_pose_rec $02,$04,$12, -2, CP_NONE,0,0, $23,16,-3
P_WAVE = * - cp_poses
    cp_pose_rec $00,$06,$10, 0, CP_NONE,0,0, CP_NONE,0,0
.assert * - cp_poses < 256, error, "companion pose records must fit one index"

; Keyframes: routine-major, three tempos of four pose offsets each.
cp_keys:
    .byte P_UP,   P_UP2,  P_UP,   P_BLINK,  P_STAND, P_UP,   P_UP2,  P_UP2,  P_BLINK, P_STAND, P_UP,   P_STAND  ; think
    .byte P_READ, P_READ, P_TURN, P_READ,   P_READ,  P_TURN, P_READ, P_READ, P_READ,  P_UP,    P_READ, P_TURN   ; read
    .byte P_SKA,  P_SKB,  P_SKA,  P_SKB,    P_SKA,   P_SKA,  P_SKB,  P_UP,   P_SKB,   P_SKA,   P_SKB,  P_SKA    ; sketch
    .byte P_RUA,  P_RUB,  P_RUA,  P_RUB,    P_RUA,   P_RUA,  P_RUB,  P_STAND,P_RUB,   P_RUA,   P_RUB,  P_RUA    ; rummage
    .byte P_MGA,  P_MGB,  P_MGA,  P_MGB,    P_MGB,   P_MGB,  P_MGA,  P_BLINK,P_MGA,   P_UP,    P_MGB,  P_MGA    ; magnify
    .byte P_ERA,  P_ERB,  P_ERA,  P_ERB,    P_ERA,   P_ERA,  P_ERB,  P_STAND,P_ERB,   P_ERA,   P_BLINK,P_ERA    ; erase
    .byte P_HMA,  P_HMB,  P_HMA,  P_HMB,    P_HMB,   P_HMA,  P_HMB,  P_BLINK,P_HMA,   P_HMA,   P_HMB,  P_HMB    ; hum
    .byte P_CHA,  P_CHB,  P_CHA,  P_CHB,    P_CHB,   P_CHA,  P_BLINK,P_CHA,  P_CHA,   P_CHB,   P_CHB,  P_CHA    ; cheer
    .byte P_POKE, P_POKE, P_WAVE, P_WAVE,   P_POKE,  P_POKE, P_WAVE, P_WAVE, P_POKE,  P_POKE,  P_WAVE, P_WAVE   ; poke
