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
rule_id    = $61    ; low byte, see rule_hi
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
ui_mode    = $7B    ; for tests: 0 title, 1 bar, 2 picker, 3 keyboard, 4 page wait, 6 ending card, 7 rope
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
scene_now  = $8F
flake      = $90    ; snow or sparks, 8 x and 8 y
h_who      = $A0
h_noun     = $A1
note_i     = $A2
save_seq   = $A3
pad_rep    = $A4    ; frames a direction has been held
rule_hi    = $A5
r_slot     = $A6    ; person or place whose rows are being read
q_a        = $A7    ; the two nouns as asked, before one is tried alone
q_b        = $A8
view_place = $A9    ; place on screen: where the player is, or where the bell reached
lost       = $AA    ; 1 the save was lost, 2 an older one was used

; --- zero page, people walking in and out ---
walk_any   = $AB
w0         = $AC    ; scratch of its own: wait_frame draws walkers in the middle of other work
w1         = $AD
w2         = $AE
w_who      = $AF

; --- zero page, the rope ---
swing_t    = $B0    ; frames since the last pull
rg_gap     = $B1    ; the same, for telling groups apart. 255 before the first
rg_n       = $B2    ; groups so far
rg_total   = $B3    ; strokes so far
rg_col     = $B4    ; where the next mark goes
rg_kind    = $B5
rg_split   = $B6    ; 1 once the pause has been long enough to start a group

; --- zero page, letter board ---
rg_left    = $B9    ; ticks left before the town takes the peal as rung
bell_now   = $BA    ; pose the next NMI draws whole: 1 upright, 2 away, 3 back
rg_twice   = $BB    ; 1 when the flood was cried before
care_ans   = $BC    ; what the last typed line was answered with, 0 for nothing
kb_said    = $BD    ; 1 when the board has just said something where its buttons are

kb_warn    = $B8    ; 1 after START on an empty stone

; --- zero page, reading a typed line ---
care_or    = $C0    ; every class met
care_all   = $C1    ; 0 once a word was met that may not stand
care_mask  = $C2    ; the kinds of word that may stand
care_n     = $C3    ; entries read since the last frame
care_1     = $C4    ; class of the first word
mean_id    = $C8    ; the word that may have been meant, 0 for none
mean_at    = $C9
mean_n     = $CA

cut_n      = $CD    ; letters of the line that are on the stone so far
overheard  = $CE    ; 1 when an answer was said in company and does not say so itself
rg_edda    = $CB    ; where Edda was when the rope was pulled
rg_tick    = $CC    ; frames until the next light goes out

linebuf   = $05A0   ; 32 bytes
picks     = $05C0   ; 40 bytes
sugs      = $05E8   ; 3 noun or verb ids
kb_mask   = $05EC   ; 4 bytes
nouns_in  = $05F0   ; up to 3 nouns from a typed line

; --- saved state, one block. The night comes first, in the order of sim.rs ---
st        = $0600
st_flags  = st          ; 14
st_turn   = st+14
st_place  = st+15
st_last   = st+16       ; last person spoken to
st_rung   = st+17       ; turn at which the last peal lets people go
st_rings  = st+18       ; peals rung tonight
np_place  = st+20       ; four of each
np_trust  = st+24
np_alarm  = st+28
np_hold   = st+32
np_tool   = st+36
np_arg    = st+40
np_result = st+44       ; 0 did it, 1 held
np_seen   = st+48       ; place the player last saw them, 255 never
np_when   = st+52       ; and the turn
np_heard  = st+56       ; 4 x 5 bytes, one bit per noun
np_asked  = st+76       ; the same, for what this player asked them
st_close  = st+19       ; the ending being told, so a power cut resumes it
st_told   = st+96       ; one bit per rule, 64 bytes
st_live   = st+160      ; 1 while a night can be continued
mt_first  = st+161      ; kept from night to night
mt_ends   = st+161
mt_nights = st+162
mt_stone  = st+163      ; 23 characters and a zero
ST_SIZE   = 188

; --- more work memory ---
rg_groups = $0498       ; strokes in each group, 12
walk_dir  = $04A4       ; four of each: 0 still, 1 coming, 2 leaving
walk_off  = $04A8       ; pixels from their place in the picture
drawn     = $04AC       ; 1 if they are in the picture
toll_t    = $0713       ; frames the bell still has, falling
line      = $0720       ; typed line, 32
events    = $0740       ; 12
trace     = $074C       ; last deeds: turn, person, tool, arg, result. 8 rows
trace_at  = $0774
unknown   = $0778       ; the word nobody knows, 24
said_at   = $0790       ; for tests: the last ten messages shown, where each
said      = $0791       ; one starts in the cartridge: low, high, bank

; --- battery memory ---
SLOT_A = $6000
SLOT_B = $6100
KEPT   = $6200          ; "BELL" once anything has been saved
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
; Call code in the far bank.
.macro far label
    jsr map_far
    jsr label
.endmacro
