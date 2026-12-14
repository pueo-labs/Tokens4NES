//! Pure-Rust Agentic NES Game Maker (`tokens4nes-cli game-maker`).
//!
//! Works both 100% offline (`scaffold`, `tokenize`, `verify`, `prompt`, `create --provider mock`)
//! and with any local or BYOK OpenAI-compatible coding model (`ollama`, `openrouter`, LM Studio,
//! llama.cpp, vLLM) via a bounded closed-loop build -> preflight -> NES 2.0 emulate -> self-repair
//! harness. Zero extra Cargo crates, zero telemetry, zero network calls unless explicitly invoked.

use crate::convert;
use crate::nes2;
use crate::nes_emu::{png_rgb24, run_nes_rom, RunConfig, NTSC_VBLANK_BUDGET};
use crate::preflight;
use crate::ref_model::Tokenizer;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Genre {
    Mystery,
    Cozy,
    Rpg,
    Radio,
    Synth,
    Agent,
}

impl Genre {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.to_ascii_lowercase().as_str() {
            "mystery" => Ok(Genre::Mystery),
            "cozy" => Ok(Genre::Cozy),
            "rpg" => Ok(Genre::Rpg),
            "radio" => Ok(Genre::Radio),
            "synth" | "music" | "edm" => Ok(Genre::Synth),
            "agent" | "chat" => Ok(Genre::Agent),
            other => Err(format!(
                "unknown genre '{}' (expected: mystery | cozy | rpg | radio | synth | agent)",
                other
            )),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Genre::Mystery => "mystery",
            Genre::Cozy => "cozy",
            Genre::Rpg => "rpg",
            Genre::Radio => "radio",
            Genre::Synth => "synth",
            Genre::Agent => "agent",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CartPalette {
    Scene,
    Green,
    Amber,
}

impl CartPalette {
    fn parse(value: &str) -> Result<Self, String> {
        match value.to_ascii_lowercase().as_str() {
            "scene" => Ok(Self::Scene),
            "green" => Ok(Self::Green),
            "amber" => Ok(Self::Amber),
            _ => Err(format!(
                "unknown palette {value}; choose scene, green or amber"
            )),
        }
    }
    fn primary(self, genre: Genre) -> &'static str {
        if self != Self::Scene {
            return "$0F, $1A, $2A, $3A";
        }
        match genre {
            Genre::Mystery => "$0F, $11, $28, $30",
            Genre::Cozy => "$0F, $0C, $29, $38",
            Genre::Rpg => "$0F, $0A, $27, $37",
            Genre::Radio => "$0F, $06, $27, $38",
            Genre::Synth => "$0F, $13, $2C, $36",
            Genre::Agent => "$0F, $1A, $2A, $3A",
        }
    }
}

#[derive(Clone, Debug)]
pub struct SceneSpec {
    pub label: String,
    pub prompt_text: String,
    pub fallback: String,
}

#[derive(Clone, Debug)]
pub struct GameSpec {
    pub slug: String,
    pub title: String,
    pub subtitle: String,
    pub genre: Genre,
    pub palette: CartPalette,
    pub voice: bool,
    pub sram: bool,
    pub scenes: [SceneSpec; 3],
}

#[derive(Clone, Debug)]
pub struct VerifyReport {
    pub ok: bool,
    pub stage: String,
    pub rom_path: Option<PathBuf>,
    pub rom_sha256: Option<String>,
    pub worst_nmi_cyc: u64,
    pub live_tokens: usize,
    pub dac_writes: usize,
    pub capture_path: Option<PathBuf>,
    pub diagnostics: String,
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {}
            _ => out.push(c),
        }
    }
    out
}

pub fn sanitize_slug(raw: &str) -> Result<String, String> {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if ch == '_' || ch == '-' {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() || trimmed.len() > 24 {
        return Err(format!(
            "invalid game slug '{}' (use 1..24 ASCII letters/digits/underscores)",
            raw
        ));
    }
    if trimmed.as_bytes()[0].is_ascii_digit() {
        return Err(format!("game slug '{}' must start with an ASCII letter", raw));
    }
    Ok(trimmed)
}

fn sanitize_nes_ascii(s: &str, max_len: usize) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        if out.len() >= max_len {
            break;
        }
        let b = ch as u32;
        if (0x20..=0x7E).contains(&b) && ch != '"' && ch != '\\' {
            out.push(ch);
        } else if ch == '"' {
            out.push('\'');
        }
    }
    out.trim().to_string()
}

fn pad_fixed(s: &str, width: usize) -> String {
    let clean = sanitize_nes_ascii(s, width);
    format!("{:<width$}", clean, width = width)
}

pub(crate) fn default_spec(slug: &str, title: Option<&str>, genre: Genre, palette: CartPalette, voice: bool, sram: bool) -> GameSpec {
    let (def_title, sub, s0, s1, s2) = match genre {
        Genre::Mystery => (
            "HARBOR LOG 1985",
            "6502 SIGNAL MYSTERY",
            ("NORTH PIER", "Once upon", "FOG AT NORTH PIER. NO BOAT"),
            ("BELL TOWER", "One day", "BELL RANG TWICE AT DUSK."),
            ("KEEPERS DESK", "She had", "LEDGER LINE 4 IS MISSING."),
        ),
        Genre::Cozy => (
            "MOSS POND JOURNAL",
            "SLOW AI COZY CART",
            ("LOTUS BANK", "Once upon", "WATER STIRS UNDER THE PAD."),
            ("WILLOW SHADE", "One day", "SOFT WIND THROUGH LEAVES."),
            ("FIREFLY DUSK", "Lily had", "A GREEN SPARK AT DUSK."),
        ),
        Genre::Rpg => (
            "TIDAL GATE INN",
            "6502 MEMORY RPG",
            ("EAST DOCK", "Once upon", "BOAT WAITS FOR HIGH TIDE."),
            ("GREENHOUSE", "Tim went", "WARM GLASS AND RAINWATER."),
            ("OLD INN HEARTH", "One day", "TRAVELERS TRADE RUMORS."),
        ),
        Genre::Radio => (
            "NIGHTWAVE 6502 AM",
            "LIVE SPOKEN RADIO",
            ("WEATHER DESK", "Once upon", "CLEAR SKIES OVER THE COAST."),
            ("LATE REQUEST", "One day", "SPINNING TAPE REEL NUMBER 4."),
            ("SIGN OFF NOTE", "She had", "STAY TUNED TILL DAWN."),
        ),
        Genre::Synth => (
            "SYNTH LAB 2A03",
            "LLM PATTERN DECK",
            ("PULSE ARPS", "Once upon", "124 BPM ARPEGGIO LOCKED."),
            ("SUB BASS LINE", "One day", "TRIANGLE DRIVES THE BEAT."),
            ("DRIFT CHORDS", "Lily had", "SOFT CHORD MUTATION READY."),
        ),
        Genre::Agent => (
            "NES AGENT DESK",
            "ON-CART MINI HARNESS",
            ("SCOUT AGENT", "One day", "SCOUT BRIEFING IS READY."),
            ("ORACLE AGENT", "She had", "ORACLE BANK ACTIVE."),
            ("STORY AGENT", "Once upon", "STORYTELLER STANDING BY."),
        ),
    };
    let final_title = title
        .map(|t| sanitize_nes_ascii(t, 22))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| def_title.to_string());
    GameSpec {
        slug: slug.to_string(),
        title: final_title,
        subtitle: sub.to_string(),
        genre,
        palette,
        voice,
        sram,
        scenes: [
            SceneSpec {
                label: s0.0.to_string(),
                prompt_text: s0.1.to_string(),
                fallback: s0.2.to_string(),
            },
            SceneSpec {
                label: s1.0.to_string(),
                prompt_text: s1.1.to_string(),
                fallback: s1.2.to_string(),
            },
            SceneSpec {
                label: s2.0.to_string(),
                prompt_text: s2.1.to_string(),
                fallback: s2.2.to_string(),
            },
        ],
    }
}

fn banner_art_bytes(genre: Genre) -> (&'static str, &'static str) {
    // Two 28-tile 2bpp diorama rows using verified tile IDs from src/font_chr.inc ($80..$FF).
    match genre {
        Genre::Mystery => (
            "$8A,$20,$20,$8B,$20,$20,$80,$81,$82,$83,$84,$20,$20,$8A,$20,$20,$8B,$20,$20,$8A,$20,$20,$20,$8A,$20,$20,$8B,$20",
            "$B0,$B1,$B0,$B1,$85,$86,$87,$88,$89,$B0,$B1,$B2,$B3,$B0,$B1,$B0,$B1,$B2,$B3,$B0,$B1,$B0,$B1,$B2,$B3,$B0,$B1,$B0",
        ),
        Genre::Cozy => (
            "$BA,$BB,$BC,$BD,$20,$AC,$AD,$AE,$20,$BE,$20,$A0,$A1,$A2,$A3,$20,$A8,$A9,$20,$AF,$20,$BE,$20,$BA,$BB,$BC,$BD,$20",
            "$B0,$B1,$B2,$B3,$B0,$B1,$B0,$B1,$B2,$B3,$B0,$A4,$A5,$A6,$A7,$B0,$AA,$AB,$B0,$B1,$B2,$B3,$B0,$B1,$B0,$B1,$B2,$B3",
        ),
        Genre::Rpg => (
            "$20,$C4,$C5,$20,$20,$C9,$CA,$20,$20,$DD,$20,$D3,$D4,$D5,$20,$20,$CD,$CE,$20,$20,$D9,$20,$20,$BA,$BB,$BC,$BD,$20",
            "$B0,$C6,$C7,$C8,$C8,$CB,$CB,$DB,$DB,$DE,$DB,$D6,$D7,$D8,$DB,$DB,$CF,$D0,$B0,$B1,$DA,$DB,$DB,$B0,$B1,$B2,$B3,$B0",
        ),
        Genre::Radio => (
            "$20,$E0,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E2,$20",
            "$20,$E3,$E8,$E9,$EA,$20,$F1,$F2,$F3,$F2,$F2,$F4,$20,$F5,$F6,$F7,$F6,$20,$F8,$20,$F9,$20,$FC,$FA,$FD,$20,$E4,$20",
        ),
        Genre::Synth => (
            "$20,$FE,$20,$F5,$F6,$F7,$F7,$F6,$F5,$20,$FE,$20,$F6,$F7,$F7,$F5,$20,$FE,$20,$F5,$F6,$F7,$F6,$20,$F8,$20,$F9,$20",
            "$E5,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E7",
        ),
        Genre::Agent => (
            "$E0,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E2",
            "$E5,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E7",
        ),
    }
}

fn encode_prompt_words(tok: Option<&Tokenizer>, text: &str) -> Vec<u16> {
    if let Some(t) = tok {
        let mut ids: Vec<u16> = t
            .encode(text, true, false)
            .into_iter()
            .take(8)
            .map(|id| id as u16)
            .collect();
        if ids.len() < 2 {
            ids = vec![1, 403];
        }
        ids
    } else {
        // Fallback verified stock tok512 IDs when tokenizer file is not loaded
        match text.trim().to_ascii_lowercase().as_str() {
            "one day" => vec![1, 385, 345],
            "she had" => vec![1, 338, 286],
            "lily had" => vec![1, 419, 286],
            "tim went" => vec![1, 456, 391],
            _ => vec![1, 403],
        }
    }
}

