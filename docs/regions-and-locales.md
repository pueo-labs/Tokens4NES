# Regions, Timing and Locales

Video timing (NTSC 2C02/2A03 vs PAL 2C07/2A07) and locale (UI text, glyph tables, model language and voice language) are independent axes ([#79](https://github.com/pueo-labs/Tokens4NES/issues/79)). A Japanese UI never implies PAL or NTSC by itself, and an English-only model never claims non-English generation merely because the UI is translated.

## Hardware timing reference

| Profile | CPU clock | Cycles / frame | 600 nominal frames | VBlank budget | OAM DMA deadline |
| --- | ---: | ---: | ---: | ---: | ---: |
| NTSC (2C02 / 2A03) | 1,789,772.73 Hz | 29,780.5 | 9.984 s (`17,868,300` cyc) | 2,273 cyc (20 scanlines) | Inside 2,273 cyc VBlank |
| PAL Europe (2C07 / 2A07) | 1,662,607.03 Hz | 33,247.5 | 11.998 s (`19,948,500` cyc) | 7,459 cyc (70 scanlines) | 2,131 cyc (scanlines 0-19 before PAL OAM refresh) |

- **NES 2.0 header byte 12:** `0x00` = NTSC, `0x01` = PAL, `0x02` = Multi-region (only if the ROM actually detects and adapts), `0x03` = Dendy (never used as substitute evidence for PAL Europe).
- **Audio pitch:** Unadjusted NTSC 2A03 pulse periods play ~7.1% (~128 cents) flat on PAL 2A07 silicon; PAL-adjusted timer tables stay within 0.5% of target pitch.

## Support matrix

Emulator receipts and physical hardware qualification are tracked separately. No physical console run is claimed yet ([#3](https://github.com/pueo-labs/Tokens4NES/issues/3)).

| Title / target | NA NTSC (72-pin, emu) | JP NTSC (60-pin, emu) | PAL Europe (2C07, emu) | Physical hardware | Locales (UI / model) |
| --- | --- | --- | --- | --- | --- |
| Midnight Signal (`midnight-sxrom`, `midnight-mmc5`) | Confirmed | Confirmed (same NTSC clock) | Planned (timing lane + 2A07 pitch) | Not run (#3) | `en` UI / `en` model |
| Midnight Signal JA (`midnight-ja`) | Confirmed | Confirmed | Planned | Not run (#3) | `ja` UI / `en` model (authored JA fallback) |
| Stock terminals (`stock-sxrom`, `stock-mmc5`) | Confirmed | Confirmed | Planned | Not run (#3) | `en` UI / `en` model |
| All other 24 kit builds (SXROM / MMC5) | Confirmed | Confirmed | Planned | Not run (#3) | `en` UI / `en` or task-specific model |
| French accented-Latin fixture (`fr`) | Host validator confirmed | Host validator confirmed | Host validator confirmed | N/A (fixture) | `fr` UI / `en` model (flags `requires_authored_fallback`) |

## Automated checks

Run `cargo t4n region-check` (also run in CI `evals`):

- Verifies NTSC header refusal on PAL checks and PAL header refusal on NTSC checks.
- Verifies real 600-frame elapsed durations (`9.984 s` NTSC vs `11.998 s` PAL) and catches a 60-FPS assumption on PAL.
- Verifies PAL OAM DMA (`514` cyc) vs early OAM refresh deadline (`2,131` cyc) separately from total PAL VBlank (`7,459` cyc).
- Verifies PAL 2A07 pulse pitch tables (`<= 0.5%` error vs `>= 6.5%` unadjusted).
- Validates `en`, `ja` (voiced kana), and `fr` (accented Latin) locale packs, rejecting unknown glyphs and overlong lines and flagging model-locale mismatches so translated UIs never claim localized generation.

## 4. PAL 2C07/2A07 6502 SXROM Emulator Proof

`cargo t4n region-check` also compiles and runs real pure-6502 SXROM cartridges (`examples/pal_timing/rom.s`, `examples/pal_timing/pal_6502.inc`) on both the NTSC (`2C02/2A03`) and opt-in PAL (`2C07/2A07`, `RunConfig.pal = true`, 312 scanlines, 106,392 dots/frame, exact `16/5` dot-to-cycle ratio, 70 VBlank scanlines, no odd-frame dot skip) cores in `nes_emu`:

- **PAL 2C07/2A07 SXROM (`b89554b1aef4b7fa`, NES 2.0 byte 12 = `0x01`):** 600 emulated frames = `19,940,826` CPU cycles = **`11.994 s`** at `1,662,607` Hz; Pulse 1 A440 timer = `235`; OAM DMA (`$4014`) finishes at **`549` cycles** (`<= 2,131`-cycle 2C07 OAM refresh deadline).
- **NTSC 2C02/2A03 SXROM (`e4564fd72b506322`, NES 2.0 byte 12 = `0x00`):** 600 emulated frames = `17,865,800` CPU cycles = **`9.982 s`** at `1,789,773` Hz; Pulse 1 A440 timer = `253`.
- **Cross-region refusals:** PAL ROM rejected by the NTSC core; NTSC ROM rejected by the PAL core.
- **Late-OAM negative control:** a planted PAL ROM delaying `$4014` to **`2,973` cycles** inside PAL VBlank (still inside the `7,459`-cycle total VBlank, but past the `2,131`-cycle 2C07 OAM refresh deadline) is caught and rejected.
