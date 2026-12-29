---
name: tokens4nes-game-maker
description: Build, verify, and iterate on original 6502 assembly NES 2.0 games powered by the Tokens4NES on-cart stories260K transformer runtime, stock 2A03 audio ($4011 DAC speech + 4-ch synth), and 2bpp pixel art. Use with local coding models (Ollama, LM Studio, llama.cpp), OpenRouter, or any coding agent.
---

# Tokens4NES 6502 NES Game Maker Skill

Use this skill whenever designing, scaffolding, customizing, debugging, or verifying a new NES 2.0 cartridge built on the Tokens4NES 6502 Game-AI Kit (`src/runtime/tokens4nes_rt_bundle.inc`).

## Hard Repository & Hardware Rules (Non-Negotiable)

1. **100% hand-written ca65 6502 assembly on cart:** No C, no cc65 runtime library, no copied third-party 6502 code.
2. **Period commercial NES hardware only:** Target SXROM (MMC1, `cfg/sxrom.cfg`, 512 KiB PRG, 8 KiB CHR-RAM, 32 KiB PRG-NVRAM) or EWROM (MMC5). Never write to FPGA/coprocessor registers (`$5020-$50FF`, `$4200-$42FF`, `$4800-$48FF`).
3. **Stock 2A03 audio only:** Use `$4000-$4015` (Pulse 1, Pulse 2, Triangle, Noise, and software-streamed `$4011` 7-bit DAC via `src/kernels/dac_speech.inc`). Never use DMC DMA (`$4010` stays `$00` so controller reads and OAM stay glitch-free).
4. **NES art direction.** Use scene-specific colors for games. Respect the 16x16 background palette quadrants and inspect a real controller frame. Keep text, focus and essential clues distinct. The stock inspector retains the phosphor palette.
5. **NMI safety & VBlank budget:**
   - `nmi_handler` MUST NEVER write to MMC1 (`$8000-$FFFF`) or MMC5 bank registers.
   - Keep worst-case `nmi_handler` execution strictly under **2,273 cycles** (NTSC VBlank). Split multi-row nametable redraws across frames using dirty-bit flags!
   - Never run division loops or heavy computation inside `nmi_handler`; compute display values in the main loop.
   - Support instant `B`-button layer-boundary cancellation by writing `1` to `ZP_RT_CANCEL_REQ` (`$A7`) from `nmi_handler`.
6. **Design around Wave 80 stock token timing (12.94 to 19.56 s/token SXROM, 9.48 to 14.47 s/token EWROM; five-preset means 19.20 / 14.08 s/token, T2 exact):** Keep the 60 Hz 6502 game loop deterministic and responsive; invoke `stories260K` in bounded 4-to-12-token bursts for diegetic color, dialogue, music mutation, or agent actions, always with a working `MODEL: OFF` authored fallback.
7. **No committed binaries or weights:** Never commit `.nes`, `.bin`, `.sav`, `.pt`, `.gguf`, or `.py`.

## Memory Map & Runtime ABI (`TOKENS4NES_ABI_VER = $01`)

Include `src/runtime/tokens4nes_rt_bundle.inc` once at the end of your fixed-bank `.inc` file.

| Region | Owner | Notes |
| --- | --- | --- |
| Zero Page `$00-$5F`, `$A0-$AF` | Runtime | Math kernels, KV pointers, CRC-16, `#22` ABI state (`ZP_RT_CANCEL_REQ = $A7`) |
| Zero Page `$B0-$BF` | Your game | 16 bytes for game state, pad state, dirty flags, NMI scratch pointer |
| CPU RAM `$0200-$02FF` | Your game | 256 bytes for game state, ring buffer, voice buffer, prompt token array |
| CPU RAM `$0300-$07FF` | Runtime | Transformer activations and RAM-resident matvec stub |
| PRG-RAM `$6000-$6EFF` (Bank 0) | Runtime | Q9 logits, history, decoded ASCII fragment (`PRG_TOK_BUF`) |
| PRG-RAM `$6F80-$6FFF` (Bank 0) | Your game | 128-byte battery-backed save slot (disjoint from `$7000-$7FFF` KV cache) |
| PRG Bank 21 (`$8000-$8FFF`) | Shared 2bpp CHR | 4 KiB 2bpp font (`$00-$7F`) + 128 original pixel-art tiles (`$80-$FF`) from `src/font_chr.inc` |

### Core Runtime Calls

1. `jsr rt_init` (once at boot): Initializes MMC1, installs RAM matvec stub, runs `rom_selftest`.
2. `jsr rt_begin_job`: Set `ZP_RT_PROMPT_PTR` (lo/hi pointer to 16-bit LE `tok512` IDs), `ZP_RT_PROMPT_LEN` (`>= 1`), `ZP_RT_MAX_GEN` (`1..16`). Returns `Carry = 0` and `A = req_id` on success.
3. `jsr rt_step`: Advances active job by one token position. Returns `A = ZP_RT_STATE` (`RT_BUSY=2`, `RT_FRAG=3`, `RT_DONE=4`, `RT_CANCEL=5`, `RT_CTX_FULL=6`, `RT_ERROR=7`).
4. `lda saved_req_id` / `jsr rt_get_fragment`: Read-once fetch of decoded ASCII bytes in `PRG_TOK_BUF` (length returned in `A`).
5. Optional `$4011` DAC voice: Include `src/kernels/dac_speech.inc`, fill an ASCII buffer (`0..31` bytes), point `ZP_XPTR` to it, load length into `A`, and `jsr dac_speak_ascii` AFTER inference completes.