fn render_scene_data_block(spec: &GameSpec, tok: Option<&Tokenizer>) -> String {
    let p0 = encode_prompt_words(tok, &spec.scenes[0].prompt_text);
    let p1 = encode_prompt_words(tok, &spec.scenes[1].prompt_text);
    let p2 = encode_prompt_words(tok, &spec.scenes[2].prompt_text);
    let fmt_words = |ids: &[u16]| -> String {
        ids.iter()
            .map(|v| v.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let primary = spec.palette.primary(spec.genre);
    let (art0, art1) = banner_art_bytes(spec.genre);
    let hdr_icon_r = if spec.voice { "$1B" } else { "$1F" };
    let title_pad = pad_fixed(&spec.title, 22);
    let sub_pad = pad_fixed(&spec.subtitle, 26);

    format!(
        "; === BEGIN GAME MAKER SCENE DATA ===
GM_DEFAULT_AMBER = {}
GM_VOICE_ENABLED = {}
GM_SRAM_ENABLED  = {}
gm_pal_green:   .byte {primary}

gm_hdr_str:     .byte $FE, \" {}\", {}, \" \", 0
gm_sub_str:     .byte \"{}\", 0
gm_art_r0:      .byte {}, 0
gm_art_r1:      .byte {}, 0

gm_lbl_lo:      .byte <gm_lbl0, <gm_lbl1, <gm_lbl2
gm_lbl_hi:      .byte >gm_lbl0, >gm_lbl1, >gm_lbl2
gm_lbl0:        .byte \"{}\", 0
gm_lbl1:        .byte \"{}\", 0
gm_lbl2:        .byte \"{}\", 0

gm_fb_lo:       .byte <gm_fb0, <gm_fb1, <gm_fb2
gm_fb_hi:       .byte >gm_fb0, >gm_fb1, >gm_fb2
gm_fb0:         .byte \"{}\", 0
gm_fb1:         .byte \"{}\", 0
gm_fb2:         .byte \"{}\", 0

gm_p_lo:        .byte <gm_p0, <gm_p1, <gm_p2
gm_p_hi:        .byte >gm_p0, >gm_p1, >gm_p2
gm_p_len:       .byte {}, {}, {}
gm_p0:          .word {}
gm_p1:          .word {}
gm_p2:          .word {}
; === END GAME MAKER SCENE DATA ===",
        if spec.palette == CartPalette::Amber { 1 } else { 0 },
        if spec.voice { 1 } else { 0 },
        if spec.sram { 1 } else { 0 },
        title_pad,
        hdr_icon_r,
        sub_pad,
        art0,
        art1,
        pad_fixed(&spec.scenes[0].label, 24),
        pad_fixed(&spec.scenes[1].label, 24),
        pad_fixed(&spec.scenes[2].label, 24),
        pad_fixed(&spec.scenes[0].fallback, 26),
        pad_fixed(&spec.scenes[1].fallback, 26),
        pad_fixed(&spec.scenes[2].fallback, 26),
        p0.len(),
        p1.len(),
        p2.len(),
        fmt_words(&p0),
        fmt_words(&p1),
        fmt_words(&p2),
    )
}

fn render_rom_s(slug: &str, inc_rel: &str) -> String {
    format!(
        "; =============================================================================
; {} - SXROM (Mapper 1) NES 2.0 Cartridge (Generated by tokens4nes-cli game-maker)
; =============================================================================
.setcpu \"6502\"
.define MAPPER_SXROM 1

.segment \"NES2HDR\"
    .byte \"NES\", $1A
    .byte $20, $00, $12, $08, $00, $00, $90, $07, $00, $00, $00, $00

.segment \"BANK00\"
    .incbin \"tables/bank_00.bin\"
.segment \"BANK01\"
    .incbin \"tables/bank_01.bin\"
.segment \"BANK02\"
    .incbin \"tables/bank_02.bin\"
.segment \"BANK03\"
    .incbin \"tables/bank_03.bin\"
.segment \"BANK04\"
    .incbin \"tables/bank_04.bin\"
.segment \"BANK05\"
    .incbin \"tables/bank_05.bin\"
.segment \"BANK06\"
    .incbin \"tables/bank_06.bin\"
.segment \"BANK07\"
    .incbin \"tables/bank_07.bin\"
.segment \"BANK08\"
    .incbin \"tables/bank_08.bin\"
.segment \"BANK09\"
    .incbin \"tables/bank_09.bin\"
.segment \"BANK10\"
    .incbin \"tables/bank_10.bin\"
.segment \"BANK11\"
    .incbin \"tables/bank_11.bin\"
.segment \"BANK12\"
    .incbin \"tables/bank_12.bin\"
.segment \"BANK13\"
    .incbin \"tables/bank_13.bin\"
.segment \"BANK14\"
    .incbin \"tables/bank_14.bin\"
.segment \"BANK16\"
    .incbin \"tables/bank_16.bin\"
.segment \"BANK17\"
    .incbin \"tables/bank_17.bin\"
.segment \"BANK18\"
    .incbin \"tables/bank_18.bin\"
.segment \"BANK19\"
    .incbin \"tables/bank_19.bin\"
.segment \"BANK20\"
    .incbin \"tables/bank_20.bin\"

.segment \"BANK21\"
    .include \"src/font_chr.inc\"

.segment \"FIXED_A\"
.scope fixed_a
    .include \"{}\"
.endscope
.segment \"VECTORS_A\"
    .word fixed_a::nmi_handler, fixed_a::reset_handler, fixed_a::irq_handler

.segment \"FIXED_B\"
.scope fixed_b
    .include \"{}\"
.endscope
.segment \"VECTORS_B\"
    .word fixed_b::nmi_handler, fixed_b::reset_handler, fixed_b::irq_handler
",
        slug, inc_rel, inc_rel
    )
}

fn render_game_inc(spec: &GameSpec, tok: Option<&Tokenizer>) -> String {
    let scene_block = render_scene_data_block(spec, tok);
    let voice_inc = if spec.voice {
        ".include \"src/kernels/dac_speech.inc\"\n"
    } else {
        ""
    };
    let voice_call = if spec.voice {
        "    lda #<GM_VOICE_BUF\n    sta ZP_XPTR\n    lda #>GM_VOICE_BUF\n    sta ZP_XPTR+1\n    lda GM_VOICE_LEN\n    jsr dac_speak_ascii\n"
    } else {
        ""
    };
    let sram_load = if spec.sram { "    jsr gm_sram_load\n" } else { "" };
    let sram_save = if spec.sram { "    jsr gm_sram_save\n" } else { "" };

    format!(
        "; =============================================================================
; {} - 6502 LLM Cartridge (Tokens4NES Game-AI Kit ABI v1)
; =============================================================================
; 100% hand-written ca65 6502 assembly, period SXROM (MMC1), stock 2A03 audio.
; Controls: UP/DOWN scene | A run live LLM | B cancel | SELECT model | START pal
; =============================================================================

.include \"tables/table_defs.inc\"
.include \"src/zp_defs.inc\"
.include \"src/nes_hw.inc\"

; Consumer-owned Zero Page ($B0-$BF)
ZP_GM_SEL       = $B0
ZP_GM_MODEL_ON  = $B1
ZP_GM_AMBER     = $B2
ZP_GM_LIVE      = $B3
ZP_GM_REQ_ID    = $B4
ZP_GM_DIRTY     = $B5   ; bit0=menu, bit1=pal, bit2=clr_out, bit3=status
ZP_GM_COL       = $B6
ZP_GM_ROW       = $B7
ZP_GM_R_HEAD    = $B8
ZP_GM_R_TAIL    = $B9
ZP_GM_PAD_NEW   = $BA
ZP_GM_PAD_OLD   = $BB
ZP_GM_PTR       = $BC   ; 2B NMI scratch pointer ($BC-$BD)
ZP_GM_VISITS    = $BE

; Consumer-owned CPU RAM ($0200-$02FF)
GM_VOICE_BUF    = $0200 ; 40B ASCII speech buffer
GM_VOICE_LEN    = $0228
GM_RING         = $0240 ; 64B ASCII display ring buffer ($0240-$027F)

reset_handler:
    sei
    cld
    ldx #$40
    stx $4017
    ldx #$FF
    txs
    inx
    stx PPUCTRL
    stx PPUMASK
    stx $4010
    bit PPUSTATUS
@v1: bit PPUSTATUS
    bpl @v1
    lda #0
    tax
@zr:
    sta $0000,x
    sta $0200,x
    sta $0300,x
    sta $0400,x
    sta $0500,x
    sta $0600,x
    sta $0700,x
    inx
    bne @zr
@v2: bit PPUSTATUS
    bpl @v2

    jsr rt_init

    ; Upload 4 KiB 2bpp font + pixel-art atlas from Bank 21 ($00-$FF)
    lda #21
    jsr mapper_set_prg_bank
    lda #$00
    sta ZP_XPTR
    lda #$80
    sta ZP_XPTR+1
    bit PPUSTATUS
    lda #$00
    sta PPUADDR
    sta PPUADDR
    ldx #16
    ldy #0
@chr:
    lda (ZP_XPTR),y
    sta PPUDATA
    iny
    bne @chr
    inc ZP_XPTR+1
    dex
    bne @chr

    ; Clear nametable 0 + attribute table
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #4
    ldy #0
    lda #$20
@nt:
    sta PPUDATA
    iny
    bne @nt
    dex
    bne @nt
    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$C0
    sta PPUADDR
    ldx #64
    lda #0
@at:
    sta PPUDATA
    dex
    bne @at

    jsr gm_draw_static

    lda #$09
    sta APU_STATUS
    lda #0
    sta ZP_GM_SEL
    sta ZP_GM_LIVE
    sta ZP_GM_VISITS
    lda #1
    sta ZP_GM_MODEL_ON
    lda #GM_DEFAULT_AMBER
    sta ZP_GM_AMBER
{}
    lda #$0F
    sta ZP_GM_DIRTY

    bit PPUSTATUS
@vw: bit PPUSTATUS
    bpl @vw
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$80
    sta PPUCTRL
    lda #$0A
    sta PPUMASK

gm_main:
    lda ZP_GM_LIVE
    beq :+
    jmp gm_step_live
:
    lda ZP_GM_PAD_NEW
    beq gm_main
    pha
    lda #0
    sta ZP_GM_PAD_NEW
    pla
    tax

    ; UP ($08)
    and #$08
    beq @chk_dn
    lda ZP_GM_SEL
    bne @u_dec
    lda #2
    jmp @u_set
@u_dec:
    sec
    sbc #1
@u_set:
    sta ZP_GM_SEL
    lda ZP_GM_DIRTY
    ora #$01
    sta ZP_GM_DIRTY
    jmp gm_main

@chk_dn:
    txa
    and #$04                        ; DOWN
    beq @chk_sel
    inc ZP_GM_SEL
    lda ZP_GM_SEL
    cmp #3
    bcc :+
    lda #0
    sta ZP_GM_SEL
:
    lda ZP_GM_DIRTY
    ora #$01
    sta ZP_GM_DIRTY
    jmp gm_main

@chk_sel:
    txa
    and #$20                        ; SELECT: MODEL ON/OFF
    beq @chk_st
    lda ZP_GM_MODEL_ON
    eor #1
    sta ZP_GM_MODEL_ON
{}    lda ZP_GM_DIRTY
    ora #$08
    sta ZP_GM_DIRTY
    jmp gm_main

@chk_st:
    txa
    and #$10                        ; START: alternate palette
    beq @chk_a
    lda ZP_GM_AMBER
    eor #1
    sta ZP_GM_AMBER
{}    lda ZP_GM_DIRTY
    ora #$02
    sta ZP_GM_DIRTY
    jmp gm_main

@chk_a:
    txa
    and #$80                        ; A: Run scene (live 4-tok LLM or fallback)
    bne :+
    jmp gm_main
:
    inc ZP_GM_VISITS
{}    lda #0
    sta GM_VOICE_LEN
    lda ZP_GM_DIRTY
    ora #$0C
    sta ZP_GM_DIRTY
    lda ZP_GM_MODEL_ON
    beq @authored_only

    ldx ZP_GM_SEL
    lda gm_p_lo,x
    sta ZP_RT_PROMPT_PTR
    lda gm_p_hi,x
    sta ZP_RT_PROMPT_PTR+1
    lda gm_p_len,x
    sta ZP_RT_PROMPT_LEN
    lda #4
    sta ZP_RT_MAX_GEN
    lda #0
    sta ZP_TOP_K
    jsr rt_begin_job
    bcs @authored_only
    sta ZP_GM_REQ_ID
    lda #1
    sta ZP_GM_LIVE
    jmp gm_main

@authored_only:
    ldx ZP_GM_SEL
    lda gm_fb_lo,x
    sta ZP_XPTR
    lda gm_fb_hi,x
    sta ZP_XPTR+1
    jsr gm_push_str
{}    jmp gm_main

gm_step_live:
    jsr rt_step
    cmp #RT_FRAG
    beq @got_frag
    cmp #RT_DONE
    beq @got_done
    cmp #RT_CANCEL
    beq @got_cancel
    cmp #RT_BUSY
    bne :+
    jmp gm_main
:
    lda #0
    sta ZP_GM_LIVE
    jmp gm_main

@got_frag:
    lda ZP_GM_REQ_ID
    jsr rt_get_fragment
    bne :+
    jmp gm_main
:
    jsr gm_emit_tok
    jmp gm_main

@got_done:
    lda ZP_GM_REQ_ID
    jsr rt_get_fragment
    beq @done_fin
    jsr gm_emit_tok
@done_fin:
    lda #0
    sta ZP_GM_LIVE
    lda ZP_GM_DIRTY
    ora #$08
    sta ZP_GM_DIRTY
{}    jmp gm_main

@got_cancel:
    lda #0
    sta ZP_GM_LIVE
    lda #<gm_str_cancel
    sta ZP_XPTR
    lda #>gm_str_cancel
    sta ZP_XPTR+1
    jsr gm_push_str
    lda ZP_GM_DIRTY
    ora #$08
    sta ZP_GM_DIRTY
    jmp gm_main

; -----------------------------------------------------------------------------
; Helpers & Optional CRC-16 Battery SRAM (\"GM01\", $6F80)
; -----------------------------------------------------------------------------
gm_emit_tok:
    sta ZP_CNT
    ldy #0
@lp:
    lda PRG_TOK_BUF,y
    jsr gm_ring_push
    ldx GM_VOICE_LEN
    cpx #30
    bcs :+
    sta GM_VOICE_BUF,x
    inc GM_VOICE_LEN
:
    iny
    cpy ZP_CNT
    bne @lp
    rts

gm_push_str:
    ldy #0
@lp:
    lda (ZP_XPTR),y
    beq @dn
    jsr gm_ring_push
    ldx GM_VOICE_LEN
    cpx #30
    bcs :+
    sta GM_VOICE_BUF,x
    inc GM_VOICE_LEN
:
    iny
    bne @lp
@dn:
    rts

gm_ring_push:
    pha                             ; the caller also queues this character for speech
    ldx ZP_GM_R_HEAD
    sta GM_RING,x
    inx
    txa
    and #$3F
    cmp ZP_GM_R_TAIL
    beq @full
    sta ZP_GM_R_HEAD
@full:
    pla
    rts

gm_sram_load:
    lda #0
    jsr mapper_set_ram_bank
    lda PRG_SAVE_HDR+0
    cmp #'G'
    bne @def
    lda PRG_SAVE_HDR+1
    cmp #'M'
    bne @def
    lda PRG_SAVE_HDR+2
    cmp #'0'
    bne @def
    lda PRG_SAVE_HDR+3
    cmp #'1'
    bne @def
    jsr crc16_init
    ldy #0
@vl:
    lda PRG_SAVE_HDR,y
    jsr crc16_update_byte
    iny
    cpy #8
    bne @vl
    lda ZP_CRC_LO
    cmp PRG_SAVE_HDR+8
    bne @def
    lda ZP_CRC_HI
    cmp PRG_SAVE_HDR+9
    bne @def
    lda PRG_SAVE_HDR+4
    and #1
    sta ZP_GM_MODEL_ON
    lda PRG_SAVE_HDR+5
    and #1
    sta ZP_GM_AMBER
    lda PRG_SAVE_HDR+6
    sta ZP_GM_VISITS
    rts
@def:
gm_sram_save:
    lda #0
    jsr mapper_set_ram_bank
    lda #'G'
    sta PRG_SAVE_HDR+0
    lda #'M'
    sta PRG_SAVE_HDR+1
    lda #'0'
    sta PRG_SAVE_HDR+2
    lda #'1'
    sta PRG_SAVE_HDR+3
    lda ZP_GM_MODEL_ON
    sta PRG_SAVE_HDR+4
    lda ZP_GM_AMBER
    sta PRG_SAVE_HDR+5
    lda ZP_GM_VISITS
    sta PRG_SAVE_HDR+6
    lda #0
    sta PRG_SAVE_HDR+7
    jsr crc16_init
    ldy #0
@sl:
    lda PRG_SAVE_HDR,y
    jsr crc16_update_byte
    iny
    cpy #8
    bne @sl
    lda ZP_CRC_LO
    sta PRG_SAVE_HDR+8
    lda ZP_CRC_HI
    sta PRG_SAVE_HDR+9
    rts

; =============================================================================
; Bounded 60 Hz NMI Handler (Zero Mapper Writes, < 1,450 Cycles)
; =============================================================================
nmi_handler:
    pha
    txa
    pha
    tya
    pha

    lda #$01
    sta JOY1
    lda #$00
    sta JOY1
    ldx #8
    lda #0
    sta ZP_NMI_TMP0
@pad:
    lda JOY1
    lsr a
    rol ZP_NMI_TMP0
    dex
    bne @pad
    lda ZP_GM_PAD_OLD
    eor #$FF
    and ZP_NMI_TMP0
    sta ZP_NMI_TMP1
    lda ZP_NMI_TMP0
    sta ZP_GM_PAD_OLD

    lda ZP_GM_LIVE
    beq @nl
    lda ZP_NMI_TMP1
    and #$40                        ; B cancels inference cleanly!
    beq @np
    lda #1
    sta ZP_RT_CANCEL_REQ
    jmp @np
@nl:
    lda ZP_NMI_TMP1
    ora ZP_GM_PAD_NEW
    sta ZP_GM_PAD_NEW
@np:

    ; P1: Palette ($02)
    lda ZP_GM_DIRTY
    and #$02
    beq @p2
    lda ZP_GM_DIRTY
    and #$FD
    sta ZP_GM_DIRTY
    bit PPUSTATUS
    lda #$3F
    sta PPUADDR
    lda #$00
    sta PPUADDR
    ldx #0
    lda ZP_GM_AMBER
    bne @pa
@pg:
    lda gm_pal_green,x
    sta PPUDATA
    inx
    cpx #4
    bne @pg
    jmp @done
@pa:
    lda gm_pal_amber,x
    sta PPUDATA
    inx
    cpx #4
    bne @pa
    jmp @done

    ; P2: Clear 2-row live reply box ($04, rows 19 & 20)
@p2:
    lda ZP_GM_DIRTY
    and #$04
    beq @p3
    lda ZP_GM_DIRTY
    and #$FB
    sta ZP_GM_DIRTY
    lda #0
    sta ZP_GM_COL
    sta ZP_GM_ROW
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$62
    sta PPUADDR
    ldx #26
    lda #$20
@c1:
    sta PPUDATA
    dex
    bne @c1
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$82
    sta PPUADDR
    ldx #26
    lda #$20
@c2:
    sta PPUDATA
    dex
    bne @c2
    jmp @done

    ; P3: Scene Menu ($01, rows 12, 14, 16)
@p3:
    lda ZP_GM_DIRTY
    and #$01
    beq @p4
    lda ZP_GM_DIRTY
    and #$FE
    sta ZP_GM_DIRTY
    ldx #0
@ml:
    bit PPUSTATUS
    lda gm_mrow_hi,x
    sta PPUADDR
    lda gm_mrow_lo,x
    sta PPUADDR
    cpx ZP_GM_SEL
    bne @m_sp
    lda #$1E
    jmp @m_cu
@m_sp:
    lda #' '
@m_cu:
    sta PPUDATA
    lda #' '
    sta PPUDATA
    lda gm_lbl_lo,x
    sta ZP_GM_PTR
    lda gm_lbl_hi,x
    sta ZP_GM_PTR+1
    txa
    pha
    jsr gm_puts
    pla
    tax
    inx
    cpx #3
    bne @ml
    jmp @done

    ; P4: Status bar ($08, row 23)
@p4:
    lda ZP_GM_DIRTY
    and #$08
    beq @drain
    lda ZP_GM_DIRTY
    and #$F7
    sta ZP_GM_DIRTY
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$E2
    sta PPUADDR
    lda ZP_GM_MODEL_ON
    beq @st_off
    lda #<gm_st_on
    sta ZP_GM_PTR
    lda #>gm_st_on
    sta ZP_GM_PTR+1
    jmp @st_p
@st_off:
    lda #<gm_st_off
    sta ZP_GM_PTR
    lda #>gm_st_off
    sta ZP_GM_PTR+1
@st_p:
    jsr gm_puts
    jmp @done

@drain:
    ldx #4
@dlp:
    lda ZP_GM_R_TAIL
    cmp ZP_GM_R_HEAD
    beq @done
    tay
    lda GM_RING,y
    pha
    iny
    tya
    and #$3F
    sta ZP_GM_R_TAIL
    pla
    cmp #$20
    bcc @dnx
    cmp #$7F
    bcs @dnx
    ldy ZP_GM_ROW
    cpy #2
    bcs @dnx
    pha
    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda gm_out_lo,y
    clc
    adc ZP_GM_COL
    sta PPUADDR
    pla
    sta PPUDATA
    inc ZP_GM_COL
    lda ZP_GM_COL
    cmp #26
    bcc @dnx
    lda #0
    sta ZP_GM_COL
    inc ZP_GM_ROW
@dnx:
    dex
    bne @dlp

@done:
    bit PPUSTATUS
    lda #0
    sta PPUSCROLL
    sta PPUSCROLL
    lda #$80
    sta PPUCTRL
    pla
    tay
    pla
    tax
    pla
    rti

irq_handler:
    rti

; -----------------------------------------------------------------------------
; Static 2bpp Diorama & Frame (PPU off at boot)
; -----------------------------------------------------------------------------
gm_draw_static:
    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$42
    sta PPUADDR
    lda #<gm_hdr_str
    sta ZP_GM_PTR
    lda #>gm_hdr_str
    sta ZP_GM_PTR+1
    jsr gm_puts

    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$82
    sta PPUADDR
    lda #<gm_sub_str
    sta ZP_GM_PTR
    lda #>gm_sub_str
    sta ZP_GM_PTR+1
    jsr gm_puts

    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$C2
    sta PPUADDR
    lda #<gm_art_r0
    sta ZP_GM_PTR
    lda #>gm_art_r0
    sta ZP_GM_PTR+1
    jsr gm_puts

    bit PPUSTATUS
    lda #$20
    sta PPUADDR
    lda #$E2
    sta PPUADDR
    lda #<gm_art_r1
    sta ZP_GM_PTR
    lda #>gm_art_r1
    sta ZP_GM_PTR+1
    jsr gm_puts

    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$42
    sta PPUADDR
    lda #<gm_box_top
    sta ZP_GM_PTR
    lda #>gm_box_top
    sta ZP_GM_PTR+1
    jsr gm_puts

    bit PPUSTATUS
    lda #$22
    sta PPUADDR
    lda #$A2
    sta PPUADDR
    lda #<gm_box_bot
    sta ZP_GM_PTR
    lda #>gm_box_bot
    sta ZP_GM_PTR+1
    jsr gm_puts

    bit PPUSTATUS
    lda #$23
    sta PPUADDR
    lda #$42
    sta PPUADDR
    lda #<gm_ctrl_str
    sta ZP_GM_PTR
    lda #>gm_ctrl_str
    sta ZP_GM_PTR+1
    jmp gm_puts

gm_puts:
    ldy #0
@lp:
    lda (ZP_GM_PTR),y
    beq @dn
    sta PPUDATA
    iny
    bne @lp
@dn:
    rts

gm_pal_amber:   .byte $0F, $17, $27, $37
gm_mrow_hi:     .byte $21, $21, $22
gm_mrow_lo:     .byte $82, $C2, $02
gm_out_lo:      .byte $62, $82
gm_box_top:     .byte $E0,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1,$E2, 0
gm_box_bot:     .byte $E5,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E6,$E7, 0
gm_st_on:       .byte \"MODEL:ON  6502 LIVE READY   \", 0
gm_st_off:      .byte \"MODEL:OFF AUTHORED FALLBACK \", 0
gm_str_cancel:  .byte \"[CANCELLED]                 \", 0
gm_ctrl_str:    .byte \"A:RUN B:STOP SEL:AI ST:PAL  \", 0

{}

{}
.include \"src/runtime/tokens4nes_rt_bundle.inc\"
",
        spec.slug,
        sram_load,
        sram_save,
        sram_save,
        sram_save,
        voice_call,
        voice_call,
        scene_block,
        voice_inc,
    )
}

pub fn scaffold_game(
    spec: &GameSpec,
    out_dir: &Path,
    tok: Option<&Tokenizer>,
    force: bool,
) -> Result<(PathBuf, PathBuf), String> {
    let rom_s = out_dir.join(format!("rom_{}_sxrom.s", spec.slug));
    let game_inc = out_dir.join(format!("{}.inc", spec.slug));
    let meta_json = out_dir.join("game_maker.json");
    if !force && (rom_s.exists() || game_inc.exists() || meta_json.exists()) {
        return Err(format!(
            "refusing to overwrite existing game in {} (pass --force or pick a fresh --out)",
            out_dir.display()
        ));
    }
    fs::create_dir_all(out_dir)
        .map_err(|e| format!("failed to create {}: {}", out_dir.display(), e))?;

    let inc_rel = format!("{}.inc", spec.slug);
    let stage = crate::run_directory::RunDirectory::create(out_dir)?;
    let entry = stage.0.join("entry");
    let code = stage.0.join("code");
    let description = stage.0.join("meta");
    fs::write(&entry, render_rom_s(&spec.slug, &inc_rel))
        .map_err(|e| format!("failed to write {}: {}", rom_s.display(), e))?;
    fs::write(&code, render_game_inc(spec, tok))
        .map_err(|e| format!("failed to write {}: {}", game_inc.display(), e))?;
    let meta = format!(
        "{{\n  \"slug\": \"{}\",\n  \"title\": \"{}\",\n  \"genre\": \"{}\",\n  \"voice\": {},\n  \"sram\": {},\n  \"rom_src\": \"rom_{}_sxrom.s\",\n  \"inc_src\": \"{}.inc\"\n}}\n",
        json_escape(&spec.slug),
        json_escape(&spec.title),
        spec.genre.as_str(),
        spec.voice,
        spec.sram,
        json_escape(&spec.slug),
        json_escape(&spec.slug),
    );
    fs::write(&description, meta)
        .map_err(|e| format!("failed to write {}: {}", meta_json.display(), e))?;
    crate::run_directory::publish(&[(&entry,&rom_s),(&code,&game_inc),(&description,&meta_json)],force,None)?;
    Ok((rom_s, game_inc))
}

fn static_6502_check(source_dir: &Path) -> Result<(PathBuf, PathBuf, bool), String> {
    let mut rom_s: Option<PathBuf> = None;
    let mut includes = Vec::new();
    let mut voice_expected = false;

    let entries = fs::read_dir(source_dir)
        .map_err(|e| format!("cannot read source dir {}: {}", source_dir.display(), e))?;
    for ent in entries {
        let ent = ent.map_err(|e| format!("dir read error: {}", e))?;
        let p = ent.path();
        if ent.file_type().map_err(|e| e.to_string())?.is_symlink() {
            return Err(format!("symlink in source: {}", p.display()));
        }
        if !p.is_file() {
            continue;
        }
        let name = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let ext = p
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "s" => {
                if name.starts_with("rom_") && name.ends_with("_sxrom.s")
                    && rom_s.replace(p.clone()).is_some()
                {
                    return Err("multiple cartridge entry points in source directory".into());
                }
            }
            "inc" => {
                includes.push(p.clone());
            }
            "json" | "md" => continue,
            other => {
                return Err(format!(
                    "[R1] forbidden non-assembly file '{}' (.{}) in 6502 cartridge directory",
                    name, other
                ));
            }
        }
        let content =
            fs::read_to_string(&p).map_err(|e| format!("failed to read {}: {}", p.display(), e))?;
        if content.contains("dac_speech.inc") {
            voice_expected = true;
        }
        // Enforce core language and period-hardware gates on generated assembly
        let lower = content.to_ascii_lowercase();
        for bad in [
            "cc65",
            ".import sp",
            "pushax",
            "popax",
            "$5020",
            "$4200",
            "$4800",
        ] {
            if lower.contains(bad) {
                return Err(format!(
                    "[R2/R4] forbidden symbol or non-period hardware register '{}' in {}",
                    bad, name
                ));
            }
        }
    }

    let rom_s = rom_s.ok_or_else(|| {
        format!(
            "no rom_*_sxrom.s entrypoint found in {}",
            source_dir.display()
        )
    })?;
    let name = rom_s.file_name().and_then(|s| s.to_str()).unwrap();
    let slug = name
        .strip_prefix("rom_")
        .and_then(|s| s.strip_suffix("_sxrom.s"))
        .filter(|s| !s.is_empty())
        .ok_or("invalid cartridge entry filename")?;
    let primary = format!("{slug}.inc");
    let inc_f = source_dir.join(&primary);
    if !includes.contains(&inc_f)
        || fs::symlink_metadata(&inc_f)
            .map_err(|e| e.to_string())?
            .is_symlink()
    {
        return Err(format!("missing primary cartridge source {primary}"));
    }
    let entry = fs::read_to_string(&rom_s).map_err(|e| e.to_string())?;
    let mut bound = false;
    for line in entry.lines() {
        if let Some(path) = line
            .trim()
            .strip_prefix(".include")
            .and_then(|v| v.trim().split('"').nth(1))
        {
            let path = Path::new(path);
            if path.file_name() == inc_f.file_name() {
                let actual = [source_dir.join(path), path.to_owned()]
                    .into_iter()
                    .find(|p| p.is_file());
                if actual.and_then(|p| p.canonicalize().ok()) != inc_f.canonicalize().ok() {
                    return Err(format!(
                        "entry uses a different copy of {primary}; use a sibling include"
                    ));
                }
                bound = true;
            }
        }
    }
    if !bound {
        return Err(format!("entry does not include {primary}"));
    }
    Ok((rom_s, inc_f, voice_expected))
}

// ca65 writes make-escaped paths and separates the target from the active
// dependency list with a colon and tab. Conditional inactive includes are absent.
fn verify_dependencies(
    path: &Path,
    cwd: &Path,
    root: &Path,
    primary: &Path,
    entry: &Path,
    tables: &Path,
) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let (_, inputs) = text
        .lines()
        .next()
        .and_then(|line| line.split_once(":\t"))
        .ok_or("missing assembler input list")?;
    let mut names = Vec::new();
    let mut word = String::new();
    let mut escaped = false;
    for ch in inputs.chars().chain(std::iter::once(' ')) {
        if escaped {
            word.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch.is_whitespace() {
            if !word.is_empty() {
                names.push(std::mem::take(&mut word));
            }
        } else {
            word.push(ch);
        }
    }
    let primary = primary.canonicalize().map_err(|e| e.to_string())?;
    let entry = entry.canonicalize().map_err(|e| e.to_string())?;
    let runtime = root.join("src").canonicalize().map_err(|e| e.to_string())?;
    let tables = tables.canonicalize().map_err(|e| e.to_string())?;
    let mut saw_primary = false;
    for name in names {
        let dep = cwd.join(name).canonicalize().map_err(|e| e.to_string())?;
        saw_primary |= dep == primary;
        let ext = dep.extension().and_then(|x| x.to_str());
        let table = dep.parent() == Some(&tables)
            && (ext == Some("bin") || dep.file_name().is_some_and(|n| n == "table_defs.inc"));
        let sibling = dep.parent() == primary.parent() && ext == Some("inc");
        if !(dep == entry || sibling || table || (dep.starts_with(&runtime) && ext == Some("inc")))
        {
            return Err(format!("unapproved assembled input {}", dep.display()));
        }
    }
    if !saw_primary {
        return Err("assembler did not consume the audited primary source".into());
    }
    Ok(())
}

fn check_maker_routes(
    rom: &Path,
    source: &Path,
    tables: &Path,
    live: &crate::nes_emu::RunResult,
) -> Result<(), String> {
    let assembly = fs::read_to_string(source).map_err(|e| e.to_string())?;
    let declaration = |label: &str| {
        assembly
            .lines()
            .filter_map(|line| {
                line.trim()
                    .strip_prefix(label)
                    .and_then(|tail| tail.strip_prefix(':'))
            })
            .next()
            .ok_or_else(|| format!("missing scenario declaration {label}"))
    };
    let prompt: Vec<usize> = declaration("gm_p1")?
        .trim()
        .strip_prefix(".word")
        .ok_or("scene 2 prompt requires a token list")?
        .split(';')
        .next()
        .unwrap_or("")
        .split(',')
        .map(|id| {
            id.trim()
                .parse()
                .map_err(|_| format!("invalid scene token {id}"))
        })
        .collect::<Result<_, _>>()?;
    if prompt.is_empty()
        || prompt.len() + 4 > crate::ref_model::MAX_POS
        || prompt.iter().any(|&id| id >= 512)
    {
        return Err("invalid scene 2 prompt bounds".into());
    }
    let mut oracle = crate::ref_model::IntTransformer::load(tables)?;
    let expected = oracle.expected_tuples(&prompt, 4);
    if !live
        .tokens
        .iter()
        .map(|t| (t.pos, t.id, t.crc))
        .eq(expected)
        || live.cpu_ram[0xB0] != 1
        || live.cpu_ram[0xBE] != 1
        || live.cpu_ram[0xB3] != 0
        || live.nametable[0x1C2] != 0x1E
    {
        return Err(
            "live scene 2 changed the player selection, visits, cursor or exact token stream"
                .into(),
        );
    }
    // Every generated menu has three scenes and a wrapping cursor. Observe
    // each directed edge with its own clean boot so a stale line cannot pass.
    for start in 0..3usize {
        for (button, delta) in [(4, 1), (8, 2)] {
            let dest = (start + delta) % 3;
            let label = format!("gm_fb{dest}");
            let line = declaration(&label)?.split('"').nth(1)
                .ok_or_else(|| format!("missing authored line for scene {dest}"))?.trim_end();
            if line.is_empty() { return Err(format!("empty authored scene {dest}")); }
            let mut taps = vec![(210, 32), (212, 0)];
            for i in 0..start as u32 {
                taps.extend([(230 + 10*i, 4), (232 + 10*i, 0)]);
            }
            taps.extend([(280, button), (282, 0), (300, 128), (302, 0)]);
            let run = run_nes_rom(rom, RunConfig {pad_events:taps, max_frames:365, ..Default::default()})?;
            let cursor = 0x182 + 64 * dest;
            if run.saw_busy || !run.tokens.is_empty() || run.cpu_ram[0xb0] as usize != dest ||
                run.cpu_ram[0xbe] != 1 || run.nametable[cursor] != 0x1e ||
                run.nametable[0x262..0x27c] != *format!("{line:<26}").as_bytes() ||
                run.max_nmi_cyc > NTSC_VBLANK_BUDGET {
                return Err(format!("model-off edge {start} to {dest} failed to open {line:?}"));
            }
        }
    }
    let fallback = declaration("gm_fb2")?
        .split('"')
        .nth(1)
        .ok_or("missing authored scene 3 line")?
        .trim_end();
    if fallback.is_empty() {
        return Err("empty authored scene 3".into());
    }
    // Open scene 2, then navigate to scene 3 and read its authored text. Run
    // twice, once after cancelling a live request and once entirely model-off.
    for cancel in [false, true] {
        let mut taps = vec![(220, 0x04), (222, 0)];
        if !cancel {
            taps.extend([(230, 0x20), (232, 0)]);
        }
        taps.extend([(240, 0x80), (242, 0)]);
        if cancel {
            taps.extend([(420, 0x40), (422, 0), (1100, 0x20), (1102, 0)]);
        }
        taps.extend([(1140, 0x04), (1142, 0), (1180, 0x80), (1182, 0)]);
        let run = run_nes_rom(
            rom,
            RunConfig {
                pad_events: taps,
                max_frames: 1350,
                ..Default::default()
            },
        )?;
        if run.saw_cancel != cancel
            || run.saw_busy != cancel
            || run.cpu_ram[0xB0] != 2
            || run.cpu_ram[0xB1] != 0
            || run.cpu_ram[0xB3] != 0
            || run.cpu_ram[0xBE] != 2
            || run.nametable[0x202] != 0x1E
            || !run.tokens.is_empty()
            || !run.nametable[0x262..0x27C].starts_with(fallback.as_bytes())
            || run.max_nmi_cyc > NTSC_VBLANK_BUDGET
        {
            return Err(format!(
                "authored progression failed after {}: scene {}, visits {}, expected {fallback:?}",
                if cancel { "cancel" } else { "model-off start" },
                run.cpu_ram[0xB0],
                run.cpu_ram[0xBE]
            ));
        }
    }
    Ok(())
}

pub fn verify_game(
    source_dir: &Path,
    repo_root: &Path,
    model_path: &Path,
    tok_path: &Path,
    out_dir: &Path,
    capture_path: Option<&Path>,
) -> VerifyReport {
    let fail = |stage: &str, msg: String| VerifyReport {
        ok: false,
        stage: stage.to_string(),
        rom_path: None,
        rom_sha256: None,
        worst_nmi_cyc: 0,
        live_tokens: 0,
        dac_writes: 0,
        capture_path: None,
        diagnostics: msg,
    };

    let (rom_s, inc_f, _) = match static_6502_check(source_dir) {
        Ok(v) => v,
        Err(e) => return fail("static_audit", e),
    };

    let stem = rom_s
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("custom_game")
        .to_string();
    let abs_out = if out_dir.is_absolute() {
        out_dir.to_path_buf()
    } else {
        repo_root.join(out_dir)
    };
    if let Err(e) = fs::create_dir_all(&abs_out) {
        return fail("stage", format!("cannot create output directory: {e}"));
    }
    let stage = match crate::run_directory::RunDirectory::create(&abs_out) {
        Ok(stage) => stage,
        Err(e) => return fail("stage", e),
    };
    let stage_dir = &stage.0;
    let stage_obj = stage_dir.join(format!("{}.o", stem));
    let stage_rom = stage_dir.join(format!("{}.nes", stem));
    let stage_map = stage_dir.join(format!("{}.map", stem));
    let final_rom = abs_out.join(format!("{}.nes", stem));
    let final_map = abs_out.join(format!("{}.map", stem));


    let table_inc_root=stage_dir.to_path_buf();
    if let Err(e)=convert::convert_stock_checkpoint(model_path,tok_path,&stage_dir.join("tables"),false,false) {
        return fail("convert",e);
    }

    let abs_src_dir = if source_dir.is_absolute() {
        source_dir.to_path_buf()
    } else {
        repo_root.join(source_dir)
    };
    let snapshot=stage_dir.join("source");
    let copy = (|| -> Result<(PathBuf,PathBuf,bool),String> {
        fs::create_dir(&snapshot).map_err(|e|e.to_string())?;
        for entry in fs::read_dir(&abs_src_dir).map_err(|e|e.to_string())? {
            let entry=entry.map_err(|e|e.to_string())?;
            if entry.file_type().map_err(|e|e.to_string())?.is_file()
                && matches!(entry.path().extension().and_then(|v|v.to_str()),Some("s"|"inc")) {
                fs::copy(entry.path(),snapshot.join(entry.file_name())).map_err(|e|e.to_string())?;
            }
        }
        let file=snapshot.join(rom_s.file_name().ok_or("missing source filename")?);
        let code=fs::read_to_string(&file).map_err(|e|e.to_string())?;
        let mut normalized=String::new();
        for line in code.lines() {
            let path=line.trim().strip_prefix(".include").and_then(|tail|tail.trim().split('"').nth(1));
            if let Some(path)=path.filter(|v|Path::new(v).file_name()==inc_f.file_name()) {
                let sibling=inc_f.file_name().unwrap().to_str().ok_or("non-UTF8 include")?;
                normalized.push_str(&line.replacen(&format!("\"{path}\""),&format!("\"{sibling}\""),1));
            } else { normalized.push_str(line); }
            normalized.push('\n');
        }
        fs::write(file,normalized).map_err(|e|e.to_string())?;
        static_6502_check(&snapshot)
    })();
    let (abs_rom_s,inc_f,voice_expected)=match copy {Ok(v)=>v,Err(e)=>return fail("static_audit",e)};
    let deps=stage_dir.join("inputs.mk");
    let mut ca = Command::new("ca65");
    ca
        .current_dir(stage_dir)
        .arg("-t")
        .arg("none")
        .arg("-I")
        .arg(&snapshot)
        .arg("-I")
        .arg(&table_inc_root)
        .arg("--bin-include-dir")
        .arg(&table_inc_root)
        .arg("-I")
        .arg(repo_root)
        .arg("--bin-include-dir")
        .arg(repo_root)
        .arg("--create-full-dep").arg(&deps)
        .arg(&abs_rom_s)
        .arg("-o")
        .arg(&stage_obj)
        .stdin(Stdio::null());
    // A model-written .include of a device or pipe would block ca65 forever; the
    // dependency check only runs afterwards, so bound the assembler instead.
    let ca = output_within(&mut ca, std::time::Duration::from_secs(60));
    match ca {
        Ok(out) if out.status.success() => {}
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return fail("ca65", err);
        }
        Err(e) => {
            return fail("ca65", format!("failed to invoke ca65: {}", e));
        }
    }

    if let Err(e) = verify_dependencies(&deps, stage_dir, repo_root, &inc_f, &abs_rom_s, &table_inc_root.join("tables")) { return fail("source_binding", e); }
    let ld = Command::new("ld65")
        .current_dir(repo_root)
        .arg("-C")
        .arg(repo_root.join("cfg/sxrom.cfg"))
        .arg(&stage_obj)
        .arg("-o")
        .arg(&stage_rom)
        .arg("-m")
        .arg(&stage_map)
        .output();
    match ld {
        Ok(out) if out.status.success() => {}
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return fail("ld65", err);
        }
        Err(e) => {
            return fail("ld65", format!("failed to invoke ld65: {}", e));
        }
    }

    let rep = match nes2::verify_nes2_file(&stage_rom) {
        Ok(r) => r,
        Err(e) => {
            return fail("nes2_header", e);
        }
    };

    match preflight::run_preflight(&stage_rom, Some(&stage_map), None) {
        Ok(pf) if pf.passed => {}
        Ok(pf) => {
            let msgs: Vec<String> = pf
                .findings
                .into_iter()
                .filter(|c| c.status == preflight::RuleStatus::Fail)
                .map(|c| format!("{}: {}", c.rule_id, c.message))
                .collect();
            return fail("preflight", msgs.join("; "));
        }
        Err(e) => {
            return fail("preflight", e);
        }
    }

    // Boot in pure-Rust cycle-accurate NES 2.0 emulator and verify live 4-token inference + NMI budget!
    // Wait until frame 220 so rt_init's 32 KiB ROM self-test CRC completes before sending pad edges.
    let pad_events = vec![
        (220, 0x04), // DOWN -> select scene 2
        (222, 0x00),
        (240, 0x80), // A -> run live 4-token stories260K burst (+ optional $4011 voice!)
        (242, 0x00),
    ];
    let emu_res = run_nes_rom(
        &stage_rom,
        RunConfig {
            pad_events,
            max_frames: 9800,
            max_gen_tokens: 0,
            capture_frame_at: capture_path.map(|_| 9790),
            record_apu: true,
            ..Default::default()
        },
    );
    let emu = match emu_res {
        Ok(r) => r,
        Err(e) => {
            return fail("emulate", e);
        }
    };

    let dac_writes = emu
        .apu_writes
        .iter()
        .filter(|(_, addr, _)| *addr == 0x4011)
        .count();

    if emu.max_nmi_cyc > NTSC_VBLANK_BUDGET {
        return VerifyReport {
            ok: false,
            stage: "nmi_budget".to_string(),
            rom_path: None,
            rom_sha256: Some(rep.rom_sha256),
            worst_nmi_cyc: emu.max_nmi_cyc,
            live_tokens: emu.tokens.len(),
            dac_writes,
            capture_path: None,
            diagnostics: format!(
                "NMI VBlank overrun: {} cycles > {} cycle NTSC budget (split nametable redraws across frames)",
                emu.max_nmi_cyc, NTSC_VBLANK_BUDGET
            ),
        };
    }

    if emu.tokens.len() < 4 {
        return VerifyReport {
            ok: false,
            stage: "live_llm".to_string(),
            rom_path: None,
            rom_sha256: Some(rep.rom_sha256),
            worst_nmi_cyc: emu.max_nmi_cyc,
            live_tokens: emu.tokens.len(),
            dac_writes,
            capture_path: None,
            diagnostics: format!(
                "expected >= 4 live stories260K tokens on A-press, got {} (check rt_begin_job / prompt tokens)",
                emu.tokens.len()
            ),
        };
    }

    if voice_expected && dac_writes == 0 {
        return VerifyReport {
            ok: false,
            stage: "dac_voice".to_string(),
            rom_path: None,
            rom_sha256: Some(rep.rom_sha256),
            worst_nmi_cyc: emu.max_nmi_cyc,
            live_tokens: emu.tokens.len(),
            dac_writes: 0,
            capture_path: None,
            diagnostics: "voice enabled (dac_speech.inc included) but 0 $4011 DAC writes occurred".to_string(),
        };
    }

    if let Err(reason) = check_maker_routes(&stage_rom, &inc_f, &table_inc_root.join("tables"), &emu) {
        return fail("controller_routes", reason);
    }
    let staged_capture = stage_dir.join("preview.png");
    let mut files = vec![(stage_rom.as_path(), final_rom.as_path()), (stage_map.as_path(), final_map.as_path())];
    if let Some(cp) = capture_path {
        let Some(rgb) = emu.captured_fb.as_ref() else {
            return fail("capture", "no framebuffer was captured".into());
        };
        if let Err(e) = png_rgb24::<4>(rgb)
            .and_then(|png| fs::write(&staged_capture, png).map_err(|e| e.to_string()))
        {
            return fail("capture", e);
        }
        files.push((&staged_capture, cp));
    }
    if let Err(e) = crate::run_directory::publish(&files, true, Some(&abs_src_dir)) {
        return fail("publish", e);
    }

    VerifyReport {
        ok: true,
        stage: "pass".to_string(),
        rom_path: Some(final_rom),
        rom_sha256: Some(rep.rom_sha256),
        worst_nmi_cyc: emu.max_nmi_cyc,
        live_tokens: emu.tokens.len(),
        dac_writes,
        capture_path: capture_path.map(Path::to_path_buf),
        diagnostics: format!(
            "PASS: {}/4 live tokens, worst_nmi={} cyc (<={}), dac_writes={}",
            emu.tokens.len(),
            emu.max_nmi_cyc,
            NTSC_VBLANK_BUDGET,
            dac_writes
        ),
    }
}

