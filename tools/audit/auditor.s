; =============================================================================
; Tokens4NES Language-Rule & Hardware-Honesty Auditor (100% 6502 Assembly)
; =============================================================================
; Runs natively under sim65 using paravirtualized host file I/O ($FFF4-$FFF9),
; with zero cc65 C runtime library linked.
;
; Usage:
;   sim65 auditor.sim <manifest_file>
;
; Manifest format (one entry per line, LF or CRLF):
;   SRC <relative_path>   - file under src/ to inspect (extension + content)
;   GIT <relative_path>   - git-tracked path (rejects weights/ROM binaries)
;
; Enforced rules:
;   [R1] Every SRC file must end with .s or .inc (no .c, .h, .o, .lib).
;   [R2] No cc65 C runtime imports (.import / .importzp of runtime symbols).
;   [R3] Any .incbin must reference only generated converter output (tables/).
;   [R4] No accesses to non-period coprocessor/FPGA register ranges:
;        $4100-$4FFF, $5131-$51FF, $5207-$5BFF (comments after ';' ignored).
;   [R5] No git-tracked weight or ROM binaries (.bin, .pt, .gguf, .nes,
;        .fds, .rom, .unf, .dsk, .safetensors).
;
; Exit code:
;   0 = PASS (0 violations)
;   1 = FAIL (1 or more violations, or bad usage / I/O error)
; =============================================================================

.setcpu "6502"

; sim65 paravirtualization hooks (verified from cc65/src/sim65/paravirt.c)
PV_OPEN  = $FFF4
PV_CLOSE = $FFF5
PV_READ  = $FFF6
PV_WRITE = $FFF7
PV_ARGS  = $FFF8
PV_EXIT  = $FFF9

O_RDONLY = $0001
FD_STDOUT = $0001
FD_STDERR = $0002

; =============================================================================
; 12-byte sim65 header
; =============================================================================
.segment "SIMHDR"
    .byte $73, $69, $6D, $36, $35   ; "sim65"
    .byte $02                       ; header version 2
    .byte $00                       ; CPU_6502
    .byte <pv_sp                    ; SPAddr in zero page
    .word $0200                     ; load address
    .word start                     ; reset/entry address

; =============================================================================
; Zero Page
; =============================================================================
.segment "ZEROPAGE"
pv_sp:      .res 2                  ; paravirt software stack pointer
argv_ptr:   .res 2                  ; pointer to argv[] array
man_fd:     .res 2                  ; manifest file descriptor
src_fd:     .res 2                  ; source file descriptor
ptr0:       .res 2                  ; general pointer 0
ptr1:       .res 2                  ; general pointer 1
tmp0:       .res 1
tmp1:       .res 1
tmp2:       .res 1
tmp3:       .res 1
hex_hi:     .res 1
hex_lo:     .res 1
viol_cnt:   .res 2                  ; 16-bit violation counter
files_cnt:  .res 2                  ; 16-bit scanned source file count
line_len:   .res 1                  ; length of current line (0..255)
code_len:   .res 1                  ; length of line before ';' comment
man_eof:    .res 1
src_eof:    .res 1
man_pos:    .res 2
man_end:    .res 2
src_pos:    .res 2
src_end:    .res 2

; =============================================================================
; BSS Buffers
; =============================================================================
.segment "BSS"
man_buf:    .res 1024               ; manifest read buffer
src_buf:    .res 1024               ; source file read buffer
line_buf:   .res 256                ; current raw line (NUL-terminated)
low_buf:    .res 256                ; lowercased code portion (before ';')
path_buf:   .res 256                ; current path being audited

; =============================================================================
; Code
; =============================================================================
.segment "CODE"

start:
    ldx #$FF
    txs

    ; Initialize paravirt software stack at $EC00 (below $F000)
    lda #$00
    sta pv_sp
    lda #$EC
    sta pv_sp+1

    ; Zero counters
    lda #0
    sta viol_cnt
    sta viol_cnt+1
    sta files_cnt
    sta files_cnt+1

    ; Fetch command-line arguments: PVArgs(&argv_ptr) -> argc in A:X
    lda #<argv_ptr
    ldx #>argv_ptr
    jsr PV_ARGS
    ; Need argc >= 2 (program name + manifest path)
    cpx #0
    bne @have_args
    cmp #2
    bcs @have_args
    lda #<msg_usage
    ldx #>msg_usage
    jsr print_stderr_z
    lda #1
    jsr PV_EXIT

