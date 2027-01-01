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
fade_keep  = $2E
ring_keep  = $2F    ; 1 holds the ring open while its text is read

; --- zero page, sound (see audio.inc) ---
au0 = $30       ; $30-$4F

; --- zero page, game ---
cmd_verb   = $50    ; the one command both input paths fill in
cmd_who    = $51    ; person 1-4, or 0 for whoever is here
cmd_a      = $52    ; noun ids
cmd_b      = $53
bar_cur    = $54
pick_cur   = $55
pick_n     = $56
pick_top   = $57
cur_row    = $58
cur_col    = $59
txt        = $5A    ; 2 bytes, text being shown
txt_bank   = $5C
speaker    = $5D
face_now   = $5E    ; portrait in pattern memory, $FF none
rule       = $5F    ; 2 bytes
rule_id    = $61
mind       = $62    ; townsperson whose turn it is
m_tool     = $63
m_arg      = $64
habit      = $65    ; 2 bytes
ev_n       = $67
prefix     = $68    ; 0 none, 1 again, 2 heard
line_len   = $69
kb_cur     = $6A
kb_mode    = $6B    ; 0 command, 1 line for the stone
sug_n      = $6C
word_at    = $6D
tmp_flag   = $6E
busy       = $6F    ; 1 while the cartridge is talking, 0 when it wants input
mouth      = $70
ending     = $71
place_shown = $72
ext        = $73
dict       = $74    ; 2 bytes
noun_n     = $76
saw_ask    = $77
toll_wait  = $78    ; title: wraps of hold_t until the next toll
crc        = $79    ; 2 bytes
ui_mode    = $7B    ; for tests: 0 title, 1 bar, 2 picker, 3 keyboard, 4 page wait, 5 sure, 6 ending card
pressed    = $7C
people_n   = $7D
tolled     = $7E
save_ok    = $7F
msg_lo     = $80
turns_left = $81
title_sel  = $82
k0         = $83
k1         = $84
k2         = $85
k3         = $86
bank_save  = $87
word_len   = $88
hold_t     = $89
r_gain     = $8A
r_act      = $8B
r_set      = $8C    ; 2 bytes
new_fact   = $8E
scene_now  = $8F
flake      = $90    ; snow or sparks, 8 x and 8 y
h_who      = $A0
h_noun     = $A1
note_i     = $A2
save_seq   = $A3
pad_rep    = $A4    ; frames a direction has been held
pick_gap   = $A5    ; 1 when a word list is short enough for a blank row between

linebuf   = $05A0   ; 32 bytes
picks     = $05C0   ; 40 bytes
sugs      = $05E8   ; 3 noun or verb ids
kb_mask   = $05EC   ; 4 bytes
nouns_in  = $05F0   ; up to 3 nouns from a typed line

; --- saved state, one 128 byte block ---
st        = $0600
st_flags  = st          ; 12
st_turn   = st+12
st_place  = st+13
st_last   = st+14       ; last person spoken to
st_rung   = st+15
np_place  = st+16       ; four of each
np_trust  = st+20
np_alarm  = st+24
np_hold   = st+28
np_tool   = st+32
np_arg    = st+36
np_result = st+40       ; 0 did it, 1 held, 2 refused
np_seen   = st+44
np_heard  = st+48       ; 4 x 5 bytes, one bit per noun
st_told   = st+68       ; one bit per rule, 32 bytes
st_live   = st+100      ; 1 while a night can be continued
mt_first  = st+101      ; kept from night to night
mt_ends   = st+101
mt_nights = st+102
mt_stone  = st+103      ; 23 characters and a zero
ST_SIZE   = 128

line      = $0680       ; typed line, 32
events    = $06A0       ; 12
trace     = $06AC       ; last deeds: turn, person, tool, arg, result. 8 rows
trace_at  = $06D4
unknown   = $06D8       ; the word nobody knows, 24

; --- battery memory ---
SLOT_A = $6000
SLOT_B = $6100
SLOT_DATA = 8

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
