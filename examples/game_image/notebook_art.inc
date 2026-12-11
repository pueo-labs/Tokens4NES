; Notebook furniture occupies unused low CHR slots $10..$1F and $60..$63.
; BG palettes zero and one supply graphite, ochre and paper highlights.
FRAME_TL=$10
FRAME_T=$11
FRAME_TR=$12
FRAME_L=$13
FRAME_R=$14
FRAME_BL=$15
FRAME_B=$16
FRAME_BR=$17
BINDING=$18
PAGE_EDGE=$19
RULE=$1A
PAGE_FOLD=$1B
CAT_ICON=$1C
MOON_ICON=$60

dress_notebook:
    at $0100
    ldx #0
@furniture:
    lda furniture,x
    sta DATA
    inx
    bne @furniture
    at $0600
    ldx #0
@sky:
    lda moon_art,x
    sta DATA
    inx
    cpx #64
    bne @sky
    .repeat 24,R
        at ($2043+32*R)
        .if R .mod 4 = 1
            lda #BINDING
        .else
            lda #PAGE_EDGE
        .endif
        sta DATA
    .endrepeat
    at $205B
    lda #PAGE_FOLD
    sta DATA
    at $2044
    lda #RULE
    .repeat 23
        sta DATA
    .endrepeat
    at $2344
    lda #RULE
    .repeat 24
        sta DATA
    .endrepeat
    rts

; Two explicitly authored bitplanes per tile, in NES CHR order.
furniture:
    ; Brass photo mounts, with a narrow double rule around the print.
    .byte $00,$00,$3F,$60,$5F,$50,$50,$50, $00,$00,$00,$1F,$30,$2F,$2F,$2F
    .byte $00,$00,$FF,$00,$FF,$00,$00,$00, $00,$00,$00,$FF,$00,$FF,$00,$00
    .byte $00,$00,$FC,$06,$FA,$0A,$0A,$0A, $00,$00,$00,$F8,$0C,$F4,$F4,$F4
    .byte $50,$50,$50,$50,$50,$50,$50,$50, $20,$20,$20,$20,$20,$20,$20,$20
    .byte $0A,$0A,$0A,$0A,$0A,$0A,$0A,$0A, $04,$04,$04,$04,$04,$04,$04,$04
    .byte $50,$50,$50,$5F,$60,$3F,$00,$00, $2F,$2F,$2F,$30,$1F,$00,$00,$00
    .byte $00,$00,$00,$FF,$00,$FF,$00,$00, $00,$00,$FF,$00,$FF,$00,$00,$00
    .byte $0A,$0A,$0A,$FA,$06,$FC,$00,$00, $F4,$F4,$F4,$0C,$F8,$00,$00,$00
    ; Spiral loops, bound margin, cover rules and folded page tip.
    .byte $04,$3C,$42,$9E,$82,$7C,$04,$04, $00,$38,$7C,$60,$7C,$38,$00,$00
    .byte $04,$04,$04,$04,$04,$04,$04,$04, $00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$00,$FF,$00,$00,$00,$00, $00,$00,$00,$00,$00,$00,$00,$00
    .byte $00,$00,$00,$F8,$0C,$0A,$09,$0F, $00,$00,$00,$00,$00,$04,$06,$00
    ; Pointed ears, gold eyes and whiskers, arranged as a 2x2 alley stamp.
    .byte $00,$30,$38,$3C,$3F,$3F,$7F,$7F, $00,$00,$10,$18,$1C,$1F,$3F,$3F
    .byte $00,$0C,$1C,$3C,$FC,$FC,$FE,$FE, $00,$00,$08,$18,$38,$F8,$FC,$FC
    .byte $7F,$7F,$3F,$FF,$3F,$FE,$0F,$03, $33,$2B,$1F,$1E,$1F,$0F,$07,$00
    .byte $FE,$FE,$FC,$FF,$FC,$7F,$F0,$C0, $CC,$D4,$F8,$78,$F8,$F0,$E0,$00
.assert *-furniture=256,error,"furniture exceeds its CHR slots"
moon_art:
    ; Ochre crescent above a pair of hills and a small four-point star.
    .byte $07,$1E,$3C,$38,$38,$78,$7C,$3E, $07,$1E,$3C,$38,$38,$78,$7C,$3E
    .byte $80,$00,$08,$1C,$08,$00,$00,$04, $80,$00,$00,$08,$00,$00,$00,$00
    .byte $1F,$07,$00,$00,$18,$3C,$7E,$FF, $1F,$07,$00,$00,$00,$10,$30,$60
    .byte $F8,$E0,$00,$06,$0F,$1F,$3F,$FF, $F8,$E0,$00,$00,$02,$04,$0C,$18
.assert *-moon_art=64,error,"sky stamp exceeds its CHR slots"