// =============================================================================
// Local / BYOK OpenAI-Compatible Coding Model Transport (Ollama / OpenRouter)
// =============================================================================

/// A bearer key may cross the network only over TLS. Plain http is accepted for
/// a key only when the host is this machine.
fn check_key_transport(endpoint: &str, has_key: bool) -> Result<(), String> {
    if !has_key || endpoint.starts_with("https://") {
        return Ok(());
    }
    let rest = endpoint.strip_prefix("http://").unwrap_or(endpoint);
    let authority = rest.split('/').next().unwrap_or("");
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = if host.starts_with('[') {
        host.split(']').next().unwrap_or("").trim_start_matches('[')
    } else {
        host.split(':').next().unwrap_or("")
    };
    if matches!(host, "localhost" | "127.0.0.1" | "::1") {
        Ok(())
    } else {
        Err(format!("refusing to send an API key over plain http to {host}; use https"))
    }
}

fn resolve_endpoint(provider: &str, custom_endpoint: Option<&str>) -> Result<String, String> {
    let raw = match custom_endpoint {
        Some(ep) => ep.trim().to_string(),
        None => match provider {
            "ollama" => "http://localhost:11434/v1/chat/completions".to_string(),
            "openrouter" => "https://openrouter.ai/api/v1/chat/completions".to_string(),
            "openai" => {
                return Err("--provider openai requires explicit --endpoint <url> (e.g. http://localhost:1234/v1)".to_string());
            }
            "mock" => return Ok("mock://offline".to_string()),
            other => {
                return Err(format!(
                    "unknown provider '{}' (expected: ollama | openrouter | openai | mock)",
                    other
                ));
            }
        },
    };
    if !raw.starts_with("http://") && !raw.starts_with("https://") {
        return Err(format!(
            "invalid endpoint '{}': must start with http:// or https://",
            raw
        ));
    }
    if raw.ends_with("/chat/completions") {
        Ok(raw)
    } else if raw.ends_with('/') {
        Ok(format!("{}chat/completions", raw))
    } else {
        Ok(format!("{}/chat/completions", raw))
    }
}

