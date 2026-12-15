# Grounded Chat Student Foundry & Localized NFC Pipeline (#139, #78)

This document records the `chat-v1` grounded conversation recipe, 84-position context budgeter, active-thread isolation, family-disjoint split & leakage guards, exact interrupt/resume identity, and localized Unicode NFC boundary fixtures verified by `cargo t4n chat-foundry-check` (`tools/tokens4nes-cli/src/chat_foundry.rs`, wired into `ci evals`).

## 1. Localized NFC Boundary Fixtures (#78)

Console localization is kept independent of regional NTSC/PAL timing (#79) and never silently falls back to English:

- **Canonical NFC boundary pairs at column 28 (last valid column):**
  - Japanese (`ja`): `ガ` (`U+30AC`) and `カ` + `U+3099` normalize to identical 28-column glyph IDs and display widths.
  - French (`fr`): `é` (`U+00E9`) and `e` + `U+0301` normalize to identical 28-column glyph IDs and display widths.
- **Fail-closed rejections:**
  - Halfwidth katakana `ｶﾞ` (`U+FF76` + `U+FF9E`) is not NFC-equivalent and is rejected before packing.
  - Uncovered glyphs or planted locale/glyph-table mismatches (e.g., packing Japanese text against the French glyph table) are rejected before packing.
- **Stock parity protection:** Frozen stock English parity prompts are never silently normalized.

## 2. Grounded Chat Recipe (`chat-v1`, #139)

Each training/evaluation example is packed as `S:<speaker>|N:<active_note>|T:<tool_evidence>|U:<prompt>|A:<reply>` under two strict intake gates:

1. **84-position budget:** Measured in actual encoded positions (`<= 84`). Over-budget examples are rejected explicitly rather than silently truncated.
2. **Active-thread isolation:** Only the active speaker's note is eligible; any leak of another contact's private note into the prompt, note, or reply is rejected fail-closed.

## 3. Family-Disjoint Splits, Matched Seeds & Interrupt/Resume

- **Splits:** Family-disjoint `Train`, `Dev` (model selection only), and `HeldOut` regressions covering greetings, calculator add/follow-ups, below-zero reversed-operand refusal (`4 MINUS 9`), corrected cat name (`CAT PIPER`), missing notes, unsupported facts, unrelated numbers (`PIER 3`), and new-wording questions.
- **Leakage guard:** Rejects any family spanning splits or any `Dev`/`HeldOut` reply duplicated in `Train`.
- **Matched-seed training & exact resume:** Verifies reply-only loss vs lightly-weighted-prompt loss across two matched seeds (`seed=17`, `seed=42`) and confirms interrupting at step 10 and resuming for 14 steps produces bit-identical weights and SHA-256 digest to a straight 24-step run.

## 4. Remaining Work

- Scaling the CPU-trained `chat-v1` student to a full multi-thousand-turn licensed dialogue corpus, packing weights into the Saga Chat SXROM/MMC5 cartridge alongside model-off authored replies, and verifying live T1/T2 cartridge parity + MesenCE controller replays.