@have_args:
    ; argv[1] is at (argv_ptr)+2 .. (argv_ptr)+3
    ldy #2
    lda (argv_ptr),y
    sta ptr0
    iny
    lda (argv_ptr),y
    sta ptr0+1

    ; Open manifest file (O_RDONLY)
    jsr pv_open_ro
    cpx #$FF
    bne @man_ok
    cmp #$FF
    bne @man_ok
    lda #<msg_open_man
    ldx #>msg_open_man
    jsr print_stderr_z
    lda #1
    jsr PV_EXIT

@man_ok:
    sta man_fd
    stx man_fd+1
    lda #0
    sta man_eof
    sta man_pos
    sta man_pos+1
    sta man_end
    sta man_end+1

    ; Read manifest line by line
@man_loop:
    jsr read_man_line
    bcc @man_done
    lda line_len
    beq @man_loop

    ; Dispatch on "SRC " or "GIT "
    lda line_buf
    cmp #'S'
    bne @check_git
    lda line_buf+1
    cmp #'R'
    bne @check_git
    lda line_buf+2
    cmp #'C'
    bne @check_git
    lda line_buf+3
    cmp #' '
    bne @check_git
    jsr copy_path_from_4
    jsr audit_src_file
    jmp @man_loop

@check_git:
    lda line_buf
    cmp #'G'
    bne @man_loop
    lda line_buf+1
    cmp #'I'
    bne @man_loop
    lda line_buf+2
    cmp #'T'
    bne @man_loop
    lda line_buf+3
    cmp #' '
    bne @man_loop
    jsr copy_path_from_4
    jsr audit_git_path
    jmp @man_loop

@man_done:
    lda man_fd
    ldx man_fd+1
    jsr PV_CLOSE

    ; Check violation count
    lda viol_cnt
    ora viol_cnt+1
    bne @failed

    lda #<msg_pass
    ldx #>msg_pass
    jsr print_stdout_z
    lda #0
    jsr PV_EXIT

@failed:
    lda #<msg_fail
    ldx #>msg_fail
    jsr print_stderr_z
    lda #1
    jsr PV_EXIT

; -----------------------------------------------------------------------------
; Copy line_buf[4..] into path_buf (NUL-terminated)
; -----------------------------------------------------------------------------
copy_path_from_4:
    ldx #4
    ldy #0
@cp:
    lda line_buf,x
    sta path_buf,y
    beq @done
    inx
    iny
    cpy #254
    bne @cp
    lda #0
    sta path_buf,y
@done:
    rts

; -----------------------------------------------------------------------------
; Rule 5: Audit a git-tracked path (reject weights/ROM binaries)
; -----------------------------------------------------------------------------
audit_git_path:
    jsr lowercase_path_to_low
    ; Reject forbidden binary extensions
    lda #<ext_bin
    ldx #>ext_bin
    jsr low_ends_with
    bcs @r5_viol
    lda #<ext_pt
    ldx #>ext_pt
    jsr low_ends_with
    bcs @r5_viol
    lda #<ext_gguf
    ldx #>ext_gguf
    jsr low_ends_with
    bcs @r5_viol
    lda #<ext_safetensors
    ldx #>ext_safetensors
    jsr low_ends_with
    bcs @r5_viol
    lda #<ext_nes
    ldx #>ext_nes
    jsr low_ends_with
    bcs @r5_viol
    lda #<ext_fds
    ldx #>ext_fds
    jsr low_ends_with
    bcs @r5_viol
    lda #<ext_rom
    ldx #>ext_rom
    jsr low_ends_with
    bcs @r5_viol
    lda #<ext_unf
    ldx #>ext_unf
    jsr low_ends_with
    bcs @r5_viol
    lda #<ext_dsk
    ldx #>ext_dsk
    jsr low_ends_with
    bcs @r5_viol
    rts

@r5_viol:
    lda #<msg_r5
    ldx #>msg_r5
    jsr report_violation
    rts

; -----------------------------------------------------------------------------
; Rules 1-4: Audit a source file listed under src/
; -----------------------------------------------------------------------------
audit_src_file:
    inc files_cnt
    bne :+
    inc files_cnt+1
:
    ; Rule 1: extension must be .s or .inc
    jsr lowercase_path_to_low
    lda #<ext_s
    ldx #>ext_s
    jsr low_ends_with
    bcs @ext_ok
    lda #<ext_inc
    ldx #>ext_inc
    jsr low_ends_with
    bcs @ext_ok

    lda #<msg_r1
    ldx #>msg_r1
    jsr report_violation
    rts