fn extract_json_string_after(haystack: &str, needle: &str) -> Option<String> {
    let idx = haystack.find(needle)?;
    let rest = &haystack[idx + needle.len()..];
    let qstart = rest.find('"')?;
    let bytes = &rest.as_bytes()[qstart + 1..];
    let mut out = String::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            match bytes[i + 1] {
                b'n' => out.push('\n'),
                b'r' => out.push('\r'),
                b't' => out.push('\t'),
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'/' => out.push('/'),
                b'u' if i + 5 < bytes.len() => {
                    if let Ok(hex) = std::str::from_utf8(&bytes[i + 2..i + 6])
                        && let Ok(code) = u32::from_str_radix(hex, 16)
                        && let Some(ch) = char::from_u32(code)
                    {
                        out.push(ch);
                    }
                    i += 6;
                    continue;
                }
                other => out.push(other as char),
            }
            i += 2;
        } else if bytes[i] == b'"' {
            return Some(out);
        } else {
            out.push(bytes[i] as char);
            i += 1;
        }
    }
    None
}

fn call_chat_completions(
    endpoint: &str,
    model: &str,
    api_key: Option<&str>,
    messages: &[(String, String)],
) -> Result<String, String> {
    let mut msg_json = String::from("[");
    for (idx, (role, content)) in messages.iter().enumerate() {
        if idx > 0 {
            msg_json.push(',');
        }
        msg_json.push_str(&format!(
            "{{\"role\":\"{}\",\"content\":\"{}\"}}",
            json_escape(role),
            json_escape(content)
        ));
    }
    msg_json.push(']');

    let payload = format!(
        "{{\"model\":\"{}\",\"temperature\":0.2,\"messages\":{}}}",
        json_escape(model),
        msg_json
    );

    // Pass URL, headers, and API key via curl stdin config (-K -) so credentials
    // never appear in process arguments or shell history. Reject characters that
    // curl's config parser would treat as escapes, quotes or new directives.
    let config_safe = |s: &str| !s.chars().any(|c| c.is_control() || c == '"' || c == '\\');
    if !config_safe(endpoint) {
        return Err("endpoint contains a quote, backslash or control character".into());
    }
    if api_key.is_some_and(|key| key.is_empty() || !config_safe(key)) {
        return Err("API key is empty or contains a quote, backslash or control character".into());
    }
    check_key_transport(endpoint, api_key.is_some())?;
    let mut cfg = format!(
        "url = \"{}\"\nheader = \"Content-Type: application/json\"\n",
        endpoint
    );
    if let Some(key) = api_key {
        cfg.push_str(&format!("header = \"Authorization: Bearer {}\"\n", key));
    }
    if endpoint.contains("openrouter.ai") {
        cfg.push_str("header = \"X-Title: tokens4nes-game-maker\"\n");
    }

    // The body holds the idea, conversation and possibly the cartridge source.
    // Keep it in a private 0700 run directory that is removed on return.
    let body_dir = crate::run_directory::RunDirectory::create(&env::temp_dir())?;
    let tmp_body = body_dir.0.join("request.json");
    fs::write(&tmp_body, &payload)
        .map_err(|e| format!("failed to write temp request body: {}", e))?;

    let mut child = Command::new("curl")
        .arg("-q") // ignore ~/.curlrc (proxies or traces could expose the key)
        .arg("-sS")
        .arg("--max-time")
        .arg("180")
        .arg("--max-filesize")
        .arg("4194304")
        .arg("-K")
        .arg("-")
        .arg("-X")
        .arg("POST")
        .arg("--data-binary")
        .arg(format!("@{}", tmp_body.display()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            let _ = fs::remove_file(&tmp_body);
            format!("failed to invoke curl: {}", e)
        })?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(cfg.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| {
        let _ = fs::remove_file(&tmp_body);
        format!("curl wait error: {}", e)
    })?;
    let _ = fs::remove_file(&tmp_body);

    if !out.status.success() {
        return Err(format!(
            "HTTP request to {} failed: {}",
            endpoint,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let body = String::from_utf8_lossy(&out.stdout).to_string();
    if let Some(content) = extract_json_string_after(&body, "\"content\":") {
        Ok(content)
    } else {
        Err(format!(
            "model response missing assistant content (raw: {})",
            body.chars().take(280).collect::<String>()
        ))
    }
}

fn parse_structured_spec(reply: &str, base: &GameSpec) -> (GameSpec, Option<String>) {
    let mut spec = base.clone();
    let mut raw_asm_patch: Option<String> = None;

    for line in reply.lines() {
        let trimmed = line.trim();
        let Some((k, v)) = trimmed.split_once(':') else {
            continue;
        };
        let key = k.trim().to_ascii_uppercase();
        let val = v.trim();
        if val.is_empty() {
            continue;
        }
        match key.as_str() {
            "TITLE" => spec.title = sanitize_nes_ascii(val, 22),
            "SUBTITLE" => spec.subtitle = sanitize_nes_ascii(val, 26),
            "PALETTE" => {
                if let Ok(palette) = CartPalette::parse(val) { spec.palette = palette; }
            }
            "SCENE1_LABEL" => spec.scenes[0].label = sanitize_nes_ascii(val, 24),
            "SCENE1_PROMPT" => spec.scenes[0].prompt_text = sanitize_nes_ascii(val, 24),
            "SCENE1_FALLBACK" => spec.scenes[0].fallback = sanitize_nes_ascii(val, 26),
            "SCENE2_LABEL" => spec.scenes[1].label = sanitize_nes_ascii(val, 24),
            "SCENE2_PROMPT" => spec.scenes[1].prompt_text = sanitize_nes_ascii(val, 24),
            "SCENE2_FALLBACK" => spec.scenes[1].fallback = sanitize_nes_ascii(val, 26),
            "SCENE3_LABEL" => spec.scenes[2].label = sanitize_nes_ascii(val, 24),
            "SCENE3_PROMPT" => spec.scenes[2].prompt_text = sanitize_nes_ascii(val, 24),
            "SCENE3_FALLBACK" => spec.scenes[2].fallback = sanitize_nes_ascii(val, 26),
            "TEST_INJECT_ASM_LINE" => raw_asm_patch = Some(val.to_string()),
            _ => {}
        }
    }
    (spec, raw_asm_patch)
}

fn extract_fenced_asm(reply: &str) -> Option<String> {
    let start = reply.find("```")?;
    let after = &reply[start + 3..];
    let nl = after.find('\n')?;
    let body = &after[nl + 1..];
    let end = body.find("```")?;
    Some(body[..end].to_string())
}

fn patch_scene_data_in_inc(
    inc_path: &Path,
    spec: &GameSpec,
    tok: Option<&Tokenizer>,
    extra_line: Option<&str>,
) -> Result<(), String> {
    let existing = fs::read_to_string(inc_path)
        .map_err(|e| format!("failed to read {}: {}", inc_path.display(), e))?;
    let begin = "; === BEGIN GAME MAKER SCENE DATA ===";
    let end = "; === END GAME MAKER SCENE DATA ===";
    let b_idx = existing
        .find(begin)
        .ok_or_else(|| "missing BEGIN GAME MAKER SCENE DATA marker".to_string())?;
    let e_idx = existing
        .find(end)
        .ok_or_else(|| "missing END GAME MAKER SCENE DATA marker".to_string())?;
    let mut block = render_scene_data_block(spec, tok);
    if let Some(line) = extra_line {
        block = block.replace(end, &format!("{}\n{}", line, end));
    }
    let updated = format!(
        "{}{}{}",
        &existing[..b_idx],
        block,
        &existing[e_idx + end.len()..]
    );
    fs::write(inc_path, updated)
        .map_err(|e| format!("failed to write {}: {}", inc_path.display(), e))
}

fn mock_coding_model_reply(idea: &str, iter: usize) -> String {
    let title = sanitize_nes_ascii(&idea.to_ascii_uppercase(), 20);
    let title = if title.is_empty() {
        "STARLIGHT HARBOR".to_string()
    } else {
        title
    };
    if iter == 1 {
        // Deliberately inject an invalid 6502 mnemonic on iteration 1 to exercise the
        // automated ca65 diagnostic -> model self-repair loop offline!
        format!(
            "TITLE: {}\nSUBTITLE: 6502 AGENT GAME MAKER\nPALETTE: amber\nSCENE1_LABEL: MOONLIGHT PIER\nSCENE1_PROMPT: Once upon\nSCENE1_FALLBACK: PIER LANTERN GLOWS SOFTLY.\nSCENE2_LABEL: RADIO SHACK\nSCENE2_PROMPT: One day\nSCENE2_FALLBACK: STATIC HUMS ON BAND FOUR.\nSCENE3_LABEL: GREENHOUSE LOG\nSCENE3_PROMPT: Lily had\nSCENE3_FALLBACK: NIGHT BLOOMS OPEN SLOWLY.\nTEST_INJECT_ASM_LINE:     BOGUS_6502_OPCODE #$FF\n",
            title
        )
    } else {
        // Iteration 2 removes the invalid mnemonic after reading ca65's stderr!
        format!(
            "TITLE: {}\nSUBTITLE: 6502 AGENT GAME MAKER\nPALETTE: amber\nSCENE1_LABEL: MOONLIGHT PIER\nSCENE1_PROMPT: Once upon\nSCENE1_FALLBACK: PIER LANTERN GLOWS SOFTLY.\nSCENE2_LABEL: RADIO SHACK\nSCENE2_PROMPT: One day\nSCENE2_FALLBACK: STATIC HUMS ON BAND FOUR.\nSCENE3_LABEL: GREENHOUSE LOG\nSCENE3_PROMPT: Lily had\nSCENE3_FALLBACK: NIGHT BLOOMS OPEN SLOWLY.\n",
            title
        )
    }
}

fn build_prompt_bundle(idea: &str, genre: Genre, full_asm: bool) -> (String, String) {
    let sys = if full_asm {
        "You are a 6502 NES homebrew engineer building a cartridge on the Tokens4NES Game-AI Kit (src/runtime/tokens4nes_rt_bundle.inc). Rules: 100% ca65 6502 assembly, SXROM (Mapper 1), stock 2A03 audio ($4000-$4015, optional $4011 dac_speech.inc), scene-specific NES colors and readable controls, zero mapper writes in nmi_handler, worst-case NMI < 2273 cycles, support B-button cancel via ZP_RT_CANCEL_REQ. Return the complete updated .inc file inside a single ```asm ... ``` code block.".to_string()
    } else {
        "You are an NES game designer customizing a Tokens4NES 6502 LLM cartridge. Reply ONLY with plain key:value lines (no markdown fences, ASCII only, concise 1985 CRT copy):\nTITLE: <max 22 chars>\nSUBTITLE: <max 26 chars>\nPALETTE: <scene, green or amber>\nSCENE1_LABEL: <max 24 chars>\nSCENE1_PROMPT: <2-4 simple TinyStories words like 'Once upon', 'One day', 'She had', 'Lily had', 'Tim went'>\nSCENE1_FALLBACK: <max 26 chars>\nSCENE2_LABEL: <max 24 chars>\nSCENE2_PROMPT: <2-4 simple TinyStories words>\nSCENE2_FALLBACK: <max 26 chars>\nSCENE3_LABEL: <max 24 chars>\nSCENE3_PROMPT: <2-4 simple TinyStories words>\nSCENE3_FALLBACK: <max 26 chars>".to_string()
    };
    let usr = format!(
        "Design a {} NES cartridge powered by on-cart stories260K (~15-22 s/tok) for this idea:\n{}\n\nMake the 3 interactive scenes atmospheric, playable with MODEL: OFF fallback, and distinct in tone.",
        genre.as_str(),
        idea
    );
    (sys, usr)
}

fn print_game_maker_help() {
    println!(
        "tokens4nes-cli game-maker - Agentic 6502 NES Game Maker (Offline + Ollama / OpenRouter)

SUBCOMMANDS:
  scaffold  --name <slug> [--title <text>] [--genre mystery|cozy|rpg|radio|synth|agent]
            [--palette scene|green|amber] [--voice] [--sram] [--out <dir>] [--force] [--json]
            [--repo-root <kit>] [--tokenizer <file>]
            Generate a complete, compiling, NMI-safe 6502 LLM NES cartridge starter.

  tokenize  --text <phrase> [--tokenizer models/tok512.bin] [--json]
            Encode an ASCII prompt phrase into exact stories260K SentencePiece tok512 IDs.

  verify    --source <dir> [--model models/stories260K.bin] [--tokenizer models/tok512.bin]
            [--repo-root <kit>] [--out <dir>] [--capture <file.png>] [--json]
            The kit supplies runtime, linker layout and default models. Other paths use the caller's directory.
            Closed-loop judge: 6502 static audit + ca65/ld65 + rom-check + NES 2.0 emulator
            live 4-token burst + NMI < 2,273 cyc budget + optional 1024x960 PNG capture.

  create    --idea <description> --name <slug> [--genre <...>] [--palette scene|green|amber]
            [--voice] [--sram] [--provider ollama|openrouter|openai|mock]
            [--endpoint <url>] [--model <model-id>] [--api-key-env <ENV_VAR>]
            [--max-iters 4] [--full-asm] [--out <dir>] [--capture <file.png>] [--force] [--json]
            Run a bounded self-healing coding-model loop (Ollama, OpenRouter, LM Studio,
            llama.cpp, or offline --provider mock) that customizes, builds, emulates, and
            auto-repairs a verified 6502 NES 2.0 game.

  prompt    --idea <description> [--genre <...>] [--full-asm]
            Print a ready-to-paste prompt + kit guide for external coding agents."
    );
}

pub fn cmd_game_maker(args: &[String]) -> Result<(), String> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        print_game_maker_help();
        return Ok(());
    }
    let repo_root = env::current_dir().map_err(|e| format!("cwd error: {}", e))?;
    let sub = args[0].as_str();
    let rest = &args[1..];

    match sub {
        "scaffold" => cmd_scaffold(rest, &repo_root),
        "tokenize" => cmd_tokenize(rest, &repo_root),
        "verify" => cmd_verify(rest, &repo_root),
        "create" => cmd_create(rest, &repo_root),
        "prompt" => cmd_prompt(rest),
        other => Err(format!(
            "unknown game-maker subcommand '{}' (expected: scaffold | tokenize | verify | create | prompt)",
            other
        )),
    }
}

fn kit_root(path: &str) -> Result<PathBuf, String> {
    let root = Path::new(path).canonicalize().map_err(|e| format!("--repo-root {path}: {e}"))?;
    for file in ["src/font_chr.inc", "src/zp_defs.inc", "src/runtime/tokens4nes_rt_bundle.inc", "cfg/sxrom.cfg"] {
        if !root.join(file).is_file() {
            return Err(format!("--repo-root {path} lacks {file}. Select a Tokens4NES checkout."));
        }
    }
    Ok(root)
}

fn cmd_scaffold(args: &[String], repo_root: &Path) -> Result<(), String> {
    let mut name: Option<String> = None;
    let mut title: Option<String> = None;
    let mut genre = Genre::Mystery;
    let mut palette = CartPalette::Scene;
    let mut voice = false;
    let mut sram = false;
    let mut out_dir: Option<PathBuf> = None;
    let mut kit = None;
    let mut tok_path = None;
    let mut force = false;
    let mut json = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--name" if i + 1 < args.len() => {
                name = Some(args[i + 1].clone());
                i += 1;
            }
            "--title" if i + 1 < args.len() => {
                title = Some(args[i + 1].clone());
                i += 1;
            }
            "--genre" if i + 1 < args.len() => {
                genre = Genre::parse(&args[i + 1])?;
                i += 1;
            }
            "--palette" if i + 1 < args.len() => {
                palette = CartPalette::parse(&args[i + 1])?;
                i += 1;
            }
            "--voice" => voice = true,
            "--sram" => sram = true,
            "--out" | "--out-dir" if i + 1 < args.len() => {
                out_dir = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--tokenizer" if i + 1 < args.len() => {
                tok_path = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--repo-root" if i + 1 < args.len() => {
                kit = Some(kit_root(&args[i + 1])?);
                i += 1;
            }
            "--force" => force = true,
            "--json" => json = true,
            "-h" | "--help" => {
                print_game_maker_help();
                return Ok(());
            }
            other => return Err(format!("unknown flag for game-maker scaffold: {}", other)),
        }
        i += 1;
    }

    let slug = sanitize_slug(
        name.as_deref()
            .ok_or_else(|| "game-maker scaffold requires --name <slug>".to_string())?,
    )?;
    let out = out_dir.unwrap_or_else(|| repo_root.join("build").join(&slug));
    let default_tok = kit.as_deref().unwrap_or(repo_root).join("models/tok512.bin");
    let tok = match tok_path {
        Some(path) => Some(Tokenizer::load(&path)?),
        None if kit.is_none() && !default_tok.exists() => None,
        None => Some(Tokenizer::load(&default_tok)?),
    };
    let spec = default_spec(&slug, title.as_deref(), genre, palette, voice, sram);
    let (rom_s, game_inc) = scaffold_game(&spec, &out, tok.as_ref(), force)?;

    if json {
        println!(
            "{{\"command\":\"game-maker scaffold\",\"status\":\"pass\",\"slug\":\"{}\",\"genre\":\"{}\",\"rom_src\":\"{}\",\"inc_src\":\"{}\"}}",
            json_escape(&slug),
            genre.as_str(),
            json_escape(&rom_s.display().to_string()),
            json_escape(&game_inc.display().to_string()),
        );
    } else {
        println!(
            "Scaffolded 6502 LLM NES cartridge '{}' (genre={}, voice={}, sram={}):",
            slug,
            genre.as_str(),
            voice,
            sram
        );
        println!("  ROM Entry : {}", rom_s.display());
        println!("  Game Code : {}", game_inc.display());
        println!(
            "  Next step : tokens4nes-cli game-maker verify --source {:?}{}",
            out, kit.map(|p| format!(" --repo-root {p:?}")).unwrap_or_default()
        );
    }
    Ok(())
}

