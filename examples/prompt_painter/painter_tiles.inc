; =============================================================================
; NES Prompt Painter - Hand-Authored 8x8 2bpp Pixel-Art Tile Atlas ($80-$93)
; =============================================================================
; Uploaded to CHR-RAM $0800-$093F (tiles $80..$93) right after ASCII $00-$7F.
; 2-bit color indices: 0=black, 1=dim phosphor, 2=mid phosphor, 3=bright core.

painter_chr_tiles:
; $80: Night sky (blank)
    .byte $00,$00,$00,$00,$00,$00,$00,$00, $00,$00,$00,$00,$00,$00,$00,$00
; $81: Twinkling star (bright center, dim cross)
    .byte $00,$10,$10,$7C,$10,$10,$00,$00, $00,$00,$10,$38,$10,$00,$00,$00
; $82: Crescent moon (bright)
    .byte $1C,$38,$70,$70,$70,$38,$1C,$00, $1C,$38,$70,$70,$70,$38,$1C,$00
; $83: Storm cloud left (dim/mid)
    .byte $00,$0F,$3F,$7F,$FF,$7F,$3F,$00, $00,$00,$0F,$1F,$3F,$1F,$00,$00
; $84: Storm cloud right (dim/mid)
    .byte $00,$F0,$FC,$FE,$FF,$FE,$FC,$00, $00,$00,$F0,$F8,$FC,$F8,$00,$00
; $85: Lightning bolt (bright)
    .byte $0C,$18,$30,$7E,$0C,$18,$30,$60, $0C,$18,$30,$7E,$0C,$18,$30,$60
; $86: Rain streaks (dim)
    .byte $40,$80,$00,$08,$10,$00,$20,$40, $00,$00,$00,$00,$00,$00,$00,$00
; $87: Lighthouse lantern cupola (bright lamp core)
    .byte $18,$3C,$7E,$FF,$FF,$7E,$7E,$7E, $00,$18,$3C,$7E,$7E,$3C,$00,$00
; $88: Lighthouse tower striped shaft
    .byte $3C,$3C,$3C,$7E,$7E,$7E,$7E,$FF, $3C,$3C,$00,$00,$7E,$7E,$00,$00
; $89: Lighthouse beam left (mid/bright wedge)
    .byte $00,$03,$0F,$3F,$FF,$3F,$0F,$03, $00,$00,$03,$0F,$3F,$0F,$03,$00
; $8A: Lighthouse beam right (mid/bright wedge)
    .byte $00,$C0,$F0,$FC,$FF,$FC,$F0,$C0, $00,$00,$C0,$F0,$FC,$F0,$C0,$00
; $8B: Rocky cliff / headland
    .byte $3E,$7F,$FF,$FF,$FF,$FF,$FF,$FF, $00,$1C,$3A,$6D,$55,$7B,$3F,$1F
; $8C: Storm ocean waves (crests)
    .byte $00,$18,$3C,$7E,$FF,$7E,$3C,$18, $00,$00,$18,$24,$00,$18,$24,$00
; $8D: Calm harbor water shimmer
    .byte $00,$00,$7E,$00,$00,$DB,$00,$00, $00,$00,$00,$00,$00,$18,$00,$00
; $8E: Harbor wooden pier / piling
    .byte $FF,$FF,$24,$24,$24,$24,$24,$24, $FF,$00,$24,$00,$24,$00,$24,$00
; $8F: Sailboat (bright sail + mid hull)
    .byte $10,$18,$1C,$1E,$10,$FF,$7E,$3C, $10,$18,$1C,$1E,$00,$00,$00,$00
; $90: Mountain left slope
    .byte $01,$03,$07,$0F,$1F,$3F,$7F,$FF, $01,$03,$07,$0E,$1C,$38,$70,$E0
; $91: Mountain right slope
    .byte $80,$C0,$E0,$F0,$F8,$FC,$FE,$FF, $80,$C0,$E0,$70,$38,$1C,$0E,$07
; $92: Mountain interior ridge
    .byte $FF,$FF,$FF,$FF,$FF,$FF,$FF,$FF, $18,$3C,$7E,$5A,$24,$18,$00,$00
; $93: Pine tree silhouette
    .byte $18,$3C,$7E,$3C,$7E,$FF,$18,$18, $00,$18,$3C,$18,$3C,$7E,$00,$00
painter_chr_tiles_end:
