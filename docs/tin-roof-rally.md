# Tin Roof Rally

Meet the shuttle on a rooftop at sunset. Left and Right move between three receiving lanes. Up cycles the target lane. Watch the opponent at the far end, aim for an open lane and tap A as the shuttle reaches your feet. A blocked shot comes back. Your partner can save one missed return before you have to help. First to five wins. Start plays again. Select on the title cycles through three partner arms: `LEARNED` (9/9 optimal), `RULES` (launch-only, 5/9 optimal), and `IMPERFECT` (7/9 optimal, deliberately missing opposite-edge wind extremes `(0,2)` and `(2,0)` by one lane for the blinded playtest arm in `#86`).

[![Rally on the sunset court](captures/roof-rally-court.png)](captures/readme/4x/gallery/roof-rally-court.png)

Build the decision cartridge from the repository root with ca65 and ld65 on PATH. The builder trains its own small landing policy. All game logic and inference on cartridge are original 6502 assembly.

```bash
cli() { cargo run --quiet --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- "$@"; }
cli build --target tin-roof --out-dir build
cli console-bench decisions
```

The partner reads the launch lane and wind pennant, both visible to the player. Two ordinal classifiers predict whether the landing reaches the center and the far lane. Integer perceptron updates use eight of the nine launch/wind combinations. The center launch in calm wind is reserved. The Rust builder compiles each classifier's three launch contributions and three wind contributions to signed bytes. The two tables occupy **12 bytes total** in the period MMC1 cartridge. The 6502 adds two signed contributions per boundary and counts nonnegative results. Every sum is within the signed-byte range. No language tokenizer, KV cache or transformer weights are used.

The learned partner predicts all nine simulated landings. The rules partner covers the original launch lane and covers five of nine. A rule that incorporates the wind can also solve all nine exactly. The experiment compares two visible partner behaviors in one game. It does not establish that learning is necessary or which version players prefer.

For ROM SHA-256 `bbc19b4c201a3237737143610dc23b31cd2e1e54d9370c09acd807cb329686d7`, controller runs finished winning and losing matches and started a fresh match in both primary modes, plus verified the `IMPERFECT` arm bit-exact against `eval_rigor::imperfect_roof_partner` on live serves. The hands-off learned route exercised all nine native decisions against the Rust oracle and finished at frame 1918; the rules route finished at 1299. Both scripted winning routes finished at frames 919 (learned) and 886 (rules). A corrupted policy must fail on its first disagreed decision. [Title](captures/readme/4x/gallery/roof-rally-title.png) and [winning screen](captures/readme/4x/gallery/roof-rally-ending.png).

## What the partner can predict

The final JSON line of `cargo t4n console-bench decisions` separates tests on the ROM from experiments on the host. The kit CI stage runs both.

The Rust emulator follows Start into the first serve and snapshots the machine immediately after the game writes the landing. It runs the 6502 decision to its return for each of nine visible launch and wind pairs. For each pair it varies the hidden landing, opponent lane, both scores from zero to four, previous save flag and round index. All 36,450 decisions agree with the visible-input policy, even for impossible histories. This covers those six fields at this instruction boundary. A planted partner that reads the answer directly would be perfect in ordinary play. The altered landing catches it.

| Correct lanes out of nine, host | Normal wind | Reversed wind |
| --- | ---: | ---: |
| Cover the launch lane | 5 | 5 |
| Apply the known wind rule | 9 | 9 |
| Keep the shipped weights | 9 | 3 |
| Train again without center/calm | 9 | 9 |
| Hold out each pair in turn | 8 | 8 |

For reversed wind the host changes the direction of drift while keeping the same pennant codes. The last row fits nine fresh models per column. Each sees eight pairs and predicts only its omitted pair. In ordinary wind, a right launch drifting left is the miss. In reversed wind, a left launch drifting right is the miss. Both should land in the center. The shipped center/calm split alone hides this weakness.

These are exact counts over a small grid. The wind-aware rule ties the refitted model, and adapting to reversed wind requires changing the rule or the weights. There is no player preference result.