fn cmd_tokenize(args: &[String], repo_root: &Path) -> Result<(), String> {
    let mut text: Option<String> = None;
    let mut tok_path = repo_root.join("models/tok512.bin");
    let mut json = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--text" if i + 1 < args.len() => {
                text = Some(args[i + 1].clone());
                i += 1;
            }
            "--tokenizer" if i + 1 < args.len() => {
                tok_path = PathBuf::from(&args[i + 1]);
                i += 1;
            }
            "--json" => json = true,
            other => return Err(format!("unknown flag for game-maker tokenize: {}", other)),
        }
        i += 1;
    }
    let phrase = text.ok_or_else(|| "game-maker tokenize requires --text <phrase>".to_string())?;
    let tok = Tokenizer::load(&tok_path)?;
    let ids = tok.encode(&phrase, true, false);
    let ca65_words = ids
        .iter()
        .map(|v| v.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    if json {
        println!(
            "{{\"command\":\"game-maker tokenize\",\"text\":\"{}\",\"count\":{},\"tokens\":[{}],\"ca65\":\".word {}\"}}",
            json_escape(&phrase),
            ids.len(),
            ca65_words,
            ca65_words
        );
    } else {
        println!("Text  : \"{}\"", phrase);
        println!("Count : {} tokens (including BOS=1)", ids.len());
        println!("ca65  : .word {}", ca65_words);
    }
    Ok(())
}

