; Registers, memory map and macros for The Bell Below cartridge.
PPUCTRL   = $2000
PPUMASK   = $2001
PPUSTATUS = $2002
OAMADDR   = $2003
SCROLL    = $2005
ADDR      = $2006
DATA      = $2007
OAMDMA    = $4014
PAD1      = $4016

BTN_A      = $80
BTN_B      = $40
BTN_SELECT = $20
BTN_START  = $10
BTN_UP     = $08
BTN_DOWN   = $04
BTN_LEFT   = $02
BTN_RIGHT  = $01

; --- zero page, main thread ---
t0 = $00
t1 = $01
t2 = $02
t3 = $03
t4 = $04
t5 = $05
t6 = $06
t7 = $07
p0 = $08        ; pointers
p1 = $0A
p2 = $0C
seen_frame = $0E
cur_bank   = $0F

; --- zero page, NMI and display ---
frame      = $10
render_on  = $11    ; 0 while the main thread owns the PPU
mask_now   = $12
raster     = $13    ; 0 plain, 1 picture over text, 2 water
q_len      = $14
q_ready    = $15
pal_dirty  = $16
pad_now    = $17
pad_old    = $18
pad_edge   = $19    ; gathered until the main thread reads it
pad_hold   = $1A
wave_t     = $1B
line_frac  = $1C
water_n    = $1D    ; raster lines in the water
exit_y     = $1E    ; picture line shown after the water
exit_lo    = $1F
exit_ctrl  = $20
sxp        = $21    ; 2 bytes, low stays 0
rtmp       = $23
ring_state = $24    ; 0 idle, 1 opening, 2 held, 3 closing
ring_i     = $25
ring_hold  = $26
sync_miss  = $27    ; frames where sprite 0 never hit
n0         = $28
n1         = $29
n2         = $2A
n3         = $2B
fade       = $2C    ; 0 full brightness .. 4 black
lag        = $2D    ; frames the main thread missed, for tests
late_nmi   = $2E

; --- zero page, sound (see audio.inc) ---
au0 = $30       ; $30-$4F

; --- zero page, game (see game.inc) ---
g0 = $50        ; $50-$FF

OAM     = $0200
queue   = $0300     ; VRAM queue: hi, lo, count, bytes ... then 0
amp_tab = $0400     ; high byte of the sine page for each water line
nt_tab  = $0458     ; 0 or 8: which picture each water line reads
src_tab = $0500     ; picture line each water line reads
pal_want = $0560    ; 32 bytes
pal_now  = $0580    ; 32 bytes

.macro at where
    bit PPUSTATUS
    lda #>(where)
    sta ADDR
    lda #<(where)
    sta ADDR
.endmacro
.macro ptr16 dst, addr
    lda #<(addr)
    sta dst
    lda #>(addr)
    sta dst+1
.endmacro