@ext_ok:
    ; Open source file for content scanning
    lda #<path_buf
    sta ptr0
    lda #>path_buf
    sta ptr0+1
    jsr pv_open_ro
    cpx #$FF
    bne @opened
    cmp #$FF
    bne @opened
    lda #<msg_open_src
    ldx #>msg_open_src
    jsr report_violation
    rts

@opened:
    sta src_fd
    stx src_fd+1
    lda #0
    sta src_eof
    sta src_pos
    sta src_pos+1
    sta src_end
    sta src_end+1

@src_line_loop:
    jsr read_src_line
    bcc @src_done
    lda line_len
    beq @src_line_loop

    jsr prepare_low_code_line
    lda code_len
    beq @src_line_loop

    ; Rule 2: check .import / .importzp against cc65 runtime symbols
    jsr check_rule2_import
    ; Rule 3: check .incbin references only tables/
    jsr check_rule3_incbin
    ; Rule 4: check forbidden hardware register addresses
    jsr check_rule4_hwregs

    jmp @src_line_loop

@src_done:
    lda src_fd
    ldx src_fd+1
    jsr PV_CLOSE
    rts

; -----------------------------------------------------------------------------
; Prepare low_buf: lowercase copy of line_buf up to first ';' comment
; Also sets code_len.
; -----------------------------------------------------------------------------
prepare_low_code_line:
    ldx #0
    lda #0
    sta tmp3                        ; quote flag (0=outside string, 1=inside)
@lp:
    lda line_buf,x
    beq @done
    cmp #'"'
    bne @not_q
    lda tmp3
    eor #1
    sta tmp3
    lda #'"'
    jmp @store
@not_q:
    ldy tmp3
    bne @to_lower                   ; inside string, don't treat ';' as comment
    cmp #';'
    beq @done
@to_lower:
    cmp #'A'
    bcc @store
    cmp #'Z'+1
    bcs @store
    ora #$20
@store:
    sta low_buf,x
    inx
    cpx #254
    bne @lp
@done:
    lda #0
    sta low_buf,x
    stx code_len
    rts

; -----------------------------------------------------------------------------
; Rule 2: If low_buf contains ".import", reject cc65 runtime symbols
; -----------------------------------------------------------------------------
check_rule2_import:
    lda #<kw_import
    ldx #>kw_import
    jsr low_contains
    bcc @ok

    ; Line has .import / .importzp; check forbidden cc65 runtime symbols
    ldy #0
@sym_loop:
    lda rt_sym_lo,y
    sta ptr1
    lda rt_sym_hi,y
    sta ptr1+1
    ora ptr1
    beq @ok
    tya
    pha
    jsr low_contains_ptr1
    pla
    tay
    bcs @viol
    iny
    jmp @sym_loop

@viol:
    lda #<msg_r2
    ldx #>msg_r2
    jsr report_violation
@ok:
    rts

; -----------------------------------------------------------------------------
; Rule 3: If low_buf contains ".incbin", it must contain "tables/"
; -----------------------------------------------------------------------------
check_rule3_incbin:
    lda #<kw_incbin
    ldx #>kw_incbin
    jsr low_contains
    bcc @ok
    lda #<kw_tables_dir
    ldx #>kw_tables_dir
    jsr low_contains
    bcs @ok
    lda #<msg_r3
    ldx #>msg_r3
    jsr report_violation
@ok:
    rts

; -----------------------------------------------------------------------------
; Rule 4: Scan low_buf for 4-hex-digit addresses "$XXXX" in forbidden ranges
; Forbidden ranges (non-period FPGA/coprocessor/FDS/expansion registers):
;   $4100 - $4FFF
;   $5000 - $50FF except MMC5 $5010 and $5015
;   $5131 - $51FF
;   $5207 - $5BFF
; -----------------------------------------------------------------------------
check_rule4_hwregs:
    ldx #0
@scan:
    lda low_buf,x
    bne :+
    rts
:
    cmp #'$'
    beq :+
    jmp @next
:

    ; Skip immediate literals "#$xxxx"
    cpx #0
    beq @try_hex
    lda low_buf-1,x
    cmp #'#'
    beq @next