## 2bpp Pixel-Art Tile Highlights (`src/font_chr.inc`, Bank 21)

- **UI / Bezel:** `$1E` cursor arrow, `$1B` speaker icon, `$1F` floppy icon, `$FE` glowing power/on-air LED, `$E0/$E1/$E2` top beveled bezel, `$E5/$E6/$E7` bottom beveled bezel, `$C0/$C1/$C2/$C3` crisp frame.
- **Nature & Cozy (`TURTLE` / `Low Water`):** `$A0-$A7` 4x2 shaded turtle, `$A8-$AB` lotus pad & blooming flower, `$AC-$AE` willow canopy, `$AF` cattail, `$B0-$B3` water waves & ripples, `$B4-$B7` lily/pebble/grass, `$BA-$BD` distant hills, `$BE` firefly, `$BF` clover.
- **Village & Maritime (`Midnight Signal` / `Low Water`):** `$80-$9F` Cape Orion lighthouse, beacon beam, cliffs, stars, moon, ocean; `$C4-$C8` sailboat & pier; `$C9-$CC` greenhouse; `$CD-$D2` tide gate; `$D3-$DA` inn & walkable hero; `$DD-$DF` streetlamp & chimney smoke.
- **Radio & Audio (`Nowhere AM` / `PULSE DECK`):** `$E8-$F0` 3x3 speaker grille, `$F1-$F4` tuning dial & needle, `$F5-$F7` VU meter bars, `$F8-$F9` rotary knobs, `$FA-$FD` antenna & radio waves.

## Closed-Loop Workflow (Use `tokens4nes-cli game-maker`)

Always work in a tight, verified loop:

```bash
# 1. Scaffold a compiling, kit-compliant starter cartridge for your genre
tokens4nes-cli game-maker scaffold \
  --name my_game \
  --title "MY NES GAME" \
  --genre mystery \
  --palette green \
  --voice --sram \
  --out examples/my_game

# 2. Look up exact stories260K SentencePiece tok512 IDs for any prompt phrase
tokens4nes-cli game-maker tokenize --text "Once upon" --json

# 3. Customize examples/my_game/my_game.inc (art, scenes, prompts, gameplay)

# 4. Run the closed-loop verifier (6502 rules + ca65/ld65 + rom-check + NES 2.0
#    emulator + live stories260K burst + NMI < 2273 cyc + 1024x960 screenshot!)
tokens4nes-cli game-maker verify \
  --source examples/my_game \
  --capture build/my_game.png \
  --json
```

Keep the preview outside the source directory. Verify all six Up and Down edges from the three scenes with the model off, including both menu wraparounds. Each destination must show its cursor and its own authored text after A. Check both paths to the third authored scene: cancel the live request and continue, then cold-start with the model off. Only pad input may change the essential selection and visit count. The four token IDs and rolling checksums must match the selected prompt. Run `tokens4nes-cli starter-check` after `build-all` to exercise the planted failures.

If `game-maker verify --json` reports `"ok": false`, read `diagnostics`, fix the exact assembly line, NMI budget, or header issue, and re-run `game-maker verify` until `"ok": true`. Always inspect the `1024x960` PNG capture to confirm clean typography, aligned bezels, and zero stray tiles.

## Automated Local / BYOK Model Loop (`game-maker create`)

Start offline with `--provider mock`. Use a trusted loopback server for local inference and verify that it does not forward requests. The local adapters accept localhost, 127.0.0.1 or [::1] with a standard chat path. Only a dedicated `--api-key-env TOKENS4NES_LOCAL_KEY` is accepted for local authentication. Custom remote endpoints are unsupported.

The OpenRouter example only previews routing. Review the exact destination, model, idea, repair history and maximum iterations with the user. A key never grants permission. After explicit approval, replace `--preview-route` with `--approve-openrouter-cents N` using the authorized USD cent limit. Use a dedicated `OPENROUTER_API_KEY` with a non-resetting [provider limit](https://openrouter.ai/docs/api/reference/limits) at or below that amount including BYOK. The CLI checks that policy before sending content. The provider enforces the cap. Actual charges remain unknown until reconciled. Source sharing with `--full-asm` also requires `--approve-source`. Never retry on a different route without fresh approval.

You can also drive the entire scaffold -> customize -> assemble -> emulate -> self-repair loop directly from `tokens4nes-cli` using a local OpenAI-compatible coding model or the fixed OpenRouter route:

```bash
# Local Ollama (zero cloud spend, private)
tokens4nes-cli game-maker create \
  --idea "A cozy moonlit lighthouse botanical journal with spoken radio notes" \
  --name moon_garden \
  --genre cozy --voice --sram \
  --provider ollama \
  --model qwen2.5-coder:14b \
  --out build/moon_garden

# OpenRouter preview only
tokens4nes-cli game-maker create \
  --idea "A noir detective switchboard where callers trigger live LLM clues" \
  --name switchboard \
  --genre mystery --palette amber --sram \
  --provider openrouter --preview-route \
  --model qwen/qwen-2.5-coder-32b-instruct \
  --out build/switchboard

# LM Studio / llama.cpp / vLLM (loopback OpenAI-compatible /v1 endpoint)
tokens4nes-cli game-maker create \
  --idea "An ambient deep-sea sonar monitor with AI logbook entries" \
  --name deep_sonar \
  --genre radio --voice \
  --provider openai \
  --endpoint http://localhost:1234/v1 \
  --model local-model \
  --out build/deep_sonar
```