fn cmd_verify(args: &[String], repo_root: &Path) -> Result<(), String> {
    let mut source: Option<PathBuf> = None;
    let mut kit = repo_root.to_path_buf();
    let mut model = None;
    let mut tok = None;
    let mut out_dir = repo_root.join("build/game_maker");
    let mut capture: Option<PathBuf> = None;
    let mut json = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--source" if i + 1 < args.len() => {
                source = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--model" if i + 1 < args.len() => {
                model = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--repo-root" if i + 1 < args.len() => {
                kit = kit_root(&args[i + 1])?;
                i += 1;
            }
            "--tokenizer" if i + 1 < args.len() => {
                tok = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--out" | "--out-dir" if i + 1 < args.len() => {
                out_dir = PathBuf::from(&args[i + 1]);
                i += 1;
            }
            "--capture" if i + 1 < args.len() => {
                capture = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--json" => json = true,
            other => return Err(format!("unknown flag for game-maker verify: {}", other)),
        }
        i += 1;
    }

    let src = source.ok_or_else(|| "game-maker verify requires --source <dir>".to_string())?;
    let model = model.unwrap_or_else(|| kit.join("models/stories260K.bin"));
    let tok = tok.unwrap_or_else(|| kit.join("models/tok512.bin"));
    let rep = verify_game(&repo_root.join(src), &kit, &model, &tok, &repo_root.join(out_dir), capture.as_deref());
    if json {
        println!(
            "{{\"command\":\"game-maker verify\",\"ok\":{},\"stage\":\"{}\",\"worst_nmi_cyc\":{},\"live_tokens\":{},\"dac_writes\":{},\"rom_path\":{},\"rom_sha256\":{},\"capture_path\":{},\"diagnostics\":\"{}\"}}",
            rep.ok,
            json_escape(&rep.stage),
            rep.worst_nmi_cyc,
            rep.live_tokens,
            rep.dac_writes,
            rep.rom_path
                .as_ref()
                .map(|p| format!("\"{}\"", json_escape(&p.display().to_string())))
                .unwrap_or_else(|| "null".to_string()),
            rep.rom_sha256
                .as_ref()
                .map(|s| format!("\"{}\"", json_escape(s)))
                .unwrap_or_else(|| "null".to_string()),
            rep.capture_path
                .as_ref()
                .map(|p| format!("\"{}\"", json_escape(&p.display().to_string())))
                .unwrap_or_else(|| "null".to_string()),
            json_escape(&rep.diagnostics),
        );
    } else if rep.ok {
        println!("Game Maker Verify [PASS]: {}", rep.diagnostics);
        if let Some(p) = &rep.rom_path {
            println!("  ROM     : {}", p.display());
        }
        if let Some(c) = &rep.capture_path {
            println!("  Capture : {} (1024x960)", c.display());
        }
    } else {
        println!(
            "Game Maker Verify [FAIL at {}]: {}",
            rep.stage, rep.diagnostics
        );
    }

    if rep.ok {
        Ok(())
    } else {
        Err(format!("game-maker verify failed at {}: {}", rep.stage, rep.diagnostics))
    }
}