@try_hex:
    ; Parse 4 hex digits after '$'
    inx
    lda low_buf,x
    jsr hex_nibble
    bcc @resync
    asl a
    asl a
    asl a
    asl a
    sta hex_hi

    inx
    lda low_buf,x
    jsr hex_nibble
    bcc @resync
    ora hex_hi
    sta hex_hi

    inx
    lda low_buf,x
    jsr hex_nibble
    bcc @resync
    asl a
    asl a
    asl a
    asl a
    sta hex_lo

    inx
    lda low_buf,x
    jsr hex_nibble
    bcc @resync
    ora hex_lo
    sta hex_lo

    ; Make sure next char is NOT another hex digit (avoid matching 6-digit hex)
    lda low_buf+1,x
    jsr hex_nibble
    bcs @next

    ; Check forbidden ranges on hex_hi:hex_lo
    lda hex_hi
    cmp #$41
    bcc @next                       ; < $4100 allowed
    cmp #$50
    bcc @viol                       ; $4100-$4FFF forbidden
    bne @control
    ; Only the documented MMC5 PCM control and pulse enable ports are used.
    lda hex_lo
    cmp #$10
    beq @next
    cmp #$15
    bne @viol
    beq @next
@control:
    cmp #$51
    bne @chk_52
    ; $51xx: allow $5100-$5130 (MMC5 control/bank regs), forbid $5131-$51FF
    lda hex_lo
    cmp #$31
    bcs @viol
    jmp @next

@chk_52:
    cmp #$52
    bne @chk_53
    ; $52xx: allow $5200-$5206 (MMC5 split/IRQ/multiplier), forbid $5207-$52FF
    lda hex_lo
    cmp #$07
    bcs @viol
    jmp @next

@chk_53:
    cmp #$5C
    bcc @viol                       ; $5300-$5BFF forbidden ($5C00-$5FFF is MMC5 ExRAM)
    jmp @next

@resync:
    dex
@next:
    inx
    beq @done
    jmp @scan
@done:
    rts

@viol:
    lda #<msg_r4
    ldx #>msg_r4
    jsr report_violation
    rts

; Convert lowercase ASCII hex char in A to nibble 0..15 (C=1 valid, C=0 invalid)
hex_nibble:
    cmp #'0'
    bcc @bad
    cmp #'9'+1
    bcc @digit
    cmp #'a'
    bcc @bad
    cmp #'f'+1
    bcs @bad
    sec
    sbc #('a' - 10)
    sec
    rts
@digit:
    sec
    sbc #'0'
    sec
    rts
@bad:
    clc
    rts

; -----------------------------------------------------------------------------
; String Helpers
; -----------------------------------------------------------------------------

; Copy path_buf to low_buf in lowercase, set code_len
lowercase_path_to_low:
    ldx #0
@lp:
    lda path_buf,x
    beq @done
    cmp #'A'
    bcc @st
    cmp #'Z'+1
    bcs @st
    ora #$20
@st:
    sta low_buf,x
    inx
    cpx #254
    bne @lp
@done:
    lda #0
    sta low_buf,x
    stx code_len
    rts

; Check if low_buf (length code_len) ends with NUL-terminated suffix in A:X
; Returns C=1 if match, C=0 if not.
low_ends_with:
    sta ptr1
    stx ptr1+1
    ; Measure suffix length
    ldy #0
@len:
    lda (ptr1),y
    beq @got_len
    iny
    bne @len
@got_len:
    sty tmp0                        ; tmp0 = suffix len
    lda code_len
    cmp tmp0
    bcc @no                         ; string shorter than suffix
    sec
    sbc tmp0
    tax                             ; X = start offset in low_buf
    ldy #0
@cmp:
    lda (ptr1),y
    beq @yes
    cmp low_buf,x
    bne @no
    inx
    iny
    jmp @cmp
@yes:
    sec
    rts
@no:
    clc
    rts

; Check if low_buf contains NUL-terminated needle in A:X (C=1 found)
low_contains:
    sta ptr1
    stx ptr1+1
low_contains_ptr1:
    ldx #0
@outer:
    lda low_buf,x
    beq @not_found
    stx tmp1                        ; save outer offset
    ldy #0
@inner:
    lda (ptr1),y
    beq @found
    cmp low_buf,x
    bne @miss
    inx
    iny
    jmp @inner
@miss:
    ldx tmp1
    inx
    bne @outer
@not_found:
    clc
    rts
@found:
    sec
    rts

