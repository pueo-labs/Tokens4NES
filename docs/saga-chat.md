# Saga Chat

Try a conversation with Nib, switch to Mara and come back to an unfinished question. This is an **interface preview with the model off**. The keyboard accepts free typing. The cartridge recognizes a small set of phrases and computes arithmetic in 6502 code. The dialogue is written. Unknown phrases get a refusal.

| Edit | Calculate | Switch chats | Resume and send |
| --- | --- | --- | --- |
| [![Editing SIX TIMES NINE on the pad](captures/saga/question.png)](captures/readme/4x/gallery/saga/question.png) | [![Nib offers to double 54](captures/saga/reply.png)](captures/readme/4x/gallery/saga/reply.png) | [![Mara greets the player](captures/saga/mara.png)](captures/readme/4x/gallery/saga/mara.png) | [![Nib doubles the previous answer to 108](captures/saga/follow-up.png)](captures/readme/4x/gallery/saga/follow-up.png) |

## Try it

With the Rust CLI, ca65 and ld65 installed, choose a new directory and run this from the checkout.

```sh
cargo t4n chat-preview build/saga
```

Open `build/saga/Saga.nes`. The separate preview needs no model files. It sits outside the 28-cartridge playtest kit.

1. Press Start to load HELLO and Start again to send it. A takes the action under the mountains. B brings the last message back for editing.
2. Press A for a new message and Start twice to try SIX TIMES NINE. Nib gets 54. Press A to prepare DOUBLE THAT.
3. Press Select to switch to Mara. Say hello with Start twice. Select returns to Nib with DOUBLE THAT still in the editor. Start sends it and Nib gets 108. Each conversation remembers its own last successful calculation.
4. For a fresh calculation, press B to edit, erase with B, then use the D-pad and A to type `12+7`, `6X9`, `10 MINUS 3`, `3 MINUS 10`, or `HALF OF SEVEN`. Try `TELL ME A CAT FACT` followed by `WHY?`. The underscore key types a space.
5. For private notes and explicit sharing, type `NOTE CAT IS MOSS` with Nib, check `MY NOTE`, switch to Mara with Select (`MY NOTE` stays empty), return to Nib and type `SHARE NOTE`, then edit Nib's note (`NOTE CAT IS PIP`) and verify Mara still sees only the shared `CAT IS MOSS` snapshot.
6. In reading mode (after a second reply), press **Up** to scroll back to the previous exchange for the active contact and **Down** to return to the current turn without losing your place. Switching contacts with Select keeps each speaker's scrollback independent.
7. Type `CHECK <text>` (for example `CHECK 6X9`) to run a 4-step live checking turn (`STEP 1/4  B TO STOP`). Press **B** mid-turn to cancel immediately (`STOPPED. DRAFT KEPT.`) with your draft intact, or let all 4 steps complete (`CHECKED: DRAFT READY.`).
8. Type `CARD NIB`, `CARD MARA`, or `CARD CAT` for sourced `[CARD]` lookups (unknown topics like `CARD MOON` get an honest refusal), or `CALC` for the direct `[CALC]` quick reference.
9. Type `DIAG <text>` (for example `DIAG 6X9`, `DIAG DOUBLE THAT`, `DIAG LOOKUP FERRY`, `DIAG READ NOTE`, or `DIAG HELLO NIB`) to run the on-cartridge 330-byte quantized int8 tool-intent classifier ([intent_diag.inc](../examples/saga_chat/intent_diag.inc), `#138`) directly in 6502 assembly. It verifies its CRC-16 weight table, extracts the 64-bit `rotl8`-XOR feature mask, runs the signed int8 dot product + margin-thresholded argmax, and displays `[DIAG] INTENT: <CLASS>` alongside `INT8 330B CRC OK`.

A draft holds 26 characters. For compact math, enter one or two digits on each side of `+` or `X` without spaces, or use `<A> MINUS <B>` and `HALF OF SEVEN` (`3 R1`). Answers fit 0 through 255. Out-of-range or below-zero answers leave the last successful result intact. Private notes and each speaker's last confirmed calculation persist across power-off/reset in battery SRAM (`SC01` at `$6000` with 2-byte integrity checksum; damaged saves cleanly recover to empty defaults).

## How it works

The [cartridge](../examples/saga_chat/chat.inc) uses polled vblank. Select [exchanges the active record](../examples/saga_chat/contacts.inc) with the other contact's record in CPU RAM. Each has a 26-byte draft and 16 bytes of state. Tactile keyclicks, contact-swap chimes, calculator fifth arpeggios, refusal tones, and distinct Nib vs Mara two-formant voice motifs run on the 2A03/2A07 APU ([audio.inc](../examples/saga_chat/audio.inc)) with zero `$4011` PCM writes. An authentic PAL 2C07/2A07 build ([rom_pal.s](../examples/saga_chat/rom_pal.s), NES 2.0 byte 12 = `0x01`, retuned 2A07 A440 timer `235` vs NTSC `253`) is verified alongside the NTSC build on the PAL emulator core (#79). The scene builder packs the mountain strip into at most 128 background tiles. Nib and Mara reuse their original artwork. The moving star is decorative.

The [Rust checks](../tools/tokens4nes-cli/src/nes_emu/saga.rs) assemble an MMC1 image, check its header and reset vectors, send actual button inputs and read the resulting screen text. They exercise keyboard wrapping, the input limit, edits, isolation between speakers, arithmetic boundaries, missing context and an expired follow-up. CI compares the four native frames above and verifies their 4x views.

The [SNES keyboard and adaptive reply window](https://github.com/pueo-labs/tokens4snes/blob/dd11993/docs/models/chat-v1.md) informed the switch from writing to reading. Each speaker now keeps the current exchange plus Up/Down scrollback to the prior exchange. [Longer history and live cancellable waits](https://github.com/pueo-labs/Tokens4NES/issues/137), [learned tool selection](tool-routing.md) ([#138](https://github.com/pueo-labs/Tokens4NES/issues/138)) and [a conversation model](chat-student-foundry.md) ([#139](https://github.com/pueo-labs/Tokens4NES/issues/139)) remain open.
