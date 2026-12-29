; =============================================================================
; Story Vignette (#154): Original 32-Tile 2bpp Belfry & Dusk Hall Atlas
; =============================================================================
; Tiles $80-$9F (32 tiles x 16 bytes = 512 bytes), placed immediately after
; the 128-tile font/bezel set ($00-$7F, 2,048 bytes) from src/font_chr.inc.
; Shared identically between SXROM (CHR-RAM upload) and MMC5 (CHR-ROM).
; Color 0 = midnight sky ($0F), Color 1 = slate stone/rain ($11),
; Color 2 = warm brass/amber ($27/$28), Color 3 = lantern/candle highlight ($37).
; =============================================================================

    ; $80: belfry arch top-left
    .byte $FF,$FF,$F8,$E0,$C0,$C0,$80,$80, $00,$00,$07,$1F,$30,$20,$40,$40
    ; $81: belfry arch top-mid
    .byte $FF,$FF,$00,$00,$00,$00,$00,$00, $00,$00,$FF,$00,$00,$00,$00,$00
    ; $82: belfry arch top-right
    .byte $FF,$FF,$1F,$07,$03,$03,$01,$01, $00,$00,$E0,$F8,$0C,$04,$02,$02
    ; $83: stone mullion left
    .byte $C0,$C0,$C0,$C0,$C0,$C0,$C0,$C0, $20,$20,$20,$20,$20,$20,$20,$20
    ; $84: stone mullion right
    .byte $03,$03,$03,$03,$03,$03,$03,$03, $04,$04,$04,$04,$04,$04,$04,$04
    ; $85: wet stone sill
    .byte $00,$00,$00,$00,$FF,$FF,$DB,$FF, $00,$00,$00,$FF,$00,$AA,$55,$00

    ; $86-$89: 4-phase falling dusk rain streaks (12 Hz vertical cycle)
    .byte $04,$08,$10,$00,$00,$40,$80,$00, $00,$04,$08,$00,$00,$00,$40,$00 ; $86 rain phase 0
    .byte $00,$04,$08,$10,$00,$00,$40,$80, $00,$00,$04,$08,$00,$00,$00,$40 ; $87 rain phase 1
    .byte $80,$00,$04,$08,$10,$00,$00,$40, $40,$00,$00,$04,$08,$00,$00,$00 ; $88 rain phase 2
    .byte $40,$80,$00,$04,$08,$10,$00,$00, $00,$40,$00,$00,$04,$08,$00,$00 ; $89 rain phase 3

    ; $8A-$8D: swinging brass lantern (4 pendulum angles: L, C, R, bright pulse)
    .byte $20,$20,$70,$F8,$F8,$70,$20,$00, $00,$20,$50,$A8,$D8,$50,$00,$00 ; $8A lantern left
    .byte $18,$18,$3C,$7E,$7E,$3C,$18,$00, $00,$18,$24,$5A,$5A,$24,$00,$00 ; $8B lantern center
    .byte $04,$04,$0E,$1F,$1F,$0E,$04,$00, $00,$04,$0A,$15,$1B,$0A,$00,$00 ; $8C lantern right
    .byte $18,$3C,$7E,$FF,$FF,$7E,$3C,$18, $18,$3C,$5A,$DB,$DB,$5A,$3C,$18 ; $8D lantern bright

    ; $8E-$91: belfry bell & rope sway (left, center, right, wax-sealed knot)
    .byte $10,$38,$7C,$7C,$FE,$FE,$20,$20, $00,$10,$38,$7C,$92,$FE,$00,$20 ; $8E bell left
    .byte $18,$3C,$7E,$7E,$FF,$FF,$18,$18, $00,$18,$3C,$7E,$BD,$FF,$00,$18 ; $8F bell center
    .byte $08,$1C,$3E,$3E,$7F,$7F,$04,$04, $00,$08,$1C,$3E,$49,$7F,$00,$04 ; $90 bell right
    .byte $18,$18,$3C,$3C,$18,$18,$18,$18, $00,$00,$3C,$24,$00,$00,$00,$00 ; $91 rope + wax seal

    ; $92-$95: dusk hall candle flame (4 flicker phases) & register desk
    .byte $00,$18,$3C,$3C,$18,$18,$3C,$3C, $00,$18,$18,$3C,$18,$00,$00,$00 ; $92 candle flame A
    .byte $00,$08,$1C,$3C,$18,$18,$3C,$3C, $00,$08,$1C,$18,$18,$00,$00,$00 ; $93 candle flame B
    .byte $00,$10,$38,$3C,$18,$18,$3C,$3C, $00,$10,$38,$18,$18,$00,$00,$00 ; $94 candle flame C
    .byte $00,$00,$FF,$81,$BD,$81,$FF,$FF, $00,$00,$00,$7E,$42,$7E,$00,$00 ; $95 hall ledger open

    ; $96-$99: raindrop splashes on sill (4 phases)
    .byte $00,$00,$00,$00,$10,$28,$FF,$FF, $00,$00,$00,$00,$00,$10,$00,$00 ; $96 splash A
    .byte $00,$00,$00,$00,$00,$44,$FF,$FF, $00,$00,$00,$00,$00,$00,$00,$00 ; $97 splash B
    .byte $00,$00,$00,$00,$08,$14,$FF,$FF, $00,$00,$00,$00,$00,$08,$00,$00 ; $98 splash C
    .byte $00,$00,$00,$00,$20,$50,$FF,$FF, $00,$00,$00,$00,$00,$20,$00,$00 ; $99 splash D

    ; $9A-$9B: dusk cloud / crescent moon sliver
    .byte $0E,$1C,$38,$38,$38,$1C,$0E,$00, $06,$0C,$18,$18,$18,$0C,$06,$00 ; $9A dusk moon
    .byte $00,$00,$3C,$7E,$FF,$7E,$00,$00, $00,$00,$00,$3C,$7E,$00,$00,$00 ; $9B rain cloud

    ; $9C-$9F: warm lantern halo & desk corner accents
    .byte $00,$00,$18,$3C,$3C,$18,$00,$00, $00,$00,$00,$18,$18,$00,$00,$00 ; $9C halo dim
    .byte $00,$18,$3C,$7E,$7E,$3C,$18,$00, $00,$00,$18,$3C,$3C,$18,$00,$00 ; $9D halo warm
    .byte $00,$00,$00,$FF,$FF,$C3,$C3,$C3, $00,$00,$00,$FF,$00,$00,$00,$00 ; $9E oak desk left
    .byte $00,$00,$00,$FF,$FF,$C3,$C3,$C3, $00,$00,$00,$FF,$00,$00,$00,$00 ; $9F oak desk right
