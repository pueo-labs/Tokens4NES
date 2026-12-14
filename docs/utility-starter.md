# Authored Utility Starter (Field Tally)

Build, edit and verify a small NES controller utility out of tree with only `tokens4nes-cli` and `cc65` (`ca65`, `ld65`). No transformer weights, network access, server or provider credentials are required.

## Quickstart

```sh
# 1. Scaffold a standalone project outside the repository
cargo t4n utility-starter scaffold /tmp/field-tally

# 2. Build, run preflight and replay all four routes
cargo t4n utility-starter verify /tmp/field-tally --out /tmp/field-tally-report
```

The verifier writes four files into the report directory:

- `preview.png` (native 256x240 RGB frame)
- `preview-4x.png` (crisp 1024x960 nearest-neighbor preview)
- `summary.txt` (human-readable route summary)
- `receipt.json` (ROM SHA-256, mapper, worst NMI cycles and per-route outcomes)

## What Field Tally demonstrates

- **Value change:** `A` increments by 1, `Up` increments by 5, `Down` decrements by 1 (`00..99`).
- **Clear with confirmation:** `B` arms `CLEAR? PRESS B AGAIN`; a second `B` clears the tally to `00`, while any other button cancels the confirmation.
- **Battery save and cold reload:** `Start` writes an 8-byte `"FT01"` record with CRC-16 and a shadow slot (`$6F80` / `$6F90`) in battery PRG-RAM. Cold power-on reloads the tally under randomized power-on RAM.
- **Damaged-save recovery:** corrupted or garbage battery bytes fall back cleanly to `00` (`STATUS: FRESH TALLY`).

## Editable replay expectations

`expectations.json` uses the versioned `tokens4nes.utility-replay.v1` schema and lives separately from `app.inc`. You can change the title or behavior in `app.inc`, update `expectations.json` to match, and re-run `utility-starter verify`.

The verifier enforces local-only filenames (rejecting `..`, absolute paths and symlink escapes), bounds route counts, frame counts (`<= 3000`) and pad events (`<= 64`), and never executes project commands.

CI runs `cargo t4n utility-starter check` in the `evals` stage to verify the baseline scaffold, an out-of-tree caption edit, and three independent negative controls (incorrect caption, broken action and stale save).
