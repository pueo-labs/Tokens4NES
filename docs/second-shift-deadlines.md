# Second Shift: Brief-Aware Rules & Live-Deadline Continuity (#62)

This document records the Wave 49 player-deadline continuity harness (`cargo t4n music-deadline-check`, `tools/tokens4nes-cli/src/music_deadline.rs`, wired into `ci evals`) for issue #62.

## 1. Pre-Committed Bar-Boundary Deadlines

A 16-bar take runs at `120` NTSC frames/bar (`1,920` frames total) with three pre-committed transition deadlines at bars `4` (`480` frames), `8` (`960` frames), and `12` (`1,440` frames), over the same 4-operation offbeat harmony edit palette (`Hold`, `ThinOffbeat`, `RaiseFifth`, `Syncopate`) with core kick/bass/lead parts locked.

## 2. Comparisons & Fail-Closed Controls

- **Brief-aware rules producer:** `Space` vs `Lift` briefs produce distinct, motif-preserving 16-bar takes with **`0` dead air**.
- **Live-deadline model handoff:** admits valid on-time proposals (`ready_frame <= deadline`), counts late-rejected, invalid-rejected, and abstained proposals separately, and falls back to the brief-aware rules producer with `0` dead air whenever a deadline is missed.
- **Candid draft-before-play:** explicitly accounts for pre-play silence (`1,680` frames) separately from uninterrupted floor playback (`0` dead air).
- **Negative controls:** planted dead-air insertion (`> 0` silent bars) and planted late-swap admission past a bar deadline are both rejected fail-closed.