fn cmd_create(args: &[String], repo_root: &Path) -> Result<(), String> {
    let mut idea: Option<String> = None;
    let mut name: Option<String> = None;
    let mut genre = Genre::Mystery;
    let mut palette = CartPalette::Scene;
    let mut voice = false;
    let mut sram = false;
    let mut provider = "ollama".to_string();
    let mut endpoint: Option<String> = None;
    let mut model_id = "qwen2.5-coder:14b".to_string();
    let mut api_key_env: Option<String> = None;
    let mut max_iters: usize = 4;
    let mut full_asm = false;
    let mut out_dir: Option<PathBuf> = None;
    let mut capture: Option<PathBuf> = None;
    let mut stock_model = repo_root.join("models/stories260K.bin");
    let mut stock_tok = repo_root.join("models/tok512.bin");
    let mut force = false;
    let mut json = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--idea" if i + 1 < args.len() => {
                idea = Some(args[i + 1].clone());
                i += 1;
            }
            "--name" if i + 1 < args.len() => {
                name = Some(args[i + 1].clone());
                i += 1;
            }
            "--genre" if i + 1 < args.len() => {
                genre = Genre::parse(&args[i + 1])?;
                i += 1;
            }
            "--palette" if i + 1 < args.len() => {
                palette = CartPalette::parse(&args[i + 1])?;
                i += 1;
            }
            "--voice" => voice = true,
            "--sram" => sram = true,
            "--provider" if i + 1 < args.len() => {
                provider = args[i + 1].to_ascii_lowercase();
                i += 1;
            }
            "--endpoint" if i + 1 < args.len() => {
                endpoint = Some(args[i + 1].clone());
                i += 1;
            }
            "--model" if i + 1 < args.len() => {
                model_id = args[i + 1].clone();
                i += 1;
            }
            "--api-key-env" if i + 1 < args.len() => {
                api_key_env = Some(args[i + 1].clone());
                i += 1;
            }
            "--max-iters" if i + 1 < args.len() => {
                max_iters = args[i + 1]
                    .parse::<usize>()
                    .map_err(|_| "invalid --max-iters".to_string())?
                    .clamp(1, 8);
                i += 1;
            }
            "--full-asm" => full_asm = true,
            "--out" | "--out-dir" if i + 1 < args.len() => {
                out_dir = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--capture" if i + 1 < args.len() => {
                capture = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--stock-model" if i + 1 < args.len() => {
                stock_model = PathBuf::from(&args[i + 1]);
                i += 1;
            }
            "--tokenizer" if i + 1 < args.len() => {
                stock_tok = PathBuf::from(&args[i + 1]);
                i += 1;
            }
            "--force" => force = true,
            "--json" => json = true,
            other => return Err(format!("unknown flag for game-maker create: {}", other)),
        }
        i += 1;
    }

    let idea_str = idea.ok_or_else(|| "game-maker create requires --idea <description>".to_string())?;
    let slug = sanitize_slug(
        name.as_deref()
            .ok_or_else(|| "game-maker create requires --name <slug>".to_string())?,
    )?;
    let ep = resolve_endpoint(&provider, endpoint.as_deref())?;
    let api_key = if provider == "openrouter" {
        let env_name = api_key_env.as_deref().unwrap_or("OPENROUTER_API_KEY");
        Some(env::var(env_name).map_err(|_| {
            format!(
                "provider=openrouter requires environment variable {} to be set",
                env_name
            )
        })?)
    } else if let Some(env_name) = api_key_env.as_deref() {
        env::var(env_name).ok()
    } else {
        None
    };

    let work_dir = out_dir.unwrap_or_else(|| repo_root.join("build").join(&slug));
    let tok = Tokenizer::load(&stock_tok).ok();
    let base_spec = default_spec(&slug, None, genre, palette, voice, sram);
    let (_rom_s, game_inc) = scaffold_game(&base_spec, &work_dir, tok.as_ref(), force)?;

    let (sys_prompt, usr_prompt) = build_prompt_bundle(&idea_str, genre, full_asm);
    let mut messages = vec![("system".to_string(), sys_prompt), ("user".to_string(), usr_prompt)];
    if full_asm {
        let current_asm = fs::read_to_string(&game_inc).unwrap_or_default();
        messages.push((
            "user".to_string(),
            format!("Starter 6502 cartridge ({}.inc):\n```asm\n{}\n```", slug, current_asm),
        ));
    }

    let mut last_rep: Option<VerifyReport> = None;
    let mut passed_iter: Option<usize> = None;

    for iter in 1..=max_iters {
        let reply = if provider == "mock" {
            mock_coding_model_reply(&idea_str, iter)
        } else {
            call_chat_completions(&ep, &model_id, api_key.as_deref(), &messages)?
        };
        messages.push(("assistant".to_string(), reply.clone()));

        if full_asm {
            if let Some(code) = extract_fenced_asm(&reply) {
                fs::write(&game_inc, code)
                    .map_err(|e| format!("failed to write updated asm: {}", e))?;
            }
        } else {
            let (updated_spec, extra_line) = parse_structured_spec(&reply, &base_spec);
            // The raw-line hook exists only for the offline mock self-repair test.
            // A live reply may change the structured fields, never raw assembly.
            let extra_line = extra_line.filter(|_| provider == "mock");
            patch_scene_data_in_inc(&game_inc, &updated_spec, tok.as_ref(), extra_line.as_deref())?;
        }

        let rep = verify_game(
            &work_dir,
            repo_root,
            &stock_model,
            &stock_tok,
            &work_dir.join("output"),
            capture.as_deref(),
        );
        if !json {
            println!(
                "  [iter {}/{}] stage={} ok={} | {}",
                iter, max_iters, rep.stage, rep.ok, rep.diagnostics
            );
        }
        if rep.ok {
            passed_iter = Some(iter);
            last_rep = Some(rep);
            break;
        }
        // Tool diagnostics can contain local filenames and source fragments.
        // Keep the full report on the user's machine, including for local HTTP
        // providers that may proxy requests elsewhere.
        let hint = match rep.stage.as_str() {
            "ca65" => "Check syntax, labels, operand widths and branch ranges.",
            "ld65" => "Check segments, vectors and cartridge bank capacity.",
            "source_binding" | "static_audit" => "Use the supplied cartridge entry and sibling assembly source.",
            "controller_routes" => "Preserve the selected scene and authored progression after cancellation.",
            "live_llm" => "Check the selected prompt, request admission and fragment loop.",
            "nmi_budget" => "Split PPU updates over successive frames.",
            _ => "Check the cartridge against the required starter contract.",
        };
        let feedback=format!("Verification failed during {}. {hint}", rep.stage);
        messages.push(("user".to_string(), feedback));
        last_rep = Some(rep);
    }

    let rep = last_rep.unwrap();
    if json {
        println!(
            "{{\"command\":\"game-maker create\",\"ok\":{},\"provider\":\"{}\",\"iterations\":{},\"worst_nmi_cyc\":{},\"live_tokens\":{},\"dac_writes\":{},\"rom_path\":{},\"diagnostics\":\"{}\"}}",
            rep.ok,
            json_escape(&provider),
            passed_iter.unwrap_or(max_iters),
            rep.worst_nmi_cyc,
            rep.live_tokens,
            rep.dac_writes,
            rep.rom_path
                .as_ref()
                .map(|p| format!("\"{}\"", json_escape(&p.display().to_string())))
                .unwrap_or_else(|| "null".to_string()),
            json_escape(&rep.diagnostics),
        );
    }
    if rep.ok {
        Ok(())
    } else {
        Err(format!(
            "game-maker create failed after {} iterations (last stage={}): {}",
            max_iters, rep.stage, rep.diagnostics
        ))
    }
}