; -----------------------------------------------------------------------------
; Violation reporting (increments viol_cnt, prints message + path_buf to stderr)
; -----------------------------------------------------------------------------
report_violation:
    inc viol_cnt
    bne :+
    inc viol_cnt+1
:
    jsr print_stderr_z
    lda #<path_buf
    ldx #>path_buf
    jsr print_stderr_z
    lda #<msg_nl
    ldx #>msg_nl
    jsr print_stderr_z
    rts

; -----------------------------------------------------------------------------
; Buffered Line Readers (manifest and source)
; Returns C=1 if a line was read (line_buf NUL-terminated, line_len set), C=0 EOF
; -----------------------------------------------------------------------------
read_man_line:
    ldy #0
@loop:
    jsr get_man_byte
    bcc @eof
    cmp #$0D
    beq @loop
    cmp #$0A
    beq @eol
    cpy #254
    bcs @loop
    sta line_buf,y
    iny
    jmp @loop
@eof:
    cpy #0
    bne @eol
    clc
    rts
@eol:
    lda #0
    sta line_buf,y
    sty line_len
    sec
    rts

get_man_byte:
    tya
    pha
    lda man_pos
    cmp man_end
    bne @have
    lda man_pos+1
    cmp man_end+1
    bne @have
    lda man_eof
    bne @none
    ; Refill man_buf (1024 bytes)
    lda man_fd
    ldx man_fd+1
    jsr pv_push_ax
    lda #<man_buf
    ldx #>man_buf
    jsr pv_push_ax
    lda #<1024
    ldx #>1024
    jsr PV_READ
    cpx #$FF
    beq @set_eof
    sta man_end
    stx man_end+1
    ora man_end+1
    beq @set_eof
    lda #0
    sta man_pos
    sta man_pos+1
@have:
    clc
    lda #<man_buf
    adc man_pos
    sta ptr0
    lda #>man_buf
    adc man_pos+1
    sta ptr0+1
    inc man_pos
    bne :+
    inc man_pos+1
:
    ldy #0
    lda (ptr0),y
    sta tmp2
    pla
    tay
    lda tmp2
    sec
    rts
@set_eof:
    lda #1
    sta man_eof
@none:
    pla
    tay
    clc
    rts

read_src_line:
    ldy #0
@loop:
    jsr get_src_byte
    bcc @eof
    cmp #$0D
    beq @loop
    cmp #$0A
    beq @eol
    cpy #254
    bcs @loop
    sta line_buf,y
    iny
    jmp @loop
@eof:
    cpy #0
    bne @eol
    clc
    rts
@eol:
    lda #0
    sta line_buf,y
    sty line_len
    sec
    rts

get_src_byte:
    tya
    pha
    lda src_pos
    cmp src_end
    bne @have
    lda src_pos+1
    cmp src_end+1
    bne @have
    lda src_eof
    bne @none
    ; Refill src_buf (1024 bytes)
    lda src_fd
    ldx src_fd+1
    jsr pv_push_ax
    lda #<src_buf
    ldx #>src_buf
    jsr pv_push_ax
    lda #<1024
    ldx #>1024
    jsr PV_READ
    cpx #$FF
    beq @set_eof
    sta src_end
    stx src_end+1
    ora src_end+1
    beq @set_eof
    lda #0
    sta src_pos
    sta src_pos+1
@have:
    clc
    lda #<src_buf
    adc src_pos
    sta ptr0
    lda #>src_buf
    adc src_pos+1
    sta ptr0+1
    inc src_pos
    bne :+
    inc src_pos+1
:
    ldy #0
    lda (ptr0),y
    sta tmp2
    pla
    tay
    lda tmp2
    sec
    rts
@set_eof:
    lda #1
    sta src_eof
@none:
    pla
    tay
    clc
    rts

; -----------------------------------------------------------------------------
; Paravirt Helpers
; -----------------------------------------------------------------------------

; Push 16-bit A:X onto paravirt software stack (decrement pv_sp by 2, store)
pv_push_ax:
    pha
    sec
    lda pv_sp
    sbc #2
    sta pv_sp
    bcs :+
    dec pv_sp+1
:
    pla
    ldy #0
    sta (pv_sp),y
    txa
    iny
    sta (pv_sp),y
    rts

; Open NUL-terminated path at ptr0 read-only -> FD in A:X ($FFFF on error)
pv_open_ro:
    lda ptr0
    ldx ptr0+1
    jsr pv_push_ax
    lda #<O_RDONLY
    ldx #>O_RDONLY
    jsr pv_push_ax
    ldy #4                          ; no Mode arg -> PVOpen uses default
    jsr PV_OPEN
    rts

