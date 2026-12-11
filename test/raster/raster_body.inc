; =============================================================================
; Stroke rasterizer bench harness: fixed-bank body (test glue, never in a ROM)
; =============================================================================
; Runs ONE stroke program that the host writes into PRG-RAM bank 0 at RS_PROG,
; in the Rust NES emulator (`tokens4nes-cli raster-bench`). Rendering and NMI
; are on for the whole job, as on a cartridge that keeps a wait companion
; moving. ZP_PHASE tells the emulator's per-phase cycle counters what runs:
;   1 = rs_draw (decode + lines), 2 = rs_finish (dedup + CHR + map),
;   3 = upload wait in the main thread; NMI time is counted as phase | 8.
; The NMI handler does OAM DMA every frame and, while an upload is active,
; copies RS_K units of 16 bytes (one CHR tile, or one 16-cell nametable row)
; to the PPU, then restores scroll. The drawing area is nametable columns
; 8..23, rows 7..22 of $2000.
; Results (PRG-RAM): $6080 final tiles, $6081 overflow, $6082 drawing tiles
; allocated, $6083 upload frames, $6084 RS_K (host input), $6085..$6088 NMI
; frame counter at draw start, finish start, upload start and end, $7FFF = $A5.
; =============================================================================

.include "src/zp_defs.inc"
.include "src/nes_hw.inc"

.ifdef USE_MMC5
    .include "src/mapper_mmc5.inc"
.else
    .include "src/mapper_sxrom.inc"
.endif

.include "test/raster/stroke_raster.inc"

RB_TILES  = $6080
RB_OVF    = $6081
RB_DRAWN  = $6082
RB_FRAMES = $6083
RB_K      = $6084
RB_F_DRAW = $6085                   ; NMI frame counter at draw start
RB_F_FINISH = $6086                 ; ... at finish start
RB_F_UPLOAD = $6087                 ; ... at upload start
RB_F_END  = $6088                   ; ... at upload end
RB_DONE   = $7FFF

UP_ACT    = $E0
UP_SRC    = $E1                     ; 2 B
UP_DST    = $E3                     ; 2 B (lo, hi)
UP_STRIDE = $E5
UP_CNT    = $E6
UP_STAGE  = $E7
NMI_FRAMES = $E8
UP_K      = $E9
UP_START  = $EA

NT_AREA   = $2000 + 7 * 32 + 8

irq_handler:
    rti

reset_handler:
    sei
    cld
    ldx #$FF
    txs
    inx
    stx PPUCTRL
    stx PPUMASK
    bit PPUSTATUS
    jsr mapper_init
:   bit PPUSTATUS
    bpl :-
:   bit PPUSTATUS
    bpl :-
    ; Sprites off screen, blank tile 0, clear nametable 0 (setup, not timed).
    lda #$FF
    ldx #0
:   sta $0200,x
    inx
    bne :-
    lda PPUSTATUS
    lda #$00
    sta PPUADDR
    sta PPUADDR
    ldx #16
:   sta PPUDATA
    dex
    bne :-
    lda #$20
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldy #4
:   sta PPUDATA
    inx
    bne :-
    dey
    bne :-
    sta UP_ACT
    sta NMI_FRAMES
    lda RB_K
    bne :+
    lda #1
:   sta UP_K
    lda #$80
    sta PPUCTRL                     ; NMI on, BG patterns at $0000
    lda #$18
    sta PPUMASK                     ; BG and sprites on

    lda NMI_FRAMES
    sta RB_F_DRAW
    lda #1
    sta ZP_PHASE
    jsr rs_draw
    lda NMI_FRAMES
    sta RB_F_FINISH
    lda #2
    sta ZP_PHASE
    jsr rs_finish
    lda NMI_FRAMES
    sta RB_F_UPLOAD
    lda #3
    sta ZP_PHASE
    lda #16
    sta UP_STRIDE
    lda #0
    sta UP_STAGE
    lda #<(RS_CHR + 16)
    sta UP_SRC
    lda #>(RS_CHR + 16)
    sta UP_SRC+1
    lda #$10
    sta UP_DST
    lda #$00
    sta UP_DST+1
    lda RS_OUTN
    sta UP_CNT
    bne :+
    jsr up_stage_nt
:   lda NMI_FRAMES
    sta UP_START
    lda #1
    sta UP_ACT
:   lda UP_ACT
    bne :-
    lda #0
    sta ZP_PHASE
    lda NMI_FRAMES
    sec
    sbc UP_START
    sta RB_FRAMES
    lda NMI_FRAMES
    sta RB_F_END
    lda RS_OUTN
    sta RB_TILES
    lda RS_OVF
    sta RB_OVF
    lda RS_NEXT
    sec
    sbc #1
    sta RB_DRAWN
    lda #$A5
    sta RB_DONE
    lda #$FF
    sta ZP_DIAG_SIG
@hang:
    jmp @hang

; Switch the upload to the 16 nametable rows. Clobbers A.
up_stage_nt:
    lda #<RS_MAP
    sta UP_SRC
    lda #>RS_MAP
    sta UP_SRC+1
    lda #<NT_AREA
    sta UP_DST
    lda #>NT_AREA
    sta UP_DST+1
    lda #32
    sta UP_STRIDE
    lda #16
    sta UP_CNT
    lda #1
    sta UP_STAGE
    rts

nmi_handler:
    pha
    txa
    pha
    tya
    pha
    lda ZP_PHASE
    pha
    ora #8
    sta ZP_PHASE
    lda #0
    sta OAMADDR
    lda #$02
    sta OAMDMA
    lda UP_ACT
    bne @upload
    jmp @scroll
@upload:
    bit PPUSTATUS
    ldx UP_K
@unit:
    lda UP_DST+1
    sta PPUADDR
    lda UP_DST
    sta PPUADDR
    ldy #0
.repeat 16
    lda (UP_SRC),y
    sta PPUDATA
    iny
.endrepeat
    lda UP_SRC
    clc
    adc #16
    sta UP_SRC
    bcc :+
    inc UP_SRC+1
:   lda UP_DST
    clc
    adc UP_STRIDE
    sta UP_DST
    bcc :+
    inc UP_DST+1
:   dec UP_CNT
    bne @more
    lda UP_STAGE
    bne @finished
    jsr up_stage_nt
@more:
    dex
    beq @scroll
    jmp @unit
@finished:
    lda #0
    sta UP_ACT
@scroll:
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$80
    sta PPUCTRL
    inc NMI_FRAMES
    pla
    sta ZP_PHASE
    pla
    tay
    pla
    tax
    pla
    rti