fn cmd_prompt(args: &[String]) -> Result<(), String> {
    let mut idea = "A quiet nocturnal radio mystery on the NES".to_string();
    let mut genre = Genre::Mystery;
    let mut full_asm = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--idea" if i + 1 < args.len() => {
                idea = args[i + 1].clone();
                i += 1;
            }
            "--genre" if i + 1 < args.len() => {
                genre = Genre::parse(&args[i + 1])?;
                i += 1;
            }
            "--full-asm" => full_asm = true,
            other => return Err(format!("unknown flag for game-maker prompt: {}", other)),
        }
        i += 1;
    }
    let (sys, usr) = build_prompt_bundle(&idea, genre, full_asm);
    println!("=== SYSTEM PROMPT ===\n{}\n\n=== USER PROMPT ===\n{}", sys, usr);
    Ok(())
}

/// Run a child to completion, killing it if it exceeds `limit`. Output pipes
/// are drained on helper threads so a chatty child cannot deadlock the wait.
fn output_within(
    cmd: &mut Command,
    limit: std::time::Duration,
) -> std::io::Result<std::process::Output> {
    use std::io::Read;
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let mut out = child.stdout.take().expect("piped stdout");
    let mut err = child.stderr.take().expect("piped stderr");
    let out_t = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = out.read_to_end(&mut v);
        v
    });
    let err_t = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = err.read_to_end(&mut v);
        v
    });
    let start = std::time::Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("stopped after {} s", limit.as_secs()),
            ));
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    Ok(std::process::Output {
        status,
        stdout: out_t.join().unwrap_or_default(),
        stderr: err_t.join().unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_need_tls_off_this_machine() {
        assert!(check_key_transport("https://openrouter.ai/api/v1/chat/completions", true).is_ok());
        assert!(check_key_transport("http://localhost:11434/v1/chat/completions", true).is_ok());
        assert!(check_key_transport("http://127.0.0.1/v1", true).is_ok());
        assert!(check_key_transport("http://[::1]:8000/v1", true).is_ok());
        assert!(check_key_transport("http://gpu-box:8000/v1", true).is_err());
        assert!(check_key_transport("http://localhost.evil.example/v1", true).is_err());
        assert!(check_key_transport("http://user@localhost@evil.example/v1", true).is_err());
        assert!(check_key_transport("http://gpu-box:8000/v1", false).is_ok());
    }

    #[test]
    fn sanitize_slug_blocks_traversal_and_digits() {
        assert_eq!(sanitize_slug("Moon-Garden_1").unwrap(), "moon_garden_1");
        assert!(sanitize_slug("../evil").is_ok()); // stripped to "evil", zero path separators
        assert!(!sanitize_slug("../evil").unwrap().contains('/'));
        assert!(!sanitize_slug("../evil").unwrap().contains('.'));
        assert!(sanitize_slug("123bad").is_err());
        assert!(sanitize_slug("!!!").is_err());
    }

    #[test]
    fn resolve_endpoint_validates_schemes_and_presets() {
        assert_eq!(
            resolve_endpoint("ollama", None).unwrap(),
            "http://localhost:11434/v1/chat/completions"
        );
        assert_eq!(
            resolve_endpoint("openrouter", None).unwrap(),
            "https://openrouter.ai/api/v1/chat/completions"
        );
        assert_eq!(
            resolve_endpoint("openai", Some("http://localhost:1234/v1")).unwrap(),
            "http://localhost:1234/v1/chat/completions"
        );
        assert!(resolve_endpoint("openai", Some("file:///etc/passwd")).is_err());
    }

    #[test]
    fn provider_palette_edits_reach_the_assembled_scene_block() {
        let dir = crate::run_directory::RunDirectory::create(&std::env::temp_dir()).unwrap();
        let spec = default_spec("pond", None, Genre::Cozy, CartPalette::Scene, false, false);
        let (_, inc) = scaffold_game(&spec, &dir.0, None, false).unwrap();
        for (requested, expected) in [("green", "$0F, $1A, $2A, $3A"), ("scene", "$0F, $0C, $29, $38")] {
            let (edited, extra) = parse_structured_spec(&format!("PALETTE: {requested}"), &spec);
            patch_scene_data_in_inc(&inc, &edited, None, extra.as_deref()).unwrap();
            let source = fs::read_to_string(&inc).unwrap();
            let rows: Vec<_> = source.lines().filter_map(|l| l.strip_prefix("gm_pal_green:   .byte ")).collect();
            assert_eq!(rows,[expected]);
        }
    }

    #[test]
    fn extract_json_content_handles_escapes() {
        let sample = r#"{"choices":[{"message":{"role":"assistant","content":"TITLE: NIGHT\nPALETTE: amber"}}]}"#;
        let got = extract_json_string_after(sample, "\"content\":").unwrap();
        assert_eq!(got, "TITLE: NIGHT\nPALETTE: amber");
    }
}