; Print NUL-terminated string in A:X to stdout / stderr
print_stdout_z:
    sta ptr0
    stx ptr0+1
    lda #<FD_STDOUT
    ldx #>FD_STDOUT
    jmp print_fd_z

print_stderr_z:
    sta ptr0
    stx ptr0+1
    lda #<FD_STDERR
    ldx #>FD_STDERR

print_fd_z:
    jsr pv_push_ax                  ; push FD
    lda ptr0
    ldx ptr0+1
    jsr pv_push_ax                  ; push Buf
    ; Compute length
    ldy #0
@len:
    lda (ptr0),y
    beq @send
    iny
    bne @len
@send:
    tya
    ldx #0
    jsr PV_WRITE
    rts

; =============================================================================
; Read-only data tables
; =============================================================================
.segment "RODATA"

msg_usage:    .byte "AUDIT ERROR: usage: sim65 auditor.sim <manifest>", $0A, $00
msg_open_man: .byte "AUDIT ERROR: cannot open manifest", $0A, $00
msg_open_src: .asciiz "AUDIT FAIL [IO]: cannot open source file: "
msg_r1:       .asciiz "AUDIT FAIL [R1]: non-assembly file in src/: "
msg_r2:       .asciiz "AUDIT FAIL [R2]: cc65 runtime import in: "
msg_r3:       .asciiz "AUDIT FAIL [R3]: unauthorized .incbin in: "
msg_r4:       .asciiz "AUDIT FAIL [R4]: forbidden non-period HW register in: "
msg_r5:       .asciiz "AUDIT FAIL [R5]: tracked weight/ROM binary: "
msg_pass:     .byte "AUDIT PASS (6502 sim65 auditor): 0 violations.", $0A, $00
msg_fail:     .byte "AUDIT FAILED: one or more language/hardware rule violations.", $0A, $00
msg_nl:       .byte $0A, $00

ext_s:           .asciiz ".s"
ext_inc:         .asciiz ".inc"
ext_bin:         .asciiz ".bin"
ext_pt:          .asciiz ".pt"
ext_gguf:        .asciiz ".gguf"
ext_safetensors: .asciiz ".safetensors"
ext_nes:         .asciiz ".nes"
ext_fds:         .asciiz ".fds"
ext_rom:         .asciiz ".rom"
ext_unf:         .asciiz ".unf"
ext_dsk:         .asciiz ".dsk"

kw_import:     .asciiz ".import"
kw_incbin:     .asciiz ".incbin"
kw_tables_dir: .asciiz "tables/"

; Forbidden cc65 runtime symbols (lowercased)
rs_pusha:   .asciiz "pusha"
rs_pushax:  .asciiz "pushax"
rs_popa:    .asciiz "popa"
rs_popax:   .asciiz "popax"
rs_addysp:  .asciiz "addysp"
rs_subysp:  .asciiz "subysp"
rs_incsp:   .asciiz "incsp"
rs_decsp:   .asciiz "decsp"
rs_mulax:   .asciiz "mulax"
rs_divax:   .asciiz "divax"
rs_ldaxsp:  .asciiz "ldaxsp"
rs_staxsp:  .asciiz "staxsp"
rs_callax:  .asciiz "callax"
rs_return0: .asciiz "return0"
rs_sreg:    .asciiz "sreg"
rs_cmain:   .asciiz "_main"
rs_cexit:   .asciiz "_exit"

rt_sym_lo:
    .byte <rs_pusha, <rs_pushax, <rs_popa, <rs_popax
    .byte <rs_addysp, <rs_subysp, <rs_incsp, <rs_decsp
    .byte <rs_mulax, <rs_divax, <rs_ldaxsp, <rs_staxsp
    .byte <rs_callax, <rs_return0, <rs_sreg, <rs_cmain, <rs_cexit
    .byte 0

rt_sym_hi:
    .byte >rs_pusha, >rs_pushax, >rs_popa, >rs_popax
    .byte >rs_addysp, >rs_subysp, >rs_incsp, >rs_decsp
    .byte >rs_mulax, >rs_divax, >rs_ldaxsp, >rs_staxsp
    .byte >rs_callax, >rs_return0, >rs_sreg, >rs_cmain, >rs_cexit
    .byte 0
